//! Gives the person the front back when a program comes forward by itself while it is worked
//! with behind their window.
//!
//! What is remembered for that has one life. It begins with an action in the background, goes
//! with the person when they go to another window or a dialog of their own opens, and it is over
//!
//! * a moment after the action, or after the wait for what it brings: what comes forward later
//!   has other reasons;
//! * when the person goes to a window of the program themselves, also by way of Start. Typing
//!   does not take them there, and neither does a click in their own window: who goes on there is
//!   the one who needs it back;
//! * when their window is closed, hidden or minimized: they have no use for it any more;
//! * when this server brings a window to the front on purpose, or another one is at work.
//!
//! A thread looks at the front as long as it lives. So it makes no difference what the server
//! does meanwhile: wait, read a file, or nothing at all because the call has been answered.
//!
//! Only keys can make it wait ([`WorksBehind::keys_come`]). Of all windows of one thread, for
//! example of the windows of one browser, only the one in front gets them.

use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    IsWindowEnabled, SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEINPUT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow,
};
use winuse_common::RuntimeState;

use super::{class_of, window};
use crate::dpi::{foreground_window, is_window_answering, main_window_of, pid_of};
use crate::guards::{is_since, last_input, last_key, left_since, sent_unseen};
use crate::input::INPUT_TAG;
use crate::neighbours::{has_the_turn, take_turn};
use crate::rights::{rights_of, Rights};

/// So long after an action its program may still come forward because of it.
const AFTER_AN_ACTION: Duration = Duration::from_millis(1_500);
/// A program that was just started often shows a small window first, and the one it is about
/// some seconds later.
const AFTER_A_START: Duration = Duration::from_secs(5);
/// What the person types in between goes to the wrong window, so this is short.
const LOOK_EVERY: Duration = Duration::from_millis(30);
/// Between two keys of a person who types there is less time than this.
const PAUSE_OF_THE_PERSON: Duration = Duration::from_millis(400);
/// So long such a pause is waited for.
const PAUSE_COMES_WITHIN: Duration = Duration::from_millis(1_500);
/// The front is given back so often for one action, with a longer pause each time. A program
/// that still comes forward would only make the screen flicker.
const MOST_TIMES: u32 = 6;
/// So long after a click, a double click or Alt+Tab the window it leads to can come to the
/// front: a program has to be started, or a document opened.
const LEADS_THERE_WITHIN: Duration = Duration::from_secs(2);
/// To a window that is there already it leads at once.
const LEADS_BACK_WITHIN: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Window {
    hwnd: isize,
    /// The window it belongs to: for a dialog the one that has opened it.
    main: isize,
    process: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Handed {
    Over,
    /// Windows did not allow it.
    Refused,
    /// Another server is at work, and it may have wanted the window that is in front.
    NotOurTurn,
}

/// What has to be known about the desktop, and the one thing that is done to it.
trait Desk {
    /// The window in front. While it changes there is none.
    fn front(&self) -> Option<Window>;
    fn window(&self, hwnd: isize) -> Window;
    /// Whether the AI may still do something.
    fn goes_on(&self) -> bool;
    /// Tick count.
    fn now(&self) -> u32;
    /// Whether the person has done something since `tick` that leads from `window` to another
    /// one, or, with `may_open`, that opens one.
    fn was_left(&self, window: Window, tick: u32, may_open: bool) -> bool;
    /// For a window that is only there to get to another one, Start, the search, the list that
    /// Alt+Tab shows: how long the one that was chosen there can take to come.
    fn leads_on(&self, window: Window) -> Option<Duration>;
    /// Whether the person can go on in it as it is.
    fn can_be_used(&self, window: Window) -> bool;
    /// Whether only one of the two windows can have the keyboard: they belong to one thread.
    fn share_the_keys(&self, one: Window, other: Window) -> bool;
    fn hand_the_front_to(&self, window: Window) -> Handed;
}

/// A window that is worked with.
struct Worked {
    /// The action that it is about.
    action: u64,
    /// As it was before the action: that may close it. `None` for a program that has not shown
    /// one yet.
    window: Option<Window>,
    /// `None` while the action goes on.
    until: Option<Instant>,
}

/// What is remembered while the AI works behind the window of the person.
struct Kept {
    person: Option<Window>,
    /// Tick count, where it is known: they were in this window by then. What they did before it
    /// has led there, and nowhere else.
    there_since: Option<u32>,
    /// Tick count: Start or the list of Alt+Tab was in front then. What they chose there can
    /// come for so long.
    on_the_way: Option<(u32, Duration)>,
    /// Windows of the program of the person that have come by themselves, and when, while one
    /// that was started had shown no window. Nobody can tell before that which are theirs.
    seen: Vec<(Window, u32)>,
    /// Tick count of the last action.
    began: u32,
    /// One action can follow the other in another program, and both may still come forward.
    with: Vec<Worked>,
    /// So many calls wait for what the actions bring. While they do, no action is over.
    waits: u32,
    /// Keys come for the window that is worked with, and it needs the front for them.
    keys_come: bool,
    /// They have come, and the front was taken for them.
    owes_the_front: bool,
    /// How often the front was given back.
    times: u32,
    next: Instant,
}

impl Kept {
    /// The window that is worked with from whose program this one has come. When the person uses
    /// another window of the same program, only what belongs to the window of the AI has.
    fn origin_of(&self, front: Window) -> Option<Window> {
        let mut known = self.with.iter().filter_map(|with| with.window);
        known.find(|with| {
            let same = |window: Window| window.process == with.process && with.process != 0;
            front.main == with.main || (same(front) && !self.person.is_some_and(same))
        })
    }

    /// Whether the person may have gone to the window in front, or opened it.
    fn was_chosen(&self, desk: &impl Desk, front: Window) -> bool {
        let now = desk.now();
        let ago = |tick: u32| Duration::from_millis(u64::from(now.wrapping_sub(tick)));
        let mut on_the_way = self.on_the_way.iter();
        if on_the_way.any(|(at, within)| ago(*at) < *within) {
            return true;
        }
        // The window of the AI was there before the action, and what led to it had led there by
        // then. A dialog of it is opened by no click somewhere else. Another window of the
        // program can be a document that the person has opened.
        let mut known = self.with.iter().filter_map(|with| with.window);
        let may_be_opened = !known.any(|with| with.main == front.main);
        let counts = match may_be_opened {
            true => LEADS_THERE_WITHIN,
            false => LEADS_THERE_WITHIN.min(ago(self.began) + LEADS_BACK_WITHIN),
        };
        let counts = self.there_since.map_or(counts, |at| ago(at).min(counts));
        let since = now.wrapping_sub(counts.as_millis() as u32);
        self.person
            .is_some_and(|person| desk.was_left(person, since, may_be_opened))
    }

    /// The person is in this window since `at`.
    fn person_is_in(&mut self, window: Window, at: u32) {
        if self.person.is_some_and(|person| person.main != window.main) {
            // What they chose has come.
            self.on_the_way = None;
        }
        (self.person, self.there_since) = (Some(window), Some(at));
        self.seen.clear();
    }

    fn knows_all_windows(&self) -> bool {
        self.with.iter().all(|with| with.window.is_some())
    }

    /// A window is in front that has come from none of the programs, as far as anybody can tell.
    fn saw(&mut self, desk: &impl Desk, front: Window) {
        if self.knows_all_windows() || self.was_chosen(desk, front) {
            return self.person_is_in(front, desk.now());
        }
        // Of a program that shows none yet it can be the first picture, or what has started it.
        // But it can also be a dialog or a new document of the person.
        let same = |person: Window| person.process == front.process && person.process != 0;
        let is_new = self.seen.last().is_none_or(|(last, _)| *last != front);
        if is_new && self.person.is_some_and(same) {
            self.seen.push((front, desk.now()));
        }
    }

    /// The programs have shown their windows, so the others are those of the person.
    fn settle(&mut self) {
        if self.seen.is_empty() || !self.knows_all_windows() {
            return;
        }
        let of_the_ai = |window: Window| {
            let mut known = self.with.iter().filter_map(|with| with.window);
            known.any(|with| window.main == with.main)
        };
        let mut seen = self.seen.iter().rev();
        match seen.find(|(window, _)| !of_the_ai(*window)) {
            Some(&(window, at)) => self.person_is_in(window, at),
            None => self.seen.clear(),
        }
    }

    /// The window of the person is in front.
    fn they_are_there(&mut self, now: u32) {
        self.seen.clear();
        // Back from Start or the list. What they did there has led here.
        let left = self.on_the_way.map(|(at, _)| at);
        let stayed = |left| self.there_since.is_some_and(|since| is_since(since, left));
        if left.is_some_and(|left| !stayed(left)) {
            self.there_since = Some(now);
        }
    }

    /// Look at the front, and give it back when it has to be. False when this is over.
    fn look(&mut self, desk: &impl Desk, now: Instant) -> bool {
        if self.waits == 0 {
            self.with
                .retain(|with| with.until.is_none_or(|until| now < until));
        }
        if self.with.is_empty() {
            return false;
        }
        if self.keys_come {
            return true;
        }
        // What DeskUse has taken itself goes back, also after a stop.
        if !std::mem::take(&mut self.owes_the_front) && !desk.goes_on() {
            return false;
        }
        self.settle();
        let Some(front) = desk.front() else {
            return true;
        };
        if self.person.is_some_and(|person| person.hwnd == front.hwnd) {
            self.they_are_there(desk.now());
            return true;
        }
        if let Some(within) = desk.leads_on(front) {
            self.on_the_way = Some((desk.now(), within));
            return true;
        }
        let Some(with) = self.origin_of(front) else {
            self.saw(desk, front);
            return true;
        };
        if self.was_chosen(desk, front) {
            return false;
        }
        // With both in one window, the person sees what the AI does and wants no other one.
        let usable = |person: &Window| person.main != with.main && desk.can_be_used(*person);
        let Some(person) = self.person.filter(usable) else {
            return false;
        };
        if now < self.next {
            return true;
        }
        match desk.hand_the_front_to(person) {
            Handed::Over => self.person_is_in(person, desk.now()),
            Handed::Refused => {}
            Handed::NotOurTurn => return false,
        }
        self.times += 1;
        self.next = now + LOOK_EVERY * 2u32.pow(self.times);
        self.times < MOST_TIMES
    }
}

#[derive(Default)]
struct State {
    kept: Option<Kept>,
    /// The number of the last action.
    action: u64,
    /// The thread is there.
    looked_after: bool,
}

impl State {
    /// An action begins, on window `with` when that is known.
    fn begin(&mut self, desk: &impl Desk, with: Option<isize>, now: Instant) -> u64 {
        // What the ones before it have brought forward goes back first: it must not pass for
        // the window of the person.
        let earlier = self.kept.take();
        let earlier = earlier.and_then(|mut kept| kept.look(desk, now).then_some(kept));
        // From Start they go somewhere, and nobody knows yet where.
        let front = desk.front();
        let within = front.and_then(|front| desk.leads_on(front));
        let on_the_way = within.map(|within| (desk.now(), within));
        let mut kept = earlier.unwrap_or_else(|| Kept {
            person: front.filter(|_| within.is_none()),
            there_since: None,
            on_the_way,
            seen: Vec::new(),
            began: 0,
            with: Vec::new(),
            waits: 0,
            keys_come: false,
            owes_the_front: false,
            times: 0,
            next: now,
        });
        let window = with.map(|hwnd| desk.window(hwnd));
        (kept.began, kept.times, kept.next) = (desk.now(), 0, now);
        if window.is_none() {
            // Nothing that was done before a program was started can have opened its windows.
            (kept.there_since, kept.on_the_way) = (Some(kept.began), on_the_way);
        }
        self.action += 1;
        kept.with.push(Worked {
            action: self.action,
            window,
            until: None,
        });
        self.kept = Some(kept);
        self.action
    }

    fn of(&mut self, action: u64) -> Option<&mut Worked> {
        let mut with = self.kept.as_mut()?.with.iter_mut();
        with.find(|with| with.action == action)
    }

    /// A program that was started has shown a window.
    fn works_with(&mut self, desk: &impl Desk, action: u64, hwnd: isize, now: Instant) {
        if let Some(with) = self.of(action) {
            with.window = Some(desk.window(hwnd));
            self.look(desk, now);
        }
    }

    /// The action has ended.
    fn end(&mut self, action: u64, after: Duration, now: Instant) {
        let Some(with) = self.of(action) else {
            return;
        };
        // It has opened no window, so nobody could tell what comes from it.
        let after = with.window.map_or(Duration::ZERO, |_| after);
        with.until = Some(now + after);
    }

    /// Keys are going to come for the window of this action. True when that takes the front from
    /// the person for a moment.
    fn keys_begin(&mut self, desk: &impl Desk, action: u64) -> bool {
        let with = self.of(action).and_then(|with| with.window);
        let Some((kept, with)) = self.kept.as_mut().zip(with) else {
            return false;
        };
        let is_other =
            |person: Window| person.main != with.main && desk.share_the_keys(person, with);
        kept.keys_come = kept.person.is_some_and(is_other);
        kept.keys_come
    }

    /// They have come.
    fn keys_end(&mut self, desk: &impl Desk, now: Instant) {
        if let Some(kept) = &mut self.kept {
            kept.owes_the_front = std::mem::take(&mut kept.keys_come);
            kept.next = now;
            self.look(desk, now);
        }
    }

    /// A call waits for what the actions bring. False when nothing is remembered.
    fn wait_begins(&mut self) -> bool {
        let kept = self.kept.as_mut();
        kept.map(|kept| kept.waits += 1).is_some()
    }

    fn wait_ends(&mut self, now: Instant) {
        let Some(kept) = &mut self.kept else {
            return;
        };
        kept.waits = kept.waits.saturating_sub(1);
        let until = now + AFTER_AN_ACTION;
        for ended in kept.with.iter_mut().filter_map(|with| with.until.as_mut()) {
            *ended = until.max(*ended);
        }
    }

    /// False when there is nothing more to look after.
    fn look(&mut self, desk: &impl Desk, now: Instant) -> bool {
        let goes_on = self.kept.as_mut().is_some_and(|kept| kept.look(desk, now));
        if !goes_on {
            self.kept = None;
        }
        goes_on
    }
}

/// Keeps the front for the person while the AI works behind their window. See the
/// [module](self).
#[derive(Clone, Default)]
pub struct KeepsFront(Arc<Mutex<State>>);

impl KeepsFront {
    /// Call this before anything is done with a window in the background, and keep what it
    /// returns until it is done.
    pub fn work_behind(&self, runtime: &Arc<RuntimeState>, hwnd: isize) -> WorksBehind {
        self.begin(runtime, Some(hwnd), AFTER_AN_ACTION)
    }

    /// The same for a program that is started in the background. [`WorksBehind::with`] says
    /// later which window it has.
    pub fn start_behind(&self, runtime: &Arc<RuntimeState>) -> WorksBehind {
        self.begin(runtime, None, AFTER_A_START)
    }

    fn begin(
        &self,
        runtime: &Arc<RuntimeState>,
        hwnd: Option<isize>,
        after: Duration,
    ) -> WorksBehind {
        // They notice when the person goes to another window.
        runtime.wake_guards();
        let screen = Screen(Arc::clone(runtime));
        let mut state = self.0.lock();
        let action = state.begin(&screen, hwnd, Instant::now());
        if state.kept.is_some() && !state.looked_after {
            let shared = Arc::clone(&self.0);
            let name = std::thread::Builder::new().name("deskuse-front".into());
            state.looked_after = name.spawn(move || look_after(&shared, &screen)).is_ok();
        }
        WorksBehind {
            front: self.clone(),
            runtime: Arc::clone(runtime),
            action,
            after,
        }
    }

    /// The AI waits for what its last actions bring, so they are not over before it has come: a
    /// message "Finished" after ten seconds still comes from them. Keep what this returns until
    /// the wait has ended. A program that comes forward while nothing is remembered has reasons
    /// of its own.
    pub fn wait_for_effects(&self) -> WaitsForEffects {
        let waits = self.0.lock().wait_begins();
        WaitsForEffects(waits.then(|| self.clone()))
    }

    /// This server is going to bring a window to the front, or uses the one that is there: from
    /// now on nothing is given back.
    pub fn let_go(&self) {
        self.0.lock().kept = None;
    }

    /// Whether something is remembered now.
    pub fn is_kept(&self) -> bool {
        self.0.lock().kept.is_some()
    }
}

fn look_after(shared: &Mutex<State>, screen: &Screen) {
    loop {
        std::thread::sleep(LOOK_EVERY);
        // An action that takes the front for itself waits here until this has ended, so the
        // two never come between each other.
        let mut state = shared.lock();
        if !state.look(screen, Instant::now()) {
            state.looked_after = false;
            return;
        }
    }
}

/// An action in the background, for as long as it takes.
pub struct WorksBehind {
    front: KeepsFront,
    runtime: Arc<RuntimeState>,
    action: u64,
    after: Duration,
}

impl WorksBehind {
    /// It is about this window.
    pub fn with(&self, hwnd: isize) {
        let screen = Screen(Arc::clone(&self.runtime));
        let mut state = self.front.0.lock();
        state.works_with(&screen, self.action, hwnd, Instant::now());
    }
}

impl WorksBehind {
    /// Keys go only to the window of a thread that has its focus, and to give one the focus
    /// brings it to the front when the thread is that of the person's window. So they come
    /// between two words of the person, and the front goes back right after them. Keep what
    /// this returns until they have come.
    pub fn keys_come(&self) -> KeysCome<'_> {
        let screen = Screen(Arc::clone(&self.runtime));
        let takes_the_front = self.front.0.lock().keys_begin(&screen, self.action);
        if takes_the_front {
            let asked = Instant::now();
            let types = || {
                let ago = last_key().map(|last| screen.now().wrapping_sub(last));
                ago.is_some_and(|ago| u128::from(ago) < PAUSE_OF_THE_PERSON.as_millis())
            };
            while types() && asked.elapsed() < PAUSE_COMES_WITHIN {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        KeysCome(takes_the_front.then_some(self))
    }
}

/// See [`WorksBehind::keys_come`].
pub struct KeysCome<'a>(Option<&'a WorksBehind>);

impl Drop for KeysCome<'_> {
    fn drop(&mut self) {
        if let Some(works) = self.0 {
            let screen = Screen(Arc::clone(&works.runtime));
            works.front.0.lock().keys_end(&screen, Instant::now());
        }
    }
}

impl Drop for WorksBehind {
    fn drop(&mut self) {
        let mut state = self.front.0.lock();
        state.end(self.action, self.after, Instant::now());
    }
}

/// See [`KeepsFront::wait_for_effects`].
pub struct WaitsForEffects(Option<KeepsFront>);

impl Drop for WaitsForEffects {
    fn drop(&mut self) {
        if let Some(front) = &self.0 {
            front.0.lock().wait_ends(Instant::now());
        }
    }
}

/// The desktop of this process.
struct Screen(Arc<RuntimeState>);

impl Desk for Screen {
    fn front(&self) -> Option<Window> {
        let hwnd = foreground_window();
        (hwnd != 0).then(|| self.window(hwnd))
    }

    fn window(&self, hwnd: isize) -> Window {
        Window {
            hwnd,
            main: main_window_of(hwnd),
            process: pid_of(hwnd),
        }
    }

    fn goes_on(&self) -> bool {
        self.0.ensure_can_act().is_ok() && !self.0.is_look_only()
    }

    fn now(&self) -> u32 {
        // SAFETY: a plain call.
        unsafe { GetTickCount() }
    }

    fn was_left(&self, window: Window, tick: u32, may_open: bool) -> bool {
        // Windows shows the guard nothing of what a person does in a window with more rights.
        // Then, and where there is no guard, any input may have taken them somewhere else.
        let is_seen = rights_of(window.hwnd) == Rights::NoMore;
        let watched = is_seen.then(|| left_since(window.main, tick, may_open));
        watched
            .flatten()
            .unwrap_or_else(|| last_input().is_some_and(|last| is_since(last, tick)))
    }

    fn leads_on(&self, window: Window) -> Option<Duration> {
        match class_of(window.hwnd).as_str() {
            // Start, the search and the panels next to the clock. The window of an app from the
            // Store has another class, also when it is in front.
            "Windows.UI.Core.CoreWindow" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => {
                Some(LEADS_THERE_WITHIN)
            }
            // Alt+Tab and Win+Tab, in all their versions.
            "XamlExplorerHostIslandWindow"
            | "MultitaskingViewFrame"
            | "TaskSwitcherWnd"
            | "ForegroundStaging" => Some(LEADS_BACK_WITHIN),
            _ => None,
        }
    }

    fn can_be_used(&self, Window { hwnd, .. }: Window) -> bool {
        // On another virtual desktop, or put aside by Windows.
        let mut cloaked = 0u32;
        // SAFETY: plain calls; a window that is gone is not visible.
        unsafe {
            let hwnd = window(hwnd);
            let size = std::mem::size_of_val(&cloaked) as u32;
            let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size);
            IsWindowVisible(hwnd).as_bool()
                && !IsIconic(hwnd).as_bool()
                && cloaked == 0
                // A dialog of its program is open, and the keys belong there.
                && IsWindowEnabled(hwnd).as_bool()
        }
    }

    fn share_the_keys(&self, one: Window, other: Window) -> bool {
        // SAFETY: plain calls; a window that is gone has no thread.
        let thread = |hwnd| unsafe { GetWindowThreadProcessId(window(hwnd), None) };
        let theirs = thread(one.hwnd);
        theirs != 0 && theirs == thread(other.hwnd)
    }

    fn hand_the_front_to(&self, Window { hwnd, .. }: Window) -> Handed {
        let turn = match has_the_turn() {
            true => None,
            false => match take_turn(Duration::ZERO) {
                Some(turn) => Some(turn),
                None => return Handed::NotOurTurn,
            },
        };
        let _input = self.0.enter_own_input();
        let done = hand_over(hwnd);
        drop(turn);
        match done {
            true => Handed::Over,
            false => Handed::Refused,
        }
    }
}

/// Bring a window to the front in which the person may be typing at this very moment.
///
/// [`focus_window`](crate::focus_window) is not for that. It shows a window that is hidden, and
/// where Windows refuses it presses Alt, which makes the next letter choose from a menu.
fn hand_over(hwnd: isize) -> bool {
    /// Whoever hangs would make this thread hang, too.
    const ANSWERS_WITHIN: Duration = Duration::from_millis(50);
    let target = window(hwnd);
    let nothing = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwExtraInfo: INPUT_TAG as usize,
                ..Default::default()
            },
        },
    };
    // SAFETY: plain calls; a window that is gone is an error, and the threads are taken apart
    // again at once.
    unsafe {
        // Windows leaves the front to the program that had the last input. An event without a
        // movement, a button or a key counts, and no window gets to see it.
        SendInput(&[nothing], std::mem::size_of::<INPUT>() as i32);
        sent_unseen();
        if SetForegroundWindow(target).as_bool() {
            return true;
        }
        // And to one that shares its input with the program in front. The person's own window
        // is left out: that would mix up which of their keys are down.
        let front = foreground_window();
        let theirs = GetWindowThreadProcessId(window(front), None);
        let own = GetCurrentThreadId();
        if theirs == 0
            || theirs == GetWindowThreadProcessId(target, None)
            || !is_window_answering(front, ANSWERS_WITHIN)
            || !AttachThreadInput(own, theirs, true).as_bool()
        {
            return false;
        }
        let done = SetForegroundWindow(target).as_bool();
        let _ = AttachThreadInput(own, theirs, false);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// The person writes in a window of process 1.
    const LETTER: isize = 10;
    const DIALOG_OF_LETTER: isize = 11;
    const SECOND_LETTER: isize = 15;
    /// The AI works with a window of process 2.
    const LEDGER: isize = 20;
    const DIALOG_OF_LEDGER: isize = 21;
    /// Another window of the same program.
    const SECOND_LEDGER: isize = 25;
    /// A program that the AI starts meanwhile.
    const VIEWER: isize = 30;
    const START: isize = 90;
    /// What Alt+Tab shows when it is held for a moment.
    const LIST: isize = 95;
    const TASKBAR: isize = 80;

    /// A desktop that does what a test says.
    struct Table {
        front: Cell<isize>,
        /// Hidden or minimized.
        unusable: Cell<isize>,
        closed: Cell<isize>,
        /// When the person last pressed Alt+Tab.
        switched: Cell<u32>,
        /// When and where the person has clicked, and whether twice.
        clicked: RefCell<Vec<(u32, isize, bool)>>,
        tick: Cell<u32>,
        answer: Cell<Handed>,
        given: RefCell<Vec<isize>>,
        may_act: Cell<bool>,
        began: Instant,
    }

    impl Table {
        fn new() -> Self {
            Self {
                front: Cell::new(LETTER),
                unusable: Cell::new(0),
                closed: Cell::new(0),
                switched: Cell::new(0),
                clicked: RefCell::default(),
                tick: Cell::new(100_000),
                answer: Cell::new(Handed::Over),
                given: RefCell::default(),
                may_act: Cell::new(true),
                began: Instant::now(),
            }
        }

        fn time(&self) -> Instant {
            self.began + Duration::from_millis(u64::from(self.tick.get()))
        }

        fn passes(&self, ms: u32) -> &Self {
            self.tick.set(self.tick.get() + ms);
            self
        }

        fn person_presses_alt_tab(&self) -> &Self {
            self.passes(1);
            self.switched.set(self.tick.get());
            self
        }

        fn person_clicks(&self, hwnd: isize) -> &Self {
            self.passes(1);
            let click = (self.tick.get(), self.window(hwnd).main, false);
            self.clicked.borrow_mut().push(click);
            self
        }

        fn person_opens_a_file(&self) -> &Self {
            self.person_clicks(LETTER);
            self.clicked.borrow_mut().last_mut().unwrap().2 = true;
            self
        }

        /// How often the front has gone back to `hwnd`.
        fn back_to(&self, hwnd: isize) -> usize {
            let given = self.given.borrow();
            given.iter().filter(|&&to| to == hwnd).count()
        }
    }

    impl Desk for Table {
        fn front(&self) -> Option<Window> {
            let hwnd = self.front.get();
            (hwnd != 0).then(|| self.window(hwnd))
        }

        fn window(&self, hwnd: isize) -> Window {
            let main = match hwnd {
                DIALOG_OF_LETTER => LETTER,
                DIALOG_OF_LEDGER => LEDGER,
                hwnd => hwnd,
            };
            // One that is gone belongs to nobody.
            let process = match hwnd == self.closed.get() {
                true => 0,
                false => (hwnd / 10) as u32,
            };
            Window {
                hwnd,
                main,
                process,
            }
        }

        fn goes_on(&self) -> bool {
            self.may_act.get()
        }

        fn now(&self) -> u32 {
            self.tick.get()
        }

        fn was_left(&self, window: Window, tick: u32, may_open: bool) -> bool {
            let clicked = self.clicked.borrow();
            let last = clicked.iter().rev().find(|c| c.0 >= tick);
            let by_click = last.is_some_and(|c| c.1 != window.main || (c.2 && may_open));
            let there = clicked.iter().rev().find(|c| c.1 == window.main);
            let back = there.is_some_and(|c| c.0 > self.switched.get());
            by_click || (self.switched.get() >= tick && !back)
        }

        fn leads_on(&self, window: Window) -> Option<Duration> {
            match window.hwnd {
                START => Some(LEADS_THERE_WITHIN),
                LIST => Some(LEADS_BACK_WITHIN),
                _ => None,
            }
        }

        fn can_be_used(&self, window: Window) -> bool {
            window.hwnd != self.unusable.get()
        }

        fn share_the_keys(&self, one: Window, other: Window) -> bool {
            one.process == other.process
        }

        fn hand_the_front_to(&self, window: Window) -> Handed {
            if self.answer.get() == Handed::Over {
                self.front.set(window.hwnd);
                self.given.borrow_mut().push(window.hwnd);
            }
            self.answer.get()
        }
    }

    /// An action on `LEDGER` that has just ended.
    fn after_an_action(table: &Table) -> State {
        let mut state = State::default();
        let action = state.begin(table, Some(LEDGER), table.time());
        state.end(action, AFTER_AN_ACTION, table.passes(40).time());
        state
    }

    #[test]
    fn the_front_goes_back_when_the_program_comes_forward_by_itself() {
        let table = Table::new();
        let mut state = after_an_action(&table);
        assert!(state.look(&table, table.passes(30).time()));
        assert_eq!(table.back_to(LETTER), 0, "nothing has happened");
        for (times, comes) in [(1, LEDGER), (2, DIALOG_OF_LEDGER), (3, SECOND_LEDGER)] {
            table.front.set(comes);
            assert!(state.look(&table, table.passes(300).time()));
            assert_eq!(table.back_to(LETTER), times, "{comes}");
        }
    }

    /// The program comes forward while the action still goes on, or while Windows has no window
    /// in front for a moment.
    #[test]
    fn it_does_not_matter_when_the_program_comes_forward() {
        let table = Table::new();
        let mut state = State::default();
        let action = state.begin(&table, Some(LEDGER), table.time());
        table.front.set(0);
        assert!(state.look(&table, table.passes(5_000).time()));
        table.front.set(LEDGER);
        assert!(state.look(&table, table.passes(5_000).time()));
        assert_eq!(table.back_to(LETTER), 1);
        state.end(action, AFTER_AN_ACTION, table.time());
        table.front.set(LEDGER);
        assert!(state.look(&table, table.passes(1_000).time()));
        assert_eq!(table.back_to(LETTER), 2);
        // Later than that it has reasons of its own.
        table.front.set(LEDGER);
        assert!(!state.look(&table, table.passes(1_000).time()));
        assert_eq!(table.back_to(LETTER), 2);
    }

    /// Two windows of one browser: only the one in front gets keys.
    #[test]
    fn the_front_goes_back_only_when_all_keys_have_come() {
        let table = Table::new();
        let mut state = State::default();
        let action = state.begin(&table, Some(SECOND_LETTER), table.time());
        assert!(state.keys_begin(&table, action));
        table.front.set(SECOND_LETTER);
        for _ in 0..3 {
            assert!(state.look(&table, table.passes(30).time()));
        }
        assert_eq!(table.back_to(LETTER), 0);
        state.keys_end(&table, table.time());
        assert_eq!(table.back_to(LETTER), 1);
        // A window of another program gets them without the front, and gives it back at once.
        let mut state = State::default();
        let action = state.begin(&table, Some(LEDGER), table.time());
        assert!(!state.keys_begin(&table, action));
        table.front.set(LEDGER);
        assert!(state.look(&table, table.passes(30).time()));
        assert_eq!(table.back_to(LETTER), 2);
        // The person is in the window themselves.
        table.front.set(LEDGER);
        let mut state = State::default();
        let action = state.begin(&table, Some(LEDGER), table.time());
        assert!(!state.keys_begin(&table, action));
    }

    #[test]
    fn a_person_who_goes_to_the_window_of_the_ai_stays_there() {
        let table = Table::new();
        let mut state = after_an_action(&table);
        table.person_clicks(LEDGER).front.set(LEDGER);
        assert!(!state.look(&table, table.passes(30).time()));
        // The action has begun between the click and what it led to.
        for by_key in [false, true] {
            let table = Table::new();
            match by_key {
                true => table.person_presses_alt_tab(),
                false => table.person_clicks(TASKBAR),
            }
            .passes(100);
            let mut state = after_an_action(&table);
            table.front.set(LEDGER);
            assert!(!state.look(&table, table.passes(30).time()));
            assert!(table.given.borrow().is_empty());
        }
        // By way of Start, where nobody has seen what they chose.
        let table = Table::new();
        let mut state = after_an_action(&table);
        table.front.set(START);
        assert!(state.look(&table, table.passes(30).time()));
        table.front.set(LEDGER);
        assert!(!state.look(&table, table.passes(30).time()));
        assert_eq!(table.back_to(LETTER), 0);
        // What they have opened there needs a moment, and their letter is in front until then.
        for begins_there in [false, true] {
            let table = Table::new();
            let mut state = match begins_there {
                true => {
                    table.front.set(START);
                    after_an_action(&table)
                }
                false => {
                    let state = after_an_action(&table);
                    table.front.set(START);
                    state
                }
            };
            assert!(state.look(&table, table.passes(30).time()));
            table.front.set(LETTER);
            assert!(state.look(&table, table.passes(30).time()));
            table.front.set(SECOND_LEDGER);
            assert!(!state.look(&table, table.passes(900).time()));
            assert_eq!(table.back_to(LETTER), 0, "{begins_there}");
        }
        // They are in it when the action begins.
        let table = Table::new();
        table.front.set(LEDGER);
        let mut state = after_an_action(&table);
        table.front.set(DIALOG_OF_LEDGER);
        state.look(&table, table.passes(30).time());
        assert!(table.given.borrow().is_empty());
    }

    /// "Allow" in the AI app, and then they go on in their letter. A click there has led nobody
    /// to the window of the AI, whether it was before the action or after it.
    #[test]
    fn a_click_in_the_window_of_the_person_is_no_way_out_of_it() {
        for comes in [LEDGER, DIALOG_OF_LEDGER, SECOND_LEDGER] {
            for before in [60, 250, 1_000, 1_900] {
                let table = Table::new();
                table.person_clicks(LETTER).passes(before);
                let mut state = after_an_action(&table);
                table.person_clicks(LETTER).front.set(comes);
                assert!(state.look(&table, table.passes(30).time()));
                assert_eq!(table.back_to(LETTER), 1, "{comes}, {before} ms");
            }
        }
    }

    /// They have come to their letter with Alt+Tab or by the taskbar and type at once, without a
    /// click there. That has led nobody to the window of the AI.
    #[test]
    fn the_way_into_the_letter_is_no_way_out_of_it() {
        for by_key in [false, true] {
            for before in [400, 1_000, 1_600] {
                for comes in [LEDGER, DIALOG_OF_LEDGER] {
                    let table = Table::new();
                    match by_key {
                        true => table.person_presses_alt_tab(),
                        false => table.person_clicks(TASKBAR),
                    }
                    .passes(before);
                    let mut state = after_an_action(&table);
                    table.front.set(comes);
                    assert!(state.look(&table, table.passes(30).time()));
                    let told = (by_key, before, comes);
                    assert_eq!(table.back_to(LETTER), 1, "{told:?}");
                }
            }
        }
    }

    /// The AI waits for a result, and the person goes to another program by way of the list of
    /// windows, or looks into Start and comes back. The message still comes from the AI.
    #[test]
    fn a_look_into_start_does_not_end_the_care() {
        for goes_to in [VIEWER, LETTER] {
            let table = Table::new();
            let mut state = after_an_action(&table);
            assert!(state.wait_begins());
            table.front.set(START);
            assert!(state.look(&table, table.passes(3_000).time()));
            table.front.set(goes_to);
            assert!(state.look(&table, table.passes(30).time()));
            assert!(state.look(&table, table.passes(9_000).time()));
            table.front.set(DIALOG_OF_LEDGER);
            assert!(state.look(&table, table.passes(30).time()));
            assert_eq!(table.back_to(goes_to), 1);
        }
    }

    /// The same when the AI is at work already and the list of the windows was to be seen. It
    /// does not matter whether the next action, the program that it starts, or the wait that
    /// goes on brings something to the front.
    #[test]
    fn the_list_of_windows_leads_nowhere_once_they_have_arrived() {
        for before in [60, 500, 1_000, 1_900] {
            for then in ["an action", "a start", "a wait"] {
                let table = Table::new();
                table.front.set(VIEWER);
                let mut state = after_an_action(&table);
                assert!(state.wait_begins());
                table.person_presses_alt_tab().front.set(LIST);
                assert!(state.look(&table, table.passes(400).time()));
                table.front.set(LETTER);
                assert!(state.look(&table, table.passes(30).time()));
                table.passes(before);
                match then {
                    "an action" => {
                        state.begin(&table, Some(LEDGER), table.time());
                    }
                    "a start" => {
                        let action = state.begin(&table, None, table.time());
                        state.works_with(&table, action, LEDGER, table.time());
                    }
                    _ => {}
                }
                table.front.set(DIALOG_OF_LEDGER);
                assert!(state.look(&table, table.passes(30).time()));
                assert_eq!(table.back_to(LETTER), 1, "{then}, {before} ms");
            }
        }
        // They look at the list and stay where they are.
        let table = Table::new();
        let mut state = after_an_action(&table);
        assert!(state.wait_begins());
        table.person_presses_alt_tab().front.set(LIST);
        assert!(state.look(&table, table.passes(300).time()));
        table.front.set(LETTER);
        assert!(state.look(&table, table.passes(30).time()));
        table.front.set(SECOND_LEDGER);
        assert!(state.look(&table, table.passes(600).time()));
        assert_eq!(table.back_to(LETTER), 1);
        // It leads to the window of the AI just as well, also when their own one is in front for
        // a moment in between.
        for own_one_first in [false, true] {
            let table = Table::new();
            let mut state = after_an_action(&table);
            table.front.set(LIST);
            assert!(state.look(&table, table.passes(1_000).time()));
            if own_one_first {
                table.front.set(LETTER);
                assert!(state.look(&table, table.passes(30).time()));
            }
            table.front.set(LEDGER);
            assert!(!state.look(&table, table.passes(180).time()));
            assert_eq!(table.back_to(LETTER), 0, "{own_one_first}");
        }
    }

    /// What has led them to their window, or was long ago, leads out of it no more.
    #[test]
    fn only_what_can_have_its_effect_now_is_a_way_out() {
        // By the taskbar, or by Alt+Tab, into the letter, and a click there.
        for by_key in [false, true] {
            let table = Table::new();
            match by_key {
                true => table.person_presses_alt_tab(),
                false => table.person_clicks(TASKBAR),
            }
            .passes(600)
            .person_clicks(LETTER)
            .passes(1_000);
            let mut state = after_an_action(&table);
            table.front.set(SECOND_LEDGER);
            assert!(state.look(&table, table.passes(30).time()));
            assert_eq!(table.back_to(LETTER), 1, "{by_key}");
        }
        // They were seen to come there, so nothing before that counts for the next actions.
        let table = Table::new();
        table.front.set(VIEWER);
        let mut state = after_an_action(&table);
        table.person_clicks(TASKBAR).front.set(LETTER);
        assert!(state.look(&table, table.passes(30).time()));
        state.begin(&table, Some(LEDGER), table.passes(300).time());
        table.front.set(DIALOG_OF_LEDGER);
        assert!(state.look(&table, table.passes(30).time()));
        assert_eq!(table.back_to(LETTER), 1);
        // A word that is selected with a double click opens nothing ten seconds later.
        let table = Table::new();
        let mut state = after_an_action(&table);
        assert!(state.wait_begins());
        table.person_opens_a_file().passes(10_000);
        table.front.set(SECOND_LEDGER);
        assert!(state.look(&table, table.passes(30).time()));
        assert_eq!(table.back_to(LETTER), 1);
    }

    /// They have gone on to another program, and that is where they type now.
    #[test]
    fn the_front_goes_to_where_the_person_is_now() {
        let table = Table::new();
        let mut state = after_an_action(&table);
        table.person_presses_alt_tab().front.set(VIEWER);
        assert!(state.look(&table, table.passes(30).time()));
        table.front.set(DIALOG_OF_LEDGER);
        assert!(state.look(&table, table.passes(300).time()));
        assert_eq!((table.back_to(VIEWER), table.back_to(LETTER)), (1, 0));
    }

    /// A workbook that is opened by a double click comes after a second or more, in a new window
    /// of the program in which the AI works. A click in their own window is no reason for its
    /// other window to come.
    #[test]
    fn a_document_that_the_person_opens_stays_in_front() {
        for (comes, back) in [(SECOND_LEDGER, 0), (DIALOG_OF_LEDGER, 1)] {
            let table = Table::new();
            table.person_opens_a_file().passes(900);
            let mut state = after_an_action(&table);
            table.front.set(comes);
            state.look(&table, table.passes(400).time());
            assert_eq!(table.back_to(LETTER), back, "{comes}");
        }
    }

    #[test]
    fn a_window_that_the_person_has_closed_does_not_come_back() {
        let table = Table::new();
        let mut state = after_an_action(&table);
        // Windows activates the next one, which is that of the AI.
        table.unusable.set(LETTER);
        table.front.set(LEDGER);
        assert!(!state.look(&table, table.passes(30).time()));
        assert!(table.given.borrow().is_empty());
    }

    /// The person has pressed Ctrl+S in the meantime. A dialog that has opened then is where
    /// they go on, not the window behind it.
    #[test]
    fn a_dialog_of_the_person_gets_the_front_back() {
        let table = Table::new();
        let mut state = after_an_action(&table);
        table.front.set(DIALOG_OF_LETTER);
        assert!(state.look(&table, table.passes(30).time()));
        table.front.set(LEDGER);
        assert!(state.look(&table, table.passes(30).time()));
        assert_eq!(table.back_to(DIALOG_OF_LETTER), 1);
        assert_eq!(table.back_to(LETTER), 0);
    }

    /// "Sign in" closes the small window and opens the real one.
    #[test]
    fn an_action_that_closes_its_window_leaves_the_front_to_the_person_too() {
        let table = Table::new();
        let mut state = after_an_action(&table);
        table.closed.set(LEDGER);
        table.front.set(SECOND_LEDGER);
        assert!(state.look(&table, table.passes(30).time()));
        assert_eq!(table.back_to(LETTER), 1);
    }

    /// Two workbooks, one program: the person types in one, the AI opens a dialog in the other.
    #[test]
    fn two_windows_of_one_program_are_told_apart() {
        let table = Table::new();
        table.front.set(SECOND_LEDGER);
        let mut state = after_an_action(&table);
        table.front.set(DIALOG_OF_LEDGER);
        assert!(state.look(&table, table.passes(30).time()));
        assert_eq!(table.back_to(SECOND_LEDGER), 1);
        // A third one may have come from either of them.
        table.front.set(SECOND_LEDGER + 1);
        assert!(state.look(&table, table.passes(300).time()));
        assert_eq!(table.given.borrow().len(), 1);
    }

    #[test]
    fn a_window_that_is_brought_to_the_front_on_purpose_stays_there() {
        let table = Table::new();
        let state = after_an_action(&table);
        let front = KeepsFront(Arc::new(Mutex::new(state)));
        assert!(front.is_kept());
        front.let_go();
        table.front.set(LEDGER);
        assert!(!front.is_kept() && !front.0.lock().look(&table, table.time()));
        // The end of an action that was called off brings nothing back either.
        let mut state = State::default();
        let action = state.begin(&table, Some(LEDGER), table.time());
        state.kept = None;
        state.end(action, AFTER_AN_ACTION, table.time());
        state.works_with(&table, action, LEDGER, table.time());
        assert!(state.kept.is_none() && table.given.borrow().is_empty());
    }

    #[test]
    fn the_next_action_does_not_take_the_window_of_the_ai_for_the_persons() {
        let table = Table::new();
        let mut state = after_an_action(&table);
        table.front.set(LEDGER);
        state.begin(&table, Some(LEDGER), table.time());
        assert_eq!(table.back_to(LETTER), 1, "before anything else is done");
        // Also when Windows does not allow it at once, and while there is no window in front.
        table.answer.set(Handed::Refused);
        for front in [LEDGER, 0] {
            table.front.set(front);
            state.begin(&table, Some(LEDGER), table.passes(300).time());
            let person = state.kept.as_ref().and_then(|kept| kept.person);
            assert_eq!(person.map(|person| person.hwnd), Some(LETTER));
        }
        // But a window to which the person has gone is theirs from then on.
        table.person_clicks(LETTER).front.set(DIALOG_OF_LETTER);
        state.begin(&table, Some(LEDGER), table.time());
        let person = state.kept.as_ref().and_then(|kept| kept.person);
        assert_eq!(person.map(|person| person.hwnd), Some(DIALOG_OF_LETTER));
    }

    /// First a picture with the name of the program, then its window.
    #[test]
    fn a_started_program_is_looked_after_until_its_real_window_has_come() {
        let table = Table::new();
        // They click in their own window now and then.
        table.person_clicks(LETTER).passes(400);
        let mut state = State::default();
        let action = state.begin(&table, None, table.time());
        // Nobody knows yet whose window this is.
        table.front.set(LEDGER);
        assert!(state.look(&table, table.passes(900).time()));
        assert!(table.given.borrow().is_empty());
        state.works_with(&table, action, LEDGER, table.time());
        assert_eq!(table.back_to(LETTER), 1, "at once");
        state.end(action, AFTER_A_START, table.time());
        // The AI goes on with the first window meanwhile.
        let next = state.begin(&table, Some(LEDGER), table.passes(1_500).time());
        state.end(next, AFTER_AN_ACTION, table.time());
        table.front.set(SECOND_LEDGER);
        assert!(state.look(&table, table.passes(3_000).time()));
        assert_eq!(table.back_to(LETTER), 2);
        // One that opens no window has nothing that could come forward.
        let mut state = State::default();
        let action = state.begin(&table, None, table.time());
        state.end(action, AFTER_A_START, table.time());
        assert!(!state.look(&table, table.time()));
    }

    /// The program needs three seconds. Meanwhile the person goes on to their mail, comes back
    /// from there, opens a new letter, or stays, and another program shows its first picture.
    #[test]
    fn a_person_who_goes_on_while_a_program_loads_gets_the_front_where_they_are() {
        for (by, gets_it) in [
            ("key", VIEWER),
            ("list", VIEWER),
            ("click", VIEWER),
            ("start", VIEWER),
            ("and back", LETTER),
            ("new letter", SECOND_LETTER),
            ("nothing", LETTER),
        ] {
            let table = Table::new();
            let mut state = State::default();
            let action = state.begin(&table, None, table.time());
            match by {
                "key" | "and back" => {
                    table.person_presses_alt_tab();
                }
                "click" => {
                    table.person_clicks(VIEWER);
                }
                "list" | "start" => {
                    table.front.set(if by == "list" { LIST } else { START });
                    assert!(state.look(&table, table.passes(300).time()));
                }
                _ => {}
            }
            let goes_to = [VIEWER, SECOND_LETTER];
            table.front.set(goes_to[usize::from(by == "new letter")]);
            assert!(state.look(&table, table.passes(30).time()));
            if by == "and back" {
                table.person_clicks(LETTER).front.set(LETTER);
                assert!(state.look(&table, table.passes(200).time()));
            }
            table.front.set(LEDGER);
            assert!(state.look(&table, table.passes(2_500).time()));
            assert!(table.given.borrow().is_empty(), "nobody knows it yet");
            state.works_with(&table, action, LEDGER, table.passes(50).time());
            assert_eq!(*table.given.borrow(), [gets_it], "{by}");
        }
    }

    /// The person has a folder open and the AI opens another one, which is a window of the same
    /// program. It does not pass for one that they have opened.
    #[test]
    fn a_window_that_is_started_in_the_program_of_the_person_is_not_theirs() {
        for theirs in [None, Some(DIALOG_OF_LEDGER)] {
            let table = Table::new();
            table.front.set(LEDGER);
            let mut state = State::default();
            let action = state.begin(&table, None, table.time());
            if let Some(theirs) = theirs {
                table.front.set(theirs);
                assert!(state.look(&table, table.passes(300).time()));
            }
            table.front.set(SECOND_LEDGER);
            assert!(state.look(&table, table.passes(2_500).time()));
            state.works_with(&table, action, SECOND_LEDGER, table.passes(50).time());
            assert_eq!(*table.given.borrow(), [theirs.unwrap_or(LEDGER)]);
        }
    }

    /// What the person did before the program was there cannot have led to its windows, however
    /// late they come.
    #[test]
    fn a_click_before_the_start_has_opened_none_of_its_windows() {
        for (on, before) in [
            (LETTER, 100),
            (LETTER, 1_500),
            (TASKBAR, 100),
            (TASKBAR, 400),
        ] {
            let table = Table::new();
            table.person_clicks(on).passes(before);
            let mut state = State::default();
            let action = state.begin(&table, None, table.time());
            table.front.set(LEDGER);
            state.works_with(&table, action, LEDGER, table.passes(500).time());
            state.end(action, AFTER_A_START, table.time());
            assert_eq!(table.back_to(LETTER), 1, "{on}, {before} ms");
            table.front.set(SECOND_LEDGER);
            assert!(state.look(&table, table.passes(1_200).time()));
            assert_eq!(table.back_to(LETTER), 2, "{on}, {before} ms");
        }
    }

    /// The first program still loads when the AI starts another one, or clicks in one. Its
    /// window must not pass for that of the person.
    #[test]
    fn two_programs_are_looked_after_at_the_same_time() {
        for started in [true, false] {
            let table = Table::new();
            let mut state = State::default();
            let first = state.begin(&table, None, table.time());
            state.works_with(&table, first, LEDGER, table.passes(300).time());
            state.end(first, AFTER_A_START, table.time());
            let next = (!started).then_some(VIEWER);
            let second = state.begin(&table, next, table.passes(200).time());
            state.works_with(&table, second, VIEWER, table.time());
            state.end(second, AFTER_AN_ACTION, table.time());
            for (times, comes) in [(1, SECOND_LEDGER), (2, VIEWER)] {
                table.front.set(comes);
                assert!(state.look(&table, table.passes(400).time()));
                assert_eq!(table.back_to(LETTER), times, "{comes}");
            }
            assert_eq!(table.given.borrow().len(), 2, "nobody else gets it");
            // Each has its own time.
            table.front.set(VIEWER);
            assert!(state.look(&table, table.passes(2_000).time()));
            assert_eq!(table.given.borrow().len(), 2);
            let person = state.kept.as_ref().and_then(|kept| kept.person);
            assert_eq!(person.map(|person| person.hwnd), Some(VIEWER));
        }
    }

    /// Click "Export", and wait for "Finished": it comes after ten seconds.
    #[test]
    fn no_action_is_over_while_the_ai_waits_for_what_it_brings() {
        let table = Table::new();
        let mut state = after_an_action(&table);
        assert!(state.wait_begins());
        assert!(state.look(&table, table.passes(10_000).time()));
        table.front.set(DIALOG_OF_LEDGER);
        assert!(state.look(&table, table.passes(30).time()));
        assert_eq!(table.back_to(LETTER), 1);
        // It has seen the message, and clicks in it a moment later.
        state.wait_ends(table.time());
        assert!(state.look(&table, table.passes(1_000).time()));
        let action = state.begin(&table, Some(LEDGER), table.time());
        state.end(action, AFTER_AN_ACTION, table.time());
        assert!(!state.look(&table, table.passes(2_000).time()));
        // Whoever has done nothing waits for nothing of its own.
        let mut state = State::default();
        assert!(!state.wait_begins());
        state.wait_ends(table.time());
    }

    /// The person had stopped the AI while its text was on the way into another window of their
    /// browser. That window stayed in front, and the next keys of the person went there.
    #[test]
    fn what_was_taken_for_keys_goes_back_also_after_a_stop() {
        let table = Table::new();
        table.front.set(LETTER);
        let mut state = State::default();
        let action = state.begin(&table, Some(SECOND_LETTER), table.time());
        assert!(state.keys_begin(&table, action));
        table.front.set(SECOND_LETTER);
        table.may_act.set(false);
        assert!(state.look(&table, table.passes(30).time()), "keys come");
        state.keys_end(&table, table.passes(100).time());
        assert_eq!(table.back_to(LETTER), 1);
        // After that everything is over.
        table.front.set(SECOND_LETTER);
        assert!(!state.look(&table, table.passes(30).time()));
        assert_eq!(table.back_to(LETTER), 1);
    }

    #[test]
    fn nobody_fights_over_the_front() {
        // A program that insists gets its way after a while.
        let table = Table::new();
        let mut state = State::default();
        state.begin(&table, Some(LEDGER), table.time());
        let mut looks = 0;
        loop {
            table.front.set(LEDGER);
            looks += 1;
            if !state.look(&table, table.passes(30).time()) {
                break;
            }
        }
        assert_eq!(table.back_to(LETTER), MOST_TIMES as usize);
        assert!(looks > 20, "with pauses: {looks}");
        // Another server is at work: it may want this very window in front.
        let table = Table::new();
        let mut state = after_an_action(&table);
        table.front.set(SECOND_LEDGER);
        table.answer.set(Handed::NotOurTurn);
        assert!(!state.look(&table, table.passes(30).time()));
        // The person has stopped the AI.
        let table = Table::new();
        let mut state = after_an_action(&table);
        table.front.set(LEDGER);
        table.may_act.set(false);
        assert!(!state.look(&table, table.passes(30).time()));
        assert!(table.given.borrow().is_empty());
    }
}
