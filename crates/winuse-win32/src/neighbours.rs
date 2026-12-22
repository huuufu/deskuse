//! Several servers of this program on one desktop. Every app that uses DeskUse over stdio
//! starts one of its own, so a dozen of them are nothing unusual, and they share one mouse,
//! one keyboard and one person.
//!
//! * They tell each other what the person wants from all of them ([`Street`]): to stop, to go
//!   on, to only look. The person does not ask which server is at work.
//! * Only one server at a time works with the desktop ([`Turn`]): the click of one must not
//!   land in the middle of the drag of another.

use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WAIT_ABANDONED, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CreateEventExW, CreateMutexExW, OpenEventW, ReleaseMutex, WaitForSingleObject,
    CREATE_EVENT_MANUAL_RESET, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW,
    GetClassNameW, GetWindowLongPtrW, GetWindowThreadProcessId, PostMessageW, RegisterClassW,
    RegisterWindowMessageW, SendMessageTimeoutW, SetWindowLongPtrW, GWLP_USERDATA, HWND_MESSAGE,
    MSGFLT_ALLOW, SMTO_ABORTIFHUNG, WINDOW_EX_STYLE, WM_NCDESTROY, WNDCLASSW, WS_OVERLAPPED,
};
use winuse_common::{Neighbours, RuntimeState, Word};

use crate::dpi::program_file;

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// An event or a mutex, closed when nobody needs it any more.
pub(crate) struct Handle(pub HANDLE);

// SAFETY: these handles may be used from every thread.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: opened by whoever made this, closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// A sign with this name for the other servers. It is there as long as anybody keeps it.
pub(crate) fn put_up_a_sign(name: &[u16]) -> Option<Handle> {
    let access = SYNCHRONIZATION_SYNCHRONIZE.0;
    let name = PCWSTR(name.as_ptr());
    // SAFETY: a text that ends with a zero.
    let sign = unsafe { CreateEventExW(None, name, CREATE_EVENT_MANUAL_RESET, access) };
    sign.ok().map(Handle)
}

pub(crate) fn is_there_a_sign(name: &[u16]) -> bool {
    let name = PCWSTR(name.as_ptr());
    // SAFETY: a text that ends with a zero.
    let sign = unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, name) };
    sign.map(Handle).is_ok()
}

/// Something that one server has at a time, and that the others can wait for. This asks for no
/// more than the right to wait: more is refused to a server without administrator rights when
/// one that has them made it.
pub(crate) fn open_mutex(name: &[u16]) -> windows::core::Result<Handle> {
    let access = SYNCHRONIZATION_SYNCHRONIZE.0;
    // SAFETY: a text that ends with a zero.
    unsafe { CreateMutexExW(None, PCWSTR(name.as_ptr()), 0, access) }.map(Handle)
}

/// The messages that carry the words, and the question whether a server has really said one.
/// They have names, so that every version of the program knows the same ones.
struct Messages {
    words: [u32; Word::ALL.len()],
    question: u32,
}

fn messages() -> &'static Messages {
    static MESSAGES: OnceLock<Messages> = OnceLock::new();
    let name = |word: Word| match word {
        Word::Stop => w!("DeskUse.EmergencyStop"),
        Word::Resume => w!("DeskUse.Resume"),
        Word::LookOnly => w!("DeskUse.LookOnly"),
        Word::Settings => w!("DeskUse.Settings"),
    };
    // SAFETY: texts that end with a zero.
    MESSAGES.get_or_init(|| unsafe {
        Messages {
            words: Word::ALL.map(|word| RegisterWindowMessageW(name(word))),
            question: RegisterWindowMessageW(w!("DeskUse.HaveYouSaidThat")),
        }
    })
}

/// The answer to the question. Any other window answers zero.
const YES: usize = 0x5945_5321;
/// The question comes at once. Later than this, a word is not taken for the one that was said.
const FRESH: Duration = Duration::from_secs(5);

/// The place of a word in [`Word::ALL`].
fn number_of(word: Word) -> usize {
    word as usize
}

/// The servers of one desktop, by the names they use. Tests have names of their own: they must
/// not stop the servers of the person who runs them.
pub(crate) struct Street {
    /// The window class by which they find each other.
    class: Vec<u16>,
    /// The sign that a stop for all of them is in force somewhere.
    stopped: Sign,
    /// The sign that the person does something for one of them.
    in_control: Sign,
    /// The window of this server.
    letterbox: AtomicIsize,
    /// When this server last said each word.
    said: Mutex<[Option<Instant>; Word::ALL.len()]>,
}

impl Street {
    /// The servers on the desktop of this process.
    pub fn of_this_desktop() -> Arc<Self> {
        static STREET: OnceLock<Arc<Street>> = OnceLock::new();
        let street = || Self::named("DeskUse.Neighbour", r"Local\DeskUse");
        Arc::clone(STREET.get_or_init(street))
    }

    fn named(class: &str, signs: &str) -> Arc<Self> {
        Arc::new(Self {
            class: wide(class),
            stopped: Sign::named(&format!("{signs}.Stopped")),
            in_control: Sign::named(&format!("{signs}.PersonInControl")),
            letterbox: AtomicIsize::new(0),
            said: Mutex::new([None; Word::ALL.len()]),
        })
    }

    /// Open the letterbox of this server: a window that nobody sees, on the present thread,
    /// which has to run a message loop. A stop that is in force counts for this server, too.
    pub fn move_in(self: &Arc<Self>, runtime: &Arc<RuntimeState>) -> Option<Letterbox> {
        // SAFETY: the texts live during the calls. The window owns the resident, and gives it
        // back when it is destroyed.
        let window = unsafe {
            let module = GetModuleHandleW(None).ok()?;
            let kind = WNDCLASSW {
                lpfnWndProc: Some(read),
                hInstance: module.into(),
                lpszClassName: PCWSTR(self.class.as_ptr()),
                ..Default::default()
            };
            // It fails when the class is known already, which is just as well.
            RegisterClassW(&kind);
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(self.class.as_ptr()),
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
            let resident = Box::new(Resident {
                street: Arc::clone(self),
                runtime: Arc::clone(runtime),
            });
            SetWindowLongPtrW(window, GWLP_USERDATA, Box::into_raw(resident) as isize);
            // A server without administrator rights may hold back one that has them. It may
            // not make it go on.
            let holding_back = Word::ALL.into_iter().filter(|word| word.restricts());
            let allowed = holding_back.map(|word| messages().words[number_of(word)]);
            for message in allowed.chain([messages().question]) {
                let _ = ChangeWindowMessageFilterEx(window, message, MSGFLT_ALLOW, None);
            }
            window
        };
        self.letterbox.store(window.0 as isize, Ordering::Release);
        // Only now: a stop from this moment on comes as a message.
        if self.stopped.is_up() {
            runtime.heard_from_a_neighbour(Word::Stop);
        }
        Some(Letterbox(window))
    }

    fn has_just_said(&self, word: usize) -> bool {
        let when = self.said.lock().get(word).copied().flatten();
        when.is_some_and(|when| when.elapsed() < FRESH)
    }

    /// Any program can post a message, and an AI can start programs. So a word that gives an AI
    /// more room counts only when a server that runs from the same file confirms that it has
    /// said it. That server has made sure that a person was there.
    fn confirms(&self, sender: HWND, word: Word) -> bool {
        const PATIENCE_MS: u32 = 500;
        let mut class = [0u16; 64];
        let mut process = 0;
        // SAFETY: for a window that is gone, or never was one, both return nothing.
        let length = unsafe {
            GetWindowThreadProcessId(sender, Some(&mut process));
            GetClassNameW(sender, &mut class) as usize
        };
        let known = class[..length] == self.class[..self.class.len() - 1];
        let same_program = || {
            let (own, other) = (program_file(std::process::id()), program_file(process));
            own.zip(other)
                .is_some_and(|(own, other)| own.eq_ignore_ascii_case(&other))
        };
        if !known || !same_program() {
            return false;
        }
        let mut answer = 0;
        // SAFETY: waits for the answer of another thread, which may be gone.
        let answered = unsafe {
            SendMessageTimeoutW(
                sender,
                messages().question,
                WPARAM(number_of(word)),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                PATIENCE_MS,
                Some(&mut answer),
            )
        };
        answered.0 != 0 && answer == YES
    }
}

impl Neighbours for Street {
    fn tell(&self, word: Word) {
        self.said.lock()[number_of(word)] = Some(Instant::now());
        let message = messages().words[number_of(word)];
        let own = HWND(self.letterbox.load(Ordering::Acquire) as *mut _);
        let class = PCWSTR(self.class.as_ptr());
        let mut last = HWND::default();
        // SAFETY: goes through the windows of the class and posts a message to each of them.
        unsafe {
            while let Ok(next) = FindWindowExW(HWND_MESSAGE, last, class, None) {
                if next.0.is_null() {
                    break;
                }
                if next != own {
                    let _ = PostMessageW(next, message, WPARAM(own.0 as usize), LPARAM(0));
                }
                last = next;
            }
        }
    }

    fn keep_stopped(&self, stopped: bool) {
        self.stopped.keep(stopped);
    }

    fn keep_in_control(&self, in_control: bool) {
        self.in_control.keep(in_control);
    }

    fn person_in_control(&self) -> bool {
        self.in_control.is_up()
    }
}

/// Something that is so for every server as long as one of them says it. It ends with the
/// server, whatever becomes of that.
struct Sign {
    name: Vec<u16>,
    own: Mutex<Option<Handle>>,
}

impl Sign {
    fn named(name: &str) -> Self {
        Self {
            name: wide(name),
            own: Mutex::new(None),
        }
    }

    fn keep(&self, up: bool) {
        *self.own.lock() = up.then(|| put_up_a_sign(&self.name)).flatten();
    }

    fn is_up(&self) -> bool {
        is_there_a_sign(&self.name)
    }
}

/// Whether a process is a DeskUse server on this desktop: it has a letterbox, or the icon next
/// to the clock, which versions without a letterbox have, too.
pub fn is_a_server(process: u32) -> bool {
    let desktop = HWND::default();
    [
        (HWND_MESSAGE, w!("DeskUse.Neighbour")),
        (desktop, w!("DeskUseTrayWnd")),
        (desktop, w!("GeminiWinUseTrayWnd")),
    ]
    .into_iter()
    .any(|(parent, class)| has_a_window(process, parent, class))
}

fn has_a_window(process: u32, parent: HWND, class: PCWSTR) -> bool {
    let mut last = HWND::default();
    // SAFETY: goes through the windows of the class; the name of it lives longer.
    while let Ok(next) = unsafe { FindWindowExW(parent, last, class, None) } {
        if next.0.is_null() {
            break;
        }
        let mut owner = 0;
        // SAFETY: fills in the process.
        unsafe { GetWindowThreadProcessId(next, Some(&mut owner)) };
        if owner == process {
            return true;
        }
        last = next;
    }
    false
}

/// See [`Street::move_in`].
pub(crate) struct Letterbox(HWND);

impl Drop for Letterbox {
    fn drop(&mut self) {
        // SAFETY: a window of this thread.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Whose letterbox it is.
struct Resident {
    street: Arc<Street>,
    runtime: Arc<RuntimeState>,
}

unsafe extern "system" fn read(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let resident = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Resident;
    if resident.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if msg == WM_NCDESTROY {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(resident));
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let Resident { street, runtime } = &*resident;
    let known = messages();
    if msg == known.question {
        let said = street.has_just_said(wparam.0);
        return LRESULT(if said { YES as isize } else { 0 });
    }
    let word = Word::ALL
        .into_iter()
        .find(|&word| msg == known.words[number_of(word)]);
    let Some(word) = word else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };
    if word.restricts() || street.confirms(HWND(wparam.0 as *mut _), word) {
        runtime.heard_from_a_neighbour(word);
    } else {
        if word == Word::Resume {
            // It may come from the person all the same, who has resumed at a server that runs
            // from another copy of the program. This one stays stopped, so it shows that, with
            // the button that lets it go on.
            runtime.show_refusal();
        }
        tracing::warn!("{word:?} did not come from another DeskUse server and is ignored");
    }
    LRESULT(0)
}

/// How many threads of this server hold a turn.
static HELD_HERE: AtomicU32 = AtomicU32::new(0);

/// Whether this server has its turn now, for whichever of its calls.
pub(crate) fn has_the_turn() -> bool {
    HELD_HERE.load(Ordering::Acquire) > 0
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
    let mutex = match open_mutex(&wide(name)) {
        Ok(mutex) => mutex,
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
        if got {
            HELD_HERE.fetch_add(1, Ordering::AcqRel);
        }
        if tell.send(got).is_ok() && got {
            let _ = given_back.recv();
        }
        if got {
            // SAFETY: this thread has taken it.
            unsafe {
                let _ = ReleaseMutex(mutex.0);
            }
            HELD_HERE.fetch_sub(1, Ordering::AcqRel);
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
    use std::sync::atomic::AtomicBool;
    use windows::Win32::Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, PeekMessageW, MSG, PM_REMOVE};
    use winuse_common::{EngineState, IsolationMode, LiveCue};

    fn own_name(what: &str) -> String {
        format!("DeskUse.Test.{what}.{}", std::process::id())
    }

    /// Servers on a street of their own, each with a thread that reads its letters.
    struct Desk {
        name: String,
        servers: Vec<(Arc<RuntimeState>, Arc<Street>)>,
        threads: Vec<std::thread::JoinHandle<()>>,
        done: Arc<AtomicBool>,
    }

    impl Desk {
        fn new(what: &str, servers: usize) -> Self {
            let mut desk = Self {
                name: own_name(what),
                servers: Vec::new(),
                threads: Vec::new(),
                done: Arc::default(),
            };
            for _ in 0..servers {
                desk.start_a_server();
            }
            desk
        }

        fn start_a_server(&mut self) -> Arc<RuntimeState> {
            let runtime = RuntimeState::new(IsolationMode::Host);
            let street = Street::named(&self.name, &format!(r"Local\{}", self.name));
            runtime.install_neighbours(Arc::clone(&street) as Arc<dyn Neighbours>);
            let (tell, moved_in) = mpsc::channel();
            let resident = (Arc::clone(&runtime), Arc::clone(&street));
            let done = Arc::clone(&self.done);
            self.threads.push(std::thread::spawn(move || {
                let _letters = resident.1.move_in(&resident.0).unwrap();
                tell.send(()).unwrap();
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
            }));
            moved_in.recv().unwrap();
            self.servers.push((Arc::clone(&runtime), street));
            runtime
        }

        fn states(&self) -> Vec<EngineState> {
            self.servers.iter().map(|(s, _)| s.state()).collect()
        }

        /// Wait until the servers are in these states, and see that they stay in them.
        fn come_to(&self, wanted: &[EngineState]) {
            let end = Instant::now() + Duration::from_secs(5);
            while self.states() != wanted {
                assert!(Instant::now() < end, "{:?}, not {wanted:?}", self.states());
                std::thread::sleep(Duration::from_millis(2));
            }
            std::thread::sleep(Duration::from_millis(40));
            assert_eq!(self.states(), wanted);
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            self.done.store(true, Ordering::Release);
            for thread in self.threads.drain(..) {
                let _ = thread.join();
            }
        }
    }

    use EngineState::{EmergencyStopped, HumanTakeover, Ready};

    /// The hotkey went to the server that was started first, and the AI of another one went on.
    #[test]
    fn a_stop_reaches_every_server_and_so_does_the_end_of_it() {
        let desk = Desk::new("stop", 3);
        let server = |n: usize| &desk.servers[n].0;
        // This one was stopped with its own button before; that is a matter of its own.
        server(2).trigger_emergency_stop("the button");
        server(0).stop_everywhere("the hotkey");
        desk.come_to(&[EmergencyStopped; 3]);
        // The person resumes at another one.
        server(1).reset_emergency_stop();
        desk.come_to(&[Ready, Ready, EmergencyStopped]);
    }

    /// The person was at the password field of one app, stopped another one and let that go on.
    /// The first one got control back, too, although nobody had given it back.
    #[test]
    fn a_takeover_outlives_a_stop_for_all() {
        let desk = Desk::new("takeover", 2);
        let server = |n: usize| &desk.servers[n].0;
        server(1).hand_over("Please sign in");
        server(0).stop_everywhere("the hotkey");
        desk.come_to(&[EmergencyStopped; 2]);
        assert_eq!(server(1).asked_for(), None);
        server(0).reset_emergency_stop();
        desk.come_to(&[Ready, HumanTakeover]);
        assert_eq!(server(1).asked_for().as_deref(), Some("Please sign in"));
        // Ended where it began, it is over.
        server(0).stop_everywhere("the hotkey");
        desk.come_to(&[EmergencyStopped; 2]);
        server(1).reset_emergency_stop();
        desk.come_to(&[Ready; 2]);
    }

    /// While the person does something for one AI, the others keep their windows out of the way.
    #[test]
    fn every_server_knows_that_the_person_is_in_control_at_another_one() {
        let desk = Desk::new("busy", 2);
        let server = |n: usize| &desk.servers[n].0;
        let busy = || [0, 1].map(|n| server(n).person_is_busy_elsewhere());
        assert_eq!(busy(), [false, false]);
        server(0).hand_over("Please sign in");
        assert_eq!(busy(), [false, true]);
        // A stop comes before it, and it is there again after that.
        server(1).stop_everywhere("the hotkey");
        desk.come_to(&[EmergencyStopped; 2]);
        assert_eq!(busy(), [false, false]);
        server(1).reset_emergency_stop();
        desk.come_to(&[HumanTakeover, Ready]);
        assert_eq!(busy(), [false, true]);
        server(0).set_human_takeover(false);
        assert_eq!(busy(), [false, false]);
    }

    #[test]
    fn a_server_is_known_by_its_letterbox() {
        let desk = Desk::new("known", 1);
        let class = wide(&desk.name);
        let has = |process| has_a_window(process, HWND_MESSAGE, PCWSTR(class.as_ptr()));
        assert!(has(std::process::id()));
        assert!(!has(4) && !has(0));
        assert!(!is_a_server(4) && !is_a_server(0));
    }

    /// An app that starts its server again after the stop had an AI that could act.
    #[test]
    fn a_server_that_starts_during_a_stop_is_stopped() {
        let mut desk = Desk::new("late", 1);
        desk.servers[0].0.stop_everywhere("the hotkey");
        desk.start_a_server();
        desk.come_to(&[EmergencyStopped; 2]);
        desk.servers[1].0.reset_emergency_stop();
        desk.come_to(&[Ready; 2]);
        desk.start_a_server();
        desk.come_to(&[Ready; 3]);
    }

    #[test]
    fn only_a_server_can_let_the_others_go_on() {
        let desk = Desk::new("forged", 2);
        let street = &desk.servers[0].1;
        desk.servers[0].0.stop_everywhere("the hotkey");
        desk.come_to(&[EmergencyStopped; 2]);
        // Any program can say "Resume", also in the name of a real server.
        let letterbox = |n: usize| desk.servers[n].1.letterbox.load(Ordering::Acquire);
        let post = |to: isize, word: Word, from: isize| {
            let message = messages().words[number_of(word)];
            // SAFETY: only posts a message.
            unsafe {
                let to = HWND(to as *mut _);
                PostMessageW(to, message, WPARAM(from as usize), LPARAM(0)).unwrap();
            }
        };
        let mut shown = desk.servers[1].0.subscribe_live();
        for from in [0, 1, letterbox(0), letterbox(1)] {
            post(letterbox(1), Word::Resume, from);
        }
        desk.come_to(&[EmergencyStopped; 2]);
        // It may have been the person, at a server that runs from another copy of the program.
        // So this one shows that it is still stopped, with the button that ends it.
        let state = shown.try_recv().unwrap();
        assert!(matches!(
            state,
            LiveCue::State {
                state: EmergencyStopped,
                ..
            }
        ));
        // A server that has said something else has not said this.
        street.tell(Word::Settings);
        post(letterbox(1), Word::Resume, letterbox(0));
        desk.come_to(&[EmergencyStopped; 2]);
        // Whoever wants the AI to only look is believed.
        assert!(!desk.servers[1].0.is_look_only());
        post(letterbox(1), Word::LookOnly, 0);
        let end = Instant::now() + Duration::from_secs(5);
        while !desk.servers[1].0.is_look_only() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(2));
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

    /// What a server with administrator rights makes, others may read and wait for. This one
    /// asked for all rights, was refused, and went on without waiting.
    #[test]
    fn a_server_with_more_rights_is_waited_for() {
        let name = format!(r"Local\{}", own_name("rights"));
        let mut rights = PSECURITY_DESCRIPTOR::default();
        // SAFETY: a mutex with rights that a text describes: everybody may read and wait.
        let made = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w!("D:(A;;GRGX;;;WD)"),
                SDDL_REVISION_1,
                &mut rights,
                None,
            )
            .unwrap();
            let attributes = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: rights.0,
                bInheritHandle: false.into(),
            };
            let name = wide(&name);
            let made =
                Handle(CreateMutexW(Some(&attributes), true, PCWSTR(name.as_ptr())).unwrap());
            assert!(CreateMutexW(None, false, PCWSTR(name.as_ptr())).is_err());
            made
        };
        assert!(take_turn_of(&name, Duration::from_millis(30)).is_none());
        // SAFETY: taken by this thread when it was made.
        unsafe { ReleaseMutex(made.0) }.unwrap();
        assert!(take_turn_of(&name, Duration::from_secs(5)).is_some());
    }
}
