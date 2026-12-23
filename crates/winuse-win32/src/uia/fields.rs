//! Questions about one control: what it does with text, what it stands on and consists of, and how
//! to give it the focus.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::VARIANT;
use windows::Win32::UI::Accessibility::{
    ExpandCollapseState_Expanded, IUIAutomation, IUIAutomationElement,
    IUIAutomationExpandCollapsePattern, IUIAutomationLegacyIAccessiblePattern,
    IUIAutomationRangeValuePattern, IUIAutomationValuePattern, TreeScope_Children,
    TreeScope_Descendants, UIA_ComboBoxControlTypeId, UIA_ControlTypePropertyId,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_ExpandCollapsePatternId,
    UIA_HeaderItemControlTypeId, UIA_IsTextPatternAvailablePropertyId,
    UIA_LegacyIAccessiblePatternId, UIA_RangeValuePatternId, UIA_SliderControlTypeId,
    UIA_SpinnerControlTypeId, UIA_ValuePatternId, UIA_WindowControlTypeId,
};
use winuse_common::{ElementNode, Rect};

use super::collect::{describe, describe_live, is_interactive_control_type, Questions};
use super::{
    find_control, find_in_window, is_secret, pattern, worker, ControlAt, UiaCommand, PROBE_LIMIT,
    UIA_E_TIMEOUT,
};

/// What a control does with text that is typed into it.
#[derive(Debug, Clone, PartialEq)]
pub enum ForText {
    /// It takes it, or nobody can tell.
    Takes,
    /// This field inside of it does.
    In(Box<ElementNode>),
    /// Nobody can change what it says.
    ReadOnly,
    /// It is a list, and takes only one of its entries.
    Choose,
    /// It is a slider, and takes a number between these two.
    Number { least: f64, most: f64 },
}

/// Ask what a control does with text.
pub fn uia_for_text(control: ControlAt) -> ForText {
    let answer = ask(move |uia, questions| unsafe {
        // SAFETY: this runs on the thread that made `uia`.
        for_text(uia, questions, control)
    });
    answer.flatten().unwrap_or(ForText::Takes)
}

/// What a field says now. `None` for a password, and when it does not tell.
pub fn uia_value_of(control: ControlAt) -> Option<String> {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let field = find_control(uia, control).ok()?;
        if is_secret(&field) {
            return None;
        }
        let value = pattern::<IUIAutomationValuePattern>(&field, UIA_ValuePatternId)?;
        Some(value.CurrentValue().ok()?.to_string())
    });
    answer.flatten()
}

/// A part of a field that takes a number of its own, for example the month of a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberPart {
    pub rect: Rect,
    /// What it is, and the most that it can be.
    pub now: u32,
    pub most: u32,
    /// Nothing was entered.
    pub is_empty: bool,
    pub is_enabled: bool,
}

/// The parts that a field of a page consists of, as they are shown. Only those for dates and
/// times have any.
pub fn uia_parts_of(control: ControlAt) -> Vec<NumberPart> {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let field = find_control(uia, control).ok()?;
        let is_part = VARIANT::from(UIA_SpinnerControlTypeId.0);
        let is_part = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &is_part);
        let found = field.FindAll(TreeScope_Children, &is_part.ok()?).ok()?;
        let parts = (0..found.Length().ok()?).map(|n| {
            let part = found.GetElement(n).ok()?;
            let limits = pattern::<IUIAutomationRangeValuePattern>(&part, UIA_RangeValuePatternId)?;
            let place = part.CurrentBoundingRectangle().ok()?;
            // A zero that was entered fills the part: 00.
            let text = pattern::<IUIAutomationValuePattern>(&part, UIA_ValuePatternId)?;
            let is_empty = text.CurrentValue().ok()? == *"0";
            Some(NumberPart {
                is_empty,
                rect: Rect::new(place.left, place.top, place.right, place.bottom),
                now: limits.CurrentValue().ok()? as u32,
                most: limits.CurrentMaximum().ok()? as u32,
                is_enabled: part.CurrentIsEnabled().ok()?.as_bool(),
            })
        });
        parts.collect::<Option<Vec<_>>>()
    });
    answer.flatten().unwrap_or_default()
}

/// The field that a control is a part of.
pub fn uia_field_around(part: ControlAt) -> Option<ControlAt> {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let el = find_control(uia, part).ok()?;
        let field = uia.ControlViewWalker().ok()?.GetParentElement(&el).ok()?;
        let node = describe_live(&field, Some(part.hwnd))?;
        Some(ControlAt::behind(&node))
    });
    answer.flatten()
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
/// its own for this, and that brings the window to the front every time. Returns whether the
/// control has the focus then, and `None` when its program does not answer in time.
pub fn uia_give_focus(control: ControlAt) -> Option<bool> {
    const TAKE_FOCUS: i32 = 1;
    const COMES_WITHIN: Duration = Duration::from_millis(120);
    /// The first time a program can have more to do with it than to pass the focus on.
    const TIMES: usize = 2;
    let give = move |uia: &IUIAutomation| unsafe {
        // SAFETY: as above.
        let Some(el) = find_in_window(uia, control)? else {
            return windows::core::Result::Ok(false);
        };
        let older = UIA_LegacyIAccessiblePatternId;
        let Some(older) = pattern::<IUIAutomationLegacyIAccessiblePattern>(&el, older) else {
            return Ok(false);
        };
        for _ in 0..TIMES {
            older.Select(TAKE_FOCUS)?;
            let asked = Instant::now();
            while asked.elapsed() < COMES_WITHIN {
                if el.CurrentHasKeyboardFocus()?.as_bool() {
                    return Ok(true);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        Ok(false)
    };
    let answer = ask_for(ANSWERS_SLOWLY_WITHIN, move |uia, questions| {
        questions.limit(ANSWERS_SLOWLY_WITHIN);
        match give(uia) {
            Err(e) if e.code().0 as u32 == UIA_E_TIMEOUT => None,
            answer => Some(answer.unwrap_or(false)),
        }
    });
    answer.flatten()
}

/// How long a question may take that decides about an action. Large windows need their time.
const ANSWERS_SLOWLY_WITHIN: Duration = Duration::from_secs(2);

/// Ask a question on the thread of UI Automation. `None` when there is no answer in time.
fn ask<T: Send + 'static>(
    question: impl FnOnce(&IUIAutomation, &Questions) -> T + Send + 'static,
) -> Option<T> {
    ask_for(PROBE_LIMIT + Duration::from_millis(100), question)
}

fn ask_for<T: Send + 'static>(
    limit: Duration,
    question: impl FnOnce(&IUIAutomation, &Questions) -> T + Send + 'static,
) -> Option<T> {
    let (tell, told) = mpsc::channel();
    let question = Box::new(move |uia: &IUIAutomation, questions: &Questions| {
        let _ = tell.send(question(uia, questions));
    });
    worker().tx.send(UiaCommand::Ask(question)).ok()?;
    told.recv_timeout(limit).ok()
}

unsafe fn for_text(
    uia: &IUIAutomation,
    questions: &Questions,
    control: ControlAt,
) -> Option<ForText> {
    let el = find_control(uia, control).ok()?;
    if let Some(inside) = field_in(uia, questions, &el) {
        let node = describe(&inside, Some(control.hwnd))?;
        return Some(ForText::In(Box::new(node)));
    }
    let kind = el.CurrentControlType().ok()?;
    if kind == UIA_SliderControlTypeId {
        let limits = pattern::<IUIAutomationRangeValuePattern>(&el, UIA_RangeValuePatternId)?;
        return Some(ForText::Number {
            least: limits.CurrentMinimum().ok()?,
            most: limits.CurrentMaximum().ok()?,
        });
    }
    if kind == UIA_ComboBoxControlTypeId {
        let takes = el.GetCurrentPropertyValue(UIA_IsTextPatternAvailablePropertyId);
        let takes = takes.ok().and_then(|it| bool::try_from(&it).ok());
        // A date is one for Windows Forms, and has neither text nor entries to tell of.
        let opens = pattern::<IUIAutomationExpandCollapsePattern>(&el, UIA_ExpandCollapsePatternId);
        if takes != Some(true) && opens.is_some() {
            return Some(ForText::Choose);
        }
    }
    let value = pattern::<IUIAutomationValuePattern>(&el, UIA_ValuePatternId);
    let is_read_only =
        value.is_some_and(|value| value.CurrentIsReadOnly().is_ok_and(|it| it.as_bool()));
    Some(match is_read_only {
        true => ForText::ReadOnly,
        false => ForText::Takes,
    })
}

/// The field inside of a control that is more than that: a combo box, a number with arrows.
unsafe fn field_in(
    uia: &IUIAutomation,
    questions: &Questions,
    el: &IUIAutomationElement,
) -> Option<IUIAutomationElement> {
    let is_field = VARIANT::from(UIA_EditControlTypeId.0);
    let is_field = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &is_field);
    let found = el.FindFirstBuildCache(TreeScope_Descendants, &is_field.ok()?, &questions.details);
    found.ok()
}
