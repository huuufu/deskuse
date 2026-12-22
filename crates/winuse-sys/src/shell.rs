use std::collections::VecDeque;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use dashmap::DashMap;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use uuid::Uuid;
use winuse_common::{UtcTimestamp, WinUseError, WinUseResult};

const MAX_BUFFER_BYTES: usize = 512 * 1024;
const STDIN_WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// RAII Windows Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
/// Every assigned process AND all its descendant processes (including detached children
/// spawned via `Start-Process`) inherit this job and are atomically terminated on
/// emergency stop or when the parent process exits/crashes.
#[cfg(windows)]
pub struct ProcessJob {
    handle: isize,
}

#[cfg(windows)]
unsafe impl Send for ProcessJob {}
#[cfg(windows)]
unsafe impl Sync for ProcessJob {}

#[cfg(windows)]
impl ProcessJob {
    pub fn new() -> Option<Self> {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::JobObjects::{
            CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        };
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .is_err()
            {
                let _ = CloseHandle(job);
                return None;
            }
            Some(Self {
                handle: job.0 as isize,
            })
        }
    }

    pub fn assign_pid(&self, pid: u32) -> bool {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::System::JobObjects::AssignProcessToJobObject;
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };
        unsafe {
            let Ok(proc_handle) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid)
            else {
                return false;
            };
            let ok =
                AssignProcessToJobObject(HANDLE(self.handle as *mut std::ffi::c_void), proc_handle)
                    .is_ok();
            let _ = CloseHandle(proc_handle);
            ok
        }
    }

    pub fn terminate(&self) -> bool {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::TerminateJobObject;
        unsafe { TerminateJobObject(HANDLE(self.handle as *mut std::ffi::c_void), 1).is_ok() }
    }

    /// Query how many live processes remain inside this Job Object (0 means root and all
    /// descendants have already exited cleanly).
    pub fn active_processes(&self) -> Option<u32> {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::{
            JobObjectBasicAccountingInformation, QueryInformationJobObject,
            JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        };
        unsafe {
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            QueryInformationJobObject(
                HANDLE(self.handle as *mut std::ffi::c_void),
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as *mut std::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                None,
            )
            .ok()?;
            Some(info.ActiveProcesses)
        }
    }
}

#[cfg(windows)]
impl Drop for ProcessJob {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        if self.handle != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.handle as *mut std::ffi::c_void));
            }
            self.handle = 0;
        }
    }
}

#[cfg(not(windows))]
pub struct ProcessJob;

#[cfg(not(windows))]
impl ProcessJob {
    pub fn new() -> Option<Self> {
        Some(Self)
    }
    pub fn assign_pid(&self, _pid: u32) -> bool {
        false
    }
    pub fn terminate(&self) -> bool {
        false
    }
    pub fn active_processes(&self) -> Option<u32> {
        Some(0)
    }
}

#[cfg(windows)]
pub fn is_pid_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code).is_ok();
        let _ = CloseHandle(h);
        ok && code == STILL_ACTIVE.0 as u32
    }
}

#[cfg(not(windows))]
pub fn is_pid_alive(_pid: u32) -> bool {
    false
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellSessionInfo {
    pub session_id: String,
    pub command: String,
    pub shell: String,
    pub cwd: Option<String>,
    pub pid: Option<u32>,
    pub started_at: UtcTimestamp,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub buffered_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellReadResult {
    pub session_id: String,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub total_bytes: usize,
    pub offset: usize,
    pub returned_bytes: usize,
    pub output: String,
    pub truncated: bool,
}

#[cfg(windows)]
struct OwnedProcessHandle {
    handle: isize,
}

#[cfg(windows)]
unsafe impl Send for OwnedProcessHandle {}
#[cfg(windows)]
unsafe impl Sync for OwnedProcessHandle {}

#[cfg(windows)]
impl OwnedProcessHandle {
    fn open(pid: u32) -> Option<Self> {
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
        };
        unsafe {
            let h = OpenProcess(
                PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                pid,
            )
            .ok()?;
            Some(Self {
                handle: h.0 as isize,
            })
        }
    }

    fn is_alive(&self) -> bool {
        use windows::Win32::Foundation::{HANDLE, STILL_ACTIVE};
        use windows::Win32::System::Threading::GetExitCodeProcess;
        if self.handle == 0 {
            return false;
        }
        unsafe {
            let mut code = 0u32;
            GetExitCodeProcess(HANDLE(self.handle as *mut std::ffi::c_void), &mut code).is_ok()
                && code == STILL_ACTIVE.0 as u32
        }
    }

    fn terminate(&self) -> bool {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Threading::TerminateProcess;
        if self.handle == 0 {
            return false;
        }
        unsafe { TerminateProcess(HANDLE(self.handle as *mut std::ffi::c_void), 1).is_ok() }
    }
}

#[cfg(windows)]
impl Drop for OwnedProcessHandle {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        if self.handle != 0 {
            unsafe {
                let _ = CloseHandle(HANDLE(self.handle as *mut std::ffi::c_void));
            }
            self.handle = 0;
        }
    }
}

#[cfg(not(windows))]
struct OwnedProcessHandle;

#[cfg(not(windows))]
impl OwnedProcessHandle {
    fn open(_pid: u32) -> Option<Self> {
        None
    }
    fn is_alive(&self) -> bool {
        false
    }
    fn terminate(&self) -> bool {
        false
    }
}

struct ShellSession {
    id: String,
    command: String,
    shell: String,
    cwd: Option<String>,
    pid: Option<u32>,
    started_at: UtcTimestamp,
    running: AtomicBool,
    terminated: AtomicBool,
    exit_code: Mutex<Option<i32>>,
    output: Mutex<VecDeque<u8>>,
    pending_stdin_line: Mutex<String>,
    stdin: tokio::sync::Mutex<Option<ChildStdin>>,
    child: tokio::sync::Mutex<Option<Child>>,
    job: Mutex<Option<ProcessJob>>,
    /// Fallback kernel process handle kept ONLY when `job` could not be attached.
    /// Holding this handle guarantees Windows cannot reuse `pid` until we close it,
    /// eliminating PID-reuse mis-kills on emergency stop or shutdown.
    proc_handle: Mutex<Option<OwnedProcessHandle>>,
}

impl ShellSession {
    /// Release the Job Object of a session whose root has exited, once nothing is left in it, and
    /// mark the session as terminated so that it is never targeted again. False while detached
    /// descendants are alive: an emergency stop kills them through the job, without a bare PID.
    fn let_go_of_empty_job(&self) -> bool {
        let mut job = self.job.lock();
        match job.as_ref().and_then(|j| j.active_processes()) {
            Some(1..) => return false,
            Some(0) => *job = None,
            None => {}
        }
        self.terminated.store(true, Ordering::Release);
        true
    }

    fn append_output(&self, chunk: &[u8]) {
        let mut buf = self.output.lock();
        buf.extend(chunk);
        while buf.len() > MAX_BUFFER_BYTES {
            buf.pop_front();
        }
    }

    fn read_slice(&self, offset: usize, length: usize) -> ShellReadResult {
        self.read_slice_redacted(offset, length, |raw| raw.to_string())
    }

    /// Redact the FULL buffered output BEFORE applying pagination (`offset`/`length`) so a
    /// caller can NEVER reconstruct a runtime secret or PII token by choosing page offsets that
    /// split across the middle of the token.
    fn read_slice_redacted<F>(&self, offset: usize, length: usize, redact: F) -> ShellReadResult
    where
        F: FnOnce(&str) -> String,
    {
        let raw_bytes: Vec<u8> = {
            let buf = self.output.lock();
            buf.iter().copied().collect()
        };
        let raw_text = String::from_utf8_lossy(&raw_bytes);
        let redacted = redact(&raw_text);
        let bytes = redacted.as_bytes();
        let total_bytes = bytes.len();
        let mut start = offset.min(total_bytes);
        while start > 0 && !redacted.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = (start + length.clamp(256, 65536)).min(total_bytes);
        while end < total_bytes && !redacted.is_char_boundary(end) {
            end += 1;
        }
        let text = redacted[start..end].to_string();
        ShellReadResult {
            session_id: self.id.clone(),
            running: self.running.load(Ordering::Acquire),
            exit_code: *self.exit_code.lock(),
            total_bytes,
            offset: start,
            returned_bytes: end - start,
            output: text,
            truncated: end < total_bytes,
        }
    }

    fn info(&self) -> ShellSessionInfo {
        ShellSessionInfo {
            session_id: self.id.clone(),
            command: self.command.clone(),
            shell: self.shell.clone(),
            cwd: self.cwd.clone(),
            pid: self.pid,
            started_at: self.started_at,
            running: self.running.load(Ordering::Acquire),
            exit_code: *self.exit_code.lock(),
            buffered_bytes: self.output.lock().len(),
        }
    }
}

/// Interactive background shell session pool (DesktopCommander + Windows-MCP PowerShell combined).
pub struct ShellManager {
    sessions: DashMap<String, Arc<ShellSession>>,
}

/// A command whose number the caller does not know yet. When the call is dropped now, because the
/// client took it back, nobody could ever end the command, so it ends here.
struct Unanswered(Option<Arc<ShellSession>>);

impl Drop for Unanswered {
    fn drop(&mut self) {
        let runtime = tokio::runtime::Handle::try_current();
        if let (Some(session), Ok(runtime)) = (self.0.take(), runtime) {
            runtime.spawn(async move {
                let _ = ShellManager::terminate_session_inner(&session).await;
            });
        }
    }
}

/// The program that runs a command. Windows PowerShell stands in for a name nobody knows.
pub fn shell_program(shell: Option<&str>) -> &'static str {
    match shell
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "cmd" => "cmd.exe",
        "pwsh" => "pwsh.exe",
        _ => "powershell.exe",
    }
}

impl ShellManager {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            sessions: DashMap::new(),
        })
    }

    /// Execute a command in PowerShell or CMD. Returns immediately once done, or keeps running in background after timeout.
    /// By default `interactive=false` binds stdin to `Stdio::null()` so confirmation prompts never hang and stdin cannot be hijacked.
    pub async fn start_command(
        &self,
        command: &str,
        shell: Option<&str>,
        cwd: Option<&str>,
        timeout_ms: u64,
        interactive: bool,
    ) -> WinUseResult<ShellReadResult> {
        let program = shell_program(shell);
        let mut cmd = match program {
            "cmd.exe" => {
                let mut c = Command::new(program);
                c.args(["/C", &format!("chcp 65001>nul & {command}")]);
                c
            }
            "pwsh.exe" => {
                let mut c = Command::new(program);
                c.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    &format!(
                        "$OutputEncoding=[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); {command}"
                    ),
                ]);
                c
            }
            _ => {
                let mut c = Command::new(program);
                c.args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-Command",
                    &format!(
                        "$OutputEncoding=[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); {command}"
                    ),
                ]);
                c
            }
        };

        if let Some(dir) = cwd {
            if !dir.trim().is_empty() {
                cmd.current_dir(dir);
            }
        }
        if interactive {
            cmd.stdin(Stdio::piped());
        } else {
            cmd.stdin(Stdio::null());
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| WinUseError::Internal(format!("failed starting {program}: {e}")))?;

        let pid = child.id();
        let job = ProcessJob::new().and_then(|j| {
            if let Some(p) = pid {
                if j.assign_pid(p) {
                    return Some(j);
                }
            }
            None
        });
        let proc_handle = if job.is_none() {
            pid.and_then(OwnedProcessHandle::open)
        } else {
            None
        };
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let id = format!("sh_{}", &Uuid::new_v4().to_string()[..8]);
        let session = Arc::new(ShellSession {
            id: id.clone(),
            command: command.to_string(),
            shell: program.trim_end_matches(".exe").to_string(),
            cwd: cwd.map(|s| s.to_string()),
            pid,
            started_at: UtcTimestamp::now(),
            running: AtomicBool::new(true),
            terminated: AtomicBool::new(false),
            exit_code: Mutex::new(None),
            output: Mutex::new(VecDeque::with_capacity(4096)),
            pending_stdin_line: Mutex::new(String::new()),
            stdin: tokio::sync::Mutex::new(stdin),
            child: tokio::sync::Mutex::new(Some(child)),
            job: Mutex::new(job),
            proc_handle: Mutex::new(proc_handle),
        });

        self.sessions.insert(id.clone(), Arc::clone(&session));
        let mut unanswered = Unanswered(Some(Arc::clone(&session)));

        if let Some(out) = stdout {
            let s = Arc::clone(&session);
            tokio::spawn(async move {
                let mut reader = BufReader::new(out);
                let mut line = Vec::new();
                while let Ok(n) = reader.read_until(b'\n', &mut line).await {
                    if n == 0 {
                        break;
                    }
                    s.append_output(&line);
                    line.clear();
                }
            });
        }
        if let Some(err) = stderr {
            let s = Arc::clone(&session);
            tokio::spawn(async move {
                let mut reader = BufReader::new(err);
                let mut line = Vec::new();
                while let Ok(n) = reader.read_until(b'\n', &mut line).await {
                    if n == 0 {
                        break;
                    }
                    s.append_output(&line);
                    line.clear();
                }
            });
        }

        let done_notify = Arc::new(tokio::sync::Notify::new());
        let done_notify_bg = Arc::clone(&done_notify);
        let s_wait = Arc::clone(&session);
        tokio::spawn(async move {
            let mut guard = s_wait.child.lock().await;
            if let Some(ref mut child_proc) = *guard {
                if let Ok(status) = child_proc.wait().await {
                    *s_wait.exit_code.lock() = status.code();
                }
            }
            *guard = None;
            drop(guard);

            s_wait.running.store(false, Ordering::Release);
            // Release fallback process handle after root exited so OS resources are reclaimed.
            *s_wait.proc_handle.lock() = None;

            let mut ended = s_wait.let_go_of_empty_job();
            done_notify_bg.notify_waiters();
            // The console host of a command is in the job as well, and ends a moment later.
            for _ in 0..20 {
                if ended {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
                ended = s_wait.let_go_of_empty_job();
            }
        });

        let wait_dur = Duration::from_millis(timeout_ms.clamp(200, 120_000));
        let _ = tokio::time::timeout(wait_dur, done_notify.notified()).await;
        // Brief flush yield for reader tasks to push final lines.
        tokio::time::sleep(Duration::from_millis(25)).await;

        unanswered.0 = None;
        Ok(session.read_slice(0, 16_384))
    }

    pub fn read_output(
        &self,
        session_id: &str,
        offset: usize,
        length: usize,
    ) -> WinUseResult<ShellReadResult> {
        let sess = self.sessions.get(session_id).ok_or_else(|| {
            WinUseError::InvalidParams(format!("unknown shell session '{session_id}'"))
        })?;
        Ok(sess.read_slice(offset, length))
    }

    /// Read a paginated slice after redacting the entire accumulated buffer so secrets spanning
    /// page boundaries are always scrubbed before slicing.
    pub fn read_output_redacted<F>(
        &self,
        session_id: &str,
        offset: usize,
        length: usize,
        redact: F,
    ) -> WinUseResult<ShellReadResult>
    where
        F: FnOnce(&str) -> String,
    {
        let sess = self.sessions.get(session_id).ok_or_else(|| {
            WinUseError::InvalidParams(format!("unknown shell session '{session_id}'"))
        })?;
        Ok(sess.read_slice_redacted(offset, length, redact))
    }

    /// Preview the combined buffered stdin line + new chunk so policy checks catch chunked bypass attempts.
    pub fn preview_stdin_with(&self, session_id: &str, input: &str) -> WinUseResult<String> {
        let sess = self.sessions.get(session_id).ok_or_else(|| {
            WinUseError::InvalidParams(format!("unknown shell session '{session_id}'"))
        })?;
        let pending = sess.pending_stdin_line.lock();
        let mut combined = String::with_capacity(pending.len() + input.len());
        combined.push_str(&pending);
        combined.push_str(input);
        Ok(combined)
    }

    /// Register an externally spawned interpreter/script PID (e.g. from `launch_app`) inside a
    /// Job Object (or fallback owned process handle) so emergency stop terminates its process tree
    /// safely without ever risking bare-PID reuse kills.
    pub fn track_launched_pid(&self, pid: u32, label: &str) -> String {
        let job = ProcessJob::new().filter(|j| j.assign_pid(pid));
        let proc_handle = if job.is_none() {
            OwnedProcessHandle::open(pid)
        } else {
            None
        };
        let trackable = job.is_some() || proc_handle.is_some();
        let id = format!("app_{}", &Uuid::new_v4().to_string()[..8]);
        let session = Arc::new(ShellSession {
            id: id.clone(),
            command: label.to_string(),
            shell: "launch_app".to_string(),
            cwd: None,
            pid: Some(pid),
            started_at: UtcTimestamp::now(),
            running: AtomicBool::new(trackable),
            terminated: AtomicBool::new(!trackable),
            exit_code: Mutex::new(None),
            output: Mutex::new(VecDeque::new()),
            pending_stdin_line: Mutex::new(String::new()),
            stdin: tokio::sync::Mutex::new(None),
            child: tokio::sync::Mutex::new(None),
            job: Mutex::new(job),
            proc_handle: Mutex::new(proc_handle),
        });
        self.sessions.insert(id.clone(), session);
        id
    }

    pub async fn send_input(&self, session_id: &str, input: &str) -> WinUseResult<()> {
        let sess = self
            .sessions
            .get(session_id)
            .map(|r| Arc::clone(r.value()))
            .ok_or_else(|| {
                WinUseError::InvalidParams(format!("unknown shell session '{session_id}'"))
            })?;
        if sess.terminated.load(Ordering::Acquire) {
            return Err(WinUseError::InvalidParams(
                "shell session has already been terminated".into(),
            ));
        }
        let mut guard = tokio::time::timeout(STDIN_WRITE_TIMEOUT, sess.stdin.lock())
            .await
            .map_err(|_| {
                WinUseError::Timeout(
                    "timed out acquiring stdin lock (process not draining stdin)".into(),
                )
            })?;
        if let Some(ref mut stdin) = *guard {
            let write_fut = async {
                stdin.write_all(input.as_bytes()).await?;
                stdin.flush().await
            };
            tokio::time::timeout(STDIN_WRITE_TIMEOUT, write_fut)
                .await
                .map_err(|_| {
                    WinUseError::Timeout(
                        "timed out writing to shell stdin (pipe buffer full)".into(),
                    )
                })??;
            let mut pending = sess.pending_stdin_line.lock();
            pending.push_str(input);
            if let Some(pos) = pending.rfind(['\n', '\r']) {
                let tail = pending[pos + 1..].to_string();
                *pending = tail;
            }
            if pending.len() > 4096 {
                let keep_from = pending.len() - 4096;
                let mut idx = keep_from;
                while idx < pending.len() && !pending.is_char_boundary(idx) {
                    idx += 1;
                }
                let trimmed = pending[idx..].to_string();
                *pending = trimmed;
            }
            Ok(())
        } else {
            Err(WinUseError::InvalidParams(
                "stdin is closed; pass interactive=true to shell_start when interactive stdin is required".into(),
            ))
        }
    }

    /// Terminate a tracked session using ONLY kernel-owned handles (`ProcessJob` or an open
    /// `OwnedProcessHandle` that prevents Windows PID reuse). NEVER executes bare-PID `taskkill`
    /// on an already-exited session whose handle was closed.
    ///
    /// Returns `Ok(true)` if an active process/job was actually terminated, `Ok(false)` if the
    /// session had already exited cleanly, or `Err` if a live owned process could not be terminated.
    async fn terminate_session_inner(sess: &ShellSession) -> Result<bool, ()> {
        // 1. Terminate Job Object FIRST without touching `sess.stdin` lock.
        //    Job Objects are kernel handles immune to PID reuse and atomically kill the entire
        //    process tree (including detached grandchildren) while breaking any blocked stdin pipe.
        let job_opt = sess.job.lock().take();
        if let Some(job) = job_opt {
            let had_active = job.active_processes().map(|n| n > 0).unwrap_or(true);
            let job_ok = if had_active { job.terminate() } else { true };
            drop(job);
            *sess.proc_handle.lock() = None;
            if let Ok(mut guard) = sess.child.try_lock() {
                if let Some(ref mut child) = *guard {
                    let _ = child.start_kill();
                }
            }
            if let Ok(mut stdin_guard) =
                tokio::time::timeout(Duration::from_millis(150), sess.stdin.lock()).await
            {
                *stdin_guard = None;
            }
            if job_ok {
                sess.running.store(false, Ordering::Release);
                sess.terminated.store(true, Ordering::Release);
                return Ok(had_active);
            }
            tracing::warn!(
                "TerminateJobObject failed for shell session {} (pid={:?})",
                sess.id,
                sess.pid
            );
            return Err(());
        }

        // 2. Fallback when no Job Object was attached: ONLY act if we still hold a live kernel
        //    process handle (which guarantees Windows has NOT reused `sess.pid`).
        let handle_opt = sess.proc_handle.lock().take();
        let mut killed_active = false;
        let mut tree_ok = true;
        if let Some(handle) = handle_opt {
            if handle.is_alive() {
                // While `handle` is still open in our process, `sess.pid` cannot be reused.
                let mut dead = false;
                if let Some(pid) = sess.pid {
                    if let Ok(ok) = kill_pid_tree(pid).await {
                        dead = ok;
                    }
                }
                if !dead && handle.is_alive() {
                    let _ = handle.terminate();
                }
                tree_ok = !handle.is_alive();
                killed_active = true;
            }
            drop(handle);
        } else if sess.running.load(Ordering::Acquire) {
            if let Ok(mut guard) = sess.child.try_lock() {
                if let Some(ref mut child) = *guard {
                    let _ = child.start_kill();
                    killed_active = true;
                }
            }
        }

        // 3. Non-blocking / bounded stdin cleanup (never deadlock on emergency stop).
        if let Ok(mut stdin_guard) =
            tokio::time::timeout(Duration::from_millis(150), sess.stdin.lock()).await
        {
            *stdin_guard = None;
        }

        if tree_ok {
            sess.running.store(false, Ordering::Release);
            sess.terminated.store(true, Ordering::Release);
            Ok(killed_active)
        } else {
            tracing::warn!(
                "Failed to confirm termination of shell session {} (pid={:?})",
                sess.id,
                sess.pid
            );
            Err(())
        }
    }

    pub async fn kill_session(&self, session_id: &str) -> WinUseResult<bool> {
        let sess = self
            .sessions
            .get(session_id)
            .map(|r| Arc::clone(r.value()))
            .ok_or_else(|| {
                WinUseError::InvalidParams(format!("unknown shell session '{session_id}'"))
            })?;
        match Self::terminate_session_inner(&sess).await {
            Ok(_) => Ok(true),
            Err(()) => Err(WinUseError::Internal(format!(
                "failed to terminate shell session '{session_id}' (pid={:?})",
                sess.pid
            ))),
        }
    }

    async fn kill_sessions_matching<F>(&self, pred: F) -> usize
    where
        F: Fn(&ShellSession) -> bool,
    {
        let targets: Vec<Arc<ShellSession>> = self
            .sessions
            .iter()
            .filter(|e| {
                let s = e.value();
                if !pred(s) || s.terminated.load(Ordering::Acquire) {
                    return false;
                }
                s.running.load(Ordering::Acquire)
                    || s.job.lock().is_some()
                    || s.proc_handle.lock().is_some()
            })
            .map(|e| Arc::clone(e.value()))
            .collect();
        let mut set = tokio::task::JoinSet::new();
        for sess in targets {
            set.spawn(async move { Self::terminate_session_inner(&sess).await });
        }
        let mut killed_count = 0usize;
        while let Some(res) = set.join_next().await {
            if matches!(res, Ok(Ok(true))) {
                killed_count += 1;
            }
        }
        killed_count
    }

    /// Terminate EVERY tracked shell & launched-interpreter session tree concurrently
    /// (including sessions whose root exited early after spawning detached grandchildren).
    /// Historical sessions that already exited cleanly with zero remaining job processes
    /// are marked terminated and skipped — never subjected to bare-PID `taskkill`.
    pub async fn kill_all_sessions(&self) -> usize {
        self.kill_sessions_matching(|_| true).await
    }

    /// Terminate only background `shell_start` (`sh_*`) session trees while leaving
    /// separately launched user applications (`app_*`) intact. Used during manual
    /// `HumanTakeover` so background shell loops cannot snoop while preserving user apps.
    pub async fn kill_shell_sessions(&self) -> usize {
        self.kill_sessions_matching(|s| s.id.starts_with("sh_"))
            .await
    }

    pub fn list_sessions(&self) -> Vec<ShellSessionInfo> {
        self.sessions.iter().map(|e| e.value().info()).collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub memory_kb: u64,
}

pub async fn list_system_processes(
    filter: Option<&str>,
    limit: usize,
) -> WinUseResult<Vec<ProcessEntry>> {
    let mut cmd = Command::new("tasklist.exe");
    cmd.args(["/FO", "CSV", "/NH"]);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .await
        .map_err(|e| WinUseError::Internal(format!("tasklist failed: {e}")))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let filter_l = filter.map(|s| s.to_ascii_lowercase());
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for rec in reader.records().flatten() {
        let name = rec.get(0).unwrap_or("").trim().to_string();
        let pid: u32 = rec.get(1).unwrap_or("0").trim().parse().unwrap_or(0);
        let mem_raw = rec.get(4).unwrap_or("0");
        let digits: String = mem_raw.chars().filter(|c| c.is_ascii_digit()).collect();
        let memory_kb: u64 = digits.parse().unwrap_or(0);
        if let Some(ref f) = filter_l {
            if !name.to_ascii_lowercase().contains(f) {
                continue;
            }
        }
        rows.push(ProcessEntry {
            pid,
            name,
            memory_kb,
        });
        if rows.len() >= limit.clamp(1, 500) {
            break;
        }
    }
    Ok(rows)
}

pub async fn kill_pid_tree(pid: u32) -> WinUseResult<bool> {
    if !is_pid_alive(pid) {
        return Ok(true);
    }
    let mut cmd = Command::new("taskkill.exe");
    cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .await
        .map_err(|e| WinUseError::Internal(format!("taskkill failed for pid {pid}: {e}")))?;
    Ok(out.status.success() || !is_pid_alive(pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The person pressed Esc in the client while a command ran. The call was dropped, the
    /// command went on, and nobody had been told its number.
    #[tokio::test]
    async fn a_command_ends_with_the_call_that_started_it() {
        let shell = ShellManager::new();
        let start = shell.start_command("Start-Sleep 30", Some("powershell"), None, 20_000, false);
        let dropped = tokio::time::timeout(Duration::from_millis(1_200), start).await;
        assert!(dropped.is_err(), "it was still running");
        let until = std::time::Instant::now() + Duration::from_secs(5);
        while shell.list_sessions().iter().any(|s| s.running) {
            assert!(std::time::Instant::now() < until, "the command goes on");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // One that has been answered goes on: that is how a server is started.
        let answered = shell
            .start_command("Start-Sleep 30", Some("powershell"), None, 300, false)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        let runs = |id: &str| {
            shell
                .list_sessions()
                .iter()
                .any(|s| s.session_id == id && s.running)
        };
        assert!(runs(&answered.session_id));
        shell.kill_all_sessions().await;
    }

    #[tokio::test]
    async fn runs_powershell_command_and_reads_output() {
        let mgr = ShellManager::new();
        let res = mgr
            .start_command(
                "Write-Output 'WINUSE_RS_OK_123'",
                Some("powershell"),
                None,
                10_000,
                false,
            )
            .await
            .unwrap();
        assert!(
            res.output.contains("WINUSE_RS_OK_123"),
            "output={}",
            res.output
        );
        assert!(!res.running);
        assert_eq!(res.exit_code, Some(0));
    }

    #[tokio::test]
    async fn non_interactive_shell_closes_stdin_and_kill_all_terminates_running_sessions() {
        let mgr = ShellManager::new();
        let res = mgr
            .start_command(
                "Start-Sleep -Seconds 30",
                Some("powershell"),
                None,
                300,
                false,
            )
            .await
            .unwrap();
        assert!(res.running);
        let err = mgr
            .send_input(&res.session_id, "echo hi\r\n")
            .await
            .unwrap_err();
        assert_eq!(err.code(), "INVALID_PARAMS");

        let killed = mgr.kill_all_sessions().await;
        assert!(killed >= 1);
        let after = mgr.read_output(&res.session_id, 0, 1024).unwrap();
        assert!(!after.running);
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn kill_all_terminates_detached_grandchild_even_after_root_exits() {
        let mgr = ShellManager::new();
        let res = mgr
            .start_command(
                "$p = Start-Process -FilePath powershell.exe -ArgumentList '-NoProfile','-Command','Start-Sleep -Seconds 30' -WindowStyle Hidden -PassThru; Write-Output ('CHILD_PID=' + $p.Id)",
                Some("powershell"),
                None,
                10_000,
                false,
            )
            .await
            .unwrap();
        assert!(!res.running, "root shell should have exited immediately");
        let child_pid: u32 = res
            .output
            .lines()
            .find_map(|l| l.trim().strip_prefix("CHILD_PID="))
            .and_then(|s| s.trim().parse().ok())
            .expect("expected CHILD_PID in output");
        assert!(
            is_pid_alive(child_pid),
            "grandchild process should still be alive before kill_all"
        );

        let killed = mgr.kill_all_sessions().await;
        assert!(killed >= 1);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert!(
            !is_pid_alive(child_pid),
            "Job Object termination must kill detached grandchild"
        );
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn kill_all_never_deadlocks_while_stdin_pipe_is_saturated() {
        let mgr = ShellManager::new();
        let res = mgr
            .start_command(
                "Start-Sleep -Seconds 30",
                Some("powershell"),
                None,
                300,
                true,
            )
            .await
            .unwrap();
        assert!(res.running);

        let mgr_w = Arc::clone(&mgr);
        let sid = res.session_id.clone();
        let big_payload = "A".repeat(256 * 1024);
        let writer = tokio::spawn(async move {
            let _ = mgr_w.send_input(&sid, &big_payload).await;
        });
        tokio::time::sleep(Duration::from_millis(120)).await;

        let killed = tokio::time::timeout(Duration::from_secs(4), mgr.kill_all_sessions())
            .await
            .expect("kill_all_sessions must never deadlock on full stdin pipe");
        assert!(killed >= 1);
        let _ = tokio::time::timeout(Duration::from_secs(2), writer).await;
    }

    #[tokio::test]
    async fn completed_session_is_marked_terminated_and_skipped_by_kill_all() {
        let mgr = ShellManager::new();
        let res = mgr
            .start_command("echo pid_reuse_safe_test", Some("cmd"), None, 10_000, false)
            .await
            .unwrap();
        assert!(!res.running);
        assert_eq!(res.exit_code, Some(0));

        // Its console host ends a moment after it, and a busy PC takes its time.
        let marked = async {
            let done = || {
                mgr.sessions
                    .iter()
                    .all(|s| s.terminated.load(Ordering::Acquire))
            };
            while !done() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let marked = tokio::time::timeout(Duration::from_secs(10), marked).await;
        marked.expect("a session that has ended is marked as such");
        let killed = mgr.kill_all_sessions().await;
        assert_eq!(
            killed, 0,
            "cleanly exited historical sessions must never be re-killed (prevents PID reuse mis-kills)"
        );
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn kill_shell_sessions_only_terminates_sh_sessions_and_preserves_launched_apps() {
        let mgr = ShellManager::new();
        let sh = mgr
            .start_command(
                "Start-Sleep -Seconds 30",
                Some("powershell"),
                None,
                300,
                false,
            )
            .await
            .unwrap();
        assert!(sh.session_id.starts_with("sh_"));

        let mut ext = Command::new("powershell.exe");
        ext.args(["-NoProfile", "-Command", "Start-Sleep -Seconds 30"]);
        ext.creation_flags(0x0800_0000);
        let mut child = ext.spawn().unwrap();
        let app_pid = child.id().unwrap();
        let app_sid = mgr.track_launched_pid(app_pid, "test_launched_script");
        assert!(app_sid.starts_with("app_"));

        let killed_shells = mgr.kill_shell_sessions().await;
        assert_eq!(
            killed_shells, 1,
            "only sh_* shell session should be terminated on HumanTakeover"
        );
        assert!(
            is_pid_alive(app_pid),
            "kill_shell_sessions must NOT terminate tracked app_* sessions"
        );

        let killed_all = mgr.kill_all_sessions().await;
        assert_eq!(
            killed_all, 1,
            "kill_all_sessions (EmergencyStop) must terminate remaining app_* sessions"
        );
        let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
        assert!(!is_pid_alive(app_pid));
    }

    #[tokio::test]
    async fn read_output_redacted_prevents_page_boundary_secret_reconstruction() {
        let mgr = ShellManager::new();
        let secret = "wu_super_secret_token_0123456789abcdef99";
        let prefix = "A".repeat(240);
        let cmd = format!("echo {prefix}{secret}_TAIL");
        let started = mgr
            .start_command(&cmd, Some("cmd"), None, 10_000, false)
            .await
            .unwrap();
        let redact = |s: &str| s.replace(secret, "[REDACTED:RUNTIME_SECRET]");

        // Attempt to read two slices centered right across the secret's raw byte offset (240..280).
        let page1 = mgr
            .read_output_redacted(&started.session_id, 0, 256, redact)
            .unwrap();
        let page2 = mgr
            .read_output_redacted(&started.session_id, 256, 256, redact)
            .unwrap();
        let combined = format!("{}{}", page1.output, page2.output);
        assert!(
            !combined.contains(secret)
                && !page1.output.contains("wu_super_secret")
                && !page2.output.contains("abcdef99"),
            "secret must be scrubbed BEFORE slicing across page boundaries; got combined={combined}"
        );
        assert!(
            combined.contains("[REDACTED:RUNTIME_SECRET]"),
            "expected redaction marker in combined output: {combined}"
        );
    }
}
