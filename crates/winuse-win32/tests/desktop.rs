//! Tests that need the real desktop: they move the mouse and show windows, so they are
//! ignored by default. Run them on a desktop nobody is using:
//!
//! ```text
//! cargo test -p winuse-win32 --test desktop -- --ignored --test-threads=1 --nocapture
//! ```
//!
//! With `DESKUSE_TEST_SHOTS=<folder>` they save what a screen recorder would see.
#![cfg(windows)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC,
    DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER,
    CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
use windows::Win32::UI::WindowsAndMessaging::*;
use winuse_common::{
    ControlGuardConfig, IsolationMode, LiveAction, LiveCue, PointerButton, Rect, RuntimeState,
};
use winuse_win32::overlay::{covered_rects, start_live_overlay, step_aside};
use winuse_win32::{
    capture_screen_or_window, focus_window, init_dpi_awareness, send_hotkey, send_mouse_click,
    send_mouse_drag, send_mouse_scroll, send_unicode_text, window_from_point, DesktopGuardHandle,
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
}
