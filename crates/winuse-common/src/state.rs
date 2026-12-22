use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::{Mutex, RwLock};
use rand::Rng;
use serde::Serialize;
use tokio::sync::broadcast;

use crate::calls::{work_was_called_off, working_for, CallSwitch};
use crate::clock::UtcTimestamp;
use crate::config::random_token;
use crate::error::{WinUseError, WinUseResult};
use crate::i18n::{Locale, LocalizedText};
use crate::live::{live_notice, live_request, LiveCue, LiveHub, NoticeLevel};
use crate::models::{
    ActionLogEntry, EngineState, IsolationMode, ObservationResult, RunningAction, RuntimeEvent,
    WindowInfo,
};

const MAX_ACTION_LOG: usize = 300;
const MAX_RECENT_OBSERVATIONS: usize = 24;
const PAIRING_CODE_TTL_SEC: i64 = 600;
pub const SOM_OBSERVATION_TTL_SEC: i64 = 60;
/// How long after the server's own mouse or keyboard input an answer on one of its own
/// control surfaces (the tray icon, the Windows approval dialog) is not taken as coming from
/// a person; see `RuntimeState::own_input_just_sent`. An injected event reaches the window it
/// is aimed at within milliseconds, so this is a wide margin.
pub const OWN_INPUT_GUARD_WINDOW: Duration = Duration::from_millis(1500);
/// A person who interrupts the AI again this soon after control went back to it by itself
/// wants to keep control: from then on it only returns when they say so.
pub const SECOND_INTERRUPTION_WINDOW: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize)]
pub struct PairingCodeInfo {
    pub code: String,
    pub expires_at: UtcTimestamp,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct TunnelStateSnapshot {
    pub provider: String,
    /// "idle" | "starting" | "needs_login" | "needs_funnel_enable" | "ready" | "error"
    pub phase: String,
    pub public_url: Option<String>,
    pub action_url: Option<String>,
    /// Human-facing status text in the server's UI locale (tray, CLI, older console pages).
    pub message: String,
    /// The same status text in every compiled locale, so the web console can follow its own
    /// language switcher. Empty for raw technical diagnostics, which exist in English only.
    #[serde(default, skip_serializing_if = "LocalizedText::is_empty")]
    pub message_i18n: LocalizedText,
    pub permanent: bool,
}

impl TunnelStateSnapshot {
    /// Copy for AI-model-facing output (`desktop_status`): the model always sees the English
    /// text regardless of the UI locale, and never the per-locale map.
    pub fn model_facing(&self) -> Self {
        let mut out = self.clone();
        if let Some(english) = self.message_i18n.english() {
            out.message = english.to_string();
        }
        out.message_i18n = LocalizedText::default();
        out
    }
}

/// What the desktop guards of this process reported about themselves. Read-only facts for
/// the local console and the start-up banner; nothing is decided from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct GuardStatus {
    /// The guard thread was started (emergency-stop hotkeys, human-yield hooks, border).
    /// False with `--no-guards`.
    pub guards_enabled: bool,
    /// Ctrl+Alt+F12, the hotkey every hint names, stops the AI at any time: this server has
    /// it, or another one on the desktop, which passes the stop on. `None` until the guard
    /// thread has tried; `Some(false)` when the guards are off, the hotkey is turned off in
    /// the configuration, or another program owns the key.
    pub hotkey_registered: Option<bool>,
    /// The same for the second hotkey, Ctrl+Alt+Pause.
    pub pause_hotkey_registered: Option<bool>,
    /// The input hooks look for both, so they stop the AI while it works, whoever owns them.
    pub hotkey_at_work: bool,
}

/// What the keys of the emergency stop do now; see [`RuntimeState::install_stop_keys`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StopKeys {
    /// Ctrl+Alt+F12 belongs to a server of this desktop.
    pub f12: bool,
    /// The same for Ctrl+Alt+Pause.
    pub pause: bool,
    /// The input hooks look for them as long as they are there.
    pub seen_at_work: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeSnapshot {
    pub state: EngineState,
    pub isolation_mode: IsolationMode,
    pub locked_hwnd: Option<isize>,
    pub public_url: Option<String>,
    pub tunnel_provider: String,
    pub tunnel: TunnelStateSnapshot,
    pub has_observation: bool,
    pub latest_observation_ms: Option<f64>,
    pub total_actions: u64,
    pub user_yield_reason: Option<String>,
    pub recent_actions: Vec<ActionLogEntry>,
}

/// What the servers of one desktop tell each other. An app that uses DeskUse over stdio has a
/// server of its own, and the person does not ask which one is at work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Word {
    /// The person has stopped the AI, every one of them.
    Stop,
    /// The person has ended a stop that was meant for all of them.
    Resume,
    /// The AI may only look now.
    LookOnly,
    /// The settings have changed; see [`RuntimeState::install_settings_reader`].
    Settings,
}

impl Word {
    pub const ALL: [Self; 4] = [Self::Stop, Self::Resume, Self::LookOnly, Self::Settings];

    /// Whether it only takes something away from the AI. Such a word is believed, whoever says
    /// it. Every other one has to come from a server.
    pub fn restricts(self) -> bool {
        matches!(self, Self::Stop | Self::LookOnly)
    }
}

/// The other servers of this program on the same desktop.
pub trait Neighbours: Send + Sync {
    /// Pass something on to them. Returns at once.
    fn tell(&self, word: Word);
    /// Whether a stop that was meant for all of them is in force here. As long as it is
    /// anywhere, a server that starts is stopped, too.
    fn keep_stopped(&self, stopped: bool);
    /// Whether the person is in control here, because the AI asked them to do something or
    /// because they took over.
    fn keep_in_control(&self, in_control: bool);
    /// Whether they are at one of them.
    fn person_in_control(&self) -> bool;
}

/// Lock-free hot-path runtime coordinator shared across MCP, Win32 guards, and UI.
pub struct RuntimeState {
    state: AtomicU8,
    isolation_mode: RwLock<IsolationMode>,
    locked_hwnd: AtomicIsize,
    ai_control_epoch: AtomicU64,
    total_actions: AtomicU64,
    /// Number of the last action that began, or of the last event that is not an action.
    last_action_id: AtomicU64,
    last_human_input_ms: AtomicU64,
    /// The same for input of other programs that counts like the person's; see
    /// `notify_remote_input`.
    last_remote_input_ms: AtomicU64,
    /// Input calls of the server's own tools that are running now; see `enter_own_input`.
    own_input_calls: AtomicU32,
    /// When such a call last started or ended (ms since `start_instant`; 0 = never).
    last_own_input_ms: AtomicU64,
    /// See `set_look_only`.
    look_only: AtomicBool,
    /// See `set_prefers_background`.
    prefers_background: AtomicBool,
    /// See `set_hands_off`.
    hands_off: AtomicBool,
    /// See `set_call_on_desktop`.
    on_desktop: RwLock<Option<Arc<CallSwitch>>>,
    /// See `set_resume_after_idle` (ms; 0 = never).
    resume_after_ms: AtomicU64,
    /// When control last returned to the AI by itself (ms since `start_instant`; 0 = never).
    self_resumed_ms: AtomicU64,
    /// The present pause does not end by itself.
    yield_held: AtomicBool,
    start_instant: Instant,
    yield_reason: RwLock<Option<String>>,
    public_url: RwLock<Option<String>>,
    tunnel_provider: RwLock<String>,
    tunnel_detail: RwLock<TunnelStateSnapshot>,
    latest_som_observation: RwLock<Option<Arc<ObservationResult>>>,
    latest_visual_observation: RwLock<Option<Arc<ObservationResult>>>,
    recent_observations: RwLock<VecDeque<Arc<ObservationResult>>>,
    last_target_window: RwLock<Option<WindowInfo>>,
    action_log: RwLock<VecDeque<ActionLogEntry>>,
    /// Actions that were announced and are not in the log yet, with the time they began at.
    running: Mutex<Vec<(RunningAction, Instant)>>,
    pairing_code: RwLock<PairingCodeInfo>,
    console_token: String,
    console_boot_tickets: Mutex<HashMap<String, Instant>>,
    events_tx: broadcast::Sender<RuntimeEvent>,
    /// Drawing hints for the overlay and the console; see `cue`.
    live: LiveHub,
    /// See `set_overlay_parts`.
    draws_pointer: AtomicBool,
    draws_status: AtomicBool,
    active_control_sessions: AtomicU32,
    /// Counts what takes the desktop away from the AI; see `stop_generation`.
    stop_generation: AtomicU64,
    /// Set where the desktop guards are installed; see `guard_status`.
    guards_enabled: AtomicBool,
    /// See `install_stop_keys`.
    stop_keys: OnceLock<Box<dyn Fn() -> StopKeys + Send + Sync>>,
    /// See `wake_guards`.
    guard_waker: OnceLock<Box<dyn Fn() + Send + Sync>>,
    /// See `install_neighbours`.
    neighbours: OnceLock<Arc<dyn Neighbours>>,
    /// See `install_settings_reader`.
    settings_reader: OnceLock<Box<dyn Fn(Word) + Send + Sync>>,
    /// What the other servers were told last: the person is in control here.
    said_in_control: Mutex<bool>,
    /// The emergency stop that is in force was meant for all servers of this desktop.
    stopped_together: AtomicBool,
    /// What that stop has interrupted, if only the person may end it: a takeover, or a pause
    /// that does not end by itself. `Ready` otherwise.
    before_the_stop: AtomicU8,
    /// See `asked_for`.
    asked_for: RwLock<Option<String>>,
    guards_awake: AtomicBool,
    /// When the AI last worked with the desktop (ms since `start_instant`; 0 = never).
    desktop_used_ms: AtomicU64,
    /// When the guard was last needed for something else; see `watch_the_stop_keys`.
    guards_needed_ms: AtomicU64,
    ui_locale: RwLock<Locale>,
}

impl RuntimeState {
    pub fn new(default_mode: IsolationMode) -> Arc<Self> {
        let (events_tx, _) = broadcast::channel(256);
        let initial_code = generate_pairing_code();
        Arc::new(Self {
            state: AtomicU8::new(EngineState::Ready.to_u8()),
            isolation_mode: RwLock::new(default_mode),
            locked_hwnd: AtomicIsize::new(0),
            ai_control_epoch: AtomicU64::new(0),
            total_actions: AtomicU64::new(0),
            last_action_id: AtomicU64::new(0),
            last_human_input_ms: AtomicU64::new(0),
            last_remote_input_ms: AtomicU64::new(0),
            own_input_calls: AtomicU32::new(0),
            last_own_input_ms: AtomicU64::new(0),
            look_only: AtomicBool::new(false),
            prefers_background: AtomicBool::new(false),
            hands_off: AtomicBool::new(false),
            on_desktop: RwLock::new(None),
            resume_after_ms: AtomicU64::new(0),
            self_resumed_ms: AtomicU64::new(0),
            yield_held: AtomicBool::new(false),
            start_instant: Instant::now(),
            yield_reason: RwLock::new(None),
            public_url: RwLock::new(None),
            tunnel_provider: RwLock::new("none".to_string()),
            tunnel_detail: RwLock::new(TunnelStateSnapshot {
                provider: "none".to_string(),
                phase: "idle".to_string(),
                public_url: None,
                action_url: None,
                message: "initializing".to_string(),
                message_i18n: LocalizedText::default(),
                permanent: false,
            }),
            latest_som_observation: RwLock::new(None),
            latest_visual_observation: RwLock::new(None),
            recent_observations: RwLock::new(VecDeque::with_capacity(MAX_RECENT_OBSERVATIONS)),
            last_target_window: RwLock::new(None),
            action_log: RwLock::new(VecDeque::with_capacity(MAX_ACTION_LOG)),
            running: Mutex::default(),
            pairing_code: RwLock::new(initial_code),
            console_token: random_token(32),
            console_boot_tickets: Mutex::new(HashMap::new()),
            events_tx,
            live: LiveHub::new(),
            draws_pointer: AtomicBool::new(false),
            draws_status: AtomicBool::new(false),
            active_control_sessions: AtomicU32::new(0),
            stop_generation: AtomicU64::new(0),
            guards_enabled: AtomicBool::new(false),
            stop_keys: OnceLock::new(),
            guard_waker: OnceLock::new(),
            neighbours: OnceLock::new(),
            settings_reader: OnceLock::new(),
            said_in_control: Mutex::new(false),
            stopped_together: AtomicBool::new(false),
            before_the_stop: AtomicU8::new(EngineState::Ready.to_u8()),
            asked_for: RwLock::new(None),
            guards_awake: AtomicBool::new(false),
            desktop_used_ms: AtomicU64::new(0),
            guards_needed_ms: AtomicU64::new(0),
            ui_locale: RwLock::new(Locale::EN),
        })
    }

    /// UI locale used for human-facing text produced by this process (tray, native dialog,
    /// tunnel status, OAuth pages). Defaults to English until the CLI sets the resolved locale.
    /// It never affects text sent to the AI model nor anything matched against the desktop.
    pub fn locale(&self) -> Locale {
        *self.ui_locale.read()
    }

    pub fn set_locale(&self, locale: Locale) {
        *self.ui_locale.write() = locale;
    }

    /// Ephemeral in-memory secret token required for authenticated `/ui` and mutating `/api/local/*`
    /// console actions. Never persisted to disk, never exposed through MCP tools, and NEVER rendered
    /// to unauthenticated `GET /ui` callers.
    pub fn console_token(&self) -> &str {
        &self.console_token
    }

    /// Issue a short-lived (60s), single-use bootstrap ticket used when the local WinUse process
    /// itself (startup auto-open or system tray click) opens `/ui/auth?ticket=...` in the user's browser.
    pub fn issue_console_boot_ticket(&self) -> String {
        let now = Instant::now();
        let mut guard = self.console_boot_tickets.lock();
        guard.retain(|_, exp| *exp > now);
        if guard.len() >= 16 {
            if let Some(oldest) = guard
                .iter()
                .min_by_key(|(_, exp)| *exp)
                .map(|(k, _)| k.clone())
            {
                guard.remove(&oldest);
            }
        }
        let ticket = random_token(32);
        guard.insert(ticket.clone(), now + Duration::from_secs(60));
        ticket
    }

    /// Atomically validate and consume a single-use console bootstrap ticket.
    /// Replaying an already-used or expired ticket always returns `false`.
    pub fn consume_console_boot_ticket(&self, ticket: &str) -> bool {
        let trimmed = ticket.trim();
        if trimmed.is_empty() {
            return false;
        }
        let now = Instant::now();
        let mut guard = self.console_boot_tickets.lock();
        guard.retain(|_, exp| *exp > now);
        guard.remove(trimmed).is_some_and(|exp| exp > now)
    }

    #[inline]
    pub fn state(&self) -> EngineState {
        EngineState::from_u8(self.state.load(Ordering::Acquire))
    }

    pub fn subscribe(&self) -> broadcast::Receiver<RuntimeEvent> {
        self.events_tx.subscribe()
    }

    pub fn emit(&self, event: RuntimeEvent) {
        match &event {
            RuntimeEvent::StateChanged { state, .. } => {
                self.say_who_is_in_control();
                self.show_state(*state);
            }
            RuntimeEvent::ApprovalRequested(_) => {
                self.live.send(LiveCue::Approval { waiting: true })
            }
            RuntimeEvent::ApprovalResolved(_) => {
                self.live.send(LiveCue::Approval { waiting: false })
            }
            _ => {}
        }
        let _ = self.events_tx.send(event);
    }

    fn say_who_is_in_control(&self) {
        let Some(neighbours) = self.neighbours.get() else {
            return;
        };
        let mut said = self.said_in_control.lock();
        let in_control = self.state() == EngineState::HumanTakeover;
        if *said != in_control {
            *said = in_control;
            neighbours.keep_in_control(in_control);
        }
    }

    /// The person does something at the moment that another DeskUse server has handed over to
    /// them. They type a password perhaps, and a window that comes to the front would get it.
    pub fn person_is_busy_elsewhere(&self) -> bool {
        let there = self.neighbours.get().map(|n| n.person_in_control());
        there.unwrap_or(false) && self.state() != EngineState::HumanTakeover
    }

    fn show_state(&self, state: EngineState) {
        self.live.send(LiveCue::State {
            state,
            resumes_after_idle_sec: self.resumes_in().map(|(_, whole)| whole.as_secs() as u32),
        });
    }

    /// Tell the overlay and the console what the AI is doing. Never blocks, and nothing is
    /// decided from it; see [`crate::live`]. In a guest mode the actions happen on another
    /// desktop, so nothing is shown on this one.
    pub fn cue(&self, cue: LiveCue) {
        let about_the_desktop = !matches!(
            cue,
            LiveCue::State { .. } | LiveCue::Approval { .. } | LiveCue::Notice { .. }
        );
        if !(about_the_desktop && self.isolation_mode().is_guest()) {
            self.live.send(cue);
        }
    }

    /// The AI tried to act while the person is in control: show them again who is, and how
    /// to give control back.
    pub fn show_refusal(&self) {
        let state = self.state();
        if !matches!(state, EngineState::Ready | EngineState::Busy) {
            self.show_state(state);
        }
    }

    /// Live cues for a reader of its own pace (the console's event stream).
    pub fn subscribe_live(&self) -> broadcast::Receiver<LiveCue> {
        self.live.subscribe()
    }

    /// What of the overlay is drawn on this desktop now: the pointer with its frame, and the
    /// status pill. Nothing without an overlay.
    pub fn set_overlay_parts(&self, pointer: bool, status: bool) {
        self.draws_pointer.store(pointer, Ordering::Release);
        self.draws_status.store(status, Ordering::Release);
    }

    pub fn draws_pointer(&self) -> bool {
        self.draws_pointer.load(Ordering::Acquire)
    }

    pub fn draws_status(&self) -> bool {
        self.draws_status.load(Ordering::Acquire)
    }

    /// Install the overlay's queue. `sink` runs on the thread that sends the cue, so it must
    /// return at once. False when one is already installed.
    pub fn install_live_sink(&self, sink: impl Fn(&LiveCue) + Send + Sync + 'static) -> bool {
        self.live.install_sink(Box::new(sink))
    }

    /// Fast hot-path check before executing any mutating desktop action.
    #[inline]
    pub fn ensure_can_act(&self) -> WinUseResult<()> {
        match self.state() {
            EngineState::EmergencyStopped => Err(WinUseError::EmergencyStopped),
            EngineState::HumanTakeover => Err(WinUseError::HumanTakeoverActive),
            EngineState::UserYielded => {
                let reason = self
                    .yield_reason
                    .read()
                    .clone()
                    .unwrap_or_else(|| "physical user input detected".to_string());
                Err(WinUseError::UserControlYielded { reason })
            }
            EngineState::Ready | EngineState::Busy => Ok(()),
        }
    }

    /// The guard that notices a person's hands listens to every mouse movement of the whole
    /// PC. It sleeps while the AI does nothing: a dozen idle servers would otherwise make the
    /// mouse of the person slower all day. `wake` asks it to begin again and returns at once.
    pub fn install_guard_waker(&self, wake: impl Fn() + Send + Sync + 'static) {
        let _ = self.guard_waker.set(Box::new(wake));
    }

    /// The AI is about to work with the desktop. True when the guard listens, or when there is
    /// none; else it has been woken, and [`Self::guards_are_awake`] says when it is ready.
    pub fn wake_guards(&self) -> bool {
        self.desktop_used_ms.store(self.now_ms(), Ordering::SeqCst);
        match self.guard_waker.get() {
            Some(wake) if !self.guards_are_awake() => {
                wake();
                false
            }
            _ => true,
        }
    }

    /// Whether the AI has worked with the desktop within this time.
    pub fn desktop_used_within(&self, time: Duration) -> bool {
        let used = self.desktop_used_ms.load(Ordering::SeqCst);
        used > 0 && self.now_ms().saturating_sub(used) <= time.as_millis() as u64
    }

    pub fn guards_are_awake(&self) -> bool {
        self.guards_awake.load(Ordering::SeqCst)
    }

    /// The guard listens now. `last_input` is how long ago the last input of this desktop was.
    /// While the guard slept the AI did nothing, so it was the person's. When there is any
    /// doubt about that it counts for nothing: input of the server itself must never pass for
    /// a sign that a person is there (see `own_input_just_sent`).
    pub fn guards_woke_up(&self, last_input: Duration) {
        const MARGIN_MS: u64 = 500;
        let at = self.now_ms().saturating_sub(last_input.as_millis() as u64);
        let own = self.last_own_input_ms.load(Ordering::Acquire);
        let no_doubt =
            self.own_input_calls.load(Ordering::Acquire) == 0 && (own == 0 || at > own + MARGIN_MS);
        if no_doubt {
            self.last_human_input_ms.fetch_max(at, Ordering::AcqRel);
        }
        self.guards_awake.store(true, Ordering::SeqCst);
    }

    /// Whether the guard may go to sleep: the AI has not used the desktop for `rest`, and
    /// nobody waits for the person to take their hands off. After a true answer it has to
    /// stop listening; an action that begins from then on wakes it.
    pub fn guards_may_sleep(&self, rest: Duration) -> bool {
        if !self.running.lock().is_empty() {
            // A command can run for minutes, and the keys must stop it to its end.
            self.watch_the_stop_keys();
        }
        let unused = || {
            let used = self.desktop_used_ms.load(Ordering::SeqCst);
            let needed = used.max(self.guards_needed_ms.load(Ordering::SeqCst));
            self.now_ms().saturating_sub(needed) >= rest.as_millis() as u64
        };
        if !unused() || self.is_control_active() || self.resumes_in().is_some() {
            return false;
        }
        self.guards_awake.store(false, Ordering::SeqCst);
        // An action that began just now has either seen this and wakes the guard, or is seen
        // here.
        let sleep = unused();
        if !sleep {
            self.guards_awake.store(true, Ordering::SeqCst);
        }
        sleep
    }

    /// Let the AI look, but not change anything: input, window changes, programs, commands,
    /// files and the browser are refused until this is turned off again. What the person has
    /// allowed before does not count any more, and what is in progress ends, as with a stop.
    pub fn set_look_only(&self, look_only: bool) {
        if self.look_only.swap(look_only, Ordering::AcqRel) != look_only {
            if look_only {
                self.stop_generation.fetch_add(1, Ordering::AcqRel);
            }
            // Whoever shows the state shows this with it.
            let reason = self.yield_reason.read().clone();
            self.emit(RuntimeEvent::StateChanged {
                state: self.state(),
                reason: reason.unwrap_or_default(),
            });
        }
    }

    pub fn is_look_only(&self) -> bool {
        self.look_only.load(Ordering::Acquire)
    }

    /// The person wants windows to stay where they are when the AI can work with them there.
    pub fn set_prefers_background(&self, prefers: bool) {
        self.prefers_background.store(prefers, Ordering::Release);
    }

    pub fn prefers_background(&self) -> bool {
        self.prefers_background.load(Ordering::Acquire)
    }

    /// For tests that run on somebody's desktop: whatever they call, no key and no click
    /// reaches a window. Everything up to there behaves as usual.
    pub fn set_hands_off(&self, hands_off: bool) {
        self.hands_off.store(hands_off, Ordering::Release);
    }

    /// Checked before anything that changes something, besides [`Self::ensure_can_act`].
    pub fn ensure_may_touch(&self) -> WinUseResult<()> {
        if self.is_look_only() || self.hands_off.load(Ordering::Acquire) {
            return Err(WinUseError::LookOnly);
        }
        self.ensure_still_wanted()
    }

    /// Called where the desktop guards are installed, before their thread starts.
    pub fn mark_guards_enabled(&self) {
        self.guards_enabled.store(true, Ordering::Release);
    }

    /// The guard thread has asked Windows for the emergency-stop hotkeys. `ask` tells what they
    /// do at the moment: one server has them, and when it ends, another one takes them over.
    pub fn install_stop_keys(&self, ask: impl Fn() -> StopKeys + Send + Sync + 'static) {
        let _ = self.stop_keys.set(Box::new(ask));
    }

    /// Whether the guards run and what the emergency-stop hotkeys really do, so that the
    /// console and the banner name a hotkey only when pressing it does something.
    pub fn guard_status(&self) -> GuardStatus {
        let guards_enabled = self.guards_enabled.load(Ordering::Acquire);
        let keys = self.stop_keys.get().map(|ask| ask());
        let works = |key: fn(StopKeys) -> bool| match guards_enabled {
            true => keys.map(key),
            false => Some(false),
        };
        GuardStatus {
            guards_enabled,
            hotkey_registered: works(|keys| keys.f12),
            pause_hotkey_registered: works(|keys| keys.pause),
            hotkey_at_work: works(|keys| keys.seen_at_work) == Some(true),
        }
    }

    /// Called for everything the AI does. Where the stop keys belong to another program, the
    /// input hooks have to look for them, also while the AI runs a command or works in the
    /// browser and needs no guard otherwise.
    pub fn watch_the_stop_keys(&self) {
        let keys = self.stop_keys.get().map(|ask| ask()).unwrap_or_default();
        if keys.f12 || !keys.seen_at_work {
            return;
        }
        self.guards_needed_ms.store(self.now_ms(), Ordering::SeqCst);
        if let (Some(wake), false) = (self.guard_waker.get(), self.guards_are_awake()) {
            wake();
        }
    }

    /// A number that changes every time a person takes the desktop away from the AI: on each
    /// emergency stop, on each start of a human takeover, whoever triggered it (hotkey, tray,
    /// console, or the AI asking for a human), and when it may only look from then on. Anything
    /// that was granted to the AI "for a while" records this number and is void once it has
    /// changed; resuming does not bring such grants back.
    pub fn stop_generation(&self) -> u64 {
        self.stop_generation.load(Ordering::Acquire)
    }

    /// Which call works with the desktop now, if it is one that can be taken back.
    pub fn set_call_on_desktop(&self, call: Option<Arc<CallSwitch>>) {
        *self.on_desktop.write() = call;
    }

    /// Whether this call works with the desktop now, so that it may hold a key or a button.
    pub fn is_on_desktop(&self, call: &Arc<CallSwitch>) -> bool {
        let now = self.on_desktop.read();
        now.as_ref().is_some_and(|other| Arc::ptr_eq(other, call))
    }

    fn ensure_still_wanted(&self) -> WinUseResult<()> {
        let on_desktop = || {
            let call = self.on_desktop.read();
            call.as_ref().is_some_and(|call| call.is_off())
        };
        if work_was_called_off().unwrap_or_else(on_desktop) {
            return Err(WinUseError::Cancelled);
        }
        Ok(())
    }

    /// Asked before every part of an input: whether the AI may act, and whether the call it
    /// acts for is still wanted. In [`ControlSessionGuard::run`] that is the call that began
    /// the session, elsewhere the one on the desktop; other calls have to look at their own
    /// switch.
    pub fn ensure_may_go_on(&self) -> WinUseResult<()> {
        self.ensure_can_act()?;
        self.ensure_still_wanted()
    }

    pub fn trigger_emergency_stop(&self, reason: impl Into<String>) {
        let reason = reason.into();
        // Bumped before the state changes, so nobody can see the stop without the new number.
        self.stop_generation.fetch_add(1, Ordering::AcqRel);
        self.state
            .store(EngineState::EmergencyStopped.to_u8(), Ordering::Release);
        self.emit(RuntimeEvent::StateChanged {
            state: EngineState::EmergencyStopped,
            reason,
        });
    }

    /// The emergency stop for every server on this desktop. An app that uses DeskUse over
    /// stdio has a server of its own, and a person who presses the hotkey does not ask which
    /// one is at work.
    pub fn stop_everywhere(&self, reason: impl Into<String>) {
        if self.state() != EngineState::EmergencyStopped {
            self.stop_together();
            self.trigger_emergency_stop(reason);
        }
        self.tell_the_neighbours(Word::Stop);
    }

    /// Before a stop that is meant for every server: remember what only the person at this one
    /// may end. Returns the state before.
    fn stop_together(&self) -> EngineState {
        let before = self.state();
        let held = match before {
            EngineState::HumanTakeover => true,
            EngineState::UserYielded => self.yield_held.load(Ordering::Acquire),
            _ => false,
        };
        let kept = if held { before } else { EngineState::Ready };
        self.before_the_stop.store(kept.to_u8(), Ordering::Release);
        self.stopped_together.store(true, Ordering::Release);
        if let Some(neighbours) = self.neighbours.get() {
            neighbours.keep_stopped(true);
        }
        before
    }

    /// The way to the other servers of this desktop.
    pub fn install_neighbours(&self, neighbours: Arc<dyn Neighbours>) {
        let _ = self.neighbours.set(neighbours);
    }

    pub fn tell_the_neighbours(&self, word: Word) {
        if let Some(neighbours) = self.neighbours.get() {
            neighbours.tell(word);
        }
    }

    /// `read` is told when a neighbour lets the AI only look, and when the settings have
    /// changed. It reads the file again: what a neighbour says about settings is a hint, and
    /// the file is what counts. It must return at once.
    pub fn install_settings_reader(&self, read: impl Fn(Word) + Send + Sync + 'static) {
        let _ = self.settings_reader.set(Box::new(read));
    }

    /// Another server on this desktop has passed this on.
    pub fn heard_from_a_neighbour(&self, word: Word) {
        /// Longer ago, and the AI of this server was not at work when the person stopped it.
        const AT_WORK: Duration = Duration::from_secs(60);
        let stopped = self.state() == EngineState::EmergencyStopped;
        if word == Word::LookOnly {
            self.set_look_only(true);
        }
        match word {
            Word::Stop if !stopped => {
                let before = self.stop_together();
                self.stop_generation.fetch_add(1, Ordering::AcqRel);
                self.state
                    .store(EngineState::EmergencyStopped.to_u8(), Ordering::Release);
                let event = RuntimeEvent::StateChanged {
                    state: EngineState::EmergencyStopped,
                    reason: "stopped together with another DeskUse server".to_string(),
                };
                // One that waits for the person shows it, and must not go on showing that.
                let waits = !matches!(before, EngineState::Ready | EngineState::Busy);
                if waits || self.desktop_used_within(AT_WORK) {
                    self.emit(event);
                } else {
                    // A dozen idle servers would all show that they are stopped. This one does
                    // when its AI tries to act.
                    let _ = self.events_tx.send(event);
                }
            }
            Word::Resume if stopped && self.stopped_together.load(Ordering::Acquire) => {
                let before = self.before_the_stop.load(Ordering::Acquire);
                self.end_the_stop(EngineState::from_u8(before));
            }
            Word::LookOnly | Word::Settings => {
                if let Some(read) = self.settings_reader.get() {
                    read(word);
                }
            }
            Word::Stop | Word::Resume => {}
        }
    }

    /// The AI may act again, here and at every server that was stopped together with this one.
    pub fn reset_emergency_stop(&self) {
        if self.end_the_stop(EngineState::Ready) {
            self.tell_the_neighbours(Word::Resume);
        }
    }

    /// `next`: the state after it. When the person resumes at another server, a takeover at
    /// this one goes on. Returns whether the stop was one for every server on this desktop.
    fn end_the_stop(&self, next: EngineState) -> bool {
        if next == EngineState::Ready {
            *self.yield_reason.write() = None;
            *self.asked_for.write() = None;
        }
        let together = self.stopped_together.swap(false, Ordering::AcqRel);
        if let (true, Some(neighbours)) = (together, self.neighbours.get()) {
            neighbours.keep_stopped(false);
        }
        self.state.store(next.to_u8(), Ordering::Release);
        self.emit(RuntimeEvent::StateChanged {
            state: next,
            reason: "emergency stop cleared".to_string(),
        });
        self.show_the_request();
        together
    }

    pub fn set_human_takeover(&self, active: bool) {
        if active {
            self.stop_generation.fetch_add(1, Ordering::AcqRel);
        }
        let target_state = if active {
            EngineState::HumanTakeover
        } else {
            EngineState::Ready
        };
        let mut cur = self.state.load(Ordering::Acquire);
        loop {
            if EngineState::from_u8(cur) == EngineState::EmergencyStopped {
                return;
            }
            match self.state.compare_exchange(
                cur,
                target_state.to_u8(),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => break,
                Err(actual) => cur = actual,
            }
        }
        if !active {
            *self.yield_reason.write() = None;
            *self.asked_for.write() = None;
        }
        self.emit(RuntimeEvent::StateChanged {
            state: target_state,
            reason: if active {
                "manual human takeover enabled".into()
            } else {
                "control returned to AI".into()
            },
        });
    }

    /// The AI hands control to the person and says what it needs them to do. The overlay shows
    /// it next to the button that gives control back.
    pub fn hand_over(&self, what: &str) {
        *self.asked_for.write() = live_request(what);
        self.set_human_takeover(true);
        self.show_the_request();
    }

    /// What the AI needs the person to do while they are in control, in its own words.
    pub fn asked_for(&self) -> Option<String> {
        let open = self.state() == EngineState::HumanTakeover;
        self.asked_for.read().clone().filter(|_| open)
    }

    fn show_the_request(&self) {
        if let Some(text) = self.asked_for().and_then(|text| live_notice(&text)) {
            self.cue(LiveCue::Notice {
                level: NoticeLevel::Attention,
                text,
            });
        }
    }

    /// Record a physical human input timestamp (even between AI actions) for cooldown gating.
    pub fn record_human_input_timestamp(&self) {
        self.last_human_input_ms
            .store(self.now_ms(), Ordering::Release);
    }

    /// Called from the ultra-low-latency Win32 LL hook when physical human input occurs
    /// while an AI desktop control session is active.
    pub fn notify_physical_human_input(&self, reason: &str) {
        self.record_human_input_timestamp();
        self.yield_to_the_person(reason);
    }

    /// The same for input that another program sends for a person who is somewhere else. It
    /// pauses the AI, and the AI waits for it to end. But anybody can send such input, the AI
    /// too, so it says nothing about who is at the PC: approvals do not go by it.
    pub fn notify_remote_input(&self, reason: &str) {
        self.last_remote_input_ms
            .store(self.now_ms(), Ordering::Release);
        self.yield_to_the_person(reason);
    }

    /// There was input `ago` that the guard could not see. It counts for the pause, which goes
    /// on, but is no proof that a person is at the PC.
    pub fn note_unseen_input(&self, ago: Duration) {
        let at = self.now_ms().saturating_sub(ago.as_millis() as u64);
        self.last_remote_input_ms.fetch_max(at, Ordering::AcqRel);
    }

    fn yield_to_the_person(&self, reason: &str) {
        // Only interrupt if AI is actively controlling the desktop and not paused/stopped.
        if self.active_control_sessions.load(Ordering::Acquire) == 0 {
            return;
        }
        let mut cur = self.state.load(Ordering::Acquire);
        loop {
            let st = EngineState::from_u8(cur);
            if st != EngineState::Busy && st != EngineState::Ready {
                return;
            }
            match self.state.compare_exchange(
                cur,
                EngineState::UserYielded.to_u8(),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    let resumed = self.self_resumed_ms.load(Ordering::Acquire);
                    let since = self.now_ms().saturating_sub(resumed);
                    let again =
                        resumed > 0 && since < SECOND_INTERRUPTION_WINDOW.as_millis() as u64;
                    self.yield_held.store(again, Ordering::Release);
                    *self.yield_reason.write() = Some(reason.to_string());
                    self.emit(RuntimeEvent::StateChanged {
                        state: EngineState::UserYielded,
                        reason: reason.to_string(),
                    });
                    return;
                }
                Err(actual) => cur = actual,
            }
        }
    }

    /// The person gave control back after their input had paused the AI.
    pub fn clear_user_yield(&self) {
        self.self_resumed_ms.store(0, Ordering::Release);
        self.end_yield("user yield cleared");
    }

    fn end_yield(&self, reason: &str) -> bool {
        let ended = self
            .state
            .compare_exchange(
                EngineState::UserYielded.to_u8(),
                EngineState::Ready.to_u8(),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok();
        if ended {
            *self.yield_reason.write() = None;
            self.emit(RuntimeEvent::StateChanged {
                state: EngineState::Ready,
                reason: reason.into(),
            });
        }
        ended
    }

    /// Let control return to the AI by itself once the person has not touched the mouse or
    /// the keyboard for `idle` (`None`: only when they say so). This ends only the pause that
    /// their own input caused. A takeover and an emergency stop always wait for the person.
    pub fn set_resume_after_idle(&self, idle: Option<Duration>) {
        let ms = idle.map_or(0, |d| d.as_millis() as u64);
        self.resume_after_ms.store(ms, Ordering::Release);
    }

    /// See `set_resume_after_idle`; `None`: only the person ends a pause.
    pub fn resume_after_idle(&self) -> Option<Duration> {
        let ms = self.resume_after_ms.load(Ordering::Acquire);
        (ms > 0).then(|| Duration::from_millis(ms))
    }

    /// The time left until control returns to the AI by itself, and the whole wait. `None`
    /// when it does not: the AI is not paused by input, the wait is turned off, or the person
    /// interrupted a second time.
    pub fn resumes_in(&self) -> Option<(Duration, Duration)> {
        let whole = self.resume_after_ms.load(Ordering::Acquire);
        if whole == 0
            || self.state() != EngineState::UserYielded
            || self.yield_held.load(Ordering::Acquire)
        {
            return None;
        }
        let idle = self.millis_since_human_input().unwrap_or(0);
        Some((
            Duration::from_millis(whole.saturating_sub(idle)),
            Duration::from_millis(whole),
        ))
    }

    /// Give control back to the AI if the person has been idle long enough. True when this
    /// call did it.
    pub fn resume_if_idle(&self) -> bool {
        if !self.resumes_in().is_some_and(|(left, _)| left.is_zero()) {
            return false;
        }
        self.self_resumed_ms.store(self.now_ms(), Ordering::Release);
        self.end_yield("no input from the person for a while")
    }

    fn now_ms(&self) -> u64 {
        self.start_instant.elapsed().as_millis().max(1) as u64
    }

    pub fn millis_since_human_input(&self) -> Option<u64> {
        let last = self
            .last_human_input_ms
            .load(Ordering::Acquire)
            .max(self.last_remote_input_ms.load(Ordering::Acquire));
        if last == 0 {
            None
        } else {
            Some(self.now_ms().saturating_sub(last))
        }
    }

    /// RAII guard marking an active AI desktop manipulation scope (triggers amber border + human yield).
    pub fn enter_control_session(self: &Arc<Self>) -> WinUseResult<ControlSessionGuard> {
        /// Longest wait for the guard. It needs a millisecond or two.
        const WAKING: Duration = Duration::from_millis(150);
        self.ensure_may_touch()?;
        if !self.wake_guards() {
            let until = Instant::now() + WAKING;
            while !self.guards_are_awake() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        self.ensure_can_act()?;
        self.active_control_sessions.fetch_add(1, Ordering::AcqRel);
        self.ai_control_epoch.fetch_add(1, Ordering::AcqRel);
        let _ = self.state.compare_exchange(
            EngineState::Ready.to_u8(),
            EngineState::Busy.to_u8(),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        // Re-check after transition in case EmergencyStop arrived concurrently.
        if let Err(err) = self.ensure_can_act() {
            self.active_control_sessions.fetch_sub(1, Ordering::AcqRel);
            return Err(err);
        }
        Ok(ControlSessionGuard {
            runtime: Arc::clone(self),
            call: self.on_desktop.read().clone(),
        })
    }

    /// Marks one input call of the server's own tools (click, type, hotkey, scroll, drag),
    /// whichever way it reaches the desktop: SendInput, a UI Automation pattern, a posted
    /// message or a guest agent. The time is noted when the call starts and when the guard
    /// is dropped. Nothing else reads these marks than `own_input_just_sent`; the human-yield
    /// logic and its cooldown do not.
    pub fn enter_own_input(self: &Arc<Self>) -> OwnInputGuard {
        self.own_input_calls.fetch_add(1, Ordering::AcqRel);
        self.stamp_own_input();
        OwnInputGuard {
            runtime: Arc::clone(self),
        }
    }

    /// How long ago this server has sent input. `None` when it has sent none.
    pub fn since_own_input(&self) -> Option<Duration> {
        if self.own_input_calls.load(Ordering::Acquire) > 0 {
            return Some(Duration::ZERO);
        }
        let last = self.last_own_input_ms.load(Ordering::Acquire);
        (last != 0).then(|| Duration::from_millis(self.now_ms().saturating_sub(last)))
    }

    fn stamp_own_input(&self) {
        self.last_own_input_ms
            .store(self.now_ms(), Ordering::Release);
    }

    /// True when a click or key press that arrives right now may be the server's own: one of
    /// its input calls is running, or one ended at most `window` ago and no physical input
    /// has been seen since.
    ///
    /// The tray icon and the Windows approval dialog ask this before they do something only
    /// a person should trigger (open a signed-in console, resume, approve). The server knows
    /// exactly when it sent input, so the question needs no input hook and never refuses a
    /// person only because their input does not look "physical" (remote-control software,
    /// the on-screen keyboard and assistive tools inject theirs). A physical click or key
    /// press after the server's input, which the hooks note when they are installed, shows
    /// that a person is at the controls and ends the wait early.
    pub fn own_input_just_sent(&self, window: Duration) -> bool {
        own_input_precedes(
            self.own_input_calls.load(Ordering::Acquire) > 0,
            self.last_own_input_ms.load(Ordering::Acquire),
            self.last_human_input_ms.load(Ordering::Acquire),
            self.now_ms(),
            window.as_millis() as u64,
        )
    }

    #[inline]
    pub fn is_control_active(&self) -> bool {
        self.active_control_sessions.load(Ordering::Acquire) > 0
    }

    pub fn isolation_mode(&self) -> IsolationMode {
        *self.isolation_mode.read()
    }

    pub fn set_isolation_mode(&self, mode: IsolationMode) {
        *self.isolation_mode.write() = mode;
    }

    pub fn locked_hwnd(&self) -> Option<isize> {
        let v = self.locked_hwnd.load(Ordering::Acquire);
        if v == 0 {
            None
        } else {
            Some(v)
        }
    }

    pub fn set_locked_hwnd(&self, hwnd: Option<isize>) {
        self.locked_hwnd.store(hwnd.unwrap_or(0), Ordering::Release);
    }

    pub fn set_last_target_window(&self, win: Option<WindowInfo>) {
        *self.last_target_window.write() = win;
    }

    pub fn last_target_window(&self) -> Option<WindowInfo> {
        self.last_target_window.read().clone()
    }

    pub fn set_tunnel_status(&self, provider: impl Into<String>, public_url: Option<String>) {
        let provider = provider.into();
        let permanent = matches!(
            provider.as_str(),
            "tsnet_embedded" | "tailscale_funnel" | "cloudflare_named"
        );
        let phase = if public_url.is_some() {
            "ready"
        } else {
            "idle"
        };
        self.set_tunnel_detail(TunnelStateSnapshot {
            provider,
            phase: phase.to_string(),
            public_url,
            action_url: None,
            message: String::new(),
            message_i18n: LocalizedText::default(),
            permanent,
        });
    }

    pub fn set_tunnel_detail(&self, detail: TunnelStateSnapshot) {
        let provider = detail.provider.clone();
        let public_url = detail.public_url.clone();
        *self.tunnel_provider.write() = provider.clone();
        *self.public_url.write() = public_url.clone();
        *self.tunnel_detail.write() = detail;
        self.emit(RuntimeEvent::TunnelUpdated {
            public_url,
            provider,
        });
    }

    pub fn tunnel_detail(&self) -> TunnelStateSnapshot {
        self.tunnel_detail.read().clone()
    }

    pub fn public_url(&self) -> Option<String> {
        self.public_url.read().clone()
    }

    pub fn tunnel_provider(&self) -> String {
        self.tunnel_provider.read().clone()
    }

    fn push_recent_observation(&self, obs: Arc<ObservationResult>) {
        let mut recent = self.recent_observations.write();
        if recent.len() >= MAX_RECENT_OBSERVATIONS {
            recent.pop_front();
        }
        recent.push_back(obs);
    }

    /// Record a full `desktop_observe` result (with SoM elements). Updates both visual and SoM state.
    pub fn record_som_observation(&self, obs: Arc<ObservationResult>) {
        let ev = RuntimeEvent::ObservationUpdated {
            observation_id: obs.observation_id.clone(),
            width: obs.image_width,
            height: obs.image_height,
            elements: obs.elements.len(),
            total_ms: obs.timing_ms.total_ms,
        };
        *self.latest_som_observation.write() = Some(Arc::clone(&obs));
        *self.latest_visual_observation.write() = Some(Arc::clone(&obs));
        self.push_recent_observation(obs);
        self.emit(ev);
    }

    /// Record a fast post-action visual-only screenshot WITHOUT overwriting `latest_som_observation`.
    pub fn record_visual_observation(&self, obs: Arc<ObservationResult>) {
        let ev = RuntimeEvent::ObservationUpdated {
            observation_id: obs.observation_id.clone(),
            width: obs.image_width,
            height: obs.image_height,
            elements: obs.elements.len(),
            total_ms: obs.timing_ms.total_ms,
        };
        *self.latest_visual_observation.write() = Some(Arc::clone(&obs));
        self.push_recent_observation(obs);
        self.emit(ev);
    }

    /// Backward-compatible setter: preserves SoM observations when given a visual-only frame.
    pub fn set_latest_observation(&self, obs: Arc<ObservationResult>) {
        if obs.elements.is_empty() {
            self.record_visual_observation(obs);
        } else {
            self.record_som_observation(obs);
        }
    }

    /// Return the most recent visual observation (used for coordinate mapping & live console preview).
    pub fn latest_observation(&self) -> Option<Arc<ObservationResult>> {
        self.latest_visual_observation
            .read()
            .clone()
            .or_else(|| self.latest_som_observation.read().clone())
    }

    /// Return the most recent full SoM observation (preserved across post-action fast screenshots).
    pub fn latest_som_observation(&self) -> Option<Arc<ObservationResult>> {
        self.latest_som_observation.read().clone()
    }

    /// Explicitly invalidate the cached SoM observation (e.g. after major window/context transitions).
    pub fn invalidate_som_observation(&self) {
        *self.latest_som_observation.write() = None;
    }

    /// Look up a cached observation by `observation_id` (most recent frames + latest SoM/visual).
    pub fn observation_by_id(&self, id: &str) -> Option<Arc<ObservationResult>> {
        let id = id.trim();
        if id.is_empty() {
            return None;
        }
        if let Some(found) = self
            .recent_observations
            .read()
            .iter()
            .rev()
            .find(|o| o.observation_id == id)
        {
            return Some(Arc::clone(found));
        }
        if let Some(ref som) = *self.latest_som_observation.read() {
            if som.observation_id == id {
                return Some(Arc::clone(som));
            }
        }
        if let Some(ref vis) = *self.latest_visual_observation.read() {
            if vis.observation_id == id {
                return Some(Arc::clone(vis));
            }
        }
        None
    }

    /// The pictures that are kept, oldest first.
    pub fn recent_observations(&self) -> Vec<Arc<ObservationResult>> {
        self.recent_observations.read().iter().cloned().collect()
    }

    /// Announce an action and give it a number. `log_action` with the same number ends it,
    /// and has to follow whatever happens: until then the action counts as running.
    pub fn begin_action(&self, action: &str, target: Option<String>, batch: Option<u64>) -> u64 {
        self.begin(action, target, batch, false)
    }

    /// Like [`Self::begin_action`], for what the person has started in the console.
    pub fn begin_action_by_person(
        &self,
        action: &str,
        target: Option<String>,
        batch: Option<u64>,
    ) -> u64 {
        self.begin(action, target, batch, true)
    }

    fn begin(
        &self,
        action: &str,
        target: Option<String>,
        batch: Option<u64>,
        by_person: bool,
    ) -> u64 {
        let id = self.next_action_id();
        let running = RunningAction {
            id,
            batch,
            action: action.to_string(),
            target: target.clone(),
            elapsed_ms: 0,
        };
        self.running.lock().push((running, Instant::now()));
        self.emit(RuntimeEvent::ActionStarted {
            id,
            batch,
            action: action.to_string(),
            target,
            by_person,
        });
        id
    }

    /// The actions that run right now, the one that began first at the front.
    pub fn running_actions(&self) -> Vec<RunningAction> {
        let since = |(action, began): &(RunningAction, Instant)| RunningAction {
            elapsed_ms: began.elapsed().as_millis() as u64,
            ..action.clone()
        };
        self.running.lock().iter().map(since).collect()
    }

    fn next_action_id(&self) -> u64 {
        self.last_action_id.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn log_action(&self, mut entry: ActionLogEntry) {
        // Nobody announced an event that is not an action. It gets its number here, because
        // the console goes through the log by number.
        if entry.id == 0 {
            entry.id = self.next_action_id();
        }
        self.running.lock().retain(|(a, _)| a.id != entry.id);
        self.total_actions.fetch_add(1, Ordering::Relaxed);
        {
            let mut log = self.action_log.write();
            if log.len() >= MAX_ACTION_LOG {
                log.pop_front();
            }
            log.push_back(entry.clone());
        }
        self.emit(RuntimeEvent::ActionLogged(entry));
    }

    /// Up to `limit` entries of the action log, newest first, and whether there are older
    /// ones. `before` names the entry to go on from: only what was logged before it is
    /// returned, and nothing when the log no longer has it. (The log is in the order in which
    /// the actions ended, their numbers are in the order in which they began.)
    pub fn logged_actions(&self, before: Option<u64>, limit: usize) -> (Vec<ActionLogEntry>, bool) {
        let log = self.action_log.read();
        let end = match before {
            None => log.len(),
            Some(id) => log.iter().rposition(|entry| entry.id == id).unwrap_or(0),
        };
        let start = end.saturating_sub(limit);
        (log.range(start..end).rev().cloned().collect(), start > 0)
    }

    pub fn current_pairing_code(&self) -> PairingCodeInfo {
        let now = UtcTimestamp::now();
        {
            let guard = self.pairing_code.read();
            if guard.expires_at > now.plus_seconds(15) {
                return guard.clone();
            }
        }
        self.rotate_pairing_code()
    }

    pub fn rotate_pairing_code(&self) -> PairingCodeInfo {
        let fresh = generate_pairing_code();
        *self.pairing_code.write() = fresh.clone();
        self.emit(RuntimeEvent::PairingCodeRotated {
            code: fresh.code.clone(),
            expires_at: fresh.expires_at,
        });
        fresh
    }

    pub fn verify_pairing_code(&self, candidate: &str) -> bool {
        let cleaned = candidate.trim();
        let guard = self.pairing_code.read();
        guard.expires_at > UtcTimestamp::now()
            && constant_time_eq(guard.code.as_bytes(), cleaned.as_bytes())
    }

    /// Atomically verify and consume/rotate the one-time pairing code under a single write lock,
    /// preventing concurrent authorization submissions from minting duplicate codes.
    pub fn verify_and_rotate_pairing_code(&self, candidate: &str) -> bool {
        let cleaned = candidate.trim();
        let mut guard = self.pairing_code.write();
        if guard.expires_at <= UtcTimestamp::now()
            || !constant_time_eq(guard.code.as_bytes(), cleaned.as_bytes())
        {
            return false;
        }
        let fresh = generate_pairing_code();
        *guard = fresh.clone();
        drop(guard);
        self.emit(RuntimeEvent::PairingCodeRotated {
            code: fresh.code,
            expires_at: fresh.expires_at,
        });
        true
    }

    /// Invalidate all cached observations (e.g., when switching isolation mode).
    pub fn clear_observations(&self) {
        *self.latest_som_observation.write() = None;
        *self.latest_visual_observation.write() = None;
        self.recent_observations.write().clear();
    }

    pub fn snapshot(&self, max_logs: usize) -> RuntimeSnapshot {
        let obs = self.latest_observation();
        let logs = self.action_log.read();
        let recent_actions: Vec<ActionLogEntry> = logs
            .iter()
            .rev()
            .take(max_logs)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        RuntimeSnapshot {
            state: self.state(),
            isolation_mode: self.isolation_mode(),
            locked_hwnd: self.locked_hwnd(),
            public_url: self.public_url(),
            tunnel_provider: self.tunnel_provider(),
            tunnel: self.tunnel_detail(),
            has_observation: obs.is_some(),
            latest_observation_ms: obs.as_ref().map(|o| o.timing_ms.total_ms),
            total_actions: self.total_actions.load(Ordering::Relaxed),
            user_yield_reason: self.yield_reason.read().clone(),
            recent_actions,
        }
    }

    pub fn uptime(&self) -> Duration {
        self.start_instant.elapsed()
    }
}

/// The AI controls the desktop as long as this lives.
pub struct ControlSessionGuard {
    runtime: Arc<RuntimeState>,
    /// The call that needs it.
    call: Option<Arc<CallSwitch>>,
}

impl ControlSessionGuard {
    /// Send the input of this session from the present thread, which may have to wait for a
    /// program. The session lasts until `work` is done, also when its call was dropped in the
    /// meantime: a person's hand on the mouse still ends it, and
    /// [`RuntimeState::ensure_may_go_on`] asks this very call.
    pub fn run<T>(self, work: impl FnOnce() -> T) -> T {
        working_for(self.call.clone(), work)
    }
}

impl Drop for ControlSessionGuard {
    fn drop(&mut self) {
        let prev = self
            .runtime
            .active_control_sessions
            .fetch_sub(1, Ordering::AcqRel);
        if prev == 1 {
            let _ = self.runtime.state.compare_exchange(
                EngineState::Busy.to_u8(),
                EngineState::Ready.to_u8(),
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }
}

/// See `RuntimeState::enter_own_input`.
pub struct OwnInputGuard {
    runtime: Arc<RuntimeState>,
}

impl Drop for OwnInputGuard {
    fn drop(&mut self) {
        self.runtime.stamp_own_input();
        self.runtime.own_input_calls.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The rule behind `RuntimeState::own_input_just_sent`, on plain numbers (milliseconds on
/// one clock; 0 = never).
fn own_input_precedes(
    call_running: bool,
    last_own_ms: u64,
    last_human_ms: u64,
    now_ms: u64,
    window_ms: u64,
) -> bool {
    if call_running {
        return true;
    }
    if last_own_ms == 0 || now_ms.saturating_sub(last_own_ms) > window_ms {
        return false;
    }
    // Physical input strictly after the server's last input: a person is at the controls.
    last_human_ms <= last_own_ms
}

fn generate_pairing_code() -> PairingCodeInfo {
    let n: u32 = rand::thread_rng().gen_range(0..1_000_000);
    PairingCodeInfo {
        code: format!("{n:06}"),
        expires_at: UtcTimestamp::now().plus_seconds(PAIRING_CODE_TTL_SEC),
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The console reads the log page by page. Actions end in another order than they begin
    /// (a batch ends after its steps), and an event such as a sign-in was never announced.
    #[test]
    fn the_action_log_is_read_page_by_page_newest_first() {
        use crate::models::RiskLevel;
        let rt = RuntimeState::new(IsolationMode::Host);
        let entry = |id: u64| ActionLogEntry {
            id,
            ..ActionLogEntry::event("t", "s", RiskLevel::L0ReadOnly)
        };
        let ids = |page: &(Vec<ActionLogEntry>, bool)| -> Vec<u64> {
            page.0.iter().map(|e| e.id).collect()
        };
        assert_eq!(ids(&rt.logged_actions(None, 10)), [0u64; 0]);

        let batch = rt.begin_action("batch", None, None);
        let steps: Vec<u64> = (0..2)
            .map(|_| rt.begin_action("click", Some("Save".into()), Some(batch)))
            .collect();
        let running = rt.running_actions();
        assert_eq!(running.iter().map(|a| a.id).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(running[1].batch, Some(batch));
        assert_eq!(running[1].target.as_deref(), Some("Save"));
        for id in [steps[0], steps[1], batch, 0] {
            rt.log_action(entry(id));
        }
        assert_eq!(rt.running_actions(), [], "all of them have ended");
        // The event got the next number, so every entry can be named.
        let page = rt.logged_actions(None, 2);
        assert_eq!(ids(&page), [4, batch]);
        assert!(page.1, "there are older ones");
        let page = rt.logged_actions(Some(batch), 2);
        assert_eq!(ids(&page), [steps[1], steps[0]]);
        assert!(!page.1, "that was all");
        assert_eq!(ids(&rt.logged_actions(Some(steps[1]), 9)), [steps[0]]);

        // The entry to go on from has left the log, and so has everything before it.
        for _ in 0..MAX_ACTION_LOG {
            rt.log_action(entry(0));
        }
        let page = rt.logged_actions(Some(batch), 9);
        assert_eq!((ids(&page), page.1), (vec![], false));
        assert_eq!(rt.logged_actions(None, usize::MAX).0.len(), MAX_ACTION_LOG);
    }

    /// Security review S-07 / S-01: the tray icon and the approval dialog must not take the
    /// server's own click or key press for a person's. The rule on plain numbers.
    /// A thread that waited for a slow program when its call was taken back went on to click
    /// and type afterwards: the call was no longer on the desktop, and nobody had called off
    /// the next one.
    #[test]
    fn input_stays_bound_to_the_call_that_asked_for_it() {
        let rt = RuntimeState::new(IsolationMode::Host);
        let (first, second) = (Arc::new(CallSwitch::default()), Arc::default());
        rt.set_call_on_desktop(Some(Arc::clone(&first)));
        let session = rt.enter_control_session().unwrap();
        session.run(|| {
            assert!(rt.ensure_may_go_on().is_ok());
            // Taken back and dropped; the next call has the desktop now.
            first.call_off();
            rt.set_call_on_desktop(Some(second));
            let why = rt.ensure_may_go_on().unwrap_err();
            assert_eq!(why.code(), "CANCELLED");
            assert_eq!(rt.state(), EngineState::Busy, "the session goes on");
        });
        assert_eq!(rt.state(), EngineState::Ready);
        assert!(rt.ensure_may_go_on().is_ok(), "the next call may");
    }

    #[test]
    fn own_input_rule_covers_running_calls_and_the_moment_after_them() {
        let window = 1500;
        // Never sent input: nothing to suspect.
        assert!(!own_input_precedes(false, 0, 0, 10_000, window));
        assert!(!own_input_precedes(false, 0, 9_990, 10_000, window));
        // A call is running: always.
        assert!(own_input_precedes(true, 0, 0, 10_000, window));
        assert!(own_input_precedes(true, 100, 9_999, 10_000, window));
        // Input ended a moment ago, no physical input since.
        assert!(own_input_precedes(false, 9_990, 0, 10_000, window));
        assert!(own_input_precedes(false, 8_500, 8_400, 10_000, window));
        // Physical input in the same millisecond does not count as "after".
        assert!(own_input_precedes(false, 9_990, 9_990, 10_000, window));
        // Physical input after it: a person is there.
        assert!(!own_input_precedes(false, 9_990, 9_995, 10_000, window));
        // Longer ago than the window.
        assert!(!own_input_precedes(false, 8_499, 0, 10_000, window));
        assert!(!own_input_precedes(false, 1, 0, 10_000, window));
        // A clock that went backwards is not "long ago".
        assert!(own_input_precedes(false, 10_050, 0, 10_000, window));
    }

    /// The same through the runtime: an input call marks the time when it starts and when it
    /// ends, calls may overlap, and the marks do not touch the human-yield state.
    #[test]
    fn own_input_marks_follow_the_input_calls() {
        let rt = RuntimeState::new(IsolationMode::Host);
        assert!(!rt.own_input_just_sent(OWN_INPUT_GUARD_WINDOW));

        let first = rt.enter_own_input();
        let second = rt.enter_own_input();
        assert!(rt.own_input_just_sent(Duration::ZERO), "a call is running");
        drop(first);
        assert!(
            rt.own_input_just_sent(Duration::ZERO),
            "one call is still running"
        );
        drop(second);
        assert!(rt.own_input_just_sent(OWN_INPUT_GUARD_WINDOW), "just ended");

        // Nothing here is physical input: state, yield reason and cooldown are untouched.
        assert_eq!(rt.state(), EngineState::Ready);
        assert_eq!(rt.millis_since_human_input(), None);

        // After the window the server's input is no longer suspected.
        std::thread::sleep(Duration::from_millis(30));
        assert!(!rt.own_input_just_sent(Duration::from_millis(5)));
        assert!(rt.own_input_just_sent(OWN_INPUT_GUARD_WINDOW));

        // Physical input after the server's input ends the wait early.
        rt.record_human_input_timestamp();
        assert!(!rt.own_input_just_sent(OWN_INPUT_GUARD_WINDOW));
        // ... until the server sends input again.
        std::thread::sleep(Duration::from_millis(3));
        drop(rt.enter_own_input());
        assert!(rt.own_input_just_sent(OWN_INPUT_GUARD_WINDOW));
    }

    #[test]
    fn human_yield_interrupts_active_session_and_recovers() {
        let rt = RuntimeState::new(IsolationMode::Host);
        // No active session -> physical input does not block future actions
        rt.notify_physical_human_input("mouse_move");
        assert!(rt.ensure_can_act().is_ok());

        // Inside active session -> physical input yields control immediately
        let _guard = rt.enter_control_session().unwrap();
        rt.notify_physical_human_input("mouse_move");
        let err = rt.ensure_can_act().unwrap_err();
        assert_eq!(err.code(), "USER_CONTROL");

        rt.clear_user_yield();
        assert!(rt.ensure_can_act().is_ok());
    }

    /// Control returns by itself after a while without input, but a person who interrupts a
    /// second time keeps it, and a takeover or an emergency stop never ends by itself.
    #[test]
    fn a_pause_by_input_ends_by_itself_unless_the_person_interrupts_again() {
        let mut rt = RuntimeState::new(IsolationMode::Host);
        // The clock is set here instead of waiting for it: this program has been running for
        // a minute, and the last input was as long ago as the test says.
        Arc::get_mut(&mut rt).unwrap().start_instant -= Duration::from_secs(60);
        let idle_for = |ms: u64| {
            rt.last_human_input_ms
                .store(rt.now_ms() - ms, Ordering::Release);
        };
        let interrupt = || {
            let session = rt.enter_control_session().unwrap();
            rt.notify_physical_human_input("mouse_move");
            drop(session);
            assert_eq!(rt.state(), EngineState::UserYielded);
        };
        let wait = Duration::from_secs(10);

        // Turned off: the pause stays until the person ends it.
        interrupt();
        assert_eq!(rt.resumes_in(), None);
        idle_for(20_000);
        assert!(!rt.resume_if_idle());
        rt.clear_user_yield();

        rt.set_resume_after_idle(Some(wait));
        assert_eq!(rt.resumes_in(), None, "nothing to resume from");
        interrupt();
        let (left, whole) = rt.resumes_in().unwrap();
        assert!(left <= whole && whole == wait);
        assert!(!rt.resume_if_idle(), "too early");
        idle_for(5_000);
        assert!(!rt.resume_if_idle());
        // More input starts the wait again.
        rt.record_human_input_timestamp();
        assert!(rt.resumes_in().unwrap().0 > Duration::from_secs(5));
        idle_for(10_000);
        assert!(rt.resume_if_idle());
        assert_eq!(rt.state(), EngineState::Ready);

        // Interrupted again at once: now only the person ends it.
        interrupt();
        assert_eq!(rt.resumes_in(), None);
        idle_for(20_000);
        assert!(!rt.resume_if_idle());
        rt.clear_user_yield();
        assert_eq!(rt.state(), EngineState::Ready);

        // They gave control back themselves, so the next pause ends by itself again.
        interrupt();
        assert!(rt.resumes_in().is_some());
        rt.clear_user_yield();

        for stop in [true, false] {
            if stop {
                rt.trigger_emergency_stop("test");
            } else {
                rt.set_human_takeover(true);
            }
            idle_for(20_000);
            assert_eq!(rt.resumes_in(), None);
            assert!(!rt.resume_if_idle());
            assert!(rt.ensure_can_act().is_err());
            rt.reset_emergency_stop();
        }
    }

    /// A person who uses the PC through remote-control software could not interrupt the AI.
    /// They can now, but what that software sends is still no proof of a person at the PC.
    #[test]
    fn remote_input_pauses_the_ai_but_does_not_vouch_for_a_person() {
        let rt = RuntimeState::new(IsolationMode::Host);
        rt.set_resume_after_idle(Some(Duration::from_secs(10)));
        rt.notify_remote_input("remote input");
        assert_eq!(rt.state(), EngineState::Ready, "the AI does nothing now");
        let click = rt.enter_own_input();
        let working = rt.enter_control_session().unwrap();
        rt.notify_remote_input("remote input");
        assert_eq!(rt.state(), EngineState::UserYielded);
        drop((click, working));
        assert!(rt.millis_since_human_input().unwrap() < 1_000);
        assert!(rt.resumes_in().is_some(), "control returns as always");
        assert!(rt.own_input_just_sent(Duration::from_secs(5)));
    }

    /// Every running server listened to every mouse movement of the PC, whether its AI did
    /// anything or not.
    #[test]
    fn the_guard_sleeps_while_the_ai_does_nothing_and_misses_nothing() {
        let mut rt = RuntimeState::new(IsolationMode::Host);
        // This program has been running for ten minutes.
        Arc::get_mut(&mut rt).unwrap().start_instant -= Duration::from_secs(600);
        let rest = Duration::from_secs(60);
        assert!(rt.wake_guards(), "nobody to wake");

        let woken = Arc::new(AtomicU32::new(0));
        let count = Arc::clone(&woken);
        rt.install_guard_waker(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        assert!(!rt.wake_guards() && !rt.guards_are_awake());
        assert_eq!(woken.load(Ordering::SeqCst), 1);
        // The person pressed a key two seconds before the AI began: it still counts.
        rt.guards_woke_up(Duration::from_secs(2));
        let since = rt.millis_since_human_input().unwrap();
        assert!((2_000..2_500).contains(&since), "{since}");
        assert!(rt.wake_guards(), "awake already");
        assert_eq!(woken.load(Ordering::SeqCst), 1);

        assert!(!rt.guards_may_sleep(rest), "used a moment ago");
        let unused_for = |ms: u64| {
            rt.desktop_used_ms.store(rt.now_ms() - ms, Ordering::SeqCst);
        };
        unused_for(90_000);
        let working = rt.enter_control_session().unwrap();
        assert!(!rt.guards_may_sleep(rest), "in the middle of an action");
        rt.notify_physical_human_input("mouse_move");
        drop(working);
        unused_for(90_000);
        assert!(
            rt.resumes_in().is_none(),
            "only the person can end this pause"
        );
        assert!(rt.guards_may_sleep(rest), "so nobody counts their hands");
        rt.guards_woke_up(Duration::from_secs(90));
        rt.set_resume_after_idle(Some(Duration::from_secs(10)));
        assert!(!rt.guards_may_sleep(rest), "the person's hands count now");
        // They go on in a window with administrator rights, where nobody sees their hands.
        rt.last_human_input_ms
            .store(rt.now_ms() - 9_000, Ordering::SeqCst);
        assert!(rt.resumes_in().unwrap().0 <= Duration::from_secs(1));
        let person = rt.last_human_input_ms.load(Ordering::SeqCst);
        rt.note_unseen_input(Duration::from_millis(200));
        assert!(rt.resumes_in().unwrap().0 > Duration::from_secs(9));
        let seen = rt.last_human_input_ms.load(Ordering::SeqCst);
        assert_eq!(seen, person, "no proof of a person");
        rt.clear_user_yield();
        assert!(rt.guards_may_sleep(rest) && !rt.guards_are_awake());
        assert!(!rt.wake_guards());
        assert_eq!(woken.load(Ordering::SeqCst), 2);

        // It wakes up late, when the server's own click is out already. That click is no sign
        // of a person, or the AI could answer the approval dialog itself.
        let person = rt.last_human_input_ms.load(Ordering::SeqCst);
        let window = Duration::from_millis(1_500);
        let click = rt.enter_own_input();
        rt.guards_woke_up(Duration::ZERO);
        drop(click);
        rt.guards_woke_up(Duration::ZERO);
        assert_eq!(rt.last_human_input_ms.load(Ordering::SeqCst), person);
        assert!(rt.own_input_just_sent(window));
    }

    /// The console showed "Emergency stop from any window: Ctrl+Alt+F12" whatever the guards
    /// did. The status says what is true: off without guards, unknown until the guard thread
    /// has asked Windows, then the answer for each key.
    #[test]
    fn guard_status_reports_only_what_the_guards_confirmed() {
        // Started with --no-guards: nothing is registered, and that is known at once.
        let rt = RuntimeState::new(IsolationMode::Host);
        assert_eq!(
            rt.guard_status(),
            GuardStatus {
                guards_enabled: false,
                hotkey_registered: Some(false),
                pause_hotkey_registered: Some(false),
                hotkey_at_work: false,
            }
        );
        let keys = Arc::new(Mutex::new(StopKeys::default()));
        let ask = |rt: &RuntimeState| {
            let keys = Arc::clone(&keys);
            rt.install_stop_keys(move || *keys.lock());
        };
        let works = |f12: bool, pause: bool, seen_at_work: bool| {
            *keys.lock() = StopKeys {
                f12,
                pause,
                seen_at_work,
            };
        };
        // A report without running guards cannot turn the hotkey on.
        works(true, true, true);
        ask(&rt);
        assert_eq!(rt.guard_status().hotkey_registered, Some(false));
        assert!(!rt.guard_status().hotkey_at_work);

        // Guards started, the thread has not answered yet: unknown, not "registered".
        let rt = RuntimeState::new(IsolationMode::Host);
        rt.mark_guards_enabled();
        let status = rt.guard_status();
        assert!(status.guards_enabled);
        assert_eq!(status.hotkey_registered, None);
        assert_eq!(status.pause_hotkey_registered, None);

        // Another program owns Ctrl+Alt+F12, Ctrl+Alt+Pause was free. The hooks look for both
        // while the AI works, which is not the same as "from any window, at any time".
        works(false, true, true);
        ask(&rt);
        let status = rt.guard_status();
        assert_eq!(status.hotkey_registered, Some(false));
        assert_eq!(status.pause_hotkey_registered, Some(true));
        assert!(status.hotkey_at_work);

        // The other program has ended, and this one got the key.
        works(true, true, true);
        let status = rt.guard_status();
        assert_eq!(status.hotkey_registered, Some(true));
        assert_eq!(status.pause_hotkey_registered, Some(true));

        // Hotkeys turned off in the configuration (enable_global_hotkey = false).
        works(false, false, false);
        let status = rt.guard_status();
        assert_eq!(status.hotkey_registered, Some(false));
        assert!(!status.hotkey_at_work);

        // The JSON form the console reads: true, false or null.
        let json = serde_json::to_value(rt.guard_status()).unwrap();
        assert_eq!(json["guards_enabled"], true);
        assert_eq!(json["hotkey_registered"], false);
    }

    /// Another program had Ctrl+Alt+F12, and the hooks that look for it were there only while the
    /// AI used the mouse: a long command could not be stopped with the keys.
    #[test]
    fn everything_the_ai_does_has_the_stop_keys_watched_when_nobody_has_them() {
        let mut rt = RuntimeState::new(IsolationMode::Host);
        Arc::get_mut(&mut rt).unwrap().start_instant -= Duration::from_secs(600);
        let rest = Duration::from_secs(60);
        let woken = Arc::new(AtomicU32::new(0));
        let count = Arc::clone(&woken);
        rt.install_guard_waker(move || {
            count.fetch_add(1, Ordering::SeqCst);
        });
        let keys = Arc::new(Mutex::new(StopKeys {
            f12: true,
            pause: true,
            seen_at_work: true,
        }));
        let now = Arc::clone(&keys);
        rt.install_stop_keys(move || *now.lock());
        rt.watch_the_stop_keys();
        assert_eq!(woken.load(Ordering::SeqCst), 0, "a server has them");
        keys.lock().f12 = false;
        rt.watch_the_stop_keys();
        assert_eq!(woken.load(Ordering::SeqCst), 1);
        rt.guards_woke_up(Duration::from_secs(5));
        assert!(!rt.guards_may_sleep(rest));
        assert!(!rt.desktop_used_within(rest), "it did not use the desktop");
        // To the end of a command that runs for minutes, and a while longer.
        let command = rt.begin_action("shell_start", Some("npm test".into()), None);
        rt.guards_needed_ms.fetch_sub(61_000, Ordering::SeqCst);
        assert!(!rt.guards_may_sleep(rest));
        rt.log_action(ActionLogEntry {
            id: command,
            ..ActionLogEntry::event("deskuse", "done", crate::RiskLevel::L2Medium)
        });
        assert!(!rt.guards_may_sleep(rest));
        rt.guards_needed_ms.fetch_sub(61_000, Ordering::SeqCst);
        assert!(rt.guards_may_sleep(rest));
        // Hooks that must not look for the keys are not woken for them.
        keys.lock().seen_at_work = false;
        rt.watch_the_stop_keys();
        assert_eq!(woken.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn stop_generation_changes_on_every_stop_and_takeover_but_not_on_resume() {
        let rt = RuntimeState::new(IsolationMode::Host);
        let g0 = rt.stop_generation();

        rt.trigger_emergency_stop("test");
        let g1 = rt.stop_generation();
        assert_ne!(g1, g0);
        rt.reset_emergency_stop();
        assert_eq!(rt.stop_generation(), g1, "resuming is not a stop");

        rt.set_human_takeover(true);
        let g2 = rt.stop_generation();
        assert_ne!(g2, g1);
        rt.set_human_takeover(false);
        assert_eq!(
            rt.stop_generation(),
            g2,
            "handing control back is not a stop"
        );

        // A physical-input yield and its reset are a pause of one action, not a stop.
        let guard = rt.enter_control_session().unwrap();
        rt.notify_physical_human_input("mouse_move");
        drop(guard);
        rt.clear_user_yield();
        assert_eq!(rt.stop_generation(), g2);

        // A takeover request during an emergency stop changes the number too (it is still a
        // person saying stop), even though the state stays EmergencyStopped.
        rt.trigger_emergency_stop("again");
        let g3 = rt.stop_generation();
        rt.set_human_takeover(true);
        assert_eq!(rt.state(), EngineState::EmergencyStopped);
        assert_ne!(rt.stop_generation(), g3);
    }

    #[test]
    fn pairing_code_verifies_and_rotates() {
        let rt = RuntimeState::new(IsolationMode::Host);
        let p = rt.current_pairing_code();
        assert_eq!(p.code.len(), 6);
        assert!(rt.verify_pairing_code(&p.code));
        assert!(!rt.verify_pairing_code("000000_wrong"));
    }

    #[test]
    fn fast_visual_observation_does_not_overwrite_som_and_id_lookup_works() {
        use crate::models::{CaptureTimingMs, ElementNode, Rect};

        let rt = RuntimeState::new(IsolationMode::Host);
        let som_obs = Arc::new(ObservationResult {
            observation_id: "som-001".into(),
            timestamp: UtcTimestamp::now(),
            mode: IsolationMode::Host,
            target_hwnd: None,
            active_window: None,
            capture_rect: Rect::new(0, 0, 1920, 1080),
            image_width: 1280,
            image_height: 720,
            scale_x: 1.5,
            scale_y: 1.5,
            mime_type: "image/jpeg".into(),
            image_bytes: vec![1, 2, 3],
            elements: vec![ElementNode {
                element_id: 7,
                name: "Send".into(),
                control_type: "Button".into(),
                rect: Rect::new(100, 100, 160, 130),
                image_rect: Rect::new(66, 66, 106, 86),
                ..Default::default()
            }],
            redacted_regions: 0,
            ocr_used: false,
            timing_ms: CaptureTimingMs::default(),
        });
        rt.record_som_observation(som_obs);

        let vis_obs = Arc::new(ObservationResult {
            observation_id: "vis-002".into(),
            timestamp: UtcTimestamp::now(),
            mode: IsolationMode::Host,
            target_hwnd: None,
            active_window: None,
            capture_rect: Rect::new(0, 0, 1920, 1080),
            image_width: 1280,
            image_height: 720,
            scale_x: 1.5,
            scale_y: 1.5,
            mime_type: "image/jpeg".into(),
            image_bytes: vec![4, 5, 6],
            elements: Vec::new(),
            redacted_regions: 0,
            ocr_used: false,
            timing_ms: CaptureTimingMs::default(),
        });
        rt.record_visual_observation(vis_obs);

        // Visual observation is now latest_observation, while SoM element #7 survives in latest_som_observation!
        assert_eq!(rt.latest_observation().unwrap().observation_id, "vis-002");
        assert_eq!(
            rt.latest_som_observation().unwrap().observation_id,
            "som-001"
        );
        assert!(rt
            .latest_som_observation()
            .unwrap()
            .find_element(7)
            .is_some());
        assert!(rt
            .observation_by_id("som-001")
            .unwrap()
            .find_element(7)
            .is_some());
        assert_eq!(
            rt.observation_by_id("vis-002").unwrap().observation_id,
            "vis-002"
        );

        // Clamped image_to_screen stays within capture_rect
        let o = rt.observation_by_id("som-001").unwrap();
        assert_eq!(o.image_to_screen(-50, -20), (0, 0));
        assert_eq!(o.image_to_screen(99999, 99999), (1919, 1079));
        // A pixel of a smaller picture stands for a block of the screen: its middle is meant.
        let o = rt.observation_by_id("vis-002").unwrap();
        assert_eq!(o.image_to_screen(0, 0), (0, 0));
        assert_eq!(o.image_to_screen(1, 1), (2, 2));
        assert_eq!(o.image_to_screen(1279, 719), (1919, 1079));
        // Three pixels of an enlarged picture show one of the screen.
        let mut large = (*o).clone();
        large.capture_rect = Rect::new(300, 200, 400, 300);
        (large.image_width, large.image_height) = (300, 300);
        (large.scale_x, large.scale_y) = (1.0 / 3.0, 1.0 / 3.0);
        for (x, on_screen) in [(0, 300), (2, 300), (3, 301), (299, 399)] {
            assert_eq!(large.image_to_screen(x, 0), (on_screen, 200), "{x}");
        }
    }
}
