//! Waits until the screen has come to rest after an action.
//!
//! The picture that answers an action should show its result. A fixed wait is too long for a
//! button that only changes its colour and too short for a menu that slides open. So the
//! changes on the screen are watched: wait for the first one, then for a moment without any.
//!
//! Four things keep that from waiting for nothing:
//! * only the program that is worked with counts, and what it brings to the front: a progress
//!   sign that turns in another window has nothing to do with the action;
//! * a blinking text cursor is not a change;
//! * a program that is still working (its window does not answer, the pointer says so, or a
//!   dialog is about to open) gets more time, also when nothing has changed yet;
//! * something that never comes to rest, a video or a progress ring, is recognised, and the
//!   place where it plays is left out of account for the next actions.

use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorInfo, GetWindowLongW, GetWindowThreadProcessId, LoadCursorW, CURSORINFO, GWL_EXSTYLE,
    IDC_APPSTARTING, IDC_WAIT, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};
use winuse_common::Rect;

use crate::dpi::{
    foreground_window, get_root_window_hwnd, is_window_answering, main_window_of, pid_of,
    top_level_window_at, top_level_windows, TopLevel,
};
use crate::duplication::{forget_changes, next_change, Change, Connection};

/// Without any change by then, the action had no visible effect.
const FIRST_CHANGE_MS: f64 = 140.0;
/// Without a change for this long, the screen is at rest.
const QUIET_MS: f64 = 80.0;
/// After a click that has only changed a small part of the screen so far: that is often just
/// the button lighting up, and what it opens is still to come.
const QUIET_AFTER_LITTLE_MS: f64 = 160.0;
/// "Small" is less than one part in this many.
const LITTLE: i64 = 50;
/// After this long without a change it is worth making the picture that is wanted in the end:
/// it is done by the time the wait is over. Before the first change a program gets longer.
const CALM_MS: f64 = 25.0;
const CALM_AT_FIRST_MS: f64 = 70.0;
/// So often in one wait. Something that begins and stops all the time is not worth more.
const CALM_AT_MOST: u32 = 3;
/// While the picture is made, whoever makes it gets at the screen this often.
const SHARE_MS: f64 = 5.0;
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
    /// Nothing has changed since `calm` was called: what was seen then is how it is.
    pub as_it_was: bool,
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
pub(crate) struct Judge {
    patience: Patience,
    /// Changes with less area than this are "little".
    little: i64,
    /// Where something plays all the time.
    animated: Option<Rect>,
    changed: Option<Rect>,
    last: Option<f64>,
    /// The latest stretch of changes that all lie in about the same place.
    stretch: Option<(f64, Rect)>,
    /// When the program was seen working last.
    worked: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Verdict {
    /// Look again, at the latest after this many milliseconds.
    Wait(f64),
    AtRest,
    StillMoving,
}

impl Judge {
    pub fn new(region: Rect, patience: Patience, animated: Option<Rect>) -> Self {
        Self {
            patience,
            little: region.area() / LITTLE,
            animated,
            changed: None,
            last: None,
            stretch: None,
            worked: None,
        }
    }

    /// What looks different so far.
    pub fn changed(&self) -> Option<Rect> {
        self.changed
    }

    pub fn change(&mut self, now: f64, place: Rect) {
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

    pub fn verdict(&mut self, now: f64, busy: impl FnOnce() -> bool) -> Verdict {
        let little = self.changed.is_some_and(|c| c.area() < self.little)
            && self.patience != Patience::AfterInput;
        let factor = self.patience.factor();
        let quiet_at = match self.last {
            Some(last) if little => last + QUIET_AFTER_LITTLE_MS * factor,
            Some(last) => last + QUIET_MS * factor,
            None => FIRST_CHANGE_MS * factor,
        };
        if now >= quiet_at {
            if now < BUSY_LIMIT_MS && busy() {
                self.worked = Some(now);
                return Verdict::Wait(20.0);
            }
            // What a program has worked for is there a moment later: the dialog has a window
            // before it is drawn.
            let shows = self.worked.map_or(now, |worked| worked + QUIET_MS * factor);
            return match now < shows.min(BUSY_LIMIT_MS) {
                true => Verdict::Wait((shows - now).max(1.0)),
                false => Verdict::AtRest,
            };
        }
        if now >= LIMIT_MS || self.animation(now).is_some() {
            return Verdict::StillMoving;
        }
        Verdict::Wait((quiet_at - now).max(1.0))
    }

    /// From when on the screen may well stay as it is.
    fn calm_at(&self) -> f64 {
        self.last.map_or(CALM_AT_FIRST_MS, |last| last + CALM_MS)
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
/// What there was at the last [`watch_from_now`]. `None` when changes could not be watched.
static BEFORE: Mutex<Option<Before>> = Mutex::new(None);
/// When the screen was last seen to be at rest.
static AT_REST: Mutex<Option<Instant>> = Mutex::new(None);

/// What there was right before an action.
#[derive(Debug, Clone)]
struct Before {
    /// Changes are only known as long as this connection lasts.
    connection: Connection,
    front: isize,
    windows: Vec<TopLevel>,
}

/// Call this right before an action: what has changed on the screen so far is not its effect.
/// False when changes cannot be watched here (yet).
pub fn watch_from_now() -> bool {
    let before = forget_changes().map(|connection| Before {
        connection,
        front: foreground_window(),
        windows: top_level_windows(),
    });
    let watched = before.is_some();
    *BEFORE.lock() = before;
    watched
}

/// Whether changes can be watched on this PC: the connection to the screen is open, or can be
/// opened. False for a while after that was refused.
pub fn changes_can_be_watched() -> bool {
    !crate::duplication::was_refused()
}

/// Whether the screen was seen to be at rest less than `time` ago.
pub(crate) fn came_to_rest_within(time: Duration) -> bool {
    AT_REST.lock().is_some_and(|at| at.elapsed() < time)
}

/// Whose changes are the effect of an action on a window.
struct Concerned<'a> {
    /// The process, and the main window, of the one that is acted on.
    pid: u32,
    main: isize,
    before: &'a Before,
}

impl<'a> Concerned<'a> {
    /// `None` when any change counts.
    fn by(window: Option<isize>, before: &'a Before) -> Option<Self> {
        let hwnd = window.filter(|&h| h != 0)?;
        let pid = pid_of(hwnd);
        (pid != 0).then(|| Self {
            pid,
            main: main_window_of(hwnd),
            before,
        })
    }

    fn at(&self, place: Rect) -> bool {
        let (right, bottom) = (place.right - 1, place.bottom - 1);
        [
            place.center(),
            (place.left, place.top),
            (right, place.top),
            (place.left, bottom),
            (right, bottom),
        ]
        .into_iter()
        .any(|point| {
            let there = top_level_window_at(point);
            self.concerns(point, there, pid_of(there), foreground_window())
        })
    }

    /// Whether a change at this point has to do with the action. `there` is the window that is
    /// at the point now: one of the program, one that has come to the front, or one that was
    /// not there before. Where the window itself was, or a dialog of it, any change counts: it
    /// may have been closed, and what was behind it shows.
    fn concerns(&self, (x, y): (i32, i32), there: isize, its_pid: u32, front: isize) -> bool {
        let inside = |r: Rect| r.contains(x, y);
        let windows = &self.before.windows;
        there == 0
            || its_pid == self.pid
            || (there == front && front != self.before.front)
            || !windows.iter().any(|w| w.hwnd == there)
            || windows
                .iter()
                .any(|w| w.main == self.main && inside(w.rect))
    }
}

/// Wait until `region` has come to rest. Call [`watch_from_now`] right before the action, so
/// that only its own effect counts. With `window`, only changes in the program it belongs to
/// count, and in windows that have opened or come to the front since. `busy` tells whether
/// the program is still working, `carry_on` whether to go on at all. `calm` is called when the
/// screen may have come to rest, so that a picture of it can be made while the rest of the time
/// runs down; [`Settled::as_it_was`] tells whether it is still true. `None` when the changes
/// on this screen cannot be watched.
pub fn wait_until_settled(
    region: Rect,
    window: Option<isize>,
    patience: Patience,
    busy: impl Fn() -> bool,
    carry_on: impl Fn() -> bool,
    calm: impl Fn(),
) -> Option<Settled> {
    let started = Instant::now();
    let now = || started.elapsed().as_secs_f64() * 1_000.0;
    let animated = ANIMATED
        .lock()
        .as_ref()
        .filter(|a| a.seen.elapsed() < REMEMBER)
        .map(|a| a.place);
    let before = BEFORE.lock().clone()?;
    let mut judge = Judge::new(region, patience, animated);
    let concerned = Concerned::by(window, &before);
    let counts = |place: Rect| concerned.as_ref().is_none_or(|c| c.at(place));
    let mut wait = 1.0;
    // The last change at the time when it was said to be calm, and how often that was said.
    let mut calm_since: Option<Option<f64>> = None;
    let mut said = 0;
    let at_rest = loop {
        // In slices, so that a stop does not have to wait.
        let slice = Duration::from_secs_f64(f64::min(wait, 40.0) / 1_000.0);
        if let Change::At(place) = next_change(before.connection, region, slice, &counts)? {
            judge.change(now(), place);
        }
        if !carry_on() {
            break false;
        }
        match judge.verdict(now(), &busy) {
            Verdict::Wait(ms) => {
                wait = ms;
                if calm_since == Some(judge.last) {
                    wait = wait.min(SHARE_MS);
                } else if said < CALM_AT_MOST {
                    let left = judge.calm_at() - now();
                    if left <= 0.0 {
                        calm();
                        calm_since = Some(judge.last);
                        said += 1;
                    } else {
                        wait = wait.min(left);
                    }
                }
            }
            Verdict::AtRest => {
                *AT_REST.lock() = Some(Instant::now());
                break true;
            }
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
        as_it_was: calm_since == Some(judge.last),
        waited: started.elapsed(),
    })
}

/// Wait at most `limit` for something in `region` to look different, with `window` only what
/// concerns it, as for [`wait_until_settled`]. What has changed since
/// [`watch_from_now`] or the last wait counts, so nothing is missed in between. A text cursor
/// does not count. `None` when the changes on this screen cannot be watched.
pub fn wait_for_change(
    region: Rect,
    window: Option<isize>,
    limit: Duration,
    carry_on: impl Fn() -> bool,
) -> Option<bool> {
    let until = Instant::now() + limit;
    let before = BEFORE.lock().clone()?;
    let concerned = Concerned::by(window, &before);
    let counts = |place: Rect| concerned.as_ref().is_none_or(|c| c.at(place));
    loop {
        let left = until.saturating_duration_since(Instant::now());
        let slice = left.min(Duration::from_millis(40));
        match next_change(before.connection, region, slice, &counts)? {
            Change::At(place) if !is_caret(place) => return Some(true),
            _ if left.is_zero() || !carry_on() => return Some(false),
            _ => {}
        }
    }
}

fn is_caret(place: Rect) -> bool {
    place.width() <= CARET_WIDTH && place.height() <= CARET_HEIGHT
}

/// Whether a window has been switched off for a dialog that nobody can see yet. The windows of
/// Windows for opening and saving a file need half a second and more for that.
pub fn is_opening_a_dialog(hwnd: isize) -> bool {
    let window = |hwnd: isize| HWND(hwnd as *mut std::ffi::c_void);
    // SAFETY: plain calls; a window that is gone is neither enabled nor has it a thread.
    let is_enabled = |hwnd: isize| unsafe { IsWindowEnabled(window(hwnd)) }.as_bool();
    let thread_of = |hwnd: isize| unsafe { GetWindowThreadProcessId(window(hwnd), None) };
    // A tool tip can be clicked through, and takes no keys.
    let takes_input = |hwnd: isize| {
        let style = unsafe { GetWindowLongW(window(hwnd), GWL_EXSTYLE) } as u32;
        style & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0) == 0
    };
    let main = main_window_of(hwnd);
    let thread = thread_of(main);
    if hwnd == 0 || thread == 0 || is_enabled(get_root_window_hwnd(hwnd)) {
        return false;
    }
    // Windows keeps a new window from being seen until its program has drawn something.
    let is_cloaked = |hwnd: isize| {
        let mut cloaked = 0u32;
        let size = std::mem::size_of::<u32>() as u32;
        let to = (&raw mut cloaked).cast();
        // SAFETY: fills in a number of this size.
        let told = unsafe { DwmGetWindowAttribute(window(hwnd), DWMWA_CLOAKED, to, size) };
        told.is_ok() && cloaked != 0
    };
    // The dialog belongs to the window, or at least to its thread, which waits for the answer.
    let there = top_level_windows();
    let mut its = there
        .iter()
        .filter(|w| w.main == main || thread_of(w.hwnd) == thread)
        .peekable();
    let is_there = |w: &TopLevel| {
        w.rect.is_valid() && is_enabled(w.hwnd) && takes_input(w.hwnd) && !is_cloaked(w.hwnd)
    };
    its.peek().is_some() && !its.any(is_there)
}

/// Whether the program of window `hwnd` is still working: its window does not answer, a dialog is
/// about to open, or the mouse pointer has the shape that says so.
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
    waiting || is_opening_a_dialog(hwnd) || !is_window_answering(hwnd, Duration::from_millis(12))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect::new(x, y, x + w, y + h)
    }

    /// A picture that is begun then is ready when the wait is over, in every kind of wait that
    /// ends with one.
    #[test]
    fn it_is_calm_long_before_the_wait_is_over() {
        const A_PICTURE_TAKES: f64 = 40.0;
        let screen = at(0, 0, 1920, 1080);
        for patience in [Patience::AfterClick, Patience::AfterInput] {
            let mut judge = Judge::new(screen, patience, None);
            for change in [None, Some(at(0, 0, 900, 600)), Some(at(5, 5, 80, 20))] {
                if let Some(place) = change {
                    judge.change(10.0, place);
                }
                let calm = judge.calm_at();
                match judge.verdict(calm, || false) {
                    Verdict::Wait(ms) => assert!(ms >= A_PICTURE_TAKES, "{patience:?} {ms}"),
                    other => panic!("{patience:?} {other:?}"),
                }
            }
        }
    }

    /// A spinner that turned in another program made every action wait for the longest time,
    /// and the answer said that the screen kept changing.
    #[test]
    fn only_what_has_to_do_with_the_program_counts() {
        let window = |hwnd: isize, main: isize, rect: Rect| TopLevel { hwnd, main, rect };
        let before = Before {
            connection: Connection::default(),
            front: 10,
            windows: vec![
                window(11, 10, at(300, 300, 200, 100)),
                window(10, 10, at(100, 100, 800, 600)),
                window(20, 20, at(0, 0, 1920, 1000)),
            ],
        };
        let editor = Concerned {
            pid: 1,
            main: 10,
            before: &before,
        };
        let (inside, outside) = ((400, 350), (1500, 500));
        assert!(editor.concerns(inside, 10, 1, 10));
        assert!(!editor.concerns(outside, 20, 2, 10), "another program");
        assert!(editor.concerns(outside, 30, 2, 10), "a window that is new");
        assert!(editor.concerns(outside, 20, 2, 20), "it came to the front");
        assert!(editor.concerns(outside, 12, 1, 10), "a menu of the program");
        assert!(editor.concerns(inside, 20, 2, 10), "it was closed there");
        assert!(editor.concerns(outside, 0, 0, 10), "nobody knows");
        // The window in front does not count when it was in front before, and is another one.
        let behind = Concerned {
            pid: 2,
            main: 20,
            before: &before,
        };
        assert!(behind.concerns(outside, 20, 2, 10));
        assert!(
            behind.concerns(inside, 10, 1, 10),
            "it lies over the window"
        );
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

    /// "Save as" of Windows needs longer than a click without an effect is waited for. The answer
    /// said that nothing had changed, and its picture had no dialog in it now and then.
    #[test]
    fn a_dialog_that_is_about_to_open_is_waited_for() {
        let dialog = at(300, 200, 900, 600);
        // The window is switched off at once, the dialog is there after 330 ms and drawn later.
        let drawn = [(365.0, dialog)];
        let mut j = judge();
        assert_eq!(play(&mut j, &drawn, 330.0), (445.0, Verdict::AtRest));
        assert_eq!(j.changed, Some(dialog));
        // One that is drawn where nobody sees it ends the wait a moment after it has come.
        let (when, verdict) = play(&mut judge(), &[], 330.0);
        assert_eq!(verdict, Verdict::AtRest);
        assert!((400.0..430.0).contains(&when), "{when}");
        // A click that opens nothing takes as long as before.
        assert_eq!(play(&mut judge(), &[], 0.0).0, 140.0);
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
