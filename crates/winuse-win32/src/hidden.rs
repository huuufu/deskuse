//! The windows that a picture of the screen must not show: password managers, and DeskUse's
//! own console and dialogs.
//!
//! Such a window is blacked out where it can be seen. Where another window lies over it for
//! certain there is nothing to hide. Before, a password manager that was open somewhere in the
//! background left a black hole in the middle of every screenshot, over the very program the
//! AI was working with.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use winuse_common::{Rect, WindowInfo};
use winuse_security::PolicyEngine;

use crate::dpi::{foreground_window, get_window_info, hides_what_is_behind, list_shown_windows};
use crate::settle::came_to_rest_within;

/// A window that opens slides or fades in for less than this, although its rectangle says that
/// it is there already. It hides nothing before.
const SLIDES_IN: Duration = Duration::from_millis(300);
/// Windows have round corners and a shadow, so what is this close to their edge may be seen.
const EDGE: i32 = 14;

/// Collects the sensitive windows around a capture.
///
/// The pixels of a capture and the list of windows cannot be read at the same instant. With one
/// reading after the capture, a sensitive window that moved, was resized or was closed in
/// between was masked at its new place or not at all, while the picture showed it at the old
/// one. So the list is read before the capture and again after it, and everything that any
/// reading has seen is masked: a window that moved is covered at both places. Masking a place
/// where the window no longer is costs a black box; not masking costs the content.
pub(crate) struct Hidden<'a> {
    policy: &'a PolicyEngine,
    windows: HashSet<isize>,
    places: Vec<Rect>,
}

impl<'a> Hidden<'a> {
    /// Call this before the pixels are taken.
    pub fn before(policy: &'a PolicyEngine) -> Self {
        let mut hidden = Self {
            policy,
            windows: HashSet::new(),
            places: Vec::new(),
        };
        if hidden.look() {
            // Something is behind a window that has only just come. A moment later it is
            // known whether that hides it.
            std::thread::sleep(SLIDES_IN);
            hidden.places.clear();
            hidden.look();
        }
        hidden
    }

    /// For a picture of a window itself instead of the screen: of all that must not be seen,
    /// only what floats above that window could be in it.
    pub fn above(policy: &'a PolicyEngine, popups: &[(isize, Rect)]) -> Self {
        let sensitive = |hwnd: &isize| {
            get_window_info(*hwnd).is_none_or(|window| policy.is_sensitive_window(&window))
        };
        Self {
            policy,
            windows: popups.iter().map(|(h, _)| *h).filter(sensitive).collect(),
            places: Vec::new(),
        }
    }

    /// Read the list again: after the pixels were taken, and after anything that takes time.
    pub fn look_again(&mut self) {
        self.look();
    }

    /// A window that the caller works with and that the list may not contain.
    pub fn check(&mut self, window: &WindowInfo) {
        if self.policy.is_sensitive_window(window) {
            self.add(window.hwnd, [window.rect]);
        }
    }

    /// The handles of all of them: their controls are left out.
    pub fn windows(&self) -> &HashSet<isize> {
        &self.windows
    }

    /// The places inside of `capture_rect` (screen coordinates) that have to be blacked out.
    pub fn places(&self, capture_rect: Rect) -> Vec<Rect> {
        self.places
            .iter()
            .filter(|place| place.intersects(&capture_rect))
            .copied()
            .collect()
    }

    fn add(&mut self, hwnd: isize, places: impl IntoIterator<Item = Rect>) {
        self.windows.insert(hwnd);
        for place in places {
            if !self.places.contains(&place) {
                self.places.push(place);
            }
        }
    }

    /// One reading. True when a place is masked only because the window over it is new.
    fn look(&mut self) -> bool {
        let shown = list_shown_windows();
        let sensitive: Vec<usize> = shown
            .iter()
            .enumerate()
            .filter(|(_, w)| {
                if w.listed {
                    self.policy.is_sensitive_window(&w.info)
                } else {
                    // Menus, tool windows and windows without a title: those of a password
                    // manager are hidden too, but not our own pointer and frame.
                    self.policy.is_blocked_process(&w.info.process_name)
                }
            })
            .map(|(n, _)| n)
            .collect();
        let Some(last) = sensitive.last() else {
            return false;
        };
        let opaque: Vec<(usize, isize, Rect)> = shown[..*last]
            .iter()
            .enumerate()
            .filter(|(n, w)| w.listed && !sensitive.contains(n))
            .filter(|(_, w)| hides_what_is_behind(&w.info))
            .map(|(n, w)| (n, w.info.hwnd, w.info.rect))
            .collect();
        let places: Vec<(isize, Rect)> = opaque.iter().map(|(_, h, r)| (*h, *r)).collect();
        let settled = STEADY.lock().are_settled(
            foreground_window(),
            &places,
            Instant::now(),
            came_to_rest_within(SLIDES_IN),
        );
        let mut only_new = false;
        for n in sensitive {
            let (hwnd, rect) = (shown[n].info.hwnd, shown[n].info.rect);
            let in_front = |only_settled: bool| -> Vec<Rect> {
                opaque
                    .iter()
                    .zip(&settled)
                    .filter(|((at, ..), settled)| *at < n && (**settled || !only_settled))
                    .map(|((over, _, r), _)| inside_of_the_edge(*r, shown[*over].info.is_maximized))
                    .collect()
            };
            let visible = uncovered(rect, &in_front(true));
            only_new |= visible != uncovered(rect, &in_front(false));
            self.add(hwnd, visible);
        }
        only_new
    }
}

/// What a window hides for certain. The corners of a maximized one are square.
fn inside_of_the_edge(rect: Rect, maximized: bool) -> Rect {
    let edge = if maximized { 0 } else { EDGE };
    Rect::new(
        rect.left + edge,
        rect.top + edge,
        rect.right - edge,
        rect.bottom - edge,
    )
}

/// What of `rect` is not under any of `covers`.
fn uncovered(rect: Rect, covers: &[Rect]) -> Vec<Rect> {
    let mut left = vec![rect];
    for cover in covers.iter().filter(|c| c.is_valid()) {
        left = left
            .into_iter()
            .flat_map(|part| {
                let Some(common) = part.intersection(*cover) else {
                    return vec![part];
                };
                [
                    Rect::new(part.left, part.top, part.right, common.top),
                    Rect::new(part.left, common.bottom, part.right, part.bottom),
                    Rect::new(part.left, common.top, common.left, common.bottom),
                    Rect::new(common.right, common.top, part.right, common.bottom),
                ]
                .into_iter()
                .filter(Rect::is_valid)
                .collect()
            })
            .collect();
    }
    left
}

/// Whether nobody can see anything of a window, and its program knows: browsers, and programs
/// that are built on them, stop to draw then. They still carry out what they get, but their
/// picture is an old one until a part of the window can be seen.
pub fn has_stopped_drawing(hwnd: isize) -> bool {
    let shown = list_shown_windows();
    let Some(at) = shown.iter().position(|w| w.info.hwnd == hwnd) else {
        return false;
    };
    let window = &shown[at].info;
    let is_browser = window.class_name.starts_with("Chrome_WidgetWin")
        || window.class_name == "MozillaWindowClass";
    let covers: Vec<Rect> = shown[..at]
        .iter()
        .filter(|w| w.listed && hides_what_is_behind(&w.info))
        .map(|w| w.info.rect)
        .collect();
    is_browser && uncovered(window.rect, &covers).is_empty()
}

/// Since when the windows that hide something have been where they are.
struct Steady {
    front: isize,
    since: Vec<(isize, Rect, Instant)>,
}

static STEADY: Mutex<Steady> = Mutex::new(Steady {
    front: 0,
    since: Vec::new(),
});

impl Steady {
    /// Which of these windows have been in their place long enough to have opened completely.
    /// With `at_rest` all of them: nothing on the screen moves any more.
    fn are_settled(
        &mut self,
        front: isize,
        windows: &[(isize, Rect)],
        now: Instant,
        at_rest: bool,
    ) -> Vec<bool> {
        // The window that came to the front since the last reading may have been minimized.
        let came_to_front = (front != self.front).then_some(front);
        let before = std::mem::take(&mut self.since);
        self.front = front;
        self.since = windows
            .iter()
            .map(|&(hwnd, rect)| {
                let known = before
                    .iter()
                    .find(|(h, r, _)| (*h, *r) == (hwnd, rect) && came_to_front != Some(hwnd));
                (hwnd, rect, known.map_or(now, |(_, _, since)| *since))
            })
            .collect();
        self.since
            .iter()
            .map(|(_, _, since)| at_rest || now.duration_since(*since) >= SLIDES_IN)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collected(readings: &[(isize, Rect)]) -> (HashSet<isize>, Vec<Rect>) {
        let policy = PolicyEngine::from_default();
        let mut hidden = Hidden {
            policy: &policy,
            windows: HashSet::new(),
            places: Vec::new(),
        };
        for (hwnd, rect) in readings {
            hidden.add(*hwnd, [*rect]);
        }
        let places = hidden.places(Rect::new(0, 0, 1920, 1080));
        (hidden.windows, places)
    }

    /// Security review S-15: the window list was read once, after the pixels. A sensitive
    /// window that moved or closed between the capture and that reading was masked in the
    /// wrong place or not at all. Every reading (before and after the capture) is masked.
    #[test]
    fn a_sensitive_window_is_masked_wherever_it_was_before_and_after_the_capture() {
        let old_place = Rect::new(100, 100, 700, 500);
        let new_place = Rect::new(900, 300, 1500, 700);
        let closed_after_capture = Rect::new(50, 600, 450, 900);
        let opened_after_capture = Rect::new(1200, 20, 1800, 220);
        let other_monitor = Rect::new(2000, 0, 2600, 400);
        let (windows, places) = collected(&[
            (11, old_place),
            (22, closed_after_capture),
            (44, other_monitor),
            (11, new_place),
            (33, opened_after_capture),
            (44, other_monitor),
        ]);
        for place in [
            old_place,
            new_place,
            closed_after_capture,
            opened_after_capture,
        ] {
            assert!(places.contains(&place), "{place:?} must be masked");
        }
        assert_eq!(places.len(), 4, "what lies outside of the capture is not");
        // Controls of every window seen in any reading are dropped, also off-capture ones.
        assert_eq!(windows, HashSet::from([11, 22, 33, 44]));
        let (windows, places) = collected(&[]);
        assert!(windows.is_empty() && places.is_empty());
    }

    #[test]
    fn only_what_shows_of_a_window_is_left() {
        let window = Rect::new(400, 100, 1400, 900);
        assert_eq!(uncovered(window, &[]), [window]);
        assert_eq!(uncovered(window, &[Rect::new(0, 0, 1920, 1032)]), []);
        assert_eq!(uncovered(window, &[Rect::new(0, 0, 300, 1032)]), [window]);
        // Half of it, and a hole in the middle.
        assert_eq!(
            uncovered(window, &[Rect::new(0, 0, 900, 1032)]),
            [Rect::new(900, 100, 1400, 900)]
        );
        let around = uncovered(window, &[Rect::new(600, 300, 800, 500)]);
        assert_eq!(
            around,
            [
                Rect::new(400, 100, 1400, 300),
                Rect::new(400, 500, 1400, 900),
                Rect::new(400, 300, 600, 500),
                Rect::new(800, 300, 1400, 500),
            ]
        );
        // Two windows that cover it only together.
        let two = [Rect::new(0, 0, 900, 1032), Rect::new(850, 0, 1920, 1032)];
        assert_eq!(uncovered(window, &two), []);
        // Something as small as its own edge covers nothing.
        assert!(!inside_of_the_edge(Rect::new(0, 0, 20, 20), false).is_valid());
        assert_eq!(
            uncovered(window, &[Rect::new(610, 310, 600, 300)]),
            [window]
        );
    }

    /// A window that is being restored has its final rectangle at once, but for a moment what
    /// is behind it can still be seen.
    #[test]
    fn a_window_that_has_just_come_hides_nothing_yet() {
        let place = Rect::new(0, 0, 1920, 1032);
        let mut steady = Steady {
            front: 0,
            since: Vec::new(),
        };
        let start = Instant::now();
        let after = |ms: u64| start + Duration::from_millis(ms);
        let look = |steady: &mut Steady, front: isize, now: Instant, rest: bool| {
            steady.are_settled(front, &[(7, place), (8, place)], now, rest)
        };
        assert_eq!(look(&mut steady, 7, start, false), [false, false]);
        assert_eq!(look(&mut steady, 7, after(100), false), [false, false]);
        assert_eq!(look(&mut steady, 7, after(300), false), [true, true]);
        // Another one comes to the front: that one may have been minimized before.
        assert_eq!(look(&mut steady, 8, after(5_000), false), [true, false]);
        assert_eq!(look(&mut steady, 8, after(5_300), false), [true, true]);
        // Moved: it starts again. Nothing moves on the screen: there is nothing to wait for.
        let moved = [(7, Rect::new(10, 0, 1920, 1032))];
        assert_eq!(steady.are_settled(8, &moved, after(9_000), false), [false]);
        assert_eq!(steady.are_settled(8, &moved, after(9_001), true), [true]);
    }
}
