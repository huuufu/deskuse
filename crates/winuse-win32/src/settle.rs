//! Waits until the screen has come to rest after an action.
//!
//! The picture that answers an action should show its result. A fixed wait is too long for a
//! button that only changes its colour and too short for a menu that slides open. So the
//! changes on the screen are watched: wait for the first one, then for a moment without any.
//!
//! Three things keep that from waiting for nothing:
//! * a blinking text cursor is not a change;
//! * a program that is still working (its window does not answer, or the pointer says so) gets
//!   more time, also when nothing has changed yet;
//! * something that never comes to rest, a video or a progress ring, is recognised, and the
//!   place where it plays is left out of account for the next actions.

use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorInfo, LoadCursorW, CURSORINFO, IDC_APPSTARTING, IDC_WAIT,
};
use winuse_common::Rect;

use crate::dpi::is_window_answering;
use crate::duplication::{forget_changes, next_change, Change};

/// Without any change by then, the action had no visible effect.
const FIRST_CHANGE_MS: f64 = 140.0;
/// Without a change for this long, the screen is at rest.
const QUIET_MS: f64 = 80.0;
/// After a click that has only changed a small part of the screen so far: that is often just
/// the button lighting up, and what it opens is still to come.
const QUIET_AFTER_LITTLE_MS: f64 = 160.0;
/// "Small" is less than one part in this many.
const LITTLE: i64 = 50;
/// A program that is still working is waited for this long.
const BUSY_LIMIT_MS: f64 = 1_500.0;
/// The longest wait while the screen keeps changing.
const LIMIT_MS: f64 = 900.0;
/// Changes that fill the same place for this long are an animation.
const ANIMATION_MS: f64 = 420.0;
/// The place of an animation is remembered this long.
const REMEMBER: Duration = Duration::from_secs(20);
/// Narrower changes are a text cursor.
const CARET_WIDTH: i32 = 4;
const CARET_HEIGHT: i32 = 80;

/// How the wait ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settled {
    /// The part of the screen that looks different after the action, `None` when nothing does.
    pub changed: Option<Rect>,
    /// The screen came to rest. False when it was still changing at the end of the wait.
    pub at_rest: bool,
    pub waited: Duration,
}

/// What the wait is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Patience {
    /// A picture of what a click or a shortcut has opened.
    AfterClick,
    /// A picture of the result of typing, scrolling or dragging, which may well be small.
    AfterInput,
    /// Only the next step of a batch, which has to find what the last one opened.
    BetweenSteps,
}

impl Patience {
    fn factor(self) -> f64 {
        match self {
            Self::AfterClick | Self::AfterInput => 1.0,
            Self::BetweenSteps => 0.5,
        }
    }
}

/// Watches the changes and decides. Times are milliseconds since the action.
#[derive(Debug)]
struct Judge {
    patience: Patience,
    /// Changes with less area than this are "little".
    little: i64,
    /// Where something plays all the time.
    animated: Option<Rect>,
    changed: Option<Rect>,
    last: Option<f64>,
    /// The latest stretch of changes that all lie in about the same place.
    stretch: Option<(f64, Rect)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Verdict {
    /// Look again, at the latest after this many milliseconds.
    Wait(f64),
    AtRest,
    StillMoving,
}

impl Judge {
    fn new(region: Rect, patience: Patience, animated: Option<Rect>) -> Self {
        Self {
            patience,
            little: region.area() / LITTLE,
            animated,
            changed: None,
            last: None,
            stretch: None,
        }
    }

    fn change(&mut self, now: f64, place: Rect) {
        let known = self.animated.is_some_and(|a| contains(a, place));
        if is_caret(place) || known {
            return;
        }
        self.changed = Some(self.changed.map_or(place, |c| c.union(place)));
        self.stretch = match self.stretch {
            Some((since, at))
                if self.last.is_some_and(|l| now - l < 150.0) && similar(at, place) =>
            {
                Some((since, at.union(place)))
            }
            _ => Some((now, place)),
        };
        self.last = Some(now);
    }

    fn verdict(&self, now: f64, busy: impl FnOnce() -> bool) -> Verdict {
        let little = self.changed.is_some_and(|c| c.area() < self.little)
            && self.patience != Patience::AfterInput;
        let factor = self.patience.factor();
        let quiet_at = match self.last {
            Some(last) if little => last + QUIET_AFTER_LITTLE_MS * factor,
            Some(last) => last + QUIET_MS * factor,
            None => FIRST_CHANGE_MS * factor,
        };
        if now >= quiet_at {
            return if now < BUSY_LIMIT_MS && busy() {
                Verdict::Wait(20.0)
            } else {
                Verdict::AtRest
            };
        }
        if now >= LIMIT_MS || self.animation(now).is_some() {
            return Verdict::StillMoving;
        }
        Verdict::Wait((quiet_at - now).max(1.0))
    }

    /// The place of something that has been playing for a while.
    fn animation(&self, now: f64) -> Option<Rect> {
        self.stretch
            .filter(|(since, _)| now - since >= ANIMATION_MS)
            .map(|(_, place)| place)
    }
}

fn contains(outer: Rect, inner: Rect) -> bool {
    inner.left >= outer.left
        && inner.top >= outer.top
        && inner.right <= outer.right
        && inner.bottom <= outer.bottom
}

/// Two changes in about the same place: more than half of the smaller one is shared, and
/// neither is much larger. A window that opens grows; a video stays.
fn similar(a: Rect, b: Rect) -> bool {
    let shared = a.intersection(b).map_or(0, |r| r.area());
    let (small, large) = (a.area().min(b.area()), a.area().max(b.area()));
    shared * 2 >= small && small * 4 >= large
}

struct Animated {
    place: Rect,
    seen: Instant,
}

static ANIMATED: Mutex<Option<Animated>> = Mutex::new(None);

/// Call this right before an action: what has changed on the screen so far is not its effect.
/// False when changes cannot be watched here (yet).
pub fn watch_from_now() -> bool {
    forget_changes()
}

/// Wait until `region` has come to rest. Call [`watch_from_now`] right before the action, so
/// that only its own effect counts. `busy` tells whether the program is
/// still working, `carry_on` whether to go on at all. `None` when the changes on this screen
/// cannot be watched.
pub fn wait_until_settled(
    region: Rect,
    patience: Patience,
    busy: impl Fn() -> bool,
    carry_on: impl Fn() -> bool,
) -> Option<Settled> {
    let started = Instant::now();
    let now = || started.elapsed().as_secs_f64() * 1_000.0;
    let animated = ANIMATED
        .lock()
        .as_ref()
        .filter(|a| a.seen.elapsed() < REMEMBER)
        .map(|a| a.place);
    let mut judge = Judge::new(region, patience, animated);
    let mut wait = 1.0;
    let at_rest = loop {
        // In slices, so that a stop does not have to wait.
        let slice = Duration::from_secs_f64(f64::min(wait, 40.0) / 1_000.0);
        if let Change::At(place) = next_change(region, slice)? {
            judge.change(now(), place);
        }
        if !carry_on() {
            break false;
        }
        match judge.verdict(now(), &busy) {
            Verdict::Wait(ms) => wait = ms,
            Verdict::AtRest => break true,
            Verdict::StillMoving => break false,
        }
    };
    if let Some(place) = judge.animation(now()) {
        *ANIMATED.lock() = Some(Animated {
            place,
            seen: Instant::now(),
        });
    }
    Some(Settled {
        changed: judge.changed,
        at_rest,
        waited: started.elapsed(),
    })
}

/// Wait at most `limit` for something in `region` to look different. What has changed since
/// [`watch_from_now`] or the last wait counts, so nothing is missed in between. A text cursor
/// does not count. `None` when the changes on this screen cannot be watched.
pub fn wait_for_change(region: Rect, limit: Duration, carry_on: impl Fn() -> bool) -> Option<bool> {
    let until = Instant::now() + limit;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match next_change(region, left.min(Duration::from_millis(40)))? {
            Change::At(place) if !is_caret(place) => return Some(true),
            _ if left.is_zero() || !carry_on() => return Some(false),
            _ => {}
        }
    }
}

fn is_caret(place: Rect) -> bool {
    place.width() <= CARET_WIDTH && place.height() <= CARET_HEIGHT
}

/// Whether the program of window `hwnd` is still working: its window does not answer, or the
/// mouse pointer has the shape that says so.
pub fn is_window_busy(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    let mut info = CURSORINFO {
        cbSize: std::mem::size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: fills in the structure; the two shapes are shared and never freed.
    let waiting = unsafe {
        GetCursorInfo(&mut info).is_ok()
            && [IDC_WAIT, IDC_APPSTARTING]
                .into_iter()
                .filter_map(|shape| LoadCursorW(None, shape).ok())
                .any(|shape| shape == info.hCursor)
    };
    waiting || !is_window_answering(hwnd, Duration::from_millis(12))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect::new(x, y, x + w, y + h)
    }

    /// Play changes (time, place) against a judge that looks when it said it would. Returns
    /// when it decided, and how.
    fn play(judge: &mut Judge, changes: &[(f64, Rect)], busy_until: f64) -> (f64, Verdict) {
        let mut now = 0.0;
        let mut next = changes.iter().peekable();
        loop {
            match judge.verdict(now, || now < busy_until) {
                Verdict::Wait(ms) => {
                    let until = now + ms;
                    match next.peek() {
                        Some((when, place)) if *when <= until => {
                            now = when.max(now);
                            judge.change(now, *place);
                            next.next();
                        }
                        _ => now = until,
                    }
                }
                verdict => return (now, verdict),
            }
            assert!(now < 10_000.0, "never decides");
        }
    }

    const SCREEN: Rect = Rect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    fn judge() -> Judge {
        Judge::new(SCREEN, Patience::AfterClick, None)
    }

    #[test]
    fn a_click_without_effect_is_not_waited_for_long() {
        assert_eq!(play(&mut judge(), &[], 0.0), (140.0, Verdict::AtRest));
        // The blinking text cursor is no effect either.
        let caret = [(60.0, at(300, 200, 1, 20)), (90.0, at(300, 200, 2, 24))];
        let mut j = judge();
        assert_eq!(play(&mut j, &caret, 0.0), (140.0, Verdict::AtRest));
        assert_eq!(j.changed, None);
    }

    #[test]
    fn the_picture_waits_for_the_end_of_a_menu_that_slides_open() {
        let slide: Vec<_> = (0..10)
            .map(|n| (30.0 + f64::from(n) * 16.0, at(100, 50, 200, 40 + n * 30)))
            .collect();
        // 200 x 310 pixels are more than "little" on this screen.
        let mut j = judge();
        let (when, verdict) = play(&mut j, &slide, 0.0);
        assert_eq!(verdict, Verdict::AtRest);
        assert!((250.0..260.0).contains(&when), "174 + 80: {when}");
        assert_eq!(j.changed, Some(at(100, 50, 200, 310)));
    }

    #[test]
    fn a_program_that_is_still_loading_gets_more_time() {
        // The button lights up, then nothing for 400 ms, then the window opens.
        let changes = [(20.0, at(10, 10, 80, 24)), (430.0, at(200, 100, 900, 600))];
        let mut j = judge();
        let (when, verdict) = play(&mut j, &changes, 425.0);
        assert_eq!((when, verdict), (510.0, Verdict::AtRest));
        assert_eq!(j.changed, Some(Rect::new(10, 10, 1100, 700)));
        // Without a sign of work the answer comes some time after the button.
        assert_eq!(play(&mut judge(), &changes, 0.0).0, 180.0);
        // Sooner after typing, where a small change is all there is to see.
        let mut j = Judge::new(SCREEN, Patience::AfterInput, None);
        assert_eq!(play(&mut j, &changes, 0.0).0, 100.0);
        // A program that hangs is not waited for for ever.
        let (when, verdict) = play(&mut judge(), &[], f64::MAX);
        assert!((1_500.0..1_530.0).contains(&when), "{when}");
        assert_eq!(verdict, Verdict::AtRest);
    }

    #[test]
    fn a_video_is_recognised_and_then_ignored() {
        let video = at(400, 200, 960, 540);
        let frames: Vec<_> = (0..80).map(|n| (f64::from(n) * 33.0, video)).collect();
        let mut j = judge();
        let (when, verdict) = play(&mut j, &frames, 0.0);
        assert_eq!(verdict, Verdict::StillMoving);
        assert!((420.0..460.0).contains(&when), "{when}");
        assert_eq!(j.animation(when), Some(video));

        // The next action knows the place: only what happens next to it counts.
        let mut j = Judge::new(SCREEN, Patience::AfterInput, Some(video));
        let mut both = frames.clone();
        both.push((50.0, at(10, 10, 60, 30)));
        both.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(play(&mut j, &both, 0.0), (130.0, Verdict::AtRest));
        assert_eq!(j.changed, Some(at(10, 10, 60, 30)));
    }

    #[test]
    fn a_page_that_keeps_building_itself_ends_at_the_limit() {
        // Large changes in ever different places are no animation, but there is an end.
        let page: Vec<_> = (0..60)
            .map(|n| (f64::from(n) * 40.0, at(0, (n % 6) * 180, 1900, 60)))
            .collect();
        let (when, verdict) = play(&mut judge(), &page, 0.0);
        assert_eq!(verdict, Verdict::StillMoving);
        assert!((900.0..945.0).contains(&when), "{when}");
    }

    #[test]
    fn between_two_steps_a_short_look_is_enough() {
        let mut j = Judge::new(SCREEN, Patience::BetweenSteps, None);
        assert_eq!(play(&mut j, &[], 0.0), (70.0, Verdict::AtRest));
        let mut j = Judge::new(SCREEN, Patience::BetweenSteps, None);
        let opened = [(30.0, at(0, 0, 200, 300))];
        assert_eq!(play(&mut j, &opened, 0.0), (70.0, Verdict::AtRest));
    }
}
