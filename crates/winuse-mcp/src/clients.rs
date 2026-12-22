//! The AI clients on this PC, and how DeskUse gets into their configuration.
//!
//! Every client has a file of its own for its MCP servers, and wants the same in it: start this
//! program with `serve --stdio`. A path with doubled backslashes in the right place of the
//! right file is where most first steps end, so DeskUse can write it. Only the entry of DeskUse
//! changes, and of that no more than it takes: what a person has added to it stays. Before
//! DeskUse comes into a file, a copy is kept next to it.

use std::ffi::OsStr;
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use winuse_common::{json_with, json_without};

/// The name of the entry in every file.
const ENTRY: &str = "deskuse";
/// Under these names an entry has the address of a server, instead of a program to start.
const ADDRESSES: [&str; 3] = ["url", "httpUrl", "serverUrl"];
/// The words that make this program a server for a client on the same PC.
const SERVING: [&str; 2] = ["serve", "--stdio"];
const CONFIG: &str = "--config";
/// The end of the name of the file as it was before.
const COPY: &str = "before-deskuse";

/// What to do with a program that is not in a place of its own.
pub const TEMPORARY: &str = "This deskuse.exe runs from a temporary folder, which Windows clears. Unpack it into a folder that stays and start it there.";

/// The folders in which the files are.
#[derive(Debug, Clone, Default)]
pub struct Places {
    pub home: PathBuf,
    /// `%APPDATA%`
    pub roaming: PathBuf,
    /// `%LOCALAPPDATA%`
    pub local: PathBuf,
    /// Where programs are looked for.
    pub path: Vec<PathBuf>,
    /// Folders, and a file, that the person has told a client to use instead.
    pub claude_config_dir: Option<PathBuf>,
    pub codex_home: Option<PathBuf>,
    pub copilot_home: Option<PathBuf>,
    pub gemini_home: Option<PathBuf>,
    pub cline_settings: Option<PathBuf>,
}

impl Places {
    /// Those of the person who runs this program.
    pub fn of_this_person() -> Option<Self> {
        let place = |name: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let path = std::env::var_os("PATH").unwrap_or_default();
        Some(Self {
            home: place("USERPROFILE")?,
            roaming: place("APPDATA")?,
            local: place("LOCALAPPDATA")?,
            path: std::env::split_paths(&path).collect(),
            claude_config_dir: place("CLAUDE_CONFIG_DIR"),
            codex_home: place("CODEX_HOME"),
            copilot_home: place("COPILOT_HOME"),
            gemini_home: place("GEMINI_CLI_HOME"),
            cline_settings: place("CLINE_MCP_SETTINGS_PATH"),
        })
    }

    /// A program by its name without the ending.
    fn program(&self, name: &str) -> Option<PathBuf> {
        let own = self.home.join(".local").join("bin");
        let folders = self.path.iter().chain(std::iter::once(&own));
        let files =
            folders.flat_map(|dir| ["exe", "cmd"].map(|end| dir.join(name).with_extension(end)));
        files.into_iter().find(|file| file.is_file())
    }

    fn codex(&self) -> PathBuf {
        let usual = || self.home.join(".codex");
        self.codex_home.clone().unwrap_or_else(usual)
    }

    fn copilot(&self) -> PathBuf {
        let usual = || self.home.join(".copilot");
        self.copilot_home.clone().unwrap_or_else(usual)
    }

    fn gemini_settings(&self) -> PathBuf {
        let home = self.gemini_home.as_ref().unwrap_or(&self.home);
        home.join(r".gemini\settings.json")
    }

    /// Windows gives an app from a package a folder of its own in place of `%APPDATA%`. It is
    /// left behind by an app that is gone, but then without a file in it.
    fn packaged_claude(&self) -> Option<PathBuf> {
        let packages = std::fs::read_dir(self.local.join("Packages")).ok()?;
        let of_claude = packages.flatten().filter(|package| {
            let name = package.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("claude_")
        });
        let mut folders =
            of_claude.map(|package| package.path().join(r"LocalCache\Roaming\Claude"));
        folders.find(|folder| {
            let mut inside = std::fs::read_dir(folder).into_iter().flatten().flatten();
            inside.any(|entry| entry.path().is_file())
        })
    }

    /// The app reads the file in its own folder when it has one there, and the usual one
    /// otherwise.
    fn claude_desktop_config(&self) -> PathBuf {
        const NAME: &str = "claude_desktop_config.json";
        let own = self.packaged_claude().map(|folder| folder.join(NAME));
        own.filter(|file| file.is_file())
            .unwrap_or_else(|| self.roaming.join("Claude").join(NAME))
    }
}

/// How a client keeps its servers.
#[derive(Clone, Copy)]
enum Kind {
    /// In a JSON file under `mcpServers`. With what it wants in an entry besides the command.
    Json(fn(&Places) -> PathBuf, fn() -> Value),
    /// In the `config.toml` of Codex.
    Toml,
    /// Its own command knows best how. Its file is only read.
    ClaudeCode,
}

impl Kind {
    /// Where the servers are in the file.
    fn servers(&self) -> &'static str {
        match self {
            Kind::Toml => "mcp_servers",
            Kind::Json(..) | Kind::ClaudeCode => "mcpServers",
        }
    }

    fn parse(&self, text: &str) -> Result<Value> {
        match self {
            Kind::Toml => codex::parse(text),
            Kind::Json(..) | Kind::ClaudeCode => Ok(serde_json::from_str(object(text))?),
        }
    }
}

/// An AI client that runs on this PC.
#[derive(Clone, Copy)]
pub struct Client {
    pub id: &'static str,
    pub name: &'static str,
    kind: Kind,
    /// Whether it is on this PC.
    is_here: fn(&Places) -> bool,
}

fn nothing() -> Value {
    json!({})
}

const CLIENTS: &[Client] = &[
    Client {
        id: "claude-code",
        name: "Claude Code",
        kind: Kind::ClaudeCode,
        is_here: |p| p.program("claude").is_some(),
    },
    Client {
        id: "claude-desktop",
        name: "Claude Desktop",
        kind: Kind::Json(Places::claude_desktop_config, nothing),
        is_here: |p| p.roaming.join("Claude").is_dir() || p.packaged_claude().is_some(),
    },
    Client {
        id: "codex",
        name: "Codex",
        kind: Kind::Toml,
        is_here: |p| p.codex().is_dir(),
    },
    Client {
        id: "cursor",
        name: "Cursor",
        kind: Kind::Json(
            |p| p.home.join(r".cursor\mcp.json"),
            || json!({"type": "stdio"}),
        ),
        is_here: |p| p.home.join(".cursor").is_dir(),
    },
    Client {
        id: "vscode",
        name: "VS Code (GitHub Copilot)",
        kind: Kind::Json(
            |p| p.copilot().join("mcp-config.json"),
            || json!({"type": "stdio", "tools": ["*"]}),
        ),
        is_here: |p| p.copilot().is_dir() || p.roaming.join(r"Code\User").is_dir(),
    },
    Client {
        id: "gemini-cli",
        name: "Gemini CLI",
        kind: Kind::Json(Places::gemini_settings, nothing),
        is_here: |p| p.gemini_settings().is_file() || p.program("gemini").is_some(),
    },
    Client {
        id: "antigravity",
        name: "Antigravity",
        kind: Kind::Json(|p| p.home.join(r".gemini\config\mcp_config.json"), nothing),
        is_here: |p| p.home.join(r".gemini\config").is_dir(),
    },
    Client {
        id: "cline",
        name: "Cline",
        kind: Kind::Json(
            |p| {
                let usual = || p.home.join(r".cline\data\settings\cline_mcp_settings.json");
                p.cline_settings.clone().unwrap_or_else(usual)
            },
            || json!({"disabled": false, "autoApprove": []}),
        ),
        is_here: |p| p.cline_settings.is_some() || p.home.join(r".cline\data").is_dir(),
    },
];

/// Whether a client knows DeskUse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
    NotAdded,
    /// It starts this program, with whatever other options.
    Added,
    /// It starts another `deskuse.exe`, from an old place for example, or this one without the
    /// words that it needs.
    Moved {
        command: String,
    },
    /// Its entry of this name is something else: another program, or an address.
    Other {
        command: String,
    },
    /// Its file cannot be read, so nothing is written to it either.
    Unreadable {
        why: String,
    },
}

/// A client on this PC, as the person is told about it.
#[derive(Debug, Serialize)]
pub struct Found {
    pub id: &'static str,
    pub name: &'static str,
    /// Where it keeps its servers.
    pub file: PathBuf,
    #[serde(flatten)]
    pub state: State,
    /// It starts this program, but not with the configuration file of this run.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub other_settings: bool,
}

/// Why a client was not changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// Its file has a form that DeskUse does not change.
    ByHand,
    /// This program runs from a folder that does not stay.
    Temporary,
    /// Its own command did not do it.
    ClientRefused,
    /// Another change is running.
    Busy,
    Failed,
}

/// A change that was not made.
#[derive(Debug)]
pub struct NotMade {
    pub problem: Problem,
    /// The reason in a few words of English.
    pub detail: String,
}

impl NotMade {
    pub fn new(problem: Problem, detail: impl Into<String>) -> Self {
        Self {
            problem,
            detail: detail.into(),
        }
    }

    fn by_hand(file: &Path, why: impl fmt::Display) -> Self {
        let detail = format!("{} was not changed: {why}", file.display());
        Self::new(Problem::ByHand, detail)
    }
}

impl From<anyhow::Error> for NotMade {
    fn from(why: anyhow::Error) -> Self {
        Self::new(Problem::Failed, format!("{why:#}"))
    }
}

/// What a client is to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub command: String,
    pub args: Vec<String>,
    /// The program is in the folder for temporary files, where Explorer puts one that is
    /// started out of a zip. Windows clears that folder, and every client would lose DeskUse.
    pub temporary: bool,
}

impl Start {
    /// This program, over stdio, with the configuration file of this run if it is not the usual.
    pub fn this_program(config: Option<&Path>) -> Result<Self> {
        let program = std::env::current_exe().context("locating deskuse.exe")?;
        let mut args = SERVING.map(String::from).to_vec();
        if let Some(config) = config {
            args.push(CONFIG.into());
            args.push(std::path::absolute(config)?.display().to_string());
        }
        Ok(Self {
            temporary: is_below(&program, &std::env::temp_dir()),
            command: program.display().to_string(),
            args,
        })
    }

    /// The file with the settings that it names, if it does.
    fn config(&self) -> Option<&str> {
        config_in(&self.args)
    }

    /// The arguments of an entry with what they need for this: the words that make it a server,
    /// and the file with the settings when one is asked for. The other options stay.
    fn on(&self, args: &[String]) -> Vec<String> {
        let mut args = match serves(args) {
            true => args.to_vec(),
            false => serving(args),
        };
        let Some(config) = self.config() else {
            return args;
        };
        let named = |arg: &String| arg == CONFIG || arg.starts_with(&format!("{CONFIG}="));
        let at = args.iter().position(named).unwrap_or(args.len());
        // Its value can stand in the same argument or in the next one.
        let end = args.len().min(match args.get(at) {
            Some(arg) if arg == CONFIG => at + 2,
            _ => at + 1,
        });
        args.splice(at..end, [CONFIG.to_string(), config.to_string()]);
        args
    }

    /// What it means for DeskUse that a client starts `command` with `args`.
    fn compare(&self, places: &Places, command: &str, args: &[String]) -> State {
        // A script of this name is something that the person has made.
        let program = |path: &str| {
            let path = Path::new(path.trim());
            let runs = |end: &OsStr| end.eq_ignore_ascii_case("exe");
            let name = path
                .file_stem()
                .filter(|_| path.extension().is_none_or(runs));
            name.map(|name| name.to_string_lossy().to_ascii_lowercase())
        };
        let mut command = command.to_string();
        let name = program(&command);
        if name.as_deref() != Some(ENTRY) && (name.is_none() || name != program(&self.command)) {
            return State::Other { command };
        }
        if let Some(task) = subcommand(args).filter(|task| *task != SERVING[0]) {
            command += &format!(" {task}");
            return State::Other { command };
        }
        match (self.is_this(places, &command), serves(args)) {
            (true, true) => State::Added,
            (true, false) => State::Moved {
                command: [&[command], args].concat().join(" "),
            },
            (false, _) => State::Moved { command },
        }
    }

    /// Whether `command` is this program, however it is written.
    fn is_this(&self, places: &Places, command: &str) -> bool {
        let command = command.trim().replace('/', "\\");
        if command.eq_ignore_ascii_case(&self.command) {
            return true;
        }
        // To look at a file on another PC can take a long time.
        if command.starts_with(r"\\") {
            return false;
        }
        let file = match command.contains('\\') {
            true => Some(PathBuf::from(&command)),
            false => places.program(&command),
        };
        let real = |file: &Path| std::fs::canonicalize(file).ok();
        let file = file.and_then(|file| real(&file));
        file.is_some() && file == real(Path::new(&self.command))
    }
}

/// The file with settings that some arguments name, in the same one or in the next one.
fn config_in(args: &[String]) -> Option<&str> {
    let with_value =
        |arg: &'_ String| arg.starts_with(CONFIG) && arg[CONFIG.len()..].starts_with('=');
    let at = args
        .iter()
        .position(|arg| arg == CONFIG || with_value(arg))?;
    match args[at].split_once('=') {
        Some((_, file)) => Some(file),
        None => args.get(at + 1).map(String::as_str),
    }
}

/// Whether two paths name one file, however they are written.
fn is_same_file(one: &str, other: &str) -> bool {
    let plain = |path: &str| path.trim().replace('/', "\\").to_lowercase();
    let (one, other) = (plain(one), plain(other));
    if one == other {
        return true;
    }
    // To look at a file on another PC can take a long time.
    let is_here = |path: &str| !path.starts_with(r"\\");
    let real = |path: &str| std::fs::canonicalize(path).ok();
    is_here(&one) && is_here(&other) && real(&one).is_some_and(|one| Some(one) == real(&other))
}

/// What `deskuse.exe` is to do with these arguments.
fn subcommand(args: &[String]) -> Option<&str> {
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            CONFIG | "--lang" => drop(args.next()),
            option if option.starts_with('-') => {}
            task => return Some(task),
        }
    }
    None
}

fn serves(args: &[String]) -> bool {
    SERVING
        .iter()
        .all(|word| args.iter().any(|arg| arg == word))
}

/// `args` with the words that are missing. The other options stay.
fn serving(args: &[String]) -> Vec<String> {
    let others = args.iter().filter(|arg| !SERVING.contains(&arg.as_str()));
    let words = SERVING.map(String::from).into_iter();
    words.chain(others.cloned()).collect()
}

/// Whether a file is somewhere in a folder, whatever names Windows has for the two.
fn is_below(file: &Path, folder: &Path) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    real(file).starts_with(real(folder))
}

impl Client {
    pub fn by_id(id: &str) -> Option<&'static Self> {
        let id = id.trim().to_ascii_lowercase();
        CLIENTS.iter().find(|client| client.id == id)
    }

    /// The names that `by_id` knows.
    pub fn ids() -> impl Iterator<Item = &'static str> {
        CLIENTS.iter().map(|client| client.id)
    }

    fn file(&self, places: &Places) -> PathBuf {
        match self.kind {
            Kind::Json(file, _) => file(places),
            Kind::Toml => places.codex().join("config.toml"),
            Kind::ClaudeCode => {
                let folder = places.claude_config_dir.as_ref().unwrap_or(&places.home);
                folder.join(".claude.json")
            }
        }
    }

    fn parsed(&self, places: &Places) -> Result<Value> {
        self.kind.parse(without_mark(&read(&self.file(places))?))
    }

    /// Whether `start` names a file with settings, and the entry of this client another one or
    /// none.
    pub fn has_other_settings(&self, places: &Places, start: &Start) -> bool {
        let Some(wanted) = start.config() else {
            return false;
        };
        let args = self.parsed(places);
        let args = args.map(|all| args_of(&all[self.kind.servers()][ENTRY]));
        args.is_ok_and(|args| !config_in(&args).is_some_and(|it| is_same_file(it, wanted)))
    }

    pub fn state(&self, places: &Places, start: &Start) -> State {
        match self.parsed(places) {
            Ok(all) => self.state_in(&all, places, start),
            Err(why) => State::Unreadable {
                why: format!("{why:#}"),
            },
        }
    }

    fn state_in(&self, all: &Value, places: &Places, start: &Start) -> State {
        let entry = &all[self.kind.servers()][ENTRY];
        if entry.is_null() {
            return State::NotAdded;
        }
        let text = |name: &str| entry[name].as_str().filter(|text| !text.is_empty());
        // With an address it is a server somewhere else, whatever else it has.
        let address = ADDRESSES.iter().find_map(|name| text(name));
        match (address, text("command")) {
            (None, Some(command)) => start.compare(places, command, &args_of(entry)),
            (address, _) => State::Other {
                command: address.unwrap_or("?").to_string(),
            },
        }
    }

    /// Have this client start this program. What was there tells how: nothing happens to an
    /// entry that does so already, one that starts another `deskuse.exe` gets the new place and
    /// keeps the rest, and one that is something else is replaced. A file with settings that
    /// `start` names gets into the entry in any case. The answer is what was there.
    pub fn connect(&self, places: &Places, start: &Start) -> Result<State, NotMade> {
        if start.temporary {
            return Err(NotMade::new(Problem::Temporary, TEMPORARY));
        }
        let before = self.state(places, start);
        match (&before, self.kind) {
            (State::Added, _) if !self.has_other_settings(places, start) => return Ok(before),
            (_, Kind::ClaudeCode) => self.tell_claude(places, start, &before)?,
            (State::Added | State::Moved { .. }, _) => {
                self.change(places, start, &before, State::Added, |text| {
                    self.with_place(text, start)
                })?
            }
            (_, Kind::Toml) => self.change(places, start, &before, State::Added, |text| {
                codex::with(text, start)
            })?,
            (_, Kind::Json(_, besides)) => {
                let mut entry = besides();
                entry["command"] = json!(start.command);
                entry["args"] = json!(start.args);
                let path = [self.kind.servers(), ENTRY];
                self.change(places, start, &before, State::Added, |text| {
                    let end = if text.trim().is_empty() { "\n" } else { "" };
                    Ok(json_with(object(text), &path, &entry)? + end)
                })?;
            }
        }
        self.is_now(State::Added, places, start).map(|()| before)
    }

    /// Take DeskUse out of this client. The answer is what was there.
    pub fn disconnect(&self, places: &Places, start: &Start) -> Result<State, NotMade> {
        let before = self.state(places, start);
        match (&before, self.kind) {
            (State::NotAdded, _) => return Ok(before),
            (State::Unreadable { why }, Kind::ClaudeCode) => {
                return Err(NotMade::by_hand(&self.file(places), why));
            }
            (_, Kind::ClaudeCode) => {
                run_claude(places, &["mcp", "remove", "--scope", "user", ENTRY])?;
            }
            (_, Kind::Toml) => {
                self.change(places, start, &before, State::NotAdded, codex::without)?;
            }
            (_, Kind::Json(..)) => {
                let path = [self.kind.servers(), ENTRY];
                self.change(places, start, &before, State::NotAdded, |text| {
                    let without = json_without(object(text), &path)?;
                    Ok(without.unwrap_or_else(|| text.to_string()))
                })?;
            }
        }
        self.is_now(State::NotAdded, places, start).map(|()| before)
    }

    /// The file with another place of the program in the entry, and nothing else.
    fn with_place(&self, text: &str, start: &Start) -> Result<String> {
        let all = self.kind.parse(text)?;
        let args = args_of(&all[self.kind.servers()][ENTRY]);
        let args = Some(start.on(&args)).filter(|new| *new != args);
        if let Kind::Toml = self.kind {
            return codex::with_place(text, &start.command, args.as_deref());
        }
        let place = |name| [self.kind.servers(), ENTRY, name];
        let mut new = json_with(text, &place("command"), &json!(start.command))?;
        if let Some(args) = args {
            new = json_with(&new, &place("args"), &json!(args))?;
        }
        Ok(new)
    }

    /// Write what `edit` makes of the file. Nothing is written unless the result can be read
    /// again, has what is `wanted`, and differs in the entry of DeskUse only.
    fn change(
        &self,
        places: &Places,
        start: &Start,
        before: &State,
        wanted: State,
        edit: impl FnOnce(&str) -> Result<String>,
    ) -> Result<(), NotMade> {
        let file = self.file(places);
        let whole = read(&file)?;
        let old = without_mark(&whole);
        let new = edit(old).and_then(|new| {
            let (was, is) = (self.kind.parse(old)?, self.kind.parse(&new)?);
            let right = self.state_in(&is, places, start) == wanted;
            if !right || others(was, self.kind.servers()) != others(is, self.kind.servers()) {
                bail!("it lists the servers in a form that DeskUse does not change");
            }
            Ok(new)
        });
        let new = new.map_err(|why| NotMade::by_hand(&file, format!("{why:#}")))?;
        if new == old {
            return Ok(());
        }
        // The file may be a link to one in another folder, and has to stay that.
        let file = std::fs::canonicalize(&file).unwrap_or(file);
        let mut goes = wanted == State::NotAdded || matches!(before, State::Other { .. });
        if matches!(self.kind, Kind::Toml) {
            // A list of arguments is written anew, without the comments in it.
            let comments =
                |text: &str| codex::written(text).map_or(0, |it| it.matches('#').count());
            goes |= comments(&new) < comments(old);
        }
        if let Copy::To(copy) = self.copy_of(&file, old, start, goes) {
            if !old.trim().is_empty() {
                keep(&copy, &whole)?;
            }
        }
        let mark = &whole[..whole.len() - old.len()];
        Ok(write(&file, &[mark, &new].concat())?)
    }

    /// Whether a copy of the file is needed before it is changed, and where that goes. What a
    /// person has written into the entry is in no other place, so it has to be in a copy before
    /// the entry goes. No copy takes the place of another one that has something of theirs.
    fn copy_of(&self, file: &Path, text: &str, start: &Start, goes: bool) -> Copy {
        let entry = |text: &str| {
            let text = without_mark(text);
            let all = self.kind.parse(text).unwrap_or_default();
            // Comments are only in what is written.
            let written = match self.kind {
                Kind::Toml => codex::written(text).unwrap_or_default(),
                _ => String::new(),
            };
            (all[self.kind.servers()][ENTRY].clone(), written)
        };
        let theirs = entry(text);
        let is_worth_it =
            goes && !(self.is_as_written(&theirs.0, start) && !theirs.1.contains('#'));
        for n in 1.. {
            let place = match n {
                1 => beside(file, COPY),
                n => beside(file, &format!("{COPY}-{n}")),
            };
            let Ok(there) = std::fs::read_to_string(&place) else {
                return match n == 1 || is_worth_it {
                    true => Copy::To(place),
                    false => Copy::NotNeeded,
                };
            };
            let there = entry(&there);
            if there == theirs && !theirs.0.is_null() {
                return Copy::There(place);
            }
            // Only an entry is added, and the copy has something that may be nowhere else.
            if theirs.0.is_null() {
                return Copy::NotNeeded;
            }
            if !is_worth_it {
                return Copy::NotNeeded;
            }
        }
        Copy::NotNeeded
    }

    /// Whether an entry has nothing in it but what `connect` writes itself.
    fn is_as_written(&self, entry: &Value, start: &Start) -> bool {
        let mut own = match self.kind {
            Kind::Json(_, besides) => besides(),
            Kind::Toml => json!({ "tool_timeout_sec": codex::TOOL_TIMEOUT_SEC }),
            Kind::ClaudeCode => nothing(),
        };
        own["command"] = entry["command"].clone();
        own["args"] = json!(start.args);
        *entry == own
    }

    fn is_now(&self, wanted: State, places: &Places, start: &Start) -> Result<(), NotMade> {
        match self.state(places, start) {
            now if now == wanted => Ok(()),
            now => {
                let file = self.file(places);
                Err(anyhow!("{} did not take it: {now:?}", file.display()).into())
            }
        }
    }

    /// Claude Code has a command to add an entry and one to remove it, but none to change it.
    /// When the new entry does not get in, the old one is put back.
    fn tell_claude(&self, places: &Places, start: &Start, before: &State) -> Result<(), NotMade> {
        let file = self.file(places);
        let text = read(&file)?;
        let add_json = |entry: &Value| {
            let entry = entry.to_string();
            run_claude(
                places,
                &["mcp", "add-json", "--scope", "user", ENTRY, &entry],
            )
        };
        let add = || {
            const ADD: [&str; 8] = [
                "mcp",
                "add",
                "--transport",
                "stdio",
                "--scope",
                "user",
                ENTRY,
                "--",
            ];
            let args = start.args.iter().map(String::as_str);
            let own = std::iter::once(start.command.as_str()).chain(args);
            run_claude(places, &ADD.into_iter().chain(own).collect::<Vec<_>>())
        };
        let all = self.kind.parse(without_mark(&text));
        let all = all.map_err(|why| NotMade::by_hand(&file, format!("{why:#}")))?;
        let old = &all[self.kind.servers()][ENTRY];
        if *before == State::NotAdded {
            return add();
        }
        run_claude(places, &["mcp", "remove", "--scope", "user", ENTRY])?;
        let added = match before {
            State::Added | State::Moved { .. } => {
                let mut entry = old.clone();
                entry["command"] = json!(start.command);
                entry["args"] = json!(start.on(&args_of(old)));
                add_json(&entry)
            }
            _ => add(),
        };
        let Err(mut why) = added else {
            return Ok(());
        };
        // One that took too long may have done it all the same.
        if self.state(places, start) == State::Added {
            return Ok(());
        }
        if add_json(old).is_err() {
            let copy = match self.copy_of(&file, without_mark(&text), start, true) {
                Copy::To(place) => keep(&place, &text).map(|()| Some(place))?,
                Copy::There(place) => Some(place),
                Copy::NotNeeded => None,
            };
            if let Some(copy) = copy {
                why.detail += &format!("; the entry from before is in {}", copy.display());
            }
        }
        Err(why)
    }
}

/// Run the command of Claude Code for the person whose places these are.
fn run_claude(places: &Places, args: &[&str]) -> Result<(), NotMade> {
    const LONGEST: Duration = Duration::from_secs(30);
    let refused = |detail: String| Err(NotMade::new(Problem::ClientRefused, detail));
    let what = format!("claude {}", args[..2].join(" "));
    let program = places
        .program("claude")
        .context("the command 'claude' was not found")?;
    let (mut said, says) = std::io::pipe().context("a pipe for its words")?;
    let mut command = Command::new(&program);
    command
        .args(args)
        .env("USERPROFILE", &places.home)
        .stdin(std::process::Stdio::null())
        .stdout(says.try_clone().context("a pipe for its words")?)
        .stderr(says);
    if let Some(folder) = &places.claude_config_dir {
        command.env("CLAUDE_CONFIG_DIR", folder);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let child = command.spawn();
    // It holds the other end of the pipe, which would never come to its end.
    drop(command);
    let mut child = child.with_context(|| format!("starting {}", program.display()))?;
    let (tell, told) = mpsc::channel();
    std::thread::spawn(move || {
        let mut words = Vec::new();
        let _ = said.read_to_end(&mut words);
        let _ = tell.send(words);
    });
    let until = Instant::now() + LONGEST;
    let status = loop {
        match child.try_wait().context("waiting for claude")? {
            Some(status) => break status,
            None if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            None => {
                let _ = child.kill();
                return refused(format!("'{what}' did not finish in {LONGEST:?}"));
            }
        }
    };
    if status.success() {
        return Ok(());
    }
    // A program that it has started may still hold the pipe.
    let words = told
        .recv_timeout(Duration::from_secs(1))
        .unwrap_or_default();
    let words = String::from_utf8_lossy(&words);
    let last = words.lines().map(str::trim).rfind(|line| !line.is_empty());
    refused(match last {
        Some(line) => line.chars().take(300).collect(),
        None => format!("'{what}' failed ({status})"),
    })
}

/// The clients on this PC, and whether they know DeskUse.
pub fn found(places: &Places, start: &Start) -> Vec<Found> {
    let here = CLIENTS.iter().filter(|client| (client.is_here)(places));
    here.map(|client| {
        let state = client.state(places, start);
        Found {
            id: client.id,
            name: client.name,
            file: client.file(places),
            other_settings: state == State::Added && client.has_other_settings(places, start),
            state,
        }
    })
    .collect()
}

/// A file that is not there is an empty one.
fn read(file: &Path) -> Result<String> {
    match std::fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e).with_context(|| format!("reading {}", file.display())),
    }
}

/// Some editors put a mark in front of the text. It is not part of it, and stays in the file.
fn without_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// An empty file stands for an empty object.
fn object(text: &str) -> &str {
    match text.trim().is_empty() {
        true => "{}",
        false => text,
    }
}

fn args_of(entry: &Value) -> Vec<String> {
    let args = entry["args"].as_array().into_iter().flatten();
    args.filter_map(|arg| arg.as_str().map(str::to_string))
        .collect()
}

/// What a file says besides the entry of DeskUse.
fn others(mut all: Value, servers: &str) -> Value {
    let list = all.get_mut(servers).and_then(Value::as_object_mut);
    let empty = list.is_some_and(|list| {
        list.remove(ENTRY);
        list.is_empty()
    });
    if let (true, Some(all)) = (empty, all.as_object_mut()) {
        all.remove(servers);
    }
    all
}

fn beside(file: &Path, end: &str) -> PathBuf {
    let name = file.file_name().and_then(OsStr::to_str).unwrap_or("config");
    file.with_file_name(format!("{name}.{end}"))
}

/// What becomes of a file before it is changed, see [`Client::copy_of`].
enum Copy {
    To(PathBuf),
    /// This one says the same about the entry.
    There(PathBuf),
    NotNeeded,
}

fn keep(copy: &Path, text: &str) -> Result<()> {
    std::fs::write(copy, text).with_context(|| format!("writing {}", copy.display()))
}

/// Nobody ever reads half of the new text.
fn write(file: &Path, text: &str) -> Result<()> {
    let folder = file.parent().context("a file in a folder")?;
    std::fs::create_dir_all(folder).with_context(|| format!("making {}", folder.display()))?;
    let draft = beside(file, "deskuse-tmp");
    let written = std::fs::write(&draft, text).and_then(|()| std::fs::rename(&draft, file));
    if written.is_err() {
        let _ = std::fs::remove_file(&draft);
    }
    written.with_context(|| format!("writing {}", file.display()))
}

/// The `config.toml` of Codex. The file belongs to the person: the parser tells where the entry
/// of DeskUse is, and only those letters of the text are touched. To write the file anew from
/// what was parsed would change line ends and the order of some keys.
mod codex {
    use std::ops::Range;

    use toml_edit::{Document, Item, Key, Table, TableLike, Value as Toml};

    use super::*;

    const SERVERS: &str = "mcp_servers";
    /// A batch, or a call that waits for the person, can take longer than a minute.
    pub const TOOL_TIMEOUT_SEC: u32 = 120;

    fn document(text: &str) -> Result<Document<&str>> {
        Document::parse(text).map_err(|why| {
            let at = why.span().map_or(0, |span| span.start);
            let line = text[..at].matches('\n').count() + 1;
            anyhow!("{} in line {line}", why.message())
        })
    }

    /// The same as JSON, for a look at what it says.
    pub fn parse(text: &str) -> Result<Value> {
        fn item(from: &Item) -> Value {
            match from {
                Item::None => Value::Null,
                Item::Value(one) => value(one),
                Item::Table(table) => object(table),
                Item::ArrayOfTables(tables) => tables.iter().map(|one| object(one)).collect(),
            }
        }
        fn object(from: &dyn TableLike) -> Value {
            let members = from.iter().map(|(name, one)| (name.to_string(), item(one)));
            Value::Object(members.collect())
        }
        fn value(from: &Toml) -> Value {
            match from {
                Toml::String(text) => json!(text.value()),
                Toml::Integer(number) => json!(number.value()),
                Toml::Float(number) => json!(number.value().to_string()),
                Toml::Boolean(yes) => json!(yes.value()),
                Toml::Datetime(at) => json!(at.value().to_string()),
                Toml::Array(all) => all.iter().map(value).collect(),
                Toml::InlineTable(table) => object(table),
            }
        }
        Ok(object(document(text)?.as_table()))
    }

    fn line_end(text: &str) -> &'static str {
        match text.contains("\r\n") {
            true => "\r\n",
            false => "\n",
        }
    }

    /// The place of whole lines, with the end of the last one.
    fn lines(text: &str, part: Range<usize>) -> Range<usize> {
        let start = text[..part.start].rfind('\n').map_or(0, |at| at + 1);
        let end = text[part.end..].find('\n');
        start..end.map_or(text.len(), |at| part.end + at + 1)
    }

    /// In single quotes everything stands for itself.
    fn quoted(text: &str) -> String {
        match text.contains(|c: char| c == '\'' || c.is_control()) {
            true => json!(text).to_string(),
            false => format!("'{text}'"),
        }
    }

    fn list(args: &[String]) -> String {
        let args: Vec<_> = args.iter().map(|arg| json!(arg).to_string()).collect();
        format!("[{}]", args.join(", "))
    }

    /// With a table of its own at the end, in place of what is there under the name.
    pub fn with(text: &str, start: &Start) -> Result<String> {
        let mut new = without(text)?;
        let end = line_end(text);
        if !new.is_empty() && !new.ends_with('\n') {
            new += end;
        }
        if new
            .lines()
            .last()
            .is_some_and(|line| !line.trim().is_empty())
        {
            new += end;
        }
        let ours = [
            format!("[{SERVERS}.{ENTRY}]"),
            format!("command = {}", quoted(&start.command)),
            format!("args = {}", list(&start.args)),
            format!("tool_timeout_sec = {TOOL_TIMEOUT_SEC}"),
        ];
        Ok(ours.iter().fold(new, |new, line| new + line + end))
    }

    /// With another program in the entry, and other arguments when it needs them.
    pub fn with_place(text: &str, command: &str, args: Option<&[String]>) -> Result<String> {
        let document = document(text)?;
        let entry = document.get(SERVERS).and_then(|all| all.get(ENTRY));
        let entry = entry.and_then(Item::as_table_like).context("no entry")?;
        let place = |name: &str| -> Option<(Range<usize>, Range<usize>)> {
            let (key, value) = entry.get_key_value(name)?;
            Some((key.span()?, value.span()?))
        };
        let (key, value) = place("command").context("no command")?;
        let mut changes = vec![(value.clone(), quoted(command))];
        if let Some(args) = args {
            changes.push(match place("args") {
                Some((_, value)) => (value, list(args)),
                None if document[SERVERS][ENTRY].is_inline_table() => {
                    (value.end..value.end, format!(", args = {}", list(args)))
                }
                None => {
                    // A line like that of the command, which may name the table as well.
                    let line = lines(text, key.start..value.end);
                    let front = &text[line.start..key.start];
                    let end = line_end(text);
                    let ended = text[line.clone()].ends_with('\n');
                    let gap = if ended { "" } else { end };
                    let new = format!("{gap}{front}args = {}{end}", list(args));
                    (line.end..line.end, new)
                }
            });
        }
        changes.sort_by_key(|(place, _)| std::cmp::Reverse(place.start));
        let mut new = text.to_string();
        for (place, with) in changes {
            new.replace_range(place, &with);
        }
        Ok(new)
    }

    /// The lines of the entry and of every table below it, wherever they are, with the comments
    /// between them.
    fn lines_of_entry(text: &str) -> Result<Vec<Range<usize>>> {
        let document = document(text)?;
        let mut gone = Vec::new();
        if let Some(servers) = document.get(SERVERS).and_then(Item::as_table) {
            if let Some((key, entry)) = servers.get_key_value(ENTRY) {
                collect(key, entry, &mut gone);
            }
        }
        let mut gone: Vec<_> = gone.into_iter().map(|part| lines(text, part)).collect();
        gone.sort_by_key(|part| part.start);
        // The lines of one table lie in each other.
        gone.dedup_by(|next, last| {
            let within = next.start <= last.end;
            if within {
                last.end = last.end.max(next.end);
            }
            within
        });
        Ok(gone)
    }

    /// What the entry says, as it is written.
    pub fn written(text: &str) -> Result<String> {
        let lines = lines_of_entry(text)?.into_iter();
        Ok(lines.map(|part| &text[part]).collect())
    }

    /// Without the entry. Comments stay, except for those between the lines that go.
    pub fn without(text: &str) -> Result<String> {
        let gone = lines_of_entry(text)?;
        let blank = |line: &str| line.trim().is_empty();
        let mut new = String::new();
        let mut at = 0;
        for part in gone {
            new += &text[at..part.start];
            at = part.end;
            // Where an empty line is left on both sides of it, one of them goes along.
            let next = text[at..].split_inclusive('\n').next().unwrap_or("");
            let last = new.split_inclusive('\n').next_back().unwrap_or("");
            match (blank(last), blank(next)) {
                (true, true) if new.is_empty() => at += next.len(),
                (true, true) => new.truncate(new.len() - last.len()),
                _ => {}
            }
        }
        Ok(new + &text[at..])
    }

    /// The places of what an entry is made of: a value with its key, a table from its head to
    /// its last value.
    fn collect(key: &Key, item: &Item, places: &mut Vec<Range<usize>>) {
        match item {
            Item::None => {}
            Item::Value(value) => {
                let place = key.span().zip(value.span());
                places.extend(place.map(|(key, value)| key.start..value.end));
            }
            Item::Table(table) => collect_table(table, places),
            Item::ArrayOfTables(tables) => {
                for table in tables {
                    collect_table(table, places);
                }
            }
        }
    }

    fn collect_table(table: &Table, places: &mut Vec<Range<usize>>) {
        // One without a head is there because something below it is.
        if let (false, Some(head)) = (table.is_implicit(), table.span()) {
            let values = table.get_values().into_iter();
            let ends = values.filter_map(|(_, value)| Some(value.span()?.end));
            places.push(head.start..ends.max().unwrap_or(head.end));
        }
        for (name, item) in table {
            if let Some(key) = table.key(name) {
                collect(key, item, places);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A home folder that belongs to nobody.
    struct Home(Places);

    impl Home {
        fn new(what: &str) -> Self {
            let home =
                std::env::temp_dir().join(format!("deskuse-{what}-{}", uuid::Uuid::new_v4()));
            Self(Places {
                roaming: home.join("roaming"),
                local: home.join("local"),
                path: vec![home.join("bin")],
                home,
                ..Places::default()
            })
        }

        fn file(&self, path: &str, text: &str) -> PathBuf {
            let file = self.0.home.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            file
        }

        fn text(&self, path: &str) -> String {
            std::fs::read_to_string(self.0.home.join(path)).unwrap()
        }

        fn state(&self, id: &str) -> State {
            Client::by_id(id).unwrap().state(&self.0, &start())
        }

        fn connect(&self, id: &str) -> Result<State, NotMade> {
            Client::by_id(id).unwrap().connect(&self.0, &start())
        }

        fn disconnect(&self, id: &str) -> Result<State, NotMade> {
            Client::by_id(id).unwrap().disconnect(&self.0, &start())
        }

        /// What connecting Codex makes of a `config.toml`.
        fn codex(&self, text: &str) -> (State, String) {
            self.file(CODEX, text);
            let before = self.connect("codex").unwrap();
            (before, self.text(CODEX))
        }

        fn without_codex(&self, text: &str) -> String {
            self.file(CODEX, text);
            self.disconnect("codex").unwrap();
            self.text(CODEX)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0.home);
        }
    }

    const CODEX: &str = r".codex\config.toml";
    const CURSOR: &str = r".cursor\mcp.json";
    const PROGRAM: &str = r"C:\Tools\deskuse\deskuse.exe";
    const OLD: &str = r"D:\old\deskuse.exe";
    const TABLE: &str = "[mcp_servers.deskuse]\ncommand = 'C:\\Tools\\deskuse\\deskuse.exe'\nargs = [\"serve\", \"--stdio\"]\ntool_timeout_sec = 120\n";

    fn start() -> Start {
        Start {
            command: PROGRAM.into(),
            args: vec!["serve".into(), "--stdio".into()],
            temporary: false,
        }
    }

    fn moved(command: &str) -> State {
        State::Moved {
            command: command.into(),
        }
    }

    fn other(command: &str) -> State {
        State::Other {
            command: command.into(),
        }
    }

    #[test]
    fn a_client_is_offered_when_it_is_there() {
        let home = Home::new("found");
        assert!(found(&home.0, &start()).is_empty());
        home.file(r".cursor\argv.json", "{}");
        home.file(r"roaming\Claude\config.json", "{}");
        home.file(r"bin\gemini.cmd", "");
        let ids: Vec<_> = found(&home.0, &start()).iter().map(|f| f.id).collect();
        assert_eq!(ids, ["claude-desktop", "cursor", "gemini-cli"]);
    }

    #[test]
    fn an_entry_goes_into_the_file_and_everything_else_stays() {
        let home = Home::new("json");
        let theirs = "\u{feff}{\r\n  \"mcpServers\": {\r\n    \"other\": { \"url\": \"https://x.example\" }\r\n  },\r\n  \"theme\": \"dark\"\r\n}\r\n";
        let file = home.file(r".cursor\mcp.json", theirs);
        assert!(Client::by_id(" Cursor ").is_some());
        assert_eq!(home.state("cursor"), State::NotAdded);
        assert_eq!(home.connect("cursor").unwrap(), State::NotAdded);
        assert_eq!(home.state("cursor"), State::Added);
        let text = home.text(r".cursor\mcp.json");
        let all: Value = serde_json::from_str(without_mark(&text)).unwrap();
        assert_eq!(
            all["mcpServers"]["deskuse"],
            json!({"type": "stdio", "command": PROGRAM, "args": ["serve", "--stdio"]})
        );
        assert!(
            text.contains("\"other\": { \"url\": \"https://x.example\" }"),
            "{text}"
        );
        let before = file.with_file_name("mcp.json.before-deskuse");
        assert_eq!(std::fs::read_to_string(before).unwrap(), theirs);

        assert_eq!(home.disconnect("cursor").unwrap(), State::Added);
        assert_eq!(home.text(r".cursor\mcp.json"), theirs);
        assert_eq!(home.disconnect("cursor").unwrap(), State::NotAdded);
    }

    #[test]
    fn a_file_that_is_not_there_is_made_and_one_that_cannot_be_read_is_left_alone() {
        let home = Home::new("odd");
        for id in [
            "claude-desktop",
            "vscode",
            "gemini-cli",
            "antigravity",
            "cline",
            "codex",
        ] {
            home.connect(id).unwrap();
            assert_eq!(home.state(id), State::Added, "{id}");
        }
        assert_eq!(home.text(CODEX), TABLE);
        for (id, path, theirs) in [
            (
                "gemini-cli",
                r".gemini\settings.json",
                "{\n  // my servers\n  \"mcpServers\": {}\n}",
            ),
            ("codex", CODEX, "model = 'x'\nmodel = 'y'\n"),
        ] {
            home.file(path, theirs);
            assert!(matches!(home.state(id), State::Unreadable { .. }), "{id}");
            for done in [home.connect(id), home.disconnect(id)] {
                let why = done.unwrap_err();
                assert_eq!(why.problem, Problem::ByHand, "{id}");
                assert!(why.detail.contains("line 2"), "{}", why.detail);
            }
            assert_eq!(home.text(path), theirs);
        }
    }

    /// The options are the choice of the person, and one of them turns the questions on.
    #[test]
    fn an_entry_that_starts_this_program_is_not_touched() {
        let home = Home::new("added");
        for theirs in [
            "[mcp_servers.deskuse]\ncommand = 'C:\\Tools\\deskuse\\deskuse.exe'\nargs = [\n  \"serve\",\n  \"--stdio\", # over stdio\n]\n",
            "[mcp_servers.deskuse]\ncommand = '''\nC:\\Tools\\deskuse\\deskuse.exe'''\nargs = ['serve', '--stdio']\n",
            "[mcp_servers.\"deskuse\"]\n\"command\" = \"c:/tools/deskuse/DeskUse.exe\"\n\"args\" = ['--config', 'x', 'serve', '--stdio', '--strict-approvals']\n",
            "\u{feff}[mcp_servers.deskuse]\r\ncommand = 'C:\\Tools\\deskuse\\deskuse.exe'\r\nargs = ['serve', '--stdio']",
            "[mcp_servers]\n'deskuse' = { command = 'C:\\Tools\\deskuse\\deskuse.exe', args = ['serve', '--stdio'] }\n",
            "[mcp_servers]\n'deskuse'.command = 'C:\\Tools\\deskuse\\deskuse.exe'\ndeskuse.args = ['serve', '--stdio']\n",
        ] {
            assert_eq!(home.codex(theirs), (State::Added, theirs.to_string()));
        }
        let theirs = r#"{"mcpServers":{"deskuse":{"command":"C:\\Tools\\deskuse\\deskuse.exe","args":["serve","--stdio","--strict-approvals"],"timeout":600000,"env":{"A":"b"},"includeTools":["deskuse"]}}}"#;
        home.file(r".gemini\settings.json", theirs);
        assert_eq!(home.connect("gemini-cli").unwrap(), State::Added);
        assert_eq!(home.text(r".gemini\settings.json"), theirs);
        for folder in [".codex", ".gemini"] {
            let files = std::fs::read_dir(home.0.home.join(folder)).unwrap();
            assert_eq!(files.count(), 1, "{folder}");
        }
    }

    #[test]
    fn a_program_is_known_by_the_name_that_windows_finds_it_under() {
        let home = Home::new("name");
        let program = home.file(r"bin\deskuse.exe", "MZ");
        let start = Start {
            command: program.display().to_string(),
            ..start()
        };
        let args = start.args.clone();
        for name in ["deskuse", "DeskUse.exe"] {
            assert_eq!(start.compare(&home.0, name, &args), State::Added, "{name}");
        }
        let same = home.0.home.join(r"bin\..\bin\deskuse.exe");
        let same = same.display().to_string();
        assert_eq!(start.compare(&home.0, &same, &args), State::Added);
        assert_eq!(start.compare(&home.0, OLD, &args), moved(OLD));
        // What the person has made themselves is not a deskuse.exe in another place.
        for name in ["npx", r"C:\bin\deskuse.cmd", r"D:\w\deskuse.py", ".exe"] {
            assert_eq!(start.compare(&home.0, name, &args), other(name), "{name}");
        }
    }

    #[test]
    fn a_program_that_is_to_do_something_else_is_no_server_of_ours() {
        let home = Home::new("task");
        let rate = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
            start().compare(&home.0, OLD, &args)
        };
        let agent = other(&format!("{OLD} guest-agent"));
        assert_eq!(rate(&["guest-agent", "--token", "x"]), agent);
        assert_eq!(rate(&["--config", "serve", "guest-agent"]), agent);
        for args in [
            &[][..],
            &["serve"],
            &["--lang", "ja", "serve"],
            &["--stdio"],
        ] {
            assert!(matches!(rate(args), State::Moved { .. }), "{args:?}");
        }
    }

    #[test]
    fn a_program_that_has_moved_gets_its_new_place_and_keeps_the_rest() {
        let home = Home::new("moved");
        for theirs in [
            "# mine\r\n[ mcp_servers.\"deskuse\" ] # local\r\nenabled = true\r\ncommand = 'D:\\old\\deskuse.exe' # here\r\nargs = [\r\n  'serve', '--stdio',\r\n  '--strict-approvals',\r\n]\r\n\r\n[tui]\r\ntheme = 'x'\r\n[mcp_servers.deskuse.env]\r\nA = 'b'",
            "[mcp_servers]\ndeskuse = { env = { A = 'b' }, command = 'D:\\old\\deskuse.exe', args = ['serve', '--stdio'] }\n",
            "mcp_servers = { deskuse = { command = 'D:\\old\\deskuse.exe', args = ['serve', '--stdio'] } }\n",
            "mcp_servers.deskuse.command = 'D:\\old\\deskuse.exe'\nmcp_servers.deskuse.args = ['serve', '--stdio']\n",
        ] {
            let after = theirs.replace(OLD, PROGRAM);
            assert_eq!(home.codex(theirs), (moved(OLD), after));
        }
        let theirs = r#"{"mcpServers": {"deskuse": {"args": ["serve","--stdio","--full-tools"], "command": "D:\\old\\deskuse.exe", "env": {"A": "b"}}}}"#;
        home.file(r".cursor\mcp.json", theirs);
        assert_eq!(home.connect("cursor").unwrap(), moved(OLD));
        assert_eq!(
            home.text(r".cursor\mcp.json"),
            theirs.replace(r"D:\\old", r"C:\\Tools\\deskuse")
        );
    }

    #[test]
    fn an_entry_without_the_words_for_stdio_gets_them() {
        let home = Home::new("words");
        for (theirs, ours, what) in [
            (
                "[mcp_servers.deskuse]\n  command = 'C:\\Tools\\deskuse\\deskuse.exe' # here\n  env = {}",
                "[mcp_servers.deskuse]\n  command = 'C:\\Tools\\deskuse\\deskuse.exe' # here\n  args = [\"serve\", \"--stdio\"]\n  env = {}",
                PROGRAM.to_string(),
            ),
            (
                "[mcp_servers.deskuse]\ncommand = 'C:\\Tools\\deskuse\\deskuse.exe'",
                "[mcp_servers.deskuse]\ncommand = 'C:\\Tools\\deskuse\\deskuse.exe'\nargs = [\"serve\", \"--stdio\"]\n",
                PROGRAM.to_string(),
            ),
            (
                "[mcp_servers]\ndeskuse.command = 'C:\\Tools\\deskuse\\deskuse.exe'\n",
                "[mcp_servers]\ndeskuse.command = 'C:\\Tools\\deskuse\\deskuse.exe'\ndeskuse.args = [\"serve\", \"--stdio\"]\n",
                PROGRAM.to_string(),
            ),
            (
                "[mcp_servers]\ndeskuse = { command = 'C:\\Tools\\deskuse\\deskuse.exe' }\n",
                "[mcp_servers]\ndeskuse = { command = 'C:\\Tools\\deskuse\\deskuse.exe', args = [\"serve\", \"--stdio\"] }\n",
                PROGRAM.to_string(),
            ),
            (
                "[mcp_servers.deskuse]\nargs = ['serve', '--strict-approvals']\ncommand = 'C:\\Tools\\deskuse\\deskuse.exe'\n",
                "[mcp_servers.deskuse]\nargs = [\"serve\", \"--stdio\", \"--strict-approvals\"]\ncommand = 'C:\\Tools\\deskuse\\deskuse.exe'\n",
                format!("{PROGRAM} serve --strict-approvals"),
            ),
        ] {
            assert_eq!(home.codex(theirs), (moved(&what), ours.to_string()));
        }
        let theirs = r#"{"mcpServers":{"deskuse":{"command":"deskuse","env":{"A":"b"}}}}"#;
        home.file(r".cursor\mcp.json", theirs);
        assert_eq!(home.connect("cursor").unwrap(), moved("deskuse"));
        let all: Value = serde_json::from_str(&home.text(r".cursor\mcp.json")).unwrap();
        assert_eq!(
            all["mcpServers"]["deskuse"],
            json!({"command": PROGRAM, "args": ["serve", "--stdio"], "env": {"A": "b"}})
        );
    }

    /// A key that belongs to an address makes Codex refuse its whole configuration when it is
    /// next to a command.
    #[test]
    fn an_entry_that_is_something_else_is_replaced_as_a_whole() {
        let home = Home::new("other");
        const URL: &str = "https://pc.example/mcp";
        let rest = "[tui]\ntheme = 'x'\n";
        for (theirs, what) in [
            (
                "[mcp_servers.deskuse]\nurl = \"https://pc.example/mcp\"\nbearer_token_env_var = \"TOK\"\n\n[tui]\ntheme = 'x'\n\n[mcp_servers.deskuse.http_headers]\nX = 'y'\n",
                URL,
            ),
            (
                "[mcp_servers.deskuse]\ncommand = 'npx'\nargs = [\n  'some-server',\n]\n[mcp_servers.deskuse.env]\nA = 'b'\n\n[tui]\ntheme = 'x'\n",
                "npx",
            ),
            (
                "mcp_servers.deskuse = { url = 'https://pc.example/mcp', http_headers = { A = 'b' } }\n[tui]\ntheme = 'x'\n",
                URL,
            ),
            ("[mcp_servers.deskuse.env]\nA = 'b'\n[tui]\ntheme = 'x'\n", "?"),
        ] {
            let ours = format!("{rest}\n{TABLE}");
            assert_eq!(home.codex(theirs), (other(what), ours));
        }
        for address in ADDRESSES {
            let entry = json!({"type": "http", address: URL, "headers": {"Authorization": "x"}});
            let theirs = json!({"mcpServers": {"deskuse": entry}, "theme": "dark"});
            home.file(r".cursor\mcp.json", &theirs.to_string());
            assert_eq!(home.connect("cursor").unwrap(), other(URL));
            let all: Value = serde_json::from_str(&home.text(r".cursor\mcp.json")).unwrap();
            let entry = json!({"type": "stdio", "command": PROGRAM, "args": ["serve", "--stdio"]});
            assert_eq!(
                all,
                json!({"mcpServers": {"deskuse": entry}, "theme": "dark"})
            );
        }
    }

    #[test]
    fn codex_gets_a_table_and_everything_else_stays_letter_by_letter() {
        let home = Home::new("toml");
        for theirs in [
            "# mine\nmodel = \"gpt\"\n\n[mcp_servers.other]\ncommand = \"npx\"\n",
            "\u{feff}# mine\r\nmodel = 'x'   # with\ttabs\r\n\r\n\r\n[[a.b]]\r\nz = 1.50\r\ny = '''\r\ntwo\r\nlines'''\r\n\r\n[mcp_servers.other]\r\ncommand = 'npx'\r\n# the end\r\n",
            // The parser would write these keys in another order.
            "a.x = 1\nb = 2\na.y = 3\n\n[t]\n",
            "mcp_servers.other.command = 'x'\n",
        ] {
            let end = if theirs.contains('\r') { "\r\n" } else { "\n" };
            let ours = TABLE.replace('\n', end);
            let with = format!("{theirs}{end}{ours}");
            assert_eq!(home.codex(theirs), (State::NotAdded, with.clone()));
            assert_eq!(home.without_codex(&with), theirs);
        }
        // Without a line end at the end, or with empty lines there.
        let with = format!("model = 'x'\n\n{TABLE}");
        assert_eq!(home.codex("model = 'x'").1, with);
        assert_eq!(home.codex("model = 'x'\n\n").1, with);
    }

    /// Codex does not start when a table below the entry is left without it.
    #[test]
    fn removing_takes_every_table_of_the_entry_and_no_comment_of_another() {
        let home = Home::new("remove");
        let theirs = "# one\n[mcp_servers.deskuse.tools.deskuse]\napproval_mode = \"approve\"\n\n# two\n[mcp_servers.other]\ncommand = 'npx'\n\n[mcp_servers.\"deskuse\"]\n# ours\ncommand = 'deskuse'\n# ours as well\nargs = [ # and this\n  'serve',\n] # and this\n\n# --- work ---\n# [mcp_servers.old]\n# command = \"npx\"\n\n[tui]\ntheme = 'x'\n\n[ mcp_servers . deskuse . env ]\nA = 'b'\n\n[[mcp_servers.deskuse.list]]\nx = 1\n[[mcp_servers.deskuse.list]]\nx = 2\n# last\n";
        let rest = "# one\n\n# two\n[mcp_servers.other]\ncommand = 'npx'\n\n# --- work ---\n# [mcp_servers.old]\n# command = \"npx\"\n\n[tui]\ntheme = 'x'\n\n# last\n";
        assert_eq!(home.without_codex(theirs), rest);
        for (theirs, rest) in [
            (
                "[mcp_servers]\n# a\ndeskuse = { command = 'x' } # b\nother = { command = 'y' }\n",
                "[mcp_servers]\n# a\nother = { command = 'y' }\n",
            ),
            (
                "[mcp_servers]\ndeskuse.command = 'x'\nother.command = 'y'\ndeskuse.env.A = '''\nb'''\n",
                "[mcp_servers]\nother.command = 'y'\n",
            ),
            (
                "\u{feff}[mcp_servers.deskuse]\r\ncommand = 'x'\r\n\r\n[tui]\r\n",
                "\u{feff}[tui]\r\n",
            ),
            ("a = 1\n\n[mcp_servers.deskuse]\ncommand = 'x'", "a = 1\n"),
        ] {
            assert_eq!(home.without_codex(theirs), rest);
        }
    }

    #[test]
    fn a_form_that_cannot_be_changed_is_left_alone() {
        let home = Home::new("form");
        for theirs in [
            "mcp_servers = { deskuse = { command = 'x' } }\n",
            "mcp_servers = { other = { command = 'x' } }\n",
            "mcp_servers = 5\n",
        ] {
            let file = home.file(CODEX, theirs);
            let why = home.connect("codex").unwrap_err();
            assert_eq!(why.problem, Problem::ByHand);
            assert!(!why.detail.contains('\n'), "{}", why.detail);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);
            assert!(!file.with_file_name("config.toml.before-deskuse").exists());
        }
        for theirs in ["{\"mcpServers\": []}", "[]"] {
            home.file(r".cursor\mcp.json", theirs);
            let why = home.connect("cursor").unwrap_err();
            assert_eq!(why.problem, Problem::ByHand, "{theirs}");
            assert_eq!(home.text(r".cursor\mcp.json"), theirs);
        }
    }

    #[test]
    fn the_copy_is_from_before_deskuse_came_into_the_file() {
        let home = Home::new("copy");
        let copy = r".codex\config.toml.before-deskuse";
        let theirs = "[mcp_servers.deskuse]\nurl = 'https://pc.example/mcp'\n";
        home.codex(theirs);
        assert_eq!(home.text(copy), theirs);
        // Neither a second time, nor a new place, nor taking it out changes the copy.
        home.connect("codex").unwrap();
        home.codex(&TABLE.replace(PROGRAM, OLD));
        home.disconnect("codex").unwrap();
        assert_eq!(home.text(copy), theirs);
        assert_eq!(home.text(CODEX), "");
        // Their entry is only in the copy now, and stays there.
        home.codex("model = 'x'\n");
        assert_eq!(home.text(copy), theirs);

        // Something they have taken out of the file since then is in the copy, and nowhere else.
        std::fs::remove_file(home.0.home.join(copy)).unwrap();
        let first = "[mcp_servers.notes]\nenv = { KEY = '1' }\n";
        home.codex(first);
        home.disconnect("codex").unwrap();
        home.codex("model = 'y'\n");
        assert_eq!(home.text(copy), first);
        assert!(!home.0.home.join(format!("{copy}-2")).exists());
    }

    /// The list of arguments is written anew when one is missing.
    #[test]
    fn a_comment_between_the_arguments_is_kept_in_a_copy() {
        let home = Home::new("arguments");
        home.codex("model = 'x'\n");
        let line = "args = [\"serve\", \"--stdio\"]";
        let theirs = "args = [\n  \"--stdio\",\n  # \"--strict-approvals\",  when Ann uses it\n]";
        let theirs = home.text(CODEX).replace(line, theirs);
        assert!(theirs.contains("Ann"));
        home.file(CODEX, &theirs);
        home.connect("codex").unwrap();
        assert!(!home.text(CODEX).contains("Ann"));
        assert_eq!(home.text(r".codex\config.toml.before-deskuse-2"), theirs);
    }

    /// Whoever has set it up by hand has an entry of their own, and no copy of it.
    #[test]
    fn an_entry_from_a_person_is_kept_when_it_is_taken_out() {
        let home = Home::new("by-hand");
        let theirs =
            format!("{TABLE}enabled_tools = ['deskuse']\n[mcp_servers.deskuse.env]\nA = 'b'\n");
        home.file(CODEX, &theirs);
        assert_eq!(home.disconnect("codex").unwrap(), State::Added);
        assert_eq!(home.text(CODEX), "");
        assert_eq!(home.text(r".codex\config.toml.before-deskuse"), theirs);
    }

    /// What they have added to the entry later is nowhere else, and one copy is not enough when
    /// they have had two entries of their own.
    #[test]
    fn nothing_that_a_person_has_written_into_the_entry_is_lost() {
        let home = Home::new("later");
        let copy = |n: usize| match n {
            1 => r".codex\config.toml.before-deskuse".to_string(),
            n => format!(r".codex\config.toml.before-deskuse-{n}"),
        };
        // The first copy is the only place that still has this server.
        let first = "model = 'x'\n\n[mcp_servers.notes]\nenv = { KEY = '1' }\n";
        home.codex(first);
        let ours = home.text(CODEX).replace(first, "model = 'x'\n");
        let theirs = ours.clone() + "enabled_tools = ['deskuse']\n";
        home.file(CODEX, &theirs);
        home.disconnect("codex").unwrap();
        assert_eq!(home.text(&copy(1)), first);
        assert_eq!(home.text(&copy(2)), theirs);
        // Another one, which is an address.
        let second = "[mcp_servers.deskuse]\nurl = 'https://pc.example/mcp'\n";
        home.codex(second);
        assert_eq!(home.text(&copy(2)), theirs);
        assert_eq!(home.text(&copy(3)), second);
        // It is there already, and what DeskUse writes itself needs no copy.
        home.codex(second);
        home.disconnect("codex").unwrap();
        let is_there = |n: usize| home.0.home.join(copy(n)).exists();
        assert!(!is_there(4));
        // A comment of theirs is something of theirs.
        let line = "command = ";
        let commented = ours.replace(line, &format!("# off for now: enabled = false\n{line}"));
        assert_ne!(commented, ours);
        home.file(CODEX, &commented);
        home.disconnect("codex").unwrap();
        assert_eq!(home.text(&copy(4)), commented);
        assert!(!is_there(5));
    }

    /// The same file, in other letters and in the form with "=".
    #[test]
    fn a_file_with_settings_is_known_however_it_is_written() {
        let args = |text: &str| text.split(' ').map(String::from).collect::<Vec<_>>();
        let named = |text: &str| config_in(&args(text)).map(String::from);
        assert_eq!(
            named(r"--config D:\a.json serve"),
            Some(r"D:\a.json".into())
        );
        assert_eq!(
            named(r"serve --config=D:\a.json"),
            Some(r"D:\a.json".into())
        );
        assert_eq!(named("serve --configure x"), None);
        assert!(is_same_file(r"D:\Strict.json", "d:/strict.JSON"));
        assert!(!is_same_file(r"D:\strict.json", r"D:\other.json"));
    }

    #[test]
    fn a_file_with_settings_that_is_asked_for_gets_into_every_entry() {
        let strict = r"D:\work\strict.json";
        let mut wanted = start();
        wanted.args.extend([CONFIG.into(), strict.into()]);
        let args = |text: &str| text.split(' ').map(String::from).collect::<Vec<_>>();
        for (there, then) in [
            ("serve --stdio", format!("serve --stdio --config {strict}")),
            (
                "serve --stdio --full-tools",
                format!("serve --stdio --full-tools --config {strict}"),
            ),
            (
                "--config C:\\a.json serve --stdio",
                format!("--config {strict} serve --stdio"),
            ),
            (
                "serve --config=C:\\a.json --stdio",
                format!("serve --config {strict} --stdio"),
            ),
            (
                "serve --stdio --config",
                format!("serve --stdio --config {strict}"),
            ),
        ] {
            assert_eq!(wanted.on(&args(there)), args(&then), "{there}");
            assert_eq!(start().on(&args(there)), args(there), "nobody asked");
        }

        let home = Home::new("settings");
        let cursor = Client::by_id("cursor").unwrap();
        for file in [CODEX, CURSOR] {
            std::fs::create_dir_all(home.0.home.join(file).parent().unwrap()).unwrap();
        }
        for client in [Client::by_id("codex").unwrap(), cursor] {
            client.connect(&home.0, &start()).unwrap();
            assert!(!client.has_other_settings(&home.0, &start()));
            assert!(client.has_other_settings(&home.0, &wanted));
            assert_eq!(client.connect(&home.0, &wanted).unwrap(), State::Added);
            assert!(!client.has_other_settings(&home.0, &wanted));
            assert!(home
                .text(match client.id {
                    "codex" => CODEX,
                    _ => CURSOR,
                })
                .contains("strict.json"));
        }
    }

    #[test]
    fn a_folder_that_the_person_has_named_is_used() {
        let mut home = Home::new("folders");
        let own = home.0.home.join("own");
        home.0.claude_config_dir = Some(own.join("claude"));
        home.0.codex_home = Some(own.join("codex"));
        home.0.copilot_home = Some(own.join("copilot"));
        home.0.gemini_home = Some(own.join("gemini"));
        home.0.cline_settings = Some(own.join("cline.json"));
        for (id, file) in [
            ("claude-code", r"claude\.claude.json"),
            ("codex", r"codex\config.toml"),
            ("vscode", r"copilot\mcp-config.json"),
            ("gemini-cli", r"gemini\.gemini\settings.json"),
            ("cline", "cline.json"),
        ] {
            let client = Client::by_id(id).unwrap();
            assert_eq!(client.file(&home.0), own.join(file), "{id}");
        }
        home.connect("cline").unwrap();
        assert!(own.join("cline.json").is_file());
        let ids: Vec<_> = found(&home.0, &start()).iter().map(|f| f.id).collect();
        assert_eq!(ids, ["cline"]);
    }

    /// Windows shows an app from a package its own copy of a file, once there is one.
    #[test]
    fn claude_desktop_from_a_package_has_its_file_in_the_package() {
        let home = Home::new("package");
        let package = r"local\Packages\Claude_x1\LocalCache\Roaming\Claude";
        let is_there = || {
            found(&home.0, &start())
                .iter()
                .any(|f| f.id == "claude-desktop")
        };
        // This is what an app that is gone leaves behind.
        std::fs::create_dir_all(home.0.home.join(package).join("ChromeNativeHost")).unwrap();
        assert!(!is_there());
        home.file(&format!(r"{package}\config.json"), "{}");
        assert!(is_there());
        home.connect("claude-desktop").unwrap();
        let usual = r"roaming\Claude\claude_desktop_config.json";
        assert!(home.text(usual).contains("deskuse.exe"));
        let own = format!(r"{package}\claude_desktop_config.json");
        home.file(&own, "{}");
        assert_eq!(home.state("claude-desktop"), State::NotAdded);
        home.connect("claude-desktop").unwrap();
        assert!(home.text(&own).contains("deskuse.exe"));
    }

    #[test]
    fn a_program_in_a_temporary_folder_is_not_added() {
        let home = Home::new("Temporary");
        let program = home.file(r"Zip\deskuse.exe", "MZ");
        assert!(is_below(&program, &home.0.home));
        let small = PathBuf::from(program.display().to_string().to_lowercase());
        assert!(is_below(&small, &home.0.home));
        assert!(!is_below(&program, &home.0.home.join("Zi")));

        let start = Start {
            temporary: true,
            ..start()
        };
        let cursor = Client::by_id("cursor").unwrap();
        let why = cursor.connect(&home.0, &start).unwrap_err();
        assert_eq!(why.problem, Problem::Temporary);
        assert!(!home.0.home.join(".cursor").exists());
    }

    /// Stands for the command of Claude Code: notes what it is asked for, and has done it when
    /// there is a file `<what>.json` for it. Otherwise it says why not.
    #[cfg(windows)]
    fn claude(home: &Home) {
        home.file(
            r"bin\claude.cmd",
            "@echo off\r\necho %*>>\"%~dp0..\\asked.txt\"\r\nif not exist \"%~dp0..\\%2.json\" (\r\n  echo Adding it\r\n  echo Not allowed by your organization 1>&2\r\n  echo.\r\n  exit /b 1\r\n)\r\ncopy /y \"%~dp0..\\%2.json\" \"%~dp0..\\.claude.json\" >nul\r\n",
        );
        home.file("remove.json", "{}");
    }

    #[cfg(windows)]
    fn asked(home: &Home) -> Vec<String> {
        let asked = home.text("asked.txt");
        let _ = std::fs::remove_file(home.0.home.join("asked.txt"));
        asked.lines().map(|line| line.trim().to_string()).collect()
    }

    #[cfg(windows)]
    const ADD: &str = r"mcp add --transport stdio --scope user deskuse -- C:\Tools\deskuse\deskuse.exe serve --stdio";
    #[cfg(windows)]
    const REMOVE: &str = "mcp remove --scope user deskuse";

    /// Claude Code is asked to do it itself: its file is written all the time while it runs.
    #[cfg(windows)]
    #[test]
    fn claude_code_is_told_with_its_own_command() {
        let home = Home::new("claude");
        claude(&home);
        let entry = json!({"command": PROGRAM, "args": start().args, "env": {"KEY1": "b"}});
        let entry = json!({"mcpServers": {"deskuse": entry}}).to_string();
        home.file("add.json", &entry);
        assert_eq!(home.connect("claude-code").unwrap(), State::NotAdded);
        assert_eq!(home.connect("claude-code").unwrap(), State::Added);
        assert_eq!(home.disconnect("claude-code").unwrap(), State::Added);
        assert_eq!(home.disconnect("claude-code").unwrap(), State::NotAdded);
        assert_eq!(asked(&home), [ADD, REMOVE]);

        // An old place is changed in the entry as it is, with what the person has added.
        home.file("add-json.json", &entry);
        let old = entry.replace(r"C:\\Tools\\deskuse", r"D:\\old");
        home.file(".claude.json", &old);
        assert_eq!(home.connect("claude-code").unwrap(), moved(OLD));
        let asked = asked(&home);
        assert_eq!(asked[0], REMOVE);
        let add = asked[1].strip_prefix("mcp add-json --scope user deskuse ");
        let add = add.unwrap_or_else(|| panic!("{asked:?}"));
        assert!(add.contains("KEY1") && add.contains(r"C:\\Tools"), "{add}");
        assert!(!add.contains("old"), "{add}");
    }

    #[cfg(windows)]
    #[test]
    fn what_claude_code_had_is_put_back_when_it_does_not_take_the_new() {
        let home = Home::new("refused");
        claude(&home);
        let entry =
            json!({"type": "http", "url": "https://pc.example/mcp", "headers": {"KEY1": "b"}});
        let theirs = json!({"mcpServers": {"deskuse": entry}, "theme": "dark"}).to_string();
        home.file(".claude.json", &theirs);
        home.file("add-json.json", &theirs);
        let why = home.connect("claude-code").unwrap_err();
        assert_eq!(why.problem, Problem::ClientRefused);
        assert_eq!(why.detail, "Not allowed by your organization");
        let asked = asked(&home);
        assert_eq!(asked[..2], [REMOVE, ADD]);
        assert!(asked[2].starts_with("mcp add-json --scope user deskuse "));
        assert!(asked[2].contains("KEY1"), "{}", asked[2]);
        assert_eq!(home.text(".claude.json"), theirs);

        // When even that does not work, the person has a copy.
        std::fs::remove_file(home.0.home.join("add-json.json")).unwrap();
        let why = home.connect("claude-code").unwrap_err();
        assert!(why.detail.contains(".before-deskuse"), "{}", why.detail);
        assert_eq!(home.text(".claude.json.before-deskuse"), theirs);

        // What cannot be read is not given to the command at all.
        home.file(".claude.json", "{ // mine\n}");
        for done in [home.connect("claude-code"), home.disconnect("claude-code")] {
            assert_eq!(done.unwrap_err().problem, Problem::ByHand);
        }
    }
}
