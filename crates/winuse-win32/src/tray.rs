use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use winuse_common::{spawn_vital, EngineState, RuntimeState};

#[cfg(windows)]
use crate::autostart::{is_autostart_enabled, set_autostart_enabled};
#[cfg(windows)]
use crate::clipboard::clipboard_write_text;
#[cfg(windows)]
use crate::input::{launch_app_smart, release_all_modifiers, release_held_input};
#[cfg(windows)]
use crate::overlay::{icon_pixels, Sign};

pub struct TrayCallbacks {
    pub local_ui_url: String,
    pub local_mcp_fallback_url: String,
    /// The person lets the AI only look, or act again. It is in force afterwards; an error says
    /// to them why it is not kept for the next start.
    pub set_look_only: Arc<dyn Fn(bool) -> Result<(), String> + Send + Sync>,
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

        let join_handle = spawn_vital("winuse-tray", move || {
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
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use std::sync::OnceLock;
    use std::time::Duration;

    use parking_lot::Mutex;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD,
        NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, ChangeWindowMessageFilterEx, CreateIconIndirect, CreatePopupMenu,
        CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW,
        GetCursorPos, GetMessageW, GetSystemMetrics, KillTimer, LoadIconW, PostQuitMessage,
        RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, SetMenuDefaultItem, SetTimer,
        TrackPopupMenu, TranslateMessage, HICON, HMENU, ICONINFO, IDI_APPLICATION, MENU_ITEM_FLAGS,
        MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, MSGFLT_ALLOW, SM_CXSMICON,
        TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
        WM_LBUTTONDBLCLK, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
    };

    const WM_TRAYICON: u32 = WM_APP + 101;
    const TRAY_UID: u32 = 1;
    const TIMER_SYNC: usize = 201;
    /// How often the icon and its text are compared with the state.
    const SYNC_MS: u32 = 400;
    /// The icon stays lit this long after the last action, like the overlay.
    const LINGER: Duration = Duration::from_secs(12);

    const CMD_OPEN_UI: usize = 1001;
    const CMD_COPY_MCP: usize = 1002;
    const CMD_COPY_PAIRING: usize = 1003;
    const CMD_TAKEOVER: usize = 1004;
    const CMD_RESUME: usize = 1005;
    const CMD_ESTOP: usize = 1006;
    const CMD_TOGGLE_AUTOSTART: usize = 1007;
    const CMD_LOOK_ONLY: usize = 1008;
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

    /// Put a text into a field of a structure, as much of it as there is room for.
    fn write_text(dst: &mut [u16], text: &str) {
        dst.fill(0);
        let room = dst.len() - 1;
        for (to, unit) in dst[..room].iter_mut().zip(text.encode_utf16()) {
            *to = unit;
        }
    }

    /// Say something in a notification that comes from the icon.
    fn notify(hwnd: HWND, text: &str) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_UID,
            uFlags: NIF_INFO,
            dwInfoFlags: NIIF_WARNING,
            ..Default::default()
        };
        write_text(&mut nid.szInfoTitle, "DeskUse");
        write_text(&mut nid.szInfo, text);
        // SAFETY: a structure that is complete.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    /// What the icon shows.
    fn sign_of(runtime: &RuntimeState) -> Sign {
        match runtime.state() {
            EngineState::EmergencyStopped => Sign::Stopped,
            EngineState::HumanTakeover | EngineState::UserYielded => Sign::Paused,
            EngineState::Ready | EngineState::Busy if runtime.desktop_used_within(LINGER) => {
                Sign::Working
            }
            EngineState::Ready | EngineState::Busy => Sign::Ready,
        }
    }

    /// The same in words.
    fn state_text(runtime: &RuntimeState) -> &'static str {
        let loc = runtime.locale();
        loc.t(match runtime.state() {
            EngineState::HumanTakeover => "tray.state.human_takeover",
            EngineState::UserYielded => "tray.state.user_yielded",
            EngineState::EmergencyStopped => "tray.state.emergency_stopped",
            EngineState::Ready | EngineState::Busy => match sign_of(runtime) {
                Sign::Working => "tray.state.busy",
                _ if runtime.is_look_only() => "tray.state.look_only",
                _ => "tray.state.ready",
            },
        })
    }

    /// The icon in the size of the notification area. `None` when Windows gives no memory
    /// for it.
    fn draw_icon(sign: Sign) -> Option<HICON> {
        // SAFETY: the bitmaps are made of buffers of the size they are said to have, and are
        // deleted after the icon has copied them.
        unsafe {
            let side = GetSystemMetrics(SM_CXSMICON).clamp(16, 64);
            let pixels = icon_pixels(sign, side as usize);
            let color = CreateBitmap(side, side, 1, 32, Some(pixels.as_ptr().cast::<c_void>()));
            // The alpha of the pixels says what can be seen; the mask is only asked for.
            let bytes = vec![0u8; (side as usize).div_ceil(16) * 2 * side as usize];
            let mask = CreateBitmap(side, side, 1, 1, Some(bytes.as_ptr().cast::<c_void>()));
            let info = ICONINFO {
                fIcon: true.into(),
                hbmMask: mask,
                hbmColor: color,
                ..Default::default()
            };
            let icon = CreateIconIndirect(&info).ok();
            let _ = DeleteObject(color);
            let _ = DeleteObject(mask);
            icon
        }
    }

    fn format_tooltip(runtime: &RuntimeState) -> String {
        let loc = runtime.locale();
        let st = state_text(runtime);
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

    /// The message `TaskbarCreated`, and whether it has come. It is sent and not posted, so only
    /// the window procedure sees it.
    static NEW_TASKBAR: AtomicU32 = AtomicU32::new(0);
    static TASKBAR_IS_NEW: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // Security: deliberately do NOT handle `WM_COMMAND` here! Context menu selections are
        // returned synchronously via `TrackPopupMenu(..., TPM_RETURNCMD | TPM_NONOTIFY)` so no
        // external local process can forge `PostMessage(tray_hwnd, WM_COMMAND, CMD_RESUME, 0)`.
        if msg != 0 && msg == NEW_TASKBAR.load(Ordering::Acquire) {
            TASKBAR_IS_NEW.store(true, Ordering::Release);
        }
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

    /// One line of the menu.
    unsafe fn add(menu: HMENU, id: usize, text: &str, how: MENU_ITEM_FLAGS) {
        let wide = to_wide(text);
        let _ = AppendMenuW(menu, MF_STRING | how, id, PCWSTR(wide.as_ptr()));
    }

    /// The menu says what is, and offers only what can be done now.
    unsafe fn fill_menu(menu: HMENU, runtime: &RuntimeState, autostart: bool) {
        const PLAIN: MENU_ITEM_FLAGS = MENU_ITEM_FLAGS(0);
        let loc = runtime.locale();
        let when = |possible: bool| if possible { PLAIN } else { MF_GRAYED };
        let ticked = |on: bool| if on { MF_CHECKED } else { PLAIN };
        let line = || {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        };
        let state = runtime.state();
        let held = matches!(
            state,
            EngineState::HumanTakeover | EngineState::EmergencyStopped
        );
        let paused = held || state == EngineState::UserYielded;

        let title = format!("DeskUse {}", env!("CARGO_PKG_VERSION"));
        let title = format!("{title} \u{b7} {}", state_text(runtime));
        add(menu, 0, &title, MF_GRAYED);
        line();
        add(menu, CMD_OPEN_UI, loc.t("tray.menu.open_ui"), PLAIN);
        let _ = SetMenuDefaultItem(menu, CMD_OPEN_UI as u32, 0);
        add(menu, CMD_COPY_MCP, loc.t("tray.menu.copy_mcp"), PLAIN);
        let pairing = loc.t("tray.menu.copy_pairing");
        add(menu, CMD_COPY_PAIRING, pairing, PLAIN);
        line();
        add(menu, CMD_TAKEOVER, loc.t("tray.menu.takeover"), when(!held));
        add(menu, CMD_RESUME, loc.t("tray.menu.resume"), when(paused));
        let stopped = state == EngineState::EmergencyStopped;
        add(menu, CMD_ESTOP, loc.t("tray.menu.estop"), when(!stopped));
        let look_only = ticked(runtime.is_look_only());
        add(menu, CMD_LOOK_ONLY, loc.t("tray.menu.look_only"), look_only);
        line();
        let at_sign_in = loc.t("tray.menu.autostart");
        add(menu, CMD_TOGGLE_AUTOSTART, at_sign_in, ticked(autostart));
        line();
        add(menu, CMD_EXIT, loc.t("tray.menu.exit"), PLAIN);
    }

    unsafe fn show_context_menu(hwnd: HWND) {
        let runtime = tray_ctx_slot()
            .lock()
            .as_ref()
            .map(|c| Arc::clone(&c.runtime));
        let (Some(runtime), Ok(menu)) = (runtime, CreatePopupMenu()) else {
            return;
        };
        fill_menu(menu, &runtime, is_autostart_enabled());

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
            handle_command(hwnd, selected.0 as usize);
        }
    }

    /// The tray actions that hand out access or give the AI more room: opening a signed-in
    /// console, resuming, and letting it act again after it could only look. They are refused
    /// while a click or key press may be the server's own (see
    /// `RuntimeState::own_input_just_sent`). Everything that holds the AI back, and opening the
    /// menu itself, is never refused.
    fn command_needs_a_person(runtime: &RuntimeState, cmd_id: usize) -> bool {
        match cmd_id {
            CMD_OPEN_UI | CMD_RESUME => true,
            CMD_LOOK_ONLY => runtime.is_look_only(),
            _ => false,
        }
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

    fn handle_command(hwnd: HWND, cmd_id: usize) {
        let guard = tray_ctx_slot().lock();
        let Some(ctx) = guard.as_ref() else {
            return;
        };
        if command_needs_a_person(&ctx.runtime, cmd_id)
            && refused_after_own_input(
                &ctx.runtime,
                "a tray menu command (open console / resume / look only)",
            )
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
                    .stop_everywhere("Triggered from system tray menu");
            }
            CMD_LOOK_ONLY => {
                let next = !ctx.runtime.is_look_only();
                let set = Arc::clone(&ctx.callbacks.set_look_only);
                drop(guard);
                if let Err(why) = set(next) {
                    notify(hwnd, &why);
                }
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

            let mut sign = sign_of(&runtime);
            let mut icon = draw_icon(sign);
            let spare = LoadIconW(None, IDI_APPLICATION).unwrap_or_default();
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: TRAY_UID,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: WM_TRAYICON,
                hIcon: icon.unwrap_or(spare),
                ..Default::default()
            };
            let mut tip = format_tooltip(&runtime);
            write_text(&mut nid.szTip, &tip);
            let mut added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
            // The taskbar says so when it is there again after a crash of the Explorer, or for
            // the first time after sign-in. Every icon has to be put there again then.
            let new_taskbar = to_wide("TaskbarCreated");
            let new_taskbar = RegisterWindowMessageW(PCWSTR(new_taskbar.as_ptr()));
            NEW_TASKBAR.store(new_taskbar, Ordering::Release);
            // The Explorer has no administrator rights; this server may have them.
            let _ = ChangeWindowMessageFilterEx(hwnd, new_taskbar, MSGFLT_ALLOW, None);

            let _ = SetTimer(hwnd, TIMER_SYNC, SYNC_MS, None);

            let mut msg = MSG::default();
            while !stop_flag.load(Ordering::Acquire) {
                let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
                if ret.0 <= 0 {
                    break;
                }
                if msg.message == WM_TIMER && msg.wParam.0 == TIMER_SYNC {
                    let (now, text) = (sign_of(&runtime), format_tooltip(&runtime));
                    if now != sign {
                        let next = draw_icon(now);
                        nid.hIcon = next.unwrap_or(spare);
                        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
                        if let Some(old) = std::mem::replace(&mut icon, next) {
                            let _ = DestroyIcon(old);
                        }
                        sign = now;
                    }
                    if text != tip {
                        write_text(&mut nid.szTip, &text);
                        let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
                        tip = text;
                    }
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                if TASKBAR_IS_NEW.swap(false, Ordering::AcqRel) {
                    added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool() || added;
                }
            }

            let _ = KillTimer(hwnd, TIMER_SYNC);
            if added {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            if let Some(icon) = icon {
                let _ = DestroyIcon(icon);
            }
            let _ = DestroyWindow(hwnd);
            *tray_ctx_slot().lock() = None;
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use winuse_common::IsolationMode;

        /// The icon was the empty window of Windows for a program without one, whatever the AI
        /// did.
        #[test]
        fn the_icon_that_windows_draws_is_the_sign() {
            use windows::Win32::Graphics::Gdi::*;
            use windows::Win32::UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL};
            // SAFETY: draws into a bitmap of its own.
            unsafe {
                let side = GetSystemMetrics(SM_CXSMICON).clamp(16, 64);
                let screen = GetDC(None);
                let dc = CreateCompatibleDC(screen);
                let bitmap = CreateCompatibleBitmap(screen, side, side);
                let before = SelectObject(dc, bitmap);
                for sign in Sign::ALL {
                    let _ = PatBlt(dc, 0, 0, side, side, WHITENESS);
                    let icon = draw_icon(sign).expect("an icon");
                    DrawIconEx(dc, 0, 0, icon, side, side, 0, None, DI_NORMAL).unwrap();
                    let _ = DestroyIcon(icon);
                    let at = |x: i32, y: i32| {
                        let c = GetPixel(dc, x * side / 16, y * side / 16).0;
                        [c & 0xff, (c >> 8) & 0xff, (c >> 16) & 0xff]
                    };
                    assert_eq!(at(0, 0), [255; 3], "the corners can be seen through");
                    let [r, g, b] = at(1, 12);
                    let amber = r > 200 && g > 120 && b < 60;
                    assert_eq!(amber, sign == Sign::Working, "{sign:?}: {r} {g} {b}");
                }
                SelectObject(dc, before);
                let _ = DeleteObject(bitmap);
                let _ = DeleteDC(dc);
                ReleaseDC(None, screen);
            }
        }

        /// "Resume" could be chosen while nothing was paused, and nothing said what the state
        /// is.
        #[test]
        fn the_menu_offers_what_can_be_done_now() {
            use windows::Win32::UI::WindowsAndMessaging::{
                GetMenuState, GetMenuStringW, MF_BYCOMMAND, MF_BYPOSITION,
            };
            let rt = RuntimeState::new(IsolationMode::Host);
            // What can be chosen of pause, resume and stop, whether look only is ticked, and the
            // first line.
            let look = |rt: &RuntimeState| {
                // SAFETY: a menu that is never shown.
                unsafe {
                    let menu = CreatePopupMenu().unwrap();
                    fill_menu(menu, rt, false);
                    let has = |id: usize, flag: MENU_ITEM_FLAGS| {
                        GetMenuState(menu, id as u32, MF_BYCOMMAND) & flag.0 != 0
                    };
                    let free = [CMD_TAKEOVER, CMD_RESUME, CMD_ESTOP].map(|id| !has(id, MF_GRAYED));
                    let ticked = has(CMD_LOOK_ONLY, MF_CHECKED);
                    let mut text = [0u16; 120];
                    let n = GetMenuStringW(menu, 0, Some(&mut text), MF_BYPOSITION);
                    let _ = DestroyMenu(menu);
                    (free, ticked, String::from_utf16_lossy(&text[..n as usize]))
                }
            };
            let (free, ticked, first) = look(&rt);
            assert_eq!((free, ticked), ([true, false, true], false));
            assert!(
                first.starts_with("DeskUse ") && first.ends_with("Ready"),
                "{first}"
            );
            rt.set_look_only(true);
            assert!(look(&rt).1);
            assert!(look(&rt).2.contains("only look"), "{}", look(&rt).2);
            rt.set_human_takeover(true);
            assert_eq!(look(&rt).0, [false, true, true]);
            rt.trigger_emergency_stop("test");
            assert_eq!(look(&rt).0, [false, true, false]);
        }

        /// Security review S-07 / S-01: the tray's "open console" and "resume" are not for
        /// the server's own clicks; stopping and pausing must never be held back. Only the
        /// two predicates are called: the command handler itself opens a browser or writes
        /// the registry.
        #[test]
        fn only_console_and_resume_are_refused_after_the_servers_own_input() {
            let rt = RuntimeState::new(IsolationMode::Host);
            for gated in [CMD_OPEN_UI, CMD_RESUME] {
                assert!(command_needs_a_person(&rt, gated));
            }
            // To hold the AI back is always possible, to let it act again is not.
            assert!(!command_needs_a_person(&rt, CMD_LOOK_ONLY));
            rt.set_look_only(true);
            assert!(command_needs_a_person(&rt, CMD_LOOK_ONLY));
            for free in [
                CMD_ESTOP,
                CMD_TAKEOVER,
                CMD_EXIT,
                CMD_COPY_MCP,
                CMD_COPY_PAIRING,
                CMD_TOGGLE_AUTOSTART,
                0,
            ] {
                assert!(!command_needs_a_person(&rt, free), "{free}");
            }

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
