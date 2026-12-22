//! The thread of the overlay: takes the cues in, asks the scene for frames and shows them.
//!
//! It is a thread of its own because the guard thread owns the low-level input hooks, where
//! every millisecond spent drawing would delay the mouse of the whole PC. It starts with the
//! first cue, sleeps whenever nothing moves, and gives its windows back when nothing has been
//! shown for a while.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};

use parking_lot::{Condvar, Mutex};
use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, POINT};
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Threading::{
    CreateEventW, CreateWaitableTimerExW, SetEvent, SetWaitableTimer,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, TIMER_ALL_ACCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetCursorPos, GetSystemMetrics, MsgWaitForMultipleObjectsEx, PeekMessageW,
    SystemParametersInfoW, TranslateMessage, MSG, MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT,
    SM_REMOTESESSION, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};
use winuse_common::{
    spawn_vital, ControlGuardConfig, EngineState, LiveCue, Rect, RuntimeState,
    OWN_INPUT_GUARD_WINDOW,
};

use super::pill::Button;
use super::scene::{Mode, Options, Pace, Scene};
use super::stage::{Extras, Screen, Stage};
use super::window::{register_classes, Windows};
use crate::dpi::{init_dpi_awareness, list_monitors};
use crate::input::{release_all_modifiers, release_held_input};

/// Cues that may wait. Only a thread that hangs lets them pile up.
const QUEUE: usize = 512;
/// Frame time while something breathes or counts down.
const SLOW_FRAME: Duration = Duration::from_millis(50);
/// Shortest time between two frames: enough for 144 Hz, and no faster than a remote desktop
/// connection transmits.
const FRAME_LOCAL: Duration = Duration::from_millis(7);
const FRAME_REMOTE: Duration = Duration::from_millis(33);
/// Frame time when nothing says how often the display shows a picture.
const FRAME_UNKNOWN: Duration = Duration::from_millis(16);
/// The display takes what is there when it begins with a picture. A frame that comes this much
/// later is sure to be in the next one, and never in the one before.
const AFTER_THE_DISPLAY: Duration = Duration::from_millis(1);
/// The monitors and the animation setting are read again after this long.
const REFRESH_MS: f64 = 2_000.0;
/// Windows and bitmaps are given back after this long without anything to show.
const RELEASE_MS: f64 = 20_000.0;
/// A screenshot waits at most this long for the overlay to step aside.
const HOLD_BACK_TIMEOUT: Duration = Duration::from_millis(120);

/// An event handle; the handle itself is just a number that any thread may signal.
struct Wake(HANDLE);
// SAFETY: event handles may be used from every thread.
unsafe impl Send for Wake {}
// SAFETY: as above; SetEvent and waiting are thread-safe.
unsafe impl Sync for Wake {}

impl Wake {
    fn signal(&self) {
        // SAFETY: the handle lives as long as the program.
        unsafe {
            let _ = SetEvent(self.0);
        }
    }
}

struct Shared {
    runtime: Weak<RuntimeState>,
    config: Mutex<ControlGuardConfig>,
    config_changed: AtomicBool,
    queue: Mutex<VecDeque<LiveCue>>,
    wake: Wake,
    running: AtomicBool,
    /// Screenshots that are being taken and must not show the overlay.
    captures: AtomicU32,
    /// True once the windows are hidden for them.
    aside: Mutex<bool>,
    stepped_aside: Condvar,
    /// A part of the overlay is on the screen that a screenshot would show.
    in_captures: AtomicBool,
    covered: Mutex<Vec<Rect>>,
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

/// Show the AI's work on this desktop from now on. One overlay per process; a second call
/// changes the settings of the first.
pub fn start_live_overlay(runtime: &Arc<RuntimeState>, config: &ControlGuardConfig) {
    let nothing = !config.enable_amber_border && !config.overlay.pointer && !config.overlay.status;
    runtime.set_overlay_parts(config.overlay.pointer, config.overlay.status);
    if let Some(shared) = SHARED.get() {
        *shared.config.lock() = config.clone();
        shared.config_changed.store(true, Ordering::Release);
        shared.wake.signal();
        return;
    }
    if nothing {
        return;
    }
    // SAFETY: an unnamed auto-reset event.
    let Ok(event) = (unsafe { CreateEventW(None, BOOL(0), BOOL(0), None) }) else {
        return;
    };
    let shared = Arc::new(Shared {
        runtime: Arc::downgrade(runtime),
        config: Mutex::new(config.clone()),
        config_changed: AtomicBool::new(false),
        queue: Mutex::new(VecDeque::new()),
        wake: Wake(event),
        running: AtomicBool::new(false),
        captures: AtomicU32::new(0),
        aside: Mutex::new(false),
        stepped_aside: Condvar::new(),
        in_captures: AtomicBool::new(false),
        covered: Mutex::new(Vec::new()),
    });
    if SHARED.set(Arc::clone(&shared)).is_err() {
        return;
    }
    runtime.install_live_sink(move |cue| take_in(&shared, cue));
}

/// Runs on the thread that sends the cue: a push and a signal, nothing that can wait.
fn take_in(shared: &Arc<Shared>, cue: &LiveCue) {
    {
        let mut queue = shared.queue.lock();
        if queue.len() >= QUEUE {
            queue.retain(|c| matches!(c, LiveCue::State { .. } | LiveCue::Approval { .. }));
        }
        queue.push_back(cue.clone());
    }
    if shared.running.load(Ordering::Acquire) {
        shared.wake.signal();
        return;
    }
    // A change of state with nothing on the screen is not worth a thread.
    if matches!(cue, LiveCue::State { state, .. } if *state == EngineState::Ready) {
        return;
    }
    if !shared.running.swap(true, Ordering::AcqRel) {
        let thread = Arc::clone(shared);
        let started = spawn_vital("deskuse-overlay", move || run(&thread));
        if started.is_err() {
            shared.running.store(false, Ordering::Release);
        }
    }
}

/// Keeps the overlay out of a screenshot for as long as it lives. It does nothing, and costs
/// nothing, when Windows leaves the overlay out of captures by itself.
#[must_use]
pub struct StepAside(Option<Arc<Shared>>);

/// Call before taking a screenshot of the screen.
pub fn step_aside() -> StepAside {
    let Some(shared) = SHARED.get() else {
        return StepAside(None);
    };
    if !shared.in_captures.load(Ordering::Acquire) {
        return StepAside(None);
    }
    shared.captures.fetch_add(1, Ordering::AcqRel);
    shared.wake.signal();
    let mut aside = shared.aside.lock();
    if !*aside {
        shared.stepped_aside.wait_for(&mut aside, HOLD_BACK_TIMEOUT);
    }
    drop(aside);
    // SAFETY: waits for the next composition, so the hidden windows are gone from the screen.
    unsafe {
        let _ = DwmFlush();
    }
    StepAside(Some(Arc::clone(shared)))
}

impl Drop for StepAside {
    fn drop(&mut self) {
        if let Some(shared) = &self.0 {
            shared.captures.fetch_sub(1, Ordering::AcqRel);
            shared.wake.signal();
        }
    }
}

/// Where the overlay is drawn on the screen now. Its animation counts as a change of the
/// screen for Windows, although no screenshot contains it.
pub fn covered_rects() -> Vec<Rect> {
    SHARED
        .get()
        .map(|s| s.covered.lock().clone())
        .unwrap_or_default()
}

/// Settings of Windows that the overlay follows.
struct Surroundings {
    screens: Vec<Screen>,
    options: Options,
    remote: bool,
}

fn surroundings(config: &ControlGuardConfig) -> Surroundings {
    let screens = list_monitors()
        .into_iter()
        .map(|m| Screen {
            rect: m.rect,
            work: m.work_rect,
            scale: (m.scale_factor as f32).clamp(1.0, 5.0),
        })
        .collect();
    let mut animations = BOOL(1);
    let mut power = SYSTEM_POWER_STATUS::default();
    // SAFETY: both calls fill in the structure they are given.
    let (remote, saver) = unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animations).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        let _ = GetSystemPowerStatus(&mut power);
        (
            GetSystemMetrics(SM_REMOTESESSION) != 0,
            power.SystemStatusFlag == 1,
        )
    };
    let overlay = &config.overlay;
    let calm = match overlay.motion.trim().to_ascii_lowercase().as_str() {
        "reduced" | "none" | "off" => true,
        "full" => false,
        _ => !animations.as_bool(),
    };
    Surroundings {
        screens,
        options: Options {
            pointer: overlay.pointer,
            edges: config.enable_amber_border,
            status: overlay.status,
            calm,
            // Every breath is a picture that has to be sent, or paid for with battery.
            still: remote || saver,
            linger_ms: f64::from(overlay.linger_sec.clamp(1, 600)) * 1_000.0,
        },
        remote,
    }
}

fn mouse() -> (f32, f32) {
    let mut p = POINT::default();
    // SAFETY: fills in the point.
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x as f32, p.y as f32)
}

fn run(shared: &Arc<Shared>) {
    init_dpi_awareness();
    register_classes();
    let clock = Instant::now();
    let now = || clock.elapsed().as_secs_f64() * 1_000.0;

    let config = shared.config.lock().clone();
    let mut around = surroundings(&config);
    let mut read_at = now();
    let mut scene = Scene::new(around.options);
    let mut stage = Stage::new(
        std::mem::take(&mut around.screens),
        shared
            .runtime
            .upgrade()
            .map_or(winuse_common::Locale::EN, |rt| rt.locale()),
        around.options.calm,
    );
    let mut windows = Windows::new(config.overlay.show_in_recordings);
    let alarm = Alarm::new();
    let mut pace = Pace::Smooth;
    let mut frame_at = Instant::now();
    let mut rest = Rest::No;
    let mut extras = Extras::default();

    loop {
        wait(shared, pace, now(), rest);
        pump();
        let Some(runtime) = shared.runtime.upgrade() else {
            return;
        };
        let t = now();

        let cues: Vec<LiveCue> = shared.queue.lock().drain(..).collect();
        let changed = shared.config_changed.swap(false, Ordering::AcqRel);
        if changed || (!cues.is_empty() && t - read_at > REFRESH_MS) {
            let config = shared.config.lock().clone();
            around = surroundings(&config);
            read_at = t;
            stage.set_screens(std::mem::take(&mut around.screens), &mut windows);
            stage.set_locale(runtime.locale());
            stage.set_calm(around.options.calm);
            scene.set_options(around.options);
            if windows.set_recordable(config.overlay.show_in_recordings) {
                stage.forget();
            }
        }
        if !cues.is_empty() {
            let mouse = mouse();
            let starts = cues.iter().any(|c| matches!(c, LiveCue::Aim { .. }));
            for cue in &cues {
                scene.handle(cue, t, mouse);
            }
            if starts {
                windows.raise();
            }
        }

        if let Some(button) = windows.take_click() {
            press(&runtime, button);
        }
        runtime.resume_if_idle();
        let resume_in = runtime
            .resumes_in()
            .map(|(left, whole)| (left.as_secs_f64() * 1_000.0, whole.as_secs_f64() * 1_000.0));

        let frame = scene.frame(t, resume_in);
        if frame.status.is_some() && !stage.pill_shown() {
            extras.above = windows.other_pills();
        }
        // While the AI works, the hooks look for the keys, whichever program has them.
        let keys = runtime.guard_status();
        extras.hotkey = keys.hotkey_registered == Some(true) || keys.hotkey_at_work;
        extras.hot = windows.hot_button();
        let morphing = stage.draw(&frame, extras, t, &mut windows);
        let person = !matches!(scene.mode(), Mode::Working | Mode::Approval);
        windows.set_buttons(if person { stage.buttons() } else { &[] });

        pace = if morphing { Pace::Smooth } else { frame.pace };
        rest = match (pace, rest) {
            (Pace::Rest(None), Rest::No) => Rest::Since(t),
            (Pace::Rest(None), Rest::Since(since)) if t - since >= RELEASE_MS => {
                stage.forget();
                windows.release();
                Rest::Released
            }
            (Pace::Rest(None), rest) => rest,
            _ => Rest::No,
        };

        let hide = shared.captures.load(Ordering::Acquire) > 0;
        if hide != windows.held_back() {
            windows.hold_back(hide);
            *shared.aside.lock() = hide;
            shared.stepped_aside.notify_all();
        }
        shared
            .in_captures
            .store(windows.visible_to_capture(), Ordering::Release);
        *shared.covered.lock() = windows.covered();

        if pace == Pace::Smooth {
            next_frame(&mut frame_at, &alarm, around.remote);
        }
    }
}

/// Nothing is on the screen, and nothing will be before the next cue.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Rest {
    No,
    Since(f64),
    /// The windows were given back.
    Released,
}

/// Sleep until there is something to do: a cue, a window message, or the next frame.
fn wait(shared: &Shared, pace: Pace, now: f64, rest: Rest) {
    let timeout = match pace {
        Pace::Smooth => 0,
        Pace::Slow => SLOW_FRAME.as_millis() as u32,
        Pace::Rest(Some(at)) => (at - now).clamp(1.0, 60_000.0) as u32,
        Pace::Rest(None) => match rest {
            Rest::Released => u32::MAX,
            // Once more after a while, to give the windows back.
            Rest::No | Rest::Since(_) => RELEASE_MS as u32 + 100,
        },
    };
    // SAFETY: the event handle lives as long as the program.
    unsafe {
        MsgWaitForMultipleObjectsEx(
            Some(&[shared.wake.0]),
            timeout,
            QS_ALLINPUT,
            MWMO_INPUTAVAILABLE,
        );
    }
}

fn pump() {
    let mut msg = MSG::default();
    // SAFETY: the ordinary message loop of this thread.
    unsafe {
        while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Wakes this thread at an exact moment. The timeouts of Windows are up to 16 ms late.
struct Alarm(Option<HANDLE>);

impl Alarm {
    fn new() -> Self {
        // SAFETY: makes a timer without a name; it is closed when this is dropped.
        let timer = unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        };
        Self(timer.ok())
    }

    /// Answer messages until then. Whoever asks Windows what is at a point of the screen waits
    /// for each window that is drawn there, and the AI asks before every click.
    fn answer_until(&self, then: Instant) {
        loop {
            let left = then.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            // Counted in steps of 100 ns; a time from now on is negative.
            let due = -((left.as_nanos() / 100).max(1) as i64);
            // SAFETY: the timer is this thread's own, and the time is read before the call ends.
            let set = self.0.filter(|&timer| {
                unsafe { SetWaitableTimer(timer, &due, 0, None, None, false) }.is_ok()
            });
            let timeout = match set {
                Some(_) => INFINITE,
                None => left.as_millis().max(1) as u32,
            };
            // SAFETY: only waits.
            unsafe {
                MsgWaitForMultipleObjectsEx(
                    set.as_ref().map(std::slice::from_ref),
                    timeout,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                );
            }
            pump();
        }
    }
}

impl Drop for Alarm {
    fn drop(&mut self) {
        if let Some(timer) = self.0.take() {
            // SAFETY: made in `new`, and not used any more.
            unsafe {
                let _ = CloseHandle(timer);
            }
        }
    }
}

/// How long it is until the display begins with its next picture. `None` when nothing is shown,
/// for example while the session is locked.
fn next_picture() -> Option<Duration> {
    let mut info = DWM_TIMING_INFO {
        cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    let (mut now, mut a_second) = (0, 0);
    // SAFETY: fills in the structure and the numbers.
    unsafe {
        DwmGetCompositionTimingInfo(HWND::default(), &mut info).ok()?;
        QueryPerformanceCounter(&mut now).ok()?;
        QueryPerformanceFrequency(&mut a_second).ok()?;
    }
    let (period, last) = (info.qpcRefreshPeriod as i64, info.qpcVBlank as i64);
    if period <= 0 || a_second <= 0 {
        return None;
    }
    let left = period - (now - last).rem_euclid(period);
    Some(Duration::from_secs_f64(left as f64 / a_second as f64))
}

/// Wait until it is time for the next frame.
fn next_frame(last: &mut Instant, alarm: &Alarm, remote: bool) {
    let next = match remote {
        true => *last + FRAME_REMOTE,
        false => {
            let picture = next_picture().unwrap_or(FRAME_UNKNOWN);
            (*last + FRAME_LOCAL).max(Instant::now() + picture + AFTER_THE_DISPLAY)
        }
    };
    alarm.answer_until(next);
    *last = Instant::now();
}

/// A button of the pill. "Resume" hands control to the AI, so it is only taken from a person:
/// not while, or right after, this server sent input of its own. "Stop" always works.
fn press(runtime: &RuntimeState, button: Button) {
    match button {
        Button::Stop => {
            release_held_input();
            release_all_modifiers();
            runtime.trigger_emergency_stop("Stop button of the status pill");
        }
        Button::Resume => {
            if runtime.own_input_just_sent(OWN_INPUT_GUARD_WINDOW) {
                tracing::warn!(
                    "Ignored a click on Resume in the status pill: it arrived while or right after this server sent mouse or keyboard input, and no physical input was seen in between. Try again."
                );
                return;
            }
            match runtime.state() {
                EngineState::EmergencyStopped => runtime.reset_emergency_stop(),
                EngineState::HumanTakeover => runtime.set_human_takeover(false),
                _ => runtime.clear_user_yield(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use windows::core::w;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SendMessageTimeoutW, HWND_MESSAGE, SMTO_ABORTIFHUNG,
        WINDOW_EX_STYLE, WINDOW_STYLE, WM_NULL,
    };

    use super::*;

    /// UI Automation asks each window at a point several times. When the pointer slept between
    /// two of its frames, every click waited a tenth of a second for it.
    #[test]
    fn a_question_is_answered_between_two_frames() {
        let (tell, told) = mpsc::channel();
        let drawing = std::thread::spawn(move || {
            // SAFETY: a window without a picture, made and destroyed on this thread.
            let window = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    None,
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    None,
                    None,
                    None,
                )
            }
            .unwrap();
            tell.send(window.0 as isize).unwrap();
            Alarm::new().answer_until(Instant::now() + Duration::from_secs(2));
            // SAFETY: as above.
            unsafe { DestroyWindow(window) }.unwrap();
        });
        let window = HWND(told.recv().unwrap() as *mut std::ffi::c_void);
        let asked = Instant::now();
        // SAFETY: a message that means nothing.
        let answer = unsafe {
            let (w, l) = (WPARAM(0), LPARAM(0));
            SendMessageTimeoutW(window, WM_NULL, w, l, SMTO_ABORTIFHUNG, 5_000, None)
        };
        assert_ne!(answer.0, 0);
        assert!(asked.elapsed() < Duration::from_secs(1));
        drawing.join().unwrap();
    }

    /// With the ordinary timeouts these frames would take more than twice as long.
    #[test]
    fn frames_come_on_time() {
        let alarm = Alarm::new();
        let start = Instant::now();
        let mut last = start;
        for _ in 0..20 {
            last += Duration::from_millis(7);
            alarm.answer_until(last);
        }
        let took = start.elapsed();
        assert!(took >= Duration::from_millis(140), "{took:?}");
        assert!(took < Duration::from_millis(280), "{took:?}");
    }
}
