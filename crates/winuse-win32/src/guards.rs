use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, OnceLock};

use winuse_common::{ControlGuardConfig, RuntimeState};

#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, GetStockObject, BLACK_BRUSH, HBRUSH,
};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    VK_F12, VK_PAUSE,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW,
    GetSystemMetrics, MessageBoxW, PostQuitMessage, RegisterClassW, SetLayeredWindowAttributes,
    SetTimer, SetWindowsHookExW, ShowWindow, TranslateMessage, UnhookWindowsHookEx, CS_HREDRAW,
    CS_VREDRAW, HHOOK, HWND_TOPMOST, IDYES, KBDLLHOOKSTRUCT, LWA_COLORKEY, MB_DEFBUTTON2,
    MB_ICONWARNING, MB_SETFOREGROUND, MB_SYSTEMMODAL, MB_YESNO, MSG, MSLLHOOKSTRUCT, SM_CXSCREEN,
    SM_CYSCREEN, SW_HIDE, SW_SHOWNOACTIVATE, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_DESTROY, WM_HOTKEY,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN,
    WM_SYSKEYDOWN, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::input::release_all_modifiers;

const HOTKEY_ID_F12: i32 = 0x5701;
const HOTKEY_ID_PAUSE: i32 = 0x5702;
const LLMHF_INJECTED: u32 = 0x0000_0001;
const LLKHF_INJECTED: u32 = 0x0000_0010;
const TIMER_OVERLAY_SYNC: usize = 0x9001;

static HOOK_RUNTIME: OnceLock<Arc<RuntimeState>> = OnceLock::new();
static HUMAN_YIELD_ENABLED: AtomicBool = AtomicBool::new(true);
static LAST_MOUSE_X: AtomicI32 = AtomicI32::new(i32::MIN);
static LAST_MOUSE_Y: AtomicI32 = AtomicI32::new(i32::MIN);

/// Handle to the background Win32 guard loop (emergency-stop hotkeys + human-yield hooks + amber border overlay).
pub struct DesktopGuardHandle {
    stop_flag: Arc<AtomicBool>,
}

impl DesktopGuardHandle {
    /// Start the Win32 guard thread:
    /// 1. Global emergency-stop hotkeys (`Ctrl+Alt+F12`, `Ctrl+Alt+Pause`)
    /// 2. Physical mouse/keyboard hooks (`USER_CONTROL` yield, ignores synthetic SendInput)
    /// 3. Non-interactive click-through amber border overlay during AI control sessions
    pub fn start(runtime: Arc<RuntimeState>, cfg: ControlGuardConfig) -> Self {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        HUMAN_YIELD_ENABLED.store(cfg.enable_human_yield, Ordering::Release);
        let _ = HOOK_RUNTIME.set(Arc::clone(&runtime));
        // The status API and the banner read this; the hotkey result follows from the thread.
        runtime.mark_guards_enabled();
        #[cfg(not(windows))]
        runtime.report_emergency_hotkeys(false, false);

        #[cfg(windows)]
        {
            let _ = std::thread::Builder::new()
                .name("winuse-win32-guards".into())
                .spawn(move || {
                    run_win32_guard_loop(runtime, cfg, stop_clone);
                });
        }

        Self { stop_flag }
    }

    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::Release);
    }
}

impl Drop for DesktopGuardHandle {
    fn drop(&mut self) {
        self.stop();
    }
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
fn run_win32_guard_loop(
    runtime: Arc<RuntimeState>,
    cfg: ControlGuardConfig,
    stop_flag: Arc<AtomicBool>,
) {
    unsafe {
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

        let mut mouse_hook = HHOOK::default();
        let mut kbd_hook = HHOOK::default();
        if cfg.enable_human_yield {
            let hmod = GetModuleHandleW(None).unwrap_or_default();
            if let Ok(h) = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_ll_proc), hmod, 0) {
                mouse_hook = h;
            }
            if let Ok(h) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kbd_ll_proc), hmod, 0) {
                kbd_hook = h;
            }
            tracing::info!(
                "Human-yield LL hooks active: mouse={}, keyboard={}",
                !mouse_hook.is_invalid(),
                !kbd_hook.is_invalid()
            );
        }

        let overlay_hwnd = if cfg.enable_amber_border {
            create_amber_border_overlay()
        } else {
            HWND::default()
        };

        if !overlay_hwnd.0.is_null() {
            SetTimer(overlay_hwnd, TIMER_OVERLAY_SYNC, 80, None);
        }

        let mut msg = MSG::default();
        let mut overlay_visible = false;

        while !stop_flag.load(Ordering::Acquire) {
            let got = GetMessageW(&mut msg, HWND::default(), 0, 0);
            if got.0 <= 0 {
                break;
            }
            if msg.message == WM_HOTKEY {
                let id = msg.wParam.0 as i32;
                if id == HOTKEY_ID_F12 || id == HOTKEY_ID_PAUSE {
                    tracing::warn!("HARDWARE EMERGENCY STOP TRIGGERED (hotkey id={id})");
                    release_all_modifiers();
                    runtime.trigger_emergency_stop("Global hardware hotkey Ctrl+Alt+F12/Pause");
                    if !overlay_hwnd.0.is_null() && overlay_visible {
                        let _ = ShowWindow(overlay_hwnd, SW_HIDE);
                        overlay_visible = false;
                    }
                }
            } else if msg.message == WM_TIMER
                && msg.wParam.0 == TIMER_OVERLAY_SYNC
                && !overlay_hwnd.0.is_null()
            {
                let should_show = runtime.is_control_active();
                if should_show != overlay_visible {
                    let _ = ShowWindow(
                        overlay_hwnd,
                        if should_show {
                            SW_SHOWNOACTIVATE
                        } else {
                            SW_HIDE
                        },
                    );
                    overlay_visible = should_show;
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !mouse_hook.is_invalid() {
            let _ = UnhookWindowsHookEx(mouse_hook);
        }
        if !kbd_hook.is_invalid() {
            let _ = UnhookWindowsHookEx(kbd_hook);
        }
        if registered_hotkeys {
            let _ = UnregisterHotKey(HWND::default(), HOTKEY_ID_F12);
            let _ = UnregisterHotKey(HWND::default(), HOTKEY_ID_PAUSE);
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn mouse_ll_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && HUMAN_YIELD_ENABLED.load(Ordering::Acquire) {
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        // Ignore synthetic SendInput events generated by WinUse itself.
        if (info.flags & LLMHF_INJECTED) == 0 {
            if let Some(rt) = HOOK_RUNTIME.get() {
                if rt.is_synthetic_input_active() {
                    LAST_MOUSE_X.store(info.pt.x, Ordering::Relaxed);
                    LAST_MOUSE_Y.store(info.pt.y, Ordering::Relaxed);
                } else {
                    let msg = wparam.0 as u32;
                    let active = rt.is_control_active();
                    if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN {
                        rt.record_human_input_timestamp();
                        if active {
                            release_all_modifiers();
                            rt.notify_physical_human_input("physical mouse button click");
                        }
                    } else if msg == WM_MOUSEMOVE {
                        let px = LAST_MOUSE_X.load(Ordering::Acquire);
                        let py = LAST_MOUSE_Y.load(Ordering::Acquire);
                        if px == i32::MIN {
                            LAST_MOUSE_X.store(info.pt.x, Ordering::Release);
                            LAST_MOUSE_Y.store(info.pt.y, Ordering::Release);
                        } else {
                            let dx = info.pt.x.saturating_sub(px) as i64;
                            let dy = info.pt.y.saturating_sub(py) as i64;
                            let dist_sq = dx * dx + dy * dy;
                            if active {
                                LAST_MOUSE_X.store(info.pt.x, Ordering::Release);
                                LAST_MOUSE_Y.store(info.pt.y, Ordering::Release);
                                // 8px movement threshold avoids desk vibration false triggers during active AI control.
                                if dist_sq >= 64 {
                                    release_all_modifiers();
                                    rt.notify_physical_human_input("physical mouse movement");
                                }
                            } else if dist_sq >= 225 {
                                // Between AI actions, track meaningful (>=15px) physical cursor moves for cooldown gating.
                                LAST_MOUSE_X.store(info.pt.x, Ordering::Release);
                                LAST_MOUSE_Y.store(info.pt.y, Ordering::Release);
                                rt.record_human_input_timestamp();
                            }
                        }
                    }
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

#[cfg(windows)]
unsafe extern "system" fn kbd_ll_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && HUMAN_YIELD_ENABLED.load(Ordering::Acquire) {
        let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        if (info.flags.0 & LLKHF_INJECTED) == 0 {
            let msg = wparam.0 as u32;
            if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                if let Some(rt) = HOOK_RUNTIME.get() {
                    if !rt.is_synthetic_input_active() {
                        rt.record_human_input_timestamp();
                        if rt.is_control_active() {
                            release_all_modifiers();
                            rt.notify_physical_human_input("physical keyboard press");
                        }
                    }
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

#[cfg(windows)]
unsafe fn create_amber_border_overlay() -> HWND {
    let class_name: Vec<u16> = "DeskUseAmberBorder\0".encode_utf16().collect();
    let hinst = GetModuleHandleW(None).unwrap_or_default();
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(amber_wnd_proc),
        hInstance: hinst.into(),
        hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    let _ = RegisterClassW(&wc);

    let sw = GetSystemMetrics(SM_CXSCREEN).max(100);
    let sh = GetSystemMetrics(SM_CYSCREEN).max(100);
    let ex_style =
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;

    let Ok(hwnd) = CreateWindowExW(
        ex_style,
        PCWSTR(class_name.as_ptr()),
        PCWSTR::null(),
        WS_POPUP,
        0,
        0,
        sw,
        sh,
        HWND::default(),
        None,
        hinst,
        None,
    ) else {
        return HWND::default();
    };

    // Pure black RGB(0,0,0) becomes 100% transparent; amber border remains crisp and click-through.
    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0x0000_0000), 235, LWA_COLORKEY);
    let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        0,
        0,
        sw,
        sh,
        windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
    );
    hwnd
}

#[cfg(windows)]
unsafe extern "system" fn amber_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            let hdc = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
            let mut rc = windows::Win32::Foundation::RECT::default();
            let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
            // Fill interior black (transparent color key)
            let black = CreateSolidBrush(COLORREF(0x0000_0000));
            FillRect(hdc, &rc, black);
            let _ = DeleteObject(black);

            // Draw crisp 5px amber border RGB(245, 158, 11) -> BGR 0x000B9EF5
            let amber = CreateSolidBrush(COLORREF(0x000B_9EF5));
            let b = 5;
            let top = windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: rc.right,
                bottom: b,
            };
            let bottom = windows::Win32::Foundation::RECT {
                left: 0,
                top: rc.bottom - b,
                right: rc.right,
                bottom: rc.bottom,
            };
            let left = windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: b,
                bottom: rc.bottom,
            };
            let right = windows::Win32::Foundation::RECT {
                left: rc.right - b,
                top: 0,
                right: rc.right,
                bottom: rc.bottom,
            };
            FillRect(hdc, &top, amber);
            FillRect(hdc, &bottom, amber);
            FillRect(hdc, &left, amber);
            FillRect(hdc, &right, amber);
            let _ = DeleteObject(amber);

            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
