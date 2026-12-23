//! Bridge to the DeskUse Chrome extension (`browser-extension/`).
//!
//! Process layout:
//!
//! * Chrome starts `deskuse.exe` as the extension's native messaging host when the extension
//!   connects ([`run_native_host`]). Chrome passes the extension's origin as the first argument
//!   ([`native_host_origin`]). The host speaks Chrome's native messaging framing on
//!   stdin/stdout and lives exactly as long as the extension keeps its port open.
//! * The host serves a named pipe that only the current Windows user (and SYSTEM) can open, and
//!   writes a discovery file (pipe name, random token) into [`bridge_dir`].
//! * Every DeskUse server process (`serve --stdio`, the tray server) is a client of that pipe
//!   ([`ChromeExtClient`]): one request per connection, a JSON line each way. The host relays
//!   the request to the extension and the extension's answer back.
//!
//! Web pages cannot reach a named pipe, so nothing here is exposed to the browser's network
//! side. Every safeguard of the chrome_* tools (blocked sites, password fields, approvals) is
//! applied by the DeskUse server before it calls the bridge; the extension has none of its
//! own. So both ends check who is on the other end, by process, not only by token (any
//! program of the same Windows user can read the discovery file):
//!
//! * the host serves only processes that run its own executable, and refuses any other
//!   program before reading its request (`UNTRUSTED_CLIENT`);
//! * a client writes the token only to a pipe served by the process its discovery file names,
//!   running this same executable. A record left behind by a host that was killed names a pipe
//!   that another process may have created since.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{oneshot, Mutex};
use winuse_common::{WinUseError, WinUseResult};

/// Name of the native messaging host, as registered for Chrome.
pub const NATIVE_HOST_NAME: &str = "com.deskuse.chrome_bridge";
/// ID of the DeskUse extension loaded unpacked from the folder `chrome-install` writes, fixed by
/// the public key in `browser-extension/manifest.json`.
pub const EXTENSION_ID: &str = "pdjokdgbgnffblhilfnendldimkccgck";
/// ID the Chrome Web Store gave the DeskUse extension. The store copy is built from the same
/// files without the manifest's `key`, so it has an ID of its own.
pub const STORE_EXTENSION_ID: &str = "hdkfnkgnognedhpofckdaohhoibondph";
/// The extension IDs whose native messaging connections this host serves.
pub const EXTENSION_IDS: [&str; 2] = [EXTENSION_ID, STORE_EXTENSION_ID];

/// Whether `origin` (`chrome-extension://<id>/`, as Chrome passes it) is one of
/// [`EXTENSION_IDS`].
pub fn is_deskuse_extension_origin(origin: &str) -> bool {
    origin
        .trim_end_matches('/')
        .strip_prefix("chrome-extension://")
        .is_some_and(|id| EXTENSION_IDS.contains(&id))
}
/// Version of the host <-> client pipe protocol, written into the discovery file.
pub const PIPE_PROTOCOL: u32 = 1;

/// Chrome refuses a message from the host above 1 MiB.
const MAX_TO_EXTENSION: usize = 1024 * 1024;
/// Largest message accepted from the extension (screenshots are the big ones).
const MAX_FROM_EXTENSION: usize = 64 * 1024 * 1024;
/// Largest request line accepted from a pipe client.
const MAX_CLIENT_REQUEST: u64 = 512 * 1024;
/// Largest response line a client accepts from the host.
const MAX_CLIENT_RESPONSE: u64 = 96 * 1024 * 1024;
const MIN_TIMEOUT_MS: u64 = 1_000;
const MAX_TIMEOUT_MS: u64 = 180_000;

/// `chrome-extension://<id>/` when Chrome starts this executable as the extension's native
/// messaging host (Chrome passes the caller's origin as the first argument), else `None`.
pub fn native_host_origin(args: &[std::ffi::OsString]) -> Option<String> {
    let first = args.get(1)?.to_str()?;
    first
        .starts_with("chrome-extension://")
        .then(|| first.to_string())
}

/// Folder of the discovery files. Fixed (it does not follow `DESKUSE_DATA_DIR`): the host is
/// started by Chrome, with Chrome's environment, and the servers must find it from theirs.
/// `DESKUSE_CHROME_BRIDGE_DIR` overrides it for tests.
pub fn bridge_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("DESKUSE_CHROME_BRIDGE_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("DeskUse").join("chrome-bridge")
}

/// One running native messaging host, as its discovery file describes it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostRecord {
    pub pipe: String,
    pub pid: u32,
    pub token: String,
    pub started_unix_ms: u64,
    pub protocol: u32,
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn random_hex(bytes: usize) -> String {
    use rand::RngCore;
    let mut buf = vec![0u8; bytes];
    rand::rngs::OsRng.fill_bytes(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

/// Constant-time comparison of two tokens.
fn token_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// A path in the form two spellings of one executable share: resolved (links, 8.3 short
/// names, `.` and `..`), without the `\\?\` prefix, lower-case. A path that cannot be resolved
/// (the file was moved since) is compared as written.
#[cfg_attr(not(windows), allow(dead_code))]
fn comparable_path(path: &Path) -> String {
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = resolved.to_string_lossy().replace('/', "\\");
    let text = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        text
    };
    text.to_lowercase()
}

/// The process at the other end of a pipe.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone)]
struct Peer {
    image: PathBuf,
    /// When it was started, in steps of 100 nanoseconds since 1601.
    since: u64,
}

/// Whether a process runs this program: the same file, or the one that was in its place before.
/// Windows does not replace a file that runs, but it can be given another name to make room for a
/// new one, and the servers go on with the old one until their apps are closed. So such a file was
/// `renamed` after the process had started from it. Any other copy may have been started with
/// settings that nobody has allowed.
/// `own_exe` is written as [`comparable_path`] gives it.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_this_program(peer: &Peer, own_exe: &str, renamed: impl FnOnce() -> Option<u64>) -> bool {
    /// It lies beside it, and has its name from what it is for.
    const TUNNEL_HELPER: &str = "deskuse-tsfunnel";
    let image = comparable_path(&peer.image);
    if image == own_exe {
        return true;
    }
    let (Some((folder, name)), Some((own, _))) =
        (image.rsplit_once('\\'), own_exe.rsplit_once('\\'))
    else {
        return false;
    };
    let is_beside_it = folder == own && name.starts_with("deskuse");
    is_beside_it
        && !name.starts_with(TUNNEL_HELPER)
        && renamed().is_some_and(|renamed| peer.since < renamed)
}

// ------------------------------------------------------------------------------------------
// Native messaging framing: a 32-bit length in native byte order (little-endian on Windows),
// then that many bytes of UTF-8 JSON.
// ------------------------------------------------------------------------------------------

/// Read one message. `Ok(None)` at end of input (Chrome closed the port).
pub fn read_native_message<R: Read>(
    reader: &mut R,
    max_len: usize,
) -> std::io::Result<Option<Vec<u8>>> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > max_len {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("native message of {len} bytes exceeds the {max_len}-byte limit"),
        ));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    Ok(Some(buf))
}

pub fn write_native_message<W: Write>(writer: &mut W, payload: &[u8]) -> std::io::Result<()> {
    if payload.len() > MAX_TO_EXTENSION {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "native message of {} bytes exceeds Chrome's {MAX_TO_EXTENSION}-byte limit",
                payload.len()
            ),
        ));
    }
    writer.write_all(&(payload.len() as u32).to_le_bytes())?;
    writer.write_all(payload)?;
    writer.flush()
}

// ------------------------------------------------------------------------------------------
// Pipe protocol (one JSON line each way)
// ------------------------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
struct PipeRequest {
    token: String,
    method: String,
    #[serde(default)]
    params: Value,
    #[serde(default)]
    timeout_ms: u64,
}

/// What the extension answered, or why there is no answer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BridgeReply {
    pub ok: bool,
    #[serde(default)]
    pub result: Value,
    #[serde(default)]
    pub error: Option<BridgeErrorBody>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BridgeErrorBody {
    pub code: String,
    pub message: String,
    /// With `ELEMENT_RENAMED`: the element as the extension found it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<Value>,
}

impl BridgeReply {
    fn err(code: &str, message: impl Into<String>) -> Self {
        Self {
            ok: false,
            result: Value::Null,
            error: Some(BridgeErrorBody {
                code: code.to_string(),
                message: message.into(),
                element: None,
            }),
        }
    }
}

/// Map an error the extension reported to the error the MCP tool returns.
pub fn bridge_error(body: &BridgeErrorBody) -> WinUseError {
    let msg = body.message.clone();
    match body.code.as_str() {
        "PAUSED" => WinUseError::PolicyDenied(format!("CHROME_STOPPED_BY_USER: {msg}")),
        "TAB_NOT_IN_GROUP" => WinUseError::PolicyDenied(msg),
        "PASSWORD_FIELD" => WinUseError::PolicyDenied(msg),
        // DETACHED: Chrome ended the debugger session in the middle of the call; the model
        // has to look at the page again before it goes on, as after any other change.
        "TAB_CHANGED" | "STALE_REF" | "DETACHED" => WinUseError::StaleElement(msg),
        "NO_TAB" | "BAD_PARAMS" | "NO_OPTION" | "NOT_A_FIELD" | "NOT_FILE_INPUT" | "FILE_INPUT"
        | "DIALOG_OPEN" | "NO_DIALOG" | "UNKNOWN_METHOD" | "NOT_VISIBLE" => {
            WinUseError::InvalidParams(msg)
        }
        "TIMEOUT" | "SCREENSHOT_TIMEOUT" => WinUseError::Timeout(msg),
        // The host refused this process: it runs another executable than the host.
        "WINDOW_MINIMIZED" | "NOT_SUPPORTED" | "PAGE_UNREACHABLE" | "UNTRUSTED_CLIENT" => {
            WinUseError::NotSupported(msg)
        }
        other => WinUseError::Internal(format!("{other}: {msg}")),
    }
}

// ------------------------------------------------------------------------------------------
// Client (DeskUse server side)
// ------------------------------------------------------------------------------------------

/// Message for a server that finds no running host.
pub const NOT_CONNECTED_HELP: &str = "The DeskUse Chrome extension is not connected. One-time setup: run `deskuse.exe chrome-install`, then in Chrome open chrome://extensions, turn on Developer mode, choose \"Load unpacked\" and select the folder that chrome-install printed. Chrome must be running.";

#[derive(Debug, Clone)]
pub struct ChromeExtClient {
    dir: PathBuf,
}

impl Default for ChromeExtClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ChromeExtClient {
    pub fn new() -> Self {
        Self { dir: bridge_dir() }
    }

    pub fn with_dir(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Discovery records of the hosts, newest first. Only reads; see
    /// [`Self::prune_stale_records`] for the clean-up.
    pub fn host_records(&self) -> Vec<HostRecord> {
        let mut out: Vec<HostRecord> = record_files(&self.dir)
            .into_iter()
            .map(|(_, rec)| rec)
            .collect();
        out.sort_by_key(|r| std::cmp::Reverse(r.started_unix_ms));
        out
    }

    /// Remove the discovery files of hosts whose process no longer runs (Chrome or the host was
    /// killed before the host could remove its file), and their leftover temporary copies.
    /// The record of a running host is never touched, and a process that cannot be looked at
    /// counts as running. Returns how many files were removed.
    pub fn prune_stale_records(&self) -> usize {
        prune_stale_files(&self.dir)
    }

    /// Send one request to the extension and wait for its answer.
    pub async fn call(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> WinUseResult<Value> {
        let reply = self.call_raw(method, params, timeout).await?;
        if reply.ok {
            Ok(reply.result)
        } else {
            Err(bridge_error(&reply.error.unwrap_or(BridgeErrorBody {
                code: "ERROR".into(),
                message: "the extension reported an error without details".into(),
                element: None,
            })))
        }
    }

    pub async fn call_raw(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> WinUseResult<BridgeReply> {
        // Records of hosts that are gone would only cost a failed connection on every call.
        self.prune_stale_records();
        let records = self.host_records();
        if records.is_empty() {
            return Err(WinUseError::NotSupported(NOT_CONNECTED_HELP.into()));
        }
        let timeout_ms = (timeout.as_millis() as u64).clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS);
        let mut last_err = None;
        let mut other_copy = None;
        // Newest first; a record whose pipe is gone belongs to a host that ended without
        // removing it (crash, killed Chrome): skip it.
        for rec in records {
            match self.call_host(&rec, method, &params, timeout_ms).await {
                Ok(reply) => return Ok(reply),
                Err(HostCallError::Unreachable(e)) => last_err = Some(e),
                // Nothing was sent there. An older record may still name a host of this
                // program (two browsers, or a host of the old copy that has not exited yet).
                Err(HostCallError::OtherCopy(e)) => {
                    if other_copy.is_none() {
                        other_copy = Some(e);
                    }
                }
                Err(HostCallError::Failed(e)) => return Err(e),
            }
        }
        if let Some(e) = other_copy {
            return Err(WinUseError::NotSupported(e));
        }
        let detail = last_err
            .map(|e| format!(" (last error: {e})"))
            .unwrap_or_default();
        Err(WinUseError::NotSupported(format!(
            "{NOT_CONNECTED_HELP}{detail}"
        )))
    }

    async fn call_host(
        &self,
        rec: &HostRecord,
        method: &str,
        params: &Value,
        timeout_ms: u64,
    ) -> Result<BridgeReply, HostCallError> {
        let mut pipe = open_pipe(&rec.pipe)
            .await
            .map_err(HostCallError::Unreachable)?;
        // Who serves this pipe, before the token is written to it.
        check_pipe_server(&pipe, rec)?;
        let req = PipeRequest {
            token: rec.token.clone(),
            method: method.to_string(),
            params: params.clone(),
            timeout_ms,
        };
        let mut line = serde_json::to_vec(&req)
            .map_err(|e| HostCallError::Failed(WinUseError::Internal(e.to_string())))?;
        line.push(b'\n');
        let io = async {
            pipe.write_all(&line).await?;
            pipe.flush().await?;
            let mut reader = BufReader::new(pipe).take(MAX_CLIENT_RESPONSE);
            let mut buf = Vec::new();
            reader.read_until(b'\n', &mut buf).await?;
            Ok::<Vec<u8>, std::io::Error>(buf)
        };
        // The host enforces the request timeout itself; this one only guards against a host
        // that stopped answering at all.
        let budget = Duration::from_millis(timeout_ms + 5_000);
        let buf = tokio::time::timeout(budget, io)
            .await
            .map_err(|_| {
                HostCallError::Failed(WinUseError::Timeout(format!(
                    "the Chrome extension bridge did not answer '{method}' in time"
                )))
            })?
            .map_err(|e| {
                HostCallError::Failed(WinUseError::Internal(format!(
                    "Chrome extension bridge connection failed: {e}"
                )))
            })?;
        if buf.is_empty() {
            return Err(HostCallError::Failed(WinUseError::Internal(
                "the Chrome extension bridge closed the connection without an answer".into(),
            )));
        }
        serde_json::from_slice::<BridgeReply>(&buf).map_err(|e| {
            HostCallError::Failed(WinUseError::Internal(format!(
                "invalid answer from the Chrome extension bridge: {e}"
            )))
        })
    }
}

#[derive(Debug)]
enum HostCallError {
    /// The host is not there (stale or taken-over discovery file): try the next one.
    Unreachable(String),
    /// The recorded host runs another executable: nothing was sent; try the next one, and
    /// say so if none answers.
    OtherCopy(String),
    /// The host was reached; this is the answer.
    Failed(WinUseError),
}

/// Is the process that serves a host's pipe the host its discovery file names, running this
/// program? Asked before the token is written.
///
/// A record left behind by a host that was killed names a pipe that any process able to create
/// a pipe of that name may serve now; a pipe of a running host can have instances created by
/// another program of the same user. A wrong process is a stale or taken-over record (skipped);
/// the right process with another executable is a bridge set up from another copy of DeskUse.
#[cfg_attr(not(windows), allow(dead_code))]
fn judge_pipe_server(
    rec: &HostRecord,
    server_pid: u32,
    server: impl FnOnce() -> Result<Peer, String>,
    own_exe: &Path,
) -> Result<(), HostCallError> {
    if server_pid != rec.pid {
        return Err(HostCallError::Unreachable(format!(
            "{} is served by process {server_pid}, not by the host (process {}) its discovery file names",
            rec.pipe, rec.pid
        )));
    }
    let server = server().map_err(|e| {
        HostCallError::Unreachable(format!(
            "the program of bridge host process {server_pid} cannot be checked: {e}"
        ))
    })?;
    let renamed = || peer::renamed_at(&server.image);
    if !is_this_program(&server, &comparable_path(own_exe), renamed) {
        return Err(HostCallError::OtherCopy(format!(
            "The Chrome extension bridge was set up from another copy of DeskUse: its host runs {}, but this program is {}, and only the same program may use the bridge. Run `deskuse.exe chrome-install` from the copy that should serve (for this one: \"{}\" chrome-install), then click the extension's reload button in chrome://extensions.",
            server.image.display(),
            own_exe.display(),
            own_exe.display()
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn check_pipe_server(
    pipe: &tokio::net::windows::named_pipe::NamedPipeClient,
    rec: &HostRecord,
) -> Result<(), HostCallError> {
    let server_pid = peer::server_pid(pipe).map_err(|e| {
        HostCallError::Unreachable(format!(
            "cannot tell which process serves {}: {e}",
            rec.pipe
        ))
    })?;
    let own_exe = std::env::current_exe().map_err(|e| {
        HostCallError::Failed(WinUseError::Internal(format!(
            "cannot locate this program to check the Chrome extension bridge: {e}"
        )))
    })?;
    judge_pipe_server(rec, server_pid, || peer::look_at(server_pid), &own_exe)
}

#[cfg(not(windows))]
fn check_pipe_server<T>(_pipe: &T, _rec: &HostRecord) -> Result<(), HostCallError> {
    Err(HostCallError::Unreachable(
        "named pipes are only available on Windows".into(),
    ))
}

#[cfg(windows)]
async fn open_pipe(name: &str) -> Result<tokio::net::windows::named_pipe::NamedPipeClient, String> {
    use tokio::net::windows::named_pipe::ClientOptions;
    const ERROR_PIPE_BUSY: i32 = 231;
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        match ClientOptions::new().open(name) {
            Ok(client) => return Ok(client),
            Err(e)
                if e.raw_os_error() == Some(ERROR_PIPE_BUSY)
                    && std::time::Instant::now() < deadline =>
            {
                tokio::time::sleep(Duration::from_millis(30)).await;
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

#[cfg(not(windows))]
async fn open_pipe(_name: &str) -> Result<tokio::io::DuplexStream, String> {
    Err("named pipes are only available on Windows".into())
}

/// The discovery files in `dir` that hold a record of this protocol, with their paths.
fn record_files(dir: &Path) -> Vec<(PathBuf, HostRecord)> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| {
            let bytes = std::fs::read(&p).ok()?;
            let rec = serde_json::from_slice::<HostRecord>(&bytes).ok()?;
            (rec.protocol == PIPE_PROTOCOL && rec.pipe.starts_with(r"\\.\pipe\"))
                .then_some((p, rec))
        })
        .collect()
}

/// See [`ChromeExtClient::prune_stale_records`]. A record is judged by the process id it
/// holds; a leftover `<pid>.json.tmp` (a host died while writing its record) by its name.
/// Other files are left alone.
#[cfg(windows)]
fn prune_stale_files(dir: &Path) -> usize {
    let mut removed = 0;
    for (path, rec) in record_files(dir) {
        if !pid_alive(rec.pid) && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    for path in std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
    {
        let pid = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".json.tmp"))
            .and_then(|n| n.parse::<u32>().ok());
        if pid.is_some_and(|pid| !pid_alive(pid)) && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(not(windows))]
fn prune_stale_files(_dir: &Path) -> usize {
    0
}

// ------------------------------------------------------------------------------------------
// Host (started by Chrome)
// ------------------------------------------------------------------------------------------

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<BridgeReply>>>>;

/// Run as the extension's native messaging host until Chrome closes the port.
/// `origin` is the first argument Chrome passed; only the DeskUse extension (unpacked or from the
/// Chrome Web Store) is served.
pub async fn run_native_host(origin: &str) -> anyhow::Result<()> {
    if !is_deskuse_extension_origin(origin) {
        anyhow::bail!(
            "refusing to serve native messaging for {origin}: only the DeskUse extension ({}) may use this host",
            EXTENSION_IDS.join(", ")
        );
    }
    host_main().await
}

#[cfg(not(windows))]
async fn host_main() -> anyhow::Result<()> {
    anyhow::bail!("the Chrome extension bridge needs Windows named pipes")
}

#[cfg(windows)]
async fn host_main() -> anyhow::Result<()> {
    let dir = bridge_dir();
    std::fs::create_dir_all(&dir)?;
    let pid = std::process::id();
    let pipe_name = format!(r"\\.\pipe\deskuse-chrome-{pid}-{}", random_hex(8));
    let record = HostRecord {
        pipe: pipe_name.clone(),
        pid,
        token: random_hex(32),
        started_unix_ms: now_unix_ms(),
        protocol: PIPE_PROTOCOL,
    };
    let security = pipe_security::UserOnly::new()?;
    let (out_tx, out_rx) = std::sync::mpsc::channel::<Vec<u8>>();
    let shared = Arc::new(HostShared::new(record.token.clone(), out_tx)?);

    // The first instance must exist before the discovery file names it.
    let server = create_pipe_instance(&pipe_name, &security, true)?;
    let record_path = dir.join(format!("{pid}.json"));
    write_record(&record_path, &record)?;
    let _cleanup = RemoveOnDrop(record_path.clone());
    prune_stale_files(&dir);

    // Extension -> host: a blocking reader thread. End of input = Chrome closed the port.
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    {
        let pending = Arc::clone(&shared.pending);
        let runtime = tokio::runtime::Handle::current();
        std::thread::spawn(move || {
            let mut stdin = std::io::stdin().lock();
            while let Ok(Some(bytes)) = read_native_message(&mut stdin, MAX_FROM_EXTENSION) {
                deliver_from_extension(&pending, &runtime, &bytes);
            }
            let _ = stop_tx.send(true);
        });
    }

    // Host -> extension: one writer thread owns stdout.
    std::thread::spawn(move || {
        let mut stdout = std::io::stdout().lock();
        while let Ok(bytes) = out_rx.recv() {
            if write_native_message(&mut stdout, &bytes).is_err() {
                break;
            }
        }
    });

    accept_clients(pipe_name, security, server, shared, stop_rx, None).await
}

/// Hand an answer of the extension to the request that waits for it.
#[cfg(windows)]
fn deliver_from_extension(pending: &Pending, runtime: &tokio::runtime::Handle, bytes: &[u8]) {
    let Ok(msg) = serde_json::from_slice::<Value>(bytes) else {
        return;
    };
    let Some(id) = msg.get("id").and_then(|v| v.as_u64()) else {
        return;
    };
    let reply = serde_json::from_value::<BridgeReply>(msg).unwrap_or_else(|e| {
        BridgeReply::err(
            "BAD_REPLY",
            format!("invalid reply from the extension: {e}"),
        )
    });
    let pending = Arc::clone(pending);
    runtime.spawn(async move {
        if let Some(tx) = pending.lock().await.remove(&id) {
            let _ = tx.send(reply);
        }
    });
}

/// What the host shares between the connections it serves.
#[cfg(windows)]
struct HostShared {
    pending: Pending,
    out_tx: std::sync::mpsc::Sender<Vec<u8>>,
    next_id: AtomicU64,
    token: String,
    /// The host's own executable: the only program whose processes may use the bridge.
    own_exe: PathBuf,
    /// `own_exe` in the form [`comparable_path`] gives, resolved once.
    own_exe_cmp: String,
}

#[cfg(windows)]
impl HostShared {
    fn new(token: String, out_tx: std::sync::mpsc::Sender<Vec<u8>>) -> anyhow::Result<Self> {
        let own_exe = std::env::current_exe()?;
        let own_exe_cmp = comparable_path(&own_exe);
        Ok(Self {
            pending: Arc::new(Mutex::new(HashMap::new())),
            out_tx,
            next_id: AtomicU64::new(1),
            token,
            own_exe,
            own_exe_cmp,
        })
    }

    /// The process on the other end of `pipe`, if it runs this program; else who it is (when
    /// known) and why it is refused. Fails closed: a process that cannot be identified or
    /// checked is refused.
    fn check_client(
        &self,
        pipe: &tokio::net::windows::named_pipe::NamedPipeServer,
    ) -> Result<u32, (Option<u32>, String)> {
        let pid = peer::client_pid(pipe).map_err(|e| {
            (
                None,
                format!("the client process cannot be identified ({e})"),
            )
        })?;
        let client = peer::look_at(pid)
            .map_err(|e| (Some(pid), format!("process {pid} cannot be checked ({e})")))?;
        let renamed = || peer::renamed_at(&client.image);
        if is_this_program(&client, &self.own_exe_cmp, renamed) {
            Ok(pid)
        } else {
            Err((
                Some(pid),
                format!(
                    "process {pid} runs {}, not {}",
                    client.image.display(),
                    self.own_exe.display()
                ),
            ))
        }
    }
}

/// What became of one connection.
#[cfg(windows)]
#[derive(Debug, Clone, PartialEq)]
enum ServeOutcome {
    /// A request was read and answered (the answer may be an error).
    Answered,
    /// The client sent no request (it went away, or sent nothing in time).
    NoRequest,
    /// The process on the other end is not this program: refused before anything was read.
    Refused { pid: Option<u32>, reason: String },
}

#[cfg(windows)]
fn create_pipe_instance(
    pipe_name: &str,
    security: &pipe_security::UserOnly,
    first: bool,
) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    use tokio::net::windows::named_pipe::ServerOptions;
    // SAFETY: `security.as_ptr()` points at SECURITY_ATTRIBUTES (and the descriptor they name)
    // owned by `security`, which outlives this call; CreateNamedPipeW only reads them.
    unsafe {
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(pipe_name, security.as_ptr())
    }
}

/// Accept and serve connections until `stop` turns true. `server` is the first instance,
/// already created. Each connection is served on its own task; `outcomes`, if given, hears
/// how each one ended.
#[cfg(windows)]
async fn accept_clients(
    pipe_name: String,
    security: pipe_security::UserOnly,
    mut server: tokio::net::windows::named_pipe::NamedPipeServer,
    shared: Arc<HostShared>,
    mut stop: tokio::sync::watch::Receiver<bool>,
    outcomes: Option<tokio::sync::mpsc::UnboundedSender<ServeOutcome>>,
) -> anyhow::Result<()> {
    loop {
        tokio::select! {
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    break;
                }
            }
            connected = server.connect() => {
                // The next instance listens before this connection is looked at.
                let next = create_pipe_instance(&pipe_name, &security, false)?;
                let client = std::mem::replace(&mut server, next);
                if connected.is_err() {
                    // A client that went away before its connection was accepted leaves the
                    // instance unusable; connecting it again would fail at once, forever.
                    continue;
                }
                let shared = Arc::clone(&shared);
                let outcomes = outcomes.clone();
                tokio::spawn(async move {
                    let outcome = serve_client(client, &shared).await;
                    if let ServeOutcome::Refused { pid, reason } = &outcome {
                        // Chrome passes the host's standard error on to its own log.
                        let pid = pid.map(|p| p.to_string()).unwrap_or_else(|| "?".into());
                        let _ = writeln!(
                            std::io::stderr(),
                            "DeskUse Chrome bridge: refused pipe client process {pid}: {reason}"
                        );
                    }
                    if let Some(tx) = outcomes {
                        let _ = tx.send(outcome);
                    }
                });
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
async fn serve_client(
    pipe: tokio::net::windows::named_pipe::NamedPipeServer,
    shared: &HostShared,
) -> ServeOutcome {
    // Who is on the other end, before a byte of the request is read: the token alone proves
    // nothing, since every program of this Windows user can read the discovery file, and the
    // extension trusts whatever this host relays.
    if let Err((pid, reason)) = shared.check_client(&pipe) {
        let reply = BridgeReply::err(
            "UNTRUSTED_CLIENT",
            format!(
                "Only DeskUse itself may use the Chrome extension bridge: {reason}. Nothing was passed to the extension."
            ),
        );
        let mut pipe = pipe;
        // A client that does not read must not hold this task.
        let _ = tokio::time::timeout(Duration::from_secs(2), write_reply(&mut pipe, &reply)).await;
        return ServeOutcome::Refused { pid, reason };
    }
    let (read_half, mut write_half) = tokio::io::split(pipe);
    let mut reader = BufReader::new(read_half).take(MAX_CLIENT_REQUEST);
    let mut line = Vec::new();
    let read =
        tokio::time::timeout(Duration::from_secs(10), reader.read_until(b'\n', &mut line)).await;
    let reply = match read {
        Ok(Ok(n)) if n > 0 => handle_request(&line, shared).await,
        _ => return ServeOutcome::NoRequest,
    };
    write_reply(&mut write_half, &reply).await;
    ServeOutcome::Answered
}

#[cfg(windows)]
async fn write_reply<W: tokio::io::AsyncWrite + Unpin>(writer: &mut W, reply: &BridgeReply) {
    let mut out = serde_json::to_vec(reply).unwrap_or_default();
    out.push(b'\n');
    let _ = writer.write_all(&out).await;
    let _ = writer.flush().await;
    let _ = writer.shutdown().await;
}

#[cfg(windows)]
async fn handle_request(line: &[u8], shared: &HostShared) -> BridgeReply {
    let req: PipeRequest = match serde_json::from_slice(line) {
        Ok(r) => r,
        Err(e) => return BridgeReply::err("BAD_REQUEST", e.to_string()),
    };
    if !token_eq(&req.token, &shared.token) {
        return BridgeReply::err("UNAUTHORIZED", "wrong bridge token");
    }
    if req.method == "host_ping" {
        return BridgeReply {
            ok: true,
            result: json!({ "pid": std::process::id(), "protocol": PIPE_PROTOCOL }),
            error: None,
        };
    }
    let id = shared.next_id.fetch_add(1, Ordering::Relaxed);
    let timeout = Duration::from_millis(req.timeout_ms.clamp(MIN_TIMEOUT_MS, MAX_TIMEOUT_MS));
    // The extension is told how long anybody waits: it must not act for a call that has failed.
    let msg = json!({
        "id": id,
        "method": req.method,
        "params": req.params,
        "timeout_ms": timeout.as_millis() as u64,
    });
    let Ok(bytes) = serde_json::to_vec(&msg) else {
        return BridgeReply::err("BAD_REQUEST", "request cannot be encoded");
    };
    if bytes.len() > MAX_TO_EXTENSION {
        return BridgeReply::err(
            "BAD_REQUEST",
            "request too large for Chrome native messaging",
        );
    }
    let (tx, rx) = oneshot::channel();
    shared.pending.lock().await.insert(id, tx);
    if shared.out_tx.send(bytes).is_err() {
        shared.pending.lock().await.remove(&id);
        return BridgeReply::err("DISCONNECTED", "the extension is no longer connected");
    }
    match tokio::time::timeout(timeout, rx).await {
        Ok(Ok(reply)) => reply,
        Ok(Err(_)) => BridgeReply::err("DISCONNECTED", "the extension went away before answering"),
        Err(_) => {
            shared.pending.lock().await.remove(&id);
            BridgeReply::err(
                "TIMEOUT",
                format!(
                    "the Chrome extension did not answer '{}' within {} ms",
                    req.method,
                    timeout.as_millis()
                ),
            )
        }
    }
}

fn write_record(path: &Path, record: &HostRecord) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(record).unwrap_or_default())?;
    std::fs::rename(&tmp, path)
}

/// Is a process with this id running? (Opening the pipe to find out would take one of the
/// other host's pipe instances.) Only "no such process" is a no: a process that cannot be
/// opened (another account's, a protected one) runs, so its record is never removed.
#[cfg(windows)]
fn pid_alive(pid: u32) -> bool {
    use windows::core::HRESULT;
    use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(handle) => handle,
            Err(e) => return e.code() != HRESULT::from_win32(ERROR_INVALID_PARAMETER.0),
        };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code).is_ok();
        let _ = CloseHandle(handle);
        !ok || code == STILL_ACTIVE.0 as u32
    }
}

struct RemoveOnDrop(PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(windows)]
mod peer {
    //! Which process is on the other end of a pipe, and which program it runs.
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};

    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, STILL_ACTIVE};
    use windows::Win32::Storage::FileSystem::{
        FileBasicInfo, GetFileInformationByHandleEx, FILE_BASIC_INFO,
    };
    use windows::Win32::System::Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    use super::Peer;

    /// The process that opened the client end of a pipe instance this process serves. The
    /// pipe records it when the client connects; handing the handle on does not change it.
    pub fn client_pid(pipe: &impl AsRawHandle) -> Result<u32, String> {
        let mut pid = 0u32;
        // SAFETY: the handle belongs to `pipe`, which is borrowed for the whole call.
        unsafe { GetNamedPipeClientProcessId(HANDLE(pipe.as_raw_handle()), &mut pid) }
            .map_err(|e| e.to_string())?;
        Ok(pid)
    }

    /// The process that serves the pipe instance this process opened.
    pub fn server_pid(pipe: &impl AsRawHandle) -> Result<u32, String> {
        let mut pid = 0u32;
        // SAFETY: the handle belongs to `pipe`, which is borrowed for the whole call.
        unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut pid) }
            .map_err(|e| e.to_string())?;
        Ok(pid)
    }

    struct ProcessHandle(HANDLE);

    impl Drop for ProcessHandle {
        fn drop(&mut self) {
            // SAFETY: the handle was opened by `look_at` and is closed once, here.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// What a process that is still running was started from, and when. It is held open while it
    /// is looked at, so its id cannot pass to another process in the meantime.
    pub fn look_at(pid: u32) -> Result<Peer, String> {
        // SAFETY: plain Win32 calls on a handle this function owns, with buffers it owns and
        // sizes it passes along.
        unsafe {
            let process = ProcessHandle(
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
                    .map_err(|e| e.to_string())?,
            );
            let mut code = 0u32;
            GetExitCodeProcess(process.0, &mut code).map_err(|e| e.to_string())?;
            if code != STILL_ACTIVE.0 as u32 {
                return Err("the process has exited".into());
            }
            let mut buf = vec![0u16; 32_768];
            let mut len = buf.len() as u32;
            QueryFullProcessImageNameW(
                process.0,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
            .map_err(|e| e.to_string())?;
            let len = (len as usize).min(buf.len());
            let mut since = FILETIME::default();
            let mut others = [FILETIME::default(); 3];
            let [ended, in_windows, in_itself] = &mut others;
            GetProcessTimes(process.0, &mut since, ended, in_windows, in_itself)
                .map_err(|e| e.to_string())?;
            Ok(Peer {
                image: PathBuf::from(std::ffi::OsString::from_wide(&buf[..len])),
                since: u64::from(since.dwHighDateTime) << 32 | u64::from(since.dwLowDateTime),
            })
        }
    }

    /// When a file got the name that it has, counted like [`Peer::since`]. That is the last time at
    /// which anything about it was changed: nobody can write into a program that runs. A copy has
    /// the time of its original.
    pub fn renamed_at(file: &Path) -> Option<u64> {
        let file = std::fs::File::open(file).ok()?;
        let mut about = FILE_BASIC_INFO::default();
        // SAFETY: the handle is open for the whole call, and the size is that of `about`.
        unsafe {
            GetFileInformationByHandleEx(
                HANDLE(file.as_raw_handle()),
                FileBasicInfo,
                std::ptr::from_mut(&mut about).cast(),
                size_of::<FILE_BASIC_INFO>() as u32,
            )
            .ok()?;
        }
        u64::try_from(about.ChangeTime).ok().filter(|&at| at > 0)
    }
}

#[cfg(windows)]
mod pipe_security {
    //! A security descriptor that lets only the current user and SYSTEM open the pipe.
    use std::ffi::c_void;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows::Win32::Security::{
        GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
        TOKEN_USER,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    pub struct UserOnly {
        attrs: Box<SECURITY_ATTRIBUTES>,
        descriptor: PSECURITY_DESCRIPTOR,
    }

    // The descriptor is immutable after creation and only read by CreateNamedPipeW.
    unsafe impl Send for UserOnly {}
    unsafe impl Sync for UserOnly {}

    impl UserOnly {
        pub fn new() -> anyhow::Result<Self> {
            let sid = current_user_sid()?;
            let sddl = format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)");
            let wide: Vec<u16> = sddl.encode_utf16().chain(std::iter::once(0)).collect();
            let mut descriptor = PSECURITY_DESCRIPTOR::default();
            unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    PCWSTR(wide.as_ptr()),
                    SDDL_REVISION_1,
                    &mut descriptor,
                    None,
                )?;
            }
            let attrs = Box::new(SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor.0,
                bInheritHandle: false.into(),
            });
            Ok(Self { attrs, descriptor })
        }

        pub fn as_ptr(&self) -> *mut c_void {
            &*self.attrs as *const SECURITY_ATTRIBUTES as *mut c_void
        }
    }

    impl Drop for UserOnly {
        fn drop(&mut self) {
            unsafe {
                let _ = LocalFree(HLOCAL(self.descriptor.0));
            }
        }
    }

    fn current_user_sid() -> anyhow::Result<String> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
            let mut needed = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
            let mut buf = vec![0u8; needed as usize];
            let res = GetTokenInformation(
                token,
                TokenUser,
                Some(buf.as_mut_ptr() as *mut c_void),
                needed,
                &mut needed,
            );
            let _ = CloseHandle(token);
            res?;
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut text = PWSTR::null();
            ConvertSidToStringSidW(user.User.Sid, &mut text)?;
            let sid = text.to_string()?;
            let _ = LocalFree(HLOCAL(text.0 as *mut c_void));
            Ok(sid)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The servers that ran from it were cut off from Chrome until their apps were started again.
    #[test]
    fn the_program_that_was_renamed_while_it_ran_is_still_this_one() {
        const RENAMED: u64 = 1_000;
        let own = r"c:\tools\deskuse\deskuse.exe";
        let is_it = |image: &str, since: u64| {
            let image = PathBuf::from(image);
            is_this_program(&Peer { image, since }, own, || Some(RENAMED))
        };
        for renamed in [
            r"C:\Tools\deskuse\deskuse-old.exe",
            r"C:\Tools\deskuse\deskuse.exe.old",
        ] {
            assert!(is_it(renamed, RENAMED - 1), "{renamed}");
            // Somebody has started it afterwards, with settings of their own perhaps.
            assert!(!is_it(renamed, RENAMED), "{renamed}");
        }
        assert!(is_it(r"C:\Tools\DeskUse\deskuse.exe", RENAMED + 1));
        for image in [
            r"C:\Elsewhere\deskuse.exe",
            r"C:\Tools\deskuse\sub\deskuse.exe",
            r"C:\Tools\deskuse\other.exe",
            r"C:\Tools\deskuse\deskuse-tsfunnel.exe",
            "deskuse.exe",
        ] {
            assert!(!is_it(image, 0), "{image}");
        }
    }

    /// The times by which such a program is told from a copy that was started later.
    #[cfg(windows)]
    #[test]
    fn a_file_tells_when_it_was_renamed_and_a_copy_does_not() {
        let me = peer::look_at(std::process::id()).unwrap();
        assert_eq!(
            comparable_path(&me.image),
            comparable_path(&std::env::current_exe().unwrap())
        );
        let folder = std::env::temp_dir();
        let name = |what: &str| folder.join(format!("deskuse-{what}-{}.txt", random_hex(4)));
        let (first, renamed, copy) = (name("first"), name("renamed"), name("copy"));
        std::fs::write(&first, "1").unwrap();
        let written = peer::renamed_at(&first).unwrap();
        std::thread::sleep(Duration::from_millis(30));
        std::fs::rename(&first, &renamed).unwrap();
        let at = peer::renamed_at(&renamed).unwrap();
        assert!(me.since < written && written < at, "{me:?} {written} {at}");
        std::thread::sleep(Duration::from_millis(30));
        std::fs::copy(&renamed, &copy).unwrap();
        assert_eq!(peer::renamed_at(&copy), Some(at));
        assert_eq!(peer::renamed_at(&first), None);
        let _ = (std::fs::remove_file(&renamed), std::fs::remove_file(&copy));
    }

    #[test]
    fn native_framing_round_trips_and_rejects_oversized_input() {
        let mut buf = Vec::new();
        write_native_message(&mut buf, br#"{"id":1}"#).unwrap();
        assert_eq!(&buf[..4], &8u32.to_le_bytes());
        let mut cursor = std::io::Cursor::new(buf.clone());
        assert_eq!(
            read_native_message(&mut cursor, 100).unwrap().unwrap(),
            br#"{"id":1}"#
        );
        assert!(read_native_message(&mut cursor, 100).unwrap().is_none());
        let mut cursor = std::io::Cursor::new(buf);
        assert!(read_native_message(&mut cursor, 4).is_err());
        let big = vec![b'x'; MAX_TO_EXTENSION + 1];
        assert!(write_native_message(&mut Vec::new(), &big).is_err());
    }

    #[test]
    fn host_mode_is_recognized_only_from_chromes_origin_argument() {
        let args = |v: &[&str]| v.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
        assert_eq!(
            native_host_origin(&args(&[
                "deskuse.exe",
                "chrome-extension://abc/",
                "--parent-window=0"
            ])),
            Some("chrome-extension://abc/".into())
        );
        assert_eq!(native_host_origin(&args(&["deskuse.exe", "serve"])), None);
        assert_eq!(native_host_origin(&args(&["deskuse.exe"])), None);
    }

    #[test]
    fn only_the_unpacked_and_the_store_extension_ids_are_deskuse() {
        for id in EXTENSION_IDS {
            assert_eq!(id.len(), 32);
            assert!(id.bytes().all(|b| (b'a'..=b'p').contains(&b)), "{id}");
            assert!(is_deskuse_extension_origin(&format!(
                "chrome-extension://{id}/"
            )));
            assert!(is_deskuse_extension_origin(&format!(
                "chrome-extension://{id}"
            )));
        }
        assert_ne!(EXTENSION_ID, STORE_EXTENSION_ID);
        assert!(!is_deskuse_extension_origin(
            "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"
        ));
        assert!(!is_deskuse_extension_origin(&format!(
            "chrome-extension://{EXTENSION_ID}x/"
        )));
        assert!(!is_deskuse_extension_origin(&format!(
            "https://{EXTENSION_ID}/"
        )));
        assert!(!is_deskuse_extension_origin(EXTENSION_ID));
    }

    #[tokio::test]
    async fn foreign_extensions_are_refused_before_anything_starts() {
        assert!(
            run_native_host("chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/")
                .await
                .is_err()
        );
    }

    #[test]
    fn token_comparison_needs_the_exact_token() {
        assert!(token_eq("abc", "abc"));
        assert!(!token_eq("abc", "abd"));
        assert!(!token_eq("abc", "abcd"));
    }

    #[test]
    fn records_are_read_newest_first_and_foreign_files_are_ignored() {
        let dir = std::env::temp_dir().join(format!("deskuse-bridge-test-{}", random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        let rec = |pid: u32, t: u64| HostRecord {
            pipe: format!(r"\\.\pipe\deskuse-chrome-{pid}"),
            pid,
            token: "t".into(),
            started_unix_ms: t,
            protocol: PIPE_PROTOCOL,
        };
        write_record(&dir.join("1.json"), &rec(1, 10)).unwrap();
        write_record(&dir.join("2.json"), &rec(2, 20)).unwrap();
        std::fs::write(dir.join("junk.json"), b"{not json").unwrap();
        let mut bad = rec(3, 30);
        bad.pipe = r"C:\not-a-pipe".into();
        write_record(&dir.join("3.json"), &bad).unwrap();
        let got: Vec<u32> = ChromeExtClient::with_dir(&dir)
            .host_records()
            .iter()
            .map(|r| r.pid)
            .collect();
        assert_eq!(got, vec![2, 1]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extension_errors_map_to_tool_errors() {
        let e = |code: &str| {
            bridge_error(&BridgeErrorBody {
                code: code.into(),
                message: "m".into(),
                element: None,
            })
        };
        assert_eq!(e("PAUSED").code(), "POLICY_DENIED");
        assert_eq!(e("TAB_NOT_IN_GROUP").code(), "POLICY_DENIED");
        assert_eq!(e("TAB_CHANGED").code(), "STALE_ELEMENT");
        assert_eq!(e("DETACHED").code(), "STALE_ELEMENT");
        assert_eq!(e("PAGE_UNREACHABLE").code(), "NOT_SUPPORTED");
        assert_eq!(e("SCREENSHOT_TIMEOUT").code(), "TIMEOUT");
        assert_eq!(e("WINDOW_MINIMIZED").code(), "NOT_SUPPORTED");
        assert_eq!(e("UNTRUSTED_CLIENT").code(), "NOT_SUPPORTED");
        assert_eq!(e("WHATEVER").code(), "INTERNAL");
    }

    #[tokio::test]
    async fn a_client_without_hosts_explains_the_setup() {
        let dir = std::env::temp_dir().join(format!("deskuse-bridge-empty-{}", random_hex(4)));
        let err = ChromeExtClient::with_dir(&dir)
            .call("hello", Value::Null, Duration::from_secs(1))
            .await
            .unwrap_err();
        assert_eq!(err.code(), "NOT_SUPPORTED");
        assert!(err.to_string().contains("chrome-install"));
    }

    /// The client's verdict on the process that serves a recorded pipe, before the token is
    /// written: only the recorded host, running this same program (whatever the spelling of
    /// its path), is trusted.
    #[cfg(windows)]
    #[test]
    fn the_client_trusts_only_the_recorded_host_running_this_program() {
        let own = std::env::current_exe().unwrap();
        let running = |image: &Path| Peer {
            image: image.to_path_buf(),
            since: 0,
        };
        let rec = HostRecord {
            pipe: r"\\.\pipe\deskuse-chrome-test".into(),
            pid: 4242,
            token: "t".into(),
            started_unix_ms: 1,
            protocol: PIPE_PROTOCOL,
        };
        // Another process serves the pipe: a stale or taken-over record, skipped.
        match judge_pipe_server(&rec, 4343, || Ok(running(&own)), &own) {
            Err(HostCallError::Unreachable(m)) => assert!(m.contains("4343"), "{m}"),
            other => panic!("{other:?}"),
        }
        // The recorded host runs another copy of DeskUse: both are named, nothing is trusted.
        let other = PathBuf::from(r"C:\Elsewhere\deskuse.exe");
        match judge_pipe_server(&rec, 4242, || Ok(running(&other)), &own) {
            Err(HostCallError::OtherCopy(m)) => {
                assert!(m.contains(r"C:\Elsewhere\deskuse.exe"), "{m}");
                assert!(m.contains(&own.display().to_string()), "{m}");
                assert!(m.contains("chrome-install"), "{m}");
            }
            other => panic!("{other:?}"),
        }
        // A host whose program cannot be looked at is not trusted either.
        assert!(matches!(
            judge_pipe_server(&rec, 4242, || Err("access denied".into()), &own),
            Err(HostCallError::Unreachable(_))
        ));
        // The same program under other spellings: letter case, the `\\?\` prefix.
        let upper = PathBuf::from(own.to_string_lossy().to_uppercase());
        let verbatim = PathBuf::from(format!(r"\\?\{}", own.display()));
        for spelled in [own.clone(), upper, verbatim] {
            assert!(
                judge_pipe_server(&rec, 4242, || Ok(running(&spelled)), &own).is_ok(),
                "{}",
                spelled.display()
            );
        }
    }

    /// A child process that is killed when the test ends, whatever happens.
    #[cfg(windows)]
    struct ChildGuard(std::process::Child);

    #[cfg(windows)]
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// `cmd.exe` with the given command line, its input held by the test: `set /p` waits on
    /// it until the guard lets go of it (or kills the process).
    #[cfg(windows)]
    fn cmd_child(command_line: &str) -> ChildGuard {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        ChildGuard(
            Command::new("cmd.exe")
                .raw_arg(command_line)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("cmd.exe starts"),
        )
    }

    /// A bridge host for tests: the real pipe, security descriptor and accept path, with a
    /// channel in place of Chrome. The "extension" answers every request with its method.
    #[cfg(windows)]
    struct TestHost {
        dir: PathBuf,
        pipe: String,
        token: String,
        stop: tokio::sync::watch::Sender<bool>,
        outcomes: tokio::sync::mpsc::UnboundedReceiver<ServeOutcome>,
        relayed: Arc<std::sync::Mutex<Vec<Value>>>,
    }

    #[cfg(windows)]
    impl TestHost {
        fn start() -> Self {
            let dir = std::env::temp_dir().join(format!("deskuse-bridge-pipe-{}", random_hex(6)));
            std::fs::create_dir_all(&dir).unwrap();
            let pipe = format!(
                r"\\.\pipe\deskuse-chrome-test-{}-{}",
                std::process::id(),
                random_hex(8)
            );
            let token = random_hex(32);
            let security = pipe_security::UserOnly::new().unwrap();
            let server = create_pipe_instance(&pipe, &security, true).unwrap();
            let (out_tx, out_rx) = std::sync::mpsc::channel::<Vec<u8>>();
            let shared = Arc::new(HostShared::new(token.clone(), out_tx).unwrap());
            let relayed = Arc::new(std::sync::Mutex::new(Vec::new()));
            {
                let pending = Arc::clone(&shared.pending);
                let runtime = tokio::runtime::Handle::current();
                let relayed = Arc::clone(&relayed);
                std::thread::spawn(move || {
                    while let Ok(bytes) = out_rx.recv() {
                        let msg: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                        relayed.lock().unwrap().push(msg.clone());
                        let answer = json!({
                            "id": msg["id"],
                            "ok": true,
                            "result": { "method": msg["method"] },
                        });
                        deliver_from_extension(
                            &pending,
                            &runtime,
                            &serde_json::to_vec(&answer).unwrap(),
                        );
                    }
                });
            }
            write_record(
                &dir.join(format!("{}.json", std::process::id())),
                &HostRecord {
                    pipe: pipe.clone(),
                    pid: std::process::id(),
                    token: token.clone(),
                    started_unix_ms: now_unix_ms(),
                    protocol: PIPE_PROTOCOL,
                },
            )
            .unwrap();
            let (stop, stop_rx) = tokio::sync::watch::channel(false);
            let (outcome_tx, outcomes) = tokio::sync::mpsc::unbounded_channel();
            tokio::spawn(accept_clients(
                pipe.clone(),
                security,
                server,
                shared,
                stop_rx,
                Some(outcome_tx),
            ));
            Self {
                dir,
                pipe,
                token,
                stop,
                outcomes,
                relayed,
            }
        }

        async fn next_outcome(&mut self) -> ServeOutcome {
            tokio::time::timeout(Duration::from_secs(15), self.outcomes.recv())
                .await
                .expect("the host decided in time")
                .expect("the host is running")
        }

        fn relayed_methods(&self) -> Vec<String> {
            self.relayed
                .lock()
                .unwrap()
                .iter()
                .map(|m| m["method"].as_str().unwrap_or_default().to_string())
                .collect()
        }
    }

    #[cfg(windows)]
    impl Drop for TestHost {
        fn drop(&mut self) {
            let _ = self.stop.send(true);
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// From a security review, host side: a program that read the token from the
    /// discovery file (a PowerShell pipe client started by the AI's shell tool, say) got
    /// everything it asked relayed to the extension, past every safeguard of the server. The
    /// host now serves this program only. Here a client in this process gets its answer, and
    /// `cmd.exe` writing a valid request with the right token is refused before its request is
    /// read: nothing of it reaches the extension.
    #[cfg(windows)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_host_serves_this_program_and_refuses_another_with_the_right_token() {
        let mut host = TestHost::start();
        let client = ChromeExtClient::with_dir(&host.dir);
        let ask = |method: &'static str| {
            let client = client.clone();
            async move {
                tokio::time::timeout(
                    Duration::from_secs(20),
                    client.call(method, json!({}), Duration::from_secs(5)),
                )
                .await
                .expect("answered in time")
            }
        };

        // (a) This program, through the real client path.
        let answer = ask("hello").await.expect("this program is served");
        assert_eq!(answer["method"], "hello");
        assert_eq!(host.next_outcome().await, ServeOutcome::Answered);
        assert_eq!(host.relayed_methods(), vec!["hello"]);
        // The extension hears how long the answer is waited for.
        assert_eq!(host.relayed.lock().unwrap()[0]["timeout_ms"], 5_000);

        // (b) Another program with the right token. `cmd.exe` writes the request line and
        // keeps the pipe open (`set /p` waits on the test) until the host has decided, so the
        // host looks at a running process.
        let request = PipeRequest {
            token: host.token.clone(),
            method: "evaluate".into(),
            params: json!({ "expression": "document.cookie" }),
            timeout_ms: 5_000,
        };
        let mut line = serde_json::to_vec(&request).unwrap();
        line.push(b'\n');
        let request_file = host.dir.join("request.txt");
        std::fs::write(&request_file, &line).unwrap();
        let mut child = cmd_child(&format!(
            r#"/d /c (type "{}" & set /p wait=) > "{}""#,
            request_file.display(),
            host.pipe
        ));
        match host.next_outcome().await {
            ServeOutcome::Refused { pid, reason } => {
                assert_eq!(pid, Some(child.0.id()), "{reason}");
                assert!(
                    reason.to_ascii_lowercase().contains("cmd.exe"),
                    "names the program: {reason}"
                );
            }
            other => panic!("cmd.exe must be refused, got {other:?}"),
        }
        drop(child.0.stdin.take());
        for _ in 0..100 {
            if child.0.try_wait().ok().flatten().is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        drop(child);
        // Whatever cmd.exe wrote had every chance to arrive by now.
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(
            host.relayed_methods(),
            vec!["hello"],
            "nothing of the other program reached the extension"
        );

        // The host goes on serving this program.
        let answer = ask("hello_again").await.expect("still served");
        assert_eq!(answer["method"], "hello_again");
        assert_eq!(host.next_outcome().await, ServeOutcome::Answered);
    }

    /// From a security review, client side: a client wrote the token to whatever
    /// served the pipe named in a discovery file. It now writes nothing to a pipe that is not
    /// served by the process the record names: here the record names a running `cmd.exe`, the
    /// pipe is served by this test, and the test host reads no request at all.
    #[cfg(windows)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_client_writes_nothing_to_a_pipe_its_record_does_not_describe() {
        let mut host = TestHost::start();
        // One request through the true record first: the host then waits for the next
        // connection, and sees the one below however short it is.
        tokio::time::timeout(
            Duration::from_secs(20),
            ChromeExtClient::with_dir(&host.dir).call("hello", json!({}), Duration::from_secs(5)),
        )
        .await
        .expect("in time")
        .expect("this program is served");
        assert_eq!(host.next_outcome().await, ServeOutcome::Answered);

        let other = cmd_child("/d /c set /p wait=");
        let dir = host.dir.join("taken-over");
        std::fs::create_dir_all(&dir).unwrap();
        write_record(
            &dir.join(format!("{}.json", other.0.id())),
            &HostRecord {
                pipe: host.pipe.clone(),
                pid: other.0.id(),
                token: host.token.clone(),
                started_unix_ms: now_unix_ms(),
                protocol: PIPE_PROTOCOL,
            },
        )
        .unwrap();
        let err = tokio::time::timeout(
            Duration::from_secs(20),
            ChromeExtClient::with_dir(&dir).call("hello", json!({}), Duration::from_secs(5)),
        )
        .await
        .expect("in time")
        .unwrap_err();
        assert_eq!(err.code(), "NOT_SUPPORTED");
        assert!(
            err.to_string()
                .contains(&format!("served by process {}", std::process::id())),
            "{err}"
        );
        // The host saw the connection end without a byte (or could not even look at it).
        let outcome = host.next_outcome().await;
        assert!(
            matches!(
                outcome,
                ServeOutcome::NoRequest | ServeOutcome::Refused { pid: None, .. }
            ),
            "{outcome:?}"
        );
        assert_eq!(host.relayed_methods(), vec!["hello"]);
        // The record of a running process stays.
        assert!(dir.join(format!("{}.json", other.0.id())).exists());
        drop(other);
    }

    /// Discovery files of hosts that are gone are removed by the clients, so they do not pile
    /// up; the record of a running process, and files that are no records, stay.
    #[cfg(windows)]
    #[tokio::test]
    async fn records_of_hosts_that_are_gone_are_removed_by_the_client() {
        use std::os::windows::process::CommandExt;
        let dir = std::env::temp_dir().join(format!("deskuse-bridge-prune-{}", random_hex(4)));
        std::fs::create_dir_all(&dir).unwrap();
        // A process that has exited; the handle held by `exited` keeps its id from being reused.
        let mut exited = std::process::Command::new("cmd.exe")
            .raw_arg("/d /c exit 0")
            .spawn()
            .unwrap();
        exited.wait().unwrap();
        let gone = exited.id();
        let own = std::process::id();
        let rec = |pid: u32| HostRecord {
            pipe: format!(r"\\.\pipe\deskuse-chrome-prune-{pid}-{}", random_hex(4)),
            pid,
            token: "t".into(),
            started_unix_ms: now_unix_ms(),
            protocol: PIPE_PROTOCOL,
        };
        write_record(&dir.join(format!("{gone}.json")), &rec(gone)).unwrap();
        std::fs::write(dir.join(format!("{gone}.json.tmp")), b"{\"pipe\":").unwrap();
        write_record(&dir.join(format!("{own}.json")), &rec(own)).unwrap();
        std::fs::write(dir.join("notes.json"), b"{}").unwrap();

        let client = ChromeExtClient::with_dir(&dir);
        assert_eq!(client.prune_stale_records(), 2);
        assert!(!dir.join(format!("{gone}.json")).exists());
        assert!(!dir.join(format!("{gone}.json.tmp")).exists());
        assert!(dir.join(format!("{own}.json")).exists());
        assert!(dir.join("notes.json").exists());
        assert_eq!(client.prune_stale_records(), 0);
        // The live record's pipe does not exist: not connected, and the record stays.
        let err = client
            .call("hello", Value::Null, Duration::from_secs(1))
            .await
            .unwrap_err();
        assert_eq!(err.code(), "NOT_SUPPORTED");
        assert!(dir.join(format!("{own}.json")).exists());
        // A process that cannot be opened runs; only "no such process" is gone.
        assert!(pid_alive(own));
        assert!(pid_alive(4), "the System process");
        assert!(!pid_alive(gone));
        drop(exited);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
