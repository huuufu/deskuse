//! The settings the console shows and changes.
//!
//! [`FIELDS`] describes every one of them, and the rest follows from that table: what the page
//! gets, what is accepted, and where it is written. A key is the path of the value in
//! `config.json`. Nothing outside the table can be read or changed here, so no secret can.
//!
//! A change goes into the file, not into the configuration this server runs with. That one
//! also holds the options of the command line, which are meant for one run only. In the file
//! only the changed values are replaced: the person's layout, and keys that this version does
//! not know, stay as they are.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use anyhow::{Context, Result};
use parking_lot::Mutex;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value};
use winuse_common::{replace_config_file, AppConfig, ControlGuardConfig, Locale, Word, LANG_AUTO};

struct Field {
    key: &'static str,
    /// The part of the settings page it belongs to.
    group: &'static str,
    kind: Kind,
    /// In force at once. The others are read when the server starts.
    live: bool,
    /// The change that gives the AI more room or the person less control. The page asks
    /// before it sends one.
    loosens: Option<Loosens>,
}

enum Kind {
    Bool,
    Int {
        min: u64,
        max: u64,
    },
    Choice(fn() -> Vec<&'static str>),
    /// Names of sites, in the form `winuse_common::host_is_blocked_site` compares with.
    Sites,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Loosens {
    On,
    Off,
    Any,
    /// Of a wait: a shorter one.
    Lower,
    /// Of a wait: a shorter one, or any in place of 0, which stands for "until I say so".
    LowerOrFromZero,
}

impl Field {
    const fn new(group: &'static str, key: &'static str, kind: Kind) -> Self {
        Self {
            key,
            group,
            kind,
            live: false,
            loosens: None,
        }
    }

    const fn live(mut self) -> Self {
        self.live = true;
        self
    }

    const fn loosens(mut self, by: Loosens) -> Self {
        self.loosens = Some(by);
        self
    }

    /// Where the value is in the configuration, as a JSON pointer.
    fn pointer(&self) -> String {
        format!("/{}", self.key.replace('.', "/"))
    }

    fn read(&self, config: &Value) -> Value {
        let place = config.pointer(&self.pointer());
        place.cloned().unwrap_or_default()
    }

    fn write(&self, config: &mut Value, value: Value) {
        if let Some(place) = config.pointer_mut(&self.pointer()) {
            *place = value;
        }
    }

    /// What `asked` makes of the value the file has `now`. A list can be asked for as a whole
    /// or by what is added and removed. The page does the latter: entries that somebody else
    /// has put into the file since the page was opened stay there.
    fn next(&self, asked: Value, now: Value) -> Result<Value, Refusal> {
        let asked = match (&self.kind, asked) {
            (Kind::Sites, Value::Object(edit)) => edited(now, &edit)?,
            (_, whole) => whole,
        };
        self.check(asked)
    }

    /// The value as it is written, or what is wrong with it.
    fn check(&self, value: Value) -> Result<Value, Refusal> {
        match &self.kind {
            Kind::Bool if value.is_boolean() => Ok(value),
            Kind::Bool => Err(Refusal::NotOnOrOff),
            Kind::Int { min, max } => match value.as_u64() {
                Some(n) if (*min..=*max).contains(&n) => Ok(value),
                _ => Err(Refusal::OutOfRange(*min, *max)),
            },
            Kind::Choice(choices) => {
                let choices = choices();
                if value.as_str().is_some_and(|v| choices.contains(&v)) {
                    Ok(value)
                } else {
                    Err(Refusal::NoSuchChoice(choices))
                }
            }
            Kind::Sites => sites(&value),
        }
    }
}

const MAX_SITES: usize = 500;

/// The one setting that is in force whatever becomes of the file: a person who takes the mouse
/// away from the AI must not be told that a comma is missing.
const LOOK_ONLY: &str = "control_guard.look_only";

const FIELDS: &[Field] = &[
    // What is drawn on the desktop. Nothing in this group changes what the AI may do.
    Field::new("overlay", "control_guard.overlay.pointer", Kind::Bool).live(),
    Field::new("overlay", "control_guard.enable_amber_border", Kind::Bool).live(),
    Field::new("overlay", "control_guard.overlay.status", Kind::Bool).live(),
    Field::new(
        "overlay",
        "control_guard.overlay.linger_sec",
        Kind::Int { min: 1, max: 600 },
    )
    .live(),
    Field::new(
        "overlay",
        "control_guard.overlay.motion",
        Kind::Choice(|| vec!["auto", "full", "reduced"]),
    )
    .live(),
    Field::new(
        "overlay",
        "control_guard.overlay.show_in_recordings",
        Kind::Bool,
    )
    .live(),
    // How a person takes over, and how the AI gets control back.
    Field::new("takeover", LOOK_ONLY, Kind::Bool)
        .live()
        .loosens(Loosens::Off),
    // The hand of the person does not interrupt what happens in the background.
    Field::new("takeover", "control_guard.prefer_background", Kind::Bool)
        .live()
        .loosens(Loosens::On),
    Field::new("takeover", "control_guard.enable_human_yield", Kind::Bool).loosens(Loosens::Off),
    Field::new("takeover", "control_guard.count_remote_input", Kind::Bool)
        .live()
        .loosens(Loosens::Off),
    Field::new(
        "takeover",
        "control_guard.resume_after_idle_sec",
        Kind::Int { min: 0, max: 3600 },
    )
    .live()
    .loosens(Loosens::LowerOrFromZero),
    Field::new(
        "takeover",
        "control_guard.human_yield_cooldown_ms",
        Kind::Int {
            min: 0,
            max: 60_000,
        },
    )
    .loosens(Loosens::Lower),
    Field::new("takeover", "control_guard.enable_global_hotkey", Kind::Bool).loosens(Loosens::Off),
    // The picture the AI gets.
    Field::new(
        "picture",
        "capture.max_image_edge",
        Kind::Int {
            min: 640,
            max: 3840,
        },
    ),
    // The encoder uses nothing outside of this range.
    Field::new(
        "picture",
        "capture.jpeg_quality",
        Kind::Int { min: 40, max: 98 },
    ),
    Field::new("picture", "capture.enable_ocr_fallback", Kind::Bool),
    // What the AI can use besides the screen.
    Field::new("tools", "system_tools.enable_shell", Kind::Bool).loosens(Loosens::On),
    Field::new("tools", "system_tools.enable_filesystem", Kind::Bool).loosens(Loosens::On),
    Field::new("tools", "system_tools.enable_documents", Kind::Bool).loosens(Loosens::On),
    Field::new("tools", "system_tools.enable_browser", Kind::Bool).loosens(Loosens::On),
    Field::new("tools", "system_tools.enable_chrome_extension", Kind::Bool).loosens(Loosens::On),
    Field::new("tools", "system_tools.chrome_allow_javascript", Kind::Bool).loosens(Loosens::On),
    Field::new("tools", "system_tools.chrome_blocked_sites", Kind::Sites).loosens(Loosens::Any),
    // On: actions of high risk run without asking.
    Field::new("approvals", "autonomous_mode", Kind::Bool).loosens(Loosens::On),
    Field::new("language", "language", Kind::Choice(languages)),
];

fn languages() -> Vec<&'static str> {
    let compiled = Locale::all().map(Locale::tag);
    std::iter::once(LANG_AUTO).chain(compiled).collect()
}

fn field(key: &str) -> Option<&'static Field> {
    FIELDS.iter().find(|f| f.key == key)
}

/// The list `now` without `remove` and with `add` at its end.
fn edited(now: Value, edit: &Map<String, Value>) -> Result<Value, Refusal> {
    let part = |name: &str| match edit.get(name) {
        None => Ok(Vec::new()),
        Some(Value::Array(list)) => Ok(list.clone()),
        Some(_) => Err(Refusal::NotAList),
    };
    let (add, remove) = (part("add")?, part("remove")?);
    let known = edit.keys().all(|k| k == "add" || k == "remove");
    let (true, Value::Array(mut list)) = (known, now) else {
        return Err(Refusal::NotAList);
    };
    list.retain(|entry| !remove.contains(entry));
    list.extend(add);
    Ok(list.into())
}

/// A list of sites: trimmed, in lower case, each one once.
fn sites(value: &Value) -> Result<Value, Refusal> {
    let list = value.as_array().ok_or(Refusal::NotAList)?;
    if list.len() > MAX_SITES {
        return Err(Refusal::TooMany(MAX_SITES));
    }
    let mut kept: Vec<String> = Vec::with_capacity(list.len());
    for entry in list {
        let site = entry.as_str().ok_or(Refusal::NotAList)?.trim();
        let site = site.to_ascii_lowercase();
        if !is_site(&site) {
            return Err(Refusal::NotASite(site.chars().take(60).collect()));
        }
        if !kept.contains(&site) {
            kept.push(site);
        }
    }
    Ok(kept.into())
}

/// `example.com`, `*.example.com` or `*word*`. An address or a path would never match a host
/// name, and a rule that does nothing is worse than an error.
fn is_site(site: &str) -> bool {
    let word = site.strip_prefix('*').and_then(|s| s.strip_suffix('*'));
    let name = word.unwrap_or_else(|| site.strip_prefix("*.").unwrap_or(site));
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_');
    let words = word.is_some() || !(name.starts_with('.') || name.contains(".."));
    !name.is_empty() && site.len() <= 253 && name.chars().all(allowed) && words
}

/// Why a change was not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Refusal {
    Unknown,
    Locked(LockedBy),
    NotOnOrOff,
    OutOfRange(u64, u64),
    NoSuchChoice(Vec<&'static str>),
    NotAList,
    TooMany(usize),
    NotASite(String),
    /// See `RuntimeState::own_input_just_sent`.
    OwnInput,
    /// The file could not be read or written.
    File(String),
    /// The same, but the change is in force until the server ends.
    NotKept(String),
}

impl Refusal {
    fn text(&self, locale: Locale) -> String {
        match self {
            Self::Unknown => locale.t("settings.err.unknown").to_string(),
            Self::Locked(LockedBy::CommandLine) => {
                locale.t("settings.err.command_line").to_string()
            }
            Self::Locked(LockedBy::Environment) => locale.t("settings.err.environment").to_string(),
            Self::NotOnOrOff => locale.t("settings.err.not_on_or_off").to_string(),
            Self::OutOfRange(min, max) => {
                locale.tf("settings.err.range", &[("min", min), ("max", max)])
            }
            Self::NoSuchChoice(choices) => {
                locale.tf("settings.err.choice", &[("choices", &choices.join(", "))])
            }
            Self::NotAList => locale.t("settings.err.not_a_list").to_string(),
            Self::TooMany(max) => locale.tf("settings.err.too_many", &[("max", max)]),
            Self::NotASite(entry) => locale.tf("settings.err.not_a_site", &[("entry", entry)]),
            Self::OwnInput => locale.t("settings.err.own_input").to_string(),
            Self::File(why) => locale.tf("settings.err.file", &[("why", why)]),
            Self::NotKept(why) => locale.tf("settings.err.not_kept", &[("why", why)]),
        }
    }
}

/// What was said when the server was started and stands above the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LockedBy {
    CommandLine,
    Environment,
}

/// Puts the settings in force that can change while the server runs.
type ApplyLive = Box<dyn Fn(&ControlGuardConfig) + Send + Sync>;
/// Passes something on to the other servers of this desktop.
type Tell = Box<dyn Fn(Word) + Send + Sync>;

/// The settings of this server: the file they are kept in, and what is in force.
pub struct SettingsStore {
    path: PathBuf,
    /// The configuration this server runs with, with the options of the command line.
    running: Mutex<Value>,
    locked: Vec<(&'static str, LockedBy)>,
    open: Vec<&'static str>,
    apply: Option<ApplyLive>,
    tell: Option<Tell>,
}

impl SettingsStore {
    /// `running` is the configuration the server starts with.
    pub fn new(running: &AppConfig) -> Self {
        Self {
            path: running.config_file_path(),
            running: Mutex::new(serde_json::to_value(running).unwrap_or_default()),
            locked: Vec::new(),
            open: Vec::new(),
            apply: None,
            tell: None,
        }
    }

    /// `key`, or everything below it, was decided when the server was started. Changing the
    /// file would do nothing that the person can see, so it is refused.
    pub fn locked(mut self, key: &'static str, by: LockedBy) -> Self {
        self.locked.push((key, by));
        self
    }

    /// `key` can be changed although what it belongs to is locked.
    pub fn open(mut self, key: &'static str) -> Self {
        self.open.push(key);
        self
    }

    /// `apply` puts changes in force while the server runs. Without it every change waits for
    /// the next start.
    pub fn applied_with(
        mut self,
        apply: impl Fn(&ControlGuardConfig) + Send + Sync + 'static,
    ) -> Self {
        self.apply = Some(Box::new(apply));
        self
    }

    /// `tell` lets the other servers of this desktop know what the person has changed.
    pub fn telling(mut self, tell: impl Fn(Word) + Send + Sync + 'static) -> Self {
        self.tell = Some(Box::new(tell));
        self
    }

    /// What decided the setting `key` when the server was started.
    pub fn locked_by(&self, key: &str) -> Option<LockedBy> {
        if self.open.contains(&key) {
            return None;
        }
        let below = |locked: &str| {
            let rest = key.strip_prefix(locked);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        self.locked
            .iter()
            .find(|(k, _)| below(k))
            .map(|(_, by)| *by)
    }

    fn is_live(&self, field: &Field) -> bool {
        field.live && self.apply.is_some()
    }

    /// Let the AI only look, or act again, as the person has chosen in the tray menu. An error
    /// says in the language of the person why it holds only until this server ends.
    pub fn set_look_only(&self, look_only: bool, locale: Locale) -> Result<(), String> {
        let mut changes = Map::new();
        changes.insert(LOOK_ONLY.into(), look_only.into());
        self.change(Changes(changes))
            .map(|_| ())
            .map_err(|refused| {
                let why = refused.values().map(|why| why.text(locale));
                why.collect::<Vec<_>>().join(" ")
            })
    }

    /// Another server has changed the settings, or lets its AI only look.
    pub fn heard(&self, word: Word) {
        let mut running = self.running.lock();
        let changes: Vec<_> = match word {
            // It holds already; from now on the page shows it.
            Word::LookOnly => field(LOOK_ONLY)
                .map(|field| (field, Value::Bool(true)))
                .into_iter()
                .collect(),
            // The file counts, not the word. A server with another file finds nothing new.
            Word::Settings => match self.read_file() {
                Ok((_, file)) => FIELDS
                    .iter()
                    .filter(|field| self.is_live(field) && self.locked_by(field.key).is_none())
                    .map(|field| (field, field.read(&file)))
                    .collect(),
                Err(e) => return tracing::warn!("the changed settings: {e:#}"),
            },
            Word::Stop | Word::Resume => return,
        };
        self.put_in_force(&mut running, changes);
    }

    /// Put these values in force now, if they are not already.
    fn put_in_force(&self, running: &mut Value, values: Vec<(&'static Field, Value)>) {
        let mut changed = false;
        for (field, value) in values {
            if field.read(running) != value {
                field.write(running, value);
                changed = true;
            }
        }
        if let (true, Some(apply)) = (changed, &self.apply) {
            apply(&guards_of(running));
        }
    }

    fn tell(&self, word: Word) {
        if let Some(tell) = &self.tell {
            tell(word);
        }
    }

    /// The guard settings that are in force.
    pub(super) fn running_guards(&self) -> ControlGuardConfig {
        guards_of(&self.running.lock())
    }

    /// Every setting with its value in the file, for the page.
    pub(super) fn describe(&self) -> Described {
        let running = self.running.lock().clone();
        let (file, file_error) = match self.read_file() {
            Ok((_, file)) => (file, None),
            Err(e) => (running.clone(), Some(format!("{e:#}"))),
        };
        let defaults = serde_json::to_value(AppConfig::default()).unwrap_or_default();
        let fields = FIELDS.iter().map(|field| {
            let locked_by = self.locked_by(field.key);
            let in_force = field.read(&running);
            let value = match locked_by {
                None if field.key != LOOK_ONLY => field.read(&file),
                _ => in_force.clone(),
            };
            let (kind, min, max, choices) = match &field.kind {
                Kind::Bool => ("bool", None, None, None),
                Kind::Int { min, max } => ("int", Some(*min), Some(*max), None),
                Kind::Choice(choices) => ("choice", None, None, Some(choices())),
                Kind::Sites => ("list", None, None, None),
            };
            DescribedField {
                key: field.key,
                group: field.group,
                kind,
                default: field.read(&defaults),
                min,
                max,
                choices,
                live: self.is_live(field),
                loosens: field.loosens,
                locked_by,
                restart_pending: value != in_force,
                value,
            }
        });
        Described {
            path: self.path.clone(),
            fields: fields.collect(),
            file_error,
        }
    }

    /// Make the changes, all of them or none.
    pub(super) fn change(&self, changes: Changes) -> Result<Done, BTreeMap<String, Refusal>> {
        // Held to the end, so that two pages cannot write or apply over each other.
        let mut running = self.running.lock();
        let file = self.read_file();
        let now = |field: &Field| match &file {
            Ok((_, file)) => field.read(file),
            Err(_) => Value::Array(Vec::new()), // the change is refused below
        };
        let mut accepted: Vec<(&'static Field, Value)> = Vec::new();
        let mut refused = BTreeMap::new();
        for (key, value) in changes.0 {
            let checked = match field(&key) {
                None => Err(Refusal::Unknown),
                Some(field) => match self.locked_by(field.key) {
                    Some(by) => Err(Refusal::Locked(by)),
                    None => field.next(value, now(field)).map(|value| (field, value)),
                },
            };
            match checked {
                Ok(change) => accepted.push(change),
                Err(why) => {
                    refused.insert(key, why);
                }
            }
        }
        if !refused.is_empty() {
            return Err(refused);
        }
        if accepted.is_empty() {
            return Ok(Done::default());
        }

        // Before anything that can fail.
        let look_only = accepted
            .iter()
            .find(|(field, _)| field.key == LOOK_ONLY && self.is_live(field));
        if let Some((field, value)) = look_only.cloned() {
            self.put_in_force(&mut running, vec![(field, value)]);
        }
        let holds_back = field(LOOK_ONLY).is_some_and(|field| field.read(&running) == true);
        let written = file.and_then(|(text, _)| self.write_file(text, &accepted));
        // The neighbours read the file. What is not in it they have to be told.
        self.tell(Word::Settings);
        if holds_back {
            self.tell(Word::LookOnly);
        }
        if let Err(e) = written {
            tracing::error!("the settings could not be written: {e:#}");
            let why = |field: &Field| match field.key {
                LOOK_ONLY => Refusal::NotKept(format!("{e:#}")),
                _ => Refusal::File(format!("{e:#}")),
            };
            let keys = accepted.iter().map(|(field, _)| *field);
            return Err(keys.map(|f| (f.key.to_string(), why(f))).collect());
        }
        let mut done = Done::default();
        let mut live = Vec::new();
        for (field, value) in accepted {
            tracing::info!("{} was changed by the person", field.key);
            if field.read(&running) == value {
                done.applied.push(field.key);
            } else if self.is_live(field) {
                live.push((field, value));
                done.applied.push(field.key);
            } else {
                done.restart_needed.push(field.key);
            }
        }
        self.put_in_force(&mut running, live);
        Ok(done)
    }

    /// The text of the file, and the configuration it stands for. A file that is gone is an
    /// error: this server started with one, and values that nobody chose must not take the
    /// place of those it had.
    fn read_file(&self) -> Result<(String, Value)> {
        let text = std::fs::read_to_string(&self.path)
            .with_context(|| format!("failed reading config at {}", self.path.display()))?;
        let config = decode(&text)
            .with_context(|| format!("failed decoding config at {}", self.path.display()))?;
        Ok((text, config))
    }

    /// Put the values into the file and leave the rest of it as it is.
    fn write_file(&self, mut text: String, changes: &[(&'static Field, Value)]) -> Result<()> {
        for (field, value) in changes {
            let path: Vec<&str> = field.key.split('.').collect();
            text = set_in(&text, &path, value)?;
        }
        // Never a file the next start would trip over.
        decode(&text)?;
        replace_config_file(&self.path, &text)
    }
}

/// The configuration a file stands for, with the defaults of what it leaves out.
fn decode(text: &str) -> Result<Value> {
    Ok(serde_json::to_value(serde_json::from_str::<AppConfig>(
        text,
    )?)?)
}

/// The members of a JSON object with the text of their values, in the order of the file.
struct Members<'a>(Vec<(String, &'a RawValue)>);

impl<'de: 'a, 'a> Deserialize<'de> for Members<'a> {
    fn deserialize<D: Deserializer<'de>>(json: D) -> Result<Self, D::Error> {
        struct Reader;
        impl<'de> Visitor<'de> for Reader {
            type Value = Vec<(String, &'de RawValue)>;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut members = Vec::new();
                while let Some(member) = map.next_entry()? {
                    members.push(member);
                }
                Ok(members)
            }
        }
        json.deserialize_map(Reader).map(Self)
    }
}

/// `text`, a JSON object, with `value` at `path` and every other character as it was: the
/// order, the layout, and members that this version does not know.
fn set_in(text: &str, path: &[&str], value: &Value) -> serde_json::Result<String> {
    let [name, below @ ..] = path else {
        return serde_json::to_string_pretty(value);
    };
    let members: Members = serde_json::from_str(text)?;
    let old = members.0.iter().rev().find(|(known, _)| known == name);
    let Some(old) = old.map(|(_, raw)| raw.get()) else {
        // A new first member, laid out like the one that was the first.
        let (start, rest) = text.split_at(text.find('{').map_or(0, |at| at + 1));
        let space = &rest[..rest.len() - rest.trim_start().len()];
        let new = set_in("{}", below, value)?;
        let comma = if members.0.is_empty() { "" } else { "," };
        return Ok(format!("{start}{space}\"{name}\": {new}{comma}{rest}"));
    };
    let at = old.as_ptr() as usize - text.as_ptr() as usize;
    let new = if below.is_empty() {
        // A list has several lines, which begin where its own line begins.
        let line = text[..at].rsplit('\n').next().unwrap_or_default();
        let indent = &line[..line.len() - line.trim_start().len()];
        serde_json::to_string_pretty(value)?.replace('\n', &format!("\n{indent}"))
    } else {
        set_in(old, below, value)?
    };
    Ok([&text[..at], &new, &text[at + old.len()..]].concat())
}

fn guards_of(config: &Value) -> ControlGuardConfig {
    serde_json::from_value(config["control_guard"].clone()).unwrap_or_default()
}

/// The answer to `GET /api/local/settings`.
#[derive(Serialize)]
pub(super) struct Described {
    path: PathBuf,
    fields: Vec<DescribedField>,
    /// The file cannot be read. The values are those in force, and nothing can be changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    file_error: Option<String>,
}

#[derive(Serialize)]
struct DescribedField {
    key: &'static str,
    group: &'static str,
    kind: &'static str,
    /// In the file, or in force when the setting is locked.
    value: Value,
    default: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    min: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    choices: Option<Vec<&'static str>>,
    live: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    loosens: Option<Loosens>,
    #[serde(skip_serializing_if = "Option::is_none")]
    locked_by: Option<LockedBy>,
    /// The value is not in force yet.
    restart_pending: bool,
}

/// New values by their keys.
#[derive(Deserialize)]
#[serde(transparent)]
pub(super) struct Changes(Map<String, Value>);

impl Changes {
    /// Whether they do nothing but let the AI only look. That is never refused.
    pub fn only_hold_back(&self) -> bool {
        self.0.len() == 1 && self.0.get(LOOK_ONLY) == Some(&Value::Bool(true))
    }

    /// Refuse everything for one reason.
    pub fn refuse(self, why: &Refusal) -> BTreeMap<String, Refusal> {
        let keys = self.0.into_iter();
        keys.map(|(key, _)| (key, why.clone())).collect()
    }
}

/// What became of the changes: in force, or written and waiting for a restart.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct Done {
    applied: Vec<&'static str>,
    restart_needed: Vec<&'static str>,
}

/// The answer to `POST /api/local/settings`.
#[derive(Serialize)]
pub(super) struct Answer {
    ok: bool,
    #[serde(flatten)]
    done: Done,
    errors: BTreeMap<String, String>,
}

impl Answer {
    pub fn new(result: Result<Done, BTreeMap<String, Refusal>>, locale: Locale) -> Self {
        let (ok, done, refused) = match result {
            Ok(done) => (true, done, BTreeMap::new()),
            Err(refused) => (false, Done::default(), refused),
        };
        let text = |(key, why): (String, Refusal)| (key, why.text(locale));
        Self {
            ok,
            done,
            errors: refused.into_iter().map(text).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The table and the configuration belong together: every key exists, is there once, and
    /// its default is a value that the console itself would accept.
    #[test]
    fn every_setting_exists_and_its_default_is_valid() {
        let defaults = serde_json::to_value(AppConfig::default()).unwrap();
        let mut keys = std::collections::BTreeSet::new();
        for field in FIELDS {
            assert!(keys.insert(field.key), "{} is there twice", field.key);
            let default = field.read(&defaults);
            assert!(!default.is_null(), "{} is not in config.json", field.key);
            assert_eq!(field.check(default.clone()), Ok(default), "{}", field.key);
            // Only the guard settings can be applied to a running server.
            assert!(!field.live || field.key.starts_with("control_guard."));
            for secret in ["token", "secret", "password", "auth", "tunnel"] {
                assert!(!field.key.contains(secret), "{}", field.key);
            }
        }
    }

    #[test]
    fn what_loosens_the_rules_is_marked() {
        let marked: Vec<_> = FIELDS
            .iter()
            .filter_map(|f| f.loosens.map(|by| (f.key, by)))
            .collect();
        let expected = [
            ("control_guard.look_only", Loosens::Off),
            ("control_guard.prefer_background", Loosens::On),
            ("control_guard.enable_human_yield", Loosens::Off),
            ("control_guard.count_remote_input", Loosens::Off),
            (
                "control_guard.resume_after_idle_sec",
                Loosens::LowerOrFromZero,
            ),
            ("control_guard.human_yield_cooldown_ms", Loosens::Lower),
            ("control_guard.enable_global_hotkey", Loosens::Off),
            ("system_tools.enable_shell", Loosens::On),
            ("system_tools.enable_filesystem", Loosens::On),
            ("system_tools.enable_documents", Loosens::On),
            ("system_tools.enable_browser", Loosens::On),
            ("system_tools.enable_chrome_extension", Loosens::On),
            ("system_tools.chrome_allow_javascript", Loosens::On),
            ("system_tools.chrome_blocked_sites", Loosens::Any),
            ("autonomous_mode", Loosens::On),
        ];
        assert_eq!(marked, expected);
        // Whatever is added to these groups needs a mark, or a reason to stand here.
        let unmarked: Vec<_> = FIELDS
            .iter()
            .filter(|f| matches!(f.group, "takeover" | "tools" | "approvals"))
            .filter(|f| f.loosens.is_none())
            .map(|f| f.key)
            .collect();
        assert_eq!(unmarked, [""; 0]);
    }

    /// The person's file: their order and layout, a key of another version, and only what they
    /// wanted to change.
    #[test]
    fn only_the_value_is_replaced_in_the_text_of_the_file() {
        let file = r#"{
  "my_note": "keep }, \"this\"",
  "system_tools": {
    "future_tool": {"on": [1, 2.50]},
    "chrome_blocked_sites": ["a.com"],
    "enable_shell": true
  },
  "capture": {},
  "language": "auto"
}
"#;
        let set = |text: &str, key: &str, value: Value| {
            let path: Vec<&str> = key.split('.').collect();
            set_in(text, &path, &value).unwrap()
        };
        assert_eq!(
            set(file, "system_tools.enable_shell", json!(false)),
            file.replace("_shell\": true", "_shell\": false")
        );
        assert_eq!(
            set(file, "language", json!("ja")),
            file.replace("auto", "ja")
        );
        let sites = json!(["a.com", "b.com"]);
        assert_eq!(
            set(file, "system_tools.chrome_blocked_sites", sites),
            file.replace("[\"a.com\"]", "[\n      \"a.com\",\n      \"b.com\"\n    ]")
        );
        // What is not there yet comes first in its object.
        assert_eq!(
            set(file, "autonomous_mode", json!(false)),
            file.replacen("{\n", "{\n  \"autonomous_mode\": false,\n", 1)
        );
        assert_eq!(
            set(file, "capture.jpeg_quality", json!(60)),
            file.replace("\"capture\": {}", "\"capture\": {\"jpeg_quality\": 60}")
        );
        let overlay = "control_guard.overlay.pointer";
        assert_eq!(
            set("{}", overlay, json!(true)),
            r#"{"control_guard": {"overlay": {"pointer": true}}}"#
        );
        assert!(set_in("[]", &["language"], &json!("ja")).is_err());
    }

    #[test]
    fn a_list_can_be_changed_by_what_is_added_and_removed() {
        let field = field("system_tools.chrome_blocked_sites").unwrap();
        let now = json!(["a.com", "b.com", "c.com"]);
        let next = |edit: Value| field.next(edit, now.clone());
        assert_eq!(
            next(json!({"add": ["D.com", "a.com"], "remove": ["b.com", "gone.com"]})),
            Ok(json!(["a.com", "c.com", "d.com"]))
        );
        assert_eq!(next(json!({})), Ok(now.clone()));
        assert_eq!(next(json!(["x.com"])), Ok(json!(["x.com"])));
        for wrong in [json!({"add": "x.com"}), json!({"set": []}), json!("x.com")] {
            assert_eq!(next(wrong), Err(Refusal::NotAList));
        }
        assert!(matches!(
            next(json!({"add": ["http://x"]})),
            Err(Refusal::NotASite(_))
        ));
    }

    #[test]
    fn a_value_of_the_wrong_kind_or_out_of_range_is_refused() {
        let check = |key: &str, value: Value| field(key).unwrap().check(value);
        let pointer = "control_guard.overlay.pointer";
        assert_eq!(check(pointer, json!(false)), Ok(json!(false)));
        for wrong in [json!("false"), json!(0), json!(null)] {
            assert_eq!(check(pointer, wrong), Err(Refusal::NotOnOrOff));
        }
        let linger = "control_guard.overlay.linger_sec";
        assert_eq!(check(linger, json!(1)), Ok(json!(1)));
        assert_eq!(check(linger, json!(600)), Ok(json!(600)));
        for wrong in [json!(0), json!(601), json!(-1), json!(1.5), json!("12")] {
            assert_eq!(check(linger, wrong), Err(Refusal::OutOfRange(1, 600)));
        }
        let motion = "control_guard.overlay.motion";
        assert_eq!(check(motion, json!("full")), Ok(json!("full")));
        for wrong in [json!("fast"), json!("Full"), json!(true)] {
            assert!(matches!(
                check(motion, wrong),
                Err(Refusal::NoSuchChoice(_))
            ));
        }
        assert_eq!(check("language", json!("en")), Ok(json!("en")));
        assert!(check("language", json!("tlh")).is_err());
        assert!(field("auth.local_bearer_token").is_none());
    }

    #[test]
    fn blocked_sites_are_host_names_and_nothing_else() {
        let sites = |list: Value| {
            field("system_tools.chrome_blocked_sites")
                .unwrap()
                .check(list)
        };
        assert_eq!(
            sites(json!([
                " PayPal.com ",
                "*bank*",
                "*.wise.com",
                "paypal.com"
            ])),
            Ok(json!(["paypal.com", "*bank*", "*.wise.com"]))
        );
        assert_eq!(sites(json!([])), Ok(json!([])));
        for wrong in [
            "https://paypal.com",
            "paypal.com/login",
            "pay pal",
            "",
            "**",
            "*",
            "*.",
            ".com",
            "b\u{fc}cher.de",
            "a..b",
        ] {
            let refused = sites(json!(["ok.com", wrong]));
            assert_eq!(refused, Err(Refusal::NotASite(wrong.into())), "{wrong}");
        }
        assert_eq!(sites(json!("paypal.com")), Err(Refusal::NotAList));
        assert_eq!(sites(json!([1])), Err(Refusal::NotAList));
        let many: Vec<_> = (0..=MAX_SITES).map(|n| format!("s{n}.com")).collect();
        assert_eq!(sites(json!(many)), Err(Refusal::TooMany(MAX_SITES)));
        // What is accepted does what the person expects of it.
        let blocked = [
            "paypal.com".to_string(),
            "*.wise.com".into(),
            "*bank*".into(),
        ];
        for host in ["www.paypal.com", "wise.com", "a.wise.com", "mybank.example"] {
            assert!(
                winuse_common::host_is_blocked_site(host, &blocked),
                "{host}"
            );
        }
    }

    #[test]
    fn an_option_locks_its_setting_and_a_section_everything_in_it() {
        let store = SettingsStore::new(&AppConfig::default())
            .locked("control_guard", LockedBy::CommandLine)
            .locked("language", LockedBy::Environment);
        let by = |key: &str| store.locked_by(key);
        assert_eq!(
            by("control_guard.overlay.motion"),
            Some(LockedBy::CommandLine)
        );
        assert_eq!(by("language"), Some(LockedBy::Environment));
        assert_eq!(by("autonomous_mode"), None);
    }

    /// Every reason has a text in every language, with its values filled in.
    #[test]
    fn a_refusal_is_explained_in_every_language() {
        for why in [
            Refusal::Unknown,
            Refusal::Locked(LockedBy::CommandLine),
            Refusal::Locked(LockedBy::Environment),
            Refusal::NotOnOrOff,
            Refusal::OutOfRange(1, 600),
            Refusal::NoSuchChoice(vec!["auto", "full"]),
            Refusal::NotAList,
            Refusal::TooMany(500),
            Refusal::NotASite("https://x".into()),
            Refusal::OwnInput,
            Refusal::File("disk full".into()),
            Refusal::NotKept("disk full".into()),
        ] {
            for locale in Locale::all() {
                let text = why.text(locale);
                assert!(!text.is_empty() && !text.contains('{'), "{locale}: {text}");
            }
        }
        assert!(Refusal::OutOfRange(1, 600).text(Locale::EN).contains("600"));
    }
}
