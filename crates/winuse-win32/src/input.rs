use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use winuse_common::{clamp_drag_duration_ms, RuntimeState, WinUseError, WinUseResult};

#[cfg(windows)]
use windows::core::{PCWSTR, PWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE, HGLOBAL, HWND, LPARAM, POINT, WPARAM};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::ScreenToClient;
#[cfg(windows)]
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
#[cfg(windows)]
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
#[cfg(windows)]
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
#[cfg(windows)]
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessId, OpenProcessToken};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY, VK_APPS, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN,
    VK_END, VK_ESCAPE, VK_F1, VK_F10, VK_F11, VK_F12, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7,
    VK_F8, VK_F9, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU,
    VK_NEXT, VK_PAUSE, VK_PRIOR, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN,
    VK_SHIFT, VK_SNAPSHOT, VK_SPACE, VK_TAB, VK_UP,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::{
    ShellExecuteExW, ShellExecuteW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, PostMessageW, SetCursorPos, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOWNORMAL, WM_CHAR,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP,
};

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CF_UNICODETEXT: u32 = 13;

#[derive(Debug, Clone)]
pub struct LaunchAppResult {
    pub detail: String,
    pub pid: Option<u32>,
}

/// Release all commonly stuck modifier keys immediately (called on Emergency Stop / Human Yield).
#[cfg(windows)]
pub fn release_all_modifiers() {
    let mods = [
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
    ];
    let inputs: Vec<INPUT> = mods
        .iter()
        .map(|&vk| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        })
        .collect();
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(not(windows))]
pub fn release_all_modifiers() {}

/// Convert physical virtual-desktop pixel coordinates to SendInput absolute [0..65535] coordinates.
#[cfg(windows)]
fn to_absolute_coords(x: i32, y: i32) -> (i32, i32) {
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
        let nx = (((x - vx) as i64 * 65535) / (vw as i64 - 1).max(1)).clamp(0, 65535) as i32;
        let ny = (((y - vy) as i64 * 65535) / (vh as i64 - 1).max(1)).clamp(0, 65535) as i32;
        (nx, ny)
    }
}

/// Click at physical desktop coordinates via native SendInput, optionally restoring user cursor instantly.
#[cfg(windows)]
pub fn send_mouse_click(
    runtime: &Arc<RuntimeState>,
    x: i32,
    y: i32,
    button: &str,
    clicks: u32,
    restore_cursor: bool,
) -> WinUseResult<()> {
    runtime.ensure_can_act()?;
    let _synth = runtime.enter_synthetic_input();

    let mut saved_pos = POINT::default();
    let has_saved = restore_cursor && unsafe { GetCursorPos(&mut saved_pos).is_ok() };

    let (ax, ay) = to_absolute_coords(x, y);
    let (down_flag, up_flag) = match button {
        "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    };

    let move_in = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: ax,
                dy: ay,
                dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                ..Default::default()
            },
        },
    };
    unsafe {
        SendInput(&[move_in], std::mem::size_of::<INPUT>() as i32);
    }

    for i in 0..clicks.clamp(1, 3) {
        let pair = [
            INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: ax,
                        dy: ay,
                        dwFlags: down_flag | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                        ..Default::default()
                    },
                },
            },
            INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: ax,
                        dy: ay,
                        dwFlags: up_flag | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                        ..Default::default()
                    },
                },
            },
        ];
        unsafe {
            SendInput(&pair, std::mem::size_of::<INPUT>() as i32);
        }
        if i + 1 < clicks {
            thread::sleep(Duration::from_millis(25));
        }
    }

    if has_saved {
        unsafe {
            let _ = SetCursorPos(saved_pos.x, saved_pos.y);
        }
    }
    Ok(())
}

/// Send background mouse click directly to a target window via PostMessage (without stealing physical cursor).
#[cfg(windows)]
pub fn post_background_click(hwnd_val: isize, screen_x: i32, screen_y: i32, button: &str) -> bool {
    if hwnd_val == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
    let mut pt = POINT {
        x: screen_x,
        y: screen_y,
    };
    unsafe {
        if !ScreenToClient(hwnd, &mut pt).as_bool() {
            return false;
        }
        let lparam = LPARAM((((pt.y as u32) & 0xFFFF) << 16 | ((pt.x as u32) & 0xFFFF)) as isize);
        let (down_msg, up_msg, wparam) = match button {
            "right" => (WM_RBUTTONDOWN, WM_RBUTTONUP, WPARAM(2)),
            _ => (WM_LBUTTONDOWN, WM_LBUTTONUP, WPARAM(1)),
        };
        let ok1 = PostMessageW(hwnd, down_msg, wparam, lparam).is_ok();
        let ok2 = PostMessageW(hwnd, up_msg, WPARAM(0), lparam).is_ok();
        ok1 && ok2
    }
}

/// Send background Unicode text directly to a target window via WM_CHAR without moving focus.
#[cfg(windows)]
pub fn post_background_text(hwnd_val: isize, text: &str) -> bool {
    if hwnd_val == 0 {
        return false;
    }
    let hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
    unsafe {
        for unit in text.encode_utf16() {
            if PostMessageW(hwnd, WM_CHAR, WPARAM(unit as usize), LPARAM(0)).is_err() {
                return false;
            }
        }
    }
    true
}

/// High-speed batched Unicode text typing via a single Win32 `SendInput` call (< 2ms for full sentences, CJK/Emoji safe).
#[cfg(windows)]
pub fn send_unicode_text(
    runtime: &Arc<RuntimeState>,
    text: &str,
    press_enter: bool,
) -> WinUseResult<()> {
    runtime.ensure_can_act()?;
    let _synth = runtime.enter_synthetic_input();

    let utf16: Vec<u16> = text.encode_utf16().collect();
    let mut inputs: Vec<INPUT> = Vec::with_capacity(utf16.len() * 2 + 2);
    for unit in utf16 {
        if unit == b'\n' as u16 {
            inputs.push(vk_input(VK_RETURN, false));
            inputs.push(vk_input(VK_RETURN, true));
        } else if unit == b'\r' as u16 {
            continue;
        } else {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE,
                        ..Default::default()
                    },
                },
            });
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            });
        }
    }
    if press_enter {
        inputs.push(vk_input(VK_RETURN, false));
        inputs.push(vk_input(VK_RETURN, true));
    }

    if !inputs.is_empty() {
        // Send in chunks of 128 events to keep target message queues responsive.
        for chunk in inputs.chunks(128) {
            unsafe {
                SendInput(chunk, std::mem::size_of::<INPUT>() as i32);
            }
        }
    }
    Ok(())
}

/// Press a simultaneous key chord (e.g. `["ctrl", "a"]` or `["alt", "tab"]`).
#[cfg(windows)]
pub fn send_hotkey(runtime: &Arc<RuntimeState>, keys: &[String]) -> WinUseResult<()> {
    runtime.ensure_can_act()?;
    let mut vks: Vec<VIRTUAL_KEY> = Vec::with_capacity(keys.len());
    for k in keys {
        let vk = parse_virtual_key(k)
            .ok_or_else(|| WinUseError::InvalidParams(format!("unknown key: '{k}'")))?;
        vks.push(vk);
    }
    if vks.is_empty() {
        return Err(WinUseError::InvalidParams("empty keys sequence".into()));
    }

    let _synth = runtime.enter_synthetic_input();
    let mut inputs: Vec<INPUT> = Vec::with_capacity(vks.len() * 2);
    for &vk in &vks {
        inputs.push(vk_input(vk, false));
    }
    for &vk in vks.iter().rev() {
        inputs.push(vk_input(vk, true));
    }
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
    Ok(())
}

/// Scroll mouse wheel at `(x, y)` (or current cursor if omitted).
#[cfg(windows)]
pub fn send_mouse_scroll(
    runtime: &Arc<RuntimeState>,
    x: Option<i32>,
    y: Option<i32>,
    direction: &str,
    amount: i32,
    restore_cursor: bool,
) -> WinUseResult<()> {
    runtime.ensure_can_act()?;
    let _synth = runtime.enter_synthetic_input();

    let mut saved_pos = POINT::default();
    let has_saved =
        restore_cursor && x.is_some() && unsafe { GetCursorPos(&mut saved_pos).is_ok() };

    if let (Some(px), Some(py)) = (x, y) {
        let (ax, ay) = to_absolute_coords(px, py);
        let mv = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: ax,
                    dy: ay,
                    dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    ..Default::default()
                },
            },
        };
        unsafe {
            SendInput(&[mv], std::mem::size_of::<INPUT>() as i32);
        }
    }

    let delta = 120 * amount.clamp(1, 20);
    let (flag, wheel_val) = match direction {
        "up" => (MOUSEEVENTF_WHEEL, delta),
        "down" => (MOUSEEVENTF_WHEEL, -delta),
        "right" => (MOUSEEVENTF_HWHEEL, delta),
        "left" => (MOUSEEVENTF_HWHEEL, -delta),
        _ => (MOUSEEVENTF_WHEEL, -delta),
    };
    let scroll_in = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                mouseData: wheel_val as u32,
                dwFlags: flag,
                ..Default::default()
            },
        },
    };
    unsafe {
        SendInput(&[scroll_in], std::mem::size_of::<INPUT>() as i32);
    }
    if has_saved {
        unsafe {
            let _ = SetCursorPos(saved_pos.x, saved_pos.y);
        }
    }
    Ok(())
}

/// Smooth interpolated mouse drag between `(sx, sy)` and `(ex, ey)`.
#[cfg(windows)]
pub fn send_mouse_drag(
    runtime: &Arc<RuntimeState>,
    sx: i32,
    sy: i32,
    ex: i32,
    ey: i32,
    button: &str,
    duration_ms: u64,
) -> WinUseResult<()> {
    runtime.ensure_can_act()?;
    let _synth = runtime.enter_synthetic_input();

    let (down_flag, up_flag) = match button {
        "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    };

    let (ax0, ay0) = to_absolute_coords(sx, sy);
    unsafe {
        let start = [
            INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: ax0,
                        dy: ay0,
                        dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                        ..Default::default()
                    },
                },
            },
            INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: ax0,
                        dy: ay0,
                        dwFlags: down_flag | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                        ..Default::default()
                    },
                },
            },
        ];
        SendInput(&start, std::mem::size_of::<INPUT>() as i32);
    }

    let clamped_ms = clamp_drag_duration_ms(Some(duration_ms));
    let steps = (clamped_ms.div_ceil(25).clamp(4, 200)) as i32;
    let step_delay = Duration::from_millis((clamped_ms / steps as u64).clamp(5, 50));
    let mut cur_x = sx;
    let mut cur_y = sy;
    let mut aborted_err: Option<WinUseError> = None;

    for i in 1..=steps {
        if let Err(err) = runtime.ensure_can_act() {
            aborted_err = Some(err);
            break;
        }
        let t = (i as f64) / (steps as f64);
        let cx = sx + ((ex - sx) as f64 * t).round() as i32;
        let cy = sy + ((ey - sy) as f64 * t).round() as i32;
        let (ax, ay) = to_absolute_coords(cx, cy);
        let mv = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: ax,
                    dy: ay,
                    dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    ..Default::default()
                },
            },
        };
        unsafe {
            SendInput(&[mv], std::mem::size_of::<INPUT>() as i32);
        }
        cur_x = cx;
        cur_y = cy;
        thread::sleep(step_delay);
    }

    let (release_x, release_y) = if aborted_err.is_some() {
        (cur_x, cur_y)
    } else {
        (ex, ey)
    };
    let (ax1, ay1) = to_absolute_coords(release_x, release_y);
    unsafe {
        let up = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: ax1,
                    dy: ay1,
                    dwFlags: up_flag | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    ..Default::default()
                },
            },
        };
        SendInput(&[up], std::mem::size_of::<INPUT>() as i32);
    }
    if let Some(err) = aborted_err {
        return Err(err);
    }
    Ok(())
}

/// Detect whether the current process is running elevated (Administrator).
#[cfg(windows)]
pub fn is_process_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elev as *mut TOKEN_ELEVATION as *mut std::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elev.TokenIsElevated != 0
    }
}

/// Map non-PE script, installer, and system management files to their explicit host executable
/// so `CreateProcessW` (`Command::spawn`) never fails with Win32 error 193 (`ERROR_BAD_EXE_FORMAT`)
/// and ALWAYS yields a real process PID that can be bound into a kill-on-close Job Object.
/// Returns `Some((host_exe, host_args, hide_console_window))`.
fn resolve_trackable_host_command(
    target: &str,
    args: &[String],
) -> Option<(String, Vec<String>, bool)> {
    let cleaned = target.trim().trim_matches(|c| matches!(c, '"' | '\''));
    if cleaned.is_empty() {
        return None;
    }
    let normalized = cleaned
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace())
        .to_ascii_lowercase();
    let ext = std::path::Path::new(&normalized)
        .extension()
        .and_then(|s| s.to_str())?;

    let mut host_args: Vec<String> = Vec::with_capacity(args.len() + 5);
    match ext {
        "ps1" => {
            host_args.extend([
                "-NoProfile".to_string(),
                "-ExecutionPolicy".to_string(),
                "Bypass".to_string(),
                "-File".to_string(),
                cleaned.to_string(),
            ]);
            host_args.extend(args.iter().cloned());
            Some(("powershell.exe".to_string(), host_args, true))
        }
        "bat" | "cmd" => {
            host_args.push("/c".to_string());
            host_args.push(cleaned.to_string());
            host_args.extend(args.iter().cloned());
            Some(("cmd.exe".to_string(), host_args, true))
        }
        "vbs" | "vbe" | "js" | "jse" | "wsf" | "wsh" => {
            host_args.push(cleaned.to_string());
            host_args.extend(args.iter().cloned());
            Some(("wscript.exe".to_string(), host_args, true))
        }
        "hta" => {
            host_args.push(cleaned.to_string());
            host_args.extend(args.iter().cloned());
            Some(("mshta.exe".to_string(), host_args, false))
        }
        "py" => {
            host_args.push(cleaned.to_string());
            host_args.extend(args.iter().cloned());
            Some((resolve_python_host(false), host_args, true))
        }
        "pyw" => {
            host_args.push(cleaned.to_string());
            host_args.extend(args.iter().cloned());
            Some((resolve_python_host(true), host_args, false))
        }
        "msc" => {
            host_args.push(cleaned.to_string());
            host_args.extend(args.iter().cloned());
            Some(("mmc.exe".to_string(), host_args, false))
        }
        "cpl" => {
            host_args.push(cleaned.to_string());
            host_args.extend(args.iter().cloned());
            Some(("control.exe".to_string(), host_args, false))
        }
        "msi" => {
            host_args.push("/i".to_string());
            host_args.push(cleaned.to_string());
            host_args.extend(args.iter().cloned());
            Some(("msiexec.exe".to_string(), host_args, false))
        }
        "msp" => {
            host_args.push("/p".to_string());
            host_args.push(cleaned.to_string());
            host_args.extend(args.iter().cloned());
            Some(("msiexec.exe".to_string(), host_args, false))
        }
        "reg" => {
            host_args.push(cleaned.to_string());
            host_args.extend(args.iter().cloned());
            Some(("regedit.exe".to_string(), host_args, false))
        }
        "chm" => {
            host_args.push(cleaned.to_string());
            Some(("hh.exe".to_string(), host_args, false))
        }
        _ => None,
    }
}

fn resolve_python_host(windowless: bool) -> String {
    let (launcher, fallback) = if windowless {
        ("pyw.exe", "pythonw.exe")
    } else {
        ("py.exe", "python.exe")
    };
    if let Ok(sysroot) = std::env::var("SystemRoot") {
        if std::path::Path::new(&sysroot).join(launcher).exists() {
            return launcher.to_string();
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if dir.join(launcher).exists() {
                return launcher.to_string();
            }
        }
    }
    fallback.to_string()
}

fn join_windows_cmdline_args(args: &[String]) -> String {
    args.iter()
        .map(|arg| {
            if arg.is_empty() || arg.chars().any(|c| c.is_whitespace() || c == '"') {
                let mut out = String::with_capacity(arg.len() + 2);
                out.push('"');
                let mut backslashes = 0usize;
                for ch in arg.chars() {
                    if ch == '\\' {
                        backslashes += 1;
                    } else if ch == '"' {
                        for _ in 0..(backslashes * 2 + 1) {
                            out.push('\\');
                        }
                        out.push('"');
                        backslashes = 0;
                    } else {
                        for _ in 0..backslashes {
                            out.push('\\');
                        }
                        backslashes = 0;
                        out.push(ch);
                    }
                }
                for _ in 0..(backslashes * 2) {
                    out.push('\\');
                }
                out.push('"');
                out
            } else {
                arg.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(windows)]
fn is_blocked_launch_scheme(target: &str) -> bool {
    let lower = target
        .trim()
        .trim_matches(|c| matches!(c, '"' | '\''))
        .to_ascii_lowercase();
    lower.starts_with("shell:")
        || lower.starts_with("ms-msdt:")
        || lower.starts_with("search-ms:")
        || lower.starts_with("search:")
        || lower.starts_with("javascript:")
        || lower.starts_with("vbscript:")
}

/// Only fall back to `ShellExecuteExW` when:
/// - `ERROR_BAD_EXE_FORMAT` (193): non-PE shell association such as `.lnk` / `.url` / document file.
/// - `ErrorKind::NotFound` (Rust's `Command::spawn` returns `NotFound` with `raw_os_error() == None`
///   for Windows App Paths bare names like `winword`/`firefox` and protocol URIs like `ms-settings:`/`mailto:`):
///   ONLY permitted when `target` contains NO path separator (`\` or `/`), so a missing pathed target
///   like `C:\dir\excel` can NEVER fall back to ShellExecute and accidentally run `C:\dir\excel.cmd`.
#[cfg(windows)]
fn can_fallback_to_shellexecute(trimmed: &str, err: &std::io::Error) -> bool {
    if err.raw_os_error() == Some(193) {
        return true;
    }
    if err.kind() == std::io::ErrorKind::NotFound
        && !trimmed.contains('\\')
        && !trimmed.contains('/')
    {
        return true;
    }
    false
}

#[cfg(windows)]
fn safe_launch_working_dir() -> std::path::PathBuf {
    let sys_root = std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    let sys32 = sys_root.join("System32");
    if sys32.is_dir() {
        return sys32;
    }
    if sys_root.is_dir() {
        return sys_root;
    }
    std::env::temp_dir()
}

/// For a bare application/host name (no path separators and not a URI scheme), check whether an
/// authoritative system executable exists inside `%SystemRoot%\System32`,
/// `%SystemRoot%\System32\WindowsPowerShell\v1.0`, or `%SystemRoot%`.
/// Resolving system binaries to absolute paths prevents `Command::spawn` / `ShellExecute` from
/// searching the server's current working directory or exe directory for built-in Windows hosts
/// and utilities (`notepad`, `explorer.exe`, `cmd.exe`, `powershell.exe`, `wscript.exe`, etc.).
#[cfg(windows)]
fn resolve_system_bare_exe(bare: &str) -> Option<std::path::PathBuf> {
    if bare.contains('\\') || bare.contains('/') || bare.contains(':') {
        return None;
    }
    let sys_root = std::env::var_os("SystemRoot")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    let candidate_name = if bare.to_ascii_lowercase().ends_with(".exe") {
        bare.to_string()
    } else {
        format!("{bare}.exe")
    };
    for dir in [
        sys_root.join("System32"),
        sys_root
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0"),
        sys_root,
    ] {
        let p = dir.join(&candidate_name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

#[cfg(windows)]
fn launch_via_shellexecute_ex(trimmed: &str, args: &[String]) -> WinUseResult<LaunchAppResult> {
    if is_blocked_launch_scheme(trimmed) {
        return Err(WinUseError::PolicyDenied(format!(
            "Launching blocked URI scheme '{trimmed}' via ShellExecuteExW is forbidden."
        )));
    }
    let safe_dir = safe_launch_working_dir();
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = format!("{trimmed}\0").encode_utf16().collect();
    let dir_wide: Vec<u16> = format!("{}\0", safe_dir.to_string_lossy())
        .encode_utf16()
        .collect();
    let params_str = join_windows_cmdline_args(args);
    let params_wide: Option<Vec<u16>> = if params_str.is_empty() {
        None
    } else {
        Some(format!("{params_str}\0").encode_utf16().collect())
    };
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI,
        hwnd: HWND::default(),
        lpVerb: PCWSTR(op.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: params_wide
            .as_ref()
            .map(|v| PCWSTR(v.as_ptr()))
            .unwrap_or_else(PCWSTR::null),
        lpDirectory: PCWSTR(dir_wide.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut sei).map_err(|e| {
            WinUseError::Internal(format!("ShellExecuteExW failed for '{trimmed}': {e}"))
        })?;
        let pid = if !sei.hProcess.is_invalid() && !sei.hProcess.0.is_null() {
            let p = GetProcessId(sei.hProcess);
            let _ = CloseHandle(sei.hProcess);
            (p != 0).then_some(p)
        } else {
            None
        };
        Ok(LaunchAppResult {
            detail: match pid {
                Some(p) => {
                    format!("launched '{trimmed}' via ShellExecuteExW (pid={p}, job-tracked)")
                }
                None => format!("launched '{trimmed}' via ShellExecuteExW"),
            },
            pid,
        })
    }
}

/// Launch a Windows application or URL cleanly without hanging Win11 MSIX apps (like Notepad).
/// Every spawned child and ShellExecute invocation is anchored to a read-only system working
/// directory (`%SystemRoot%\System32`) so it never inherits a protected portable `--config`
/// directory and ShellExecute never searches the server's CWD for planted `.cmd`/`.exe` files.
/// Built-in Windows hosts and system utilities (`explorer.exe`, `cmd.exe`, `powershell.exe`,
/// `wscript.exe`, `notepad`, etc.) are also resolved to absolute `%SystemRoot%` paths.
/// - If `trackable_interpreter` is true: spawns via explicit script/system host (for `.ps1`, `.vbs`,
///   `.py`, `.msc`, `.cpl`, `.msi`, `.reg`, `.bat`, etc.) or direct `Command::spawn` (with
///   `ShellExecuteExW(SEE_MASK_NOCLOSEPROCESS)` fallback on Win32 error 193 or bare-name/URI
///   `ErrorKind::NotFound`) so the returned PID can immediately be bound into a kill-on-close Job Object.
/// - If elevated with no args: delegates to `%SystemRoot%\explorer.exe <target>` so desktop Explorer launches it medium-IL.
/// - If non-elevated with no args: uses `ShellExecuteW("open")` with safe `lpDirectory`.
/// - With CLI args: spawns detached process with disconnected stdio handles (or `ShellExecuteExW`
///   for bare non-System32 App Paths names like `winword`/`excel`/`firefox`).
#[cfg(windows)]
pub fn launch_app_with_options(
    target: &str,
    args: &[String],
    trackable_interpreter: bool,
) -> WinUseResult<LaunchAppResult> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err(WinUseError::InvalidParams("target cannot be empty".into()));
    }
    if is_blocked_launch_scheme(trimmed) {
        return Err(WinUseError::PolicyDenied(format!(
            "Launching blocked URI scheme '{trimmed}' is forbidden."
        )));
    }
    let safe_dir = safe_launch_working_dir();

    if trackable_interpreter {
        if let Some((host_exe, host_args, hide_console)) =
            resolve_trackable_host_command(trimmed, args)
        {
            let flags = if hide_console {
                CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
            } else {
                CREATE_NEW_PROCESS_GROUP
            };
            let resolved_host = resolve_system_bare_exe(&host_exe)
                .unwrap_or_else(|| std::path::PathBuf::from(&host_exe));
            let child = Command::new(&resolved_host)
                .args(&host_args)
                .current_dir(&safe_dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(flags)
                .spawn()
                .map_err(|e| {
                    WinUseError::Internal(format!(
                        "failed launching '{trimmed}' via host '{host_exe}': {e}"
                    ))
                })?;
            let pid = child.id();
            return Ok(LaunchAppResult {
                detail: format!("spawned '{trimmed}' via '{host_exe}' (pid={pid}, job-tracked)"),
                pid: Some(pid),
            });
        }

        let resolved_tracked = resolve_system_bare_exe(trimmed)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| trimmed.to_string());
        match Command::new(&resolved_tracked)
            .args(args)
            .current_dir(&safe_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
            .spawn()
        {
            Ok(child) => {
                let pid = child.id();
                return Ok(LaunchAppResult {
                    detail: format!("spawned '{trimmed}' (pid={pid}, job-tracked)"),
                    pid: Some(pid),
                });
            }
            Err(e) if can_fallback_to_shellexecute(trimmed, &e) => {
                // Error 193 (ERROR_BAD_EXE_FORMAT: non-PE docs/shortcuts) or NotFound for a bare
                // App Paths name / protocol URI (`winword`, `firefox`, `ms-settings:`, `mailto:`) ->
                // fall back to ShellExecuteExW with SEE_MASK_NOCLOSEPROCESS so any spawned PID is
                // still returned for Job tracking. Missing pathed targets never fall back.
                return launch_via_shellexecute_ex(trimmed, args);
            }
            Err(e) => {
                return Err(WinUseError::Internal(format!(
                    "failed launching '{trimmed}': {e}"
                )));
            }
        }
    }

    // For benign whitelisted bare names (no path separators, not a URL/URI), resolve authoritative
    // System32/Windows binaries explicitly so built-in Windows apps always run from `%SystemRoot%`.
    let is_bare_app = !trimmed.contains('\\') && !trimmed.contains('/') && !trimmed.contains(':');
    let resolved_system_exe = if is_bare_app {
        resolve_system_bare_exe(trimmed)
    } else {
        None
    };
    let effective_target = resolved_system_exe
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| trimmed.to_string());

    if args.is_empty() {
        let is_url = trimmed.starts_with("http://") || trimmed.starts_with("https://");
        if is_process_elevated() && !is_url {
            let explorer_exe = resolve_system_bare_exe("explorer.exe")
                .unwrap_or_else(|| std::path::PathBuf::from("explorer.exe"));
            Command::new(&explorer_exe)
                .arg(&effective_target)
                .current_dir(&safe_dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
                .spawn()
                .map_err(|e| WinUseError::Internal(format!("explorer.exe launch failed: {e}")))?;
            return Ok(LaunchAppResult {
                detail: format!("launched '{trimmed}' via explorer.exe (medium-IL MSIX safe)"),
                pid: None,
            });
        }

        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let file: Vec<u16> = format!("{effective_target}\0").encode_utf16().collect();
        let dir_wide: Vec<u16> = format!("{}\0", safe_dir.to_string_lossy())
            .encode_utf16()
            .collect();
        let ret = unsafe {
            ShellExecuteW(
                HWND::default(),
                PCWSTR(op.as_ptr()),
                PCWSTR(file.as_ptr()),
                PCWSTR::null(),
                PCWSTR(dir_wide.as_ptr()),
                SW_SHOWNORMAL,
            )
        };
        if (ret.0 as isize) > 32 {
            return Ok(LaunchAppResult {
                detail: format!("launched '{trimmed}' via ShellExecuteW"),
                pid: None,
            });
        }
    }

    // For a bare non-System32 whitelisted app with CLI args (e.g. `winword doc.docx`, `firefox url`),
    // launch directly via ShellExecuteExW anchored to System32 so `Command::new`'s CWD/exe-dir search
    // cannot be hijacked by a planted binary of the same name in the server directory.
    if is_bare_app && resolved_system_exe.is_none() {
        return launch_via_shellexecute_ex(trimmed, args);
    }

    match Command::new(&effective_target)
        .args(args)
        .current_dir(&safe_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
    {
        Ok(child) => {
            let pid = child.id();
            Ok(LaunchAppResult {
                detail: format!("spawned '{trimmed}' (pid={pid})"),
                pid: Some(pid),
            })
        }
        Err(e) if can_fallback_to_shellexecute(trimmed, &e) => {
            launch_via_shellexecute_ex(trimmed, args)
        }
        Err(e) => Err(WinUseError::Internal(format!(
            "failed launching '{trimmed}': {e}"
        ))),
    }
}

#[cfg(windows)]
pub fn launch_app_smart(target: &str, args: &[String]) -> WinUseResult<String> {
    launch_app_with_options(target, args, false).map(|r| r.detail)
}

#[cfg(windows)]
pub fn clipboard_read_text() -> WinUseResult<String> {
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return Err(WinUseError::Internal("OpenClipboard failed".into()));
        }
        let result = (|| -> WinUseResult<String> {
            let handle = GetClipboardData(CF_UNICODETEXT)
                .map_err(|_| WinUseError::Internal("clipboard does not contain text".into()))?;
            let ptr = GlobalLock(HGLOBAL(handle.0)) as *const u16;
            if ptr.is_null() {
                return Ok(String::new());
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 2 * 1024 * 1024 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let s = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(HGLOBAL(handle.0));
            Ok(s)
        })();
        let _ = CloseClipboard();
        result
    }
}

#[cfg(windows)]
pub fn clipboard_write_text(text: &str) -> WinUseResult<()> {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let byte_len = wide.len() * 2;

    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return Err(WinUseError::Internal("OpenClipboard failed".into()));
        }
        let res = (|| -> WinUseResult<()> {
            let _ = EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len)
                .map_err(|e| WinUseError::Internal(format!("GlobalAlloc failed: {e}")))?;
            let ptr = GlobalLock(hmem) as *mut u16;
            if ptr.is_null() {
                return Err(WinUseError::Internal("GlobalLock failed".into()));
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hmem);
            SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0))
                .map_err(|e| WinUseError::Internal(format!("SetClipboardData failed: {e}")))?;
            Ok(())
        })();
        let _ = CloseClipboard();
        res
    }
}

#[cfg(windows)]
fn vk_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    let mut flags = if key_up {
        KEYEVENTF_KEYUP
    } else {
        Default::default()
    };
    if matches!(
        vk,
        VK_LEFT
            | VK_RIGHT
            | VK_UP
            | VK_DOWN
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
            | VK_INSERT
            | VK_DELETE
    ) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

/// The key of a chord that activates the control with the keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChordActivation {
    Enter,
    Space,
}

/// `Some` when a chord for `send_hotkey` contains Enter or Space, decided with the table
/// `send_hotkey` itself resolves key names with (`parse_virtual_key`), so no spelling of
/// these keys can be known to one and not to the other.
///
/// `send_hotkey` presses every key of the chord, in order, and releases them afterwards.
/// The focused control therefore gets an Enter (or Space) key-down wherever the key stands
/// in the chord and whatever stands next to it: `shift+enter`, `ctrl+enter`, `a+enter` and
/// `enter+enter` press a focused button like a lone `enter`. Enter wins when both are there.
/// A name the table does not know makes `send_hotkey` fail before it sends anything.
#[cfg(windows)]
pub fn chord_activation(keys: &[String]) -> Option<ChordActivation> {
    let vks: Vec<VIRTUAL_KEY> = keys.iter().filter_map(|k| parse_virtual_key(k)).collect();
    if vks.contains(&VK_RETURN) {
        Some(ChordActivation::Enter)
    } else if vks.contains(&VK_SPACE) {
        Some(ChordActivation::Space)
    } else {
        None
    }
}

#[cfg(not(windows))]
pub fn chord_activation(_keys: &[String]) -> Option<ChordActivation> {
    None
}

#[cfg(windows)]
pub fn parse_virtual_key(name: &str) -> Option<VIRTUAL_KEY> {
    let k = name.trim().to_ascii_lowercase();
    let vk = match k.as_str() {
        "ctrl" | "control" => VK_CONTROL,
        "lctrl" => VK_LCONTROL,
        "rctrl" => VK_RCONTROL,
        "shift" => VK_SHIFT,
        "lshift" => VK_LSHIFT,
        "rshift" => VK_RSHIFT,
        "alt" | "menu" => VK_MENU,
        "lalt" => VK_LMENU,
        "ralt" => VK_RMENU,
        "win" | "super" | "meta" | "cmd" | "lwin" => VK_LWIN,
        "rwin" => VK_RWIN,
        "enter" | "return" => VK_RETURN,
        "tab" => VK_TAB,
        "space" | " " => VK_SPACE,
        "esc" | "escape" => VK_ESCAPE,
        "backspace" | "bs" => VK_BACK,
        "delete" | "del" => VK_DELETE,
        "insert" | "ins" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" | "pgup" => VK_PRIOR,
        "pagedown" | "pgdn" => VK_NEXT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "pause" | "break" => VK_PAUSE,
        "printscreen" | "prtsc" => VK_SNAPSHOT,
        "apps" | "context" => VK_APPS,
        "f1" => VK_F1,
        "f2" => VK_F2,
        "f3" => VK_F3,
        "f4" => VK_F4,
        "f5" => VK_F5,
        "f6" => VK_F6,
        "f7" => VK_F7,
        "f8" => VK_F8,
        "f9" => VK_F9,
        "f10" => VK_F10,
        "f11" => VK_F11,
        "f12" => VK_F12,
        s if s.len() == 1 => {
            let b = s.as_bytes()[0];
            if b.is_ascii_lowercase() {
                VIRTUAL_KEY((b - b'a' + b'A') as u16)
            } else if b.is_ascii_digit() {
                VIRTUAL_KEY(b as u16)
            } else {
                match b {
                    b'-' => VIRTUAL_KEY(0xBD),
                    b'=' => VIRTUAL_KEY(0xBB),
                    b'[' => VIRTUAL_KEY(0xDB),
                    b']' => VIRTUAL_KEY(0xDD),
                    b'\\' => VIRTUAL_KEY(0xDC),
                    b';' => VIRTUAL_KEY(0xBA),
                    b'\'' => VIRTUAL_KEY(0xDE),
                    b',' => VIRTUAL_KEY(0xBC),
                    b'.' => VIRTUAL_KEY(0xBE),
                    b'/' => VIRTUAL_KEY(0xBF),
                    b'`' => VIRTUAL_KEY(0xC0),
                    _ => return None,
                }
            }
        }
        _ => return None,
    };
    Some(vk)
}

#[allow(dead_code)]
fn _keep_pwstr(_: PWSTR) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_non_pe_scripts_and_system_handlers_to_explicit_trackable_hosts() {
        let (exe, args, hide) =
            resolve_trackable_host_command(r"C:\temp\task.ps1", &["-Name".into(), "foo".into()])
                .expect(".ps1 must resolve");
        assert_eq!(exe, "powershell.exe");
        assert!(hide);
        assert_eq!(
            args,
            vec![
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                r"C:\temp\task.ps1",
                "-Name",
                "foo"
            ]
        );

        // Trailing dots / spaces must still match the real extension.
        let (exe_dot, _, _) =
            resolve_trackable_host_command(r"C:\temp\task.ps1. ", &[]).expect(".ps1. must resolve");
        assert_eq!(exe_dot, "powershell.exe");

        let (vbs_exe, vbs_args, vbs_hide) =
            resolve_trackable_host_command(r"C:\temp\run.vbs", &[]).expect(".vbs must resolve");
        assert_eq!(vbs_exe, "wscript.exe");
        assert!(vbs_hide);
        assert_eq!(vbs_args, vec![r"C:\temp\run.vbs"]);

        let (msc_exe, msc_args, msc_hide) =
            resolve_trackable_host_command("services.msc", &[]).expect(".msc must resolve");
        assert_eq!(msc_exe, "mmc.exe");
        assert!(!msc_hide);
        assert_eq!(msc_args, vec!["services.msc"]);

        let (cpl_exe, _, cpl_hide) =
            resolve_trackable_host_command("ncpa.cpl", &[]).expect(".cpl must resolve");
        assert_eq!(cpl_exe, "control.exe");
        assert!(!cpl_hide);

        let (msi_exe, msi_args, msi_hide) =
            resolve_trackable_host_command(r"C:\temp\setup.msi", &["/qn".into()])
                .expect(".msi must resolve");
        assert_eq!(msi_exe, "msiexec.exe");
        assert!(!msi_hide);
        assert_eq!(msi_args, vec!["/i", r"C:\temp\setup.msi", "/qn"]);

        let (reg_exe, _, reg_hide) =
            resolve_trackable_host_command(r"C:\temp\patch.reg", &[]).expect(".reg must resolve");
        assert_eq!(reg_exe, "regedit.exe");
        assert!(!reg_hide);

        let (py_exe, _, py_hide) =
            resolve_trackable_host_command(r"C:\temp\bot.py", &[]).expect(".py must resolve");
        assert!(py_exe == "py.exe" || py_exe == "python.exe");
        assert!(py_hide);

        let (bat_exe, bat_args, bat_hide) =
            resolve_trackable_host_command(r"C:\temp\build.bat.", &["all".into()])
                .expect(".bat. must resolve");
        assert_eq!(bat_exe, "cmd.exe");
        assert!(bat_hide);
        assert_eq!(bat_args, vec!["/c", r"C:\temp\build.bat.", "all"]);

        // Native PE executables should spawn directly without wrapper.
        assert!(resolve_trackable_host_command(r"C:\Windows\notepad.exe", &[]).is_none());

        // Blocked URI schemes must be rejected across ALL launch paths.
        for blocked in [
            "shell:AppsFolder",
            "ms-msdt:/id PCWDiagnostic",
            "search-ms:query=foo",
            "search:query=foo",
            "javascript:alert(1)",
            "vbscript:msgbox(1)",
        ] {
            assert!(
                is_blocked_launch_scheme(blocked),
                "expected blocked scheme: {blocked}"
            );
        }
        assert!(!is_blocked_launch_scheme("ms-settings:display"));
        assert!(!is_blocked_launch_scheme("mailto:user@example.com"));

        // ShellExecuteExW fallback allows bare App Paths / URIs on NotFound and error 193,
        // but NEVER allows missing pathed targets (which could resolve `C:\dir\excel` to `excel.cmd`).
        let not_found = std::io::Error::new(std::io::ErrorKind::NotFound, "program not found");
        let os_err_2 = std::io::Error::from_raw_os_error(2);
        let os_err_193 = std::io::Error::from_raw_os_error(193);
        assert!(can_fallback_to_shellexecute("winword", &not_found));
        assert!(can_fallback_to_shellexecute(
            "ms-settings:display",
            &not_found
        ));
        assert!(can_fallback_to_shellexecute(
            r"C:\temp\shortcut.lnk",
            &os_err_193
        ));
        assert!(!can_fallback_to_shellexecute(r"C:\temp\excel", &os_err_2));
        assert!(!can_fallback_to_shellexecute(r"C:\temp\excel", &not_found));
        assert!(!can_fallback_to_shellexecute("subdir/excel", &not_found));

        // Safe launch working dir & system bare exe resolver anchor launches away from server CWD.
        let safe_dir = safe_launch_working_dir();
        assert!(safe_dir.is_dir());
        assert!(safe_dir
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with("system32"));
        let resolved_notepad = resolve_system_bare_exe("notepad")
            .expect("notepad.exe must resolve in System32/Windows");
        assert!(resolved_notepad
            .to_string_lossy()
            .to_ascii_lowercase()
            .ends_with(r"\notepad.exe"));
        assert!(resolve_system_bare_exe("cmd.exe").is_some());
        assert!(resolve_system_bare_exe("explorer.exe").is_some());
        assert!(resolve_system_bare_exe("powershell.exe").is_some());
        assert!(resolve_system_bare_exe(r"C:\temp\notepad").is_none());
        assert!(resolve_system_bare_exe("ms-settings:display").is_none());
    }
}
