use std::path::Path;
use std::sync::Once;

use winuse_common::{MonitorInfo, Rect, WindowInfo};

#[cfg(windows)]
use crate::input::vk_input;
#[cfg(windows)]
use crate::rights::{may_take_the_front_from, rights_of, with_the_front, Rights};
#[cfg(windows)]
use windows::core::PWSTR;
#[cfg(windows)]
use windows::Win32::Foundation::{
    GetLastError, BOOL, ERROR_TIMEOUT, HWND, LPARAM, POINT, RECT, WPARAM,
};
#[cfg(windows)]
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, GetWindowRgnBox, MonitorFromPoint, HDC, HMONITOR,
    MONITORINFOEXW, MONITOR_DEFAULTTONULL,
};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{IsWindowEnabled, SendInput, INPUT, VK_MENU};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetAncestor, GetClassNameW, GetForegroundWindow,
    GetLastActivePopup, GetLayeredWindowAttributes, GetSystemMetrics, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsHungAppWindow,
    IsIconic, IsWindow, IsWindowVisible, IsZoomed, MoveWindow, PostMessageW, SendMessageTimeoutW,
    SetForegroundWindow, SetWindowPos, ShowWindow, ShowWindowAsync, WindowFromPoint, GA_ROOT,
    GA_ROOTOWNER, GWL_EXSTYLE, GWL_STYLE, GW_OWNER, HWND_TOP, LAYERED_WINDOW_ATTRIBUTES_FLAGS,
    LWA_ALPHA, LWA_COLORKEY, SMTO_ABORTIFHUNG, SMTO_BLOCK, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, WM_CLOSE, WM_NULL, WS_CAPTION,
    WS_EX_LAYERED, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};

static DPI_INIT: Once = Once::new();

/// Enable Per-Monitor DPI v2 awareness once per process.
pub fn init_dpi_awareness() {
    #[cfg(windows)]
    DPI_INIT.call_once(|| unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    });
}

#[cfg(windows)]
pub fn virtual_screen_rect() -> Rect {
    init_dpi_awareness();
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        Rect::new(x, y, x + w, y + h)
    }
}

#[cfg(not(windows))]
pub fn virtual_screen_rect() -> Rect {
    Rect::new(0, 0, 1920, 1080)
}

/// Returns true iff physical screen coordinate `(x, y)` falls on an actual connected display
/// monitor (rejects both out-of-bounds coordinates and dead gaps in heterogeneous multi-monitor
/// layouts, and fails closed if display metrics are unavailable).
#[cfg(windows)]
pub fn is_point_on_any_monitor(x: i32, y: i32) -> bool {
    init_dpi_awareness();
    unsafe { !MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL).is_invalid() }
}

#[cfg(not(windows))]
pub fn is_point_on_any_monitor(x: i32, y: i32) -> bool {
    let vs = virtual_screen_rect();
    vs.width() > 0
        && vs.height() > 0
        && x >= vs.left
        && x < vs.right
        && y >= vs.top
        && y < vs.bottom
}

/// Verify that a cached child control `native_hwnd` is still a live Win32 window AND currently
/// belongs to top-level `root_hwnd` (prevents Win32 HWND handle reuse from dispatching background
/// PostMessage input to an unrelated window).
#[cfg(windows)]
pub fn is_valid_child_of_root(native_hwnd: isize, root_hwnd: isize) -> bool {
    if native_hwnd == 0 || root_hwnd == 0 || native_hwnd == root_hwnd {
        return false;
    }
    let child = HWND(native_hwnd as *mut std::ffi::c_void);
    let expected_root = HWND(root_hwnd as *mut std::ffi::c_void);
    unsafe {
        if !IsWindow(child).as_bool() || !IsWindow(expected_root).as_bool() {
            return false;
        }
        GetAncestor(child, GA_ROOT) == expected_root
    }
}

#[cfg(not(windows))]
pub fn is_valid_child_of_root(_native_hwnd: isize, _root_hwnd: isize) -> bool {
    false
}

#[cfg(windows)]
pub fn list_monitors() -> Vec<MonitorInfo> {
    init_dpi_awareness();
    let mut monitors: Vec<MonitorInfo> = Vec::new();
    unsafe extern "system" fn enum_cb(
        hmon: HMONITOR,
        _hdc: HDC,
        _rc: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<MonitorInfo>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut _).as_bool() {
            let mut dpi_x = 96u32;
            let mut dpi_y = 96u32;
            let _ = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
            let r = info.monitorInfo.rcMonitor;
            let w = info.monitorInfo.rcWork;
            let name_len = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let name = String::from_utf16_lossy(&info.szDevice[..name_len]);
            let is_primary = (info.monitorInfo.dwFlags & 1) != 0;
            list.push(MonitorInfo {
                index: list.len(),
                name,
                is_primary,
                rect: Rect::new(r.left, r.top, r.right, r.bottom),
                work_rect: Rect::new(w.left, w.top, w.right, w.bottom),
                dpi_x,
                dpi_y,
                scale_factor: (dpi_x as f64) / 96.0,
            });
        }
        BOOL(1)
    }

    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_cb),
            LPARAM(&mut monitors as *mut Vec<MonitorInfo> as isize),
        );
    }

    // Place primary monitor first at index 0.
    monitors.sort_by_key(|m| !m.is_primary);
    for (idx, m) in monitors.iter_mut().enumerate() {
        m.index = idx;
    }
    monitors
}

#[cfg(not(windows))]
pub fn list_monitors() -> Vec<MonitorInfo> {
    Vec::new()
}

/// The path of the program that a process runs.
#[cfg(windows)]
pub(crate) fn program_file(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: the buffer lives during the call and has the length it is said to have.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = [0u16; 520];
        let mut length = path.len() as u32;
        let known = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let _ = windows::Win32::Foundation::CloseHandle(process);
        known.ok()?;
        (length > 0).then(|| String::from_utf16_lossy(&path[..length as usize]))
    }
}

#[cfg(windows)]
pub fn process_name_for_pid(pid: u32) -> String {
    let Some(path) = program_file(pid) else {
        return String::new();
    };
    let name = Path::new(&path).file_name().and_then(|name| name.to_str());
    name.map(str::to_string).unwrap_or(path)
}

#[cfg(windows)]
pub fn get_window_info(hwnd_val: isize) -> Option<WindowInfo> {
    if hwnd_val == 0 {
        return None;
    }
    let hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return None;
        }
        let fg = GetForegroundWindow();
        let title = read_window_title(hwnd);
        let class_name = read_window_class(hwnd);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process_name = process_name_for_pid(pid);
        let rect = read_window_rect(hwnd);
        let is_visible = IsWindowVisible(hwnd).as_bool();
        let is_minimized = IsIconic(hwnd).as_bool();
        let is_maximized = IsZoomed(hwnd).as_bool();
        let is_responding = !IsHungAppWindow(hwnd).as_bool();

        Some(WindowInfo {
            hwnd: hwnd_val,
            title,
            process_name,
            pid,
            class_name,
            rect,
            is_visible,
            is_minimized,
            is_maximized,
            is_foreground: fg == hwnd,
            is_responding,
        })
    }
}

#[cfg(not(windows))]
pub fn get_window_info(_hwnd_val: isize) -> Option<WindowInfo> {
    None
}

#[cfg(windows)]
pub fn get_foreground_window_info() -> Option<WindowInfo> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return None;
        }
        get_window_info(fg.0 as isize)
    }
}

#[cfg(not(windows))]
pub fn get_foreground_window_info() -> Option<WindowInfo> {
    None
}

#[cfg(windows)]
pub fn get_root_window_hwnd(hwnd_val: isize) -> isize {
    if hwnd_val == 0 {
        return 0;
    }
    unsafe {
        let hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
        if !IsWindow(hwnd).as_bool() {
            return hwnd_val;
        }
        let root = windows::Win32::UI::WindowsAndMessaging::GetAncestor(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::GA_ROOT,
        );
        if !root.0.is_null() {
            root.0 as isize
        } else {
            hwnd_val
        }
    }
}

#[cfg(not(windows))]
pub fn get_root_window_hwnd(hwnd_val: isize) -> isize {
    hwnd_val
}

/// Keeps the title that [`set_console_title`] replaced and puts it back when dropped.
pub struct ConsoleTitleGuard {
    #[cfg_attr(not(windows), allow(dead_code))]
    previous: Option<Vec<u16>>,
}

/// Give the console window that this process writes to the title `title`, until the returned
/// guard is dropped. Without a console (started hidden, or with redirected output and no
/// window) nothing happens.
///
/// The server prints its start-up banner (with the pairing code) and its log to that window.
/// The window belongs to the terminal program, not to the server, so nothing marks it as one
/// of the server's own. With one of the protected titles it is treated like the console
/// page: blacked out in screenshots and refused as a target of input. A terminal that is set
/// up to ignore the titles of the programs it runs keeps its own title and is not covered.
#[cfg(windows)]
pub fn set_console_title(title: &str) -> ConsoleTitleGuard {
    use windows::Win32::System::Console::{GetConsoleTitleW, SetConsoleTitleW};
    unsafe {
        let mut buf = vec![0u16; 1024];
        let len = GetConsoleTitleW(&mut buf) as usize;
        let previous = (len > 0 && len < buf.len()).then(|| {
            buf.truncate(len);
            buf.push(0);
            buf
        });
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = SetConsoleTitleW(windows::core::PCWSTR(wide.as_ptr()));
        ConsoleTitleGuard { previous }
    }
}

#[cfg(not(windows))]
pub fn set_console_title(_title: &str) -> ConsoleTitleGuard {
    ConsoleTitleGuard { previous: None }
}

impl Drop for ConsoleTitleGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some(previous) = self.previous.take() {
            unsafe {
                let _ = windows::Win32::System::Console::SetConsoleTitleW(windows::core::PCWSTR(
                    previous.as_ptr(),
                ));
            }
        }
    }
}

/// The window at the top of the owner chain of `hwnd_val`'s root (`GA_ROOTOWNER`): for a
/// dialog or popup that is owned by another window, the window that owns it. Returns
/// `hwnd_val` itself when it has no owner or is not a window.
#[cfg(windows)]
pub fn get_root_owner_window_hwnd(hwnd_val: isize) -> isize {
    if hwnd_val == 0 {
        return 0;
    }
    unsafe {
        let hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
        if !IsWindow(hwnd).as_bool() {
            return hwnd_val;
        }
        let owner = GetAncestor(hwnd, GA_ROOTOWNER);
        if !owner.0.is_null() {
            owner.0 as isize
        } else {
            hwnd_val
        }
    }
}

#[cfg(not(windows))]
pub fn get_root_owner_window_hwnd(hwnd_val: isize) -> isize {
    hwnd_val
}

#[cfg(windows)]
pub fn window_from_point(x: i32, y: i32) -> Option<WindowInfo> {
    unsafe {
        let hwnd = WindowFromPoint(POINT { x, y });
        if hwnd.0.is_null() {
            return None;
        }
        let root = windows::Win32::UI::WindowsAndMessaging::GetAncestor(
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::GA_ROOT,
        );
        let target = if !root.0.is_null() { root } else { hwnd };
        get_window_info(target.0 as isize)
    }
}

#[cfg(not(windows))]
pub fn window_from_point(_x: i32, _y: i32) -> Option<WindowInfo> {
    None
}

#[cfg(windows)]
pub fn list_windows() -> Vec<WindowInfo> {
    windows_from_front_to_back(false)
        .into_iter()
        .map(|w| w.info)
        .collect()
}

/// A top-level window that is on the screen.
#[cfg(windows)]
pub(crate) struct ShownWindow {
    pub info: WindowInfo,
    /// It is one that [`list_windows`] tells about, with a title and a size of its own.
    pub listed: bool,
}

/// Everything that is on the screen, from front to back, also menus, tool windows and windows
/// without a title.
#[cfg(windows)]
pub(crate) fn list_shown_windows() -> Vec<ShownWindow> {
    windows_from_front_to_back(true)
}

#[cfg(windows)]
fn windows_from_front_to_back(all: bool) -> Vec<ShownWindow> {
    init_dpi_awareness();
    struct Collected {
        all: bool,
        windows: Vec<ShownWindow>,
    }
    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let found = &mut *(lparam.0 as *mut Collected);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        // Skip cloaked UWP/Win11 background windows.
        let mut cloaked: u32 = 0;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return BOOL(1);
        }
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let named =
            (ex_style & WS_EX_TOOLWINDOW.0) == 0 && !read_window_title(hwnd).trim().is_empty();
        // Decoration that clicks go through, a shadow for example, is no window for anybody.
        let decoration = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
        if !named && (!found.all || ex_style & decoration == decoration) {
            return BOOL(1);
        }
        if let Some(info) = get_window_info(hwnd.0 as isize) {
            let large = info.rect.width() >= 20 && info.rect.height() >= 20;
            if (named && large) || (found.all && info.rect.is_valid()) {
                found.windows.push(ShownWindow {
                    listed: named && large,
                    info,
                });
            }
        }
        BOOL(1)
    }

    let mut found = Collected {
        all,
        windows: Vec::with_capacity(64),
    };
    // SAFETY: the callback gets the structure back that is passed here, only during the call.
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&raw mut found as isize));
    }
    found.windows
}

/// Whether nothing behind this window can be seen through it, for certain. Windows does not say
/// so for windows that draw their own transparency, so only kinds count that are known not to:
/// ordinary windows with a title bar, and the windows of browsers and Electron, which have no
/// title bar when they are transparent. Terminals can be set to let shine through what is
/// behind them, so they never count.
#[cfg(windows)]
pub(crate) fn hides_what_is_behind(window: &WindowInfo) -> bool {
    const TERMINALS: [&str; 5] = [
        "windowsterminal.exe",
        "wezterm-gui.exe",
        "hyper.exe",
        "tabby.exe",
        "warp.exe",
    ];
    let program = window.process_name.to_ascii_lowercase();
    if TERMINALS.contains(&program.as_str()) {
        return false;
    }
    let hwnd = HWND(window.hwnd as *mut std::ffi::c_void);
    // SAFETY: plain questions about a window; one that is gone answers with an error.
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let has = |flag: u32| ex_style & flag != 0;
        if style & WS_CAPTION.0 != WS_CAPTION.0 || window.is_minimized || has(WS_EX_TRANSPARENT.0) {
            return false;
        }
        if has(WS_EX_LAYERED.0) {
            let mut alpha = 0u8;
            let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
            let known =
                GetLayeredWindowAttributes(hwnd, None, Some(&mut alpha), Some(&mut flags)).is_ok();
            let see_through =
                flags.contains(LWA_COLORKEY) || (flags.contains(LWA_ALPHA) && alpha != 255);
            if !known || see_through {
                return false;
            }
        }
        // With a region it has another shape than its rectangle.
        let mut shape = RECT::default();
        if GetWindowRgnBox(hwnd, &mut shape).0 != 0 {
            return false;
        }
        match window.class_name.as_str() {
            "Chrome_WidgetWin_1" | "MozillaWindowClass" => true,
            // Toolkits whose windows can be transparent with a title bar.
            "Window Class" | "GLFW30" => false,
            _ => !has(WS_EX_NOREDIRECTIONBITMAP.0),
        }
    }
}

#[cfg(not(windows))]
pub fn list_windows() -> Vec<WindowInfo> {
    Vec::new()
}

/// Return the index of the monitor containing the center of `hwnd_val` (falls back to 0).
pub fn monitor_index_for_hwnd(hwnd_val: isize) -> i32 {
    monitor_of_window(hwnd_val).unwrap_or(0)
}

/// The monitor that shows a window. `None` when it is closed or minimized.
pub fn monitor_of_window(hwnd_val: isize) -> Option<i32> {
    let win = get_window_info(hwnd_val)?;
    let (cx, cy) = win.rect.center();
    let monitors = list_monitors();
    if let Some(m) = monitors
        .iter()
        .find(|m| cx >= m.rect.left && cx < m.rect.right && cy >= m.rect.top && cy < m.rect.bottom)
    {
        return Some(m.index as i32);
    }
    let some_of_it = monitors.iter().find(|m| m.rect.intersects(&win.rect))?;
    Some(some_of_it.index as i32)
}

#[cfg(windows)]
pub(crate) unsafe fn is_hwnd_owned_by_hwnd(candidate: HWND, ancestor: HWND) -> bool {
    if candidate.0.is_null() || ancestor.0.is_null() {
        return false;
    }
    let mut cur = candidate;
    for _ in 0..8 {
        match GetWindow(cur, GW_OWNER) {
            Ok(owner) if !owner.0.is_null() => {
                if owner == ancestor {
                    return true;
                }
                if owner == cur {
                    break;
                }
                cur = owner;
            }
            _ => break,
        }
    }
    false
}

#[cfg(windows)]
unsafe fn is_unframed_popup(hwnd: HWND) -> bool {
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    (style & WS_POPUP.0) != 0 && (style & WS_CAPTION.0) == 0
}

/// Resolve any child/control HWND to its top-level root window HWND.
#[cfg(windows)]
pub fn window_root_hwnd(hwnd_val: isize) -> isize {
    if hwnd_val == 0 {
        return 0;
    }
    unsafe {
        let hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
        let root = GetAncestor(hwnd, GA_ROOT);
        if !root.0.is_null() {
            root.0 as isize
        } else {
            hwnd_val
        }
    }
}

#[cfg(not(windows))]
pub fn window_root_hwnd(hwnd_val: isize) -> isize {
    hwnd_val
}

/// A visible top-level window: what can be read without asking it or its program anything.
#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TopLevel {
    pub hwnd: isize,
    /// The window it belongs to in the end: itself, or for a dialog the main window.
    pub main: isize,
    pub rect: Rect,
}

/// All visible top-level windows, in a fraction of a millisecond.
#[cfg(windows)]
pub(crate) fn top_level_windows() -> Vec<TopLevel> {
    unsafe extern "system" fn note(hwnd: HWND, list: LPARAM) -> BOOL {
        let list = &mut *(list.0 as *mut Vec<TopLevel>);
        let mut at = RECT::default();
        if IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut at).is_ok() {
            list.push(TopLevel {
                hwnd: hwnd.0 as isize,
                main: main_window_of(hwnd.0 as isize),
                rect: Rect::new(at.left, at.top, at.right, at.bottom),
            });
        }
        BOOL(1)
    }
    let mut list: Vec<TopLevel> = Vec::with_capacity(256);
    // SAFETY: the callback gets the list back that is passed here, only during the call.
    unsafe {
        let _ = EnumWindows(Some(note), LPARAM(&raw mut list as isize));
    }
    list
}

/// The window a dialog or a menu belongs to in the end; an ordinary window is its own.
#[cfg(windows)]
pub(crate) fn main_window_of(hwnd: isize) -> isize {
    // SAFETY: a plain call.
    let main = unsafe { GetAncestor(HWND(hwnd as *mut std::ffi::c_void), GA_ROOTOWNER) };
    if main.0.is_null() {
        hwnd
    } else {
        main.0 as isize
    }
}

/// The top-level window at a point of the screen, 0 when there is none.
#[cfg(windows)]
pub(crate) fn top_level_window_at((x, y): (i32, i32)) -> isize {
    // SAFETY: plain calls.
    unsafe {
        let there = WindowFromPoint(POINT { x, y });
        if there.0.is_null() {
            0
        } else {
            GetAncestor(there, GA_ROOT).0 as isize
        }
    }
}

#[cfg(windows)]
pub(crate) fn foreground_window() -> isize {
    // SAFETY: a plain call.
    unsafe { GetForegroundWindow().0 as isize }
}

/// The process a window belongs to, 0 when the window is gone.
#[cfg(windows)]
pub(crate) fn pid_of(hwnd: isize) -> u32 {
    let mut pid = 0;
    // SAFETY: fills in the number.
    unsafe { GetWindowThreadProcessId(HWND(hwnd as *mut std::ffi::c_void), Some(&mut pid)) };
    pid
}

/// Check whether `candidate_hwnd` belongs to the same top-level window or owner/modal chain as `target_hwnd`.
/// Unlike a PID check, two independent top-level windows of the same process (e.g. two Chrome windows)
/// return `false`.
#[cfg(windows)]
pub fn is_hwnd_owned_by_or_same(candidate_hwnd: isize, target_hwnd: isize) -> bool {
    if candidate_hwnd == 0 || target_hwnd == 0 {
        return false;
    }
    unsafe {
        let cand_raw = HWND(candidate_hwnd as *mut std::ffi::c_void);
        let tgt_raw = HWND(target_hwnd as *mut std::ffi::c_void);
        let cand = {
            let r = GetAncestor(cand_raw, GA_ROOT);
            if !r.0.is_null() {
                r
            } else {
                cand_raw
            }
        };
        let tgt = {
            let r = GetAncestor(tgt_raw, GA_ROOT);
            if !r.0.is_null() {
                r
            } else {
                tgt_raw
            }
        };
        if cand == tgt {
            return true;
        }
        if is_hwnd_owned_by_hwnd(cand, tgt) || is_hwnd_owned_by_hwnd(tgt, cand) {
            return true;
        }
        if !IsWindowEnabled(tgt).as_bool() && GetLastActivePopup(tgt) == cand {
            return true;
        }
        let tgt_root_owner = GetAncestor(tgt, GA_ROOTOWNER);
        if !tgt_root_owner.0.is_null() && tgt_root_owner != tgt {
            let cand_root_owner = GetAncestor(cand, GA_ROOTOWNER);
            if cand_root_owner == tgt_root_owner && cand != tgt_root_owner {
                return true;
            }
        }
        false
    }
}

#[cfg(not(windows))]
pub fn is_hwnd_owned_by_or_same(candidate_hwnd: isize, target_hwnd: isize) -> bool {
    candidate_hwnd != 0 && candidate_hwnd == target_hwnd
}

/// Check whether the current foreground window IS `target_hwnd` or an owned modal dialog / popup
/// of `target_hwnd`. Crucially, a separate top-level window from the same process (such as a second
/// Chrome window hosting Gemini) does NOT satisfy this check.
#[cfg(windows)]
pub fn is_window_same_app_foreground(target_hwnd: isize, _target_pid: u32) -> bool {
    if target_hwnd == 0 {
        return false;
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let target = HWND(target_hwnd as *mut std::ffi::c_void);
        if fg == target {
            return true;
        }
        if is_hwnd_owned_by_hwnd(fg, target) {
            return true;
        }
        if !IsWindowEnabled(target).as_bool() && GetLastActivePopup(target) == fg {
            return true;
        }
        let tgt_owner = GetAncestor(target, GA_ROOTOWNER);
        if !tgt_owner.0.is_null() && tgt_owner != target {
            let fg_owner = GetAncestor(fg, GA_ROOTOWNER);
            if fg_owner == tgt_owner && fg != tgt_owner {
                return true;
            }
        }
        false
    }
}

#[cfg(not(windows))]
pub fn is_window_same_app_foreground(_target_hwnd: isize, _target_pid: u32) -> bool {
    false
}

/// Sample 5 points (center + 4 inset corners) of `rect` with `WindowFromPoint` to detect whether
/// another top-level window is visibly occluding `hwnd_val`.
#[cfg(windows)]
pub fn is_window_occluded(hwnd_val: isize, rect: Rect, target_pid: u32) -> bool {
    if hwnd_val == 0 || !rect.is_valid() || rect.width() < 20 || rect.height() < 20 {
        return false;
    }
    let vscreen = virtual_screen_rect();
    let vis = Rect::new(
        rect.left.max(vscreen.left),
        rect.top.max(vscreen.top),
        rect.right.min(vscreen.right),
        rect.bottom.min(vscreen.bottom),
    );
    if !vis.is_valid() || vis.width() < 16 || vis.height() < 16 {
        return true;
    }
    let dx = ((vis.width() as f64) * 0.15).round() as i32;
    let dy = ((vis.height() as f64) * 0.15).round() as i32;
    let (cx, cy) = vis.center();
    let sample_points = [
        (cx, cy),
        (vis.left + dx, vis.top + dy),
        (vis.right - 1 - dx, vis.top + dy),
        (vis.left + dx, vis.bottom - 1 - dy),
        (vis.right - 1 - dx, vis.bottom - 1 - dy),
    ];

    let target = HWND(hwnd_val as *mut std::ffi::c_void);
    let target_owner = unsafe { GetAncestor(target, GA_ROOTOWNER) };

    let mut occluded_count = 0usize;
    for (idx, (px, py)) in sample_points.iter().enumerate() {
        unsafe {
            let hit = WindowFromPoint(POINT { x: *px, y: *py });
            if hit.0.is_null() {
                continue;
            }
            let root = GetAncestor(hit, GA_ROOT);
            let top = if !root.0.is_null() { root } else { hit };
            if top == target || is_hwnd_owned_by_hwnd(top, target) {
                continue;
            }
            let mut hit_pid = 0u32;
            GetWindowThreadProcessId(top, Some(&mut hit_pid));
            // Allow same-process unframed dropdown/search popups, but treat a separate top-level
            // captioned window (e.g. a second Chrome window) as genuine occlusion.
            if hit_pid == target_pid && target_pid != 0 && is_unframed_popup(top) {
                continue;
            }
            let hit_owner = GetAncestor(top, GA_ROOTOWNER);
            if !target_owner.0.is_null() && target_owner != target && hit_owner == target_owner {
                continue;
            }
            // Center occluded OR >=2 corners occluded means foreground content blocks BitBlt.
            if idx == 0 {
                return true;
            }
            occluded_count += 1;
            if occluded_count >= 2 {
                return true;
            }
        }
    }
    false
}

#[cfg(not(windows))]
pub fn is_window_occluded(_hwnd_val: isize, _rect: Rect, _target_pid: u32) -> bool {
    false
}

fn expand_query_aliases(q_no_exe: &str) -> Vec<&'static str> {
    match q_no_exe {
        "wechat" | "weixin" | "微信" => vec!["wechat", "weixin", "微信"],
        "notepad" | "记事本" | "メモ帳" => vec!["notepad", "记事本", "メモ帳"],
        "explorer" | "文件资源管理器" | "エクスプローラー" => {
            vec!["explorer", "エクスプローラー"]
        }
        "vscode" | "vs code" | "code" => vec!["code", "visual studio code"],
        "word" | "winword" => vec!["winword", "word"],
        "excel" => vec!["excel"],
        "powerpoint" | "ppt" | "powerpnt" => vec!["powerpnt", "powerpoint"],
        "edge" | "msedge" => vec!["msedge", "edge"],
        "chrome" | "google chrome" => vec!["chrome"],
        "line" => vec!["line"],
        "slack" => vec!["slack"],
        "discord" => vec!["discord"],
        "teams" | "ms-teams" => vec!["ms-teams", "teams"],
        _ => Vec::new(),
    }
}

fn query_explicitly_mentions_ai_host(q_lower: &str) -> bool {
    q_lower.contains("gemini")
        || q_lower.contains("ai studio")
        || q_lower.contains("claude")
        || q_lower.contains("chatgpt")
}

/// Pure candidate resolver used by `find_window_candidates` and unit tests.
/// Priority tiers:
/// 1) Exact process name (including minimized windows & known app aliases) or exact window title
/// 2) Substring match on title or process name (non-minimized first, then minimized)
///
/// Filters out AI host browser tabs unless the query explicitly names an AI host or no other window matches.
pub fn find_window_candidates_in_list(query: &str, windows: &[WindowInfo]) -> Vec<WindowInfo> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let q_no_exe = q.strip_suffix(".exe").unwrap_or(&q);
    let aliases = expand_query_aliases(q_no_exe);
    let allow_ai_host = query_explicitly_mentions_ai_host(&q);

    let matches_proc_exact = |w: &WindowInfo| -> bool {
        let proc_l = w.process_name.to_ascii_lowercase();
        let proc_stem = proc_l.strip_suffix(".exe").unwrap_or(&proc_l);
        proc_l == q || proc_stem == q_no_exe || aliases.contains(&proc_stem)
    };
    let matches_title_exact = |w: &WindowInfo| -> bool {
        let title_l = w.title.to_ascii_lowercase();
        title_l == q || aliases.contains(&title_l.as_str())
    };
    let matches_substring = |w: &WindowInfo| -> bool {
        let title_l = w.title.to_ascii_lowercase();
        let proc_l = w.process_name.to_ascii_lowercase();
        title_l.contains(&q)
            || proc_l.contains(q_no_exe)
            || aliases
                .iter()
                .any(|a| title_l.contains(a) || proc_l.contains(a))
    };

    let filter_ai_pool = |pool: Vec<WindowInfo>| -> Vec<WindowInfo> {
        if allow_ai_host || pool.is_empty() {
            return pool;
        }
        let non_ai: Vec<WindowInfo> = pool
            .iter()
            .filter(|w| !is_ai_host_browser_window(w))
            .cloned()
            .collect();
        if !non_ai.is_empty() {
            return non_ai;
        }
        // Only allow falling back to AI host window if query explicitly targeted its browser process name.
        if pool.iter().all(matches_proc_exact) {
            pool
        } else {
            Vec::new()
        }
    };

    let collapse_single_process = |mut pool: Vec<WindowInfo>| -> Vec<WindowInfo> {
        if pool.len() <= 1 {
            return pool;
        }
        // If all candidates share the same process and exactly one is non-minimized, pick it.
        let first_proc = pool[0].process_name.to_ascii_lowercase();
        if pool
            .iter()
            .all(|w| w.process_name.to_ascii_lowercase() == first_proc)
        {
            let non_min: Vec<WindowInfo> =
                pool.iter().filter(|w| !w.is_minimized).cloned().collect();
            if non_min.len() == 1 {
                return non_min;
            }
            if !non_min.is_empty() {
                pool = non_min;
            }
        }
        pool.truncate(8);
        pool
    };

    // Tier 1: Exact process name (including minimized!) or exact title.
    let exact: Vec<WindowInfo> = windows
        .iter()
        .filter(|w| matches_proc_exact(w) || matches_title_exact(w))
        .cloned()
        .collect();
    let exact = filter_ai_pool(exact);
    if !exact.is_empty() {
        return collapse_single_process(exact);
    }

    // Tier 2: Non-minimized substring matches on title or process name.
    let sub_active: Vec<WindowInfo> = windows
        .iter()
        .filter(|w| !w.is_minimized && matches_substring(w))
        .cloned()
        .collect();
    let sub_active = filter_ai_pool(sub_active);
    if !sub_active.is_empty() {
        return collapse_single_process(sub_active);
    }

    // Tier 3: Minimized substring matches.
    let sub_min: Vec<WindowInfo> = windows
        .iter()
        .filter(|w| w.is_minimized && matches_substring(w))
        .cloned()
        .collect();
    let sub_min = filter_ai_pool(sub_min);
    collapse_single_process(sub_min)
}

#[cfg(windows)]
fn direct_owner_hwnd(hwnd_val: isize) -> Option<isize> {
    if hwnd_val == 0 {
        return None;
    }
    unsafe {
        let owner = GetWindow(HWND(hwnd_val as *mut std::ffi::c_void), GW_OWNER).ok()?;
        let val = owner.0 as isize;
        if val != 0 && val != hwnd_val {
            Some(val)
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
fn direct_owner_hwnd(_hwnd_val: isize) -> Option<isize> {
    None
}

#[cfg(windows)]
fn is_window_enabled_hwnd(hwnd_val: isize) -> bool {
    if hwnd_val == 0 {
        return true;
    }
    unsafe { IsWindowEnabled(HWND(hwnd_val as *mut std::ffi::c_void)).as_bool() }
}

#[cfg(not(windows))]
fn is_window_enabled_hwnd(_hwnd_val: isize) -> bool {
    true
}

/// Collapse main-window + owned **modal** dialog pairs (e.g. Notepad disabled behind a "Save As"
/// dialog) so targeting the app by process name resolves cleanly to the active modal dialog instead
/// of failing AMBIGUOUS. Modeless owned tool windows (e.g. "Find" bar where the parent stays
/// enabled) and two independent top-level windows remain untouched.
pub fn disambiguate_owned_modal_candidates<F, E>(
    candidates: Vec<WindowInfo>,
    owner_of: F,
    is_enabled: E,
) -> Vec<WindowInfo>
where
    F: Fn(isize) -> Option<isize>,
    E: Fn(isize) -> bool,
{
    if candidates.len() <= 1 {
        return candidates;
    }
    let hwnd_set: std::collections::HashSet<isize> = candidates.iter().map(|w| w.hwnd).collect();
    let mut modal_disabled_parents: std::collections::HashSet<isize> =
        std::collections::HashSet::new();

    for w in &candidates {
        let mut cur = w.hwnd;
        for _ in 0..8 {
            let Some(owner) = owner_of(cur) else {
                break;
            };
            if owner == cur || owner == 0 {
                break;
            }
            if hwnd_set.contains(&owner) && !is_enabled(owner) {
                modal_disabled_parents.insert(owner);
            }
            cur = owner;
        }
    }

    if modal_disabled_parents.is_empty() {
        return candidates;
    }
    let filtered: Vec<WindowInfo> = candidates
        .into_iter()
        .filter(|w| !modal_disabled_parents.contains(&w.hwnd))
        .collect();
    if filtered.is_empty() {
        Vec::new()
    } else {
        filtered
    }
}

/// Find ranked candidate top-level windows matching a title or process name query.
pub fn find_window_candidates(query: &str) -> Vec<WindowInfo> {
    let windows = list_windows();
    let hits = find_window_candidates_in_list(query, &windows);
    disambiguate_owned_modal_candidates(hits, direct_owner_hwnd, is_window_enabled_hwnd)
}

/// [`find_window_candidates_in_list`] for a caller that must not learn the titles of some
/// windows: a window for which `title_is_hidden` is true can be found by its process name
/// only, as if it had no title. Whether a query matches is then no answer about that title.
/// The windows that are returned are the real ones, titles included.
pub fn find_window_candidates_in_list_hiding_titles(
    query: &str,
    windows: &[WindowInfo],
    title_is_hidden: impl Fn(&WindowInfo) -> bool,
) -> Vec<WindowInfo> {
    let masked: Vec<WindowInfo> = windows
        .iter()
        .map(|w| {
            if title_is_hidden(w) {
                WindowInfo {
                    title: String::new(),
                    ..w.clone()
                }
            } else {
                w.clone()
            }
        })
        .collect();
    find_window_candidates_in_list(query, &masked)
        .into_iter()
        .filter_map(|hit| windows.iter().find(|w| w.hwnd == hit.hwnd).cloned())
        .collect()
}

/// [`find_window_candidates`] with hidden titles; see
/// [`find_window_candidates_in_list_hiding_titles`].
pub fn find_window_candidates_hiding_titles(
    query: &str,
    title_is_hidden: impl Fn(&WindowInfo) -> bool,
) -> Vec<WindowInfo> {
    let windows = list_windows();
    let hits = find_window_candidates_in_list_hiding_titles(query, &windows, title_is_hidden);
    disambiguate_owned_modal_candidates(hits, direct_owner_hwnd, is_window_enabled_hwnd)
}

/// Find a visible top-level window matching a title or process name query (case-insensitive).
pub fn find_window_by_query(query: &str) -> Option<WindowInfo> {
    find_window_candidates(query).into_iter().next()
}

/// Whether it is the window of a web browser.
pub fn is_browser_window(win: &WindowInfo) -> bool {
    matches!(
        win.process_name.to_ascii_lowercase().as_str(),
        "chrome.exe" | "msedge.exe" | "brave.exe" | "firefox.exe" | "arc.exe" | "opera.exe"
    )
}

/// Detect whether a window is a web browser hosting an AI web chat (Gemini / AI Studio / Claude / ChatGPT),
/// which commonly steals focus when clicking browser-side "Allow" confirmation popups.
pub fn is_ai_host_browser_window(win: &WindowInfo) -> bool {
    if !is_browser_window(win) {
        return false;
    }
    let title_l = win.title.to_ascii_lowercase();
    title_l.contains("gemini")
        || title_l.contains("google ai studio")
        || title_l.contains("claude")
        || title_l.contains("chatgpt")
}

/// Compute the bounding rectangle covering a target window AND any visible floating popups/dropdowns
/// genuinely belonging to that window (see [`floating_popups`]).
#[cfg(windows)]
pub fn union_process_visible_rect(hwnd_val: isize) -> Option<Rect> {
    let base = get_window_info(hwnd_val)?.rect;
    if !base.is_valid() {
        return None;
    }
    let union = floating_popups(hwnd_val)
        .into_iter()
        .fold(base, |u, (_, r)| {
            Rect::new(
                u.left.min(r.left),
                u.top.min(r.top),
                u.right.max(r.right),
                u.bottom.max(r.bottom),
            )
        });
    // Clamp to virtual screen bounds, there is nothing to capture outside.
    let vscreen = virtual_screen_rect();
    let clamped = Rect::new(
        union.left.max(vscreen.left),
        union.top.max(vscreen.top),
        union.right.min(vscreen.right),
        union.bottom.min(vscreen.bottom),
    );
    Some(if clamped.is_valid() { clamped } else { base })
}

/// The visible windows that float above a window and genuinely belong to it, topmost first:
/// owned dialogs, context menus, dropdowns and lists of suggestions. The Windows shell (taskbar,
/// desktop) and other main windows of the same process are not among them.
#[cfg(windows)]
pub fn floating_popups(hwnd_val: isize) -> Vec<(isize, Rect)> {
    let Some(base) = get_window_info(hwnd_val).filter(|w| w.rect.is_valid()) else {
        return Vec::new();
    };
    let target_hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
    let target_root_owner = unsafe { GetAncestor(target_hwnd, GA_ROOTOWNER) };
    let target_pid = base.pid;
    let base_rect = base.rect;

    struct Ctx {
        target_hwnd: HWND,
        target_root_owner: HWND,
        pid: u32,
        base_rect: Rect,
        popups: Vec<(isize, Rect)>,
        seen_target: bool,
    }
    let mut ctx = Ctx {
        target_hwnd,
        target_root_owner,
        pid: target_pid,
        base_rect,
        popups: Vec::new(),
        seen_target: false,
    };

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let c = &mut *(lparam.0 as *mut Ctx);
        if hwnd == c.target_hwnd {
            c.seen_target = true;
            return BOOL(1);
        }
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != c.pid {
            return BOOL(1);
        }
        // Never merge Windows shell surfaces (taskbar, desktop Progman/WorkerW, tray overflow),
        // nor the live overlay, which floats above everything.
        let class_name = read_window_class(hwnd);
        if matches!(
            class_name.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Progman"
                | "WorkerW"
                | "NotifyIconOverflowWindow"
                | "TaskListThumbnailWnd"
                | "Windows.UI.Core.CoreWindow"
        ) || class_name.starts_with("DeskUseLive")
        {
            return BOOL(1);
        }

        let mut cloaked: u32 = 0;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut std::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return BOOL(1);
        }

        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
        let is_popup_surface = (style & WS_POPUP.0) != 0
            || (ex_style & WS_EX_TOPMOST.0) != 0
            || (ex_style & WS_EX_TOOLWINDOW.0) != 0;

        let owner = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
        let root_owner = GetAncestor(hwnd, GA_ROOTOWNER);
        let owned_by_target = owner == c.target_hwnd
            || (!c.target_root_owner.0.is_null()
                && root_owner == c.target_root_owner
                && root_owner != hwnd);

        // Exclude independent captioned top-level windows of the same process (e.g. a second Chrome/Explorer window).
        if has_caption && !owned_by_target {
            return BOOL(1);
        }

        // Only merge popups/overlays that are either owned by the target OR uncaptioned popups
        // stacked ABOVE the target window in Z-order (EnumWindows iterates top-to-bottom).
        let above_target_popup = !c.seen_target && !has_caption && is_popup_surface;
        if !owned_by_target && !above_target_popup {
            return BOOL(1);
        }

        let r = read_window_rect(hwnd);
        if r.width() >= 24 && r.height() >= 24 && r.width() <= 1920 && r.height() <= 1280 {
            let near = r.right >= c.base_rect.left - 400
                && r.left <= c.base_rect.right + 400
                && r.bottom >= c.base_rect.top - 400
                && r.top <= c.base_rect.bottom + 400;
            if near {
                c.popups.push((hwnd.0 as isize, r));
            }
        }
        BOOL(1)
    }

    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.popups
}

#[cfg(not(windows))]
pub fn floating_popups(_hwnd_val: isize) -> Vec<(isize, Rect)> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn union_process_visible_rect(hwnd_val: isize) -> Option<Rect> {
    get_window_info(hwnd_val).map(|w| w.rect)
}

#[cfg(windows)]
unsafe fn resolve_effective_focus_hwnd(hwnd: HWND) -> HWND {
    if !IsWindowEnabled(hwnd).as_bool() {
        let popup = GetLastActivePopup(hwnd);
        if !popup.0.is_null()
            && popup != hwnd
            && IsWindow(popup).as_bool()
            && IsWindowVisible(popup).as_bool()
        {
            return popup;
        }
    }
    hwnd
}

/// Reliable window activation using hung-window checks, modal popup resolution,
/// async `SetWindowPos`, `AttachThreadInput`, and `SetForegroundWindow`,
/// with Alt-key unlock fallback so browser confirmation popups can never leave focus stolen.
#[cfg(windows)]
pub fn focus_window(hwnd_val: isize) -> bool {
    if hwnd_val == 0 {
        return false;
    }
    let raw_hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
    unsafe {
        if !IsWindow(raw_hwnd).as_bool() {
            return false;
        }
        let hwnd = resolve_effective_focus_hwnd(raw_hwnd);
        // Never call AttachThreadInput or blocking focus APIs on a hung target window.
        if IsHungAppWindow(hwnd).as_bool() {
            return false;
        }

        let mut target_pid = 0u32;
        let target_tid = GetWindowThreadProcessId(hwnd, Some(&mut target_pid));

        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindowAsync(hwnd, SW_SHOW);
        }
        if is_window_same_app_foreground(hwnd.0 as isize, target_pid) {
            return true;
        }

        // 1. Preferred: attach input queues briefly when neither foreground nor target is hung.
        let cur_tid = GetCurrentThreadId();
        let fg = GetForegroundWindow();
        let fg_hung = !fg.0.is_null() && IsHungAppWindow(fg).as_bool();
        let fg_tid = if !fg.0.is_null() && !fg_hung {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };

        let attached_fg =
            fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
        let attached_tgt = target_tid != 0
            && target_tid != cur_tid
            && target_tid != fg_tid
            && AttachThreadInput(cur_tid, target_tid, true).as_bool();

        let _ = SetWindowPos(
            hwnd,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
        let ok = SetForegroundWindow(hwnd).as_bool()
            || is_window_same_app_foreground(hwnd.0 as isize, target_pid);

        if attached_tgt {
            let _ = AttachThreadInput(cur_tid, target_tid, false);
        }
        if attached_fg {
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        }
        let noted = |came_up: bool| {
            if came_up {
                crate::input::note_window_came_up(hwnd.0 as isize);
            }
            came_up
        };
        if noted(ok) {
            return true;
        }

        let bring = || {
            let _ = SetWindowPos(
                hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
            SetForegroundWindow(hwnd).as_bool()
                || is_window_same_app_foreground(hwnd.0 as isize, target_pid)
        };
        let rights = rights_of(foreground_window());
        // The key below counts as input, too.
        let may_take = may_take_the_front_from(rights);
        let take = || may_take && with_the_front(bring).unwrap_or(false);
        // Input does not reach a program with more rights.
        if rights == Rights::More {
            return noted(take());
        }

        // 2. Fallback: light Alt key tap releases Windows foreground lock safely.
        let inputs = [vk_input(VK_MENU, false), vk_input(VK_MENU, true)];
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        // 3. A setting of the session can hold the lock for ever.
        noted(bring() || take())
    }
}

/// Whether a window has a title bar: a dialog or a tool window has one, a menu has none.
#[cfg(windows)]
pub fn has_title_bar(hwnd: isize) -> bool {
    // SAFETY: a plain call; a window that is gone has no style.
    let style = unsafe { GetWindowLongW(HWND(hwnd as *mut std::ffi::c_void), GWL_STYLE) };
    style as u32 & WS_CAPTION.0 == WS_CAPTION.0
}

#[cfg(not(windows))]
pub fn has_title_bar(_hwnd: isize) -> bool {
    false
}

/// Bring a window to the front and wait until it is there and its program has taken note, at
/// most for `limit`. Returns at once when it is in front already.
#[cfg(windows)]
pub fn bring_to_front(hwnd: isize, pid: u32, limit: std::time::Duration) -> bool {
    use std::time::{Duration, Instant};
    let until = Instant::now() + limit;
    let mut asked: Option<Instant> = None;
    loop {
        if is_window_same_app_foreground(hwnd, pid) {
            if asked.is_some() {
                // The window learns about it through its message queue. When it has answered
                // this, keys go to the control that got the focus with it.
                is_window_answering(hwnd, Duration::from_millis(100));
            }
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        // Windows does it at once or refuses. Refusals can be a matter of the moment (a menu
        // that is still open), so it is asked again now and then.
        if asked.is_none_or(|at| at.elapsed() >= Duration::from_millis(90)) {
            focus_window(hwnd);
            asked = Some(Instant::now());
        } else {
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

#[cfg(not(windows))]
pub fn bring_to_front(_hwnd: isize, _pid: u32, _limit: std::time::Duration) -> bool {
    true
}

/// Whether the program of a window handles its messages: it answers an empty one in time. A
/// window that is gone counts as answering, there is nothing to wait for.
#[cfg(windows)]
pub fn is_window_answering(hwnd: isize, limit: std::time::Duration) -> bool {
    let mut answer = 0usize;
    // SAFETY: an empty message to a window that may be gone, and a question about it.
    unsafe {
        let sent = SendMessageTimeoutW(
            HWND(hwnd as *mut std::ffi::c_void),
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            limit.as_millis() as u32,
            Some(&mut answer),
        );
        // After some seconds Windows itself says that the program hangs, does not wait any more
        // then, and does not call it a timeout.
        sent.0 != 0
            || (GetLastError() != ERROR_TIMEOUT
                && !IsHungAppWindow(HWND(hwnd as *mut std::ffi::c_void)).as_bool())
    }
}

/// The windows inside of a window that can be seen, at every depth.
#[cfg(windows)]
pub(crate) fn windows_inside(hwnd: isize) -> Vec<isize> {
    /// More windows than any program has.
    const MOST: usize = 5_000;
    unsafe extern "system" fn note(child: HWND, list: LPARAM) -> BOOL {
        let list = &mut *(list.0 as *mut Vec<isize>);
        if IsWindowVisible(child).as_bool() {
            list.push(child.0 as isize);
        }
        (list.len() < MOST).into()
    }
    let mut found: Vec<isize> = Vec::new();
    // SAFETY: the callback gets the list back that is passed here, and runs only during the call.
    unsafe {
        let _ = EnumChildWindows(
            HWND(hwnd as *mut std::ffi::c_void),
            Some(note),
            LPARAM(&raw mut found as *mut _ as isize),
        );
    }
    found
}

/// The windows in window `hwnd` that belong to a thread of their own which does not answer. The
/// one of `hwnd` itself is not asked: whoever wants to know something of it has done that.
#[cfg(windows)]
pub(crate) fn windows_of_silent_threads(hwnd: isize, windows: &[isize]) -> Vec<isize> {
    /// A thread that needs longer for an empty message is busy.
    const ANSWERS_WITHIN: std::time::Duration = std::time::Duration::from_millis(150);
    // SAFETY: a plain call; a window that is gone has no thread.
    let thread = |hwnd: isize| unsafe {
        GetWindowThreadProcessId(HWND(hwnd as *mut std::ffi::c_void), None)
    };
    let mut known = vec![(thread(hwnd), true)];
    let is_silent = |&&inside: &&isize| {
        let thread = thread(inside);
        let answers = known.iter().find(|(known, _)| *known == thread);
        let answers = answers.map(|(_, answers)| *answers).unwrap_or_else(|| {
            let answers = is_window_answering(inside, ANSWERS_WITHIN);
            known.push((thread, answers));
            answers
        });
        !answers
    };
    windows.iter().filter(is_silent).copied().collect()
}

#[cfg(not(windows))]
pub fn focus_window(_hwnd_val: isize) -> bool {
    false
}

#[cfg(windows)]
pub fn control_window(
    hwnd_val: isize,
    action: &str,
    x: Option<i32>,
    y: Option<i32>,
    width: Option<i32>,
    height: Option<i32>,
) -> bool {
    if hwnd_val == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
    unsafe {
        if !IsWindow(hwnd).as_bool() {
            return false;
        }
        match action {
            "focus" => focus_window(hwnd_val),
            "minimize" => ShowWindowAsync(hwnd, SW_MINIMIZE).as_bool(),
            "maximize" => ShowWindowAsync(hwnd, SW_MAXIMIZE).as_bool(),
            "restore" => ShowWindowAsync(hwnd, SW_RESTORE).as_bool(),
            "close" => PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok(),
            "move_resize" => {
                let cur = read_window_rect(hwnd);
                let left = x.unwrap_or(cur.left);
                let top = y.unwrap_or(cur.top);
                let right = left + width.unwrap_or(cur.width()).max(80);
                let bottom = top + height.unwrap_or(cur.height()).max(60);
                place_window(hwnd, Rect::new(left, top, right, bottom))
            }
            _ => {
                let monitors = list_monitors();
                let on = monitor_index_for_hwnd(hwnd_val) as usize;
                let place = tile(action, read_window_rect(hwnd), on, &monitors);
                place.is_some_and(|place| place_window(hwnd, place))
            }
        }
    }
}

/// Names of the places a window can be put in, for `window_control`.
pub const WINDOW_PLACES: [&str; 10] = [
    "left_half",
    "right_half",
    "top_half",
    "bottom_half",
    "top_left",
    "top_right",
    "bottom_left",
    "bottom_right",
    "center",
    "next_monitor",
];

/// Where a window goes that is put in a place by name. `on` is the monitor it is on now.
/// `None` for a name that is not one of [`WINDOW_PLACES`].
fn tile(name: &str, window: Rect, on: usize, monitors: &[MonitorInfo]) -> Option<Rect> {
    let here = monitors.get(on).or_else(|| monitors.first())?.work_rect;
    let (cx, cy) = here.center();
    let mut place = here;
    match name {
        "left_half" => place.right = cx,
        "right_half" => place.left = cx,
        "top_half" => place.bottom = cy,
        "bottom_half" => place.top = cy,
        "top_left" => (place.right, place.bottom) = (cx, cy),
        "top_right" => (place.left, place.bottom) = (cx, cy),
        "bottom_left" => (place.right, place.top) = (cx, cy),
        "bottom_right" => (place.left, place.top) = (cx, cy),
        "center" | "next_monitor" => {
            if name == "next_monitor" {
                let there = &monitors[(on + 1) % monitors.len()];
                place = there.work_rect;
            }
            let (x, y) = place.center();
            let width = window.width().min(place.width());
            let height = window.height().min(place.height());
            let (left, top) = (x - width / 2, y - height / 2);
            place = Rect::new(left, top, left + width, top + height);
        }
        _ => return None,
    }
    Some(place)
}

/// Move a window so that what can be seen of it fills `place`. Around a window there is an
/// invisible border, which the mouse can grab; it is left out of account here, so windows
/// that are put side by side touch each other.
#[cfg(windows)]
unsafe fn place_window(hwnd: HWND, place: Rect) -> bool {
    if IsHungAppWindow(hwnd).as_bool() {
        return false;
    }
    if IsZoomed(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        let _ = ShowWindow(hwnd, SW_RESTORE);
    }
    let mut outer = RECT::default();
    if GetWindowRect(hwnd, &mut outer).is_err() {
        return false;
    }
    let seen = read_window_rect(hwnd);
    let left = place.left - (seen.left - outer.left);
    let top = place.top - (seen.top - outer.top);
    let right = place.right + (outer.right - seen.right);
    let bottom = place.bottom + (outer.bottom - seen.bottom);
    MoveWindow(hwnd, left, top, right - left, bottom - top, true).is_ok()
}

#[cfg(not(windows))]
pub fn control_window(
    _hwnd_val: isize,
    _action: &str,
    _x: Option<i32>,
    _y: Option<i32>,
    _width: Option<i32>,
    _height: Option<i32>,
) -> bool {
    false
}

#[cfg(windows)]
unsafe fn read_window_title(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len as usize) + 2];
    let copied = GetWindowTextW(hwnd, &mut buf);
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..copied as usize])
}

#[cfg(windows)]
pub(crate) unsafe fn read_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let copied = GetClassNameW(hwnd, &mut buf);
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..copied as usize])
}

#[cfg(windows)]
pub(crate) unsafe fn read_window_rect(hwnd: HWND) -> Rect {
    let mut rc = RECT::default();
    if DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        &mut rc as *mut RECT as *mut std::ffi::c_void,
        std::mem::size_of::<RECT>() as u32,
    )
    .is_ok()
        && rc.right > rc.left
        && rc.bottom > rc.top
    {
        return Rect::new(rc.left, rc.top, rc.right, rc.bottom);
    }
    let _ = GetWindowRect(hwnd, &mut rc);
    Rect::new(rc.left, rc.top, rc.right, rc.bottom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_put_in_a_place_by_name() {
        let monitor = |left: i32, width: i32, height: i32| MonitorInfo {
            rect: Rect::new(left, 0, left + width, height),
            work_rect: Rect::new(left, 0, left + width, height - 48),
            ..MonitorInfo::default()
        };
        let monitors = [monitor(0, 1920, 1080), monitor(1920, 1280, 720)];
        let window = Rect::new(300, 200, 1100, 800);
        let at = |name: &str, on: usize| tile(name, window, on, &monitors);
        assert_eq!(at("left_half", 0), Some(Rect::new(0, 0, 960, 1032)));
        assert_eq!(at("right_half", 0), Some(Rect::new(960, 0, 1920, 1032)));
        assert_eq!(at("bottom_left", 1), Some(Rect::new(1920, 336, 2560, 672)));
        assert_eq!(at("center", 0), Some(Rect::new(560, 216, 1360, 816)));
        // The next monitor is lower than the window with its taskbar left out? It fits.
        assert_eq!(at("next_monitor", 0), Some(Rect::new(2160, 36, 2960, 636)));
        assert_eq!(at("next_monitor", 1), at("center", 0));
        assert_eq!(at("somewhere", 0), None);
        for name in WINDOW_PLACES {
            assert!(at(name, 0).is_some_and(|r| r.is_valid()), "{name}");
        }
        // A window larger than the monitor is made to fit.
        let huge = Rect::new(0, 0, 4000, 3000);
        assert_eq!(
            tile("center", huge, 0, &monitors),
            Some(monitors[0].work_rect)
        );
    }

    fn mk_win(hwnd: isize, title: &str, proc_name: &str, minimized: bool) -> WindowInfo {
        WindowInfo {
            hwnd,
            title: title.to_string(),
            process_name: proc_name.to_string(),
            pid: hwnd as u32,
            is_visible: true,
            is_minimized: minimized,
            ..Default::default()
        }
    }

    #[test]
    fn find_window_prefers_exact_minimized_process_over_browser_substring_and_supports_aliases() {
        let windows = vec![
            mk_win(1, "WeChat API Docs - Google Chrome", "chrome.exe", false),
            mk_win(2, "微信", "Weixin.exe", true),
            mk_win(3, "Gemini - Google Chrome", "chrome.exe", false),
        ];

        // Alias "WeChat" -> matches minimized Weixin.exe (Tier 1 exact process) instead of Chrome doc tab!
        let hits = find_window_candidates_in_list("WeChat", &windows);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].hwnd, 2);

        // Querying "Chrome" skips the AI host browser tab ("Gemini - Google Chrome") and picks the non-AI Chrome window.
        let chrome_hits = find_window_candidates_in_list("Chrome", &windows);
        assert_eq!(chrome_hits.len(), 1);
        assert_eq!(chrome_hits[0].hwnd, 1);

        // Querying "Gemini" explicitly finds the AI host window.
        let gem_hits = find_window_candidates_in_list("Gemini", &windows);
        assert_eq!(gem_hits.len(), 1);
        assert_eq!(gem_hits[0].hwnd, 3);
    }

    #[test]
    fn find_window_returns_multiple_candidates_on_ambiguous_titles() {
        let windows = vec![
            mk_win(10, "Report Q1.txt - Notepad", "notepad.exe", false),
            mk_win(11, "Report Q2.txt - Notepad", "notepad.exe", false),
        ];
        let hits = find_window_candidates_in_list("Report", &windows);
        assert_eq!(hits.len(), 2);
        // Independent top-level windows (no owner relationship) stay ambiguous.
        let collapsed = disambiguate_owned_modal_candidates(hits, |_| None, |_| true);
        assert_eq!(collapsed.len(), 2);
    }

    #[test]
    fn owned_modal_dialog_disambiguates_only_when_parent_is_disabled() {
        let windows = vec![
            mk_win(100, "Untitled - Notepad", "notepad.exe", false),
            mk_win(101, "Save As", "notepad.exe", false),
        ];
        let hits = find_window_candidates_in_list("Notepad", &windows);
        assert_eq!(hits.len(), 2);
        // True modal dialog disables owner window (100) -> collapses to modal dialog (101).
        let resolved = disambiguate_owned_modal_candidates(
            hits.clone(),
            |h| if h == 101 { Some(100) } else { None },
            |h| h != 100,
        );
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].hwnd, 101);

        // Modeless owned window (e.g. Find dialog) leaves owner enabled -> must NOT hijack main window.
        let modeless = disambiguate_owned_modal_candidates(
            hits,
            |h| if h == 101 { Some(100) } else { None },
            |_| true,
        );
        assert_eq!(modeless.len(), 2);
    }
}
