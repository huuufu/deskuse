//! Working with a window that stays where it is, behind others and without the keyboard focus,
//! while the person goes on in their own.
//!
//! None of this is input: the pointer does not move, no key goes down, and the window in front
//! stays there. UI Automation asks a control to do what it is there for. Where a control offers
//! nothing, its window gets the messages that Windows would have made of the input. A program is
//! free to ignore those, so whoever sends them takes a [`Look`] at the window first and finds
//! out afterwards whether anything has changed.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{
    GetWindowDpiAwarenessContext, PhysicalToLogicalPointForPerMonitorDPI,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardState, IsWindowEnabled, MapVirtualKeyW, SetKeyboardState, MAPVK_VK_TO_VSC,
    VIRTUAL_KEY, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT,
    VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RCONTROL, VK_RIGHT, VK_RMENU,
    VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ChildWindowFromPointEx, GetAncestor, GetClientRect, GetGUIThreadInfo, GetMenu, GetWindowLongW,
    GetWindowThreadProcessId, IsIconic, IsWindow, PostMessageW, SendMessageTimeoutW, SetWindowPos,
    ShowWindow, WindowFromPoint, BM_CLICK, CWP_SKIPDISABLED, CWP_SKIPINVISIBLE,
    CWP_SKIPTRANSPARENT, ES_PASSWORD, GA_ROOT, GUITHREADINFO, GWL_EXSTYLE, GWL_STYLE, HWND_TOP,
    SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNOACTIVATE, WM_CHAR,
    WM_GETTEXTLENGTH, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_SYSKEYDOWN, WM_SYSKEYUP, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT,
};
use winuse_common::{Rect, RuntimeState, WinUseError, WinUseResult};

use crate::capture::{capture_behind, RawCapture};
use crate::dpi::{
    floating_popups, foreground_window, is_hwnd_owned_by_hwnd, is_window_answering,
    read_window_class,
};
pub use crate::hidden::has_stopped_drawing;
use crate::input::parse_virtual_key;
use crate::settle::{Judge, Patience, Settled, Verdict};

mod front;

pub use front::{KeepsFront, WorksBehind};

/// How long a program may take to answer one message.
const ANSWER_LIMIT_MS: u32 = 500;
/// How often a window is looked at until it has come to rest.
const LOOK_EVERY: Duration = Duration::from_millis(30);

fn window(hwnd: isize) -> HWND {
    HWND(hwnd as *mut std::ffi::c_void)
}

fn class_of(hwnd: isize) -> String {
    // SAFETY: a window that is gone has no class.
    unsafe { read_window_class(window(hwnd)) }
}

/// Show a minimized window again, under the one in front and without the focus. True when it
/// can be seen now.
pub fn show_behind(hwnd: isize) -> bool {
    // SAFETY: plain calls; a window that is gone is an error.
    unsafe {
        let target = window(hwnd);
        if !IsWindow(target).as_bool() {
            return false;
        }
        if !IsIconic(target).as_bool() {
            return true;
        }
        let _ = ShowWindow(target, SW_SHOWNOACTIVATE);
        put_behind(hwnd);
        !IsIconic(target).as_bool()
    }
}

/// Put a window right under the one in front, without the focus.
pub fn put_behind(hwnd: isize) {
    let front = foreground_window();
    if front != 0 && front != hwnd {
        let quiet = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
        // SAFETY: plain calls; a window that is gone is an error.
        unsafe {
            let is_on_top = |hwnd: isize| {
                GetWindowLongW(window(hwnd), GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0
            };
            // Under one that is always on top, this one would become one as well.
            let under = match is_on_top(front) && !is_on_top(hwnd) {
                true => HWND_TOP,
                false => window(front),
            };
            let _ = SetWindowPos(window(hwnd), under, 0, 0, 0, 0, quiet);
        }
    }
}

/// `point` of the screen inside of a window, in the pixels its program counts in. A program that
/// knows nothing of the scaling of a monitor gets other numbers than one that does.
fn inside_of(hwnd: HWND, (x, y): (i32, i32)) -> Option<(i32, i32)> {
    let mut point = POINT { x, y };
    // SAFETY: plain calls; the awareness of this thread is put back at once.
    unsafe {
        let _ = PhysicalToLogicalPointForPerMonitorDPI(hwnd, &mut point);
        let own = SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(hwnd));
        let inside = ScreenToClient(hwnd, &mut point).as_bool();
        SetThreadDpiAwarenessContext(own);
        inside.then_some((point.x, point.y))
    }
}

fn both(x: i32, y: i32) -> LPARAM {
    LPARAM((((y as u32 & 0xffff) << 16) | (x as u32 & 0xffff)) as isize)
}

/// Which window of a program is at `point`: something that floats above `hwnd`, a dialog or a
/// list, or that window itself.
pub fn surface_at(hwnd: isize, (x, y): (i32, i32)) -> isize {
    // A click goes through some of them, as through a frame that is drawn around something.
    let takes_clicks = |popup: isize| {
        // SAFETY: a plain call; a window that is gone has no style.
        let style = unsafe { GetWindowLongW(window(popup), GWL_EXSTYLE) } as u32;
        style & WS_EX_TRANSPARENT.0 == 0
    };
    let over = floating_popups(hwnd);
    let mut there = over.iter().filter(|(_, rect)| rect.contains(x, y));
    let there = there.find(|(popup, _)| takes_clicks(*popup));
    there.map_or(hwnd, |(popup, _)| *popup)
}

/// Whether a window takes nothing because a dialog of it is open. Windows keeps the input of a
/// person away from it, but not what is sent here.
pub fn is_held_by_a_dialog(hwnd: isize) -> bool {
    // SAFETY: plain calls; a window that is gone takes nothing either.
    unsafe { !IsWindowEnabled(window(hwnd)).as_bool() }
}

/// Whether the entries of its menu are those that Windows draws. Such a menu opens only for
/// the window in front, and is used with the real mouse even when UI Automation is asked.
pub fn has_classic_menu(hwnd: isize) -> bool {
    // SAFETY: a plain call.
    let bar = unsafe { GetMenu(window(hwnd)) };
    !bar.is_invalid() || class_of(hwnd) == "#32768"
}

/// The window that would get a click at `point` if nothing lay over `hwnd`: the innermost one.
pub fn child_at(hwnd: isize, point: (i32, i32)) -> isize {
    /// More windows inside of each other than any program has.
    const DEEPEST: usize = 64;
    let mut at = window(hwnd);
    let skip = CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT;
    for _ in 0..DEEPEST {
        let Some((x, y)) = inside_of(at, point) else {
            break;
        };
        // SAFETY: plain call; no window is an answer as well.
        let next = unsafe { ChildWindowFromPointEx(at, POINT { x, y }, skip) };
        if next.0.is_null() || next == at {
            break;
        }
        at = next;
    }
    at.0 as isize
}

/// Whether the program of a window draws its controls itself and takes their input from
/// somewhere else than from messages. Such a window ignores what is sent here.
pub fn ignores_messages(hwnd: isize) -> bool {
    let class = class_of(hwnd);
    class == "Windows.UI.Core.CoreWindow"
        || class == "ApplicationFrameWindow"
        || class.starts_with("Microsoft.UI.Content.")
        || class.starts_with("Windows.UI.Input.")
        || class.starts_with("Windows.UI.Composition.")
}

/// Whether a button does nothing with the messages of a click and has to be told to press
/// itself. One of Windows Forms asks Windows what lies at that place when the mouse button goes
/// up, and another one loses the first click while a second window of its program is active.
fn has_to_be_told(button: isize, point: (i32, i32)) -> bool {
    let class = class_of(button).to_ascii_lowercase();
    if !class.starts_with("windowsforms10.button.") {
        return false;
    }
    let target = window(button);
    // SAFETY: plain calls; a window that is gone has no thread.
    let (on_top, main) = unsafe {
        let place = POINT {
            x: point.0,
            y: point.1,
        };
        (WindowFromPoint(place), GetAncestor(target, GA_ROOT))
    };
    let active = about_the_thread_of(button).map_or(HWND::default(), |about| about.hwndActive);
    on_top != target || !(active.0.is_null() || active == main)
}

/// Send a window what a left click at `point` would have become. False when it takes nothing.
pub fn post_click(
    runtime: &RuntimeState,
    hwnd: isize,
    point: (i32, i32),
    clicks: u32,
) -> WinUseResult<bool> {
    runtime.ensure_may_go_on()?;
    let there = child_at(hwnd, point);
    if ignores_messages(there) || is_held_by_a_dialog(hwnd) {
        return Ok(false);
    }
    let Some((x, y)) = inside_of(window(there), point) else {
        return Ok(false);
    };
    // Its frame, its title and its menu are the business of Windows.
    let mut inside = RECT::default();
    // SAFETY: fills in the rectangle.
    let known = unsafe { GetClientRect(window(there), &mut inside) }.is_ok();
    if known && !((0..inside.right).contains(&x) && (0..inside.bottom).contains(&y)) {
        return Ok(false);
    }
    // The left button is down.
    const DOWN: usize = 1;
    let post = |message: u32, keys: usize| {
        // SAFETY: posts a message; a window that is gone or belongs to a program with more
        // rights is an error.
        unsafe { PostMessageW(window(there), message, WPARAM(keys), both(x, y)) }.is_ok()
    };
    if clicks == 1 && has_to_be_told(there, point) {
        return Ok(post(BM_CLICK, 0));
    }
    // Many controls look where the pointer went before they look at the button.
    let mut taken = post(WM_MOUSEMOVE, 0) && post(WM_LBUTTONDOWN, DOWN) && post(WM_LBUTTONUP, 0);
    if clicks > 1 {
        taken = taken && post(WM_LBUTTONDBLCLK, DOWN) && post(WM_LBUTTONUP, 0);
    }
    Ok(taken)
}

/// Send a window what turning the wheel at `point` would have become. False when it takes
/// nothing.
pub fn post_wheel(
    runtime: &RuntimeState,
    hwnd: isize,
    point: (i32, i32),
    direction: &str,
    notches: i32,
) -> WinUseResult<bool> {
    const NOTCH: i32 = 120;
    let there = child_at(hwnd, point);
    if ignores_messages(there) || is_held_by_a_dialog(hwnd) {
        return Ok(false);
    }
    let (message, way) = match direction {
        "up" => (WM_MOUSEWHEEL, NOTCH),
        "left" => (WM_MOUSEHWHEEL, -NOTCH),
        "right" => (WM_MOUSEHWHEEL, NOTCH),
        _ => (WM_MOUSEWHEEL, -NOTCH),
    };
    let mut place = POINT {
        x: point.0,
        y: point.1,
    };
    for _ in 0..notches.clamp(1, 20) {
        runtime.ensure_may_go_on()?;
        // SAFETY: as for a click. This message counts from the corner of the screen.
        let sent = unsafe {
            let _ = PhysicalToLogicalPointForPerMonitorDPI(window(there), &mut place);
            let way = WPARAM((way as u32 as usize & 0xffff) << 16);
            PostMessageW(window(there), message, way, both(place.x, place.y))
        };
        if sent.is_err() {
            return Ok(false);
        }
        (place.x, place.y) = point;
    }
    Ok(true)
}

/// The window inside of the main window `hwnd`, or in a dialog of it, that gets the keys when
/// its program is in front. `None` when the program does not say, or when it is in another
/// window of the program.
pub fn keyboard_focus_in(hwnd: isize) -> Option<isize> {
    let focus = about_the_thread_of(hwnd)?.hwndFocus;
    // SAFETY: plain calls; a window that is gone has no ancestors.
    let belongs = unsafe {
        let (its, own) = (
            GetAncestor(focus, GA_ROOT),
            GetAncestor(window(hwnd), GA_ROOT),
        );
        its == own || is_hwnd_owned_by_hwnd(its, own)
    };
    Some(focus.0 as isize).filter(|&focus| focus != 0 && belongs)
}

/// What the thread of a window knows about its windows: which one is active, which one has the
/// cursor.
fn about_the_thread_of(hwnd: isize) -> Option<GUITHREADINFO> {
    let mut about = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: fills in the structure; a window that is gone has no thread.
    unsafe {
        let thread = GetWindowThreadProcessId(window(hwnd), None);
        (thread != 0 && GetGUIThreadInfo(thread, &mut about).is_ok()).then_some(about)
    }
}

/// What kind of field a window of its own is, for typing into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// It takes text and can be told where the cursor goes.
    Text,
    Password,
    /// Anything else. It may take text or not.
    Other,
}

pub fn field_kind(hwnd: isize) -> FieldKind {
    let class = class_of(hwnd).to_ascii_lowercase();
    let is_edit = class == "edit" || class.contains(".edit.") || class.starts_with("tedit");
    // SAFETY: plain call.
    let style = unsafe { GetWindowLongW(window(hwnd), GWL_STYLE) };
    if is_edit && style & ES_PASSWORD != 0 {
        return FieldKind::Password;
    }
    if is_edit || class.contains("richedit") || class == "scintilla" {
        FieldKind::Text
    } else {
        FieldKind::Other
    }
}

fn ask(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> Option<usize> {
    let mut answer = 0;
    // SAFETY: waits at most this long for the program of a window that may be gone.
    let sent = unsafe {
        SendMessageTimeoutW(
            window(hwnd),
            message,
            WPARAM(wparam),
            LPARAM(lparam),
            SMTO_ABORTIFHUNG,
            ANSWER_LIMIT_MS,
            Some(&mut answer),
        )
    };
    (sent.0 != 0).then_some(answer)
}

/// Which part of the text in a field is replaced by what is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Into {
    /// Nothing: the text goes behind what is there.
    TheEnd,
    /// All of it.
    Everything,
}

/// Put the cursor of a field where the text is to go. Only for [`FieldKind::Text`].
pub fn place_cursor(hwnd: isize, into: Into) -> bool {
    const EM_SETSEL: u32 = 0x00B1;
    /// The same for the editor in Notepad++ and many others.
    const SCI_SETSEL: u32 = 2160;
    const SCI_GETLENGTH: u32 = 2006;
    let scintilla = class_of(hwnd).eq_ignore_ascii_case("scintilla");
    let (select, length) = if scintilla {
        (SCI_SETSEL, SCI_GETLENGTH)
    } else {
        (EM_SETSEL, WM_GETTEXTLENGTH)
    };
    let Some(end) = ask(hwnd, length, 0, 0) else {
        return false;
    };
    let from = match into {
        Into::TheEnd => end,
        Into::Everything => 0,
    };
    ask(hwnd, select, from, end as isize).is_some()
}

/// The first and the last word of a message about a key: how often, where on the keyboard, and
/// whether it goes down or up.
fn about_key(key: VIRTUAL_KEY, up: bool, with_alt: bool) -> LPARAM {
    // SAFETY: looks up a table.
    let scan = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } & 0xff;
    let extended = matches!(
        key,
        VK_UP
            | VK_DOWN
            | VK_LEFT
            | VK_RIGHT
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
            | VK_INSERT
            | VK_DELETE
            | VK_RCONTROL
            | VK_RMENU
    );
    let bits = 1
        | scan << 16
        | u32::from(extended) << 24
        | u32::from(with_alt) << 29
        // It was down before, and it goes up now.
        | if up { 0b11 << 30 } else { 0 };
    LPARAM(bits as i32 as isize)
}

/// Lets this thread and the one of a window share the state of the keyboard, for as long as it
/// exists. The keys of the person are not part of that: they go to the window in front.
struct SharedKeys {
    own: u32,
    theirs: u32,
    before: [u8; 256],
}

impl SharedKeys {
    fn with(theirs: u32, held: &[VIRTUAL_KEY]) -> Option<Self> {
        // SAFETY: both threads exist, and the arrays have the size that is asked for.
        unsafe {
            let own = GetCurrentThreadId();
            if own == theirs || !AttachThreadInput(own, theirs, true).as_bool() {
                return None;
            }
            let mut before = [0u8; 256];
            let shared = |before| Self {
                own,
                theirs,
                before,
            };
            if GetKeyboardState(&mut before).is_err() {
                // Dropping it ends the connection.
                drop(shared([0; 256]));
                return None;
            }
            let shared = shared(before);
            let mut now = [0u8; 256];
            for key in held {
                now[usize::from(key.0 & 0xff)] = 0x80;
            }
            SetKeyboardState(&now).ok().map(|()| shared)
        }
    }
}

impl Drop for SharedKeys {
    fn drop(&mut self) {
        // SAFETY: undoes what `with` did, on the same thread.
        unsafe {
            let _ = SetKeyboardState(&self.before);
            let _ = AttachThreadInput(self.own, self.theirs, false);
        }
    }
}

/// Send window `there`, the one inside of a program that has its keyboard focus
/// ([`keyboard_focus_in`]), what a chord would have become. False when it takes nothing. A chord
/// with the Windows key belongs to Windows, not to a window.
pub fn post_keys(
    runtime: &RuntimeState,
    there: isize,
    keys: &[String],
    repeat: u32,
) -> WinUseResult<bool> {
    runtime.ensure_may_go_on()?;
    let mut held = Vec::new();
    let mut pressed = Vec::new();
    for key in keys {
        let Some(key) = parse_virtual_key(key) else {
            return Err(WinUseError::InvalidParams(
                "one of the keys is not one that can be pressed; use 'type' for text and signs such as '@'"
                    .into(),
            ));
        };
        match key {
            VK_LWIN | VK_RWIN => return Ok(false),
            VK_CONTROL | VK_LCONTROL | VK_RCONTROL => held.extend([VK_CONTROL, VK_LCONTROL]),
            VK_SHIFT | VK_LSHIFT | VK_RSHIFT => held.extend([VK_SHIFT, VK_LSHIFT]),
            VK_MENU | VK_LMENU | VK_RMENU => held.extend([VK_MENU, VK_LMENU]),
            key => pressed.push(key),
        }
    }
    if pressed.is_empty() || ignores_messages(there) {
        return Ok(false);
    }
    // To share its state with a thread that hangs would make this one hang, too.
    if !is_window_answering(there, Duration::from_millis(u64::from(ANSWER_LIMIT_MS))) {
        return Err(WinUseError::Timeout("the program does not answer".into()));
    }
    // SAFETY: plain call.
    let thread = unsafe { GetWindowThreadProcessId(window(there), None) };
    let shared = SharedKeys::with(thread, &held);
    if shared.is_none() && !held.is_empty() {
        return Ok(false);
    }
    let alt = held.contains(&VK_MENU) && !held.contains(&VK_CONTROL);
    let (down, up) = if alt {
        (WM_SYSKEYDOWN, WM_SYSKEYUP)
    } else {
        (WM_KEYDOWN, WM_KEYUP)
    };
    let post = |message: u32, key: VIRTUAL_KEY, goes_up: bool| {
        let about = about_key(key, goes_up, alt);
        // SAFETY: as for a click.
        unsafe { PostMessageW(window(there), message, WPARAM(usize::from(key.0)), about) }.is_ok()
    };
    let mut taken = true;
    for _ in 0..repeat.max(1) {
        runtime.ensure_may_go_on()?;
        for &key in &pressed {
            taken = taken && post(down, key, false);
        }
        for &key in pressed.iter().rev() {
            taken = taken && post(up, key, true);
        }
        if shared.is_some() {
            // The program looks at the state when it gets to the message, not when it is sent.
            wait_until_read(there);
        }
    }
    Ok(taken)
}

/// Wait until a program has gone through the messages it has: it answers one that goes before
/// them, and then another one a moment later.
fn wait_until_read(hwnd: isize) {
    for _ in 0..2 {
        is_window_answering(hwnd, Duration::from_millis(u64::from(ANSWER_LIMIT_MS)));
        std::thread::sleep(Duration::from_millis(15));
    }
}

/// Send text to a window, character by character, to where its cursor is. False when it takes
/// nothing.
pub fn post_text(runtime: &RuntimeState, hwnd: isize, text: &str) -> WinUseResult<bool> {
    /// Characters between two looks at whether it may go on. A window has room for some
    /// thousand messages, so it is also waited for then.
    const AT_ONCE: usize = 256;
    if ignores_messages(hwnd) {
        return Ok(false);
    }
    let text = text.replace("\r\n", "\n").replace('\n', "\r");
    for (n, unit) in text.encode_utf16().enumerate() {
        if n % AT_ONCE == 0 {
            if n > 0 {
                is_window_answering(hwnd, Duration::from_millis(u64::from(ANSWER_LIMIT_MS)));
            }
            runtime.ensure_may_go_on()?;
        }
        // SAFETY: as for a click.
        if unsafe { PostMessageW(window(hwnd), WM_CHAR, WPARAM(usize::from(unit)), LPARAM(1)) }
            .is_err()
        {
            if n == 0 {
                return Ok(false);
            }
            return Err(WinUseError::Internal(format!(
                "the program stopped taking text after {n} characters; look at the field before you go on"
            )));
        }
    }
    Ok(true)
}

/// Put text into a field that is a window of its own ([`FieldKind::Text`]), as if it was typed.
/// False when it does not take it.
pub fn put_text(
    runtime: &RuntimeState,
    field: isize,
    text: &str,
    into: Into,
) -> WinUseResult<bool> {
    const EM_REPLACESEL: u32 = 0x00C2;
    runtime.ensure_may_go_on()?;
    if !place_cursor(field, into) {
        return Ok(false);
    }
    if class_of(field).eq_ignore_ascii_case("scintilla") {
        return post_text(runtime, field, text);
    }
    // In one piece, and the program can undo it.
    const CAN_BE_UNDONE: usize = 1;
    let text = text.replace("\r\n", "\n").replace('\n', "\r\n");
    let text: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let text = text.as_ptr() as isize;
    Ok(ask(field, EM_REPLACESEL, CAN_BE_UNDONE, text).is_some())
}

/// Whether a window belongs to a page of a browser, or of a program that is built on one. What
/// is sent there arrives like the input of a person, also when nobody can see the window.
pub fn is_page(hwnd: isize) -> bool {
    class_of(hwnd) == "Chrome_RenderWidgetHostHWND"
}

/// Whether a window is one of the controls that Windows brings along, or was made from one.
/// They live on messages: a list tells its program what was chosen only when a message about
/// the mouse chose it, and to press a button UI Automation brings its window to the front.
pub fn is_classic_control(hwnd: isize) -> bool {
    const CLASSES: [&str; 13] = [
        "button",
        "combobox",
        "combolbox",
        "edit",
        "listbox",
        "msctls_trackbar32",
        "msctls_updown32",
        "syslink",
        "syslistview32",
        "systabcontrol32",
        "systreeview32",
        "toolbarwindow32",
        "tcheckbox",
    ];
    // Windows Forms: "WindowsForms10.BUTTON.app.0.141b42a_r6_ad1".
    let class = class_of(hwnd).to_ascii_lowercase();
    class
        .split('.')
        .any(|part| CLASSES.contains(&part) || part.contains("richedit"))
}

/// What a window looks like now, to find out later whether anything has changed.
pub struct Look {
    hwnd: isize,
    picture: Option<RawCapture>,
}

impl Look {
    pub fn at(hwnd: isize) -> Self {
        Self {
            hwnd,
            picture: picture_of(hwnd).ok(),
        }
    }
}

fn picture_of(hwnd: isize) -> WinUseResult<RawCapture> {
    capture_behind(hwnd, &floating_popups(hwnd))
}

/// The part of the screen in which two pictures of a window differ. A picture of another size or
/// from another place differs as a whole.
fn difference(before: &RawCapture, now: &RawCapture) -> Option<Rect> {
    let (a, b) = (before.capture_rect, now.capture_rect);
    if a != b || before.bgra.len() != now.bgra.len() {
        return Some(b);
    }
    let line = before.width as usize * 4;
    if line == 0 {
        return None;
    }
    // The fourth byte of a pixel says nothing.
    let same = |x: &[u8; 4], y: &[u8; 4]| x[..3] == y[..3];
    let (mut left, mut right) = (usize::MAX, 0);
    let (mut top, mut bottom) = (usize::MAX, 0);
    let lines = before
        .bgra
        .chunks_exact(line)
        .zip(now.bgra.chunks_exact(line));
    for (y, (x0, x1)) in lines.enumerate() {
        if x0 == x1 {
            continue;
        }
        let pixels = || x0.as_chunks().0.iter().zip(x1.as_chunks().0);
        let Some(first) = pixels().position(|(p, q)| !same(p, q)) else {
            continue;
        };
        let last = pixels().rposition(|(p, q)| !same(p, q)).unwrap_or(first);
        (left, right) = (left.min(first), right.max(last + 1));
        (top, bottom) = (top.min(y), y + 1);
    }
    (bottom > 0).then(|| {
        Rect::new(
            b.left + left as i32,
            b.top + top as i32,
            b.left + right as i32,
            b.top + bottom as i32,
        )
    })
}

/// Wait until a window has come to rest after an action, as
/// [`wait_until_settled`](crate::settle::wait_until_settled) does it for the screen. Windows
/// does not tell what changes where nobody can see it, so the window is looked at again and
/// again.
pub fn wait_until_at_rest(
    before: &Look,
    patience: Patience,
    carry_on: impl Fn() -> bool,
) -> Option<Settled> {
    let first = before.picture.as_ref()?;
    let started = Instant::now();
    let now = || started.elapsed().as_secs_f64() * 1_000.0;
    let mut judge = Judge::new(first.capture_rect, patience, None);
    let busy = || !is_window_answering(before.hwnd, Duration::from_millis(12));
    let mut last: Option<RawCapture> = None;
    let at_rest = loop {
        std::thread::sleep(LOOK_EVERY);
        // It may have been closed, which is a change as well.
        let Ok(picture) = picture_of(before.hwnd) else {
            judge.change(now(), first.capture_rect);
            break true;
        };
        if let Some(place) = difference(last.as_ref().unwrap_or(first), &picture) {
            judge.change(now(), place);
        }
        last = Some(picture);
        if !carry_on() {
            break false;
        }
        match judge.verdict(now(), busy) {
            Verdict::Wait(_) => {}
            Verdict::AtRest => break true,
            Verdict::StillMoving => break false,
        }
    };
    Some(Settled {
        changed: judge.changed(),
        at_rest,
        as_it_was: false,
        waited: started.elapsed(),
    })
}

/// Wait until something in a window looks different, or, with `rest`, until nothing has for so
/// long. False when that does not happen before `until`, `None` when the window has no picture.
pub fn wait_for_looks(
    hwnd: isize,
    rest: Option<Duration>,
    until: Instant,
    carry_on: impl Fn() -> bool,
) -> Option<bool> {
    /// This can go on for a minute, and drawing a large window takes its program 20 ms.
    const PAUSE: Duration = Duration::from_millis(120);
    let mut last = picture_of(hwnd).ok()?;
    let mut still_since = Instant::now();
    loop {
        if rest.is_some_and(|rest| still_since.elapsed() >= rest) {
            return Some(true);
        }
        if Instant::now() >= until || !carry_on() {
            return Some(false);
        }
        std::thread::sleep(PAUSE);
        // A window that has closed is a change, and at rest from then on.
        let Ok(picture) = picture_of(hwnd) else {
            return Some(true);
        };
        if difference(&last, &picture).is_some() {
            if rest.is_none() {
                return Some(true);
            }
            still_since = Instant::now();
            last = picture;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32) -> RawCapture {
        RawCapture {
            bgra: vec![7; (width * height * 4) as usize],
            width,
            height,
            capture_rect: Rect::new(100, 50, 100 + width as i32, 50 + height as i32),
            elapsed_ms: 0.0,
        }
    }

    /// Keys for one window of a program must not end in another one that has the cursor. The
    /// windows belong to the thread of this test, and nobody sees them.
    #[test]
    fn the_cursor_counts_only_in_the_window_that_is_meant() {
        use windows::core::{w, PCWSTR};
        use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_STYLE, WS_CHILD, WS_OVERLAPPED, WS_POPUP,
        };
        let make = |class: PCWSTR, style: WINDOW_STYLE, of: HWND| {
            let (class, none) = (class, w!(""));
            let ex = Default::default();
            // SAFETY: windows of Windows' own classes, which are destroyed below.
            unsafe { CreateWindowExW(ex, class, none, style, 0, 0, 90, 30, of, None, None, None) }
                .unwrap()
        };
        let field_in = |of: HWND| make(w!("EDIT"), WS_CHILD, of);
        let nobody = HWND::default();
        let first = make(w!("STATIC"), WS_OVERLAPPED, nobody);
        let second = make(w!("STATIC"), WS_OVERLAPPED, nobody);
        let dialog = make(w!("STATIC"), WS_POPUP, first);
        let number = |hwnd: HWND| hwnd.0 as isize;
        for (window, in_first, in_second) in [
            (first, true, false),
            (second, false, true),
            (dialog, true, false),
        ] {
            let field = field_in(window);
            // SAFETY: a window of this thread.
            let _ = unsafe { SetFocus(field) };
            let there = |yes: bool| yes.then_some(number(field));
            assert_eq!(keyboard_focus_in(number(first)), there(in_first));
            assert_eq!(keyboard_focus_in(number(second)), there(in_second));
        }
        // What has the cursor in the main window has it not in its dialog.
        let field = field_in(first);
        // SAFETY: windows of this thread.
        unsafe {
            let _ = SetFocus(field);
            assert_eq!(keyboard_focus_in(number(dialog)), None);
            for window in [dialog, second, first] {
                let _ = DestroyWindow(window);
            }
        }
    }

    #[test]
    fn what_has_changed_is_told_in_the_place_of_the_screen() {
        let before = picture(20, 10);
        let mut now = picture(20, 10);
        assert_eq!(difference(&before, &now), None);
        // The fourth byte is noise.
        now.bgra[3] = 0;
        assert_eq!(difference(&before, &now), None);
        for (x, y) in [(4usize, 2usize), (9, 6)] {
            now.bgra[(y * 20 + x) * 4 + 1] = 200;
        }
        assert_eq!(
            difference(&before, &now),
            Some(Rect::new(104, 52, 110, 57)),
            "from the first to the last pixel that differs"
        );
        let mut moved = picture(20, 10);
        moved.capture_rect = Rect::new(0, 0, 20, 10);
        assert_eq!(difference(&before, &moved), Some(moved.capture_rect));
        assert!(difference(&before, &picture(20, 11)).is_some());
    }

    /// Programs read these bits: a key with a wrong scan code or without the sign for the arrow
    /// keys types a digit of the number pad.
    #[test]
    fn a_key_message_says_where_the_key_is() {
        let of = |key, up, alt| about_key(key, up, alt).0 as u32;
        let enter = of(VIRTUAL_KEY(0x0D), false, false);
        assert_eq!((enter & 0xffff, enter >> 16 & 0xff), (1, 0x1C));
        assert_eq!(enter >> 24, 0, "not extended, no Alt, goes down");
        assert_eq!(of(VK_LEFT, false, false) >> 24 & 1, 1);
        assert_eq!(of(VIRTUAL_KEY(0x0D), true, false) >> 30, 0b11);
        assert_eq!(of(VIRTUAL_KEY(b'F'.into()), false, true) >> 29, 1);
    }
}
