use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use winuse_common::{
    clamp_drag_duration_ms, PointerButton, RuntimeState, WinUseError, WinUseResult,
};

#[cfg(windows)]
use crate::behind::has_noticed_the_front;
#[cfg(windows)]
use crate::guards::aimed_at;
#[cfg(windows)]
use crate::rights::ensure_input_arrives;

#[cfg(windows)]
use windows::core::{PCWSTR, PWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, WPARAM};
#[cfg(windows)]
use windows::Win32::Graphics::Dwm::DwmFlush;
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::ScreenToClient;
#[cfg(windows)]
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
#[cfg(windows)]
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessId, OpenProcessToken};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetDoubleClickTime, MapVirtualKeyW, SendInput, INPUT, INPUT_0,
    INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY, VK_APPS, VK_BACK, VK_CONTROL,
    VK_DELETE, VK_DIVIDE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F10, VK_F11, VK_F12, VK_F2, VK_F3,
    VK_F4, VK_F5, VK_F6, VK_F7, VK_F8, VK_F9, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_NUMLOCK, VK_PAUSE, VK_PRIOR, VK_RCONTROL, VK_RETURN,
    VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_SNAPSHOT, VK_SPACE, VK_TAB, VK_UP,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::{
    ShellExecuteExW, ShellExecuteW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, PostMessageW, SetCursorPos, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_SWAPBUTTON, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOWNORMAL,
    WM_LBUTTONDOWN, WM_LBUTTONUP,
};

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub struct LaunchAppResult {
    pub detail: String,
    pub pid: Option<u32>,
}

/// Marks the events this program sends (`dwExtraInfo`), so that hooks, also those of another
/// DeskUse on the same desktop, can tell them from input that other programs inject. The lower
/// half is free. Not more than 32 bits: the rest does not reach a hook.
#[cfg(windows)]
pub(crate) const INPUT_TAG: u32 = 0x4B53_0000;

/// The tag of an event that belongs to one place. The lower half says which server sent it.
#[cfg(windows)]
fn aimed_tag() -> usize {
    // Process numbers are multiples of four. Zero would be an event without a place.
    let server = (std::process::id() / 4) % 0xFFFF + 1;
    (INPUT_TAG | server) as usize
}

/// Whether a DeskUse server has sent the event with this `dwExtraInfo`.
#[cfg(windows)]
pub(crate) fn from_a_server(tag: usize) -> bool {
    tag as u32 & 0xFFFF_0000 == INPUT_TAG
}

/// Whether this server has sent it, for one place.
#[cfg(windows)]
pub(crate) fn aimed_by_this_server(tag: usize) -> bool {
    tag as u32 == aimed_tag() as u32
}

/// How long the pointer stays where the server clicked before it goes back to the person.
/// Programs read its position while they handle a click: to open a menu there, or to see
/// whether the button was released over the control.
#[cfg(windows)]
const GIVE_BACK_AFTER: Duration = Duration::from_millis(60);
/// Pause before a dragged object is dropped, so that the target under it notices.
#[cfg(windows)]
const DROP_REST: Duration = Duration::from_millis(40);
/// Time between two positions of a drag.
#[cfg(windows)]
const DRAG_STEP_MS: u64 = 12;
/// Events of typed text that go out as one batch. Between two batches a person can take over.
#[cfg(windows)]
const TEXT_BATCH: usize = 128;

/// Send one batch of input. Windows keeps the clicks and keys of others out of it, but the
/// pointer can be moved in between, see `send_there`.
#[cfg(windows)]
fn send(inputs: &[INPUT]) -> WinUseResult<()> {
    // SAFETY: a valid slice of INPUT structures and their size.
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        return Ok(());
    }
    Err(WinUseError::InputBlocked(
        "Windows did not take the mouse or keyboard input. The desktop is locked or \
         disconnected, shows a UAC prompt, or another program blocks input. Nobody but the \
         person at the PC can change that."
            .into(),
    ))
}

/// How often something is sent again that did not come where it belongs, and how soon.
#[cfg(windows)]
const TRIES: u32 = 8;
#[cfg(windows)]
const TRY_AGAIN_AFTER: Duration = Duration::from_millis(2);

/// The pointer does not stay where the server puts it.
#[cfg(windows)]
fn pulled_away() -> WinUseError {
    WinUseError::Internal(
        "The pointer was pulled away again and again while the mouse input went out, so it did not happen, or not all of it. Another program or the remote desktop client keeps moving the pointer. Look at the screen before you go on.".into(),
    )
}

/// Send the press or the release of `held`, or both, and see to it that they happen at `place`.
/// What comes somewhere else no program gets (`aimed_at`): then `all` of it is sent again, or
/// only the release when the press was right. False when that does not help; nothing is held
/// down then. When Windows takes no more input in between, the release follows later.
#[cfg(windows)]
fn send_there(
    runtime: &Arc<RuntimeState>,
    held: Held,
    place: (i32, i32),
    all: &[INPUT],
) -> WinUseResult<bool> {
    let generation = runtime.stop_generation();
    let release = [held.input(true, Some(place))];
    let mut next = all;
    let mut down = false;
    let or_later = |down: bool, why: WinUseError| {
        if down {
            still_held(held);
        }
        why
    };
    for _ in 0..TRIES {
        let lost = aimed_at(place, || send(next)).map_err(|why| or_later(down, why))?;
        if lost.press {
            // Nothing has happened yet, so a person who takes over prevents it.
            still_in_control(runtime, generation)?;
            next = all;
        } else if lost.release {
            next = &release;
            down = true;
        } else {
            return Ok(true);
        }
        tracing::debug!("a mouse button did not come where it belongs; sending it again");
        thread::sleep(TRY_AGAIN_AFTER);
    }
    if down {
        send(&[held.input(true, None)]).map_err(|why| or_later(true, why))?;
    }
    Ok(false)
}

/// The release of something that is down could not be sent: see to it that it is, as soon as
/// Windows takes input again.
#[cfg(windows)]
fn still_held(held: Held) {
    let mut all = HELD.lock();
    if !all.contains(&held) {
        all.push(held);
    }
    drop(all);
    release_later();
}

/// Stop in the middle of a longer input when the person has taken over or stopped the AI
/// since it began, even if control has come back in the meantime.
#[cfg(windows)]
fn still_in_control(runtime: &RuntimeState, generation: u64) -> WinUseResult<()> {
    runtime.ensure_may_go_on()?;
    if runtime.stop_generation() != generation {
        return Err(WinUseError::UserControlYielded {
            reason: "the person stopped the AI in the middle of this action".into(),
        });
    }
    Ok(())
}

/// Something the server keeps pressed between two batches of input. A click and a chord are
/// one batch that ends with everything released; a drag is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Button(PointerButton),
    #[cfg(windows)]
    Key(VIRTUAL_KEY),
}

static HELD: Mutex<Vec<Held>> = Mutex::new(Vec::new());

#[cfg(windows)]
impl Held {
    fn input(self, up: bool, at: Option<(i32, i32)>) -> INPUT {
        match self {
            Self::Button(button) => mouse_input(button_flag(button, up), at, 0),
            Self::Key(key) => vk_input(key, up),
        }
    }
}

/// Press something, at `at` if it is a button, and remember it, so that a stop can let go of it.
#[cfg(windows)]
fn hold(runtime: &Arc<RuntimeState>, held: Held, at: Option<(i32, i32)>) -> WinUseResult<()> {
    // The lock is never kept while input is sent: the hook that sees the input may be waiting
    // for it.
    HELD.lock().push(held);
    let press = [held.input(false, at)];
    let sent = match at {
        Some(place) => send_there(runtime, held, place, &press)
            .and_then(|there| there.then_some(()).ok_or_else(pulled_away)),
        None => send(&press),
    };
    if sent.is_err() {
        HELD.lock().retain(|h| *h != held);
    } else if !HELD.lock().contains(&held) {
        // Let go by `release_held_input` before it was really down.
        send(&[held.input(true, None)])?;
    }
    sent
}

/// Release it again, unless a stop already did. With `at` it is released there, wherever the
/// pointer has got to, so a drop cannot miss its place.
#[cfg(windows)]
fn let_go(runtime: &Arc<RuntimeState>, held: Held, at: Option<(i32, i32)>) -> WinUseResult<()> {
    let was_held = {
        let mut all = HELD.lock();
        let before = all.len();
        all.retain(|h| *h != held);
        all.len() != before
    };
    if !was_held {
        return Ok(());
    }
    let release = [held.input(true, at)];
    let released = match at {
        Some(place) => send_there(runtime, held, place, &release),
        None => send(&release).map(|()| true),
    };
    match released.and_then(|there| ensure_input_arrives().map(|()| there)) {
        Ok(true) => Ok(()),
        Ok(false) => Err(pulled_away()),
        Err(e) => {
            still_held(held);
            Err(e)
        }
    }
}

/// Windows did not take the release: a UAC prompt has come up, somebody has locked the PC, or a
/// program with administrator rights has come to the front. The key or the button is still down
/// for the programs that saw it go down, so it is released as soon as that is possible.
#[cfg(windows)]
fn release_later() {
    static TRYING: AtomicBool = AtomicBool::new(false);
    if TRYING.swap(true, Ordering::AcqRel) {
        return;
    }
    let again = || loop {
        thread::sleep(Duration::from_millis(200));
        if let_go_of_all(&HELD, release_now) {
            TRYING.store(false, Ordering::Release);
            // Something may have been added while this was decided.
            if HELD.lock().is_empty() || TRYING.swap(true, Ordering::AcqRel) {
                return;
            }
        }
    };
    let started = thread::Builder::new()
        .name("deskuse-release".into())
        .spawn(again);
    if started.is_err() {
        TRYING.store(false, Ordering::Release);
    }
}

/// True when nothing is held any more. What `release` cannot let go of stays in the list.
fn let_go_of_all(all: &Mutex<Vec<Held>>, release: impl FnOnce(&[Held]) -> bool) -> bool {
    // The lock is never kept while input is sent, see `hold`.
    let held = std::mem::take(&mut *all.lock());
    if held.is_empty() || release(&held) {
        return true;
    }
    all.lock().extend(held);
    false
}

/// Whether Windows took it.
#[cfg(windows)]
fn release_now(held: &[Held]) -> bool {
    let ups: Vec<INPUT> = held.iter().rev().map(|h| h.input(true, None)).collect();
    // SAFETY: a valid slice of INPUT structures and their size.
    let sent = unsafe { SendInput(&ups, std::mem::size_of::<INPUT>() as i32) };
    sent as usize == ups.len() && ensure_input_arrives().is_ok()
}

/// Wait with something held down. Ends early when the person takes over or stops the AI.
#[cfg(windows)]
fn keep_holding(runtime: &RuntimeState, generation: u64, time: Duration) -> WinUseResult<()> {
    let until = Instant::now() + time;
    loop {
        still_in_control(runtime, generation)?;
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        thread::sleep(left.min(Duration::from_millis(15)));
    }
}

/// The keys that may be held during a mouse action.
#[cfg(windows)]
fn modifier_keys(names: &[String]) -> WinUseResult<Vec<VIRTUAL_KEY>> {
    let mut keys = Vec::new();
    for name in names {
        let key = parse_virtual_key(name).filter(|key| {
            matches!(
                *key,
                VK_CONTROL
                    | VK_LCONTROL
                    | VK_RCONTROL
                    | VK_SHIFT
                    | VK_LSHIFT
                    | VK_RSHIFT
                    | VK_MENU
                    | VK_LMENU
                    | VK_RMENU
                    | VK_LWIN
                    | VK_RWIN
            )
        });
        let Some(key) = key else {
            return Err(WinUseError::InvalidParams(format!(
                "'{name}' cannot be held during a mouse action; use ctrl, shift, alt or win"
            )));
        };
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    Ok(keys)
}

/// Do something with `keys` held down, and let go of them whatever happens.
#[cfg(windows)]
fn with_keys_held(
    runtime: &Arc<RuntimeState>,
    keys: &[VIRTUAL_KEY],
    action: impl FnOnce() -> WinUseResult<()>,
) -> WinUseResult<()> {
    let mut result = Ok(());
    for key in keys {
        result = result.and_then(|()| hold(runtime, Held::Key(*key), None));
    }
    let result = result.and_then(|()| action());
    keys.iter().rev().fold(result, |result, key| {
        let released = let_go(runtime, Held::Key(*key), None);
        result.and(released)
    })
}

/// Let go of everything the server holds down. Called when a person takes over and on every
/// stop; costs nothing when nothing is held.
#[cfg(windows)]
pub fn release_held_input() {
    if !let_go_of_all(&HELD, release_now) {
        release_later();
    }
}

#[cfg(not(windows))]
pub fn release_held_input() {}

/// Release every modifier key that is down, whoever pressed it (called on an emergency stop).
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
    // SAFETY: plain calls; the slice of INPUT structures is valid.
    unsafe {
        let ups: Vec<INPUT> = mods
            .iter()
            .filter(|vk| GetAsyncKeyState(i32::from(vk.0)) < 0)
            .map(|&vk| vk_input(vk, true))
            .collect();
        if !ups.is_empty() {
            SendInput(&ups, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

#[cfg(not(windows))]
pub fn release_all_modifiers() {}

/// SendInput wants a position as a part of the virtual desktop in steps of 1/65536 and cuts
/// off the rest when it turns that back into a pixel. One step more than the start of the
/// pixel lands in it on every desktop size.
fn absolute_position(at: i32, origin: i32, size: i32) -> i32 {
    let size = i64::from(size.max(1));
    let inside = (i64::from(at) - i64::from(origin)).clamp(0, size - 1);
    (inside * 65_536 / size + 1) as i32
}

/// Convert physical virtual-desktop pixel coordinates to SendInput absolute coordinates.
#[cfg(windows)]
fn to_absolute_coords(x: i32, y: i32) -> (i32, i32) {
    // SAFETY: reads system metrics.
    unsafe {
        (
            absolute_position(
                x,
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
            ),
            absolute_position(
                y,
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            ),
        )
    }
}

/// One mouse event; with `at` the pointer moves there first, as part of the same event.
#[cfg(windows)]
fn mouse_input(flags: MOUSE_EVENT_FLAGS, at: Option<(i32, i32)>, data: i32) -> INPUT {
    let mut mi = MOUSEINPUT {
        mouseData: data as u32,
        dwFlags: flags,
        dwExtraInfo: INPUT_TAG as usize,
        ..Default::default()
    };
    if let Some((x, y)) = at {
        (mi.dx, mi.dy) = to_absolute_coords(x, y);
        mi.dwFlags |= MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        mi.dwExtraInfo = aimed_tag();
    }
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi },
    }
}

#[cfg(windows)]
fn move_input(to: (i32, i32)) -> INPUT {
    mouse_input(MOUSE_EVENT_FLAGS(0), Some(to), 0)
}

#[cfg(windows)]
fn button_flag(button: PointerButton, up: bool) -> MOUSE_EVENT_FLAGS {
    // SAFETY: reads a setting.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    flag_of(button, up, swapped)
}

/// Input names the button of the mouse, not what it does. For somebody who uses the mouse with
/// the left hand (`swapped`), the click that presses a button is the one with the right one.
#[cfg(windows)]
fn flag_of(button: PointerButton, up: bool, swapped: bool) -> MOUSE_EVENT_FLAGS {
    let button = match (button, swapped) {
        (PointerButton::Left, true) => PointerButton::Right,
        (PointerButton::Right, true) => PointerButton::Left,
        (button, _) => button,
    };
    match (button, up) {
        (PointerButton::Left, false) => MOUSEEVENTF_LEFTDOWN,
        (PointerButton::Left, true) => MOUSEEVENTF_LEFTUP,
        (PointerButton::Right, false) => MOUSEEVENTF_RIGHTDOWN,
        (PointerButton::Right, true) => MOUSEEVENTF_RIGHTUP,
        (PointerButton::Middle, false) => MOUSEEVENTF_MIDDLEDOWN,
        (PointerButton::Middle, true) => MOUSEEVENTF_MIDDLEUP,
    }
}

/// Where the pointer is. `None` when Windows does not tell, for example on a locked desktop.
#[cfg(windows)]
pub fn pointer_position() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    // SAFETY: fills in the point.
    unsafe { GetCursorPos(&mut p) }.ok().map(|()| (p.x, p.y))
}

/// Where the person's pointer was before the server used it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Borrowed {
    home: (i32, i32),
    /// Where the server left it. If it is somewhere else now, the person has moved it.
    left: (i32, i32),
    /// Counts the uses: only the last one gives the pointer back.
    turn: u64,
}

impl Borrowed {
    /// The pointer is at `now` and is about to be used. Several clicks in a row borrow it
    /// once: until it was given back, the place to return to stays the same.
    fn again(before: Option<Self>, now: (i32, i32)) -> Self {
        let turn = before.map_or(0, |b| b.turn) + 1;
        let home = match before {
            Some(b) if b.left == now => b.home,
            _ => now,
        };
        Self {
            home,
            left: now,
            turn,
        }
    }
}

static BORROWED: Mutex<Option<Borrowed>> = Mutex::new(None);

/// Call before the pointer is moved for a click that ends with `give_back_pointer`.
#[cfg(windows)]
fn borrow_pointer() {
    if let Some(now) = pointer_position() {
        let mut borrowed = BORROWED.lock();
        *borrowed = Some(Borrowed::again(*borrowed, now));
    }
}

/// Put the pointer back where the person had it, a moment from now. Not when they have moved
/// it, and not when the server has used it again in the meantime.
#[cfg(windows)]
fn give_back_pointer() {
    let turn = {
        let mut borrowed = BORROWED.lock();
        let (Some(b), Some(now)) = (borrowed.as_mut(), pointer_position()) else {
            return;
        };
        b.left = now;
        b.turn
    };
    let put_back = move || {
        thread::sleep(GIVE_BACK_AFTER);
        let home = {
            let mut borrowed = BORROWED.lock();
            match *borrowed {
                Some(b) if b.turn == turn => {
                    *borrowed = None;
                    (pointer_position() == Some(b.left)).then_some(b.home)
                }
                _ => None,
            }
        };
        if let Some((x, y)) = home {
            crate::guards::pointer_placed(x, y);
            // SAFETY: plain call.
            unsafe {
                let _ = SetCursorPos(x, y);
            }
        }
    };
    // Without a thread the pointer stays where it is, which harms nothing.
    let _ = thread::Builder::new()
        .name("deskuse-pointer".into())
        .spawn(put_back);
}

/// How a click is made.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClickStyle<'a> {
    pub button: PointerButton,
    /// 2 for a double click, 3 for a triple click.
    pub clicks: u32,
    /// Names of the keys that are down meanwhile: ctrl, shift, alt, win.
    pub modifiers: &'a [String],
    /// Keep the button down this long.
    pub hold: Duration,
    /// Put the pointer back where the person had it, a moment later.
    pub give_back: bool,
}

/// Click at physical desktop coordinates. The press and the release carry the position
/// themselves, so whatever moves the pointer in between, a hand on the mouse or a remote desktop
/// client that repeats an old position, cannot redirect them. In the rare case that it does,
/// they are sent again (`send_there`).
#[cfg(windows)]
pub fn send_mouse_click(
    runtime: &Arc<RuntimeState>,
    x: i32,
    y: i32,
    style: ClickStyle<'_>,
) -> WinUseResult<()> {
    runtime.ensure_may_go_on()?;
    ensure_input_arrives()?;
    let keys = modifier_keys(style.modifiers)?;
    if style.give_back {
        borrow_pointer();
    } else {
        *BORROWED.lock() = None;
    }
    let at = Some((x, y));
    let clicks = style.clicks.clamp(1, 3);
    if style.hold.is_zero() {
        let mut click: Vec<INPUT> = keys.iter().map(|&key| vk_input(key, false)).collect();
        click.push(mouse_input(button_flag(style.button, false), at, 0));
        click.push(mouse_input(button_flag(style.button, true), at, 0));
        click.extend(keys.iter().rev().map(|&key| vk_input(key, true)));
        for n in 0..clicks {
            if n > 0 {
                thread::sleep(Duration::from_millis(25));
                runtime.ensure_may_go_on()?;
            }
            if !send_there(runtime, Held::Button(style.button), (x, y), &click)? {
                return Err(pulled_away());
            }
        }
    } else {
        let generation = runtime.stop_generation();
        let button = Held::Button(style.button);
        with_keys_held(runtime, &keys, || {
            hold(runtime, button, at)?;
            let held = keep_holding(runtime, generation, style.hold);
            let released = let_go(runtime, button, at);
            held.and(released)
        })?;
    }
    note_click((x, y));
    if style.give_back {
        give_back_pointer();
    }
    Ok(())
}

/// Move the pointer and leave it there, for what appears when the mouse rests on something.
#[cfg(windows)]
pub fn send_mouse_move(runtime: &Arc<RuntimeState>, x: i32, y: i32) -> WinUseResult<()> {
    runtime.ensure_may_go_on()?;
    ensure_input_arrives()?;
    *BORROWED.lock() = None;
    // Programs notice a movement, not a position: come from next to it.
    let aside = if x > 0 { x - 1 } else { x + 1 };
    send(&[move_input((aside, y)), move_input((x, y))])
}

/// Send a left click straight to a control via PostMessage, without the pointer. False when the
/// control does not take it.
#[cfg(windows)]
pub fn post_background_click(
    runtime: &RuntimeState,
    hwnd_val: isize,
    (x, y): (i32, i32),
) -> WinUseResult<bool> {
    runtime.ensure_may_go_on()?;
    let hwnd = HWND(hwnd_val as *mut std::ffi::c_void);
    let mut pt = POINT { x, y };
    // SAFETY: posts two messages; a window that is gone is an error.
    unsafe {
        if hwnd_val == 0 || !ScreenToClient(hwnd, &mut pt).as_bool() {
            return Ok(false);
        }
        let lparam = LPARAM((((pt.y as u32) & 0xFFFF) << 16 | ((pt.x as u32) & 0xFFFF)) as isize);
        let down = PostMessageW(hwnd, WM_LBUTTONDOWN, WPARAM(1), lparam).is_ok();
        let up = PostMessageW(hwnd, WM_LBUTTONUP, WPARAM(0), lparam).is_ok();
        Ok(down && up)
    }
}

/// Tell the program in front that a key has come up, one that was not down. Characters that are
/// typed are no keys for WPF, and it asks which buttons can be used only after a key.
#[cfg(windows)]
pub fn send_key_up(runtime: &Arc<RuntimeState>) -> WinUseResult<()> {
    runtime.ensure_may_go_on()?;
    send(&[vk_input(VK_SHIFT, true)])
}

/// The longest time between the two clicks of a double click, as the person has set it.
#[cfg(windows)]
pub fn double_click_time() -> Duration {
    // SAFETY: a plain call.
    Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }))
}

/// When and where DeskUse has clicked last.
#[cfg(windows)]
type Clicked = (Instant, (i32, i32));

#[cfg(windows)]
static LAST_CLICK: Mutex<Option<Clicked>> = Mutex::new(None);

#[cfg(windows)]
pub(crate) fn note_click(at: (i32, i32)) {
    *LAST_CLICK.lock() = Some((Instant::now(), at));
}

/// How long to wait until a click at this place is not taken for the second half of a double
/// click.
#[cfg(windows)]
pub fn rest_of_a_double_click(at: (i32, i32)) -> Duration {
    rest_of(*LAST_CLICK.lock(), at, Instant::now(), double_click_time())
}

#[cfg(windows)]
fn rest_of(last: Option<Clicked>, at: (i32, i32), now: Instant, within: Duration) -> Duration {
    /// For Windows and for browsers it is another click when it is further away.
    const NEAR: u32 = 4;
    /// Programs look at the time in which they get the click.
    const MORE: Duration = Duration::from_millis(30);
    let is_near = |(x, y): (i32, i32)| at.0.abs_diff(x).max(at.1.abs_diff(y)) <= NEAR;
    let last = last.filter(|&(_, place)| is_near(place));
    last.map_or(Duration::ZERO, |(when, _)| {
        (within + MORE).saturating_sub(now.saturating_duration_since(when))
    })
}

/// Type text as Unicode characters, independent of the keyboard layout and of input methods.
/// It goes out in batches; a person who touches the mouse or the keyboard stops it between
/// two of them.
#[cfg(windows)]
pub fn send_unicode_text(
    runtime: &Arc<RuntimeState>,
    text: &str,
    press_enter: bool,
) -> WinUseResult<()> {
    runtime.ensure_may_go_on()?;
    ensure_input_arrives()?;
    let generation = runtime.stop_generation();
    let unit = |unit: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wScan: unit,
                dwFlags: if up {
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_UNICODE
                },
                dwExtraInfo: INPUT_TAG as usize,
                ..Default::default()
            },
        },
    };

    let total = text.chars().count();
    let mut typed = 0usize;
    let mut batch: Vec<INPUT> = Vec::with_capacity(TEXT_BATCH + 4);
    let mut in_batch = 0usize;
    let mut batches = 0usize;
    let mut flush = |batch: &mut Vec<INPUT>, chars: &mut usize| -> WinUseResult<()> {
        if batches > 0 {
            still_in_control(runtime, generation).map_err(|err| match err {
                WinUseError::UserControlYielded { reason } => WinUseError::UserControlYielded {
                    reason: format!("{reason}; {typed} of {total} characters were typed"),
                },
                other => other,
            })?;
        }
        send(batch)?;
        batches += 1;
        typed += *chars;
        batch.clear();
        *chars = 0;
        Ok(())
    };
    for ch in text.chars() {
        match ch {
            '\n' => {
                batch.push(vk_input(VK_RETURN, false));
                batch.push(vk_input(VK_RETURN, true));
            }
            '\r' => {}
            _ => {
                for code in ch.encode_utf16(&mut [0; 2]) {
                    batch.push(unit(*code, false));
                    batch.push(unit(*code, true));
                }
            }
        }
        in_batch += 1;
        if batch.len() >= TEXT_BATCH {
            flush(&mut batch, &mut in_batch)?;
        }
    }
    if press_enter {
        batch.push(vk_input(VK_RETURN, false));
        batch.push(vk_input(VK_RETURN, true));
    }
    if !batch.is_empty() {
        flush(&mut batch, &mut in_batch)?;
    }
    Ok(())
}

/// Press keys at the same time (e.g. `["ctrl", "a"]` or `["alt", "tab"]`), `repeat` times in a
/// row, or keep them down for `hold`.
#[cfg(windows)]
pub fn send_hotkey(
    runtime: &Arc<RuntimeState>,
    keys: &[String],
    repeat: u32,
    hold: Duration,
) -> WinUseResult<()> {
    runtime.ensure_may_go_on()?;
    ensure_input_arrives()?;
    let mut vks: Vec<VIRTUAL_KEY> = Vec::with_capacity(keys.len());
    for (n, key) in keys.iter().enumerate() {
        let vk = parse_virtual_key(key).ok_or_else(|| {
            // The key itself is not repeated. An error stays in the log, and a password can be
            // typed one key at a time.
            WinUseError::InvalidParams(format!(
                "key {} of {} is not one that can be pressed; use 'type' for text and signs such as '@'",
                n + 1,
                keys.len()
            ))
        })?;
        vks.push(vk);
    }
    if vks.is_empty() {
        return Err(WinUseError::InvalidParams("empty keys sequence".into()));
    }
    let generation = runtime.stop_generation();
    if !hold.is_zero() {
        return with_keys_held(runtime, &vks, || keep_holding(runtime, generation, hold));
    }
    let downs = vks.iter().map(|&vk| vk_input(vk, false));
    let ups = vks.iter().rev().map(|&vk| vk_input(vk, true));
    let chord: Vec<INPUT> = downs.chain(ups).collect();
    for n in 0..repeat.max(1) {
        if n > 0 {
            thread::sleep(Duration::from_millis(12));
            still_in_control(runtime, generation)?;
        }
        send(&chord)?;
    }
    Ok(())
}

/// The window that this server has last brought to the front, and when, for the next turn of the
/// wheel.
#[cfg(windows)]
static CAME_UP: Mutex<Option<(isize, Instant)>> = Mutex::new(None);

/// Call when another window is in front now.
#[cfg(windows)]
pub(crate) fn note_window_came_up(hwnd: isize) {
    *CAME_UP.lock() = Some((hwnd, Instant::now()));
}

/// A window that has just come to the front does not get the wheel yet. Windows gives it to the one
/// that is there in the last picture of the screen, and the program has to notice that it is in
/// front. On a busy PC both can take a while, and what turns before that is lost.
#[cfg(windows)]
fn wait_until_it_gets_the_wheel() {
    const LONGEST: Duration = Duration::from_millis(600);
    let Some((hwnd, came_up)) = CAME_UP.lock().take() else {
        return;
    };
    if came_up.elapsed() > LONGEST {
        return;
    }
    while came_up.elapsed() < LONGEST && !has_noticed_the_front(hwnd) {
        thread::sleep(Duration::from_millis(5));
    }
    // The first of these can be under way already.
    for _ in 0..2 {
        // SAFETY: waits for the next picture of the screen. Without one it is an error.
        if unsafe { DwmFlush() }.is_err() {
            thread::sleep(Duration::from_millis(16));
        }
    }
}

/// Scroll mouse wheel at `(x, y)` (or current cursor if omitted).
#[cfg(windows)]
pub fn send_mouse_scroll(
    runtime: &Arc<RuntimeState>,
    x: Option<i32>,
    y: Option<i32>,
    direction: &str,
    amount: i32,
    modifiers: &[String],
    restore_cursor: bool,
) -> WinUseResult<()> {
    wait_until_it_gets_the_wheel();
    runtime.ensure_may_go_on()?;
    ensure_input_arrives()?;
    let keys = modifier_keys(modifiers)?;
    let at = x.zip(y);
    let restore = restore_cursor && at.is_some();
    if restore {
        borrow_pointer();
    }
    let (flag, notch) = match direction {
        "up" => (MOUSEEVENTF_WHEEL, 120),
        "right" => (MOUSEEVENTF_HWHEEL, 120),
        "left" => (MOUSEEVENTF_HWHEEL, -120),
        _ => (MOUSEEVENTF_WHEEL, -120),
    };
    // One event per notch, as a wheel sends them: some programs look only at the direction.
    let turn = |notches: usize| -> Vec<INPUT> {
        let mut inputs = Vec::with_capacity(notches + keys.len() * 2);
        inputs.extend(keys.iter().map(|&key| vk_input(key, false)));
        inputs.extend(std::iter::repeat_n(mouse_input(flag, at, notch), notches));
        inputs.extend(keys.iter().rev().map(|&key| vk_input(key, true)));
        inputs
    };
    let mut notches = amount.clamp(1, 20) as usize;
    if let Some(place) = at {
        // As with a click: what comes somewhere else is sent again.
        for n in 0..=TRIES {
            if n > 0 {
                thread::sleep(TRY_AGAIN_AFTER);
                runtime.ensure_may_go_on()?;
            }
            notches = aimed_at(place, || send(&turn(notches)))?.notches;
            if notches == 0 {
                break;
            }
        }
        if notches > 0 {
            return Err(pulled_away());
        }
    } else {
        send(&turn(notches))?;
    }
    if restore {
        give_back_pointer();
    }
    Ok(())
}

/// The point after `part` (0..=1) of the way along `path`, at an even speed.
fn along(path: &[(i32, i32)], part: f64) -> (i32, i32) {
    let length = |w: &[(i32, i32)]| f64::from(w[1].0 - w[0].0).hypot(f64::from(w[1].1 - w[0].1));
    let Some(&end) = path.last() else {
        return (0, 0);
    };
    if part >= 1.0 {
        return end;
    }
    let mut left = path.windows(2).map(length).sum::<f64>() * part.max(0.0);
    for leg in path.windows(2) {
        let len = length(leg);
        if len > 0.0 && left <= len {
            let t = left / len;
            let between = |a: i32, b: i32| a + (f64::from(b - a) * t).round() as i32;
            return (between(leg[0].0, leg[1].0), between(leg[0].1, leg[1].1));
        }
        left -= len;
    }
    end
}

/// Drag with the mouse button held along `path`, in `duration_ms`.
///
/// Between two steps a person can take over: the hook lets go of the button at once, and the
/// drag ends with `USER_CONTROL`.
#[cfg(windows)]
pub fn send_mouse_drag(
    runtime: &Arc<RuntimeState>,
    path: &[(i32, i32)],
    button: PointerButton,
    duration_ms: u64,
    modifiers: &[String],
) -> WinUseResult<()> {
    let (Some(&start), true) = (path.first(), path.len() >= 2) else {
        return Err(WinUseError::InvalidParams(
            "a drag needs a start and an end".into(),
        ));
    };
    runtime.ensure_may_go_on()?;
    ensure_input_arrives()?;
    let keys = modifier_keys(modifiers)?;
    let generation = runtime.stop_generation();
    let held = Held::Button(button);
    // The pointer stays at the end of a drag.
    *BORROWED.lock() = None;

    let glide = || -> WinUseResult<()> {
        let length = clamp_drag_duration_ms(Some(duration_ms));
        let steps = length.div_ceil(DRAG_STEP_MS).max(4);
        let began = Instant::now();
        let wait_until = |due: Duration| {
            if let Some(rest) = due.checked_sub(began.elapsed()) {
                thread::sleep(rest);
            }
        };
        let whole = Duration::from_millis(length);
        for step in 1..=steps {
            still_in_control(runtime, generation)?;
            let part = step as f64 / steps as f64;
            send(&[move_input(along(path, part))])?;
            wait_until(whole.mul_f64(part));
        }
        wait_until(whole + DROP_REST);
        still_in_control(runtime, generation)
    };
    with_keys_held(runtime, &keys, || {
        hold(runtime, held, Some(start))?;
        let result = glide();
        let drop_at = path.last().copied().filter(|_| result.is_ok());
        let released = let_go(runtime, held, drop_at);
        result.and(released)
    })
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

/// One key event. It carries the scan code of the key as a keyboard would: remote desktop
/// clients, virtual machines and games read that and not the virtual key.
#[cfg(windows)]
pub(crate) fn vk_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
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
            | VK_RCONTROL
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
            | VK_APPS
            | VK_SNAPSHOT
            | VK_DIVIDE
            | VK_NUMLOCK
    ) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    // SAFETY: looks up a table of the keyboard layout.
    let scan = unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan as u16,
                dwFlags: flags,
                dwExtraInfo: INPUT_TAG as usize,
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

    #[cfg(windows)]
    /// A row that was clicked twice, one by one, was opened, and a second click into a text
    /// selected a word that the next text replaced.
    #[test]
    fn two_clicks_that_were_asked_for_one_by_one_are_no_double_click() {
        const WITHIN: Duration = Duration::from_millis(500);
        let ms = Duration::from_millis;
        let began = Instant::now();
        let rest = |at, after| rest_of(Some((began, (100, 100))), at, began + ms(after), WITHIN);
        assert_eq!(rest((100, 100), 0), ms(530));
        assert_eq!(rest((104, 96), 200), ms(330));
        assert_eq!(rest((100, 100), 600), Duration::ZERO);
        assert_eq!(rest((105, 100), 0), Duration::ZERO);
        assert_eq!(rest_of(None, (100, 100), began, WITHIN), Duration::ZERO);
    }

    #[test]
    fn a_click_presses_what_it_should_also_for_the_left_hand() {
        use PointerButton::{Left, Middle, Right};
        for (button, usual, swapped) in [
            (Left, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_RIGHTDOWN),
            (Right, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_LEFTDOWN),
            (Middle, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEDOWN),
        ] {
            assert_eq!(flag_of(button, false, false), usual);
            assert_eq!(flag_of(button, false, true), swapped);
        }
        assert_eq!(flag_of(Left, true, true), MOUSEEVENTF_RIGHTUP);
    }

    /// While a UAC prompt is on the screen, Windows takes no input. A button that was down then
    /// stayed down for good, because the list had already forgotten it.
    #[test]
    fn what_could_not_be_released_is_not_forgotten() {
        let button = Held::Button(PointerButton::Left);
        let all = Mutex::new(vec![button]);
        assert!(!let_go_of_all(&all, |_| false));
        assert_eq!(*all.lock(), [button]);
        assert!(let_go_of_all(&all, |held| held == [button]));
        assert!(all.lock().is_empty());
        assert!(let_go_of_all(&all, |_| unreachable!("nothing is held")));
    }

    /// 2.1.1 lost a pixel near the left and the top edge of the desktop: Windows cuts the
    /// fraction off when it turns the absolute position back into a pixel.
    #[test]
    fn an_absolute_position_lands_on_its_own_pixel_on_every_desktop_size() {
        let sizes = [
            800, 1080, 1366, 1440, 1920, 2160, 2560, 3440, 3840, 4480, 5120, 7680, 11_520, 15_360,
        ];
        for size in sizes {
            for origin in [0, -1920, -2560, 1080] {
                for at in origin..origin + size {
                    let sent = absolute_position(at, origin, size);
                    let pixel = i64::from(sent) * i64::from(size) / 65_536;
                    assert_eq!(pixel as i32 + origin, at, "{size} wide from {origin}");
                }
            }
        }
        // Outside: the nearest edge.
        assert_eq!(
            absolute_position(-50, 0, 1920),
            absolute_position(0, 0, 1920)
        );
        assert_eq!(
            absolute_position(9_999, 0, 1920),
            absolute_position(1919, 0, 1920)
        );
    }

    #[test]
    fn a_drag_goes_along_its_path_at_an_even_speed_and_ends_on_the_last_point() {
        let straight = [(100, 100), (200, 50)];
        assert_eq!(along(&straight, 0.0), (100, 100));
        assert_eq!(along(&straight, 0.5), (150, 75));
        assert_eq!(along(&straight, 1.0), (200, 50));
        // 100 pixels across, then 300 down: a quarter of the way is the corner.
        let bent = [(0, 0), (100, 0), (100, 300)];
        assert_eq!(along(&bent, 0.25), (100, 0));
        assert_eq!(along(&bent, 0.5), (100, 100));
        assert_eq!(along(&bent, 1.0), (100, 300));
        // A press that stays in one place.
        assert_eq!(along(&[(7, 8), (7, 8)], 0.5), (7, 8));
    }

    #[test]
    fn the_pointer_returns_to_where_the_person_had_it_after_several_clicks() {
        let first = Borrowed::again(None, (10, 10));
        assert_eq!((first.home, first.turn), ((10, 10), 1));
        // Clicked at (500, 500) and not given back yet: the next click must not take that
        // place for the person's.
        let left = Borrowed {
            left: (500, 500),
            ..first
        };
        let second = Borrowed::again(Some(left), (500, 500));
        assert_eq!((second.home, second.turn), ((10, 10), 2));
        // The person moved the mouse in between: their new place counts.
        let third = Borrowed::again(Some(left), (640, 480));
        assert_eq!(third.home, (640, 480));
    }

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
