//! The AI clients on this PC, and how DeskUse gets into their configuration.
//!
//! Every client has a file of its own for its MCP servers, and wants the same in it: start this
//! program with `serve --stdio`. A path with doubled backslashes in the right place of the
//! right file is where most first steps end, so DeskUse can write it. The rest of the file stays
//! as it is, and a copy from before is kept next to it.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use winuse_common::{json_with, json_without};

/// The name of the entry in every file.
const ENTRY: &str = "deskuse";
/// Where most of them have their servers.
const SERVERS: &str = "mcpServers";

/// The folders in which the files are.
#[derive(Debug, Clone, Default)]
pub struct Places {
    pub home: PathBuf,
    /// `%APPDATA%`
    pub roaming: PathBuf,
    /// Where programs are looked for.
    pub path: Vec<PathBuf>,
    /// Folders that the person has told a client to use instead.
    pub codex_home: Option<PathBuf>,
    pub copilot_home: Option<PathBuf>,
}

impl Places {
    /// Those of the person who runs this program.
    pub fn of_this_person() -> Option<Self> {
        let folder = |name: &str| {
            std::env::var_os(name)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let path = std::env::var_os("PATH").unwrap_or_default();
        Some(Self {
            home: folder("USERPROFILE")?,
            roaming: folder("APPDATA")?,
            path: std::env::split_paths(&path).collect(),
            codex_home: folder("CODEX_HOME"),
            copilot_home: folder("COPILOT_HOME"),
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
        kind: Kind::Json(
            |p| p.roaming.join(r"Claude\claude_desktop_config.json"),
            nothing,
        ),
        is_here: |p| p.roaming.join("Claude").is_dir(),
    },
    Client {
        id: "codex",
        name: "Codex",
        kind: Kind::Toml,
        is_here: |p| codex_folder(p).is_dir(),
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
            |p| copilot_folder(p).join("mcp-config.json"),
            || json!({"type": "stdio", "tools": ["*"]}),
        ),
        is_here: |p| copilot_folder(p).is_dir() || p.roaming.join(r"Code\User").is_dir(),
    },
    Client {
        id: "gemini-cli",
        name: "Gemini CLI",
        kind: Kind::Json(|p| p.home.join(r".gemini\settings.json"), nothing),
        is_here: |p| {
            p.home.join(r".gemini\settings.json").is_file() || p.program("gemini").is_some()
        },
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
            |p| p.home.join(r".cline\data\settings\cline_mcp_settings.json"),
            || json!({"disabled": false, "autoApprove": []}),
        ),
        is_here: |p| p.home.join(r".cline\data").is_dir(),
    },
];

fn codex_folder(places: &Places) -> PathBuf {
    let usual = || places.home.join(".codex");
    places.codex_home.clone().unwrap_or_else(usual)
}

fn copilot_folder(places: &Places) -> PathBuf {
    let usual = || places.home.join(".copilot");
    places.copilot_home.clone().unwrap_or_else(usual)
}

/// Whether a client knows DeskUse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
    NotAdded,
    /// It starts this program.
    Added,
    /// It has an entry of this name that starts something else, another copy for example.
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
}

/// What a client is to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub command: String,
    pub args: Vec<String>,
}

impl Start {
    /// This program, over stdio, with the configuration file of this run if it is not the usual.
    pub fn this_program(config: Option<&Path>) -> Result<Self> {
        let program = std::env::current_exe().context("locating deskuse.exe")?;
        let mut args = vec!["serve".to_string(), "--stdio".to_string()];
        if let Some(config) = config {
            args.push("--config".into());
            args.push(std::path::absolute(config)?.display().to_string());
        }
        Ok(Self {
            command: program.display().to_string(),
            args,
        })
    }

    fn is(&self, command: &str, args: &[String]) -> bool {
        self.command.eq_ignore_ascii_case(command) && self.args == args
    }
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
            Kind::Toml => codex_folder(places).join("config.toml"),
            Kind::ClaudeCode => places.home.join(".claude.json"),
        }
    }

    fn state(&self, places: &Places, start: &Start) -> State {
        let text = match read(&self.file(places)) {
            Ok(text) => text,
            Err(why) => {
                return State::Unreadable {
                    why: format!("{why:#}"),
                }
            }
        };
        let entry = match self.kind {
            Kind::Toml => codex::entry(&text),
            Kind::Json(..) | Kind::ClaudeCode => entry_in_json(&text),
        };
        match entry {
            Ok(None) => State::NotAdded,
            Ok(Some((command, args))) if start.is(&command, &args) => State::Added,
            Ok(Some((command, _))) => State::Other { command },
            Err(why) => State::Unreadable {
                why: format!("{why:#}"),
            },
        }
    }

    /// Add DeskUse to this client, or have an entry that is there start this program.
    pub fn connect(&self, places: &Places, start: &Start) -> Result<()> {
        let file = self.file(places);
        match self.kind {
            Kind::ClaudeCode => {
                if self.state(places, start) != State::NotAdded {
                    self.run_claude(places, &["mcp", "remove", "--scope", "user", ENTRY])?;
                }
                let mut args = vec![
                    "mcp",
                    "add",
                    "--transport",
                    "stdio",
                    "--scope",
                    "user",
                    ENTRY,
                    "--",
                ];
                args.push(&start.command);
                args.extend(start.args.iter().map(String::as_str));
                self.run_claude(places, &args)?;
            }
            Kind::Toml => change(&file, |text| codex::with(text, start).map(Some))?,
            Kind::Json(_, besides) => {
                let mut entry = besides();
                entry["command"] = json!(start.command);
                entry["args"] = json!(start.args);
                change(&file, |text| {
                    let mut new = json_with(object(text), &[SERVERS, ENTRY], &entry)?;
                    if text.is_empty() {
                        new.push('\n');
                    }
                    Ok(Some(new))
                })?;
            }
        }
        match self.state(places, start) {
            State::Added => Ok(()),
            other => bail!("{} did not take it: {other:?}", file.display()),
        }
    }

    /// Take DeskUse out of this client. Nothing happens when it is not there.
    pub fn disconnect(&self, places: &Places, start: &Start) -> Result<()> {
        if self.state(places, start) == State::NotAdded {
            return Ok(());
        }
        match self.kind {
            Kind::ClaudeCode => {
                self.run_claude(places, &["mcp", "remove", "--scope", "user", ENTRY])
            }
            Kind::Toml => change(&self.file(places), codex::without),
            Kind::Json(..) => change(&self.file(places), |text| {
                Ok(json_without(object(text), &[SERVERS, ENTRY])?)
            }),
        }
    }

    fn run_claude(&self, places: &Places, args: &[&str]) -> Result<()> {
        const LONGEST: Duration = Duration::from_secs(30);
        let program = places
            .program("claude")
            .context("the command 'claude' was not found")?;
        let mut command = Command::new(&program);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .spawn()
            .with_context(|| format!("starting {}", program.display()))?;
        let until = Instant::now() + LONGEST;
        let status = loop {
            match child.try_wait()? {
                Some(status) => break status,
                None if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
                None => {
                    let _ = child.kill();
                    bail!("'claude {}' did not finish in time", args.join(" "));
                }
            }
        };
        match status.success() {
            true => Ok(()),
            false => Err(anyhow!("'claude {}' failed ({status})", args.join(" "))),
        }
    }
}

/// The clients on this PC, and whether they know DeskUse.
pub fn found(places: &Places, start: &Start) -> Vec<Found> {
    let here = CLIENTS.iter().filter(|client| (client.is_here)(places));
    here.map(|client| Found {
        id: client.id,
        name: client.name,
        file: client.file(places),
        state: client.state(places, start),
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

/// An empty file stands for an empty object. Some editors put a mark in front of the text.
fn object(text: &str) -> &str {
    match text.trim_start_matches('\u{feff}') {
        blank if blank.trim().is_empty() => "{}",
        text => text,
    }
}

fn entry_in_json(text: &str) -> Result<Option<(String, Vec<String>)>> {
    let all: Value = serde_json::from_str(object(text))?;
    let entry = &all[SERVERS][ENTRY];
    if entry.is_null() {
        return Ok(None);
    }
    // One without a command is a server at an address.
    let command = entry["command"]
        .as_str()
        .or(entry["url"].as_str())
        .unwrap_or("?");
    let args = entry["args"].as_array().into_iter().flatten();
    let args = args
        .filter_map(|arg| arg.as_str().map(str::to_string))
        .collect();
    Ok(Some((command.to_string(), args)))
}

/// Write what `edit` makes of a file, `None` for no change. What was there before stays next to
/// it, and nobody ever reads half of the new one.
fn change(file: &Path, edit: impl FnOnce(&str) -> Result<Option<String>>) -> Result<()> {
    let old = read(file)?;
    let by_hand = || format!("{} was not changed; add the entry by hand", file.display());
    let Some(new) = edit(&old).with_context(by_hand)? else {
        return Ok(());
    };
    // The file may be a link to one in another folder, and has to stay that.
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let folder = file.parent().context("a file in a folder")?;
    std::fs::create_dir_all(folder)?;
    let name = file.file_name().and_then(OsStr::to_str).unwrap_or("config");
    if !old.is_empty() {
        std::fs::write(folder.join(format!("{name}.before-deskuse")), &old)?;
    }
    let draft = folder.join(format!("{name}.deskuse-tmp"));
    let written = std::fs::write(&draft, new).and_then(|()| std::fs::rename(&draft, &file));
    if written.is_err() {
        let _ = std::fs::remove_file(&draft);
    }
    written.with_context(|| format!("writing {}", file.display()))
}

/// The table of DeskUse in the `config.toml` of Codex. The file belongs to the person and has
/// comments in it, so only the lines of that table are touched.
mod codex {
    use super::*;

    const HEAD: &str = "[mcp_servers.deskuse]";

    /// The lines of the table, without its head.
    struct Table {
        head: usize,
        end: usize,
    }

    fn is_head(line: &str) -> bool {
        let line = line.split('#').next().unwrap_or("");
        let plain: String = line
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '"' && *c != '\'')
            .collect();
        plain == HEAD
    }

    fn table(lines: &[&str]) -> Result<Option<Table>> {
        // The same in another form of the language, which nothing here can change.
        let other = Regex::new(r#"(?m)^\s*(mcp_servers\s*=|mcp_servers\s*\.|"?deskuse"?\s*[.=])"#)?;
        if lines.iter().any(|line| other.is_match(line)) {
            bail!("it lists the servers in a form that DeskUse does not change");
        }
        let Some(head) = lines.iter().position(|line| is_head(line)) else {
            return Ok(None);
        };
        let rest = &lines[head + 1..];
        let next = rest
            .iter()
            .position(|line| line.trim_start().starts_with('['));
        let end = head + 1 + next.unwrap_or(rest.len());
        Ok(Some(Table { head, end }))
    }

    /// With the line ends that the file has.
    fn joined<S: AsRef<str>>(like: &str, lines: &[S]) -> String {
        let end = if like.contains("\r\n") { "\r\n" } else { "\n" };
        let whole = lines.iter().map(|line| [line.as_ref(), end].concat());
        whole.collect()
    }

    fn value<'a>(lines: &[&'a str], key: &str) -> Option<&'a str> {
        lines.iter().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim())
        })
    }

    /// A text of the language: in single quotes everything stands for itself.
    fn text_of(value: &str) -> Option<String> {
        if let Some(rest) = value.strip_prefix('\'') {
            return rest.split('\'').next().map(str::to_string);
        }
        let end = Regex::new(r#"^"(?:[^"\\]|\\.)*""#).ok()?.find(value)?.end();
        serde_json::from_str(&value[..end]).ok()
    }

    fn quoted(text: &str) -> String {
        match text.contains('\'') {
            true => json!(text).to_string(),
            false => format!("'{text}'"),
        }
    }

    pub fn entry(text: &str) -> Result<Option<(String, Vec<String>)>> {
        let lines: Vec<&str> = text.lines().collect();
        let Some(Table { head, end }) = table(&lines)? else {
            return Ok(None);
        };
        let own = &lines[head + 1..end];
        let command = value(own, "command").or_else(|| value(own, "url"));
        let command = command.and_then(text_of).unwrap_or_else(|| "?".into());
        let args = value(own, "args").unwrap_or("[]");
        let one = Regex::new(r#"'[^']*'|"(?:[^"\\]|\\.)*""#)?;
        let args = one
            .find_iter(args)
            .filter_map(|arg| text_of(arg.as_str()))
            .collect();
        Ok(Some((command, args)))
    }

    pub fn with(text: &str, start: &Start) -> Result<String> {
        let args: Vec<String> = start
            .args
            .iter()
            .map(|arg| json!(arg).to_string())
            .collect();
        let ours = [
            format!("command = {}", quoted(&start.command)),
            format!("args = [{}]", args.join(", ")),
        ];
        let lines: Vec<&str> = text.lines().collect();
        let mut out: Vec<String> = Vec::new();
        match table(&lines)? {
            Some(Table { head, end }) => {
                let gone = |line: &&&str| {
                    let name = line.split('=').next().unwrap_or("").trim();
                    !matches!(name, "command" | "args" | "url")
                };
                out.extend(lines[..=head].iter().map(|line| line.to_string()));
                out.extend(ours);
                out.extend(
                    lines[head + 1..end]
                        .iter()
                        .filter(gone)
                        .map(|line| line.to_string()),
                );
                out.extend(lines[end..].iter().map(|line| line.to_string()));
            }
            None => {
                out.extend(lines.iter().map(|line| line.to_string()));
                if lines.last().is_some_and(|line| !line.trim().is_empty()) {
                    out.push(String::new());
                }
                out.push(HEAD.into());
                out.extend(ours);
                // A batch, or a call that waits for the person, can take longer than a minute.
                out.push("tool_timeout_sec = 120".into());
            }
        }
        Ok(joined(text, &out))
    }

    pub fn without(text: &str) -> Result<Option<String>> {
        let lines: Vec<&str> = text.lines().collect();
        let Some(Table { mut head, end }) = table(&lines)? else {
            return Ok(None);
        };
        while head > 0 && lines[head - 1].trim().is_empty() {
            head -= 1;
        }
        let mut rest = [&lines[..head], &lines[end..]].concat();
        if head > 0 && end < lines.len() {
            rest.insert(head, "");
        }
        Ok(Some(joined(text, &rest)))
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

        fn state(&self, id: &str) -> State {
            Client::by_id(id).unwrap().state(&self.0, &start())
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0.home);
        }
    }

    fn start() -> Start {
        Start {
            command: r"C:\Tools\deskuse\deskuse.exe".into(),
            args: vec!["serve".into(), "--stdio".into()],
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
        let theirs = "\u{feff}{\n  \"mcpServers\": {\n    \"other\": { \"url\": \"https://x.example\" }\n  },\n  \"theme\": \"dark\"\n}\n";
        let file = home.file(r".cursor\mcp.json", theirs);
        let cursor = Client::by_id(" Cursor ").unwrap();
        assert_eq!(home.state("cursor"), State::NotAdded);
        cursor.connect(&home.0, &start()).unwrap();
        assert_eq!(home.state("cursor"), State::Added);
        let text = std::fs::read_to_string(&file).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            all["mcpServers"]["deskuse"],
            json!({"type": "stdio", "command": r"C:\Tools\deskuse\deskuse.exe", "args": ["serve", "--stdio"]})
        );
        assert!(
            text.contains("\"other\": { \"url\": \"https://x.example\" }"),
            "{text}"
        );
        let before = file.with_file_name("mcp.json.before-deskuse");
        assert_eq!(std::fs::read_to_string(before).unwrap(), theirs);

        // Another copy of the program is told, and replaced when that is wanted.
        let moved = Start {
            command: r"D:\deskuse.exe".into(),
            ..start()
        };
        let command = start().command;
        assert_eq!(cursor.state(&home.0, &moved), State::Other { command });
        cursor.connect(&home.0, &moved).unwrap();
        assert_eq!(cursor.state(&home.0, &moved), State::Added);
        cursor.disconnect(&home.0, &moved).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text, theirs.trim_start_matches('\u{feff}'));
        cursor.disconnect(&home.0, &moved).unwrap();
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
        ] {
            let client = Client::by_id(id).unwrap();
            client.connect(&home.0, &start()).unwrap();
            assert_eq!(home.state(id), State::Added, "{id}");
        }
        let theirs = "{\n  // my servers\n  \"mcpServers\": {}\n}";
        let file = home.file(r".gemini\settings.json", theirs);
        let gemini = Client::by_id("gemini-cli").unwrap();
        assert!(matches!(home.state("gemini-cli"), State::Unreadable { .. }));
        let why = format!("{:#}", gemini.connect(&home.0, &start()).unwrap_err());
        assert!(why.contains("by hand"), "{why}");
        assert_eq!(std::fs::read_to_string(file).unwrap(), theirs);
    }

    #[test]
    fn codex_gets_a_table_and_keeps_its_comments() {
        let home = Home::new("toml");
        let theirs = "# mine\nmodel = \"gpt\"\n\n[mcp_servers.other]\ncommand = \"npx\"\n";
        let file = home.file(r".codex\config.toml", theirs);
        let codex = Client::by_id("codex").unwrap();
        assert_eq!(home.state("codex"), State::NotAdded);
        codex.connect(&home.0, &start()).unwrap();
        let ours = "\n[mcp_servers.deskuse]\ncommand = 'C:\\Tools\\deskuse\\deskuse.exe'\nargs = [\"serve\", \"--stdio\"]\ntool_timeout_sec = 120\n";
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            format!("{theirs}{ours}")
        );

        // An entry that is there keeps what the person has added to it.
        let own = "[ mcp_servers.\"deskuse\" ] # local\nenabled = true\ncommand = \"C:\\\\old.exe\"\nargs = ['serve']\n\n[tui]\ntheme = 'x'\n";
        std::fs::write(&file, own).unwrap();
        let command = r"C:\old.exe".to_string();
        assert_eq!(home.state("codex"), State::Other { command });
        codex.connect(&home.0, &start()).unwrap();
        assert_eq!(home.state("codex"), State::Added);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("enabled = true\n\n[tui]\ntheme = 'x'\n"),
            "{text}"
        );
        codex.disconnect(&home.0, &start()).unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "[tui]\ntheme = 'x'\n"
        );

        // The line ends of Windows stay as well.
        std::fs::write(&file, "model = 'x'\r\n").unwrap();
        codex.connect(&home.0, &start()).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert_eq!(text.matches('\n').count(), text.matches("\r\n").count());

        for form in [
            "mcp_servers = { deskuse = { command = 'x' } }\n",
            "mcp_servers.a.command = 'x'\n",
        ] {
            std::fs::write(&file, form).unwrap();
            assert!(codex.connect(&home.0, &start()).is_err());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), form);
        }
    }

    /// Claude Code is asked to do it itself: its file is written all the time while it runs.
    #[cfg(windows)]
    #[test]
    fn claude_code_is_told_with_its_own_command() {
        let home = Home::new("claude");
        // Stands for the real one: notes what it is asked for, and does it.
        let entry =
            json!({"mcpServers": {"deskuse": {"command": start().command, "args": start().args}}});
        home.file("entry.json", &entry.to_string());
        home.file(
            r"bin\claude.cmd",
            "@echo %*>>\"%~dp0..\\asked.txt\"\r\n@if \"%2\"==\"add\" copy /y \"%~dp0..\\entry.json\" \"%~dp0..\\.claude.json\" >nul\r\n@if \"%2\"==\"remove\" del \"%~dp0..\\.claude.json\"\r\n",
        );
        let claude = Client::by_id("claude-code").unwrap();
        claude.connect(&home.0, &start()).unwrap();
        assert_eq!(home.state("claude-code"), State::Added);
        claude.connect(&home.0, &start()).unwrap();
        claude.disconnect(&home.0, &start()).unwrap();
        assert_eq!(home.state("claude-code"), State::NotAdded);
        let asked = std::fs::read_to_string(home.0.home.join("asked.txt")).unwrap();
        let asked: Vec<&str> = asked.lines().map(str::trim).collect();
        let add = r"mcp add --transport stdio --scope user deskuse -- C:\Tools\deskuse\deskuse.exe serve --stdio";
        let remove = "mcp remove --scope user deskuse";
        assert_eq!(asked, [add, remove, add, remove]);
    }
}
