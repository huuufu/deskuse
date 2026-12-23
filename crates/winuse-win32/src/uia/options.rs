//! The options of a drop-down list of a page that is open.
//!
//! The browser tells the place of each as if the list had not been scrolled. When it opens at what
//! is chosen, the options that a person sees are told as out of sight, and those that are told as
//! in view lie somewhere else. So nobody may click one at its place. It is chosen by itself.

use std::time::Instant;

use windows::core::VARIANT;
use windows::Win32::UI::Accessibility::*;
use winuse_common::{ElementNode, RuntimeState, WinUseError, WinUseResult};

use super::collect::describe;
use super::open_list::{
    act, ask, few_details, is_entry, is_kind, LOOK_LIMIT, MOVES_WITHIN, PAUSE, TELLS_WITHIN,
};
use super::parts::find_all;
use super::{find_control, pattern, ControlAt};
use crate::behind::post_click;
use crate::dpi::floating_popups;
use crate::page::is_page;

/// How an option is marked that its browser tells as out of sight, see [`ElementNode::source`].
pub const OUT_OF_SIGHT: &str = "uia_option";

/// The options of the open list of a page that are told as out of sight. A person can see some of
/// them. There are none when no list is open.
pub fn uia_options_out_of_sight(hwnd: isize) -> Vec<ElementNode> {
    let options = ask(LOOK_LIMIT, move |uia| unsafe {
        // SAFETY: this runs on the thread that made `uia`.
        let (is_open, is_hidden) = (
            VARIANT::from(ExpandCollapseState_Expanded.0),
            VARIANT::from(true),
        );
        let state = UIA_ExpandCollapseExpandCollapseStatePropertyId;
        let is_open = uia.CreatePropertyCondition(state, &is_open)?;
        let is_open_list =
            uia.CreateAndCondition(&is_kind(uia, UIA_ComboBoxControlTypeId)?, &is_open)?;
        let is_hidden = uia.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &is_hidden)?;
        let question = uia.CreateAndCondition(&is_entry(uia)?, &is_hidden)?;
        let details = few_details(uia)?;
        let mut options = Vec::new();
        for list in find_all(uia, hwnd, &is_open_list, &uia.CreateCacheRequest()?)? {
            let all = list.FindAllBuildCache(TreeScope_Descendants, &question, &details)?;
            for n in 0..all.Length()? {
                options.extend(describe(&all.GetElement(n)?, Some(hwnd)));
            }
        }
        Ok(options)
    });
    let mark = |option| ElementNode {
        source: OUT_OF_SIGHT.into(),
        told_by: hwnd,
        ..option
    };
    let options = options.inspect_err(|why| tracing::debug!("no options are told: {why}"));
    options.unwrap_or_default().into_iter().map(mark).collect()
}

/// Whether a control of window `hwnd` may be one of these options. The list that the browser itself
/// has opened is a window of its own, and its options are told by the page.
pub fn may_be_an_option(hwnd: isize, el: &ElementNode) -> bool {
    el.control_type == "ListItem" && el.told_by == hwnd && has_window_for_options(hwnd)
}

/// Whether the browser has opened a window for the options of a page. It does not for a list that
/// the page draws itself (`appearance: base-select`).
pub(super) fn has_window_for_options(hwnd: isize) -> bool {
    let mut above = floating_popups(hwnd).into_iter();
    above.any(|(window, _)| is_page(window))
}

/// Close the list of an option that was chosen without a click, when it is still open: a page that
/// draws its list itself does not close it then, and the next click would choose another option.
/// False when it stays open.
pub fn uia_close_list_of(runtime: &RuntimeState, option: &ElementNode) -> WinUseResult<bool> {
    let field = || {
        let option = ControlAt::behind(option);
        let field = ask(LOOK_LIMIT, move |uia| unsafe {
            // SAFETY: as above.
            let Ok(option) = find_control(uia, option) else {
                return Ok(None);
            };
            let field = open_field_around(uia, &option);
            field
                .map(|(field, _)| field.CurrentBoundingRectangle())
                .transpose()
        });
        field.ok().flatten()
    };
    let (mut since, mut is_clicked) = (Instant::now(), false);
    while let Some(at) = field() {
        match is_clicked {
            true if since.elapsed() >= TELLS_WITHIN => return Ok(false),
            // When the page is closing it just now, the click would open it again.
            false if since.elapsed() >= MOVES_WITHIN => {
                let middle = ((at.left + at.right) / 2, (at.top + at.bottom) / 2);
                post_click(runtime, option.hwnd, middle, 1)?;
                (since, is_clicked) = (Instant::now(), true);
            }
            _ => std::thread::sleep(PAUSE),
        }
    }
    Ok(true)
}

/// What came of looking for the list of an option.
enum Found {
    /// It is in no open list.
    Another,
    IsDisabled,
    Chosen,
}

/// Choose an option of the open list of a page, and close the list as a click on it does. False
/// when the control is none. The program may call it one all the same: a page can make its own.
pub fn uia_choose_option(option: ControlAt) -> WinUseResult<bool> {
    let chosen = act(move |uia, begin| unsafe {
        // SAFETY: as above.
        let Ok(option) = find_control(uia, option) else {
            return Ok(Found::Another);
        };
        let Some((_, list)) = open_field_around(uia, &option) else {
            return Ok(Found::Another);
        };
        // One that is disabled does not say that it can be chosen.
        if !option.CurrentIsEnabled()?.as_bool() {
            return Ok(Found::IsDisabled);
        }
        let way = UIA_SelectionItemPatternId;
        let Some(way) = pattern::<IUIAutomationSelectionItemPattern>(&option, way) else {
            return Ok(Found::Another);
        };
        if !begin() {
            return Err(windows::core::Error::empty());
        }
        way.Select()?;
        // Whatever goes wrong now, it is chosen.
        let _ = list.Collapse();
        let asked = Instant::now();
        while is_open(&list) && asked.elapsed() < TELLS_WITHIN {
            std::thread::sleep(PAUSE);
        }
        Ok(Found::Chosen)
    });
    match chosen? {
        Found::Another => Ok(false),
        Found::Chosen => Ok(true),
        Found::IsDisabled => Err(WinUseError::NotSupported(
            "This entry of the list is disabled, so nothing was chosen.".into(),
        )),
    }
}

unsafe fn is_open(list: &IUIAutomationExpandCollapsePattern) -> bool {
    list.CurrentExpandCollapseState() == Ok(ExpandCollapseState_Expanded)
}

/// The field that an option is in, when its list is open.
unsafe fn open_field_around(
    uia: &IUIAutomation,
    option: &IUIAutomationElement,
) -> Option<(IUIAutomationElement, IUIAutomationExpandCollapsePattern)> {
    /// An option can be in a group of its list.
    const HIGHEST: usize = 2;
    let walker = uia.ControlViewWalker().ok()?;
    let mut at = walker.GetParentElement(option).ok()?;
    for _ in 0..HIGHEST {
        if at.CurrentControlType().ok()? == UIA_ComboBoxControlTypeId {
            let list = pattern(&at, UIA_ExpandCollapsePatternId)?;
            return is_open(&list).then_some((at, list));
        }
        at = walker.GetParentElement(&at).ok()?;
    }
    None
}
