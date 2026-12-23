//! Questions about one control: what it does with text, what it stands on and consists of, and how
//! to give it the focus.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::core::{BSTR, VARIANT};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{
    IUIAutomation, IUIAutomationCacheRequest, IUIAutomationElement,
    IUIAutomationExpandCollapsePattern, IUIAutomationLegacyIAccessiblePattern,
    IUIAutomationRangeValuePattern, IUIAutomationSelectionPattern, IUIAutomationTextPattern,
    IUIAutomationTextRange, IUIAutomationValuePattern, TextPatternRangeEndpoint_End,
    TextPatternRangeEndpoint_Start, TreeScope_Children, TreeScope_Descendants,
    UIA_AriaPropertiesPropertyId, UIA_AutomationIdPropertyId, UIA_BoundingRectanglePropertyId,
    UIA_ButtonControlTypeId, UIA_ClassNamePropertyId, UIA_ComboBoxControlTypeId,
    UIA_ControlTypePropertyId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
    UIA_ExpandCollapsePatternId, UIA_GroupControlTypeId, UIA_HasKeyboardFocusPropertyId,
    UIA_HeaderItemControlTypeId, UIA_HelpTextPropertyId, UIA_IsDataValidForFormPropertyId,
    UIA_IsDialogPropertyId, UIA_IsEnabledPropertyId, UIA_IsKeyboardFocusablePropertyId,
    UIA_IsRangeValuePatternAvailablePropertyId, UIA_IsTextPatternAvailablePropertyId,
    UIA_IsTogglePatternAvailablePropertyId, UIA_IsValuePatternAvailablePropertyId,
    UIA_LegacyIAccessiblePatternId, UIA_ListItemControlTypeId, UIA_MenuItemControlTypeId,
    UIA_NamePropertyId, UIA_RadioButtonControlTypeId, UIA_RangeValueMaximumPropertyId,
    UIA_RangeValueMinimumPropertyId, UIA_RangeValuePatternId, UIA_RangeValueValuePropertyId,
    UIA_SelectionPatternId, UIA_SliderControlTypeId, UIA_SpinnerControlTypeId,
    UIA_TabItemControlTypeId, UIA_TextPatternId, UIA_ValuePatternId, UIA_ValueValuePropertyId,
    UIA_WindowControlTypeId, UIA_WindowIsModalPropertyId, UIA_CONTROLTYPE_ID,
    UIA_E_ELEMENTNOTAVAILABLE, UIA_PROPERTY_ID,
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

/// A field that was found in a page. Its parts are asked for many times while it is filled in, and
/// to look for it takes long in a large page.
#[derive(Clone)]
struct FoundField {
    at: ControlAt,
    field: IUIAutomationElement,
    /// What it said when it was asked last, and where it was.
    parts: Vec<NumberPart>,
    place: Rect,
    called: Called,
}

/// What a page calls a field, its id there, and its kind. The one that the page draws in place of
/// it is called the same.
#[derive(Debug, Clone, Default, PartialEq)]
struct Called {
    name: String,
    id: String,
    kind: i32,
}

thread_local! {
    /// The one that was asked about last.
    static LAST_FIELD: RefCell<Option<FoundField>> = const { RefCell::new(None) };
    /// The one that was filled in last, wherever it is now.
    static FILLED_IN: RefCell<Option<FoundField>> = const { RefCell::new(None) };
}

/// Whether a question has got no answer in time. What was asked is still there then, and says it
/// when the program goes on.
fn is_late(why: &windows::core::Error) -> bool {
    why.code().0 as u32 == UIA_E_TIMEOUT
}

impl FoundField {
    /// The field at the place of a control. `Some(None)` when there is none, and `None` when the
    /// page does not say.
    unsafe fn at_its_place(
        uia: &IUIAutomation,
        questions: &Questions,
        control: ControlAt,
    ) -> Option<Option<Self>> {
        let last = LAST_FIELD.with_borrow(|last| last.clone());
        let last = last.filter(|last| last.at == control && is_still_at(&last.field, control.rect));
        let again = last.and_then(|last| {
            let now = Self::of(uia, control, last.field).ok()?;
            (now.parts.len() == last.parts.len()).then_some(now)
        });
        if again.is_some() {
            return Some(again);
        }
        let Some(field) = find_in_page_of(uia, questions, control)? else {
            return Some(None);
        };
        let found = Self::of(uia, control, field).ok()?;
        LAST_FIELD.set(Some(found.clone()));
        Some(Some(found))
    }

    /// The same one, asked again. An answer that comes late is waited for, but no longer than
    /// `within`. `Some(None)` when it is not there any more or has lost some of its parts: then it
    /// is on its way out of the page.
    unsafe fn asked_again(
        &self,
        uia: &IUIAutomation,
        questions: &Questions,
        within: Duration,
    ) -> Option<Option<Self>> {
        let asked = Instant::now();
        let now = loop {
            let left = within.saturating_sub(asked.elapsed());
            questions.limit(left.max(PROBE_LIMIT));
            match Self::of(uia, self.at, self.field.clone()) {
                Err(why) if is_late(&why) && asked.elapsed() < within => {}
                Err(why) if is_late(&why) => break None,
                now => break Some(now.ok()),
            }
        };
        questions.limit(PROBE_LIMIT);
        let is_whole = |now: &Self| now.parts.len() == self.parts.len();
        now.map(|now| now.filter(is_whole))
    }

    /// What has become of it since then, and whether that is another part of the page. `Some(None)`
    /// when it is gone, and `None` when the page does not say.
    unsafe fn now(
        &self,
        uia: &IUIAutomation,
        questions: &Questions,
        typed: &[Typed],
        within: Duration,
    ) -> Option<Option<(Self, bool)>> {
        let is_it = |now: &Self| {
            self.called == now.called && is_followed_by(&self.parts, &now.parts, typed)
        };
        let Some(now) = self.asked_again(uia, questions, within)? else {
            let may_be_it = |now: &Self| {
                self.called == now.called && is_left_alone(&self.parts, &now.parts, typed)
            };
            let anew = self.drawn_anew(uia, questions, is_it, may_be_it)?;
            return Some(anew.map(|anew| (anew, true)));
        };
        let has_its_name = self.called == now.called;
        if has_its_name && is_left_alone(&self.parts, &now.parts, typed) {
            return Some(Some((now, false)));
        }
        // Some pages keep the fields of a list, and give them the names and dates of other rows
        // when it is sorted. What is typed next would go into one of those.
        let others = self.all_called_so(uia, questions)?;
        if has_its_name {
            // Or the page has put the date right, which is no other row.
            let is_another = others.len() > 1 || self.is_said_elsewhere(uia, questions, typed)?;
            return Some((!is_another).then_some((now, false)));
        }
        Some(match <[_; 1]>::try_from(others) {
            Ok([it]) => {
                let there = Self::of(uia, self.at, it).ok().filter(is_it);
                there.map(|there| (there, true))
            }
            // Its name can tell its date, too.
            Err(others) if others.is_empty() && now.called.id == self.called.id => {
                let is_it = is_followed_by(&self.parts, &now.parts, typed);
                is_it.then_some((now, false))
            }
            Err(_) => None,
        })
    }

    /// The one that the page has drawn in place of this one: at the same place, or anywhere when
    /// nothing else is called the same. `Some(None)` when there is none, and `None` when the page
    /// does not say. At its old place there can be the next row of a list, and that can be called
    /// the same. But it says another date (`is_it`). The only one of the page may also say what it
    /// said before the last keys (`may_be_it`): they are lost when the page is loaded again just
    /// then.
    unsafe fn drawn_anew(
        &self,
        uia: &IUIAutomation,
        questions: &Questions,
        is_it: impl Fn(&Self) -> bool,
        may_be_it: impl Fn(&Self) -> bool,
    ) -> Option<Option<Self>> {
        // Everything is asked once more, because a page that is loaded again names it only later.
        let of = |field| Self::of(uia, self.at, field).ok();
        let there = find_in_page_of(uia, questions, self.at)?;
        let there = there.and_then(of).filter(is_it);
        if there.is_some() {
            return Some(there);
        }
        let all = <[_; 1]>::try_from(self.all_called_so(uia, questions)?);
        Some(all.ok().and_then(|[it]| of(it)).filter(may_be_it))
    }

    /// All controls of the page that are called as it was, or none when it had neither a name nor
    /// an id. `None` when the page does not say.
    unsafe fn all_called_so(
        &self,
        uia: &IUIAutomation,
        questions: &Questions,
    ) -> Option<Vec<IUIAutomationElement>> {
        let Called { name, id, kind } = &self.called;
        if name.is_empty() && id.is_empty() {
            return Some(Vec::new());
        }
        let window = self.at.hwnd;
        // The usual question goes round and round then, and finds each of them many times.
        let found = if circle::has_open_picker(uia, questions, window) {
            behind_a_picker(uia, questions, window)?
        } else {
            let is = |property, value: VARIANT| uia.CreatePropertyCondition(property, &value);
            let is_called_so = match id.is_empty() {
                true => is(UIA_NamePropertyId, VARIANT::from(name.as_str())),
                false => is(UIA_AutomationIdPropertyId, VARIANT::from(id.as_str())),
            };
            let kind = is(UIA_ControlTypePropertyId, VARIANT::from(*kind));
            let is_it = uia.CreateAndCondition(&is_called_so.ok()?, &kind.ok()?);
            let details = details_of_parts(uia).ok()?;
            questions.limit(ANSWERS_SLOWLY_WITHIN);
            let found = parts::find_all(uia, window, &is_it.ok()?, &details);
            questions.limit(PROBE_LIMIT);
            found.ok()?
        };
        let mut known = HashSet::new();
        let found = found.into_iter().filter(|el| {
            let called = called(el);
            called == self.called && circle::id_of(uia, el).is_none_or(|id| known.insert(id))
        });
        Some(found.collect())
    }

    /// Whether another field of the page says now what was typed into this one.
    unsafe fn is_said_elsewhere(
        &self,
        uia: &IUIAutomation,
        questions: &Questions,
        typed: &[Typed],
    ) -> Option<bool> {
        if circle::has_open_picker(uia, questions, self.at.hwnd) {
            return Some(false);
        }
        let is_part = VARIANT::from(UIA_SpinnerControlTypeId.0);
        let is_part = uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &is_part);
        let details = details_of_parts(uia).ok()?;
        let all = parts::find_all(uia, self.at.hwnd, &is_part.ok()?, &details).ok()?;
        let says = |part| said_in(part).ok().flatten();
        let all: Vec<Option<u32>> = all.iter().map(says).collect();
        let before: Vec<Option<u32>> = self.parts.iter().map(entered).collect();
        let mut fields = all.windows(before.len().max(1));
        Some(fields.any(|field| has_number_of(field, typed) && follows(&before, field, typed)))
    }

    /// `at` is where it was found. An error when it is not there any more, and when it does not
    /// answer in time ([`is_late`]). All of it is asked at once: a field is looked at after each
    /// key.
    unsafe fn of(
        uia: &IUIAutomation,
        at: ControlAt,
        field: IUIAutomationElement,
    ) -> windows::core::Result<Self> {
        let is = |kind: UIA_CONTROLTYPE_ID| {
            let kind = VARIANT::from(kind.0);
            uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)
        };
        let which = uia.CreateOrCondition(
            &is(UIA_SpinnerControlTypeId)?,
            &is(UIA_ButtonControlTypeId)?,
        )?;
        let details = details_of_parts(uia)?;
        let found = field.FindAllBuildCache(TreeScope_Children, &which, &details)?;
        let all = (0..found.Length()?).map(|n| found.GetElement(n));
        let all = all.collect::<windows::core::Result<Vec<_>>>()?;
        let is_part = |el: &IUIAutomationElement| {
            let kind = el.CachedControlType();
            kind == Ok(UIA_SpinnerControlTypeId)
        };
        let (parts, buttons): (Vec<_>, Vec<_>) = all.into_iter().partition(is_part);
        let mut found = Self {
            at,
            field,
            parts: Vec::new(),
            place: at.rect,
            called: Called::default(),
        };
        if parts.is_empty() {
            return Ok(found);
        }
        let itself = found.field.BuildUpdatedCache(&details)?;
        found.called = called(&itself);
        found.place = place_of(&itself)?;
        if !found.place.is_valid() {
            // The page is about to be loaded again.
            return Err(windows::core::HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32).into());
        }
        let button = buttons.first().and_then(|button| place_of(button).ok());
        for part in parts {
            found.parts.push(part_of(&part, found.place, button)?);
        }
        Ok(found)
    }
}

/// What is told of a field and of its parts.
unsafe fn details_of_parts(
    uia: &IUIAutomation,
) -> windows::core::Result<IUIAutomationCacheRequest> {
    let details = uia.CreateCacheRequest()?;
    for property in [
        UIA_ControlTypePropertyId,
        UIA_NamePropertyId,
        UIA_AutomationIdPropertyId,
        UIA_BoundingRectanglePropertyId,
        UIA_RangeValueValuePropertyId,
        UIA_RangeValueMinimumPropertyId,
        UIA_RangeValueMaximumPropertyId,
        UIA_ValueValuePropertyId,
        UIA_HelpTextPropertyId,
        UIA_IsEnabledPropertyId,
        UIA_HasKeyboardFocusPropertyId,
    ] {
        details.AddProperty(property)?;
    }
    Ok(details)
}

unsafe fn called(field: &IUIAutomationElement) -> Called {
    let said = |text: windows::core::Result<BSTR>| text.unwrap_or_default().to_string();
    Called {
        name: said(field.CachedName()),
        id: said(field.CachedAutomationId()),
        kind: field.CachedControlType().map_or(0, |kind| kind.0),
    }
}

unsafe fn place_of(el: &IUIAutomationElement) -> windows::core::Result<Rect> {
    let at = el.CachedBoundingRectangle()?;
    Ok(Rect::new(at.left, at.top, at.right, at.bottom))
}

/// The number that a part says, `None` when nothing was entered.
unsafe fn said_in(part: &IUIAutomationElement) -> windows::core::Result<Option<u32>> {
    let text = part.GetCachedPropertyValue(UIA_ValueValuePropertyId)?;
    let text = BSTR::try_from(&text)?.to_string();
    // A zero that was entered fills the part: 00.
    if text == "0" {
        return Ok(None);
    }
    // One outside of the limits is told as the nearest one inside, but it says the right one.
    let told = part.GetCachedPropertyValue(UIA_RangeValueValuePropertyId)?;
    Ok(Some(text.parse().unwrap_or(f64::try_from(&told)? as u32)))
}

/// One part of a field that is shown at `field` and has a `button`.
unsafe fn part_of(
    part: &IUIAutomationElement,
    field: Rect,
    button: Option<Rect>,
) -> windows::core::Result<NumberPart> {
    let limit = |property| {
        let limit = part.GetCachedPropertyValue(property)?;
        windows::core::Result::Ok(f64::try_from(&limit)? as u32)
    };
    let text = part.GetCachedPropertyValue(UIA_ValueValuePropertyId)?;
    let text = BSTR::try_from(&text)?.to_string();
    let (rect, now) = (place_of(part)?, said_in(part)?);
    let most = limit(UIA_RangeValueMaximumPropertyId)?;
    // Without a name it has as many dashes as the longest one has letters.
    let dashes = part.CachedHelpText()?.to_string();
    let has_name = most < 100 && dashes.len() > 2 && !dashes.contains(|it| it != '-');
    Ok(NumberPart {
        is_empty: now.is_none(),
        is_word: has_name || text.contains(char::is_alphabetic),
        rect,
        place: place_in(field, rect, button),
        now: now.unwrap_or(0),
        least: limit(UIA_RangeValueMinimumPropertyId)?,
        most,
        is_enabled: part.CachedIsEnabled()?.as_bool(),
        has_focus: part.CachedHasKeyboardFocus()?.as_bool(),
    })
}

/// A key that was sent to a field: the part that got it, and what that says then.
pub type Typed = (usize, Option<u32>);

fn entered(part: &NumberPart) -> Option<u32> {
    (!part.is_empty).then_some(part.now)
}

/// Whether a field that said `before` can say `now`, after these keys. A part that was typed into
/// says what one of them has made of it, and no longer what it said before all of them.
fn is_followed_by(before: &[NumberPart], now: &[NumberPart], typed: &[Typed]) -> bool {
    let [before, now] = [before, now].map(|parts| parts.iter().map(entered).collect::<Vec<_>>());
    follows(&before, &now, typed)
}

fn follows(before: &[Option<u32>], now: &[Option<u32>], typed: &[Typed]) -> bool {
    let mut both = before.iter().zip(now).enumerate();
    before.len() == now.len()
        && both.all(|(n, (before, now))| {
            let typed = typed.iter().filter(|(part, _)| *part == n);
            let typed: Vec<Option<u32>> = typed.map(|(_, says)| *says).collect();
            let known = typed.iter().rposition(|says| says == before);
            match typed.is_empty() {
                true => now == before,
                false => typed[known.unwrap_or(0)..].contains(now),
            }
        })
}

/// Whether a field says a number that was typed. An empty one says nothing of that.
fn has_number_of(field: &[Option<u32>], typed: &[Typed]) -> bool {
    let mut typed = typed.iter().filter(|(_, says)| says.is_some());
    typed.any(|(part, says)| field.get(*part) == Some(says))
}

/// Whether nothing but the keys has changed a field. It may still say what it said before them.
fn is_left_alone(before: &[NumberPart], now: &[NumberPart], typed: &[Typed]) -> bool {
    let mut both = before.iter().zip(now).enumerate();
    before.len() == now.len()
        && both.all(|(n, (before, now))| {
            entered(now) == entered(before) || typed.contains(&(n, entered(now)))
        })
}

/// The parts that a field of a page consists of, as they are shown. Only those for dates and
/// times have any. `None` when the page does not tell it now.
pub fn uia_parts_of(control: ControlAt) -> Option<Vec<NumberPart>> {
    let answer = ask_for(PARTS_WITHIN, move |uia, questions| unsafe {
        // SAFETY: as above.
        let found = FoundField::at_its_place(uia, questions, control)?;
        Some(found.map(|field| field.parts).unwrap_or_default())
    });
    answer.flatten()
}

/// The same for a field that is filled in now. It is followed from then on, see [`uia_parts_now`].
pub fn uia_parts_to_fill_in(control: ControlAt) -> Option<Vec<NumberPart>> {
    let answer = ask_for(PARTS_WITHIN, move |uia, questions| unsafe {
        // SAFETY: as above.
        let found = FoundField::at_its_place(uia, questions, control)?;
        FILLED_IN.set(found.clone());
        Some(found.map(|field| field.parts).unwrap_or_default())
    });
    answer.flatten()
}

/// What has become of a field while it is filled in.
#[derive(Debug, Clone, Default)]
pub struct FieldNow {
    /// None when it is gone.
    pub parts: Vec<NumberPart>,
    pub place: Rect,
    /// It is another part of the page than before.
    pub is_anew: bool,
}

/// The field that was filled in last, wherever it is now: a hint that comes or goes moves it, and
/// so does a list that is sorted by date. Many pages draw such a list anew after each change, or
/// put the rows into other fields: it is known by its name, and by the keys that were `typed` into
/// it. Any other field is asked about at its place. `None` when the page does not answer `within`
/// this time: it can stand still, for example while it opens its first calendar.
pub fn uia_parts_now(control: ControlAt, typed: Vec<Typed>, within: Duration) -> Option<FieldNow> {
    let answer = ask_for(PARTS_WITHIN, move |uia, questions| unsafe {
        // SAFETY: as above.
        let filled_in = FILLED_IN.with_borrow(|field| field.clone());
        let now = match filled_in.filter(|field| field.at == control) {
            Some(field) => {
                let now = field.now(uia, questions, &typed, within)?;
                if let Some((now, _)) = &now {
                    FILLED_IN.set(Some(now.clone()));
                }
                now
            }
            None => {
                let found = FoundField::at_its_place(uia, questions, control)?;
                found.map(|field| (field, false))
            }
        };
        let now = now.map(|(field, is_anew)| FieldNow {
            parts: field.parts,
            place: field.place,
            is_anew,
        });
        Some(now.unwrap_or_default())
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
    let mut told = behind_a_picker(uia, questions, control.hwnd)?.into_iter();
    // Where it cannot be found nobody knows what it is: a picker can lie over it.
    let found = told.find(|el| {
        let kind = el.CachedControlType().map_or(0, |kind| kind.0);
        (control.kind == 0 || kind == control.kind) && is_still_at(el, control.rect)
    });
    found.map(Some)
}

/// What there is in a page while a picker is open in front of it.
unsafe fn behind_a_picker(
    uia: &IUIAutomation,
    questions: &Questions,
    hwnd: isize,
) -> Option<Vec<IUIAutomationElement>> {
    let began = Instant::now();
    let is_too_late = || began.elapsed() >= PARTS_WITHIN;
    let window = HWND(hwnd as *mut std::ffi::c_void);
    let root = uia.ElementFromHandle(window).ok()?;
    let told = circle::go_downwards(uia, &root, &questions.with_controls, &is_too_late);
    Some(told.controls)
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

/// The dialog of the page in a window that is open now. The last one is on top.
pub fn uia_dialog_of(hwnd: isize) -> Option<PageDialog> {
    uia_dialogs_of(hwnd).pop()
}

/// All of them. A page calls also something a dialog that is open all the time and leaves the rest
/// of it alone: a banner that asks about cookies, a chat.
pub fn uia_dialogs_of(hwnd: isize) -> Vec<PageDialog> {
    let answer = ask(move |uia, questions| unsafe {
        // SAFETY: as above.
        // A dialog closes the picker of a date, and with an open one the question would go round
        // and round.
        if circle::has_open_picker(uia, questions, hwnd) {
            return None;
        }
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
        let dialogs = dialogs.iter().filter_map(|dialog| {
            Some(PageDialog {
                at: place_of(dialog).ok()?,
                is_of_the_browser: dialog.CachedClassName().ok()? == *VIEW_OF_THE_BROWSER,
            })
        });
        Some(dialogs.collect())
    });
    answer.flatten().unwrap_or_default()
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
    fn a_field_that_was_drawn_anew_says_what_it_said() {
        let date = |numbers: [u32; 3]| {
            let part = |now| NumberPart {
                rect: Rect::new(0, 0, 10, 10),
                place: PlaceOfPart::CutOff,
                now,
                least: 1,
                most: 9_999,
                is_empty: now == 0,
                is_word: false,
                is_enabled: true,
                has_focus: false,
            };
            numbers.map(part)
        };
        let follows =
            |before, now, typed: &[Typed]| is_followed_by(&date(before), &date(now), typed);
        let before = [12, 1, 2026];
        assert!(follows(before, before, &[]));
        // The day got two digits, and then the month was emptied.
        let day = [(1, Some(2)), (1, Some(28))];
        assert!(follows(before, [12, 2, 2026], &day) && follows(before, [12, 28, 2026], &day));
        assert!(follows([12, 2, 2026], [12, 28, 2026], &day));
        let both = [day[0], day[1], (0, None)];
        assert!(follows([12, 28, 2026], [0, 28, 2026], &both));
        // The next row of the list is at its place now, and can have the same date.
        assert!(!follows(before, [12, 10, 2026], &day) && !follows(before, before, &day));
        assert!(!follows([12, 28, 2026], [12, 2, 2026], &day));
        assert!(!follows(before, [11, 28, 2026], &day) && !follows(before, [12, 2, 2026], &[]));
        assert!(!is_followed_by(&date(before), &[], &day));
        // The same field may not have heard of the keys yet, or has lost them.
        assert!(!is_left_alone(&date(before), &[], &day));
        let is_left_alone = |now| is_left_alone(&date(before), &date(now), &day);
        assert!(is_left_alone(before) && is_left_alone([12, 2, 2026]));
        assert!(is_left_alone([12, 28, 2026]));
        // Its page has put another date in it, or another row of the list.
        assert!(!is_left_alone([12, 3, 2026]) && !is_left_alone([11, 28, 2026]));
        // Where the date has gone it can be read, but not in a field that is empty.
        let emptied = [day[0], (1, None)];
        assert!(has_number_of(&[Some(12), Some(2), Some(2026)], &emptied));
        assert!(!has_number_of(&[None; 3], &emptied) && !has_number_of(&[Some(12)], &emptied));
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
