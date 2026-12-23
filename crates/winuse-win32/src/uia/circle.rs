//! A browser while the picker of a date or a colour is open.
//!
//! The page has the picker in it then, and the picker has the page in it: a question about
//! everything goes round and round until UI Automation gives up, and never comes to what stands
//! behind the picker. So every control is asked only for what is right below it, and none is
//! asked twice. That is quicker than one might think: some fifty milliseconds for a form.

use std::collections::HashSet;
use std::ops::Range;
use std::time::Duration;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Ole::SafeArrayDestroy;
use windows::Win32::UI::Accessibility::*;

use super::collect::Questions;
use crate::dpi::floating_popups;
use crate::page::is_page;

/// Longest time for all levels of a page. In a very long one the usual question gets further.
pub(super) const LONGEST: Duration = Duration::from_millis(700);

/// What a browser has told, level by level.
#[derive(Default)]
pub(super) struct Told {
    /// All controls that are in sight, in the order in which one reads them.
    pub controls: Vec<IUIAutomationElement>,
    /// Which of them are in a picker.
    pickers: Vec<Range<usize>>,
    /// Nothing is missing.
    pub complete: bool,
}

impl Told {
    pub fn is_in_a_picker(&self, control: usize) -> bool {
        self.pickers.iter().any(|picker| picker.contains(&control))
    }
}

/// Whether window `hwnd` is a browser with something above it that tells nothing of itself.
///
/// # Safety
/// On the thread that made `uia`.
pub(super) unsafe fn has_open_picker(
    uia: &IUIAutomation,
    questions: &Questions,
    hwnd: isize,
) -> bool {
    let tells_nothing = |popup: isize| {
        let root = uia.ElementFromHandle(HWND(popup as *mut std::ffi::c_void));
        root.and_then(|root| root.FindAll(TreeScope_Subtree, &questions.wanted)?.Length())
            .is_ok_and(|count| count == 0)
    };
    is_page(hwnd)
        && floating_popups(hwnd)
            .into_iter()
            .any(|(popup, _)| is_page(popup) && tells_nothing(popup))
}

/// Go through everything below `root`. `time_is_up` is asked before each question.
///
/// # Safety
/// On the thread that made `uia`.
pub(super) unsafe fn go_downwards(
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
    details: &IUIAutomationCacheRequest,
    time_is_up: &dyn Fn() -> bool,
) -> Told {
    let mut told = Told::default();
    let Ok(everything) = uia.ControlViewCondition() else {
        return told;
    };
    let mut known = HashSet::new();
    let mut complete = true;
    // With each control, where the first one stands that is in the same one as it.
    let mut left = vec![(root.clone(), 0)];
    while let Some((control, first)) = left.pop() {
        if time_is_up() {
            return told;
        }
        let is_root = known.is_empty();
        if id_of(uia, &control).is_some_and(|id| !known.insert(id)) {
            // Here the page begins once more, so what stands before it is the picker.
            told.pickers.push(first..told.controls.len());
            continue;
        }
        if !is_root {
            told.controls.push(control.clone());
            if is_scrolled_away(&control) {
                continue;
            }
        }
        let below = control.FindAllBuildCache(TreeScope_Children, &everything, details);
        let count = below.as_ref().map_or(0, |all| all.Length().unwrap_or(0));
        complete &= below.is_ok();
        let below = below
            .iter()
            .flat_map(|all| (0..count).map(|n| all.GetElement(n)));
        let first = told.controls.len();
        let begin = left.len();
        left.extend(below.flatten().map(|control| (control, first)));
        // The last one in the list is the next one.
        left[begin..].reverse();
    }
    told.complete = complete;
    told
}

/// Whether a control is out of sight, and everything in it with it. One without a size can have
/// something in it that shows.
unsafe fn is_scrolled_away(control: &IUIAutomationElement) -> bool {
    let has_size = control
        .CachedBoundingRectangle()
        .is_ok_and(|r| r.right > r.left && r.bottom > r.top);
    has_size && control.CachedIsOffscreen().is_ok_and(|off| off.as_bool())
}

/// The number of a control, which no other one has at the same time.
pub(super) unsafe fn id_of(
    uia: &IUIAutomation,
    control: &IUIAutomationElement,
) -> Option<Vec<i32>> {
    let told = control.GetRuntimeId().ok()?;
    let mut numbers: *mut i32 = std::ptr::null_mut();
    let count = uia.IntSafeArrayToNativeArray(told, &mut numbers);
    // SAFETY: the array was made for this call and is freed here, and so is its copy, which has
    // as many numbers as was said.
    let _ = SafeArrayDestroy(told);
    let id = count
        .ok()
        .filter(|_| !numbers.is_null())
        .map(|count| std::slice::from_raw_parts(numbers, count.max(0) as usize).to_vec());
    CoTaskMemFree(Some(numbers as *const std::ffi::c_void));
    id
}
