//! Questions about one control: what it does with text, what it stands on and consists of, and how
//! to give it the focus.

use std::cell::RefCell;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::{BSTR, VARIANT};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{
    IUIAutomation, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
    IUIAutomationLegacyIAccessiblePattern, IUIAutomationRangeValuePattern,
    IUIAutomationSelectionPattern, IUIAutomationTextPattern, IUIAutomationTextRange,
    IUIAutomationValuePattern, TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start,
    TreeScope_Children, TreeScope_Descendants, UIA_AriaPropertiesPropertyId,
    UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId, UIA_ClassNamePropertyId,
    UIA_ComboBoxControlTypeId, UIA_ControlTypePropertyId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_ExpandCollapsePatternId, UIA_GroupControlTypeId,
    UIA_HeaderItemControlTypeId, UIA_IsDataValidForFormPropertyId, UIA_IsDialogPropertyId,
    UIA_IsKeyboardFocusablePropertyId, UIA_IsRangeValuePatternAvailablePropertyId,
    UIA_IsTextPatternAvailablePropertyId, UIA_IsTogglePatternAvailablePropertyId,
    UIA_IsValuePatternAvailablePropertyId, UIA_LegacyIAccessiblePatternId,
    UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId, UIA_NamePropertyId,
    UIA_RadioButtonControlTypeId, UIA_RangeValuePatternId, UIA_RangeValueValuePropertyId,
    UIA_SelectionPatternId, UIA_SliderControlTypeId, UIA_SpinnerControlTypeId,
    UIA_TabItemControlTypeId, UIA_TextPatternId, UIA_ValuePatternId, UIA_WindowControlTypeId,
    UIA_WindowIsModalPropertyId, UIA_CONTROLTYPE_ID, UIA_PROPERTY_ID,
};
use winuse_common::{ElementNode, Rect};

use super::by_place::distance;
use super::collect::{describe, describe_live, is_interactive_control_type, Questions};
use super::open_list::{is_drop_down_list, tells_a_list};
use super::{
    circle, find_control, find_in_window, is_secret, parts, pattern, worker, ControlAt,
    UiaActionError, UiaCommand, PROBE_LIMIT, UIA_E_TIMEOUT,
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
        said_by(&find_control(uia, control).ok()?)
    });
    answer.flatten()
}

pub(super) unsafe fn said_by(field: &IUIAutomationElement) -> Option<String> {
    if is_secret(field) {
        return None;
    }
    if field.CurrentControlType() == Ok(UIA_SliderControlTypeId) {
        return position_of(field).map(|at| meant(at).to_string());
    }
    let value = pattern::<IUIAutomationValuePattern>(field, UIA_ValuePatternId)?;
    let value = value.CurrentValue().ok()?.to_string();
    match value.is_empty() {
        true => (!is_drawn_by_a_page(field)).then_some(value),
        false if is_no_number(field) => Some(String::new()),
        false => Some(value),
    }
}

/// What UI Automation tells of a control, or nothing. It has a default for what is not told.
unsafe fn told<T: for<'a> TryFrom<&'a VARIANT>>(
    el: &IUIAutomationElement,
    property: UIA_PROPERTY_ID,
) -> Option<T> {
    let told = el.GetCurrentPropertyValueEx(property, true).ok()?;
    T::try_from(&told).ok()
}

/// Whether a field of a page takes a number and has something else in it, for example 1999-10. The
/// browser still shows that, but for its page the field is empty. What a page has made itself
/// always tells a number.
unsafe fn is_no_number(field: &IUIAutomationElement) -> bool {
    field.CurrentControlType() == Ok(UIA_SpinnerControlTypeId)
        && told(field, UIA_IsRangeValuePatternAvailablePropertyId) == Some(true)
        && told::<f64>(field, UIA_RangeValueValuePropertyId).is_none()
}

/// Whether a page only calls something a field, and draws the text itself, for example in a
/// picture. Its value is always empty. A real field says whether its value is valid, and an editor
/// that it has lines.
unsafe fn is_drawn_by_a_page(field: &IUIAutomationElement) -> bool {
    let has_lines = |more: BSTR| more.to_string().contains("multiline=true");
    field.CurrentFrameworkId().is_ok_and(|id| id == *"Chrome")
        && told::<bool>(field, UIA_IsDataValidForFormPropertyId).is_none()
        && !told(field, UIA_AriaPropertiesPropertyId).is_some_and(has_lines)
}

/// What a list has chosen, when that is not the entry with this name. `None` when it is, and when
/// the list does not call its entries by what they show: in WPF each of them can have the name of
/// the same class.
pub fn uia_chosen_instead_of(control: ControlAt, entry: String) -> Option<String> {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let list = find_control(uia, control).ok()?;
        let chosen = pattern::<IUIAutomationSelectionPattern>(&list, UIA_SelectionPatternId)?;
        let chosen = chosen.GetCurrentSelection().ok()?.GetElement(0).ok()?;
        let chosen = chosen.CurrentName().ok()?.to_string();
        if chosen.is_empty() || chosen == entry {
            return None;
        }
        let is_entry = VARIANT::from(entry.as_str());
        let is_entry = uia.CreatePropertyCondition(UIA_NamePropertyId, &is_entry);
        list.FindFirst(TreeScope_Children, &is_entry.ok()?).ok()?;
        Some(chosen)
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
    pub place: PlaceOfPart,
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

/// Where a part of a field can be clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceOfPart {
    /// A click here puts the cursor into it.
    Free((i32, i32)),
    /// The button that opens the calendar of the field lies over all of it, and gets a click here.
    /// Some pages draw it over the whole field.
    UnderTheButton((i32, i32)),
    /// The field is too narrow, and shows other parts.
    CutOff,
}

/// How long a page may take to tell what a field consists of. Nothing is typed before that is
/// known, and one with ten thousand things in it needs its time.
const PARTS_WITHIN: Duration = Duration::from_secs(5);

thread_local! {
    /// The field whose parts were asked for last, and whether it has any. They are asked for many
    /// times while it is filled in, and to look for it takes long in a large page.
    static LAST_FIELD: RefCell<Option<(ControlAt, IUIAutomationElement, bool)>> =
        const { RefCell::new(None) };
}

/// The parts that a field of a page consists of, as they are shown. Only those for dates and
/// times have any. `None` when the page does not tell it now.
pub fn uia_parts_of(control: ControlAt) -> Option<Vec<NumberPart>> {
    parts_of(control, false)
}

/// The same for the field that was asked about last, wherever it is now: a hint that comes or goes
/// moves it, and some get wider when they say something.
pub fn uia_parts_now(control: ControlAt) -> Option<Vec<NumberPart>> {
    parts_of(control, true)
}

fn parts_of(control: ControlAt, may_have_moved: bool) -> Option<Vec<NumberPart>> {
    let answer = ask_for(PARTS_WITHIN, move |uia, questions| unsafe {
        // SAFETY: as above.
        let last = LAST_FIELD.with_borrow(|last| last.clone());
        let last = last.filter(|(at, field, _)| {
            *at == control && (may_have_moved || is_still_at(field, control.rect))
        });
        let parts = last.and_then(|(_, field, has_any)| {
            // A field that has lost its parts is on its way out of the page.
            parts_in(uia, &field).filter(|parts| parts.is_empty() != has_any)
        });
        if parts.is_some() {
            return parts;
        }
        let Some(field) = find_in_page_of(uia, questions, control)? else {
            return Some(Vec::new());
        };
        let parts = parts_in(uia, &field)?;
        LAST_FIELD.set(Some((control, field, !parts.is_empty())));
        Some(parts)
    });
    answer.flatten()
}

unsafe fn is_still_at(field: &IUIAutomationElement, place: Rect) -> bool {
    /// As for looking it up.
    const NEAR: i32 = 4;
    let now = field.CurrentBoundingRectangle();
    now.is_ok_and(|now| {
        let now = Rect::new(now.left, now.top, now.right, now.bottom);
        distance(now, place) <= NEAR
    })
}

/// Look a control of a page up, also while the picker of a date is open, which hides what stands
/// behind it from the usual question (see `circle`). `Some(None)` when it is not there, and
/// `None` when the page does not say.
unsafe fn find_in_page_of(
    uia: &IUIAutomation,
    questions: &Questions,
    control: ControlAt,
) -> Option<Option<IUIAutomationElement>> {
    if !circle::has_open_picker(uia, questions, control.hwnd) {
        questions.limit(PARTS_WITHIN);
        let found = find_control(uia, control);
        // Whatever is asked next must not go round for so long when a picker is open then.
        questions.limit(PROBE_LIMIT);
        return match found {
            Ok(found) => Some(Some(found)),
            Err(UiaActionError::NoAnswer(_)) => None,
            Err(_) => Some(None),
        };
    }
    let began = Instant::now();
    let is_too_late = || began.elapsed() >= PARTS_WITHIN;
    let window = HWND(control.hwnd as *mut std::ffi::c_void);
    let root = uia.ElementFromHandle(window).ok()?;
    let told = circle::go_downwards(uia, &root, &questions.with_controls, &is_too_late);
    let mut told = told.controls.into_iter();
    // Where it cannot be found nobody knows what it is: a picker can lie over it.
    let found = told.find(|el| {
        let kind = el.CachedControlType().map_or(0, |kind| kind.0);
        (control.kind == 0 || kind == control.kind) && is_still_at(el, control.rect)
    });
    found.map(Some)
}

/// `None` when they cannot be read.
unsafe fn parts_in(uia: &IUIAutomation, field: &IUIAutomationElement) -> Option<Vec<NumberPart>> {
    let place_of = |el: &IUIAutomationElement| {
        let at = el.CurrentBoundingRectangle().ok()?;
        Some(Rect::new(at.left, at.top, at.right, at.bottom))
    };
    let all_in = |kind: UIA_CONTROLTYPE_ID| {
        let kind = VARIANT::from(kind.0);
        let kind = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind);
        let found = field.FindAll(TreeScope_Children, &kind.ok()?).ok()?;
        let all = (0..found.Length().ok()?).map(|n| found.GetElement(n).ok());
        all.collect::<Option<Vec<_>>>()
    };
    let parts = all_in(UIA_SpinnerControlTypeId)?;
    if parts.is_empty() {
        return Some(Vec::new());
    }
    let shown = place_of(field)?;
    let button = all_in(UIA_ButtonControlTypeId)?.first().and_then(place_of);
    let parts = parts.into_iter().map(|part| {
        let limits = pattern::<IUIAutomationRangeValuePattern>(&part, UIA_RangeValuePatternId)?;
        let rect = place_of(&part)?;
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
            rect,
            place: place_in(shown, rect, button),
            now: text.parse().unwrap_or(told),
            least: limits.CurrentMinimum().ok()? as u32,
            most,
            is_enabled: part.CurrentIsEnabled().ok()?.as_bool(),
            has_focus: part.CurrentHasKeyboardFocus().ok()?.as_bool(),
        })
    });
    parts.collect()
}

/// Where a part can be clicked in a field that has a `button`. In a narrow one that lies over the
/// last part.
fn place_in(field: Rect, part: Rect, button: Option<Rect>) -> PlaceOfPart {
    /// Less than this is missed too easily.
    const WIDE_ENOUGH: i32 = 4;
    let part = part.intersection(field);
    let Some(part) = part.filter(|part| part.width() >= WIDE_ENOUGH) else {
        return PlaceOfPart::CutOff;
    };
    let (x, y) = part.center();
    let Some(over) = button.filter(|button| button.contains(x, y)) else {
        return PlaceOfPart::Free((x, y));
    };
    let left = Rect::new(part.left, part.top, over.left, part.bottom);
    let right = Rect::new(over.right, part.top, part.right, part.bottom);
    let free = if left.width() >= right.width() {
        left
    } else {
        right
    };
    match free.width() >= WIDE_ENOUGH {
        true => PlaceOfPart::Free(free.center()),
        false => PlaceOfPart::UnderTheButton((x, y)),
    }
}

/// The field of a page that a control is a part of, for example the one for a date around the
/// number of its month. `Some(None)` for a number that is a field of its own, or that the page has
/// made itself, and `None` when the page does not tell it now.
pub fn uia_field_around(part: ControlAt) -> Option<Option<ControlAt>> {
    let answer = ask_for(PARTS_WITHIN, move |uia, questions| unsafe {
        // SAFETY: as above.
        let Some(el) = find_in_page_of(uia, questions, part)? else {
            return Some(None);
        };
        // Text can be entered into a field of its own, but not into a part.
        let is_field = el.GetCurrentPropertyValue(UIA_IsTextPatternAvailablePropertyId);
        if bool::try_from(&is_field.ok()?).ok()? {
            return Some(None);
        }
        let field = uia.ControlViewWalker().ok()?.GetParentElement(&el).ok()?;
        // The browser's own for a time is a group that takes the cursor and has a value. What a page
        // puts around a number and the buttons beside it has neither.
        let has = |property| {
            let told = field.GetCurrentPropertyValue(property).ok()?;
            bool::try_from(&told).ok()
        };
        let kind = field.CurrentControlType().ok()?;
        let is_time = kind == UIA_GroupControlTypeId
            && has(UIA_IsKeyboardFocusablePropertyId)?
            && (has(UIA_IsTextPatternAvailablePropertyId)?
                || has(UIA_IsValuePatternAvailablePropertyId)?);
        if kind != UIA_EditControlTypeId && !is_time {
            return Some(None);
        }
        let node = describe_live(&field, Some(part.hwnd))?;
        Some(Some(ControlAt::behind(&node)))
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

/// The class of a view that Chromium makes itself.
const VIEW_OF_THE_BROWSER: &str = "RootView";

/// Whether a dialog of the page in window `hwnd` is open that takes every click beside it. What is
/// drawn there can still be read.
pub fn uia_is_shut_off(hwnd: isize, (x, y): (i32, i32)) -> bool {
    uia_dialog_of(hwnd).is_some_and(|dialog| !dialog.at.contains(x, y))
}

/// A dialog that has to be answered before anything else in its page can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageDialog {
    pub at: Rect,
    /// The browser shows it, for a page that has asked with `alert` or `confirm`. Such a page stands
    /// still.
    pub is_of_the_browser: bool,
}

/// The dialog of the page in a window that is open now.
pub fn uia_dialog_of(hwnd: isize) -> Option<PageDialog> {
    let answer = ask(move |uia, _| unsafe {
        // SAFETY: as above.
        let is = |property| uia.CreatePropertyCondition(property, &VARIANT::from(true));
        // The browser shows what a page asks with `alert` in a view of its own.
        let own = VARIANT::from(VIEW_OF_THE_BROWSER);
        let own = uia.CreatePropertyCondition(UIA_ClassNamePropertyId, &own);
        let own = uia.CreateAndCondition(&is(UIA_IsDialogPropertyId).ok()?, &own.ok()?);
        let which = uia.CreateOrCondition(&is(UIA_WindowIsModalPropertyId).ok()?, &own.ok()?);
        let places = uia.CreateCacheRequest().ok()?;
        places.AddProperty(UIA_BoundingRectanglePropertyId).ok()?;
        places.AddProperty(UIA_ClassNamePropertyId).ok()?;
        let dialogs = parts::find_all(uia, hwnd, &which.ok()?, &places).ok()?;
        // The last one is on top.
        let dialog = dialogs.last()?;
        let at = dialog.CachedBoundingRectangle().ok()?;
        Some(PageDialog {
            at: Rect::new(at.left, at.top, at.right, at.bottom),
            is_of_the_browser: dialog.CachedClassName().ok()? == *VIEW_OF_THE_BROWSER,
        })
    });
    answer.flatten()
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
            least: meant(limits.CurrentMinimum().ok()?),
            most: meant(limits.CurrentMaximum().ok()?),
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

/// The number that a program means. Some count with less than what is told here, and 0.3 comes as
/// 0.30000001192092896.
fn meant(number: f64) -> f64 {
    let short = number as f32;
    let is_short = f64::from(short) == number;
    let meant = is_short.then(|| short.to_string().parse().ok()).flatten();
    meant.unwrap_or(number)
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
    // A limit can be told with more digits than it is meant to have, and nothing beyond is taken.
    let limits = [way.CurrentMinimum(), way.CurrentMaximum()];
    let limit = limits
        .into_iter()
        .flatten()
        .find(|&limit| meant(limit) == to);
    let to = limit.unwrap_or(to);
    way.SetValue(to)?;
    // Chromium tells where one stands with less digits than it takes.
    let is_rounded = slider.CurrentFrameworkId().is_ok_and(|id| id == *"Chrome");
    let is_there = to == before || (is_rounded && to as f32 == before as f32);
    let asked = Instant::now();
    while !is_there && way.CurrentValue().is_ok_and(|now| now == before) {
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
    fn a_part_is_clicked_beside_the_button_of_its_field() {
        use PlaceOfPart::*;
        let (field, part) = (Rect::new(40, 5, 200, 35), Rect::new(100, 10, 130, 30));
        let place = |button: Rect| place_in(field, part, Some(button));
        assert_eq!(place_in(field, part, None), Free((115, 20)));
        // Beside it, and over its edge.
        assert_eq!(place(Rect::new(140, 10, 160, 30)), Free((115, 20)));
        assert_eq!(place(Rect::new(125, 10, 145, 30)), Free((115, 20)));
        // Over its middle: what is left at one side.
        assert_eq!(place(Rect::new(106, 8, 145, 32)), Free((103, 20)));
        assert_eq!(place(Rect::new(90, 8, 120, 32)), Free((125, 20)));
        assert_eq!(place(Rect::new(102, 8, 129, 32)), UnderTheButton((115, 20)));
        assert_eq!(place(Rect::new(0, 0, 300, 40)), UnderTheButton((115, 20)));
        // A narrow field shows only the beginning of it, or nothing.
        let narrow = |right: i32| place_in(Rect::new(40, 5, right, 35), part, None);
        assert_eq!(narrow(110), Free((105, 20)));
        assert_eq!(narrow(102), CutOff);
        assert_eq!(narrow(90), CutOff);
    }

    #[test]
    fn a_number_is_taken_for_the_one_that_is_meant() {
        for number in [0.1f32, 0.3, 0.7, -0.7, 250.0, -20.5, 1.7e12] {
            let written = number.to_string();
            assert_eq!(meant(f64::from(number)).to_string(), written);
        }
        assert_eq!(meant(f64::from(0.1f32)), 0.1);
        assert_eq!(meant(1.7e12f32.into()), 1_700_000_000_000.0);
        // One that is told in full.
        assert_eq!(meant(0.1), 0.1);
        assert_eq!(meant(f64::MAX), f64::MAX);
    }
}
