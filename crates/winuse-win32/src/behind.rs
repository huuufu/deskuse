//! Working with a window that stays where it is, behind others and without the keyboard focus,
//! while the person goes on in their own.
//!
//! None of this is input: the pointer does not move, no key goes down, and the window in front
//! stays there. UI Automation asks a control to do what it is there for. Where a control offers
//! nothing, its window gets the messages that Windows would have made of the input. A program is
//! free to ignore those, so whoever sends them takes a [`Look`] at the window first and finds
//! out afterwards whether anything has changed.

use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{
    GetWindowDpiAwarenessContext, PhysicalToLogicalPointForPerMonitorDPI,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardState, IsWindowEnabled, MapVirtualKeyW, SetKeyboardState,
    MAPVK_VK_TO_VSC, VIRTUAL_KEY, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_INSERT,
    VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_PACKET, VK_PRIOR,
    VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetClientRect, GetGUIThreadInfo, GetMenu, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowThreadProcessId, IsChild, IsIconic, IsWindow, IsWindowVisible,
    PostMessageW, SendMessageTimeoutW, SendNotifyMessageW, SetWindowPos, ShowWindow,
    WindowFromPoint, BM_CLICK, ES_MULTILINE, ES_NUMBER, ES_PASSWORD, ES_READONLY, GA_PARENT,
    GA_ROOT, GET_WINDOW_CMD, GUITHREADINFO, GWL_EXSTYLE, GWL_STYLE, GW_CHILD, GW_HWNDNEXT,
    HTTRANSPARENT, HWND_TOP, SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SW_SHOWNOACTIVATE, WA_ACTIVE, WM_ACTIVATE, WM_CHAR, WM_GETTEXTLENGTH, WM_HSCROLL, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCHITTEST, WM_NULL, WM_SETFOCUS, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_VSCROLL,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};
use winuse_common::{ElementNode, Rect, RuntimeState, WinUseError, WinUseResult};

use crate::capture::{capture_behind, RawCapture};
use crate::dpi::{
    floating_popups, foreground_window, get_root_window_hwnd, is_hwnd_owned_by_hwnd,
    is_window_answering, read_window_class, read_window_rect,
};
pub use crate::hidden::has_stopped_drawing;
use crate::input::{note_click, parse_virtual_key};
use crate::page::is_page;
use crate::settle::{is_opening_a_dialog, Judge, Patience, Settled, Verdict};

mod fields;
mod front;

pub use fields::Slider;
pub use fields::{
    ensure_takes, field_in, field_kind, has_lines, is_empty, is_opened_at, move_slider,
    place_cursor, put_text_in, text_over, type_into, wait_for_cursor, FieldKind, Into,
};
pub use front::{KeepsFront, KeysCome, WorksBehind};

/// How long a program may take to answer one message.
const ANSWER_LIMIT: Duration = Duration::from_millis(500);
/// The time between the two clicks of a double click.
const BETWEEN_CLICKS: Duration = Duration::from_millis(60);
/// How often a window is looked at until it has come to rest.
const LOOK_EVERY: Duration = Duration::from_millis(30);

fn window(hwnd: isize) -> HWND {
    HWND(hwnd as *mut std::ffi::c_void)
}

pub(crate) fn class_of(hwnd: isize) -> String {
    // SAFETY: a window that is gone has no class.
    unsafe { read_window_class(window(hwnd)) }
}

pub(crate) fn place_of(hwnd: isize) -> Rect {
    // SAFETY: a window that is gone has an empty place.
    unsafe { read_window_rect(window(hwnd)) }
}

pub(crate) fn style_of(hwnd: isize) -> u32 {
    // SAFETY: a plain call; a window that is gone has no style.
    unsafe { GetWindowLongW(window(hwnd), GWL_STYLE) as u32 }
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
/// It is looked for as Windows does it for the mouse. A frame around other controls can lie over
/// them, and says that it is not meant.
pub fn child_at(hwnd: isize, point: (i32, i32)) -> isize {
    /// More windows inside of each other than any program has.
    const DEEPEST: usize = 64;
    let mut at = hwnd;
    for _ in 0..DEEPEST {
        // What reaches out of a window is cut off at its edge.
        if !is_in_client_area(at, point) {
            break;
        }
        match children_of(at).find(|&child| takes_mouse_at(child, point)) {
            Some(child) => at = child,
            None => break,
        }
    }
    at
}

/// The windows directly inside of a window, from the top to the bottom.
pub(crate) fn children_of(hwnd: isize) -> impl Iterator<Item = isize> {
    /// They can change their order meanwhile, and one could come again and again.
    const MOST: usize = 4_096;
    let next = |hwnd: isize, which: GET_WINDOW_CMD| {
        // SAFETY: a plain call; a window that is gone has no neighbours.
        let found = unsafe { GetWindow(window(hwnd), which) };
        found.ok().map(|found| found.0 as isize)
    };
    std::iter::successors(next(hwnd, GW_CHILD), move |&child| next(child, GW_HWNDNEXT)).take(MOST)
}

fn is_in_client_area(hwnd: isize, point: (i32, i32)) -> bool {
    let mut area = RECT::default();
    // SAFETY: fills in the rectangle.
    let known = unsafe { GetClientRect(window(hwnd), &mut area) }.is_ok();
    let inside = inside_of(window(hwnd), point);
    inside.is_some_and(|(x, y)| {
        known && (0..area.right).contains(&x) && (0..area.bottom).contains(&y)
    })
}

fn takes_mouse_at(hwnd: isize, (x, y): (i32, i32)) -> bool {
    let target = window(hwnd);
    let mut place = RECT::default();
    // SAFETY: plain calls; a window that is gone cannot be seen.
    let lies_there = unsafe {
        IsWindowVisible(target).as_bool()
            && IsWindowEnabled(target).as_bool()
            && GetWindowLongW(target, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 == 0
            && GetWindowRect(target, &mut place).is_ok()
    };
    lies_there
        && Rect::new(place.left, place.top, place.right, place.bottom).contains(x, y)
        && !lets_mouse_through(hwnd, (x, y))
}

/// Whether a window says that the mouse means what lies under it.
fn lets_mouse_through(hwnd: isize, (x, y): (i32, i32)) -> bool {
    let mut place = POINT { x, y };
    // SAFETY: a plain call.
    let _ = unsafe { PhysicalToLogicalPointForPerMonitorDPI(window(hwnd), &mut place) };
    let part = ask(hwnd, WM_NCHITTEST, 0, both(place.x, place.y).0);
    part.is_some_and(|part| part as i32 == HTTRANSPARENT)
}

/// Whether a click at `point` of window `surface` reaches a control: nothing else in its own
/// program lies there, and it is not scrolled out of sight.
pub fn can_be_hit(surface: isize, control: &ElementNode, point: (i32, i32)) -> bool {
    let (own, there) = (control.native_hwnd, child_at(surface, point));
    if own == 0 || own == surface {
        // A tab or an entry of a list has no window of its own, but it is in one.
        let holder = holder_of(surface, control);
        return holder.is_none_or(|holder| there == holder);
    }
    // SAFETY: plain calls; a window that is gone is inside of none.
    let is_inside = |inner, outer| unsafe { IsChild(window(outer), window(inner)) }.as_bool();
    there == own
        || is_inside(there, own)
        // A text lets the click through to what it stands on.
        || (is_inside(own, there) && lets_mouse_through(own, point))
}

/// The control of Windows that a tab, an entry or the head of a column is in. `None` for one
/// that the program draws in another way.
fn holder_of(surface: isize, control: &ElementNode) -> Option<isize> {
    let classes: &[&str] = match control.control_type.as_str() {
        "TabItem" => &["systabcontrol32"],
        "ListItem" | "DataItem" => &["listbox", "syslistview32", "combolbox"],
        "TreeItem" => &["systreeview32"],
        "HeaderItem" => &["sysheader32"],
        _ => return None,
    };
    let holds = |hwnd: isize| {
        let class = class_of(hwnd).to_ascii_lowercase();
        if !classes.iter().any(|holder| class.contains(holder)) {
            return None;
        }
        // SAFETY: a window that is gone has no place.
        let place = unsafe { read_window_rect(window(hwnd)) };
        Some((place.intersection(control.rect)?.area(), hwnd))
    };
    let mut inside = vec![surface];
    let mut best = None;
    while let Some(hwnd) = inside.pop() {
        best = best.max(holds(hwnd));
        // SAFETY: a plain call.
        let is_seen = |child: &isize| unsafe { IsWindowVisible(window(*child)) }.as_bool();
        inside.extend(children_of(hwnd).filter(is_seen));
    }
    best.map(|(_, hwnd)| hwnd)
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

/// Whether the controls in a window hear no click that is only sent. Tk asks Windows whether the
/// button of the mouse is down, also for those of its controls that Windows draws.
fn hears_no_click(hwnd: isize) -> bool {
    class_of(get_root_window_hwnd(hwnd)) == "TkTopLevel"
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
    // SAFETY: a plain call; a window that is gone is in none.
    let main = unsafe { GetAncestor(target, GA_ROOT) };
    let active = about_the_thread_of(button).map_or(HWND::default(), |about| about.hwndActive);
    window_at(point) != button || !(active.0.is_null() || active == main)
}

/// Send a window what a left click at `point` would have become. False when it takes nothing.
pub fn post_click(
    runtime: &RuntimeState,
    hwnd: isize,
    point: (i32, i32),
    clicks: u32,
) -> WinUseResult<bool> {
    until_no_key_is_held(runtime)?;
    let there = child_at(hwnd, point);
    if ignores_messages(there) || hears_no_click(there) || is_held_by_a_dialog(hwnd) {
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
    if has_to_be_told(there, point) {
        // It gets the focus as from the mouse, so that the program hears that the last field was
        // left. The button of the mouse goes up beside it, which makes no click of it.
        let beside = |message: u32| {
            // SAFETY: as above.
            unsafe { PostMessageW(window(there), message, WPARAM(0), both(-9, -9)) }.is_ok()
        };
        let mut taken = post(WM_LBUTTONDOWN, DOWN) && beside(WM_LBUTTONUP);
        for _ in 0..clicks.max(1) {
            taken = taken && post(BM_CLICK, 0);
        }
        return Ok(taken);
    }
    // Many controls look where the pointer went before they look at the button.
    let mut taken = post(WM_MOUSEMOVE, 0) && post(WM_LBUTTONDOWN, DOWN) && post(WM_LBUTTONUP, 0);
    if clicks > 1 {
        // Nobody clicks twice in the same moment, and some programs do not take that for a
        // double click.
        std::thread::sleep(BETWEEN_CLICKS);
        taken = taken && post(WM_LBUTTONDBLCLK, DOWN) && post(WM_LBUTTONUP, 0);
    }
    note_click(point);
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
    until_no_key_is_held(runtime)?;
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

/// Whether the program of a window that is in front has noticed that. Windows only tells it, and it
/// gets to that with its next message.
pub(crate) fn has_noticed_the_front(hwnd: isize) -> bool {
    let is_active = |about: GUITHREADINFO| !about.hwndActive.0.is_null();
    about_the_thread_of(hwnd).is_none_or(is_active) && is_window_answering(hwnd, ANSWER_LIMIT)
}

/// Send a window a message and wait for the answer. `None` when there is none in time.
fn ask(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> Option<usize> {
    ask_within(ANSWER_LIMIT, hwnd, message, wparam, lparam)
}

fn ask_within(
    limit: Duration,
    hwnd: isize,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> Option<usize> {
    let mut answer = 0;
    // SAFETY: waits at most this long for the program of a window that may be gone.
    let sent = unsafe {
        SendMessageTimeoutW(
            window(hwnd),
            message,
            WPARAM(wparam),
            LPARAM(lparam),
            SMTO_ABORTIFHUNG,
            limit.as_millis() as u32,
            Some(&mut answer),
        )
    };
    (sent.0 != 0).then_some(answer)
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

/// Wait until the person holds no key that changes what others mean. A program asks for the state of
/// these keys when it gets to a message, and Windows tells it what is really held: with the Shift
/// of a capital letter that somebody types in front, Delete would become Shift+Delete.
fn until_no_key_is_held(runtime: &RuntimeState) -> WinUseResult<()> {
    const KEYS: [VIRTUAL_KEY; 5] = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN];
    const LONGEST: Duration = Duration::from_millis(400);
    /// Somebody who plays or draws holds one for much longer. Then nothing waits for that again in
    /// this time.
    const AGAIN_AFTER: Duration = Duration::from_secs(3);
    static IN_VAIN: Mutex<Option<Instant>> = Mutex::new(None);
    // SAFETY: reads the state of a key.
    let is_held = |key: &VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0;
    let mut in_vain = IN_VAIN.lock();
    if in_vain.is_none_or(|at| at.elapsed() > AGAIN_AFTER) {
        let began = Instant::now();
        while KEYS.iter().any(is_held) && began.elapsed() < LONGEST {
            std::thread::sleep(Duration::from_millis(5));
        }
        *in_vain = (began.elapsed() >= LONGEST).then(Instant::now);
    }
    drop(in_vain);
    runtime.ensure_may_go_on()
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
    until_no_key_is_held(runtime)?;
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
    // To share its state with a thread that hangs would make this one hang, too. A key alone can
    // wait there until the program is done with something else.
    let is_free = is_window_answering(there, ANSWER_LIMIT);
    if !is_free && !held.is_empty() {
        return Err(WinUseError::Timeout("the program does not answer".into()));
    }
    // SAFETY: plain call.
    let thread = unsafe { GetWindowThreadProcessId(window(there), None) };
    let shared = is_free.then(|| SharedKeys::with(thread, &held)).flatten();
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
    for n in 0..repeat.max(1) {
        if n > 0 {
            until_no_key_is_held(runtime)?;
        }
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

/// Wait until a program has gone through the messages it has. A question that is sent goes before
/// them, and is answered whenever the program gets the next one. So between two answers it has
/// got at least one, however busy it is.
pub fn wait_until_read(hwnd: isize) {
    for _ in 0..4 {
        is_window_answering(hwnd, ANSWER_LIMIT);
        std::thread::sleep(Duration::from_millis(8));
    }
}

/// Send text to a window, character by character, to where its cursor is. False when it takes
/// nothing.
pub fn post_text(runtime: &RuntimeState, hwnd: isize, text: &str) -> WinUseResult<bool> {
    if is_page(hwnd) {
        type_in_page(runtime, hwnd, text)?;
        return Ok(true);
    }
    let is_wpf = is_wpf(hwnd);
    if !is_wpf && !is_qt(hwnd) {
        return post_characters(runtime, hwnd, text);
    }
    // These take a line break only as the key.
    for (n, line) in text.replace("\r\n", "\n").split('\n').enumerate() {
        if n > 0 {
            post_keys(runtime, hwnd, &["enter".to_string()], 1)?;
            // Qt fetches the next character for the key, when there is one already.
            wait_until_read(hwnd);
        }
        if !post_characters(runtime, hwnd, line)? {
            return Ok(false);
        }
    }
    if !is_wpf {
        return Ok(true);
    }
    // It asks which buttons can be used only when a key has come up. This one does nothing else.
    let word = WPARAM(usize::from(VK_SHIFT.0));
    for (message, goes_up) in [(WM_KEYDOWN, false), (WM_KEYUP, true)] {
        let about = about_key(VK_SHIFT, goes_up, false);
        // SAFETY: as for a click.
        let _ = unsafe { PostMessageW(window(hwnd), message, word, about) };
    }
    Ok(true)
}

/// Text for a page. It takes a line break only as the key, and with a key a browser fetches the
/// characters that wait for it, which would overtake the line break. So they are sent and not
/// posted: they are taken in this order, and a key is over before the next line comes.
fn type_in_page(runtime: &RuntimeState, page: isize, text: &str) -> WinUseResult<()> {
    /// Characters between two looks at whether it may go on.
    const AT_ONCE: usize = 64;
    let write = |unit: &u16| {
        let (unit, once) = (WPARAM(usize::from(*unit)), LPARAM(1));
        // SAFETY: does not wait; a window that is gone or belongs to a program with more rights
        // is an error.
        unsafe { SendNotifyMessageW(window(page), WM_CHAR, unit, once) }.is_ok()
    };
    let press = |key: VIRTUAL_KEY, character: Option<u8>| {
        let (word, down) = (usize::from(key.0), about_key(key, false, false).0);
        ask(page, WM_KEYDOWN, word, down)?;
        if let Some(character) = character {
            ask(page, WM_CHAR, usize::from(character), down)?;
        }
        ask(page, WM_KEYUP, word, about_key(key, true, false).0)
    };
    let text = text.replace("\r\n", "\n");
    let mut typed = 0;
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            until_no_key_is_held(runtime)?;
            if press(VK_RETURN, Some(b'\r')).is_none() {
                return Err(stopped_taking_text(typed));
            }
        }
        let units: Vec<u16> = line.encode_utf16().collect();
        for some in units.chunks(AT_ONCE) {
            until_no_key_is_held(runtime)?;
            // It answers after all of them.
            if !some.iter().all(write) || ask(page, WM_NULL, 0, 0).is_none() {
                return Err(stopped_taking_text(typed));
            }
            typed += some.len();
        }
    }
    // Some fields look at their text only when a key comes up. This one does nothing else.
    press(VK_SHIFT, None);
    Ok(())
}

fn stopped_taking_text(after: usize) -> WinUseError {
    WinUseError::Internal(format!(
        "the program stopped taking text after {after} characters; look at the field before you go on"
    ))
}

fn post_characters(runtime: &RuntimeState, hwnd: isize, text: &str) -> WinUseResult<bool> {
    /// Characters between two looks at whether it may go on. A window has room for some
    /// thousand messages, so it is also waited for then.
    const AT_ONCE: usize = 256;
    if ignores_messages(hwnd) {
        return Ok(false);
    }
    // A table of Windows Forms drops a space that no key has brought, so each character comes with
    // its key there, as from a keyboard. They are sent and not posted: the program would make a
    // character of its own from a key that it fetches.
    let comes_with_a_key = is_windows_forms(hwnd);
    let write = |unit: u16| {
        let (target, unit, once) = (window(hwnd), WPARAM(usize::from(unit)), LPARAM(1));
        // SAFETY: as for a click.
        unsafe {
            if !comes_with_a_key {
                return PostMessageW(target, WM_CHAR, unit, once);
            }
            let key = |message, goes_up| {
                let about = about_key(VK_PACKET, goes_up, false);
                SendNotifyMessageW(target, message, WPARAM(usize::from(VK_PACKET.0)), about)
            };
            key(WM_KEYDOWN, false)?;
            SendNotifyMessageW(target, WM_CHAR, unit, once)?;
            key(WM_KEYUP, true)
        }
    };
    let text = text.replace("\r\n", "\n").replace('\n', "\r");
    for (n, unit) in text.encode_utf16().enumerate() {
        if n % AT_ONCE == 0 {
            if n > 0 {
                is_window_answering(hwnd, ANSWER_LIMIT);
            }
            until_no_key_is_held(runtime)?;
        }
        if write(unit).is_err() {
            if n == 0 {
                return Ok(false);
            }
            return Err(stopped_taking_text(n));
        }
    }
    Ok(true)
}

/// Whether Qt draws the controls in a window. It takes messages about the mouse and the keyboard
/// like input, also when the window is covered.
pub fn is_qt(hwnd: isize) -> bool {
    let class = class_of(hwnd);
    class.starts_with("Qt") && class.contains("QWindow")
}

/// Whether WPF draws the controls in a window. It takes no message about the mouse while the
/// real pointer is somewhere else, and none about the keyboard before it has had the focus.
pub fn is_wpf(hwnd: isize) -> bool {
    class_of(hwnd).starts_with("HwndWrapper[")
}

/// Let a window know that it has the keyboard, so that it takes the keys that are sent. WPF and
/// browsers do not listen before that, and a browser stops when the person goes to another
/// window. What is in front stays there.
pub fn let_it_take_keys(hwnd: isize) {
    if keyboard_focus_in(hwnd).is_some() {
        return;
    }
    if is_wpf(hwnd) {
        ask(hwnd, WM_SETFOCUS, 0, 0);
    } else if is_page(hwnd) && get_root_window_hwnd(hwnd) == hwnd {
        ask(hwnd, WM_ACTIVATE, WA_ACTIVE as usize, 0);
    }
}

pub fn is_windows_forms(hwnd: isize) -> bool {
    class_of(hwnd).starts_with("WindowsForms10.")
}

/// Whether a window is the pair of arrows beside a number of Windows Forms. They do nothing when
/// UI Automation presses them while the window is covered, but take a click.
pub fn is_pair_of_arrows(hwnd: isize) -> bool {
    const WIDEST: i32 = 32;
    // SAFETY: a plain call; a window that is gone has no parent.
    let number = unsafe { GetAncestor(window(hwnd), GA_PARENT) }.0 as isize;
    is_windows_forms(hwnd) && place_of(hwnd).width() <= WIDEST && field_in(number).is_some()
}

/// Whether the control at a point may not hear clicks because something covers that place.
/// Windows Forms asks Windows what lies there when the button of the mouse goes up. What reacts
/// when it goes down hears it all the same: a field gets the cursor, an entry is chosen.
pub fn is_deaf_when_covered(surface: isize, point: (i32, i32), clicks: u32) -> bool {
    let there = child_at(surface, point);
    let class = class_of(there).to_ascii_lowercase();
    let hears_it = class.contains("syslistview32")
        || class.contains(".button.")
        || (clicks < 2 && is_classic_class(&class));
    is_windows_forms(there) && !hears_it && window_at(point) != there
}

pub(crate) fn window_at((x, y): (i32, i32)) -> isize {
    // SAFETY: a plain call.
    unsafe { WindowFromPoint(POINT { x, y }) }.0 as isize
}

/// A point where a click reaches window `inner` of `surface`.
pub fn place_on_window(surface: isize, inner: isize) -> Option<(i32, i32)> {
    // SAFETY: a window that is gone has no place.
    let place = unsafe { read_window_rect(window(inner)) };
    let (x, y) = place.center();
    let aside = place.width() / 4;
    [(x, y), (x - aside, y), (x + aside, y)]
        .into_iter()
        .find(|&at| child_at(surface, at) == inner)
}

/// Whether a window is one of the controls that Windows brings along, or was made from one.
/// They live on messages: a list tells its program what was chosen only when a message about
/// the mouse chose it, and to press a button UI Automation brings its window to the front.
pub fn is_classic_control(hwnd: isize) -> bool {
    is_classic_class(&class_of(hwnd).to_ascii_lowercase())
}

fn is_classic_class(class: &str) -> bool {
    const CLASSES: [&str; 15] = [
        "button",
        "combobox",
        "combolbox",
        "edit",
        "listbox",
        "msctls_trackbar32",
        "msctls_updown32",
        "sysheader32",
        "syslink",
        "syslistview32",
        "sysmonthcal32",
        "systabcontrol32",
        "systreeview32",
        "toolbarwindow32",
        "tcheckbox",
    ];
    // Windows Forms: "WindowsForms10.BUTTON.app.0.141b42a_r6_ad1".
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

    pub fn is_of(&self, hwnd: isize) -> bool {
        self.hwnd == hwnd
    }

    /// Whether the window looks the same in both at this place of the screen. True when there is
    /// no picture of it.
    pub fn is_same_at(&self, other: &Self, place: Rect) -> bool {
        let both = self.picture.as_ref().zip(other.picture.as_ref());
        both.is_none_or(|(one, other)| looks_the_same_at(one, other, place))
    }

    pub fn sketch(&self) -> Option<Sketch> {
        let picture = self.picture.as_ref()?;
        Some(Sketch {
            hwnd: self.hwnd,
            place: picture.capture_rect,
            tiles: tiles_of(picture),
        })
    }
}

/// What a window looked like, in some kilobytes instead of megabytes: enough to tell later where
/// it has changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Sketch {
    hwnd: isize,
    place: Rect,
    /// A number for each square of the picture, which is another one when a pixel is.
    tiles: Vec<u64>,
}

impl Sketch {
    /// The side of a square.
    const TILE: usize = 32;

    pub fn is_of(&self, hwnd: isize) -> bool {
        self.hwnd == hwnd
    }

    /// The part of the screen in which the window looks different `now`.
    pub fn changed_in(&self, now: &Self) -> Option<Rect> {
        if self.place != now.place || self.tiles.len() != now.tiles.len() {
            return Some(now.place);
        }
        let (place, tile) = (now.place, Self::TILE as i32);
        let wide = (place.width().max(1) as usize).div_ceil(Self::TILE);
        let both = self.tiles.iter().zip(&now.tiles).enumerate();
        let changed = both.filter(|(_, (before, now))| before != now);
        let changed = changed.map(|(n, _)| {
            let left = place.left + (n % wide) as i32 * tile;
            let top = place.top + (n / wide) as i32 * tile;
            Rect::new(left, top, left + tile, top + tile)
        });
        changed.reduce(|a, b| a.union(b))
    }
}

fn tiles_of(picture: &RawCapture) -> Vec<u64> {
    const MIXES: u64 = 0x9e37_79b9_7f4a_7c15;
    /// The fourth byte of a pixel says nothing.
    const COLOURS: u64 = 0x00ff_ffff_00ff_ffff;
    let line = picture.width as usize * 4;
    let wide = (picture.width as usize).div_ceil(Sketch::TILE);
    let high = (picture.height as usize).div_ceil(Sketch::TILE);
    let mut tiles = vec![0_u64; wide * high];
    if tiles.is_empty() {
        return tiles;
    }
    for (y, line) in picture.bgra.chunks_exact(line).enumerate() {
        let row = &mut tiles[y / Sketch::TILE * wide..][..wide];
        for (tile, part) in row.iter_mut().zip(line.chunks(Sketch::TILE * 4)) {
            for pixels in part.chunks(8) {
                let mut two = [0; 8];
                two[..pixels.len()].copy_from_slice(pixels);
                let two = u64::from_le_bytes(two) & COLOURS;
                *tile = (*tile ^ two).wrapping_mul(MIXES).rotate_left(29);
            }
        }
    }
    tiles
}

fn looks_the_same_at(one: &RawCapture, other: &RawCapture, place: Rect) -> bool {
    let whole = one.capture_rect;
    if whole != other.capture_rect || one.bgra.len() != other.bgra.len() {
        return false;
    }
    let Some(place) = whole.intersection(place) else {
        return true;
    };
    let (left, right) = (place.left - whole.left, place.right - whole.left);
    (place.top - whole.top..place.bottom - whole.top).all(|y| {
        let line = y as usize * one.width as usize;
        let part = (line + left as usize) * 4..(line + right as usize) * 4;
        let pixels = |picture: &RawCapture| -> Vec<[u8; 3]> {
            let part = picture.bgra.get(part.clone()).unwrap_or_default();
            // The fourth byte of a pixel says nothing.
            part.as_chunks::<4>()
                .0
                .iter()
                .map(|&[b, g, r, _]| [b, g, r])
                .collect()
        };
        pixels(one) == pixels(other)
    })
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
/// again. Returns the last look, too.
pub fn wait_until_at_rest(
    before: &Look,
    patience: Patience,
    carry_on: impl Fn() -> bool,
) -> Option<(Settled, Look)> {
    let first = before.picture.as_ref()?;
    let started = Instant::now();
    let now = || started.elapsed().as_secs_f64() * 1_000.0;
    let mut judge = Judge::new(first.capture_rect, patience, None);
    let mut last: Option<RawCapture> = None;
    let at_rest = loop {
        std::thread::sleep(LOOK_EVERY);
        let above = floating_popups(before.hwnd);
        // It may have been closed, which is a change as well.
        let Ok(picture) = capture_behind(before.hwnd, &above) else {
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
        let busy = || {
            is_opening_a_dialog(before.hwnd)
                || !is_window_answering(before.hwnd, Duration::from_millis(12))
                // Something can have come up while the picture was taken.
                || floating_popups(before.hwnd) != above
        };
        match judge.verdict(now(), busy) {
            Verdict::Wait(_) => {}
            Verdict::AtRest => break true,
            Verdict::StillMoving => break false,
        }
    };
    let settled = Settled {
        changed: judge.changed(),
        at_rest,
        as_it_was: false,
        waited: started.elapsed(),
    };
    let look = Look {
        hwnd: before.hwnd,
        picture: last,
    };
    Some((settled, look))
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

    #[test]
    fn a_sketch_tells_where_a_window_has_changed() {
        let sketch = |picture: RawCapture| {
            let picture = Some(picture);
            Look { hwnd: 7, picture }.sketch().unwrap()
        };
        let before = sketch(picture(100, 70));
        assert!(before.is_of(7) && !before.is_of(8));
        let mut now = picture(100, 70);
        now.bgra[(40 * 100 + 33) * 4 + 3] ^= 0xff;
        assert_eq!(before.changed_in(&sketch(now)), None, "no colour");
        // The pixel at (33, 40), and one more in the last square.
        let mut now = picture(100, 70);
        let (left, top) = (now.capture_rect.left, now.capture_rect.top);
        now.bgra[(40 * 100 + 33) * 4] ^= 1;
        let one = before.changed_in(&sketch(now));
        assert_eq!(
            one,
            Some(Rect::new(left + 32, top + 32, left + 64, top + 64))
        );
        let mut now = picture(100, 70);
        now.bgra[(40 * 100 + 33) * 4] ^= 1;
        now.bgra[(69 * 100 + 99) * 4 + 1] ^= 1;
        let both = before.changed_in(&sketch(now));
        assert_eq!(
            both,
            Some(Rect::new(left + 32, top + 32, left + 128, top + 96))
        );
        // It has another size now.
        let larger = picture(110, 70);
        let place = larger.capture_rect;
        assert_eq!(before.changed_in(&sketch(larger)), Some(place));
    }

    #[test]
    fn a_change_beside_a_control_is_none_of_its_own() {
        let before = picture(20, 10);
        let mut now = picture(20, 10);
        now.bgra[(6 * 20 + 9) * 4 + 1] = 200; // at 109, 56 of the screen
        let same = |place| looks_the_same_at(&before, &now, place);
        assert!(!same(Rect::new(105, 54, 115, 58)));
        assert!(!same(Rect::new(0, 0, 900, 900)), "larger than the window");
        assert!(same(Rect::new(105, 57, 115, 60)) && same(Rect::new(110, 50, 120, 60)));
        assert!(same(Rect::new(300, 300, 310, 310)), "not in the window");
        now.bgra[(6 * 20 + 9) * 4 + 1] = 7;
        now.bgra[(6 * 20 + 9) * 4 + 3] = 0;
        assert!(looks_the_same_at(&before, &now, before.capture_rect));
        let other = picture(20, 11);
        assert!(!looks_the_same_at(&before, &other, before.capture_rect));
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
