//! Tests that need the real desktop: they move the mouse and show windows, so they are
//! ignored by default. Run them on a desktop nobody is using:
//!
//! ```text
//! cargo test -p winuse-win32 --test desktop -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! With `DESKUSE_TEST_SHOTS=<folder>` they save what a screen recorder would see.
#![cfg(windows)]

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, FillRect, GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE,
    KEYBDINPUT, KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK,
    MOUSEINPUT, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use winuse_common::{
    ControlGuardConfig, ControlSessionGuard, IsolationMode, LiveAction, LiveCue, PointerButton,
    Rect, RuntimeState,
};
use winuse_win32::overlay::{covered_rects, start_live_overlay, step_aside};
use winuse_win32::{
    capture_screen_or_window, focus_window, get_foreground_window_info, get_window_info,
    init_dpi_awareness, post_keys, send_hotkey, send_mouse_click, send_mouse_drag, send_mouse_move,
    send_mouse_scroll, send_unicode_text, wait_for_change, wait_until_settled, watch_from_now,
    window_from_point, with_the_front, ClickStyle, DesktopGuardHandle, Patience, Settled,
};

/// The desktop, for one test at a time, with the guards of a running server.
fn desktop() -> (MutexGuard<'static, ()>, &'static Arc<RuntimeState>) {
    static DESKTOP: Mutex<()> = Mutex::new(());
    static SERVER: OnceLock<(Arc<RuntimeState>, DesktopGuardHandle)> = OnceLock::new();
    let turn = DESKTOP.lock().unwrap_or_else(PoisonError::into_inner);
    init_dpi_awareness();
    let (runtime, _) = SERVER.get_or_init(|| {
        let runtime = RuntimeState::new(IsolationMode::Host);
        let mut config = ControlGuardConfig {
            enable_global_hotkey: false,
            enable_amber_border: false,
            ..ControlGuardConfig::default()
        };
        config.overlay.pointer = false;
        config.overlay.status = false;
        let guards = DesktopGuardHandle::start(Arc::clone(&runtime), config);
        pause(100);
        (runtime, guards)
    });
    // Whatever interrupted the test before.
    runtime.clear_user_yield();
    (turn, runtime)
}

/// One left click that leaves the pointer where it is.
const ONCE: ClickStyle<'static> = ClickStyle {
    button: PointerButton::Left,
    clicks: 1,
    modifiers: &[],
    hold: Duration::ZERO,
    give_back: false,
};

/// What the test window was told, in the order in which it was told.
#[derive(Debug, Clone, PartialEq)]
enum Got {
    /// A mouse button or a key with the keys that were down (`MK_CONTROL`, `MK_SHIFT`).
    With(usize),
    Down(u32, i32, i32),
    Up(u32, i32, i32),
    Move(i32, i32),
    /// How far, and where.
    Wheel(i32, i32, i32),
    Char(u16),
    /// Virtual key and scan code.
    Key(u16, u32),
}

static GOT: Mutex<Vec<Got>> = Mutex::new(Vec::new());

const BLUE: [u8; 3] = [0x10, 0x50, 0xB0];
/// Keys that a mouse message says are down.
const MK_SHIFT: usize = 0x0004;
const MK_CONTROL: usize = 0x0008;
/// Asks the window to fill a place inside of it: the colour in `wparam`, and in `lparam`
/// left, top, width and height with 16 bits each.
const PAINT: u32 = WM_APP + 1;

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let screen = || {
        let mut p = POINT {
            x: i32::from(lparam.0 as i16),
            y: i32::from((lparam.0 >> 16) as i16),
        };
        let _ = ClientToScreen(hwnd, &mut p);
        (p.x, p.y)
    };
    let got = match msg {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            let (x, y) = screen();
            let keys = wparam.0 & (MK_CONTROL | MK_SHIFT);
            if keys != 0 {
                GOT.lock().unwrap().push(Got::With(keys));
            }
            Got::Down(msg, x, y)
        }
        WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
            let (x, y) = screen();
            Got::Up(msg, x, y)
        }
        WM_MOUSEMOVE => {
            let (x, y) = screen();
            Got::Move(x, y)
        }
        // Here the position is already one of the screen.
        WM_MOUSEWHEEL => Got::Wheel(
            i32::from((wparam.0 >> 16) as i16),
            i32::from(lparam.0 as i16),
            i32::from((lparam.0 >> 16) as i16),
        ),
        WM_CHAR => Got::Char(wparam.0 as u16),
        WM_KEYDOWN => {
            let is_shift = wparam.0 == usize::from(VK_SHIFT.0);
            if !is_shift && GetKeyState(i32::from(VK_SHIFT.0)) < 0 {
                GOT.lock().unwrap().push(Got::With(MK_SHIFT));
            }
            Got::Key(wparam.0 as u16, (lparam.0 as u32 >> 16) & 0xff)
        }
        PAINT => {
            let screen = GetDC(hwnd);
            let brush = CreateSolidBrush(COLORREF(wparam.0 as u32));
            let part = |n: u32| (lparam.0 >> (n * 16)) as u16 as i32;
            let place = RECT {
                left: part(0),
                top: part(1),
                right: part(0) + part(2),
                bottom: part(1) + part(3),
            };
            FillRect(screen, &place, brush);
            let _ = DeleteObject(brush);
            ReleaseDC(hwnd, screen);
            return LRESULT(0);
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
    };
    GOT.lock().unwrap().push(got);
    LRESULT(0)
}

/// A plain blue window on top of everything, with a thread of its own like every program.
struct Window {
    hwnd: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}

const PLACE: Rect = Rect {
    left: 300,
    top: 200,
    right: 1000,
    bottom: 650,
};

impl Window {
    fn open() -> Self {
        let (tell, made) = mpsc::channel();
        let thread = std::thread::spawn(move || unsafe {
            let module = GetModuleHandleW(None).unwrap();
            let class = w!("DeskUseDesktopTest");
            let [r, g, b] = BLUE.map(u32::from);
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: module.into(),
                lpszClassName: class,
                hbrBackground: CreateSolidBrush(COLORREF(b << 16 | g << 8 | r)),
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class,
                w!("Desktop test"),
                WS_POPUP,
                PLACE.left,
                PLACE.top,
                PLACE.width(),
                PLACE.height(),
                HWND::default(),
                None,
                module,
                None,
            )
            .unwrap();
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            tell.send(hwnd.0 as isize).unwrap();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
        let window = Self {
            hwnd: made.recv().unwrap(),
            thread: Some(thread),
        };
        pause(150);
        window.take();
        window
    }

    /// Fill a place, given relative to the window, with a colour.
    fn paint(&self, [x, y, w, h]: [u16; 4], colour: u32) {
        let place = u64::from(x) | u64::from(y) << 16 | u64::from(w) << 32 | u64::from(h) << 48;
        unsafe {
            PostMessageW(
                HWND(self.hwnd as _),
                PAINT,
                WPARAM(colour as usize),
                LPARAM(place as isize),
            )
            .unwrap();
        }
    }

    fn take(&self) -> Vec<Got> {
        std::mem::take(&mut *GOT.lock().unwrap())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(HWND(self.hwnd as _), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// The AI controls the desktop as long as this lives. The guards listen only then, and leave out
/// old positions of the pointer that a Remote Desktop client repeats.
fn control(runtime: &Arc<RuntimeState>) -> ControlSessionGuard {
    let session = runtime.enter_control_session().unwrap();
    assert!(until(|| runtime.guards_are_awake()), "the guards listen");
    session
}

/// Wait until `ready` or two seconds have passed.
fn until(mut ready: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        if ready() {
            return true;
        }
        pause(5);
    }
    false
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1_000.0
}

fn mouse() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p).unwrap() };
    (p.x, p.y)
}

/// Puts the mouse back where it was.
struct Home((i32, i32));

impl Drop for Home {
    fn drop(&mut self) {
        unsafe {
            let _ = SetCursorPos(self.0 .0, self.0 .1);
        }
    }
}

#[test]
#[ignore = "moves the mouse of the real desktop"]
fn clicks_drags_and_the_wheel_arrive_on_the_exact_pixel() {
    let (_turn, runtime) = desktop();
    let _home = Home(mouse());
    let window = Window::open();
    let _session = control(runtime);

    let mut points = vec![
        (PLACE.left, PLACE.top),
        (PLACE.right - 1, PLACE.bottom - 1),
        (PLACE.left + 1, PLACE.bottom - 1),
    ];
    points.extend((0..40).map(|n| (PLACE.left + n * 17 + 3, PLACE.top + n * 11 + 1)));
    let started = Instant::now();
    for &(x, y) in &points {
        send_mouse_click(runtime, x, y, ONCE).unwrap();
    }
    println!("one click: {:.2} ms", ms(started) / points.len() as f64);
    pause(80);
    let got = window.take();
    let place_of = |wanted: u32| -> Vec<(i32, i32)> {
        got.iter()
            .filter_map(|g| match g {
                Got::Down(m, x, y) | Got::Up(m, x, y) if *m == wanted => Some((*x, *y)),
                _ => None,
            })
            .collect()
    };
    assert_eq!(place_of(WM_LBUTTONDOWN), points, "every click on its pixel");
    assert_eq!(place_of(WM_LBUTTONUP), points);

    // The pointer goes back to the person a moment after the last click.
    unsafe { SetCursorPos(150, 150).unwrap() };
    let right = ClickStyle {
        button: PointerButton::Right,
        give_back: true,
        ..ONCE
    };
    let double = ClickStyle {
        clicks: 2,
        give_back: true,
        ..ONCE
    };
    send_mouse_click(runtime, 500, 400, right).unwrap();
    send_mouse_click(runtime, 520, 420, double).unwrap();
    assert!(until(|| mouse() == (150, 150)), "{:?}", mouse());
    let got = window.take();
    assert!(got.contains(&Got::Down(WM_RBUTTONDOWN, 500, 400)));
    assert!(got.contains(&Got::Down(WM_LBUTTONDOWN, 520, 420)));

    // A drag with a corner.
    let path = [(400, 300), (700, 300), (700, 500)];
    let started = Instant::now();
    send_mouse_drag(runtime, &path, PointerButton::Left, 300, &[]).unwrap();
    let took = ms(started);
    assert!((300.0..520.0).contains(&took), "{took:.0} ms");
    pause(60);
    let got = window.take();
    let find = |wanted: Got| got.iter().position(|g| *g == wanted);
    let down = find(Got::Down(WM_LBUTTONDOWN, 400, 300)).expect("pressed at the start");
    let up = find(Got::Up(WM_LBUTTONUP, 700, 500)).expect("released at the end");
    let moves: Vec<_> = got[down..up]
        .iter()
        .filter_map(|g| match g {
            Got::Move(x, y) => Some((*x, *y)),
            _ => None,
        })
        .collect();
    println!("a drag of 300 ms: {took:.0} ms, {} positions", moves.len());
    assert!(moves.len() >= 12, "{} steps", moves.len());
    assert!(
        moves.iter().all(|&(x, y)| y == 300 || x == 700),
        "on the path: {moves:?}"
    );

    send_mouse_scroll(runtime, Some(600), Some(400), "down", 3, &[], false).unwrap();
    pause(60);
    let mut wheel = window.take();
    wheel.retain(|g| matches!(g, Got::Wheel(..)));
    assert_eq!(wheel, vec![Got::Wheel(-120, 600, 400); 3]);
}

/// The client of a remote desktop session, or another program, moves the pointer again and
/// again while the AI clicks, drags and scrolls.
#[test]
#[ignore = "moves the mouse of the real desktop"]
fn everything_comes_to_its_place_while_something_pulls_at_the_pointer() {
    let (_turn, runtime) = desktop();
    let _home = Home(mouse());
    let window = Window::open();
    let _session = control(runtime);
    let corner = (PLACE.right - 1, PLACE.bottom - 1);
    let points: Vec<_> = (0..60)
        .map(|n| (PLACE.left + n * 9 + 5, PLACE.top + n * 6 + 3))
        .collect();
    let done = AtomicBool::new(false);
    std::thread::scope(|threads| {
        threads.spawn(|| {
            // One step back, so that there is always a movement.
            let to = |x: i32, y: i32| {
                let (wide, high) = unsafe {
                    (
                        GetSystemMetrics(SM_CXVIRTUALSCREEN),
                        GetSystemMetrics(SM_CYVIRTUALSCREEN),
                    )
                };
                let (left, top) = unsafe {
                    (
                        GetSystemMetrics(SM_XVIRTUALSCREEN),
                        GetSystemMetrics(SM_YVIRTUALSCREEN),
                    )
                };
                INPUT {
                    r#type: INPUT_MOUSE,
                    Anonymous: INPUT_0 {
                        mi: MOUSEINPUT {
                            dx: (x - left) * 65_536 / wide + 1,
                            dy: (y - top) * 65_536 / high + 1,
                            dwFlags: MOUSEEVENTF_MOVE
                                | MOUSEEVENTF_ABSOLUTE
                                | MOUSEEVENTF_VIRTUALDESK,
                            ..Default::default()
                        },
                    },
                }
            };
            let pull = [to(corner.0 - 1, corner.1), to(corner.0, corner.1)];
            while !done.load(Ordering::Acquire) {
                unsafe { SendInput(&pull, std::mem::size_of::<INPUT>() as i32) };
                pause(1);
            }
        });
        let all = || -> winuse_common::WinUseResult<()> {
            for &(x, y) in &points {
                send_mouse_click(runtime, x, y, ONCE)?;
                pause(4);
            }
            let path = [(400, 300), (700, 300)];
            send_mouse_drag(runtime, &path, PointerButton::Right, 200, &[])?;
            send_mouse_scroll(runtime, Some(600), Some(400), "up", 9, &[], false)
        };
        let went = all();
        done.store(true, Ordering::Release);
        went.unwrap();
    });
    pause(80);
    let got = window.take();
    let place_of = |wanted: u32| -> Vec<(i32, i32)> {
        got.iter()
            .filter_map(|g| match g {
                Got::Down(m, x, y) | Got::Up(m, x, y) if *m == wanted => Some((*x, *y)),
                _ => None,
            })
            .collect()
    };
    assert_eq!(place_of(WM_LBUTTONDOWN), points);
    assert_eq!(place_of(WM_LBUTTONUP), points);
    assert_eq!(place_of(WM_RBUTTONDOWN), [(400, 300)]);
    assert_eq!(place_of(WM_RBUTTONUP), [(700, 300)]);
    let mut wheel = got.clone();
    wheel.retain(|g| matches!(g, Got::Wheel(..)));
    assert_eq!(wheel, vec![Got::Wheel(120, 600, 400); 9]);
}

/// Windows refuses the front to everybody who asks for it while a program with more rights has
/// it, and in some sessions always. A window that is restored gets it all the same.
#[test]
#[ignore = "takes the front of the real desktop"]
fn the_front_can_be_had_without_asking_for_it() {
    let (_turn, _) = desktop();
    let front = || get_foreground_window_info().map(|w| (w.hwnd, w.pid));
    let before = front();
    let started = Instant::now();
    let ours = with_the_front(front).expect("the front");
    println!("the front: {:.1} ms", ms(started));
    assert_eq!(ours.map(|(_, pid)| pid), Some(std::process::id()));
    assert_ne!(ours, before);
    // The window that it took is gone, and the front is handed on.
    assert!(ours.and_then(|(hwnd, _)| get_window_info(hwnd)).is_none());
    let window = Window::open();
    assert!(with_the_front(|| focus_window(window.hwnd)) == Some(true));
    assert_eq!(front().map(|(hwnd, _)| hwnd), Some(window.hwnd));
}

#[test]
#[ignore = "types into a window of its own on the real desktop"]
fn text_and_keys_arrive_complete_and_with_scan_codes() {
    let (_turn, runtime) = desktop();
    let _home = Home(mouse());
    let window = Window::open();
    let _session = control(runtime);
    send_mouse_click(runtime, 600, 400, ONCE).unwrap();
    assert!(focus_window(window.hwnd), "needs the focus");
    pause(60);
    window.take();

    let text = format!(
        "{}\u{65e5}\u{672c}\u{8a9e} \u{d55c}\u{ae00} \u{4e2d}\u{6587} \u{1f642} \u{e9}",
        "The quick brown fox. ".repeat(20)
    );
    let started = Instant::now();
    send_unicode_text(runtime, &text, false).unwrap();
    println!("{} characters: {:.1} ms", text.chars().count(), ms(started));
    // On a busy PC the window comes to them later.
    let mut units: Vec<u16> = Vec::new();
    let _ = until(|| {
        units.extend(window.take().into_iter().filter_map(|g| match g {
            Got::Char(c) => Some(c),
            _ => None,
        }));
        units.len() >= text.encode_utf16().count()
    });
    // Nothing comes twice, either.
    pause(100);
    let more = window.take();
    assert!(!more.iter().any(|g| matches!(g, Got::Char(_))), "{more:?}");
    assert_eq!(String::from_utf16_lossy(&units), text);

    send_hotkey(
        runtime,
        &["shift".into(), "right".into()],
        1,
        Duration::ZERO,
    )
    .unwrap();
    pause(60);
    let mut keys = window.take();
    keys.retain(|g| matches!(g, Got::Key(..)));
    assert_eq!(keys, [Got::Key(0x10, 0x2a), Got::Key(0x27, 0x4d)]);
}

/// A program asks for the state of Shift when it gets to a key. A person who types a capital letter
/// in front made Shift+Delete of the Delete that was meant for a window behind.
#[test]
#[ignore = "holds a key on the real desktop"]
fn a_key_for_a_window_behind_comes_without_those_that_the_person_holds() {
    let (_turn, runtime) = desktop();
    let window = Window::open();
    let shift = |goes_up: bool| {
        let key = KEYBDINPUT {
            wVk: VK_SHIFT,
            dwFlags: if goes_up {
                KEYEVENTF_KEYUP
            } else {
                Default::default()
            },
            ..Default::default()
        };
        let event = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: key },
        };
        unsafe { SendInput(&[event], std::mem::size_of::<INPUT>() as i32) };
    };
    shift(false);
    let person = std::thread::spawn(move || {
        // Windows repeats a key that is held.
        for _ in 0..5 {
            pause(30);
            shift(false);
        }
        shift(true);
    });
    let sent = post_keys(runtime, window.hwnd, &["delete".into()], 1);
    person.join().unwrap();
    assert!(sent.unwrap());
    pause(60);
    assert_eq!(window.take(), [Got::Key(0x2e, 0x53)]);
}

#[test]
#[ignore = "uses the mouse and the keyboard of the real desktop"]
fn keys_and_buttons_can_be_held_and_always_come_up_again() {
    let (_turn, runtime) = desktop();
    let _home = Home(mouse());
    let window = Window::open();
    let _session = control(runtime);
    send_mouse_click(runtime, 600, 400, ONCE).unwrap();
    assert!(focus_window(window.hwnd), "needs the focus");
    pause(60);
    window.take();
    let names = |keys: &[&str]| -> Vec<String> { keys.iter().map(|k| (*k).into()).collect() };
    let is_up = |key: i32| unsafe { GetAsyncKeyState(key) } >= 0;
    let all_up = || [0x11, 0x10, 0x12, 0x01, 0x41].into_iter().all(is_up);

    // Ctrl and Shift are down while the button is, and up afterwards.
    let both = names(&["ctrl", "shift"]);
    let with_keys = ClickStyle {
        modifiers: &both,
        ..ONCE
    };
    send_mouse_click(runtime, 610, 410, with_keys).unwrap();
    pause(60);
    let got = window.take();
    assert!(got.contains(&Got::With(MK_CONTROL | MK_SHIFT)), "{got:?}");
    assert!(got.contains(&Got::Down(WM_LBUTTONDOWN, 610, 410)));
    assert!(all_up());
    let odd = names(&["a"]);
    let refused = ClickStyle {
        modifiers: &odd,
        ..ONCE
    };
    let err = send_mouse_click(runtime, 610, 410, refused).unwrap_err();
    assert_eq!(err.code(), "INVALID_PARAMS");

    // A long press: the release comes after the time, at the same place.
    let long = ClickStyle {
        hold: Duration::from_millis(250),
        ..ONCE
    };
    let started = Instant::now();
    send_mouse_click(runtime, 620, 420, long).unwrap();
    assert!((245.0..400.0).contains(&ms(started)), "{}", ms(started));
    pause(60);
    let got = window.take();
    assert!(got.contains(&Got::Down(WM_LBUTTONDOWN, 620, 420)));
    assert!(got.contains(&Got::Up(WM_LBUTTONUP, 620, 420)));

    // A key pressed five times, and one that is held.
    send_hotkey(runtime, &names(&["down"]), 5, Duration::ZERO).unwrap();
    pause(60);
    let presses = window.take();
    let downs = presses
        .iter()
        .filter(|g| matches!(g, Got::Key(0x28, _)))
        .count();
    assert_eq!(downs, 5);
    send_hotkey(runtime, &names(&["a"]), 1, Duration::from_millis(120)).unwrap();
    assert!(all_up());

    // A stop in the middle of a long press lets go at once.
    let stopping = Arc::clone(runtime);
    let stop = std::thread::spawn(move || {
        pause(120);
        winuse_win32::release_held_input();
        stopping.trigger_emergency_stop("test");
    });
    let endless = ClickStyle {
        hold: Duration::from_secs(8),
        modifiers: &both,
        ..ONCE
    };
    let started = Instant::now();
    let err = send_mouse_click(runtime, 630, 430, endless).unwrap_err();
    stop.join().unwrap();
    runtime.reset_emergency_stop();
    assert_eq!(err.code(), "EMERGENCY_STOPPED");
    assert!(ms(started) < 400.0, "{}", ms(started));
    assert!(until(all_up));

    // Resting on something: the pointer is there and stays there.
    window.take();
    send_mouse_move(runtime, 700, 500).unwrap();
    pause(120);
    assert!(window.take().contains(&Got::Move(700, 500)));
}

/// A copy of `rect` of the screen as a screen recorder would get it, as BGRA.
fn recorded(rect: Rect) -> Vec<u8> {
    let (w, h) = (rect.width(), rect.height());
    let mut out = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let screen = GetDC(HWND::default());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bitmap);
        BitBlt(
            dc,
            0,
            0,
            w,
            h,
            screen,
            rect.left,
            rect.top,
            SRCCOPY | CAPTUREBLT,
        )
        .unwrap();
        SelectObject(dc, old);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            h as u32,
            Some(out.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        assert_eq!(lines, h);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(dc);
        ReleaseDC(HWND::default(), screen);
    }
    out
}

/// Pixels of the test window that do not have its colour, for a screen recorder.
fn foreign_to_a_recorder(rect: Rect) -> usize {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let shot = recorded(rect);
    let (pixels, _) = shot.as_chunks::<4>();
    let foreign = pixels.iter().filter(|p| [p[2], p[1], p[0]] != BLUE).count();
    if let Some(folder) = std::env::var_os("DESKUSE_TEST_SHOTS") {
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        if n < 40 {
            let rgb = pixels.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
            let path = std::path::Path::new(&folder).join(format!("recorded-{n:02}-{foreign}.png"));
            image::RgbImage::from_raw(rect.width() as u32, rect.height() as u32, rgb)
                .unwrap()
                .save(path)
                .unwrap();
        }
    }
    foreign
}

/// The same in a screenshot of DeskUse.
fn foreign_to_deskuse(rect: Rect) -> usize {
    let shot = capture_screen_or_window(None, -1).unwrap();
    let mut foreign = 0;
    for y in rect.top..rect.bottom {
        for x in rect.left..rect.right {
            let (px, py) = (x - shot.capture_rect.left, y - shot.capture_rect.top);
            let at = (py as usize * shot.width as usize + px as usize) * 4;
            let [b, g, r] = [shot.bgra[at], shot.bgra[at + 1], shot.bgra[at + 2]];
            if [r, g, b] != BLUE {
                foreign += 1;
            }
        }
    }
    foreign
}

#[test]
#[ignore = "shows the overlay on the real desktop"]
fn the_overlay_is_seen_by_the_person_and_by_nobody_else() {
    let (_turn, runtime) = desktop();
    let window = Window::open();
    assert_eq!(foreign_to_a_recorder(PLACE), 0, "the window is on top");
    let focus = unsafe { GetForegroundWindow() };
    let mut config = ControlGuardConfig::default();
    config.overlay.linger_sec = 1;
    config.overlay.motion = "full".into();
    start_live_overlay(runtime, &config);
    assert!(covered_rects().is_empty(), "nothing before the first cue");

    let target = Rect::new(560, 380, 700, 420);
    let (x, y) = target.center();
    let click = || {
        runtime.cue(LiveCue::Aim {
            action: LiveAction::Click,
            point: Some((x, y)),
            target: Some(target),
            name: Some("Save".into()),
            behind: false,
        });
        runtime.cue(LiveCue::Press {
            point: (x, y),
            button: PointerButton::Left,
            clicks: 1,
        });
    };
    let started = Instant::now();
    click();
    assert!(until(|| !covered_rects().is_empty()), "it is shown");
    println!("first picture after {:.0} ms", ms(started));
    let arrived = || {
        covered_rects()
            .iter()
            .any(|r| r.center() == (x, y) && r.width() > 100)
    };
    assert!(until(arrived), "no pointer in {:?}", covered_rects());
    println!("the pointer is on the target after {:.0} ms", ms(started));

    // The pointer covers the target, and yet everything goes to the window under it.
    assert_eq!(window_from_point(x, y).map(|w| w.hwnd), Some(window.hwnd));
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
        let element = uia.ElementFromPoint(POINT { x, y }).unwrap();
        let under = element.CurrentNativeWindowHandle().unwrap();
        assert_eq!(under.0 as isize, window.hwnd);
    }
    assert_eq!(unsafe { GetForegroundWindow() }, focus, "the focus stays");

    // Not one pixel of it in a screenshot, whoever takes it.
    assert_eq!(foreign_to_deskuse(PLACE), 0);
    assert_eq!(foreign_to_a_recorder(PLACE), 0);

    // It goes away by itself.
    runtime.cue(LiveCue::Done {
        action: LiveAction::Click,
        ok: true,
    });
    assert!(
        until(|| covered_rects().is_empty()),
        "{:?}",
        covered_rects()
    );

    // The counter test: shown to screen recorders on request, and the screenshots of DeskUse
    // are still clean because the overlay steps aside for them.
    config.overlay.show_in_recordings = true;
    start_live_overlay(runtime, &config);
    pause(50);
    click();
    assert!(until(arrived));
    assert!(
        until(|| foreign_to_a_recorder(PLACE) > 2_000),
        "a recorder sees it"
    );
    {
        let started = Instant::now();
        let _aside = step_aside();
        println!("stepping aside took {:.1} ms", ms(started));
        assert_eq!(foreign_to_a_recorder(PLACE), 0);
        assert_eq!(foreign_to_deskuse(PLACE), 0);
    }
    assert!(
        until(|| foreign_to_a_recorder(PLACE) > 2_000),
        "and it is back"
    );
    assert_eq!(foreign_to_deskuse(PLACE), 0);

    // Leave nothing behind for the next test.
    runtime.cue(LiveCue::Done {
        action: LiveAction::Click,
        ok: true,
    });
    config.overlay.show_in_recordings = false;
    start_live_overlay(runtime, &config);
    assert!(until(|| covered_rects().is_empty()));
}

/// Wait until the fast way to read the screen is open; the first captures use GDI.
fn warm_up() {
    assert!(until(watch_from_now), "the desktop cannot be duplicated");
}

/// What a settle wait in the test window reports. `after` runs right after the start.
fn settle(patience: Patience, after: impl FnOnce() + Send + 'static) -> Settled {
    assert!(watch_from_now());
    let acting = std::thread::spawn(after);
    let settled = wait_until_settled(PLACE, None, patience, || false, || true, || {}).unwrap();
    acting.join().unwrap();
    settled
}

#[test]
#[ignore = "reads the real screen"]
fn the_screen_is_read_fast_and_exactly() {
    let (_turn, _) = desktop();
    let window = Window::open();
    warm_up();
    window.paint([100, 100, 200, 50], 0x0000_80FF);
    pause(100);

    let mut times: Vec<f64> = (0..20)
        .map(|_| {
            let started = Instant::now();
            capture_screen_or_window(None, 0).unwrap();
            ms(started)
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!(
        "the main screen: {:.1} ms (median), {:.1} ms (longest)",
        times[10], times[19]
    );
    assert!(times[10] < 12.0, "{times:?}");

    // The same pixels as GDI sees, and the painted place in the painted colour.
    let shot = capture_screen_or_window(Some(window.hwnd), 0).unwrap();
    assert_eq!(shot.capture_rect, PLACE);
    assert_eq!(shot.bgra.len(), recorded(PLACE).len());
    let differ = shot
        .bgra
        .as_chunks::<4>()
        .0
        .iter()
        .zip(recorded(PLACE).as_chunks::<4>().0)
        .filter(|(a, b)| a[..3] != b[..3])
        .count();
    assert_eq!(differ, 0);
    let at = (120 * PLACE.width() as usize + 150) * 4;
    assert_eq!(
        shot.bgra[at..at + 3],
        [0x00, 0x80, 0xFF],
        "blue, green, red"
    );
}

#[test]
#[ignore = "watches the real screen"]
fn a_wait_ends_when_the_screen_is_at_rest_and_says_what_changed() {
    let (_turn, runtime) = desktop();
    let window = Window::open();
    warm_up();
    let hwnd = window.hwnd;
    let paint = move |place: [u16; 4], colour: u32| {
        let window = std::mem::ManuallyDrop::new(Window { hwnd, thread: None });
        window.paint(place, colour);
    };

    let nothing = settle(Patience::AfterClick, || {});
    println!("no change: {:?}", nothing);
    assert_eq!(nothing.changed, None);
    assert!(nothing.at_rest);
    assert!((130..230).contains(&nothing.waited.as_millis()));

    // Something slides open for about 130 ms.
    let slides = settle(Patience::AfterClick, move || {
        for n in 1..=8u16 {
            pause(16);
            paint([50, 40, 300, n * 40], 0x0020_C040);
        }
    });
    println!("a menu that slides open: {slides:?}");
    assert_eq!(slides.changed, Some(Rect::new(350, 240, 650, 560)));
    assert!(slides.at_rest);
    assert!((190..330).contains(&slides.waited.as_millis()));

    // Painted again in the same colour: nothing to see, nothing to wait for.
    let same = settle(Patience::AfterClick, move || {
        pause(30);
        paint([50, 40, 300, 320], 0x0020_C040);
    });
    assert_eq!(same.changed, None, "{same:?}");

    // A blinking caret.
    let caret = settle(Patience::AfterInput, move || {
        pause(40);
        paint([400, 100, 2, 20], 0x00FF_FFFF);
    });
    assert_eq!(caret.changed, None, "{caret:?}");

    // Our own overlay flies over the window and is no change of the screen.
    let mut config = ControlGuardConfig::default();
    config.overlay.linger_sec = 1;
    config.overlay.motion = "full".into();
    start_live_overlay(runtime, &config);
    let press = |live: &RuntimeState, point| {
        live.cue(LiveCue::Press {
            point,
            button: PointerButton::Left,
            clicks: 1,
        });
    };
    press(runtime, (900, 600));
    assert!(until(|| !covered_rects().is_empty()), "it is shown");
    let live = Arc::clone(runtime);
    let flown_over = settle(Patience::AfterClick, move || press(&live, (640, 420)));
    assert!(!covered_rects().is_empty(), "the overlay is there");
    assert_eq!(flown_over.changed, None, "{flown_over:?}");
    runtime.cue(LiveCue::Done {
        action: LiveAction::Click,
        ok: true,
    });

    // Something that never rests is recognised, and ignored the next time.
    let plays = |ms: u64| {
        move || {
            let end = Instant::now() + Duration::from_millis(ms);
            for n in 0u32.. {
                if Instant::now() > end {
                    break;
                }
                paint([400, 200, 250, 200], 0x0010_1010 * (n % 14));
                pause(25);
            }
        }
    };
    let video = settle(Patience::AfterClick, plays(700));
    println!("a video: {video:?}");
    assert!(!video.at_rest);
    assert!((400..640).contains(&video.waited.as_millis()));
    let next = settle(Patience::AfterClick, plays(400));
    println!("the next action: {next:?}");
    assert_eq!(next.changed, None);
    assert!((130..260).contains(&next.waited.as_millis()));
}

/// The picture for the answer is made while the wait runs down, and only counts when nothing has
/// changed after it was begun.
#[test]
#[ignore = "watches the real screen"]
fn a_wait_says_when_a_picture_can_be_made_and_whether_it_still_holds() {
    let (_turn, _) = desktop();
    let window = Window::open();
    warm_up();
    let hwnd = window.hwnd;
    // To paint in the colour that is there changes nothing.
    let mut colour = 0x0020_C040;
    let mut settle_and_look = |changes: bool, changes_again: bool| {
        colour += 0x40_0000;
        let paint = move |colour| {
            let window = std::mem::ManuallyDrop::new(Window { hwnd, thread: None });
            window.paint([50, 40, 300, 300], colour);
        };
        assert!(watch_from_now());
        let started = Instant::now();
        let acting = std::thread::spawn(move || {
            pause(20);
            if changes {
                paint(colour);
            }
        });
        let looks = Mutex::new(Vec::new());
        let look = || {
            // As a real one does, in the middle of the wait.
            let _ = capture_screen_or_window(None, 0).unwrap();
            let mut looks = looks.lock().unwrap();
            looks.push(ms(started));
            if changes_again && looks.len() == 1 {
                paint(colour + 0x40);
            }
        };
        let after = Patience::AfterClick;
        let settled = wait_until_settled(PLACE, None, after, || false, || true, look).unwrap();
        acting.join().unwrap();
        let looks = looks.into_inner().unwrap();
        println!("changes: {changes}, {changes_again}, looked at {looks:.0?} ms: {settled:?}");
        (looks, settled)
    };

    let (looks, settled) = settle_and_look(false, false);
    assert_eq!(looks.len(), 1);
    assert!(settled.as_it_was && settled.changed.is_none());

    // In a remote session one paint can come in two pictures of the screen.
    let (looks, settled) = settle_and_look(true, false);
    assert!((1..=2).contains(&looks.len()), "{looks:?}");
    assert!(settled.as_it_was && looks[0] < 120.0, "{settled:?}");

    // What comes after the first look makes a second one necessary.
    let (looks, settled) = settle_and_look(true, true);
    assert!((2..=3).contains(&looks.len()), "{looks:?}");
    assert!(settled.as_it_was, "{settled:?}");
}

/// A screenshot takes in what has changed, and whoever waits for a change still hears of it.
#[test]
#[ignore = "watches the real screen"]
fn a_screenshot_hides_no_change_from_a_wait() {
    let (_turn, _) = desktop();
    let window = Window::open();
    warm_up();
    assert!(watch_from_now());
    window.paint([50, 40, 300, 300], 0x0020_C040);
    pause(120);
    let _ = capture_screen_or_window(None, 0).unwrap();
    let started = Instant::now();
    let limit = Duration::from_millis(600);
    assert_eq!(wait_for_change(PLACE, None, limit, || true), Some(true));
    assert!(ms(started) < 200.0, "{:.0} ms", ms(started));
    // What was there before does not count.
    window.paint([50, 40, 300, 300], 0x00C0_4020);
    pause(120);
    let _ = capture_screen_or_window(None, 0).unwrap();
    assert!(watch_from_now());
    let limit = Duration::from_millis(150);
    assert_eq!(wait_for_change(PLACE, None, limit, || true), Some(false));
}
