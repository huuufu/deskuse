//! What the input actions need, one type per action. The tools fill them in, the drivers carry
//! them out, and a guest agent gets them as JSON. A field that is missing there has its
//! default, so an agent and a server of different versions still understand each other. A
//! field that an agent does not know is left out without a word, though: what came later is
//! only sent to agents that say they understand it ([`INPUT_VERSION`]).

use serde::{Deserialize, Serialize};
use winuse_common::{ElementNode, PointerButton, DRAG_DURATION_MS_DEFAULT};

/// What a guest agent understands. 1, up to DeskUse 2.1: no keys held during a mouse action,
/// nothing held for a time or repeated, no moving without a click, no stops in a drag, and text
/// only for a control or for what has the focus. 2: all of that.
pub const INPUT_VERSION: u64 = 2;

/// Most times a chord is pressed in one action.
pub const REPEAT_MAX: u32 = 50;
/// Longest time a key or a button is held.
pub const HOLD_MS_MAX: u64 = 10_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClickInput {
    /// The control to click. It is operated without the mouse pointer when it allows that.
    pub element: Option<ElementNode>,
    /// Where to click, in screen pixels; the middle of the control without it.
    pub screen_xy: Option<(i32, i32)>,
    pub button: PointerButton,
    pub clicks: u32,
    pub prefer_cursorless: bool,
    /// Keys that are down meanwhile: ctrl, shift, alt, win.
    pub modifiers: Vec<String>,
    /// Keep the button down this long.
    pub hold_ms: u64,
}

impl Default for ClickInput {
    fn default() -> Self {
        Self {
            element: None,
            screen_xy: None,
            button: PointerButton::Left,
            clicks: 1,
            prefer_cursorless: true,
            modifiers: Vec::new(),
            hold_ms: 0,
        }
    }
}

impl ClickInput {
    pub fn point(&self) -> Option<(i32, i32)> {
        self.screen_xy
            .or_else(|| self.element.as_ref().map(|e| e.rect.center()))
    }

    /// A single left click and nothing else: what a control can be asked to do by itself.
    pub fn is_plain(&self) -> bool {
        self.button == PointerButton::Left
            && self.clicks <= 1
            && self.modifiers.is_empty()
            && self.hold_ms == 0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TypeInput {
    /// The control the text goes to. Without it and without a place: where the focus is.
    pub element: Option<ElementNode>,
    /// Where it is clicked first, in screen pixels; the middle of the control without it.
    pub screen_xy: Option<(i32, i32)>,
    pub text: String,
    /// Replace what is there. Otherwise the text is added to it.
    pub clear_first: bool,
    pub press_enter: bool,
    pub prefer_cursorless: bool,
}

impl Default for TypeInput {
    fn default() -> Self {
        Self {
            element: None,
            screen_xy: None,
            text: String::new(),
            clear_first: false,
            press_enter: false,
            prefer_cursorless: true,
        }
    }
}

impl TypeInput {
    pub fn point(&self) -> Option<(i32, i32)> {
        self.screen_xy
            .or_else(|| self.element.as_ref().map(|e| e.rect.center()))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeysInput {
    pub keys: Vec<String>,
    pub repeat: u32,
    /// Keep the keys down this long.
    pub hold_ms: u64,
}

impl Default for KeysInput {
    fn default() -> Self {
        Self {
            keys: Vec::new(),
            repeat: 1,
            hold_ms: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScrollInput {
    pub element: Option<ElementNode>,
    pub screen_xy: Option<(i32, i32)>,
    /// up, down, left or right.
    pub direction: String,
    /// Notches of the wheel.
    pub amount: i32,
    pub modifiers: Vec<String>,
}

impl Default for ScrollInput {
    fn default() -> Self {
        Self {
            element: None,
            screen_xy: None,
            direction: "down".to_string(),
            amount: 4,
            modifiers: Vec::new(),
        }
    }
}

impl ScrollInput {
    /// Which way the view moves and how far, across and down.
    pub fn way(&self) -> (i32, i32) {
        match self.direction.as_str() {
            "up" => (0, -self.amount),
            "left" => (-self.amount, 0),
            "right" => (self.amount, 0),
            _ => (0, self.amount),
        }
    }

    pub fn point(&self) -> Option<(i32, i32)> {
        self.screen_xy
            .or_else(|| self.element.as_ref().map(|e| e.rect.center()))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DragInput {
    /// The points to go through with the button held, in screen pixels; at least two.
    pub path: Vec<(i32, i32)>,
    pub button: PointerButton,
    pub duration_ms: u64,
    pub modifiers: Vec<String>,
}

impl Default for DragInput {
    fn default() -> Self {
        Self {
            path: Vec::new(),
            button: PointerButton::Left,
            duration_ms: DRAG_DURATION_MS_DEFAULT,
            modifiers: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The JSON that servers and guest agents of version 2.1 exchange is still understood.
    #[test]
    fn requests_of_an_older_server_are_understood() {
        let click: ClickInput = serde_json::from_value(json!({
            "element": null, "screen_xy": [40, 50], "button": "right", "clicks": 2,
            "prefer_cursorless": false
        }))
        .unwrap();
        assert_eq!(
            click,
            ClickInput {
                screen_xy: Some((40, 50)),
                button: PointerButton::Right,
                clicks: 2,
                prefer_cursorless: false,
                ..Default::default()
            }
        );
        assert!(!click.is_plain() && ClickInput::default().is_plain());
        let typing: TypeInput =
            serde_json::from_value(json!({"text": "a", "clear_first": true})).unwrap();
        assert!(typing.clear_first && typing.prefer_cursorless && typing.element.is_none());
        let keys: KeysInput = serde_json::from_value(json!({"keys": ["ctrl", "s"]})).unwrap();
        assert_eq!((keys.repeat, keys.hold_ms), (1, 0));
        let scroll: ScrollInput = serde_json::from_value(json!({})).unwrap();
        assert_eq!((scroll.direction.as_str(), scroll.amount), ("down", 4));
        // And the other way round: the names an older agent looks for are there.
        let sent = serde_json::to_value(&click).unwrap();
        assert_eq!(sent["button"], "right");
        assert_eq!(sent["screen_xy"], json!([40, 50]));
    }
}
