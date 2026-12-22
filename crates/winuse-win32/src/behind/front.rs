//! Gives the person the front back when a program comes forward by itself while it is worked
//! with behind their window.
//!
//! What is remembered for that has one life. It begins with an action in the background, goes
//! with the person when a dialog of their own opens, and it is over
//!
//! * a moment after the action: what comes forward later has other reasons;
//! * when the person goes to another window themselves. Typing does not take them there: who
//!   goes on typing is the one who needs their window back;
//! * when their window is closed, hidden or minimized: they have no use for it any more;
//! * when this server brings a window to the front on purpose, or another one is at work.
//!
//! A thread looks at the front as long as it lives. So it makes no difference what the server
//! does meanwhile: wait, read a file, or nothing at all because the call has been answered.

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
use crate::guards::{is_since, last_input, sent_unseen, switched_since};
use crate::input::INPUT_TAG;
use crate::neighbours::{has_the_turn, take_turn};
use crate::rights::has_more_rights;

/// So long after an action its program may still come forward because of it.
const AFTER_AN_ACTION: Duration = Duration::from_millis(1_500);
/// A program that was just started often shows a small window first, and the one it is about
/// some seconds later.
const AFTER_A_START: Duration = Duration::from_secs(5);
/// What the person types in between goes to the wrong window, so this is short.
const LOOK_EVERY: Duration = Duration::from_millis(30);
/// The front is given back so often for one action, with a longer pause each time. A program
/// that still comes forward would only make the screen flicker.
const MOST_TIMES: u32 = 6;
/// So long after a click or Alt+Tab the window it leads to can come to the front.
const LEADS_THERE_WITHIN: Duration = Duration::from_millis(300);
/// A document that was opened by a double click needs longer, and its window may be one of the
/// very program that is worked with.
const OPENS_WITHIN: Duration = Duration::from_secs(2);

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
    /// one.
    fn was_left(&self, window: Window, tick: u32) -> bool;
    /// Whether a window is only there to get to another one: Start, the search, the list that
    /// Alt+Tab shows.
    fn leads_on(&self, window: Window) -> bool;
    /// Whether the person can go on in it as it is.
    fn can_be_used(&self, window: Window) -> bool;
    fn hand_the_front_to(&self, window: Window) -> Handed;
}

/// What is remembered while the AI works behind the window of the person.
struct Kept {
    person: Option<Window>,
    /// Tick count.
    since: u32,
    /// The window that is worked with, as it was before the action: that may close it. `None`
    /// for a program that has not shown one yet.
    with: Option<Window>,
    /// `None` while the action goes on.
    until: Option<Instant>,
    /// Not before this, whenever the action ends.
    at_least: Instant,
    /// How often the front was given back.
    times: u32,
    next: Instant,
}

impl Kept {
    /// Whether a window has come from the program that is worked with. When the person uses
    /// another window of the same program, only what belongs to the window of the AI has.
    fn comes_from_it(&self, front: Window) -> bool {
        self.with.is_some_and(|with| {
            let same = |window: Window| window.process == with.process && with.process != 0;
            front.main == with.main || (same(front) && !self.person.is_some_and(same))
        })
    }

    /// Whether the person may have gone to the window in front, or opened it.
    fn was_chosen(&self, desk: &impl Desk, front: Window) -> bool {
        let is_it = self.with.is_some_and(|with| with.main == front.main);
        let takes = match is_it {
            true => LEADS_THERE_WITHIN,
            false => OPENS_WITHIN,
        };
        // What they did right before the action has its effect only now.
        let since = self.since.wrapping_sub(takes.as_millis() as u32);
        self.person
            .is_some_and(|person| desk.was_left(person, since))
    }

    /// Look at the front, and give it back when it has to be. False when this is over.
    fn look(&mut self, desk: &impl Desk, now: Instant) -> bool {
        if self.until.is_some_and(|until| now >= until) || !desk.goes_on() {
            return false;
        }
        let Some(front) = desk.front() else {
            return true;
        };
        if self.person.is_some_and(|person| person.hwnd == front.hwnd) {
            return true;
        }
        if desk.leads_on(front) {
            return false;
        }
        let Some(with) = self.with else {
            // Nobody can tell yet whose window it is.
            return true;
        };
        if self.was_chosen(desk, front) {
            return false;
        }
        if !self.comes_from_it(front) {
            self.person = Some(front);
            return true;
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
            Handed::Over => self.since = desk.now(),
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
    /// The action it is about. One that was called off can still be running when the next one
    /// begins, and has nothing more to say then.
    action: u64,
    /// The thread is there.
    looked_after: bool,
}

impl State {
    /// An action begins, on window `with` when that is known.
    fn begin(&mut self, desk: &impl Desk, with: Option<isize>, now: Instant) -> u64 {
        // What the one before it has brought forward goes back first: it must not pass for the
        // window of the person.
        let earlier = self.kept.take();
        let earlier = earlier.and_then(|mut kept| kept.look(desk, now).then_some(kept));
        let front = desk.front();
        let person = match &earlier {
            Some(kept) if front.is_none_or(|front| kept.comes_from_it(front)) => kept.person,
            _ => front,
        };
        let with = with.map(|hwnd| desk.window(hwnd));
        let same = |kept: &Kept| kept.with.map(|w| w.process) == with.map(|w| w.process);
        self.action += 1;
        self.kept = (!person.is_some_and(|person| desk.leads_on(person))).then(|| Kept {
            person,
            since: desk.now(),
            with,
            until: None,
            at_least: earlier.filter(same).map_or(now, |kept| kept.at_least),
            times: 0,
            next: now,
        });
        self.action
    }

    fn of(&mut self, action: u64) -> Option<&mut Kept> {
        self.kept.as_mut().filter(|_| self.action == action)
    }

    /// A program that was started has shown a window.
    fn works_with(&mut self, desk: &impl Desk, action: u64, hwnd: isize, now: Instant) {
        if let Some(kept) = self.of(action) {
            kept.with = Some(desk.window(hwnd));
            self.look(desk, now);
        }
    }

    /// The action has ended.
    fn end(&mut self, action: u64, after: Duration, now: Instant) {
        let Some(kept) = self.of(action) else {
            return;
        };
        if kept.with.is_none() {
            // It has opened no window, so nobody could tell what comes from it.
            self.kept = None;
            return;
        }
        let until = (now + after).max(kept.at_least);
        (kept.at_least, kept.until) = (until, Some(until));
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

impl Drop for WorksBehind {
    fn drop(&mut self) {
        let mut state = self.front.0.lock();
        state.end(self.action, self.after, Instant::now());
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

    fn was_left(&self, window: Window, tick: u32) -> bool {
        // Windows shows the guard nothing of what a person does in a window with more rights.
        // Then, and where there is no guard, any input may have taken them somewhere else.
        let watched = (!has_more_rights(window.hwnd)).then(|| switched_since(tick));
        watched
            .flatten()
            .unwrap_or_else(|| last_input().is_some_and(|last| is_since(last, tick)))
    }

    fn leads_on(&self, window: Window) -> bool {
        matches!(
            class_of(window.hwnd).as_str(),
            // Start, the search and the panels next to the clock. The window of an app from the
            // Store has another class, also when it is in front.
            "Windows.UI.Core.CoreWindow"
                // Alt+Tab and Win+Tab, in all their versions.
                | "XamlExplorerHostIslandWindow"
                | "MultitaskingViewFrame"
                | "TaskSwitcherWnd"
                | "ForegroundStaging"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
        )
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
    /// The AI works with a window of process 2.
    const LEDGER: isize = 20;
    const DIALOG_OF_LEDGER: isize = 21;
    /// Another window of the same program.
    const SECOND_LEDGER: isize = 25;
    const START: isize = 90;

    /// A desktop that does what a test says.
    struct Table {
        front: Cell<isize>,
        /// Hidden or minimized.
        unusable: Cell<isize>,
        closed: Cell<isize>,
        /// When the person last went to another window.
        switched: Cell<u32>,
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

        /// The person clicks, or presses Alt+Tab.
        fn person_clicks(&self) -> &Self {
            self.passes(1);
            self.switched.set(self.tick.get());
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

        fn was_left(&self, _: Window, tick: u32) -> bool {
            self.switched.get() >= tick
        }

        fn leads_on(&self, window: Window) -> bool {
            window.hwnd == START
        }

        fn can_be_used(&self, window: Window) -> bool {
            window.hwnd != self.unusable.get()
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

    #[test]
    fn a_person_who_goes_to_the_window_of_the_ai_stays_there() {
        let table = Table::new();
        let mut state = after_an_action(&table);
        table.person_clicks().front.set(LEDGER);
        assert!(!state.look(&table, table.passes(30).time()));
        // The action has begun between the click and what it led to.
        let table = Table::new();
        table.person_clicks().passes(100);
        let mut state = after_an_action(&table);
        table.front.set(LEDGER);
        assert!(!state.look(&table, table.passes(30).time()));
        // By way of Start, where nobody has seen what they chose.
        let table = Table::new();
        let mut state = after_an_action(&table);
        table.front.set(START);
        assert!(!state.look(&table, table.passes(30).time()));
        table.front.set(LEDGER);
        assert!(!state.look(&table, table.passes(30).time()));
        assert_eq!(table.back_to(LETTER), 0);
        // They are in it when the action begins.
        let table = Table::new();
        table.front.set(LEDGER);
        let mut state = after_an_action(&table);
        table.front.set(DIALOG_OF_LEDGER);
        state.look(&table, table.passes(30).time());
        assert!(table.given.borrow().is_empty());
    }

    /// A workbook that is opened by a double click comes after a second or more, in a new window
    /// of the program in which the AI works. A click in their own window is no reason for its
    /// other window to come.
    #[test]
    fn a_document_that_the_person_opens_stays_in_front() {
        for (comes, back) in [(SECOND_LEDGER, 0), (DIALOG_OF_LEDGER, 1)] {
            let table = Table::new();
            table.person_clicks().passes(900);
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
        table.person_clicks().front.set(DIALOG_OF_LETTER);
        state.begin(&table, Some(LEDGER), table.time());
        let person = state.kept.as_ref().and_then(|kept| kept.person);
        assert_eq!(person.map(|person| person.hwnd), Some(DIALOG_OF_LETTER));
    }

    /// First a picture with the name of the program, then its window.
    #[test]
    fn a_started_program_is_looked_after_until_its_real_window_has_come() {
        let table = Table::new();
        // They click in their own window now and then.
        table.person_clicks().passes(400);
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
        let action = state.begin(&table, None, table.time());
        state.end(action, AFTER_A_START, table.time());
        assert!(!state.look(&table, table.time()));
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
