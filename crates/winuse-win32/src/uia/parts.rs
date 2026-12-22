//! Takes a window apart that must not be asked as a whole: there is a list in it whose rows are
//! asked for one by one (see `lists`), or something that did not answer in time before.

use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::{BS_DEFSPLITBUTTON, BS_SPLITBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindow, GetWindowLongW, IsChild, IsWindow, BS_TYPEMASK, GWL_STYLE, GW_CHILD, WS_HSCROLL,
    WS_VSCROLL,
};

use super::lists::{is_right_inside, windows_inside, List};
use crate::dpi::read_window_class;

/// A window that needed too long is not asked again for this long, and twice as long each time
/// that it needs too long again: every question holds up its program.
const REMEMBER_SLOW: Duration = Duration::from_secs(60);
const LONGEST_MEMORY: Duration = Duration::from_secs(3_600);

/// A window that did not answer in time. Mostly it is one inside of the window of a program, and
/// everything else in there answers at once.
struct Slow {
    hwnd: isize,
    since: Instant,
    how_long: Duration,
}

static SLOW: Mutex<Vec<Slow>> = Mutex::new(Vec::new());

pub(super) fn remember_slow(hwnd: isize) {
    remember_in(&mut SLOW.lock(), hwnd, Instant::now());
}

fn remember_in(slow: &mut Vec<Slow>, hwnd: isize, now: Instant) {
    if hwnd == 0 {
        return;
    }
    match slow.iter_mut().find(|slow| slow.hwnd == hwnd) {
        // Two threads can have asked it at the same time.
        Some(known) if now < known.since + known.how_long => {}
        Some(known) => {
            known.since = now;
            known.how_long = (known.how_long * 2).min(LONGEST_MEMORY);
        }
        None => slow.push(Slow {
            hwnd,
            since: now,
            how_long: REMEMBER_SLOW,
        }),
    }
}

/// The windows that should not be asked now.
fn still_slow(slow: &[Slow], now: Instant) -> impl Iterator<Item = isize> + '_ {
    let is_known = move |slow: &&Slow| now < slow.since + slow.how_long;
    slow.iter().filter(is_known).map(|slow| slow.hwnd)
}

/// A part of a window.
pub(super) enum Part {
    /// One control. What there is in it is another part.
    Itself(IUIAutomationElement),
    /// A control with everything in it, and its window when it has one of its own.
    Whole(IUIAutomationElement, isize),
    List(List),
    /// A control that did not answer in time before.
    Slow(IUIAutomationElement),
}

/// What must not be asked as a whole in a window, or needs a question of its own.
#[derive(Debug, Default)]
pub(super) struct Care {
    lists: Vec<List>,
    slow: Vec<isize>,
    /// The date fields of Windows, which UI Automation does not tell as fields.
    pub dates: Vec<isize>,
}

fn window(hwnd: isize) -> HWND {
    HWND(hwnd as *mut std::ffi::c_void)
}

fn is_in(inside: isize, hwnd: isize) -> bool {
    // SAFETY: a plain call; a window that is gone is in nothing.
    inside == hwnd || unsafe { IsChild(window(hwnd), window(inside)) }.as_bool()
}

impl Care {
    pub fn about(hwnd: isize) -> Self {
        let mut slow = SLOW.lock();
        // SAFETY: a plain call.
        let is_there = |hwnd: isize| unsafe { IsWindow(window(hwnd)) }.as_bool();
        slow.retain(|slow| is_there(slow.hwnd));
        let windows = windows_inside(hwnd);
        Self {
            lists: List::all_of(hwnd, &windows),
            dates: windows
                .iter()
                .copied()
                .filter(|&w| is_date_field(w))
                .collect(),
            slow: still_slow(&slow, Instant::now())
                .filter(|&slow| is_in(slow, hwnd))
                .collect(),
        }
    }

    fn is_needed_in(&self, hwnd: isize) -> bool {
        let lists = self.lists.iter().map(|list| list.hwnd);
        lists
            .chain(self.slow.iter().copied())
            .any(|inside| is_in(inside, hwnd))
    }

    /// The parts of a window, in the order in which UI Automation would tell of them. `details`
    /// is what is told of a control that is one of them; it needs its window among it.
    ///
    /// # Safety
    /// On the thread that made `uia`.
    pub unsafe fn parts(
        &self,
        uia: &IUIAutomation,
        details: &IUIAutomationCacheRequest,
        root: &IUIAutomationElement,
        hwnd: isize,
    ) -> windows::core::Result<Vec<Part>> {
        let mut parts = Vec::new();
        self.take(uia, details, root, hwnd, &mut parts)?;
        // One that UI Automation does not tell of can be asked all the same.
        for list in &self.lists {
            let is_known = |part: &Part| matches!(part, Part::List(known) if known == list);
            if !parts.iter().any(is_known) {
                parts.push(Part::List(*list));
            }
        }
        Ok(parts)
    }

    unsafe fn take(
        &self,
        uia: &IUIAutomation,
        details: &IUIAutomationCacheRequest,
        control: &IUIAutomationElement,
        hwnd: isize,
        parts: &mut Vec<Part>,
    ) -> windows::core::Result<()> {
        if let Some(list) = self.lists.iter().find(|list| list.hwnd == hwnd) {
            parts.push(Part::List(*list));
            // Its heads are a window, and so is a field that is open in it.
            for inside in windows_inside(hwnd) {
                if is_right_inside(inside, hwnd) {
                    let control = uia.ElementFromHandle(window(inside))?;
                    self.take(uia, details, &control, inside, parts)?;
                }
            }
            return Ok(());
        }
        if !self.is_needed_in(hwnd) {
            parts.push(Part::Whole(control.clone(), hwnd));
            return Ok(());
        }
        if GetWindow(window(hwnd), GW_CHILD).is_err() {
            parts.push(Part::Slow(control.clone()));
            return Ok(());
        }
        let all =
            control.FindAllBuildCache(TreeScope_Children, &uia.ControlViewCondition()?, details)?;
        for n in 0..all.Length()? {
            let child = all.GetElement(n)?;
            let own = child.CachedNativeWindowHandle().map_or(0, |h| h.0 as isize);
            if own == 0 {
                parts.push(Part::Whole(child, 0));
            } else if is_all_there_is(own) {
                parts.push(Part::Itself(child));
            } else if self.is_needed_in(own) {
                parts.push(Part::Itself(child.clone()));
                self.take(uia, details, &child, own, parts)?;
            } else {
                parts.push(Part::Whole(child, own));
            }
        }
        Ok(())
    }
}

fn is_date_field(hwnd: isize) -> bool {
    // SAFETY: a window that is gone has no class.
    let class = unsafe { read_window_class(window(hwnd)) };
    class.to_ascii_lowercase().contains("sysdatetimepick32")
}

/// Whether a window is a control with nothing in it, so that there is no need to ask.
fn is_all_there_is(hwnd: isize) -> bool {
    // SAFETY: plain calls; a window that is gone has no class.
    let (has_windows, class, style) = unsafe {
        (
            GetWindow(window(hwnd), GW_CHILD).is_ok(),
            read_window_class(window(hwnd)).to_ascii_lowercase(),
            GetWindowLongW(window(hwnd), GWL_STYLE),
        )
    };
    let is = |name: &str| class.split('.').any(|part| part == name);
    let has_scroll_bars = style as u32 & (WS_VSCROLL.0 | WS_HSCROLL.0) != 0;
    let has_an_arrow = [BS_SPLITBUTTON, BS_DEFSPLITBUTTON].contains(&(style & BS_TYPEMASK));
    // A text of Windows Forms can have links in it.
    !has_windows
        && (class == "static"
            || (is("button") && !has_an_arrow)
            || (is("edit") && !has_scroll_bars))
}

/// Everything in a window that fits `question`, but nothing of the rows of its lists: whoever
/// needs those asks `lists`. An error when a part of the window does not answer.
///
/// # Safety
/// On the thread that made `uia`.
pub(super) unsafe fn find_all(
    uia: &IUIAutomation,
    hwnd: isize,
    question: &IUIAutomationCondition,
    details: &IUIAutomationCacheRequest,
) -> windows::core::Result<Vec<IUIAutomationElement>> {
    let root = uia.ElementFromHandle(window(hwnd))?;
    let windows = uia.CreateCacheRequest()?;
    windows.AddProperty(UIA_NativeWindowHandlePropertyId)?;
    let mut found = Vec::new();
    for part in Care::about(hwnd).parts(uia, &windows, &root, hwnd)? {
        let (control, scope) = match part {
            Part::Itself(control) => (control, TreeScope_Element),
            Part::Whole(control, _) => (control, TreeScope_Subtree),
            Part::List(_) => continue,
            Part::Slow(_) => return Err(windows::core::HRESULT(UIA_E_TIMEOUT as i32).into()),
        };
        let all = control.FindAllBuildCache(scope, question, details)?;
        for n in 0..all.Length()? {
            found.push(all.GetElement(n)?);
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list that needs half a minute for every question was asked again each minute.
    #[test]
    fn a_window_that_is_slow_again_is_left_alone_for_longer() {
        let (start, minute) = (Instant::now(), Duration::from_secs(60));
        let mut slow = Vec::new();
        let is_slow = |slow: &[Slow], at: Duration| still_slow(slow, start + at).any(|h| h == 7);
        remember_in(&mut slow, 7, start);
        // The second thread that has asked it does not make it worse.
        remember_in(&mut slow, 7, start + minute / 2);
        remember_in(&mut slow, 0, start);
        assert_eq!(slow.len(), 1);
        assert!(is_slow(&slow, minute / 2) && !is_slow(&slow, minute));
        remember_in(&mut slow, 7, start + minute);
        assert!(is_slow(&slow, minute * 5 / 2) && !is_slow(&slow, minute * 3));
        for n in 3..20 {
            remember_in(&mut slow, 7, start + minute * 60 * n);
        }
        assert!(!is_slow(&slow, minute * 60 * 20));
    }
}
