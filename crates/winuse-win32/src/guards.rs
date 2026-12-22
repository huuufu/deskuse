use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[cfg(windows)]
use winuse_common::StopKeys;
use winuse_common::{spawn_vital, ControlGuardConfig, EngineState, RuntimeState};

#[cfg(windows)]
use {
    crate::dpi::{
        foreground_window, main_window_of, pid_of, read_window_class, top_level_window_at,
    },
    crate::input::{
        aimed_by_this_server, from_a_server, release_all_modifiers, release_held_input,
    },
    crate::neighbours::{is_a_server, Street},
    crate::overlay::start_live_overlay,
    crate::rights::window_out_of_reach,
    crate::stop_keys::{self, KeyHolder},
    crate::takeover::{Act, Aim, Echoes, HandOnMouse, Lost},
    parking_lot::Mutex,
    std::cell::RefCell,
    std::sync::OnceLock,
    std::time::Instant,
    windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    windows::Win32::System::LibraryLoader::GetModuleHandleW,
    windows::Win32::System::SystemInformation::GetTickCount,
    windows::Win32::System::Threading::GetCurrentThreadId,
    windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetDoubleClickTime, GetLastInputInfo, LASTINPUTINFO, VIRTUAL_KEY,
        VK_CANCEL, VK_CONTROL, VK_ESCAPE, VK_F12, VK_LMENU, VK_LWIN, VK_MENU, VK_PAUSE, VK_RMENU,
        VK_RWIN, VK_TAB,
    },
    windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetCursorPos, GetSystemMetrics, GetWindowLongW,
        GetWindowThreadProcessId, KillTimer, PeekMessageW, PostThreadMessageW, SetTimer,
        SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, GWL_EXSTYLE, HHOOK,
        KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, SM_REMOTESESSION, WH_KEYBOARD_LL,
        WH_MOUSE_LL, WM_APP, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
        WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN,
        WM_RBUTTONUP, WM_SYSKEYDOWN, WM_TIMER, WM_XBUTTONDOWN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    },
};

#[cfg(windows)]
const LLMHF_INJECTED: u32 = 0x0000_0001;
#[cfg(windows)]
const LLKHF_INJECTED: u32 = 0x0000_0010;
#[cfg(windows)]
const LLKHF_ALTDOWN: u32 = 0x0000_0020;
/// While the hooks are there, the guard looks whether control returns to the AI this often.
#[cfg(windows)]
const TICK_MS: u32 = 1_000;
/// So many ticks between two checks of the hooks, and how much newer than their last event the
/// last input of the desktop has to be before they count as gone.
#[cfg(windows)]
const HOOK_CHECK_TICKS: u32 = 10;
#[cfg(windows)]
const HOOK_DEAF_MS: i32 = 2_000;

/// The hooks are taken out when the AI has not used the desktop for this long.
#[cfg(windows)]
const HOOKS_REST: Duration = Duration::from_secs(60);
/// Asks the guard thread to listen again.
#[cfg(windows)]
const WAKE: u32 = WM_APP + 1;
/// A hook has seen the keys of the emergency stop.
#[cfg(windows)]
const STOP_KEYS_PRESSED: u32 = WM_APP + 2;

/// Handle to the background guard thread: emergency-stop hotkeys and the hooks that notice a
/// person at the mouse or the keyboard.
pub struct DesktopGuardHandle {
    stop_flag: Arc<AtomicBool>,
    thread_id: Arc<AtomicU32>,
}

impl DesktopGuardHandle {
    /// Start the guards:
    /// 1. Global emergency-stop hotkeys (`Ctrl+Alt+F12`, `Ctrl+Alt+Pause`)
    /// 2. Physical mouse and keyboard hooks: the AI lets go when a person takes over
    ///    (`USER_CONTROL`); input sent with SendInput is not a person
    /// 3. The live overlay, which shows what the AI is doing (`overlay`)
    pub fn start(runtime: Arc<RuntimeState>, cfg: ControlGuardConfig) -> Self {
        let handle = Self {
            stop_flag: Arc::new(AtomicBool::new(false)),
            thread_id: Arc::new(AtomicU32::new(0)),
        };
        apply_live_settings(&runtime, &cfg);
        // The status API and the banner read this; the hotkey result follows from the thread.
        runtime.mark_guards_enabled();
        #[cfg(not(windows))]
        runtime.install_stop_keys(Default::default);

        #[cfg(windows)]
        {
            let _ = HOOK_RUNTIME.set(Arc::clone(&runtime));
            runtime.install_neighbours(Street::of_this_desktop());
            STOP_KEYS.store(cfg.enable_global_hotkey, Ordering::Release);
            let stop_flag = Arc::clone(&handle.stop_flag);
            let thread_id = Arc::clone(&handle.thread_id);
            if cfg.enable_human_yield {
                let thread_id = Arc::clone(&handle.thread_id);
                runtime.install_guard_waker(move || post_to(&thread_id, WAKE));
            }
            let _ = spawn_vital("winuse-win32-guards", move || {
                run_win32_guard_loop(&runtime, &cfg, &stop_flag, &thread_id);
            });
        }
        handle
    }

    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::Release);
        // The thread waits for a message and then looks at the flag.
        #[cfg(windows)]
        post_to(&self.thread_id, WM_QUIT);
    }
}

#[cfg(windows)]
fn post_to(thread_id: &AtomicU32, message: u32) {
    let thread = thread_id.load(Ordering::Acquire);
    if thread != 0 {
        // SAFETY: only posts a message.
        unsafe {
            let _ = PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0));
        }
    }
}

impl Drop for DesktopGuardHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Put the settings in force that can change while the server runs: whether the AI may touch
/// anything, whether it leaves windows where they are, whose input interrupts it, the wait before
/// control returns by itself, and what the overlay draws. The hooks and the hotkeys are set up
/// once, when the guards start.
pub fn apply_live_settings(runtime: &Arc<RuntimeState>, cfg: &ControlGuardConfig) {
    runtime.set_look_only(cfg.look_only);
    runtime.set_prefers_background(cfg.prefer_background);
    runtime.set_resume_after_idle(resume_after_idle(cfg));
    #[cfg(windows)]
    {
        COUNT_REMOTE.store(cfg.count_remote_input, Ordering::Release);
        start_live_overlay(runtime, cfg);
    }
}

/// How long the person has to be idle before a pause caused by their input ends by itself.
/// Only with the status pill, which counts the seconds down: control must not come back to
/// the AI unannounced.
fn resume_after_idle(cfg: &ControlGuardConfig) -> Option<Duration> {
    let seconds = cfg.resume_after_idle_sec;
    (cfg.enable_human_yield && cfg.overlay.status && seconds > 0)
        .then(|| Duration::from_secs(u64::from(seconds)))
}

#[cfg(windows)]
static HOOK_RUNTIME: OnceLock<Arc<RuntimeState>> = OnceLock::new();
/// Tick count of the last event a hook has seen.
#[cfg(windows)]
static LAST_HOOK_EVENT: AtomicU32 = AtomicU32::new(0);
/// Tick count of the last key that was pressed, and by no server.
#[cfg(windows)]
static LAST_KEY: AtomicU32 = AtomicU32::new(0);
#[cfg(windows)]
static ECHOES: Mutex<Echoes> = Mutex::new(Echoes::new());
/// Input of other programs counts like the person's (`count_remote_input`).
#[cfg(windows)]
static COUNT_REMOTE: AtomicBool = AtomicBool::new(false);
/// Tick count of the last key of the server itself that a hook has seen, and how long after
/// it a key of another program is taken for the same one: a program that gives keys another
/// meaning sends them once more.
#[cfg(windows)]
static LAST_OWN_KEY: AtomicU32 = AtomicU32::new(0);
#[cfg(windows)]
const KEY_ECHO_MS: u32 = 60;

/// The hooks look for the keys of the emergency stop as well (`enable_global_hotkey`).
#[cfg(windows)]
static STOP_KEYS: AtomicBool = AtomicBool::new(false);

#[cfg(windows)]
fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: reads the state of a key.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

/// Whether this key makes Ctrl+Alt+F12 or Ctrl+Alt+Pause complete.
#[cfg(windows)]
fn completes_the_stop_keys(key: u32) -> bool {
    [VK_F12, VK_PAUSE, VK_CANCEL]
        .iter()
        .any(|k| u32::from(k.0) == key)
        && is_down(VK_CONTROL)
        && is_down(VK_MENU)
}

/// Whose input a hook sees.
#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum From {
    Person,
    /// Another program, on behalf of a person as the settings say.
    Remote,
    /// A server of this program, or another program whose input does not count.
    Machine,
}

#[cfg(windows)]
impl From {
    /// The tag alone tells the input of a server. Whether one is sending something at this very
    /// moment says nothing: a person, or an echo, can come in between.
    fn of(injected: bool, tag: usize) -> Self {
        let count_remote = COUNT_REMOTE.load(Ordering::Acquire);
        if from_a_server(tag) {
            Self::Machine
        } else if !injected {
            Self::Person
        } else if count_remote {
            Self::Remote
        } else {
            Self::Machine
        }
    }
}

#[cfg(windows)]
thread_local! {
    /// The hooks run on the guard thread only.
    static HAND: RefCell<HandOnMouse> = RefCell::default();
    static WAY_OUT: RefCell<WayOut> = RefCell::default();
}

/// Milliseconds on a clock of this process.
#[cfg(windows)]
fn now_ms() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1_000.0
}

/// The server put the pointer here without an input event (`SetCursorPos`).
#[cfg(windows)]
pub(crate) fn pointer_placed(x: i32, y: i32) {
    ECHOES.lock().placed(x, y, now_ms());
}

/// Where the button or the wheel belongs that the server is using.
#[cfg(windows)]
static AIM: Mutex<Aim> = Mutex::new(Aim::NOTHING);

/// Send something for one place. Tells what has come somewhere else: the hook has kept it from
/// every program, and it has to be sent again. Without hooks nobody can tell.
#[cfg(windows)]
pub(crate) fn aimed_at<E>(
    place: (i32, i32),
    send: impl FnOnce() -> Result<(), E>,
) -> Result<Lost, E> {
    *AIM.lock() = Aim::at(place);
    // SendInput returns when the hook has seen all of it.
    let sent = send();
    let aim = std::mem::replace(&mut *AIM.lock(), Aim::NOTHING);
    sent.map(|()| aim.lost)
}

#[cfg(windows)]
#[derive(Default)]
struct Hooks {
    mouse: HHOOK,
    keyboard: HHOOK,
}

#[cfg(windows)]
impl Hooks {
    fn install() -> Self {
        // SAFETY: the hook procedures are functions of this module and live as long as it;
        // the calling thread runs a message loop, which low-level hooks need.
        let hooks = unsafe {
            LAST_HOOK_EVENT.store(GetTickCount(), Ordering::Release);
            // Somebody has put the pointer where it is: maybe another server, whose echo is
            // still to come.
            let mut at = POINT::default();
            if GetCursorPos(&mut at).is_ok() {
                pointer_placed(at.x, at.y);
            }
            // Nobody has seen what was pressed before. Whoever holds Alt may be choosing a
            // window.
            let list_is_open = is_down(VK_MENU);
            WAY_OUT.with_borrow_mut(|way| *way = WayOut { list_is_open });
            let module = GetModuleHandleW(None).unwrap_or_default();
            Self {
                mouse: SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_ll_proc), module, 0)
                    .unwrap_or_default(),
                keyboard: SetWindowsHookExW(WH_KEYBOARD_LL, Some(kbd_ll_proc), module, 0)
                    .unwrap_or_default(),
            }
        };
        tracing::debug!(
            "Human-yield LL hooks active: mouse={}, keyboard={}",
            !hooks.mouse.is_invalid(),
            !hooks.keyboard.is_invalid()
        );
        hooks
    }

    /// Windows removes a low-level hook without telling anybody when it answers too slowly a
    /// few times, for example while the PC wakes up. There was input that they did not see
    /// then.
    fn deaf(&self) -> bool {
        let seen = LAST_HOOK_EVENT.load(Ordering::Acquire);
        last_input().is_some_and(|last| last.wrapping_sub(seen) as i32 > HOOK_DEAF_MS)
    }
}

/// Tick count of the last key by which a person goes to another window: Alt+Tab, the Windows
/// key. Typing does not count.
#[cfg(windows)]
static LAST_SWITCH: AtomicU32 = AtomicU32::new(0);

/// What a person has clicked lately. A click in the window they are in leads nowhere, unless it
/// is the second one of a double click: that opens a document.
#[cfg(windows)]
static CLICKS: Mutex<Clicks> = Mutex::new(Clicks([None; 6]));

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Click {
    /// Tick count.
    at: u32,
    point: (i32, i32),
    /// The main window of the one that got it.
    window: isize,
    process: u32,
    left: bool,
    opens: bool,
}

/// The newest one comes first.
#[cfg(windows)]
#[derive(Debug, Clone, Copy)]
struct Clicks([Option<Click>; 6]);

#[cfg(windows)]
impl Clicks {
    /// `within`: so many milliseconds are between the two of a double click.
    fn add(&mut self, mut click: Click, within: u32) {
        let near = |a: i32, b: i32| (a - b).abs() <= 4;
        click.opens = self.0[0].is_some_and(|last| {
            click.left
                && last.left
                && !last.opens
                && last.window == click.window
                && click.at.wrapping_sub(last.at) <= within
                && near(last.point.0, click.point.0)
                && near(last.point.1, click.point.1)
        });
        self.0.rotate_right(1);
        self.0[0] = Some(click);
    }

    /// Whether one since `tick` may have led out of the main window `from`. What came before the
    /// last click in it has led there. `may_open`: the second half of a double click counts, too.
    /// Those on windows of a server lead nowhere: they answer a question of it.
    fn led_out_of(
        &self,
        from: isize,
        tick: u32,
        may_open: bool,
        of_a_server: impl Fn(u32) -> bool,
    ) -> bool {
        let since = self.0.iter().flatten().take_while(|c| is_since(c.at, tick));
        for click in since.filter(|c| !of_a_server(c.process)) {
            if click.window != from {
                return true;
            }
            if !click.opens {
                return false;
            }
            if may_open {
                return true;
            }
        }
        false
    }

    /// Whether the person has clicked in this window after `tick`.
    fn came_back_to(&self, window: isize, tick: u32) -> bool {
        let mut there = self.0.iter().flatten().filter(|c| c.window == window);
        there.any(|c| c.at != tick && is_since(c.at, tick))
    }
}

/// Finds the keys by which a person goes to another window.
#[cfg(windows)]
#[derive(Debug, Default)]
struct WayOut {
    /// The list of windows is open. It leads to one of them when Alt is let go, which can be
    /// long after Tab was pressed.
    list_is_open: bool,
}

#[cfg(windows)]
impl WayOut {
    /// Whether the person may be in another window after this key. `with_alt`, `with_windows`:
    /// these keys are held.
    fn leads_out(
        &mut self,
        key: VIRTUAL_KEY,
        goes_down: bool,
        with_alt: bool,
        with_windows: impl FnOnce() -> bool,
    ) -> bool {
        match key {
            // Start opens when it goes up.
            VK_LWIN | VK_RWIN => true,
            VK_MENU | VK_LMENU | VK_RMENU if !goes_down => std::mem::take(&mut self.list_is_open),
            VK_TAB | VK_ESCAPE if goes_down && with_alt => {
                self.list_is_open = true;
                true
            }
            // Win+1, Win+Tab.
            _ => goes_down && with_windows(),
        }
    }
}

/// Whether somebody may have gone from the main window `from` to another one since `tick`, or,
/// with `may_open`, have opened one there. `None` when nobody watches.
#[cfg(windows)]
pub(crate) fn left_since(from: isize, tick: u32, may_open: bool) -> Option<bool> {
    let watched = HOOK_RUNTIME.get().is_some_and(|rt| rt.guards_are_awake());
    let last = LAST_SWITCH.load(Ordering::Acquire);
    watched.then(|| {
        // The hook must not wait for what comes now.
        let clicks = *CLICKS.lock();
        let by_key = last != 0 && is_since(last, tick) && !clicks.came_back_to(from, last);
        let of_a_server = |process| process == std::process::id() || is_a_server(process);
        by_key || clicks.led_out_of(from, tick, may_open, of_a_server)
    })
}

/// Tick count of the last key that was pressed on this desktop, and by no server.
#[cfg(windows)]
pub(crate) fn last_key() -> Option<u32> {
    Some(LAST_KEY.load(Ordering::Acquire)).filter(|&at| at != 0)
}

/// Whether tick count `last` is not before `tick`. The count starts again every 49 days.
#[cfg(windows)]
pub(crate) fn is_since(last: u32, tick: u32) -> bool {
    last.wrapping_sub(tick) < u32::MAX / 2
}

/// Tick count of the last input of this desktop, whoever it is from.
#[cfg(windows)]
pub(crate) fn last_input() -> Option<u32> {
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: fills in the structure.
    unsafe { GetLastInputInfo(&mut last) }
        .as_bool()
        .then_some(last.dwTime)
}

/// How long ago the last input of this desktop was, whoever it is from: also from a program for
/// remote control, and what a window with more rights got. `None` when Windows does not say.
#[cfg(windows)]
pub fn since_last_input() -> Option<std::time::Duration> {
    // SAFETY: a plain call.
    let now = unsafe { GetTickCount() };
    let ms = now.wrapping_sub(last_input()?);
    Some(std::time::Duration::from_millis(u64::from(ms)))
}

/// This server has sent something that no hook gets to see. That is no sign that they are gone.
#[cfg(windows)]
pub(crate) fn sent_unseen() {
    // SAFETY: a plain call.
    LAST_HOOK_EVENT.store(unsafe { GetTickCount() }, Ordering::Release);
}

#[cfg(windows)]
impl Drop for Hooks {
    fn drop(&mut self) {
        for hook in [self.mouse, self.keyboard] {
            if !hook.is_invalid() {
                // SAFETY: installed by this thread and removed once.
                unsafe {
                    let _ = UnhookWindowsHookEx(hook);
                }
            }
        }
    }
}

#[cfg(windows)]
fn run_win32_guard_loop(
    runtime: &Arc<RuntimeState>,
    cfg: &ControlGuardConfig,
    stop_flag: &AtomicBool,
    thread_id: &AtomicU32,
) {
    // SAFETY: plain Win32 calls on objects of this thread; `msg` is valid for every call.
    unsafe {
        let mut msg = MSG::default();
        // Makes the message queue, so that nothing that is posted from now on gets lost.
        let _ = PeekMessageW(&mut msg, HWND::default(), WM_APP, WM_APP, PM_NOREMOVE);
        thread_id.store(GetCurrentThreadId(), Ordering::Release);
        let _letterbox = Street::of_this_desktop().move_in(runtime);
        let mut keys = KeyHolder::new(cfg.enable_global_hotkey);
        // The hooks look for the keys, too, whoever has them.
        let seen_at_work = cfg.enable_global_hotkey && cfg.enable_human_yield;
        runtime.install_stop_keys(move || {
            let (f12, pause) = stop_keys::work_now();
            StopKeys {
                f12,
                pause,
                seen_at_work,
            }
        });

        // The hooks see every mouse movement of the whole PC and pass it on. They are there
        // only while the AI works.
        let mut hooks: Option<Hooks> = None;
        let mut check = 0;
        let mut ticks = 0u32;
        let idle = || {
            let last = last_input().map_or(0, |last| GetTickCount().wrapping_sub(last));
            Duration::from_millis(u64::from(last))
        };
        while !stop_flag.load(Ordering::Acquire) {
            if !keys.next_message(&mut msg) {
                break;
            }
            let id = msg.wParam.0;
            if KeyHolder::were_pressed(&msg) || msg.message == STOP_KEYS_PRESSED {
                // Nothing may stand between the keys and the stop, not even a log line.
                release_held_input();
                release_all_modifiers();
                runtime.stop_everywhere("Global hardware hotkey Ctrl+Alt+F12/Pause");
                tracing::warn!("HARDWARE EMERGENCY STOP TRIGGERED");
            } else if msg.message == WAKE {
                let idle = idle();
                if hooks.is_none() {
                    hooks = Some(Hooks::install());
                    check = SetTimer(HWND::default(), 0, TICK_MS, None);
                }
                runtime.guards_woke_up(idle);
            } else if msg.message == WM_TIMER && id == check && hooks.is_some() {
                ticks = ticks.wrapping_add(1);
                let paused = runtime.state() == EngineState::UserYielded;
                // Windows does not show the hooks what a person does in a window of a program
                // with administrator rights.
                let unseen = paused && window_out_of_reach().is_some();
                if unseen {
                    runtime.note_unseen_input(idle());
                }
                // The overlay does this too, but only as long as it shows something.
                runtime.resume_if_idle();
                if unseen || !ticks.is_multiple_of(HOOK_CHECK_TICKS) {
                    // Nothing to check.
                } else if runtime.guards_may_sleep(HOOKS_REST) {
                    hooks = None;
                    let _ = KillTimer(HWND::default(), check);
                } else if hooks.as_ref().is_some_and(Hooks::deaf) {
                    tracing::warn!("Windows had removed the input hooks; installing them again");
                    // The old ones first: two sets would count everything twice.
                    drop(hooks.take());
                    hooks = Some(Hooks::install());
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        drop(hooks);
    }
}

/// A person pressed a key, clicked, scrolled or moved the mouse.
///
/// What the server holds down (the button of a drag) is let go at once. The modifier keys of
/// the person are left alone: releasing them here would take Ctrl and Alt out of their
/// Ctrl+Alt+F12 while they press it.
#[cfg(windows)]
fn person_acted(runtime: &RuntimeState, from: From, what: &str) {
    if from == From::Person {
        runtime.record_human_input_timestamp();
    }
    if runtime.is_control_active() {
        release_held_input();
    }
    match from {
        From::Person => runtime.notify_physical_human_input(what),
        From::Remote => runtime.notify_remote_input(what),
        From::Machine => {}
    }
}

#[cfg(windows)]
unsafe extern "system" fn mouse_ll_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        LAST_HOOK_EVENT.store(GetTickCount(), Ordering::Release);
        if let Some(runtime) = HOOK_RUNTIME.get() {
            let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            if on_mouse(runtime, wparam.0 as u32, info) == Verdict::Drop {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

#[cfg(windows)]
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    PassOn,
    /// The event never happens for the programs on the desktop.
    Drop,
}

#[cfg(windows)]
fn on_mouse(runtime: &RuntimeState, msg: u32, info: &MSLLHOOKSTRUCT) -> Verdict {
    let (x, y, now) = (info.pt.x, info.pt.y, now_ms());
    let pressed = matches!(
        msg,
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
    );
    if pressed && !from_a_server(info.dwExtraInfo) {
        let window = window_of_click((x, y));
        let click = Click {
            at: LAST_HOOK_EVENT.load(Ordering::Acquire),
            point: (x, y),
            window,
            process: pid_of(window),
            left: msg == WM_LBUTTONDOWN,
            opens: false,
        };
        // SAFETY: a plain call.
        CLICKS.lock().add(click, unsafe { GetDoubleClickTime() });
    }
    let from = From::of(info.flags & LLMHF_INJECTED != 0, info.dwExtraInfo);
    let verdict = judge(runtime, msg, info, (x, y, now), from);
    // Windows takes a button to where the pointer is. So nobody moves it away while one is on
    // its way: a hand on the mouse loses one small step.
    if msg == WM_MOUSEMOVE && !AIM.lock().lets_move(x, y) {
        return Verdict::Drop;
    }
    verdict
}

/// The main window that a click at a point is meant for. A context menu and the open list of a
/// field are windows of their own that belong to none, as far as Windows says.
#[cfg(windows)]
fn window_of_click(point: (i32, i32)) -> isize {
    let there = top_level_window_at(point);
    let front = foreground_window();
    match is_part_of_front(there, front) {
        true => main_window_of(front),
        false => main_window_of(there),
    }
}

/// Whether a window is a menu, a list or a panel that the window in front has opened.
#[cfg(windows)]
fn is_part_of_front(window: isize, front: isize) -> bool {
    let handle = |hwnd: isize| HWND(hwnd as *mut std::ffi::c_void);
    if window == 0 || front == 0 {
        return false;
    }
    // SAFETY: plain calls; a window that is gone has no class, no thread and no style.
    unsafe {
        let class = read_window_class(handle(window));
        let style = GetWindowLongW(handle(window), GWL_EXSTYLE) as u32;
        let takes_no_focus = style & (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) != 0;
        let thread = GetWindowThreadProcessId(handle(window), None);
        matches!(class.as_str(), "#32768" | "ComboLBox")
            || (takes_no_focus
                && thread != 0
                && thread == GetWindowThreadProcessId(handle(front), None))
    }
}

/// What becomes of a mouse event, and what it says about the person.
#[cfg(windows)]
fn judge(
    runtime: &RuntimeState,
    msg: u32,
    info: &MSLLHOOKSTRUCT,
    (x, y, now): (i32, i32, f64),
    from: From,
) -> Verdict {
    if from == From::Machine {
        let act = match msg {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => Some(Act::Press),
            WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => Some(Act::Release),
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => Some(Act::Notch),
            _ => None,
        };
        if let Some(act) = act.filter(|_| aimed_by_this_server(info.dwExtraInfo)) {
            if !AIM.lock().lets_pass(act, x, y) {
                return Verdict::Drop;
            }
        }
        ECHOES.lock().placed(x, y, now);
        return Verdict::PassOn;
    }
    match msg {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
            person_acted(runtime, from, "physical mouse button click");
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => person_acted(runtime, from, "physical mouse wheel"),
        WM_MOUSEMOVE => {
            // The event says where the pointer is going; the pointer itself has not moved yet.
            let mut at = POINT::default();
            // SAFETY: fills in the point; reading a system metric.
            let (known, remote) = unsafe {
                (
                    GetCursorPos(&mut at).is_ok(),
                    GetSystemMetrics(SM_REMOTESESSION) != 0,
                )
            };
            if !known {
                return Verdict::PassOn;
            }
            let (dx, dy) = (x - at.x, y - at.y);
            if remote && ECHOES.lock().is_echo(x, y, now) {
                // It would pull the pointer back to where it was a moment ago, out of the
                // middle of a drag. A hand on its way there is let through.
                let hand_moves = HAND.with_borrow(|hand| hand.is_moving(now));
                return if Echoes::pulls(dx, dy) && !hand_moves {
                    Verdict::Drop
                } else {
                    Verdict::PassOn
                };
            }
            let by_a_client = remote || from == From::Remote;
            let moved = HAND.with_borrow_mut(|hand| hand.step(dx, dy, now, by_a_client));
            if moved {
                person_acted(runtime, from, "physical mouse movement");
            }
        }
        _ => {}
    }
    Verdict::PassOn
}

#[cfg(windows)]
unsafe extern "system" fn kbd_ll_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        LAST_HOOK_EVENT.store(GetTickCount(), Ordering::Release);
        let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let pressed = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if !from_a_server(info.dwExtraInfo) {
            if pressed {
                LAST_KEY.store(LAST_HOOK_EVENT.load(Ordering::Acquire), Ordering::Release);
            }
            let key = VIRTUAL_KEY(info.vkCode as u16);
            let with_alt = info.flags.0 & LLKHF_ALTDOWN != 0;
            let with_windows = || is_down(VK_LWIN) || is_down(VK_RWIN);
            let way = |way: &mut WayOut| way.leads_out(key, pressed, with_alt, with_windows);
            if WAY_OUT.with_borrow_mut(way) {
                LAST_SWITCH.store(LAST_HOOK_EVENT.load(Ordering::Acquire), Ordering::Release);
            }
        }
        if let (true, Some(runtime)) = (pressed, HOOK_RUNTIME.get()) {
            let injected = info.flags.0 & LLKHF_INJECTED != 0;
            let now = GetTickCount();
            // Whoever presses these, stopping is right. Only the keys of a server do not count.
            if STOP_KEYS.load(Ordering::Acquire)
                && !from_a_server(info.dwExtraInfo)
                && completes_the_stop_keys(info.vkCode)
            {
                // Not here: a hook that takes its time is removed.
                let _ = PostThreadMessageW(
                    GetCurrentThreadId(),
                    STOP_KEYS_PRESSED,
                    WPARAM(0),
                    LPARAM(0),
                );
                return CallNextHookEx(HHOOK::default(), code, wparam, lparam);
            }
            match From::of(injected, info.dwExtraInfo) {
                From::Machine => LAST_OWN_KEY.store(now, Ordering::Release),
                From::Remote
                    if now.wrapping_sub(LAST_OWN_KEY.load(Ordering::Acquire)) < KEY_ECHO_MS => {}
                from => person_acted(runtime, from, "physical keyboard press"),
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Somebody who goes on typing has not gone to another window.
    #[cfg(windows)]
    #[test]
    fn only_what_leads_to_another_window_counts_as_a_switch() {
        let mut way = WayOut::default();
        let mut leads = |key, down, alt, win| way.leads_out(key, down, alt, || win);
        let a = VIRTUAL_KEY(b'A'.into());
        assert!(!leads(VK_TAB, true, false, false) && !leads(a, true, false, false));
        // Alt+A is a menu, and AltGr types a sign.
        assert!(!leads(a, true, true, false) && !leads(VK_LMENU, false, false, false));
        assert!(!leads(VK_RMENU, true, true, false) && !leads(VK_RMENU, false, false, false));
        // Win, and what is pressed with it.
        assert!(leads(VK_LWIN, true, false, true) && leads(VK_LWIN, false, false, false));
        assert!(leads(VIRTUAL_KEY(b'1'.into()), true, false, true));
        assert!(!leads(VIRTUAL_KEY(b'1'.into()), false, false, true));
        // The list of windows, which leads there when Alt is let go.
        assert!(leads(VK_TAB, true, true, false) && !leads(VK_TAB, false, true, false));
        assert!(leads(VK_LMENU, false, false, false));
        assert!(!leads(VK_LMENU, false, false, false), "once");
    }

    /// The person clicks in window 1 all the time, and answers a question of server 9.
    #[cfg(windows)]
    #[test]
    fn a_click_leads_out_of_a_window_when_it_is_outside_or_opens_something() {
        let mut clicks = Clicks([None; 6]);
        let mut click = |at: u32, window: isize, x: i32, left: bool| {
            let click = Click {
                at,
                point: (x, 50),
                window,
                process: window as u32,
                left,
                opens: false,
            };
            clicks.add(click, 500);
            let since = |tick| clicks.led_out_of(1, tick, true, |process| process == 9);
            (since(at), since(0))
        };
        assert_eq!(click(1_000, 1, 10, true), (false, false));
        assert_eq!(click(1_900, 1, 10, true), (false, false), "too late");
        assert_eq!(click(2_100, 1, 60, true), (false, false), "too far away");
        assert_eq!(click(2_200, 1, 60, false), (false, false), "a menu");
        assert_eq!(click(3_000, 9, 60, true), (false, false), "Allow");
        assert_eq!(click(4_000, 1, 60, true), (false, false));
        assert_eq!(click(4_200, 1, 62, true), (true, true), "a double click");
        assert_eq!(
            click(4_300, 1, 62, true),
            (false, false),
            "they go on there"
        );
        assert_eq!(click(9_000, 2, 62, true), (true, true), "the taskbar");
        assert_eq!(click(9_800, 1, 62, true), (false, false), "and back again");
        // A window that was there already is not opened by a double click.
        assert_eq!(click(9_900, 1, 62, true), (true, true));
        assert!(!clicks.led_out_of(1, 9_500, false, |_| false));
        assert!(clicks.came_back_to(1, 9_000) && !clicks.came_back_to(1, 9_900));
        assert!(!clicks.came_back_to(2, 9_000));
    }

    /// Control comes back to the AI by itself only when the pill announces it.
    #[test]
    fn a_pause_ends_by_itself_only_with_a_visible_countdown() {
        let mut cfg = ControlGuardConfig::default();
        assert_eq!(resume_after_idle(&cfg), Some(Duration::from_secs(10)));
        cfg.overlay.status = false;
        assert_eq!(resume_after_idle(&cfg), None);
        cfg.overlay.status = true;
        cfg.resume_after_idle_sec = 0;
        assert_eq!(resume_after_idle(&cfg), None);
    }
}
