//! Questions about one control: what it does with text, what it stands on and consists of, and how
//! to give it the focus.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::VARIANT;
use windows::Win32::UI::Accessibility::{
    ExpandCollapseState_Expanded, IUIAutomation, IUIAutomationElement,
    IUIAutomationExpandCollapsePattern, IUIAutomationLegacyIAccessiblePattern,
    IUIAutomationRangeValuePattern, IUIAutomationTextPattern, IUIAutomationTextRange,
    IUIAutomationValuePattern, TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start,
    TreeScope_Children, TreeScope_Descendants, UIA_BoundingRectanglePropertyId,
    UIA_ComboBoxControlTypeId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_ExpandCollapsePatternId, UIA_GroupControlTypeId,
    UIA_HeaderItemControlTypeId, UIA_IsKeyboardFocusablePropertyId,
    UIA_IsTextPatternAvailablePropertyId, UIA_IsTogglePatternAvailablePropertyId,
    UIA_IsValuePatternAvailablePropertyId, UIA_LegacyIAccessiblePatternId,
    UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId, UIA_RadioButtonControlTypeId,
    UIA_RangeValuePatternId, UIA_SliderControlTypeId, UIA_SpinnerControlTypeId,
    UIA_TabItemControlTypeId, UIA_TextPatternId, UIA_ValuePatternId, UIA_WindowControlTypeId,
    UIA_WindowIsModalPropertyId,
};
use winuse_common::{ElementNode, Rect};

use super::collect::{describe, describe_live, is_interactive_control_type, Questions};
use super::open_list::{is_drop_down_list, tells_a_list};
use super::{
    find_control, find_in_window, is_secret, parts, pattern, worker, ControlAt, UiaCommand,
    PROBE_LIMIT, UIA_E_TIMEOUT,
};
use crate::behind::Slider;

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
    Number {
        least: f64,
        most: f64,
        /// Only one without a fraction.
        is_whole: bool,
    },
}

/// Ask what a control does with text, when that decides what happens next. `None` when its program
/// does not answer, or does not tell of the control. One that is large or busy gets its time.
pub fn uia_ask_for_text(control: ControlAt) -> Option<ForText> {
    const LONGEST: Duration = Duration::from_secs(2);
    let (tell, told) = mpsc::channel();
    let question = Box::new(move |uia: &IUIAutomation, questions: &Questions| {
        questions.limit(LONGEST);
        // SAFETY: this runs on the thread that made `uia`.
        let answer = unsafe {
            let el = find_control(uia, control).ok();
            let answer = |el| for_text(uia, questions, control.hwnd, &el);
            el.map(|el| answer(el).unwrap_or(ForText::Takes))
        };
        let _ = tell.send(answer);
    });
    worker().tx.send(UiaCommand::Ask(question)).ok()?;
    told.recv_timeout(LONGEST).ok()?
}

/// Ask what a control does with text.
pub fn uia_for_text(control: ControlAt) -> ForText {
    let answer = ask(move |uia, questions| unsafe {
        // SAFETY: this runs on the thread that made `uia`.
        let el = find_control(uia, control).ok()?;
        for_text(uia, questions, control.hwnd, &el)
    });
    answer.flatten().unwrap_or(ForText::Takes)
}

/// What a field says now, a slider as a number. `None` for a password, and when it does not tell.
pub fn uia_value_of(control: ControlAt) -> Option<String> {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let field = find_control(uia, control).ok()?;
        if is_secret(&field) {
            return None;
        }
        if field.CurrentControlType() == Ok(UIA_SliderControlTypeId) {
            return position_of(&field).map(written);
        }
        let value = pattern::<IUIAutomationValuePattern>(&field, UIA_ValuePatternId)?;
        Some(value.CurrentValue().ok()?.to_string())
    });
    answer.flatten()
}

/// What is selected in a field of one line: after how many signs it begins, and how many it has.
/// None of them is a cursor. `None` when the field does not tell.
pub fn uia_selected_in(control: ControlAt) -> Option<(usize, usize)> {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let field = find_control(uia, control).ok()?;
        let text = pattern::<IUIAutomationTextPattern>(&field, UIA_TextPatternId)?;
        let selected = text.GetSelection().ok()?.GetElement(0).ok()?;
        let before = text.DocumentRange().ok()?;
        let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
        before.MoveEndpointByRange(end, &selected, start).ok()?;
        let length = |range: &IUIAutomationTextRange| {
            let text = range.GetText(-1).ok()?.to_string();
            Some(text.chars().count())
        };
        Some((length(&before)?, length(&selected)?))
    });
    answer.flatten()
}

/// A part of a field that takes a number of its own, for example the month of a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberPart {
    pub rect: Rect,
    /// What it is, and between which two numbers it can be.
    pub now: u32,
    pub least: u32,
    pub most: u32,
    /// Nothing was entered.
    pub is_empty: bool,
    /// It shows a word, for example the name of a month.
    pub is_word: bool,
    pub is_enabled: bool,
    /// The keys go there.
    pub has_focus: bool,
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
            let text = text.CurrentValue().ok()?.to_string();
            // One outside of the limits is told as the nearest one inside, but it says the right one.
            let told = limits.CurrentValue().ok()? as u32;
            let most = limits.CurrentMaximum().ok()? as u32;
            // Without a name it has as many dashes as the longest one has letters.
            let dashes = part.CurrentHelpText().ok()?.to_string();
            let has_name = most < 100 && dashes.len() > 2 && !dashes.contains(|it| it != '-');
            Some(NumberPart {
                is_empty: text == "0",
                is_word: has_name || text.contains(char::is_alphabetic),
                rect: Rect::new(place.left, place.top, place.right, place.bottom),
                now: text.parse().unwrap_or(told),
                least: limits.CurrentMinimum().ok()? as u32,
                most,
                is_enabled: part.CurrentIsEnabled().ok()?.as_bool(),
                has_focus: part.CurrentHasKeyboardFocus().ok()?.as_bool(),
            })
        });
        parts.collect::<Option<Vec<_>>>()
    });
    answer.flatten().unwrap_or_default()
}

/// The field of a page that a control is a part of, for example the one for a date around the
/// number of its month. `None` for a number that is a field of its own.
pub fn uia_field_around(part: ControlAt) -> Option<ControlAt> {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let el = find_control(uia, part).ok()?;
        // Text can be entered into a field of its own, but not into a part.
        let is_field = el.GetCurrentPropertyValue(UIA_IsTextPatternAvailablePropertyId);
        if bool::try_from(&is_field.ok()?).ok()? {
            return None;
        }
        let field = uia.ControlViewWalker().ok()?.GetParentElement(&el).ok()?;
        // The one for a time is a group.
        let kind = field.CurrentControlType().ok()?;
        if kind != UIA_EditControlTypeId && kind != UIA_GroupControlTypeId {
            return None;
        }
        let node = describe_live(&field, Some(part.hwnd))?;
        Some(ControlAt::behind(&node))
    });
    answer.flatten()
}

/// Whether a number with arrows takes a number between two others. One for a date or a time is the
/// same kind of control in Qt, but has no such limits.
pub fn uia_takes_a_number(control: ControlAt) -> bool {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let el = find_control(uia, control).ok()?;
        let limits = pattern::<IUIAutomationRangeValuePattern>(&el, UIA_RangeValuePatternId)?;
        Some(limits.CurrentMinimum().ok()? < limits.CurrentMaximum().ok()?)
    });
    answer.flatten().unwrap_or(false)
}

/// The control that a text or a picture stands on: a button, an entry, a tab. A click on the text
/// is one on it.
pub fn uia_control_under(text: ControlAt) -> Option<ElementNode> {
    /// Between a text and its button there can be some panels.
    const HIGHEST: usize = 8;
    let answer = ask_for(ANSWERS_SLOWLY_WITHIN, move |uia, questions| unsafe {
        questions.limit(ANSWERS_SLOWLY_WITHIN);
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

/// The cell of a table of WPF that a control is in, or is itself.
pub fn uia_cell_around(control: ControlAt) -> Option<ElementNode> {
    /// Between a text and its cell there can be some panels.
    const HIGHEST: usize = 4;
    let answer = ask_for(ANSWERS_SLOWLY_WITHIN, move |uia, questions| unsafe {
        questions.limit(ANSWERS_SLOWLY_WITHIN);
        // SAFETY: as above.
        let walker = uia.ControlViewWalker().ok()?;
        let mut at = find_control(uia, control).ok()?;
        for _ in 0..HIGHEST {
            if at.CurrentClassName().ok()? == *CELL_OF_WPF {
                return describe_live(&at, Some(control.hwnd));
            }
            at = walker.GetParentElement(&at).ok()?;
        }
        None
    });
    answer.flatten()
}

/// The class of a cell in a table of WPF. It has the focus until its field is opened.
pub const CELL_OF_WPF: &str = "DataGridCell";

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

/// Whether letters go into something of a page that is told as a group or as a drop-down list,
/// and has the cursor: an editor whose page gives it no role, a field for a time, a list that is
/// written into. `place` is where it is told to be.
pub fn uia_is_written_in(window: isize, place: Rect) -> bool {
    /// A page rounds differently from time to time.
    const NEAR: i32 = 4;
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let is = |property| uia.CreatePropertyCondition(property, &VARIANT::from(true));
        let says = uia.CreateOrCondition(
            &is(UIA_IsTextPatternAvailablePropertyId).ok()?,
            &is(UIA_IsValuePatternAvailablePropertyId).ok()?,
        );
        let takes_focus = is(UIA_IsKeyboardFocusablePropertyId).ok()?;
        let question = uia.CreateAndCondition(&takes_focus, &says.ok()?).ok()?;
        let details = uia.CreateCacheRequest().ok()?;
        for property in [
            UIA_BoundingRectanglePropertyId,
            UIA_ControlTypePropertyId,
            UIA_IsTextPatternAvailablePropertyId,
        ] {
            details.AddProperty(property).ok()?;
        }
        let all = parts::find_all(uia, window, &question, &details).ok()?;
        let is_here = |el: &IUIAutomationElement| {
            let at = el.CachedBoundingRectangle().ok()?;
            let off = [
                at.left - place.left,
                at.top - place.top,
                at.right - place.right,
                at.bottom - place.bottom,
            ];
            Some(off.iter().all(|off| off.abs() <= NEAR))
        };
        let is_written_in = |el: &IUIAutomationElement| {
            let text = el.GetCachedPropertyValue(UIA_IsTextPatternAvailablePropertyId);
            let has_text = text.ok().and_then(|it| bool::try_from(&it).ok());
            // A drop-down list has a value, too, and takes only one of its entries.
            has_text == Some(true) || el.CachedControlType() == Ok(UIA_GroupControlTypeId)
        };
        let mut here = all.iter().filter(|el| is_here(el) == Some(true));
        Some(here.any(is_written_in))
    });
    answer.flatten().unwrap_or(false)
}

/// Whether a dialog of the page in window `hwnd` is open that takes every click beside it. What is
/// drawn there can still be read.
pub fn uia_is_shut_off(hwnd: isize, (x, y): (i32, i32)) -> bool {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let is_modal = VARIANT::from(true);
        let is_modal = uia.CreatePropertyCondition(UIA_WindowIsModalPropertyId, &is_modal);
        let places = uia.CreateCacheRequest().ok()?;
        places.AddProperty(UIA_BoundingRectanglePropertyId).ok()?;
        let dialogs = parts::find_all(uia, hwnd, &is_modal.ok()?, &places).ok()?;
        // The last one is on top.
        let at = dialogs.last()?.CachedBoundingRectangle().ok()?;
        Some(!Rect::new(at.left, at.top, at.right, at.bottom).contains(x, y))
    });
    answer.flatten().unwrap_or(false)
}

/// Look for the entries of lists and menus, the tabs and the boxes of a page that share a place
/// with a control. Nobody has to wait for the answer.
pub(crate) fn entries_around(hwnd: isize, control: Rect) -> mpsc::Receiver<Vec<Rect>> {
    let (tell, told) = mpsc::channel();
    let question = Box::new(move |uia: &IUIAutomation, _: &Questions| {
        // SAFETY: as above.
        let entries = unsafe { entries_at(uia, hwnd, control) };
        let _ = tell.send(entries.unwrap_or_default());
    });
    // Without the thread nobody answers, which the one who waits can see.
    let _ = worker().tx.send(UiaCommand::Ask(question));
    told
}

unsafe fn entries_at(
    uia: &IUIAutomation,
    hwnd: isize,
    control: Rect,
) -> windows::core::Result<Vec<Rect>> {
    let is = |property, value: VARIANT| uia.CreatePropertyCondition(property, &value);
    // A switch is a button that can be on or off.
    let mut which = is(UIA_IsTogglePatternAvailablePropertyId, VARIANT::from(true))?;
    for kind in [
        UIA_ListItemControlTypeId,
        UIA_MenuItemControlTypeId,
        UIA_RadioButtonControlTypeId,
        UIA_TabItemControlTypeId,
    ] {
        let one = is(UIA_ControlTypePropertyId, VARIANT::from(kind.0))?;
        which = uia.CreateOrCondition(&which, &one)?;
    }
    let places = uia.CreateCacheRequest()?;
    places.AddProperty(UIA_BoundingRectanglePropertyId)?;
    let all = parts::find_all(uia, hwnd, &which, &places)?;
    let places = all.iter().filter_map(|entry| {
        let at = entry.CachedBoundingRectangle().ok()?;
        let at = Rect::new(at.left, at.top, at.right, at.bottom);
        at.intersection(control).map(|_| at)
    });
    Ok(places.filter(|at| *at != control).collect())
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

pub(super) fn ask_for<T: Send + 'static>(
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
    window: isize,
    el: &IUIAutomationElement,
) -> Option<ForText> {
    let kind = el.CurrentControlType().ok()?;
    // Before .NET Framework 4.7.1 one of Windows Forms says only that it has a value.
    if kind == UIA_ComboBoxControlTypeId && is_drop_down_list(window_of(el)) {
        return Some(ForText::Choose);
    }
    if let Some(inside) = field_in(uia, questions, el) {
        let node = describe(&inside, Some(window))?;
        return Some(ForText::In(Box::new(node)));
    }
    if kind == UIA_SliderControlTypeId {
        if let Some(slider) = slider_of_windows(el) {
            return Some(ForText::Number {
                least: f64::from(slider.least),
                most: f64::from(slider.most),
                is_whole: true,
            });
        }
        let limits = pattern::<IUIAutomationRangeValuePattern>(el, UIA_RangeValuePatternId)?;
        return Some(ForText::Number {
            least: limits.CurrentMinimum().ok()?,
            most: limits.CurrentMaximum().ok()?,
            is_whole: false,
        });
    }
    if kind == UIA_ComboBoxControlTypeId {
        let takes = el.GetCurrentPropertyValue(UIA_IsTextPatternAvailablePropertyId);
        let takes = takes.ok().and_then(|it| bool::try_from(&it).ok());
        // A date is one for Windows Forms, and has neither text nor entries to tell of. Qt 5 does
        // not say that its lists open.
        let opens = || {
            let way = UIA_ExpandCollapsePatternId;
            pattern::<IUIAutomationExpandCollapsePattern>(el, way).is_some()
                || tells_a_list(uia, el)
        };
        if takes != Some(true) && opens() {
            return Some(ForText::Choose);
        }
    }
    let value = pattern::<IUIAutomationValuePattern>(el, UIA_ValuePatternId);
    let is_read_only =
        value.is_some_and(|value| value.CurrentIsReadOnly().is_ok_and(|it| it.as_bool()));
    Some(match is_read_only {
        true => ForText::ReadOnly,
        false => ForText::Takes,
    })
}

/// The window of a control, 0 when it has none of its own.
unsafe fn window_of(el: &IUIAutomationElement) -> isize {
    el.CurrentNativeWindowHandle()
        .map_or(0, |hwnd| hwnd.0 as isize)
}

/// A slider of Windows. What UI Automation tells of it is percent, or nothing.
unsafe fn slider_of_windows(el: &IUIAutomationElement) -> Option<Slider> {
    Slider::at(window_of(el))
}

/// A number as a person writes it. Some programs count with less than what is told here, and 0.3
/// comes as 0.30000001192092896.
fn written(number: f64) -> String {
    let short = number as f32;
    match f64::from(short) == number {
        true => short.to_string(),
        false => number.to_string(),
    }
}

/// Where a slider stands.
unsafe fn position_of(slider: &IUIAutomationElement) -> Option<f64> {
    if let Some(slider) = slider_of_windows(slider) {
        return slider.position().map(f64::from);
    }
    let value = pattern::<IUIAutomationRangeValuePattern>(slider, UIA_RangeValuePatternId)?;
    value.CurrentValue().ok()
}

/// Set a slider to a number. `Ok(false)` when it takes none, or does not move. A slider of WPF has
/// no other value, and one of Qt ignores the other one.
pub(super) unsafe fn set_slider(
    slider: &IUIAutomationElement,
    to: f64,
) -> windows::core::Result<bool> {
    /// Some take it a moment later.
    const MOVES_WITHIN: Duration = Duration::from_millis(150);
    let way = pattern::<IUIAutomationRangeValuePattern>(slider, UIA_RangeValuePatternId);
    // One of Windows would take it for percent, see `move_slider`.
    let Some(way) = way.filter(|_| slider_of_windows(slider).is_none()) else {
        return Ok(false);
    };
    let before = way.CurrentValue()?;
    way.SetValue(to)?;
    let asked = Instant::now();
    while to != before && way.CurrentValue().is_ok_and(|now| now == before) {
        if asked.elapsed() >= MOVES_WITHIN {
            // It may go only in steps, and this is the nearest one.
            let step = way.CurrentSmallChange().unwrap_or(0.0);
            return Ok((to - before).abs() < step);
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    Ok(true)
}

/// The field inside of a control that is more than that: a combo box, a number with arrows.
unsafe fn field_in(
    uia: &IUIAutomation,
    questions: &Questions,
    el: &IUIAutomationElement,
) -> Option<IUIAutomationElement> {
    let is_field = VARIANT::from(UIA_EditControlTypeId.0);
    let is_field = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &is_field);
    // WPF would look into every entry of a list that was open before.
    let is_list = el.CurrentControlType() == Ok(UIA_ComboBoxControlTypeId)
        && el.CurrentFrameworkId().is_ok_and(|id| id == *"WPF");
    let scope = match is_list {
        true => TreeScope_Children,
        false => TreeScope_Descendants,
    };
    el.FindFirstBuildCache(scope, &is_field.ok()?, &questions.details)
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_written_as_short_as_it_is_meant() {
        assert_eq!(written(f64::from(0.3f32)), "0.3");
        assert_eq!(written(0.1), "0.1");
        assert_eq!(written(250.0), "250");
        assert_eq!(written(-20.5), "-20.5");
    }
}
