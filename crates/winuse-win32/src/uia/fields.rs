//! Questions about one control: what it does with text, what it stands on and consists of, and how
//! to give it the focus.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::Win32::UI::Accessibility::{
    ExpandCollapseState_Expanded, IUIAutomation, IUIAutomationExpandCollapsePattern,
    IUIAutomationLegacyIAccessiblePattern, IUIAutomationValuePattern, UIA_DocumentControlTypeId,
    UIA_ExpandCollapsePatternId, UIA_HeaderItemControlTypeId, UIA_LegacyIAccessiblePatternId,
    UIA_ValuePatternId, UIA_WindowControlTypeId,
};
use winuse_common::ElementNode;

use super::collect::{describe_live, is_interactive_control_type, Questions};
use super::{find_control, pattern, worker, ControlAt, UiaCommand, PROBE_LIMIT};

/// What a control does with text that is typed into it.
#[derive(Debug, Clone, PartialEq)]
pub enum ForText {
    /// It takes it, or nobody can tell.
    Takes,
    /// Nobody can change what it says.
    ReadOnly,
}

/// Ask what a control does with text.
pub fn uia_for_text(control: ControlAt) -> ForText {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: this runs on the thread that made `uia`.
        for_text(uia, control)
    });
    answer.flatten().unwrap_or(ForText::Takes)
}

/// The control that a text or a picture stands on: a button, an entry, a tab. A click on the text
/// is one on it.
pub fn uia_control_under(text: ControlAt) -> Option<ElementNode> {
    /// Between a text and its button there can be some panels.
    const HIGHEST: usize = 8;
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let walker = uia.ControlViewWalker().ok()?;
        let mut at = find_control(uia, text).ok()?;
        let (x, y) = text.rect.center();
        for _ in 0..HIGHEST {
            at = walker.GetParentElement(&at).ok()?;
            let kind = at.CurrentControlType().ok()?;
            let takes_clicks = is_interactive_control_type(kind.0)
                && kind != UIA_DocumentControlTypeId
                || kind == UIA_HeaderItemControlTypeId;
            if takes_clicks {
                return describe_live(&at, Some(text.hwnd)).filter(|el| el.rect.contains(x, y));
            }
            if kind == UIA_WindowControlTypeId {
                return None;
            }
        }
        None
    });
    answer.flatten()
}

/// Whether a control is an entry of a list that a field has opened. Such a list is a window of
/// its own, also where the entry is told by the window that the field is in.
pub fn uia_is_in_open_list(control: ControlAt) -> bool {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let entry = find_control(uia, control).ok()?;
        let around = uia
            .ControlViewWalker()
            .ok()?
            .GetParentElement(&entry)
            .ok()?;
        let list =
            pattern::<IUIAutomationExpandCollapsePattern>(&around, UIA_ExpandCollapsePatternId);
        Some(list?.CurrentExpandCollapseState() == Ok(ExpandCollapseState_Expanded))
    });
    answer.flatten().unwrap_or(false)
}

/// Give a control the focus of its window, which stays where it is. UI Automation has a way of
/// its own for this, and that brings the window to the front every time. True when the control
/// has the focus then.
pub fn uia_give_focus(control: ControlAt) -> bool {
    const TAKE_FOCUS: i32 = 1;
    const COMES_WITHIN: Duration = Duration::from_millis(120);
    /// The first time a program can have more to do with it than to pass the focus on.
    const TIMES: usize = 2;
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let el = find_control(uia, control).ok()?;
        let older = UIA_LegacyIAccessiblePatternId;
        let older = pattern::<IUIAutomationLegacyIAccessiblePattern>(&el, older)?;
        for _ in 0..TIMES {
            older.Select(TAKE_FOCUS).ok()?;
            let asked = Instant::now();
            while asked.elapsed() < COMES_WITHIN {
                if el.CurrentHasKeyboardFocus().ok()?.as_bool() {
                    return Some(true);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        Some(false)
    });
    answer.flatten().unwrap_or(false)
}

/// Ask a question on the thread of UI Automation. `None` when there is no answer in time.
fn ask<T: Send + 'static>(
    question: impl FnOnce(&IUIAutomation, &Questions) -> T + Send + 'static,
) -> Option<T> {
    let (tell, told) = mpsc::channel();
    let question = Box::new(move |uia: &IUIAutomation, questions: &Questions| {
        let _ = tell.send(question(uia, questions));
    });
    worker().tx.send(UiaCommand::Ask(question)).ok()?;
    told.recv_timeout(PROBE_LIMIT + Duration::from_millis(100))
        .ok()
}

unsafe fn for_text(uia: &IUIAutomation, control: ControlAt) -> Option<ForText> {
    let el = find_control(uia, control).ok()?;
    let value = pattern::<IUIAutomationValuePattern>(&el, UIA_ValuePatternId);
    let is_read_only =
        value.is_some_and(|value| value.CurrentIsReadOnly().is_ok_and(|it| it.as_bool()));
    Some(match is_read_only {
        true => ForText::ReadOnly,
        false => ForText::Takes,
    })
}
