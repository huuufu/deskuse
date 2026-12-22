//! The keys of the emergency stop: Ctrl+Alt+F12 and Ctrl+Alt+Pause.
//!
//! Windows gives a hotkey to one program, so one of several servers has them and passes the
//! stop on. When it ends, another one takes them over. They wait for that with a mutex: nobody
//! has to ask again and again, unless a program of another kind has the keys.

use std::sync::OnceLock;

use windows::Win32::Foundation::{HWND, WAIT_ABANDONED, WAIT_EVENT, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{ReleaseMutex, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    VIRTUAL_KEY, VK_CANCEL, VK_F12, VK_PAUSE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, KillTimer, MsgWaitForMultipleObjectsEx, PeekMessageW, SetTimer, MSG,
    MWMO_INPUTAVAILABLE, PM_REMOVE, QS_ALLINPUT, WM_HOTKEY, WM_QUIT, WM_TIMER,
};

use crate::neighbours::{is_there_a_sign, open_mutex, put_up_a_sign, wide, Handle};

/// The hotkeys and their keys. With Ctrl, the Pause key is another key for Windows: Break.
const KEYS: [(i32, VIRTUAL_KEY); 3] = [(0x5701, VK_F12), (0x5702, VK_PAUSE), (0x5703, VK_CANCEL)];
/// How often a server asks again for a key that a program of another kind has.
const RETRY_MS: u32 = 5_000;

struct Names {
    /// The mutex of the server that has the keys.
    owner: Vec<u16>,
    /// The signs that they work.
    f12: Vec<u16>,
    pause: Vec<u16>,
}

fn names() -> &'static Names {
    static NAMES: OnceLock<Names> = OnceLock::new();
    NAMES.get_or_init(|| Names {
        owner: wide(r"Local\DeskUse.StopKeys"),
        f12: wide(r"Local\DeskUse.StopKeys.F12"),
        pause: wide(r"Local\DeskUse.StopKeys.Pause"),
    })
}

/// Whether Ctrl+Alt+F12 and Ctrl+Alt+Pause belong to a server on this desktop.
pub(crate) fn work_now() -> (bool, bool) {
    let names = names();
    (is_there_a_sign(&names.f12), is_there_a_sign(&names.pause))
}

/// What one server does about the keys. All of it happens on its guard thread: hotkeys, timers
/// and a mutex belong to the thread that asked for them.
pub(crate) struct KeyHolder {
    /// Whoever has this mutex has the keys. `None` when this server does not want them.
    owner: Option<Handle>,
    mine: bool,
    registered: [bool; KEYS.len()],
    /// Up as long as the keys are registered.
    signs: Vec<Handle>,
    /// The timer for the next try; 0 when there is nothing to try.
    retry: usize,
}

impl KeyHolder {
    pub fn new(wanted: bool) -> Self {
        let owner = match wanted {
            true => open_mutex(&names().owner).ok(),
            false => None,
        };
        let mut holder = Self {
            owner,
            mine: false,
            registered: [false; KEYS.len()],
            signs: Vec::new(),
            retry: 0,
        };
        if let Some(owner) = &holder.owner {
            // SAFETY: a handle of this structure.
            let waited = unsafe { WaitForSingleObject(owner.0, 0) };
            holder.take_over_after(waited);
        }
        holder
    }

    fn take_over_after(&mut self, waited: WAIT_EVENT) {
        // Abandoned: the server that had the keys has ended without giving them back.
        if waited == WAIT_OBJECT_0 || waited == WAIT_ABANDONED {
            self.mine = true;
            self.register();
        }
    }

    /// Ask Windows for the keys that this server does not have yet.
    fn register(&mut self) {
        let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_NOREPEAT.0);
        let before = self.registered;
        for ((id, key), registered) in KEYS.into_iter().zip(&mut self.registered) {
            if !*registered {
                let key = u32::from(key.0);
                // SAFETY: a hotkey of this thread.
                *registered = unsafe { RegisterHotKey(HWND::default(), id, mods, key) }.is_ok();
            }
        }
        let [f12, pause, cancel] = self.registered;
        if self.registered != before {
            let pause = pause || cancel;
            tracing::info!("emergency stop hotkeys registered: F12={f12}, Pause={pause}");
            let signs = [(f12, &names().f12), (pause, &names().pause)];
            let works = signs.into_iter().filter(|(works, _)| *works);
            self.signs = works.filter_map(|(_, name)| put_up_a_sign(name)).collect();
        }
        let missing = self.registered.contains(&false);
        // SAFETY: a timer of this thread.
        unsafe {
            if missing && self.retry == 0 {
                self.retry = SetTimer(HWND::default(), 0, RETRY_MS, None);
            } else if !missing && self.retry != 0 {
                let _ = KillTimer(HWND::default(), self.retry);
                self.retry = 0;
            }
        }
    }

    /// Wait for the next message of this thread; false when there will be none. Meanwhile the
    /// keys may become this server's.
    pub fn next_message(&mut self, msg: &mut MSG) -> bool {
        loop {
            let waits_for = self.owner.as_ref().filter(|_| !self.mine);
            // SAFETY: the message loop of this thread; the handle is one of this structure.
            unsafe {
                if let Some(owner) = waits_for.map(|owner| owner.0) {
                    if !PeekMessageW(msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                        let waited = MsgWaitForMultipleObjectsEx(
                            Some(&[owner]),
                            INFINITE,
                            QS_ALLINPUT,
                            MWMO_INPUTAVAILABLE,
                        );
                        self.take_over_after(waited);
                        continue;
                    }
                    return msg.message != WM_QUIT;
                }
                if GetMessageW(msg, HWND::default(), 0, 0).0 <= 0 {
                    return false;
                }
            }
            if msg.message != WM_TIMER || self.retry == 0 || msg.wParam.0 != self.retry {
                return true;
            }
            self.register();
        }
    }

    /// Whether this message says that a person has pressed the keys.
    pub fn were_pressed(msg: &MSG) -> bool {
        msg.message == WM_HOTKEY && KEYS.iter().any(|(id, _)| *id as usize == msg.wParam.0)
    }
}

impl Drop for KeyHolder {
    fn drop(&mut self) {
        self.signs.clear();
        // SAFETY: what this thread has registered and taken.
        unsafe {
            for ((id, _), registered) in KEYS.into_iter().zip(self.registered) {
                if registered {
                    let _ = UnregisterHotKey(HWND::default(), id);
                }
            }
            if let (true, Some(owner)) = (self.mine, &self.owner) {
                let _ = ReleaseMutex(owner.0);
            }
        }
    }
}
