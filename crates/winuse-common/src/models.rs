use std::borrow::Cow;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::clock::UtcTimestamp;
use crate::i18n::LocalizedText;

/// Bounds of a mouse drag's duration. The tool schema advertises exactly this range; the tool
/// layer and the input layer both clamp to it (the guest agent receives the value directly).
pub const DRAG_DURATION_MS_MIN: u64 = 60;
pub const DRAG_DURATION_MS_MAX: u64 = 3000;
pub const DRAG_DURATION_MS_DEFAULT: u64 = 280;

/// Duration actually used for a drag: the default when none is requested, otherwise the
/// request clamped to `DRAG_DURATION_MS_MIN..=DRAG_DURATION_MS_MAX`.
pub fn clamp_drag_duration_ms(requested: Option<u64>) -> u64 {
    requested
        .unwrap_or(DRAG_DURATION_MS_DEFAULT)
        .clamp(DRAG_DURATION_MS_MIN, DRAG_DURATION_MS_MAX)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    #[inline]
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }

    #[inline]
    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    #[inline]
    pub fn center(&self) -> (i32, i32) {
        ((self.left + self.right) / 2, (self.top + self.bottom) / 2)
    }

    #[inline]
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    #[inline]
    pub fn area(&self) -> i64 {
        self.width() as i64 * self.height() as i64
    }

    #[inline]
    pub fn is_valid(&self) -> bool {
        self.width() > 0 && self.height() > 0
    }

    /// The smallest rectangle around both.
    pub fn union(&self, other: Rect) -> Rect {
        Rect::new(
            self.left.min(other.left),
            self.top.min(other.top),
            self.right.max(other.right),
            self.bottom.max(other.bottom),
        )
    }

    /// What both have in common.
    pub fn intersection(&self, other: Rect) -> Option<Rect> {
        let common = Rect::new(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        );
        common.is_valid().then_some(common)
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.left < other.right
            && self.right > other.left
            && self.top < other.bottom
            && self.bottom > other.top
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub index: usize,
    pub name: String,
    pub is_primary: bool,
    pub rect: Rect,
    pub work_rect: Rect,
    pub dpi_x: u32,
    pub dpi_y: u32,
    pub scale_factor: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub pid: u32,
    pub class_name: String,
    pub rect: Rect,
    pub is_visible: bool,
    pub is_minimized: bool,
    pub is_maximized: bool,
    pub is_foreground: bool,
    pub is_responding: bool,
}

/// Whether a box is ticked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Checked {
    Yes,
    No,
    /// Some of what it stands for is, and some is not.
    Partly,
}

/// What a control tells of its state. What it does not tell is missing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlState {
    /// Of a box, a switch, or a button that stays down.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<Checked>,
    /// The radio button, the tab or the entry that is chosen.
    pub selected: bool,
    /// Whether the branch, the section, the list or the menu of it is open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<bool>,
}

/// What stands in one of the other columns of a row.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RowCell {
    /// The head of the column, empty when it has none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub head: String,
    pub text: String,
}

impl RowCell {
    /// The cell as an answer shows it, with a text that is no longer than `most`.
    fn shown(&self, most: usize) -> String {
        let text = shortened(&self.text, most);
        match self.head.as_str() {
            "" => text,
            head => format!("{head}: {text}"),
        }
    }
}

/// Longest text in a control that an answer shows.
const SHOWN_MAX: usize = 200;
/// The same for all columns of a row together.
const ROW_SHOWN_MAX: usize = 600;
/// Longest text on a control that is a part of what it is called.
const WORD_SHOWN_MAX: usize = 80;
/// So much of a long text is looked through for what a call names.
const KEPT_MAX: usize = 4_000;

/// The beginning of a long text, with a sign that it goes on.
fn shortened(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}\u{2026}", &text[..end]),
        None => text.to_string(),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ElementNode {
    pub element_id: u32,
    pub name: String,
    pub control_type: String,
    pub automation_id: String,
    pub class_name: String,
    /// The text in it. An answer shows the beginning of a long one, see `shown_value`.
    pub value: Option<String>,
    /// The other columns of a row in a list. Each of them is looked for on its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<RowCell>,
    pub rect: Rect,
    /// Bounding rect mapped into the resized screenshot coordinate space.
    pub image_rect: Rect,
    pub is_enabled: bool,
    pub is_password: bool,
    pub is_interactive: bool,
    #[serde(default)]
    pub state: ControlState,
    pub source: String, // "uia" | "ocr"
    pub patterns: Vec<String>,
    /// Top-level root window HWND (`GA_ROOT`) owning this element (used for freshness & occlusion checks).
    pub hwnd: isize,
    /// Control's own native Win32 child HWND when exposed by UIA (`0` for windowless / OCR elements).
    /// Background `PostMessage` MUST ONLY target a non-zero child `native_hwnd`, never a top-level root `hwnd`.
    #[serde(default)]
    pub native_hwnd: isize,
    /// What it shows when its name does not say it: the texts in a row of a list, the word on a
    /// button that tells no name. For a button with only a picture it is the tool tip.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
    /// The top-level window that has told it: the one that was asked, or one that floats above
    /// that, such as an open menu. 0 when that is not known.
    #[serde(skip)]
    pub told_by: isize,
    pub runtime_id: Vec<i32>,
}

impl ElementNode {
    /// What a person would call it: its name, or what it shows when it has none. The rows of
    /// some programs are named like the kind of thing that they stand for, all of them alike.
    /// Such a name says nothing, and none of the words that can be read is in it.
    pub fn label(&self) -> Cow<'_, str> {
        let name = self.name.to_lowercase();
        // A single letter is in many names.
        let is_one = |word: &String| word.chars().count() > 1 || self.words.len() == 1;
        let says_a_word = |word: &String| is_one(word) && name.contains(&word.to_lowercase());
        if self.words.is_empty() || (!name.is_empty() && self.words.iter().any(says_a_word)) {
            Cow::Borrowed(&self.name)
        } else {
            let words = self
                .words
                .iter()
                .map(|word| shortened(word, WORD_SHOWN_MAX));
            Cow::Owned(words.collect::<Vec<_>>().join(", "))
        }
    }

    /// Take out of everything that it says what must not be seen. That has to be done with whole
    /// texts: of a number that has been cut in the middle nobody can tell that it is secret.
    pub fn redact(&mut self, redact: impl Fn(&str) -> String) {
        self.name = redact(&self.name);
        for word in &mut self.words {
            *word = redact(word);
        }
        if self.is_password {
            self.value = None;
            self.words.clear();
        }
        if let Some(value) = &mut self.value {
            *value = redact(value).chars().take(KEPT_MAX).collect();
        }
        for cell in &mut self.cells {
            // Its head can be what says that it is secret.
            let whole = redact(&cell.shown(usize::MAX));
            cell.text = match whole.strip_prefix(&cell.head) {
                Some(text) if !cell.head.is_empty() => text.trim_start_matches(": ").to_string(),
                _ => whole,
            };
        }
    }

    /// What is in it, as an answer shows it: its text, or the columns of a row with their heads.
    pub fn shown_value(&self) -> Option<String> {
        if self.is_password {
            return None;
        }
        if self.cells.is_empty() {
            let value = self.value.as_deref().filter(|value| !value.is_empty());
            return value.map(|value| shortened(value, SHOWN_MAX));
        }
        let cells = self.cells.iter().map(|cell| cell.shown(SHOWN_MAX));
        let cells = cells.collect::<Vec<_>>().join(", ");
        Some(shortened(&cells, ROW_SHOWN_MAX))
    }

    /// The state of a control in an answer. What says nothing new is left out: that something is
    /// not chosen, and that a list or a menu is closed, as they nearly always are.
    pub fn state_json(&self) -> Vec<(&'static str, Value)> {
        let has_a_branch = matches!(
            self.control_type.as_str(),
            "TreeItem" | "ListItem" | "DataItem" | "Button"
        );
        let state = self.state;
        let checked = state.checked.map(|checked| match checked {
            Checked::Yes => Value::from(true),
            Checked::No => Value::from(false),
            Checked::Partly => Value::from("partly"),
        });
        let open = state.open.filter(|&open| open || has_a_branch);
        let selected = state.selected.then_some(Value::from(true));
        [
            ("checked", checked),
            ("selected", selected),
            ("open", open.map(Value::from)),
        ]
        .into_iter()
        .filter_map(|(key, value)| Some((key, value?)))
        .collect()
    }

    /// What the model gets to know about a control. Every character of it is read by the
    /// model again and again, so it holds what is needed to choose and use the control:
    /// number, kind, name, what is in it, where it is. The id of its programmer is added
    /// only when it has no name.
    pub fn to_compact_json(&self) -> Value {
        let mut map = serde_json::Map::new();
        map.insert("id".into(), Value::from(self.element_id));
        map.insert("type".into(), Value::from(self.control_type.as_str()));
        let label = self.label();
        if !label.is_empty() {
            map.insert("name".into(), Value::from(label.as_ref()));
        } else if !self.automation_id.is_empty() {
            map.insert("aid".into(), Value::from(self.automation_id.as_str()));
        }
        if let Some(value) = self.shown_value().filter(|value| *value != label) {
            map.insert("value".into(), Value::from(value));
        }
        for (key, value) in self.state_json() {
            map.insert(key.into(), value);
        }
        if !self.is_enabled {
            map.insert("enabled".into(), Value::from(false));
        }
        let r = self.image_rect;
        map.insert(
            "bbox".into(),
            Value::from(vec![r.left, r.top, r.right, r.bottom]),
        );
        if self.source != "uia" {
            map.insert("src".into(), Value::from(self.source.as_str()));
        }
        Value::Object(map)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CaptureTimingMs {
    pub screenshot_ms: f64,
    pub uia_ms: f64,
    pub ocr_ms: f64,
    pub redact_and_som_ms: f64,
    pub encode_ms: f64,
    pub total_ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObservationResult {
    pub observation_id: String,
    pub timestamp: UtcTimestamp,
    pub mode: IsolationMode,
    pub target_hwnd: Option<isize>,
    pub active_window: Option<WindowInfo>,
    pub capture_rect: Rect,
    pub image_width: u32,
    pub image_height: u32,
    pub scale_x: f64,
    pub scale_y: f64,
    pub mime_type: String,
    #[serde(skip)]
    pub image_bytes: Vec<u8>,
    pub elements: Vec<ElementNode>,
    pub redacted_regions: usize,
    pub ocr_used: bool,
    pub timing_ms: CaptureTimingMs,
}

impl ObservationResult {
    /// Convert screenshot-space coordinates (x, y) back to physical desktop pixels,
    /// clamping within the captured image bounds so out-of-range guesses never leak outside.
    pub fn image_to_screen(&self, x: i32, y: i32) -> (i32, i32) {
        self.image_to_screen_f64(x as f64, y as f64)
    }

    /// Convert floating-point screenshot coordinates (x, y) back to physical desktop pixels
    /// with clamping inside `[0, image_width - 1]` x `[0, image_height - 1]`.
    ///
    /// A pixel of a picture that was scaled down stands for a block of the screen, and one of
    /// an enlarged picture for a part of a pixel. The middle of it is what was meant.
    pub fn image_to_screen_f64(&self, x: f64, y: f64) -> (i32, i32) {
        let cx = if self.image_width > 0 {
            x.clamp(0.0, (self.image_width.saturating_sub(1)) as f64)
        } else {
            x
        };
        let cy = if self.image_height > 0 {
            y.clamp(0.0, (self.image_height.saturating_sub(1)) as f64)
        } else {
            y
        };
        let sx = self.capture_rect.left + ((cx + 0.5) * self.scale_x).floor() as i32;
        let sy = self.capture_rect.top + ((cy + 0.5) * self.scale_y).floor() as i32;
        let clamped_sx = if self.capture_rect.is_valid() {
            sx.clamp(
                self.capture_rect.left,
                self.capture_rect.right.saturating_sub(1),
            )
        } else {
            sx
        };
        let clamped_sy = if self.capture_rect.is_valid() {
            sy.clamp(
                self.capture_rect.top,
                self.capture_rect.bottom.saturating_sub(1),
            )
        } else {
            sy
        };
        (clamped_sx, clamped_sy)
    }

    pub fn find_element(&self, element_id: u32) -> Option<&ElementNode> {
        self.elements.iter().find(|e| e.element_id == element_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RiskLevel {
    L0ReadOnly,
    L1Low,
    L2Medium,
    L3HighApproval,
    L4Deny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyAction {
    Allow,
    Approve,
    Deny,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyDecision {
    pub action: PolicyAction,
    pub risk_level: RiskLevel,
    pub rule: String,
    pub reason: String,
    pub grant_scope_key: Option<String>,
}

impl PolicyDecision {
    pub fn allow(
        risk_level: RiskLevel,
        rule: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            action: PolicyAction::Allow,
            risk_level,
            rule: rule.into(),
            reason: reason.into(),
            grant_scope_key: None,
        }
    }

    pub fn approve(
        rule: impl Into<String>,
        reason: impl Into<String>,
        grant_scope_key: Option<String>,
    ) -> Self {
        Self {
            action: PolicyAction::Approve,
            risk_level: RiskLevel::L3HighApproval,
            rule: rule.into(),
            reason: reason.into(),
            grant_scope_key,
        }
    }

    pub fn deny(rule: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            action: PolicyAction::Deny,
            risk_level: RiskLevel::L4Deny,
            rule: rule.into(),
            reason: reason.into(),
            grant_scope_key: None,
        }
    }

    /// The one that lets less through; the first one when both let through the same.
    pub fn stricter(self, other: Self) -> Self {
        let rank = |decision: &Self| match decision.action {
            PolicyAction::Deny => 3,
            PolicyAction::Approve => 2,
            PolicyAction::Allow => 1,
        };
        if rank(&self) >= rank(&other) {
            self
        } else {
            other
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalTicket {
    pub ticket_id: String,
    pub created_at: UtcTimestamp,
    pub tool_name: String,
    /// The action in the words of the log.
    pub summary: String,
    /// The action as a sentence, for the person.
    #[serde(default)]
    pub said: LocalizedText,
    /// What the sentence is about, word by word: a command, a script, or a list of files.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quote: String,
    /// Why the model wants it, in its own words.
    pub reason: String,
    pub risk_rule: String,
    /// Why DeskUse asks. Empty for a rule without words of its own.
    #[serde(default, skip_serializing_if = "LocalizedText::is_empty")]
    pub why: LocalizedText,
    pub target_process: String,
    pub target_window_title: String,
    /// Where a command runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    pub grant_scope_key: Option<String>,
    pub timeout_sec: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_image_b64: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecisionKind {
    ApproveOnce,
    ApproveSession,
    Deny,
    Timeout,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalResolution {
    pub ticket_id: String,
    pub decision: ApprovalDecisionKind,
    pub user_feedback: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IsolationMode {
    #[default]
    Host,
    VDesktop,
    Sandbox,
    HyperV,
}

impl IsolationMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::VDesktop => "vdesktop",
            Self::Sandbox => "sandbox",
            Self::HyperV => "hyperv",
        }
    }

    /// The modes that send GUI actions to a guest agent instead of acting on this desktop.
    /// In these modes the host-side window checks do not run (the host cannot see the
    /// guest's windows).
    pub fn is_guest(&self) -> bool {
        matches!(self, Self::Sandbox | Self::HyperV)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngineState {
    Ready,
    Busy,
    HumanTakeover,
    UserYielded,
    EmergencyStopped,
}

impl EngineState {
    pub fn to_u8(self) -> u8 {
        match self {
            Self::Ready => 0,
            Self::Busy => 1,
            Self::HumanTakeover => 2,
            Self::UserYielded => 3,
            Self::EmergencyStopped => 4,
        }
    }

    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Ready,
            1 => Self::Busy,
            2 => Self::HumanTakeover,
            3 => Self::UserYielded,
            _ => Self::EmergencyStopped,
        }
    }
}

/// A part of an action and the time it took, for example waiting for a window to get the
/// focus or for the screen to come to rest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionPhase {
    pub name: String,
    pub ms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionLogEntry {
    pub timestamp: UtcTimestamp,
    pub tool: String,
    pub summary: String,
    pub status: String,
    pub elapsed_ms: f64,
    pub risk_level: Option<RiskLevel>,
    pub detail: Option<String>,
    /// Number of the entry in this run of the server, from 1. A tool call gets it when it
    /// begins, an event that is not a tool call (a sign-in) when it is logged; 0 until then.
    #[serde(default)]
    pub id: u64,
    /// The batch this action was a step of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<u64>,
    /// What was done, by its short name (`click`, `fs_read`), whichever tool was called.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// What it was done to, as the call named it: a path, a command, an address, a window.
    /// The summary of an action that failed says only why.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// The target is only the window in which it was done: the call named nothing in it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_window: bool,
    /// The person has started it in the console, and no AI.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_person: bool,
    /// The picture that was taken at the end of the action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub observation_id: Option<String>,
    /// Where the time went. The rest of `elapsed_ms` is the action itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<ActionPhase>,
}

impl ActionLogEntry {
    /// Something for the log that is not a tool call.
    pub fn event(tool: impl Into<String>, summary: impl Into<String>, risk: RiskLevel) -> Self {
        Self {
            timestamp: UtcTimestamp::now(),
            tool: tool.into(),
            summary: summary.into(),
            status: "ok".to_string(),
            elapsed_ms: 0.0,
            risk_level: Some(risk),
            detail: None,
            id: 0,
            batch: None,
            action: None,
            target: None,
            in_window: false,
            by_person: false,
            observation_id: None,
            phases: Vec::new(),
        }
    }
}

/// An action that has begun and has not ended yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunningAction {
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub batch: Option<u64>,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// For how long it has been running.
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum RuntimeEvent {
    StateChanged {
        state: EngineState,
        reason: String,
    },
    /// An action begins; `ActionLogged` with the same id ends it.
    ActionStarted {
        id: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        batch: Option<u64>,
        action: String,
        /// See [`ActionLogEntry::target`].
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<String>,
        /// See [`ActionLogEntry::by_person`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        by_person: bool,
    },
    ActionLogged(ActionLogEntry),
    ObservationUpdated {
        observation_id: String,
        width: u32,
        height: u32,
        elements: usize,
        total_ms: f64,
    },
    ApprovalRequested(ApprovalTicket),
    ApprovalResolved(ApprovalResolution),
    TunnelUpdated {
        public_url: Option<String>,
        provider: String,
    },
    PairingCodeRotated {
        code: String,
        expires_at: UtcTimestamp,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The model reads this for up to 120 controls in every observation.
    #[test]
    fn a_control_is_described_to_the_model_in_few_words() {
        let mut el = ElementNode {
            element_id: 7,
            name: "Save".into(),
            control_type: "Button".into(),
            automation_id: "btnSaveDocument_4711".into(),
            image_rect: Rect::new(10, 20, 90, 44),
            is_enabled: true,
            source: "uia".into(),
            patterns: vec!["Invoke".into()],
            ..Default::default()
        };
        assert_eq!(
            el.to_compact_json().to_string(),
            r#"{"bbox":[10,20,90,44],"id":7,"name":"Save","type":"Button"}"#
        );
        // What it cannot do and what is in it is said; a name that is missing is replaced.
        el.name.clear();
        el.is_enabled = false;
        el.value = Some("draft".into());
        el.source = "ocr".into();
        let json = el.to_compact_json();
        assert_eq!(json["aid"], "btnSaveDocument_4711");
        assert_eq!(json["enabled"], false);
        assert_eq!(json["value"], "draft");
        assert_eq!(json["src"], "ocr");
        // A link whose text is its value, and a password field.
        el.name = "draft".into();
        assert!(el.to_compact_json().get("value").is_none());
        el.name = "[PASSWORD_FIELD]".into();
        el.is_password = true;
        assert!(el.to_compact_json().get("value").is_none());
    }

    /// With a picture that is covered or old, nothing else tells which box is ticked.
    #[test]
    fn a_control_tells_its_state_in_few_words() {
        let told = |kind: &str, checked, selected, open| {
            let el = ElementNode {
                control_type: kind.into(),
                state: ControlState {
                    checked,
                    selected,
                    open,
                },
                ..Default::default()
            };
            let told: serde_json::Map<String, Value> = el
                .state_json()
                .into_iter()
                .map(|(k, v)| (k.into(), v))
                .collect();
            Value::Object(told).to_string()
        };
        let (yes, no) = (Some(Checked::Yes), Some(Checked::No));
        assert_eq!(told("CheckBox", yes, false, None), r#"{"checked":true}"#);
        // That a box is empty is said: without it the program tells nothing.
        assert_eq!(told("CheckBox", no, false, None), r#"{"checked":false}"#);
        let partly = told("CheckBox", Some(Checked::Partly), false, None);
        assert_eq!(partly, r#"{"checked":"partly"}"#);
        assert_eq!(
            told("RadioButton", None, true, None),
            r#"{"selected":true}"#
        );
        assert_eq!(told("TabItem", None, false, None), "{}");
        let branch = told("TreeItem", no, true, Some(false));
        assert_eq!(branch, r#"{"checked":false,"open":false,"selected":true}"#);
        // A closed list is what one expects.
        assert_eq!(told("ComboBox", None, false, Some(false)), "{}");
        assert_eq!(
            told("ComboBox", None, false, Some(true)),
            r#"{"open":true}"#
        );
    }

    /// Of a card number that was cut in the middle, the first nine digits were shown.
    #[test]
    fn what_is_secret_is_taken_out_before_a_text_is_cut() {
        const CARD: &str = "4111 1111 1111 1111";
        let redact = |text: &str| {
            text.replace(CARD, "[CARD]")
                .replace("Code: 77", "Code: [X]")
        };
        let notes = |before: usize| format!("{} {CARD} end", "n".repeat(before));
        let cell = |head: &str, text: &str| RowCell {
            head: head.into(),
            text: text.into(),
        };
        for before in [0, 70, 75, 188, 195, 250] {
            let mut el = ElementNode {
                words: vec![notes(before)],
                value: Some(notes(before)),
                ..Default::default()
            };
            el.redact(redact);
            let shown = el.to_compact_json().to_string();
            assert!(!shown.contains("4111"), "{before}: {shown}");
            assert!(
                shown.contains('\u{2026}') || before < 70,
                "{before}: {shown}"
            );
            let mut row = ElementNode {
                cells: vec![cell("Note", &notes(before)), cell("Code", "77")],
                ..Default::default()
            };
            row.redact(redact);
            assert_eq!(row.cells[1].text, "[X]", "its head says what it is");
            assert!(!row.shown_value().unwrap().contains("4111"), "{before}");
        }
    }

    #[test]
    fn of_a_long_text_the_beginning_is_shown() {
        let value = |text: &str| {
            let el = ElementNode {
                value: Some(text.into()),
                ..Default::default()
            };
            el.shown_value()
        };
        assert_eq!(value(""), None);
        assert_eq!(value("short").as_deref(), Some("short"));
        let long = "\u{6587}".repeat(SHOWN_MAX);
        assert_eq!(value(&long), Some(long.clone()));
        assert_eq!(
            value(&format!("{long}more")),
            Some(format!("{long}\u{2026}"))
        );
        // Sixteen columns are told; only one that is long itself is cut.
        let cells = |texts: &[&str]| {
            let cell = |text: &&str| RowCell {
                head: "Column".into(),
                text: (*text).into(),
            };
            let el = ElementNode {
                cells: texts.iter().map(cell).collect(),
                ..Default::default()
            };
            el.shown_value().unwrap()
        };
        assert!(cells(&["12345"; 16]).ends_with("12345"));
        let shown = cells(&[&"a".repeat(300), "b"]);
        assert!(shown.ends_with("a\u{2026}, Column: b"), "{shown}");
        assert_eq!(cells(&["12345"; 100]).chars().count(), ROW_SHOWN_MAX + 1);
    }

    /// Every row of a list was called "Plain", which is the class of what it stands for.
    #[test]
    fn a_control_is_called_by_what_it_shows_when_its_name_does_not_say_it() {
        let called = |name: &str, words: &[&str]| {
            let el = ElementNode {
                name: name.into(),
                words: words.iter().map(|word| (*word).to_string()).collect(),
                ..Default::default()
            };
            el.label().into_owned()
        };
        assert_eq!(called("Shop.Plain", &["File 3", "9 KB"]), "File 3, 9 KB");
        assert_eq!(called("", &["Print the page"]), "Print the page");
        assert_eq!(called("ROW Nails", &["nails", "4"]), "ROW Nails");
        assert_eq!(
            called("Controls.TabItem", &["Report", "x", "b"]),
            "Report, x, b"
        );
        assert_eq!(called("Save", &[]), "Save");
    }

    #[test]
    fn drag_duration_is_clamped_to_the_advertised_range() {
        assert_eq!(clamp_drag_duration_ms(None), 280);
        assert_eq!(clamp_drag_duration_ms(Some(0)), 60);
        assert_eq!(clamp_drag_duration_ms(Some(59)), 60);
        assert_eq!(clamp_drag_duration_ms(Some(60)), 60);
        assert_eq!(clamp_drag_duration_ms(Some(1500)), 1500);
        assert_eq!(clamp_drag_duration_ms(Some(3000)), 3000);
        assert_eq!(clamp_drag_duration_ms(Some(3001)), 3000);
        assert_eq!(clamp_drag_duration_ms(Some(5000)), 3000);
        assert_eq!(clamp_drag_duration_ms(Some(u64::MAX)), 3000);
    }
}
