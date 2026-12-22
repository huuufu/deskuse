//! Tests that need the real desktop: they move the mouse and show windows, so they are
//! ignored by default. Run them on a desktop nobody is using:
//!
//! ```text
//! cargo test -p winuse-win32 --test desktop -- --ignored --test-threads=1 --nocapture
//! ```
#![cfg(windows)]

use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, CreateSolidBrush};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use winuse_common::{ControlGuardConfig, IsolationMode, Rect, RuntimeState};
use winuse_win32::{
    focus_window, init_dpi_awareness, send_hotkey, send_mouse_click, send_mouse_drag,
    send_mouse_scroll, send_unicode_text, DesktopGuardHandle,
};

/// The desktop, for one test at a time, with the guards of a running server.
fn desktop() -> (MutexGuard<'static, ()>, &'static Arc<RuntimeState>) {
    static DESKTOP: Mutex<()> = Mutex::new(());
    static SERVER: OnceLock<(Arc<RuntimeState>, DesktopGuardHandle)> = OnceLock::new();
    let turn = DESKTOP.lock().unwrap_or_else(PoisonError::into_inner);
    init_dpi_awareness();
    let (runtime, _) = SERVER.get_or_init(|| {
        let runtime = RuntimeState::new(IsolationMode::Host);
        let config = ControlGuardConfig {
            enable_global_hotkey: false,
            enable_amber_border: false,
            ..ControlGuardConfig::default()
        };
        let guards = DesktopGuardHandle::start(Arc::clone(&runtime), config);
        pause(100);
        (runtime, guards)
    });
    (turn, runtime)
}

/// What the test window was told, in the order in which it was told.
#[derive(Debug, Clone, PartialEq)]
enum Got {
    Down(u32, i32, i32),
    Up(u32, i32, i32),
    Move(i32, i32),
    Wheel(i32),
    Char(u16),
    /// Virtual key and scan code.
    Key(u16, u32),
}

static GOT: Mutex<Vec<Got>> = Mutex::new(Vec::new());

const BLUE: [u8; 3] = [0x10, 0x50, 0xB0];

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
        WM_MOUSEWHEEL => Got::Wheel(i32::from((wparam.0 >> 16) as i16)),
        WM_CHAR => Got::Char(wparam.0 as u16),
        WM_KEYDOWN => Got::Key(wparam.0 as u16, (lparam.0 as u32 >> 16) & 0xff),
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

    let mut points = vec![
        (PLACE.left, PLACE.top),
        (PLACE.right - 1, PLACE.bottom - 1),
        (PLACE.left + 1, PLACE.bottom - 1),
    ];
    points.extend((0..40).map(|n| (PLACE.left + n * 17 + 3, PLACE.top + n * 11 + 1)));
    let started = Instant::now();
    for &(x, y) in &points {
        send_mouse_click(runtime, x, y, "left", 1, false).unwrap();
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
    send_mouse_click(runtime, 500, 400, "right", 1, true).unwrap();
    send_mouse_click(runtime, 520, 420, "left", 2, true).unwrap();
    assert!(until(|| mouse() == (150, 150)), "{:?}", mouse());
    let got = window.take();
    assert!(got.contains(&Got::Down(WM_RBUTTONDOWN, 500, 400)));
    assert!(got.contains(&Got::Down(WM_LBUTTONDOWN, 520, 420)));

    // A drag with a corner.
    let path = [(400, 300), (700, 300), (700, 500)];
    let started = Instant::now();
    send_mouse_drag(runtime, &path, "left", 300).unwrap();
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

    send_mouse_scroll(runtime, Some(600), Some(400), "down", 3, false).unwrap();
    pause(60);
    let mut wheel = window.take();
    wheel.retain(|g| matches!(g, Got::Wheel(_)));
    assert_eq!(wheel, vec![Got::Wheel(-120); 3]);
}

#[test]
#[ignore = "types into a window of its own on the real desktop"]
fn text_and_keys_arrive_complete_and_with_scan_codes() {
    let (_turn, runtime) = desktop();
    let _home = Home(mouse());
    let window = Window::open();
    send_mouse_click(runtime, 600, 400, "left", 1, false).unwrap();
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
    pause(250);
    let units: Vec<u16> = window
        .take()
        .into_iter()
        .filter_map(|g| match g {
            Got::Char(c) => Some(c),
            _ => None,
        })
        .collect();
    assert_eq!(String::from_utf16_lossy(&units), text);

    send_hotkey(runtime, &["shift".into(), "right".into()]).unwrap();
    pause(60);
    let mut keys = window.take();
    keys.retain(|g| matches!(g, Got::Key(..)));
    assert_eq!(keys, [Got::Key(0x10, 0x2a), Got::Key(0x27, 0x4d)]);
}
