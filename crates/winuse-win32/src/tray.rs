use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use winuse_common::{EngineState, RuntimeState};

#[cfg(windows)]
use crate::autostart::{is_autostart_enabled, set_autostart_enabled};
#[cfg(windows)]
use crate::clipboard::clipboard_write_text;
#[cfg(windows)]
use crate::input::{launch_app_smart, release_all_modifiers, release_held_input};

pub struct TrayCallbacks {
    pub local_ui_url: String,
    pub local_mcp_fallback_url: String,
    pub on_exit: Arc<dyn Fn() + Send + Sync>,
}

/// Native Win32 system tray icon (`Shell_NotifyIconW`) providing silent background
/// operation without a visible console window.
pub struct SystemTrayHandle {
    stop_flag: Arc<AtomicBool>,
    #[cfg(windows)]
    thread_id: u32,
    join_handle: Option<JoinHandle<()>>,
}

impl SystemTrayHandle {
    #[cfg(windows)]
    pub fn start(runtime: Arc<RuntimeState>, callbacks: TrayCallbacks) -> Self {
        use std::sync::mpsc;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let (tx, rx) = mpsc::channel::<u32>();

        let join_handle = thread::Builder::new()
            .name("winuse-tray".to_string())
            .spawn(move || {
                run_tray_loop(runtime, callbacks, stop_clone, tx);
            })
            .ok();

        let thread_id = rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap_or(0);

        Self {
            stop_flag,
            thread_id,
            join_handle,
        }
    }

    #[cfg(not(windows))]
    pub fn start(_runtime: Arc<RuntimeState>, _callbacks: TrayCallbacks) -> Self {
        Self {
            stop_flag: Arc::new(AtomicBool::new(false)),
            join_handle: None,
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        #[cfg(windows)]
        if self.thread_id != 0 {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                    self.thread_id,
                    windows::Win32::UI::WindowsAndMessaging::WM_QUIT,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                );
            }
        }
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for SystemTrayHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::OnceLock;

    use parking_lot::Mutex;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
        NOTIFYICONDATAW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, GetCursorPos, GetMessageW, KillTimer, LoadIconW, PostQuitMessage,
        RegisterClassW, SetForegroundWindow, SetTimer, TrackPopupMenu, TranslateMessage,
        IDI_APPLICATION, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, TPM_BOTTOMALIGN,
        TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_LBUTTONDBLCLK,
        WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
    };

    const WM_TRAYICON: u32 = WM_APP + 101;
    const TRAY_UID: u32 = 1;
    const TIMER_TOOLTIP_SYNC: usize = 201;

    const CMD_OPEN_UI: usize = 1001;
    const CMD_COPY_MCP: usize = 1002;
    const CMD_COPY_PAIRING: usize = 1003;
    const CMD_TAKEOVER: usize = 1004;
    const CMD_RESUME: usize = 1005;
    const CMD_ESTOP: usize = 1006;
    const CMD_TOGGLE_AUTOSTART: usize = 1007;
    const CMD_EXIT: usize = 1009;

    struct TrayContext {
        runtime: Arc<RuntimeState>,
        callbacks: TrayCallbacks,
    }

    static TRAY_CTX: OnceLock<Mutex<Option<TrayContext>>> = OnceLock::new();

    fn tray_ctx_slot() -> &'static Mutex<Option<TrayContext>> {
        TRAY_CTX.get_or_init(|| Mutex::new(None))
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn write_tip(dst: &mut [u16; 128], text: &str) {
        dst.fill(0);
        for (i, ch) in text.encode_utf16().take(127).enumerate() {
            dst[i] = ch;
        }
    }

    fn format_tooltip(runtime: &RuntimeState) -> String {
        let loc = runtime.locale();
        let st = match runtime.state() {
            EngineState::Ready => loc.t("tray.state.ready"),
            EngineState::Busy => loc.t("tray.state.busy"),
            EngineState::HumanTakeover => loc.t("tray.state.human_takeover"),
            EngineState::UserYielded => loc.t("tray.state.user_yielded"),
            EngineState::EmergencyStopped => loc.t("tray.state.emergency_stopped"),
        };
        let tun = runtime.tunnel_detail();
        let tun_tag = match tun.phase.as_str() {
            "ready" if tun.permanent => loc.t("tray.tunnel.permanent_ready"),
            "ready" => loc.t("tray.tunnel.ready"),
            "needs_login" => loc.t("tray.tunnel.needs_login"),
            "needs_funnel_enable" => loc.t("tray.tunnel.needs_funnel"),
            "issuing_cert" => loc.t("tray.tunnel.issuing_cert"),
            "starting" => loc.t("tray.tunnel.starting"),
            "error" => loc.t("tray.tunnel.error"),
            _ => loc.t("tray.tunnel.local"),
        };
        format!("DeskUse · {st} ({tun_tag})")
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // Security: deliberately do NOT handle `WM_COMMAND` here! Context menu selections are
        // returned synchronously via `TrackPopupMenu(..., TPM_RETURNCMD | TPM_NONOTIFY)` so no
        // external local process can forge `PostMessage(tray_hwnd, WM_COMMAND, CMD_RESUME, 0)`.
        if msg == WM_TRAYICON {
            let mouse_msg = (lparam.0 & 0xFFFF) as u32;
            if mouse_msg == WM_LBUTTONDBLCLK {
                // A double-click opens a console that is already signed in. One that
                // follows the server's own input is not taken as a person's.
                let url = tray_ctx_slot().lock().as_ref().and_then(|c| {
                    if refused_after_own_input(&c.runtime, "the double-click on the tray icon") {
                        return None;
                    }
                    let ticket = c.runtime.issue_console_boot_ticket();
                    Some(format!(
                        "{}/auth?ticket={ticket}",
                        c.callbacks.local_ui_url.trim_end_matches('/')
                    ))
                });
                if let Some(u) = url {
                    let _ = launch_app_smart(&u, &[]);
                }
                return LRESULT(0);
            } else if mouse_msg == WM_RBUTTONUP {
                show_context_menu(hwnd);
                return LRESULT(0);
            }
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    unsafe fn show_context_menu(hwnd: HWND) {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        // Menu labels follow the UI locale resolved at startup.
        let loc = tray_ctx_slot()
            .lock()
            .as_ref()
            .map(|c| c.runtime.locale())
            .unwrap_or_default();

        let items: [(usize, &str); 6] = [
            (CMD_OPEN_UI, loc.t("tray.menu.open_ui")),
            (CMD_COPY_MCP, loc.t("tray.menu.copy_mcp")),
            (CMD_COPY_PAIRING, loc.t("tray.menu.copy_pairing")),
            (CMD_TAKEOVER, loc.t("tray.menu.takeover")),
            (CMD_RESUME, loc.t("tray.menu.resume")),
            (CMD_ESTOP, loc.t("tray.menu.estop")),
        ];

        for (idx, (id, label)) in items.iter().enumerate() {
            if idx == 3 {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            }
            let wide = to_wide(label);
            let _ = AppendMenuW(menu, MF_STRING, *id, PCWSTR(wide.as_ptr()));
        }

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let autostart_flag = if is_autostart_enabled() {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };
        let as_w = to_wide(loc.t("tray.menu.autostart"));
        let _ = AppendMenuW(
            menu,
            autostart_flag,
            CMD_TOGGLE_AUTOSTART,
            PCWSTR(as_w.as_ptr()),
        );

        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let exit_w = to_wide(loc.t("tray.menu.exit"));
        let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, PCWSTR(exit_w.as_ptr()));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let selected = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        if selected.0 > 0 {
            handle_command(selected.0 as usize);
        }
    }

    /// The tray actions that hand out access or undo a stop: opening a signed-in console and
    /// resuming. They are refused while a click or key press may be the server's own (see
    /// `RuntimeState::own_input_just_sent`). Everything that stops or pauses the AI, and
    /// opening the menu itself, is never refused.
    fn command_needs_a_person(cmd_id: usize) -> bool {
        matches!(cmd_id, CMD_OPEN_UI | CMD_RESUME)
    }

    fn refused_after_own_input(runtime: &RuntimeState, what: &str) -> bool {
        let refused = runtime.own_input_just_sent(winuse_common::OWN_INPUT_GUARD_WINDOW);
        if refused {
            tracing::warn!(
                "Ignored {what}: it arrived while or right after this server sent mouse or keyboard input, and no physical input was seen in between. Try again."
            );
        }
        refused
    }

    fn handle_command(cmd_id: usize) {
        let guard = tray_ctx_slot().lock();
        let Some(ctx) = guard.as_ref() else {
            return;
        };
        if command_needs_a_person(cmd_id)
            && refused_after_own_input(&ctx.runtime, "a tray menu command (open console / resume)")
        {
            return;
        }

        match cmd_id {
            CMD_OPEN_UI => {
                let ticket = ctx.runtime.issue_console_boot_ticket();
                let url = format!(
                    "{}/auth?ticket={ticket}",
                    ctx.callbacks.local_ui_url.trim_end_matches('/')
                );
                drop(guard);
                let _ = launch_app_smart(&url, &[]);
            }
            CMD_COPY_MCP => {
                let url = ctx
                    .runtime
                    .public_url()
                    .map(|u| format!("{}/mcp", u.trim_end_matches('/')))
                    .unwrap_or_else(|| ctx.callbacks.local_mcp_fallback_url.clone());
                drop(guard);
                let _ = clipboard_write_text(&url);
            }
            CMD_COPY_PAIRING => {
                let code = ctx.runtime.current_pairing_code().code;
                drop(guard);
                let _ = clipboard_write_text(&code);
            }
            CMD_TAKEOVER => {
                ctx.runtime.set_human_takeover(true);
            }
            CMD_RESUME => {
                ctx.runtime.reset_emergency_stop();
                ctx.runtime.clear_user_yield();
            }
            CMD_ESTOP => {
                release_held_input();
                release_all_modifiers();
                ctx.runtime
                    .trigger_emergency_stop("Triggered from system tray menu");
            }
            CMD_TOGGLE_AUTOSTART => {
                let next = !is_autostart_enabled();
                drop(guard);
                if let Err(e) = set_autostart_enabled(next) {
                    tracing::warn!("Failed toggling Windows autostart from system tray: {e}");
                }
            }
            CMD_EXIT => {
                let cb = Arc::clone(&ctx.callbacks.on_exit);
                drop(guard);
                cb();
                unsafe {
                    PostQuitMessage(0);
                }
            }
            _ => {}
        }
    }

    pub fn run_tray_loop(
        runtime: Arc<RuntimeState>,
        callbacks: TrayCallbacks,
        stop_flag: Arc<AtomicBool>,
        tid_tx: std::sync::mpsc::Sender<u32>,
    ) {
        unsafe {
            let tid = GetCurrentThreadId();
            let _ = tid_tx.send(tid);

            *tray_ctx_slot().lock() = Some(TrayContext {
                runtime: Arc::clone(&runtime),
                callbacks,
            });

            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let class_name = to_wide("DeskUseTrayWnd");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(to_wide("DeskUseTray").as_ptr()),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                hinstance,
                None,
            )
            .unwrap_or(HWND::default());

            if hwnd.0.is_null() {
                *tray_ctx_slot().lock() = None;
                return;
            }

            let hicon = LoadIconW(None, IDI_APPLICATION).unwrap_or_default();
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: TRAY_UID,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: WM_TRAYICON,
                hIcon: hicon,
                ..Default::default()
            };
            write_tip(&mut nid.szTip, &format_tooltip(&runtime));
            let added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();

            let _ = SetTimer(hwnd, TIMER_TOOLTIP_SYNC, 2000, None);

            let mut msg = MSG::default();
            while !stop_flag.load(Ordering::Acquire) {
                let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
                if ret.0 <= 0 {
                    break;
                }
                if msg.message == WM_TIMER && msg.wParam.0 == TIMER_TOOLTIP_SYNC && added {
                    write_tip(&mut nid.szTip, &format_tooltip(&runtime));
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = KillTimer(hwnd, TIMER_TOOLTIP_SYNC);
            if added {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            let _ = DestroyWindow(hwnd);
            *tray_ctx_slot().lock() = None;
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use winuse_common::IsolationMode;

        /// Security review S-07 / S-01: the tray's "open console" and "resume" are not for
        /// the server's own clicks; stopping and pausing must never be held back. Only the
        /// two predicates are called: the command handler itself opens a browser or writes
        /// the registry.
        #[test]
        fn only_console_and_resume_are_refused_after_the_servers_own_input() {
            for gated in [CMD_OPEN_UI, CMD_RESUME] {
                assert!(command_needs_a_person(gated));
            }
            for free in [
                CMD_ESTOP,
                CMD_TAKEOVER,
                CMD_EXIT,
                CMD_COPY_MCP,
                CMD_COPY_PAIRING,
                CMD_TOGGLE_AUTOSTART,
                0,
            ] {
                assert!(!command_needs_a_person(free), "{free}");
            }

            let rt = RuntimeState::new(IsolationMode::Host);
            assert!(!refused_after_own_input(&rt, "test"), "no input was sent");
            let call = rt.enter_own_input();
            assert!(
                refused_after_own_input(&rt, "test"),
                "an input call is running"
            );
            drop(call);
            assert!(
                refused_after_own_input(&rt, "test"),
                "an input call just ended"
            );
            // A physical click or key press after it: a person is at the controls. (The
            // marks have millisecond resolution; the same millisecond is not "after".)
            std::thread::sleep(std::time::Duration::from_millis(3));
            rt.record_human_input_timestamp();
            assert!(!refused_after_own_input(&rt, "test"));
        }
    }
}

#[cfg(windows)]
use win_impl::run_tray_loop;
