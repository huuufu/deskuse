//! The text that a window tells when it is asked directly, for programs with ordinary Windows
//! controls that UI Automation cannot read, such as many editors.

use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetWindowLongW, IsWindowVisible, SendMessageTimeoutW, ES_PASSWORD, GWL_STYLE,
    SMTO_ABORTIFHUNG, WM_GETTEXT, WM_GETTEXTLENGTH,
};
use winuse_common::Rect;

use crate::dpi::{get_window_info, read_window_class, read_window_rect};

/// How long a window may take for its answer.
const LIMIT_MS: u32 = 400;

/// The text of the control that fills most of window `hwnd`: the document of an editor. `None`
/// when no control takes a good part of the window, or it has no text.
pub fn text_of_main_control(hwnd: isize, max_chars: usize) -> Option<String> {
    let window = get_window_info(hwnd)?;
    let mut controls: Vec<(HWND, Rect)> = Vec::new();
    // SAFETY: the callback gets the list back that is passed here, and runs only during the
    // call.
    unsafe {
        let _ = EnumChildWindows(
            HWND(hwnd as *mut std::ffi::c_void),
            Some(note_control),
            LPARAM(&raw mut controls as isize),
        );
    }
    let enough = window.rect.area() * 2 / 5;
    let (control, _) = controls
        .into_iter()
        .filter(|(_, rect)| rect.area() >= enough)
        // The innermost of several that fill the same place is the control itself.
        .min_by_key(|(_, rect)| rect.area())?;
    // SAFETY: only looks at the control and asks it for its text, with a limit.
    unsafe {
        let class = read_window_class(control);
        let secret = class.eq_ignore_ascii_case("Edit")
            && GetWindowLongW(control, GWL_STYLE) & ES_PASSWORD != 0;
        // A browser puts a window over the page that only says what it is.
        if secret || class.starts_with("Chrome_") {
            return None;
        }
        text_of(control, max_chars).filter(|text| !text.trim().is_empty())
    }
}

/// What a control that is a window of its own shows, up to `max_chars`. `None` when its program
/// does not answer.
pub fn text_of_control(hwnd: isize, max_chars: usize) -> Option<String> {
    // SAFETY: asks with a limit; a window that is gone does not answer.
    unsafe { text_of(HWND(hwnd as *mut std::ffi::c_void), max_chars) }
}

unsafe fn text_of(control: HWND, max_chars: usize) -> Option<String> {
    let ask = |msg: u32, wparam: usize, lparam: isize| {
        let mut answer = 0usize;
        let sent = SendMessageTimeoutW(
            control,
            msg,
            WPARAM(wparam),
            LPARAM(lparam),
            SMTO_ABORTIFHUNG,
            LIMIT_MS,
            Some(&mut answer),
        );
        (sent.0 != 0).then_some(answer)
    };
    let length = ask(WM_GETTEXTLENGTH, 0, 0)?.min(max_chars);
    let mut text = vec![0u16; length + 1];
    let copied = ask(WM_GETTEXT, text.len(), text.as_mut_ptr() as isize)?.min(length);
    Some(String::from_utf16_lossy(&text[..copied]))
}

unsafe extern "system" fn note_control(control: HWND, list: LPARAM) -> BOOL {
    let list = &mut *(list.0 as *mut Vec<(HWND, Rect)>);
    if IsWindowVisible(control).as_bool() {
        list.push((control, read_window_rect(control)));
    }
    (list.len() < 2_000).into()
}
