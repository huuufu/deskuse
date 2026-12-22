//! Live cues: what the AI is doing on the desktop right now, in a form that can be drawn.
//!
//! The tool layer sends a cue when an action has its target, and the input layer sends one
//! when input goes out. The overlay on the desktop draws them, and the local console streams
//! them to its live view. Two rules keep them harmless:
//!
//! * They are for the person at the PC. A cue never carries typed text, clipboard text or
//!   anything about a password field; typing is a character count.
//! * Nothing is decided from them. A late or lost cue changes what is drawn and nothing else,
//!   and sending one never waits for a listener.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::models::{EngineState, Rect};

/// Longest control name a cue carries; the rest is cut and marked with an ellipsis.
pub const LIVE_NAME_MAX_CHARS: usize = 48;

/// Longest message of the AI that a cue carries.
pub const LIVE_NOTICE_MAX_CHARS: usize = 90;

/// What kind of thing the AI is doing. Picks the icon and the wording.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveAction {
    /// Taking a screenshot or reading the controls on the screen.
    Look,
    Click,
    Hover,
    Type,
    Keys,
    Scroll,
    Drag,
    /// Focusing, moving, resizing or closing a window.
    Window,
    Launch,
    Clipboard,
    /// Waiting for the desktop: a text, a window, or a fixed time.
    Wait,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointerButton {
    #[default]
    Left,
    Right,
    Middle,
}

impl PointerButton {
    /// The button of a tool argument; anything unknown is the left button, as in the input
    /// layer.
    pub fn from_arg(button: &str) -> Self {
        match button.trim().to_ascii_lowercase().as_str() {
            "right" => Self::Right,
            "middle" => Self::Middle,
            _ => Self::Left,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Middle => "middle",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeLevel {
    #[default]
    Info,
    Success,
    Attention,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cue", rename_all = "snake_case")]
pub enum LiveCue {
    /// An action has its target. The drawn pointer can set off while the checks still run.
    Aim {
        action: LiveAction,
        /// Where the action happens, in physical screen pixels.
        #[serde(skip_serializing_if = "Option::is_none")]
        point: Option<(i32, i32)>,
        /// The control under the point, when it is known.
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<Rect>,
        /// Name of that control, or of the program that is opened. See [`live_name`].
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// It happens in a window that stays where it is, perhaps behind others, without mouse
        /// and keyboard: the screen belongs to the person meanwhile. What comes until the next
        /// `Aim` belongs to it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        behind: bool,
    },
    /// A click goes out now, with the mouse pointer or without it (UI Automation or a posted
    /// message).
    Press {
        point: (i32, i32),
        button: PointerButton,
        clicks: u32,
    },
    /// The mouse button is held and the pointer follows `path` for `duration_ms`.
    Drag {
        path: Vec<(i32, i32)>,
        duration_ms: u64,
    },
    /// The wheel turns at `point`; `dx`/`dy` is the direction the view moves in, so scrolling
    /// down is `dy` > 0.
    Scroll {
        point: Option<(i32, i32)>,
        dx: i32,
        dy: i32,
    },
    /// Text is typed. Only its length: the text itself is nobody's business here.
    Typing { chars: usize },
    /// A key chord, already in display form ("Ctrl + F").
    Keys { chord: String },
    /// The action returned.
    Done { action: LiveAction, ok: bool },
    /// The control state changed: working, paused by the person, handed over, stopped.
    State {
        state: EngineState,
        /// When control returns to the AI by itself: seconds the person has to be idle.
        #[serde(skip_serializing_if = "Option::is_none")]
        resumes_after_idle_sec: Option<u32>,
    },
    /// An approval question is waiting for the person, or the last one was answered.
    Approval { waiting: bool },
    /// A short message from the AI to the person.
    Notice { level: NoticeLevel, text: String },
    /// The AI shows the person where something is. Nothing is touched.
    Point {
        point: (i32, i32),
        #[serde(skip_serializing_if = "Option::is_none")]
        target: Option<Rect>,
        /// What it says about it. See [`live_name`].
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        duration_ms: u64,
    },
}

/// A control or program name as a cue may show it: one line, trimmed, at most
/// [`LIVE_NAME_MAX_CHARS`] characters. `None` when nothing is left to show.
pub fn live_name(name: &str) -> Option<String> {
    one_line(name, LIVE_NAME_MAX_CHARS)
}

/// A message of the AI to the person as a cue may show it: one line of at most
/// [`LIVE_NOTICE_MAX_CHARS`] characters.
pub fn live_notice(text: &str) -> Option<String> {
    one_line(text, LIVE_NOTICE_MAX_CHARS)
}

fn one_line(name: &str, most: usize) -> Option<String> {
    let mut out = String::new();
    let mut count = 0usize;
    for word in name.split_whitespace() {
        if count > 0 {
            out.push(' ');
            count += 1;
        }
        for ch in word.chars().filter(|c| !c.is_control()) {
            if count >= most {
                while out.ends_with(' ') {
                    out.pop();
                }
                out.push('\u{2026}');
                return Some(out);
            }
            out.push(ch);
            count += 1;
        }
    }
    let trimmed = out.trim_end();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// A key chord as people write it ("Ctrl + Shift + T"), or `None` when showing it could give
/// away what is typed: a single character without Ctrl, Alt or Win is text, not a shortcut.
pub fn display_chord(keys: &[String]) -> Option<String> {
    let mut parts: Vec<String> = Vec::with_capacity(keys.len());
    let mut has_command_modifier = false;
    let mut has_plain_character = false;
    for key in keys {
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let lower = key.to_ascii_lowercase();
        let shown = match lower.as_str() {
            "ctrl" | "control" | "lctrl" | "rctrl" => {
                has_command_modifier = true;
                "Ctrl".to_string()
            }
            "alt" | "menu" | "lalt" | "ralt" => {
                has_command_modifier = true;
                "Alt".to_string()
            }
            "win" | "meta" | "cmd" | "super" | "lwin" | "rwin" => {
                has_command_modifier = true;
                "Win".to_string()
            }
            "shift" | "lshift" | "rshift" => "Shift".to_string(),
            "esc" | "escape" => "Esc".to_string(),
            "enter" | "return" => "Enter".to_string(),
            "del" | "delete" => "Delete".to_string(),
            "pgup" | "pageup" | "page_up" => "PgUp".to_string(),
            "pgdn" | "pagedown" | "page_down" => "PgDn".to_string(),
            _ if key.chars().count() == 1 => {
                has_plain_character = true;
                key.to_uppercase()
            }
            _ => {
                let mut chars = lower.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().chain(chars).collect(),
                    None => continue,
                }
            }
        };
        parts.push(shown);
    }
    if parts.is_empty() || (has_plain_character && !has_command_modifier) {
        return None;
    }
    Some(parts.join(" + "))
}

type CueSink = Box<dyn Fn(&LiveCue) + Send + Sync>;

/// Hands cues to the listeners. Sending is a queue push at most: the overlay registers one
/// sink that must not block, and the console subscribes to a bounded channel that drops old
/// cues for a slow reader. It is a channel of its own because the runtime's event channel
/// also carries emergency stops, which must never be crowded out by drawing hints.
pub(crate) struct LiveHub {
    tx: broadcast::Sender<LiveCue>,
    sink: OnceLock<CueSink>,
}

impl LiveHub {
    pub(crate) fn new() -> Self {
        let (tx, _) = broadcast::channel(256);
        Self {
            tx,
            sink: OnceLock::new(),
        }
    }

    pub(crate) fn send(&self, cue: LiveCue) {
        if let Some(sink) = self.sink.get() {
            sink(&cue);
        }
        if self.tx.receiver_count() > 0 {
            let _ = self.tx.send(cue);
        }
    }

    pub(crate) fn subscribe(&self) -> broadcast::Receiver<LiveCue> {
        self.tx.subscribe()
    }

    /// False when a sink is already installed (one overlay per process).
    pub(crate) fn install_sink(&self, sink: CueSink) -> bool {
        self.sink.set(sink).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(keys: &[&str]) -> Option<String> {
        display_chord(&keys.iter().map(|k| k.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn a_chord_is_shown_only_when_it_is_a_shortcut_and_not_text() {
        assert_eq!(chord(&["ctrl", "f"]).as_deref(), Some("Ctrl + F"));
        assert_eq!(
            chord(&["control", "SHIFT", "t"]).as_deref(),
            Some("Ctrl + Shift + T")
        );
        assert_eq!(chord(&["win", "r"]).as_deref(), Some("Win + R"));
        assert_eq!(chord(&["enter"]).as_deref(), Some("Enter"));
        assert_eq!(chord(&["f12"]).as_deref(), Some("F12"));
        assert_eq!(chord(&["page_down"]).as_deref(), Some("PgDn"));
        // One character could be a letter of a password that is typed key by key.
        assert_eq!(chord(&["a"]), None);
        assert_eq!(chord(&["shift", "a"]), None);
        assert_eq!(chord(&["\u{65e5}"]), None);
        assert_eq!(chord(&[]), None);
        assert_eq!(chord(&["  "]), None);
    }

    #[test]
    fn a_name_is_one_short_line() {
        assert_eq!(live_name("  Save \r\n as\t… "), Some("Save as …".into()));
        assert_eq!(live_name(" \u{7}\n "), None);
        let long = "\u{65e5}".repeat(LIVE_NAME_MAX_CHARS + 20);
        let shown = live_name(&long).unwrap();
        assert_eq!(shown.chars().count(), LIVE_NAME_MAX_CHARS + 1);
        assert!(shown.ends_with('\u{2026}'));
        let exact = "x".repeat(LIVE_NAME_MAX_CHARS);
        assert_eq!(live_name(&exact), Some(exact.clone()));
        let notice = "Filling in the form\n(3 of 8)";
        assert_eq!(
            live_notice(notice).as_deref(),
            Some("Filling in the form (3 of 8)")
        );
        let long = live_notice(&"x".repeat(500)).unwrap();
        assert_eq!(long.chars().count(), LIVE_NOTICE_MAX_CHARS + 1);
    }

    #[test]
    fn cues_reach_the_sink_and_every_subscriber_without_waiting() {
        use std::sync::{Arc, Mutex};
        let hub = LiveHub::new();
        // Nobody listens: nothing to do, nothing to fail.
        hub.send(LiveCue::Typing { chars: 3 });

        let seen: Arc<Mutex<Vec<LiveCue>>> = Arc::default();
        let sink_seen = Arc::clone(&seen);
        assert!(hub.install_sink(Box::new(move |cue| {
            sink_seen.lock().unwrap().push(cue.clone());
        })));
        assert!(!hub.install_sink(Box::new(|_| {})), "one overlay");

        let mut rx = hub.subscribe();
        // Many more than the channel holds: the sender never blocks and the sink gets all.
        for chars in 0..1000 {
            hub.send(LiveCue::Typing { chars });
        }
        assert_eq!(seen.lock().unwrap().len(), 1000);
        assert!(matches!(
            rx.try_recv(),
            Err(broadcast::error::TryRecvError::Lagged(_))
        ));
        assert!(rx.try_recv().is_ok());
    }

    /// The console reads this JSON; the names are part of its contract.
    #[test]
    fn cues_have_a_stable_json_form() {
        let aim = LiveCue::Aim {
            action: LiveAction::Click,
            point: Some((10, 20)),
            target: Some(Rect::new(1, 2, 3, 4)),
            name: Some("Save".into()),
            behind: false,
        };
        assert_eq!(
            serde_json::to_value(&aim).unwrap(),
            serde_json::json!({
                "cue": "aim", "action": "click", "point": [10, 20],
                "target": {"left": 1, "top": 2, "right": 3, "bottom": 4}, "name": "Save"
            })
        );
        assert_eq!(
            serde_json::to_value(LiveCue::State {
                state: EngineState::UserYielded,
                resumes_after_idle_sec: None
            })
            .unwrap(),
            serde_json::json!({"cue": "state", "state": "user_yielded"})
        );
        assert_eq!(
            serde_json::to_value(LiveCue::Typing { chars: 5 }).unwrap(),
            serde_json::json!({"cue": "typing", "chars": 5})
        );
    }
}
