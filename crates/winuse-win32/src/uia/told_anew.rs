//! Where a control of a page is now, and not where it was a moment ago.
//!
//! A browser tells the places of its controls no more than twice a second. While something slides
//! or grows by an animation it tells none at all: an open menu is where it began to open until
//! the next time comes. Whoever clicks an entry there hits the one that has slid to this place,
//! and the browser itself does not notice when it is asked what is at a point.
//!
//! It can be asked to tell all places at once. While something still slides that does harm: the
//! browser tells where it is by then, takes that for told, and can stay with it for seconds.

use std::cell::Cell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{
    IUIAutomation, IUIAutomationElement, IUIAutomationScrollItemPattern, SetWinEventHook,
    UIA_ScrollItemPatternId, UnhookWinEvent, HWINEVENTHOOK,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, MSG, PM_REMOVE, WINEVENT_OUTOFCONTEXT,
};
use winuse_common::Rect;

use super::fields::ask_for;
use super::{find_control, pattern, ControlAt};
use crate::dpi::{get_root_window_hwnd, pid_of};
use crate::page::place_of_page;

/// The answer mostly comes within 5 ms, and on a PC that is busy it was never more than 40.
const ANSWERS_WITHIN: Duration = Duration::from_millis(60);
const BETWEEN_LOOKS: Duration = Duration::from_millis(2);
/// To find a control in a large page takes longer than that.
const TAKES: Duration = Duration::from_millis(600);

/// Let the browser tell all places of the page in window `hwnd` at once. It does that when it was
/// asked to bring something into view, also when nothing has to move for that. `seen` is something
/// that can be seen. False when it cannot be asked: what is cut off by the edge of the page would
/// move the page.
pub(super) unsafe fn tell_places(hwnd: isize, seen: &IUIAutomationElement) -> bool {
    let (page, place) = (place_of_page(hwnd), place_of(seen));
    let is_whole = page
        .zip(place)
        .is_some_and(|(page, place)| page.intersection(place) == Some(place));
    let shows = || pattern::<IUIAutomationScrollItemPattern>(seen, UIA_ScrollItemPatternId);
    is_whole && shows().is_some_and(|shows| shows.ScrollIntoView().is_ok())
}

/// What a browser says about a control when it is asked for it once more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToldAnew {
    /// Its name, and the place where it is now.
    There(String, Rect),
    /// It is not where it was found.
    NotThere,
    /// The page is in the middle of something, and the browser can only tell what was before.
    Busy,
}

/// Ask for the name and the place of a control of a page as they are now.
pub fn uia_told_anew(control: ControlAt) -> ToldAnew {
    let answer = ask_for(TAKES, move |uia, questions| unsafe {
        questions.limit(TAKES);
        // SAFETY: this runs on the thread that made `uia`.
        let Ok(el) = find_control(uia, control) else {
            return ToldAnew::NotThere;
        };
        let answers = Answers::of(control.hwnd);
        // What slides in can begin at the edge of the page. All places are told at once, so the
        // one beside it will do.
        let is_asked = tell_places(control.hwnd, &el)
            || beside(uia, &el).any(|other| tell_places(control.hwnd, &other));
        if is_asked && !answers.come_within(ANSWERS_WITHIN) {
            return ToldAnew::Busy;
        }
        match (el.CurrentName(), place_of(&el)) {
            (Ok(name), Some(place)) => ToldAnew::There(name.to_string().trim().into(), place),
            _ => ToldAnew::NotThere,
        }
    });
    answer.unwrap_or(ToldAnew::Busy)
}

/// What stands beside a control and can be seen.
unsafe fn beside<'a>(
    uia: &IUIAutomation,
    el: &'a IUIAutomationElement,
) -> impl Iterator<Item = IUIAutomationElement> + 'a {
    const EACH_WAY: usize = 4;
    let walker = uia.ControlViewWalker().ok();
    let ways = walker.into_iter().flat_map(move |walker| {
        [false, true].map(|back| {
            let walker = walker.clone();
            let step = move |from: &IUIAutomationElement| match back {
                true => walker.GetPreviousSiblingElement(from).ok(),
                false => walker.GetNextSiblingElement(from).ok(),
            };
            std::iter::successors(step(el), move |last| step(last)).take(EACH_WAY)
        })
    });
    let can_be_seen =
        |el: &IUIAutomationElement| el.CurrentIsOffscreen().is_ok_and(|it| !it.as_bool());
    ways.flatten().filter(can_be_seen)
}

thread_local! {
    /// The window whose page has carried out last what it was asked for.
    static ANSWERED: Cell<isize> = const { Cell::new(0) };
}

/// Hears when a page has brought something into view. It says so also when nothing had to move, and
/// after it has told all places. As long as its own thread is busy it says nothing.
struct Answers {
    page: isize,
    hook: HWINEVENTHOOK,
}

impl Answers {
    /// Call this before the page is asked, on the same thread.
    unsafe fn of(page: isize) -> Self {
        /// "The visible data has changed", of the document (IAccessible2).
        const HAS_SHOWN: u32 = 0x122;
        ANSWERED.set(0);
        Self {
            page: get_root_window_hwnd(page),
            hook: SetWinEventHook(
                HAS_SHOWN,
                HAS_SHOWN,
                None,
                Some(note_answer),
                pid_of(page),
                0,
                WINEVENT_OUTOFCONTEXT,
            ),
        }
    }

    /// Whether the answer comes in this time. Where nobody can hear it, it is taken for given then.
    unsafe fn come_within(&self, limit: Duration) -> bool {
        let asked = Instant::now();
        while asked.elapsed() < limit {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            let answered = ANSWERED.get();
            if answered != 0 && get_root_window_hwnd(answered) == self.page {
                return true;
            }
            std::thread::sleep(BETWEEN_LOOKS);
        }
        self.hook.is_invalid()
    }
}

impl Drop for Answers {
    fn drop(&mut self) {
        // SAFETY: on the thread that has set it. One that was not set is refused.
        let _ = unsafe { UnhookWinEvent(self.hook) };
    }
}

unsafe extern "system" fn note_answer(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    ANSWERED.set(window.0 as isize);
}

unsafe fn place_of(el: &IUIAutomationElement) -> Option<Rect> {
    let at = el.CurrentBoundingRectangle().ok()?;
    Some(Rect::new(at.left, at.top, at.right, at.bottom))
}
