//! Several servers of this program on one desktop. Every app that uses DeskUse over stdio
//! starts one of its own, so a dozen of them are nothing unusual, and they share one mouse,
//! one keyboard and one person.
//!
//! * The hotkey of the emergency stop belongs to the server that was started first. It passes
//!   the stop on, because the person who presses it wants everything to stop.
//! * Only one server at a time works with the desktop ([`Turn`]): the click of one must not
//!   land in the middle of the drag of another.

use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WAIT_ABANDONED, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CreateMutexExW, ReleaseMutex, WaitForSingleObject, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW,
    GetWindowLongPtrW, PostMessageW, RegisterClassW, RegisterWindowMessageW, SetWindowLongPtrW,
    GWLP_USERDATA, HWND_MESSAGE, MSGFLT_ALLOW, WINDOW_EX_STYLE, WM_NCDESTROY, WNDCLASSW,
    WS_OVERLAPPED,
};
use winuse_common::{RuntimeState, SharedStop};

/// The window class by which the servers of one desktop find each other.
const CLASS: &str = "DeskUse.Neighbour";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The messages have names, so that every version of the program knows the same ones.
fn message(what: SharedStop) -> u32 {
    let name = match what {
        SharedStop::Stop => w!("DeskUse.EmergencyStop"),
        SharedStop::Resume => w!("DeskUse.Resume"),
    };
    // SAFETY: a text that ends with a zero.
    unsafe { RegisterWindowMessageW(name) }
}

/// The letterbox of this server: a window that nobody sees, on the thread that opens it. That
/// thread has to run a message loop.
pub(crate) struct Letterbox(HWND);

impl Letterbox {
    pub fn open(runtime: &Arc<RuntimeState>) -> Option<Self> {
        Self::open_in(CLASS, runtime)
    }

    fn open_in(class: &str, runtime: &Arc<RuntimeState>) -> Option<Self> {
        let class = wide(class);
        // SAFETY: the texts live during the calls. The window owns a reference to the runtime,
        // which it gives back when it is destroyed.
        unsafe {
            let module = GetModuleHandleW(None).ok()?;
            let kind = WNDCLASSW {
                lpfnWndProc: Some(read),
                hInstance: module.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            // It fails when the class is known already, which is just as well.
            RegisterClassW(&kind);
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class.as_ptr()),
                None,
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                None,
                module,
                None,
            )
            .ok()?;
            let owned = Arc::into_raw(Arc::clone(runtime));
            SetWindowLongPtrW(window, GWLP_USERDATA, owned as isize);
            // A server without administrator rights may stop one that has them. It may not make
            // it go on.
            let stop = message(SharedStop::Stop);
            let _ = ChangeWindowMessageFilterEx(window, stop, MSGFLT_ALLOW, None);
            Some(Self(window))
        }
    }
}

impl Drop for Letterbox {
    fn drop(&mut self) {
        // SAFETY: a window of this thread.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

unsafe extern "system" fn read(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let runtime = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RuntimeState;
    if msg == WM_NCDESTROY && !runtime.is_null() {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Arc::from_raw(runtime));
    } else if let Some(runtime) = runtime.as_ref() {
        for what in [SharedStop::Stop, SharedStop::Resume] {
            if msg == message(what) {
                runtime.heard_from_a_neighbour(what);
                return LRESULT(0);
            }
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

/// Tell every server on this desktop. This one hears it, too, and knows it already.
pub(crate) fn tell_the_neighbours(what: SharedStop) {
    tell_in(CLASS, what);
}

fn tell_in(class: &str, what: SharedStop) {
    let class = wide(class);
    let mut last = HWND::default();
    // SAFETY: goes through the windows of the class and posts a message to each of them.
    unsafe {
        while let Ok(next) = FindWindowExW(HWND_MESSAGE, last, PCWSTR(class.as_ptr()), None) {
            if next.0.is_null() {
                break;
            }
            let _ = PostMessageW(next, message(what), WPARAM(0), LPARAM(0));
            last = next;
        }
    }
}

/// While it lives, no other server works with this desktop.
pub struct Turn {
    /// The thread that holds the turn gives it back when this is gone.
    _until: Option<mpsc::Sender<()>>,
}

/// Wait until no other server works with the desktop, but not longer than `limit`: `None` then.
/// A server that ends without giving its turn back does not keep the others waiting.
pub fn take_turn(limit: Duration) -> Option<Turn> {
    take_turn_of(r"Local\DeskUse.Desktop", limit)
}

fn take_turn_of(name: &str, limit: Duration) -> Option<Turn> {
    struct Turnstile(HANDLE);
    // SAFETY: the handle of a mutex may be used from every thread.
    unsafe impl Send for Turnstile {}
    impl Drop for Turnstile {
        fn drop(&mut self) {
            // SAFETY: opened below, closed once.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
    let name = wide(name);
    // Only the right to wait: a server without administrator rights gets no more when one that
    // has them made it.
    // SAFETY: a text that ends with a zero.
    let mutex = unsafe {
        CreateMutexExW(
            None,
            PCWSTR(name.as_ptr()),
            0,
            SYNCHRONIZATION_SYNCHRONIZE.0,
        )
    };
    let mutex = match mutex {
        Ok(handle) => Turnstile(handle),
        Err(e) => {
            tracing::debug!("other servers on this desktop are not waited for: {e}");
            return Some(Turn { _until: None });
        }
    };
    // Whoever takes a mutex has to give it back on the same thread, and an action goes from one
    // thread to another. So a thread of its own holds it.
    let (until, given_back) = mpsc::channel::<()>();
    let (tell, told) = mpsc::channel::<bool>();
    let holder = std::thread::Builder::new().name("deskuse-turn".into());
    let held = holder.spawn(move || {
        let mutex = mutex;
        let limit = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: waits for a handle that this thread owns.
        let got = unsafe { WaitForSingleObject(mutex.0, limit) };
        // Abandoned: its holder has ended, and it is ours now.
        let got = got == WAIT_OBJECT_0 || got == WAIT_ABANDONED;
        if tell.send(got).is_ok() && got {
            let _ = given_back.recv();
        }
        if got {
            // SAFETY: this thread has taken it.
            unsafe {
                let _ = ReleaseMutex(mutex.0);
            }
        }
    });
    if held.is_err() {
        return Some(Turn { _until: None });
    }
    told.recv().unwrap_or(false).then_some(Turn {
        _until: Some(until),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, PeekMessageW, MSG, PM_REMOVE};
    use winuse_common::{EngineState, IsolationMode};

    /// Names of their own: a test must not stop the servers of the person who runs it.
    fn own_name(what: &str) -> String {
        format!("DeskUse.Test.{what}.{}", std::process::id())
    }

    /// The hotkey went to the server that was started first, and the AI of another one went on.
    #[test]
    fn a_stop_reaches_every_server_and_so_does_the_end_of_it() {
        let class = own_name("stop");
        let done = Arc::new(AtomicBool::new(false));
        let servers: Vec<Arc<RuntimeState>> = (0..3)
            .map(|_| RuntimeState::new(IsolationMode::Host))
            .collect();
        let (ready, all) = mpsc::channel();
        let threads: Vec<_> = servers
            .iter()
            .map(|runtime| {
                let (runtime, class) = (Arc::clone(runtime), class.clone());
                let (done, ready) = (Arc::clone(&done), ready.clone());
                std::thread::spawn(move || {
                    let _letters = Letterbox::open_in(&class, &runtime).unwrap();
                    ready.send(()).unwrap();
                    while !done.load(Ordering::Acquire) {
                        let mut msg = MSG::default();
                        // SAFETY: the message loop of this thread.
                        unsafe {
                            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                                DispatchMessageW(&msg);
                            }
                        }
                        std::thread::sleep(Duration::from_millis(2));
                    }
                })
            })
            .collect();
        for runtime in &servers {
            let class = class.clone();
            runtime.install_neighbours(move |what| tell_in(&class, what));
            all.recv().unwrap();
        }
        let until = |ready: &dyn Fn() -> bool| {
            let end = Instant::now() + Duration::from_secs(5);
            while !ready() {
                assert!(Instant::now() < end, "it did not reach all of them");
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let states = || servers.iter().map(|s| s.state());
        // This one was stopped with its own button before; that is a matter of its own.
        servers[2].trigger_emergency_stop("the button");
        servers[0].stop_everywhere("the hotkey");
        until(&|| states().all(|s| s == EngineState::EmergencyStopped));
        // The person resumes at another one.
        servers[1].reset_emergency_stop();
        until(&|| servers[0].state() == EngineState::Ready);
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!(servers[2].state(), EngineState::EmergencyStopped);
        done.store(true, Ordering::Release);
        for thread in threads {
            thread.join().unwrap();
        }
    }

    #[test]
    fn servers_take_turns() {
        let name = format!(r"Local\{}", own_name("turn"));
        let moment = Duration::from_millis(30);
        let first = take_turn_of(&name, moment).expect("nobody has it");
        assert!(take_turn_of(&name, moment).is_none(), "it is taken");
        // Given back on another thread than it was taken on, as in a server.
        let second = std::thread::scope(|scope| {
            let waits = scope.spawn(|| take_turn_of(&name, Duration::from_secs(5)));
            std::thread::sleep(moment);
            drop(first);
            waits.join().unwrap()
        });
        assert!(second.is_some());
        assert!(take_turn_of(&name, moment).is_none());
        drop(second);
        assert!(take_turn_of(&name, Duration::from_secs(5)).is_some());
        let began = Instant::now();
        for _ in 0..50 {
            assert!(take_turn_of(&name, Duration::from_secs(5)).is_some());
        }
        println!("one turn: {:?}", began.elapsed() / 50);
    }
}
