use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use winuse_common::{ControlGuardConfig, EngineState, RuntimeState};

#[cfg(windows)]
use {
    crate::input::{release_all_modifiers, release_held_input, INPUT_TAG},
    crate::overlay::start_live_overlay,
    crate::rights::window_out_of_reach,
    crate::takeover::{Echoes, HandOnMouse},
    parking_lot::Mutex,
    std::cell::RefCell,
    std::sync::OnceLock,
    std::time::Instant,
    windows::core::PCWSTR,
    windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    windows::Win32::System::LibraryLoader::GetModuleHandleW,
    windows::Win32::System::SystemInformation::GetTickCount,
    windows::Win32::System::Threading::GetCurrentThreadId,
    windows::Win32::UI::Input::KeyboardAndMouse::{
        GetLastInputInfo, RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, LASTINPUTINFO,
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_F12, VK_PAUSE,
    },
    windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, KillTimer,
        MessageBoxW, PeekMessageW, PostThreadMessageW, SetTimer, SetWindowsHookExW,
        TranslateMessage, UnhookWindowsHookEx, HHOOK, IDYES, KBDLLHOOKSTRUCT, MB_DEFBUTTON2,
        MB_ICONWARNING, MB_SETFOREGROUND, MB_SYSTEMMODAL, MB_YESNO, MSG, MSLLHOOKSTRUCT,
        PM_NOREMOVE, SM_REMOTESESSION, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_HOTKEY, WM_KEYDOWN,
        WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT,
        WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_TIMER, WM_XBUTTONDOWN,
    },
};

#[cfg(windows)]
const HOTKEY_ID_F12: i32 = 0x5701;
#[cfg(windows)]
const HOTKEY_ID_PAUSE: i32 = 0x5702;
#[cfg(windows)]
const LLMHF_INJECTED: u32 = 0x0000_0001;
#[cfg(windows)]
const LLKHF_INJECTED: u32 = 0x0000_0010;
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
        runtime.set_resume_after_idle(resume_after_idle(&cfg));
        // The status API and the banner read this; the hotkey result follows from the thread.
        runtime.mark_guards_enabled();
        #[cfg(not(windows))]
        runtime.report_emergency_hotkeys(false, false);

        #[cfg(windows)]
        {
            let _ = HOOK_RUNTIME.set(Arc::clone(&runtime));
            COUNT_REMOTE.store(cfg.count_remote_input, Ordering::Release);
            start_live_overlay(&runtime, &cfg);
            let stop_flag = Arc::clone(&handle.stop_flag);
            let thread_id = Arc::clone(&handle.thread_id);
            if cfg.enable_human_yield {
                let thread_id = Arc::clone(&handle.thread_id);
                runtime.install_guard_waker(move || post_to(&thread_id, WAKE));
            }
            let _ = std::thread::Builder::new()
                .name("winuse-win32-guards".into())
                .spawn(move || {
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

/// How long the person has to be idle before a pause caused by their input ends by itself.
/// Only with the status pill, which counts the seconds down: control must not come back to
/// the AI unannounced.
fn resume_after_idle(cfg: &ControlGuardConfig) -> Option<Duration> {
    let seconds = cfg.resume_after_idle_sec;
    (cfg.enable_human_yield && cfg.overlay.status && seconds > 0)
        .then(|| Duration::from_secs(u64::from(seconds)))
}

/// Optional native Win32 modal approval dialog (zero Qt/WebView dependency, works even headless).
/// The window title is always the catalog's `title.approval_dialog` for `locale`, which the
/// protected-control-window guard recognizes in every compiled locale.
#[cfg(windows)]
pub fn show_native_approval_dialog(
    locale: winuse_common::Locale,
    summary: &str,
    reason: &str,
    risk_rule: &str,
) -> Option<winuse_common::ApprovalDecisionKind> {
    let title = locale.t("title.approval_dialog");
    // A message box grows with its text and cannot scroll: a long command would push the
    // buttons off the screen. It gets the beginning and the end, and says where the whole
    // text is.
    let summary = dialog_text(summary, 900, 600, 250, |hidden| {
        locale.tf("dialog.approval_cut", &[("count", &hidden)])
    });
    let reason = dialog_text(reason, 400, 300, 60, |hidden| {
        locale.tf("dialog.approval_cut", &[("count", &hidden)])
    });
    let body = locale.tf(
        "dialog.approval_body",
        &[
            ("summary", &summary),
            ("reason", &reason),
            ("risk_rule", &risk_rule),
        ],
    );
    let title_w: Vec<u16> = format!("{title}\0").encode_utf16().collect();
    let body_w: Vec<u16> = format!("{body}\0").encode_utf16().collect();

    let res = unsafe {
        MessageBoxW(
            HWND::default(),
            PCWSTR(body_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            MB_YESNO | MB_ICONWARNING | MB_SYSTEMMODAL | MB_SETFOREGROUND | MB_DEFBUTTON2,
        )
    };
    // Fail-closed: only an explicit Yes approves; No, Cancel, Esc, closing the dialog, or errors all deny.
    if res == IDYES {
        Some(winuse_common::ApprovalDecisionKind::ApproveOnce)
    } else {
        Some(winuse_common::ApprovalDecisionKind::Deny)
    }
}

/// What the answer of the native approval dialog counts as. A Yes that arrives while a click
/// or key press may be the server's own (`RuntimeState::own_input_just_sent`) is not taken
/// as a person's approval: it counts as a denial, like every other doubtful answer. A No is
/// always a No.
pub fn native_dialog_answer(
    answer: winuse_common::ApprovalDecisionKind,
    own_input_just_sent: bool,
) -> winuse_common::ApprovalDecisionKind {
    use winuse_common::ApprovalDecisionKind as Kind;
    match answer {
        Kind::ApproveOnce | Kind::ApproveSession if own_input_just_sent => {
            tracing::warn!(
                "The approval dialog was answered with Yes while or right after this server sent mouse or keyboard input, with no physical input in between; the answer is treated as No."
            );
            Kind::Deny
        }
        other => other,
    }
}

/// Text for one field of the native approval dialog: line breaks become a visible mark (the
/// field is one paragraph), and a text of more than `max` characters keeps its first `head`
/// and its last `tail` characters around the note that `cut_note` returns for the number of
/// characters left out.
#[cfg(any(windows, test))]
fn dialog_text(
    text: &str,
    max: usize,
    head: usize,
    tail: usize,
    cut_note: impl Fn(usize) -> String,
) -> String {
    let flat = text
        .replace("\r\n", "\n")
        .replace(['\n', '\r'], " \u{21b5} ")
        .replace('\t', " ");
    let total = flat.chars().count();
    if total <= max {
        return flat;
    }
    let first: String = flat.chars().take(head).collect();
    let last: String = flat.chars().skip(total - tail).collect();
    format!("{first} {} {last}", cut_note(total - head - tail))
}

#[cfg(not(windows))]
pub fn show_native_approval_dialog(
    _locale: winuse_common::Locale,
    _summary: &str,
    _reason: &str,
    _risk_rule: &str,
) -> Option<winuse_common::ApprovalDecisionKind> {
    None
}

#[cfg(windows)]
static HOOK_RUNTIME: OnceLock<Arc<RuntimeState>> = OnceLock::new();
/// Tick count of the last event a hook has seen.
#[cfg(windows)]
static LAST_HOOK_EVENT: AtomicU32 = AtomicU32::new(0);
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
    fn of(runtime: &RuntimeState, injected: bool, tag: usize) -> Self {
        let count_remote = COUNT_REMOTE.load(Ordering::Acquire);
        if runtime.is_synthetic_input_active() || tag == INPUT_TAG {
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

/// Tick count of the last input of this desktop, whoever it is from.
#[cfg(windows)]
fn last_input() -> Option<u32> {
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: fills in the structure.
    unsafe { GetLastInputInfo(&mut last) }
        .as_bool()
        .then_some(last.dwTime)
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
    runtime: &RuntimeState,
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
        let mut registered_hotkeys = false;
        if cfg.enable_global_hotkey {
            let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0);
            let ok1 = RegisterHotKey(HWND::default(), HOTKEY_ID_F12, mods, VK_F12.0 as u32).is_ok();
            let ok2 =
                RegisterHotKey(HWND::default(), HOTKEY_ID_PAUSE, mods, VK_PAUSE.0 as u32).is_ok();
            registered_hotkeys = ok1 || ok2;
            runtime.report_emergency_hotkeys(ok1, ok2);
            tracing::info!("Global emergency stop hotkeys registered: F12={ok1}, Pause={ok2}");
        } else {
            runtime.report_emergency_hotkeys(false, false);
        }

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
            if GetMessageW(&mut msg, HWND::default(), 0, 0).0 <= 0 {
                break;
            }
            let id = msg.wParam.0;
            if msg.message == WM_HOTKEY
                && (id == HOTKEY_ID_F12 as usize || id == HOTKEY_ID_PAUSE as usize)
            {
                tracing::warn!("HARDWARE EMERGENCY STOP TRIGGERED (hotkey id={id})");
                release_held_input();
                release_all_modifiers();
                runtime.trigger_emergency_stop("Global hardware hotkey Ctrl+Alt+F12/Pause");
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
        if registered_hotkeys {
            let _ = UnregisterHotKey(HWND::default(), HOTKEY_ID_F12);
            let _ = UnregisterHotKey(HWND::default(), HOTKEY_ID_PAUSE);
        }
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
    let from = From::of(runtime, info.flags & LLMHF_INJECTED != 0, info.dwExtraInfo);
    if from == From::Machine {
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
            if remote && ECHOES.lock().is_echo(x, y, now) {
                // It would pull the pointer back to where it was a moment ago, out of the
                // middle of a drag.
                return Verdict::Drop;
            }
            if !known {
                return Verdict::PassOn;
            }
            let moved = HAND.with_borrow_mut(|hand| hand.step(x - at.x, y - at.y, now));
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
        if let (true, Some(runtime)) = (pressed, HOOK_RUNTIME.get()) {
            let injected = info.flags.0 & LLKHF_INJECTED != 0;
            let now = GetTickCount();
            match From::of(runtime, injected, info.dwExtraInfo) {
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

    /// Security review S-01: a Yes on the approval dialog that may be the server's own key
    /// press or click is a denial; a No is never turned into anything else.
    #[test]
    fn a_yes_that_may_be_the_servers_own_input_is_a_denial() {
        use winuse_common::ApprovalDecisionKind as Kind;
        assert_eq!(
            native_dialog_answer(Kind::ApproveOnce, false),
            Kind::ApproveOnce
        );
        assert_eq!(native_dialog_answer(Kind::ApproveOnce, true), Kind::Deny);
        assert_eq!(native_dialog_answer(Kind::ApproveSession, true), Kind::Deny);
        assert_eq!(native_dialog_answer(Kind::Deny, false), Kind::Deny);
        assert_eq!(native_dialog_answer(Kind::Deny, true), Kind::Deny);
        assert_eq!(native_dialog_answer(Kind::Timeout, true), Kind::Timeout);
    }

    /// Security review S-04: the dialog (like the console) showed the first 90 characters of
    /// a shell command. It now gets the whole text when that fits a message box, and the
    /// beginning and the end otherwise.
    #[test]
    fn dialog_text_keeps_both_ends_of_a_long_command_and_flattens_line_breaks() {
        let note = |hidden: usize| format!("[{hidden} not shown]");
        assert_eq!(dialog_text("Get-Date", 900, 600, 250, note), "Get-Date");
        assert_eq!(
            dialog_text("a\r\nb\nc\rd\te", 900, 600, 250, note),
            "a \u{21b5} b \u{21b5} c \u{21b5} d e"
        );
        let padding = "Write-Output 'nothing to see here'; ".repeat(40);
        let command = format!("{padding}Remove-Item -Recurse -Force D:\\Backups");
        let shown = dialog_text(&command, 900, 600, 250, note);
        assert!(shown.starts_with("Write-Output 'nothing to see here';"));
        assert!(
            shown.ends_with("Remove-Item -Recurse -Force D:\\Backups"),
            "{shown}"
        );
        let total = command.chars().count();
        assert!(
            shown.contains(&format!("[{} not shown]", total - 850)),
            "{shown}"
        );
        assert!(shown.chars().count() < 900);
        // Counted in characters, not bytes.
        let wide = "\u{65e5}".repeat(1000);
        let shown = dialog_text(&wide, 900, 600, 250, note);
        assert!(shown.contains("[150 not shown]"));
        // Every locale has the note, with its placeholder.
        for loc in winuse_common::Locale::all() {
            let text = loc.tf("dialog.approval_cut", &[("count", &123)]);
            assert!(
                text.contains("123") && !text.contains("{count}"),
                "{loc}: {text}"
            );
        }
    }
}
