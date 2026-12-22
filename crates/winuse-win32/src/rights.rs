//! Whether Windows lets the input of this program through.
//!
//! While a window of a program with more rights is in front, for example a terminal that runs
//! as administrator, Windows drops all input from programs with fewer rights, wherever it is
//! aimed. `SendInput` reports success all the same, so this has to be looked up.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, COLORREF, HANDLE, HWND, POINT};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel,
    TokenUIAccess, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
    SetLayeredWindowAttributes, ShowWindow, LWA_ALPHA, SW_RESTORE, SW_SHOWMINNOACTIVE,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP,
};
use winuse_common::{WinUseError, WinUseResult, WindowInfo};

use crate::dpi::get_window_info;
use crate::guards::last_input;

/// So long nobody has used the PC before the front is taken from a program with more rights. The
/// input hooks see nothing of what a person does there.
const LEFT_ALONE_AFTER: Duration = Duration::from_secs(10);

/// The window in front, when it belongs to a program with more rights than this one.
pub fn window_out_of_reach() -> Option<WindowInfo> {
    // SAFETY: a plain call.
    let front = unsafe { GetForegroundWindow() };
    has_more_rights(front.0 as isize)
        .then(|| get_window_info(front.0 as isize))
        .flatten()
}

/// What the program of a window may do, compared with this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rights {
    More,
    /// Windows does not tell. It is a program of another account, one that was started with the
    /// password of an administrator for example.
    Unknown,
    NoMore,
}

/// Whether the program of a window has more rights than this one. Windows drops its input then,
/// and the messages that are sent to it.
pub fn has_more_rights(hwnd: isize) -> bool {
    rights_of(hwnd) == Rights::More
}

pub(crate) fn rights_of(hwnd: isize) -> Rights {
    let Some((own, exempt)) = own_rights() else {
        return Rights::Unknown;
    };
    if exempt {
        return Rights::NoMore;
    }
    // SAFETY: plain calls; the process handle is closed again.
    let theirs = unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(HWND(hwnd as *mut std::ffi::c_void), Some(&mut pid));
        if pid == 0 {
            return Rights::NoMore;
        }
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return Rights::Unknown;
        };
        let level = integrity_level(process);
        let _ = CloseHandle(process);
        level
    };
    // A program that does not even let its level be read is a protected one.
    match theirs.is_none_or(|level| level > own) {
        true => Rights::More,
        false => Rights::NoMore,
    }
}

/// Why this desktop cannot be used now, in words for the model; `None` when it can. Looking
/// and input both need a desktop that Windows draws and that has the input: not one that is
/// locked, and not one of a remote session whose window is closed or minimized.
pub fn desktop_out_of_use() -> Option<String> {
    // SAFETY: plain calls; the desktop handle is closed again.
    unsafe {
        let Ok(desktop) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS)
        else {
            return Some(
                "it is locked, or Windows shows a UAC prompt or the sign-in screen".into(),
            );
        };
        let _ = CloseDesktop(desktop);
        let mut pointer = POINT::default();
        if GetCursorPos(&mut pointer).is_err() {
            return Some(
                "nobody sees it: it is locked, or the window of the Remote Desktop client is minimized or closed. The person has to open it again"
                    .into(),
            );
        }
    }
    window_out_of_reach().map(|front| {
        format!(
            "'{}' is in front and runs with administrator rights: Windows drops the input of programs without them. Looking still works",
            front.process_name
        )
    })
}

/// Whether the front may be taken from the window that has it, whatever Windows says. What a
/// person does in a program with more rights is seen by nobody here, so it keeps the front until
/// the PC was left alone for a while.
pub(crate) fn may_take_the_front_from(rights: Rights) -> bool {
    // SAFETY: a plain call.
    let now = unsafe { GetTickCount() };
    let idle = last_input().map(|last| now.wrapping_sub(last));
    rights == Rights::NoMore
        || idle.is_some_and(|ms| u128::from(ms) >= LEFT_ALONE_AFTER.as_millis())
}

/// Do something while this process has the front. Windows gives it to nobody who asks while a
/// program with more rights has it, or for as long as a setting of the session says. But a window
/// that is restored gets it: a small one of our own, which nobody can see.
pub fn with_the_front<T>(act: impl FnOnce() -> T) -> Option<T> {
    // SAFETY: the window belongs to this thread and is gone at the end.
    unsafe {
        let style = WS_EX_TOOLWINDOW | WS_EX_LAYERED;
        let (class, name) = (w!("Static"), w!("DeskUse"));
        let own = CreateWindowExW(
            style, class, name, WS_POPUP, 0, 0, 1, 1, None, None, None, None,
        );
        let own = own.ok()?;
        let _ = SetLayeredWindowAttributes(own, COLORREF(0), 0, LWA_ALPHA);
        let _ = ShowWindow(own, SW_SHOWMINNOACTIVE);
        let _ = ShowWindow(own, SW_RESTORE);
        let until = Instant::now() + Duration::from_millis(50);
        while GetForegroundWindow() != own && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        let done = (GetForegroundWindow() == own).then(act);
        let _ = DestroyWindow(own);
        done
    }
}

/// Fails when input could not arrive anywhere, and says what can be done about it.
pub fn ensure_input_arrives() -> WinUseResult<()> {
    match window_out_of_reach() {
        None => Ok(()),
        Some(front) => Err(WinUseError::InputBlocked(format!(
            "The window in front belongs to '{}', which runs with administrator rights, and \
             Windows drops all mouse and keyboard input from programs without them. Nothing was \
             sent. The person can bring another window to the front, or start DeskUse as \
             administrator. When nobody has used the PC for {} seconds, a call with \
             'target_window' takes the front by itself.",
            front.process_name,
            LEFT_ALONE_AFTER.as_secs()
        ))),
    }
}

/// The integrity level of this process, and whether it may send input to every window.
fn own_rights() -> Option<(u32, bool)> {
    static OWN: OnceLock<Option<(u32, bool)>> = OnceLock::new();
    *OWN.get_or_init(|| {
        // SAFETY: the pseudo handle of this process needs no closing.
        unsafe {
            let process = GetCurrentProcess();
            Some((integrity_level(process)?, may_reach_everything(process)))
        }
    })
}

/// # Safety
/// `process` is a valid handle.
unsafe fn with_token<T>(process: HANDLE, read: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    let mut token = HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
    let result = read(token);
    let _ = CloseHandle(token);
    result
}

/// 0x2000 for a normal program, 0x3000 for one that runs as administrator, more for Windows
/// itself.
///
/// # Safety
/// `process` is a valid handle.
unsafe fn integrity_level(process: HANDLE) -> Option<u32> {
    with_token(process, |token| {
        // Room for the label and the SID behind it, aligned for both.
        let mut buffer = [0u64; 16];
        let size = std::mem::size_of_val(&buffer) as u32;
        let mut used = 0;
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr().cast()),
            size,
            &mut used,
        )
        .ok()?;
        let label = &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let sid = label.Label.Sid;
        let count = *GetSidSubAuthorityCount(sid);
        (count > 0).then(|| *GetSidSubAuthority(sid, u32::from(count) - 1))
    })
}

/// Assistive programs that Windows trusts are exempt from the rule.
///
/// # Safety
/// `process` is a valid handle.
unsafe fn may_reach_everything(process: HANDLE) -> bool {
    with_token(process, |token| {
        let (mut access, mut used) = (0u32, 0);
        GetTokenInformation(
            token,
            TokenUIAccess,
            Some((&raw mut access).cast()),
            std::mem::size_of::<u32>() as u32,
            &mut used,
        )
        .ok()?;
        Some(access != 0)
    })
    .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_knows_its_own_rights() {
        let (level, _) = own_rights().expect("a level");
        assert!((0x1000..=0x4000).contains(&level), "{level:#x}");
        // Whatever is in front now: the answer and the error agree.
        let front = window_out_of_reach().map(|w| w.process_name);
        match ensure_input_arrives() {
            Ok(()) => println!("input arrives (front: {front:?})"),
            Err(e) => {
                assert_eq!(e.code(), "INPUT_BLOCKED");
                println!("{e}");
            }
        }
    }
}
