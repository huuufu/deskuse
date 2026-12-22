//! What the overlay shows, as a function of the cues and the time. No windows and no drawing
//! here, so every rule in this file can be tested with plain numbers.
//!
//! The scene never slows an action down. A cue says where the AI is going; the drawn pointer
//! sets off at once, while the real checks and the real input run on their own. When the
//! click goes out before the pointer has arrived, the pointer hurries.

use std::collections::VecDeque;

use winuse_common::{EngineState, LiveAction, LiveCue, NoticeLevel, PointerButton, Rect};

use super::motion::{breathe, Fade, Spring};
use super::theme::PULSE_MS;

/// How long a click ring is on screen.
pub(crate) const PRESS_MS: f64 = 420.0;
/// Rings that can overlap; a double click uses two.
const PRESSES: usize = 3;
/// How long the wheel arrows are on screen after the last turn.
const WHEEL_MS: f64 = 640.0;
/// The frame around the target stays this long after the click, so it can be seen even when
/// the click goes out at once.
const TARGET_REST_MS: f64 = 170.0;
/// The label next to the pointer goes this long after the action has returned.
const LABEL_REST_MS: f64 = 1_500.0;
/// "Waiting for the next step" replaces the last action after this long.
const THINKING_AFTER_MS: f64 = 500.0;
/// The light around the pointer stops breathing this long after the last action, so a long
/// pause of the model does not keep the screen redrawing.
const BREATHE_FOR_MS: f64 = 6_000.0;
/// An action that never reports back stops being shown after this long.
const LOST_ACTION_MS: f64 = 180_000.0;
/// How long the pill stays in the states in which the person is in control.
const PAUSED_MS: f64 = 60_000.0;
const HANDED_OVER_MS: f64 = 12_000.0;
/// The same when the AI has asked the person to do something: they need the button to give
/// control back when they are done.
const ASKED_MS: f64 = 600_000.0;
const STOPPED_MS: f64 = 30_000.0;
/// How long a message from the AI stays.
const NOTICE_MS: f64 = 6_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Options {
    /// Draw the AI's pointer, its label, the click rings and the frame around the target.
    pub pointer: bool,
    /// Light up the edges of the screens.
    pub edges: bool,
    /// Show the status pill.
    pub status: bool,
    /// No gliding, no breathing: Windows' animation setting is off, or a setting asks for it.
    pub calm: bool,
    /// Movements yes, breathing no: on a remote desktop connection every breath is a picture
    /// that has to be sent.
    pub still: bool,
    /// Everything stays this long after the last action.
    pub linger_ms: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            pointer: true,
            edges: true,
            status: true,
            calm: false,
            still: false,
            linger_ms: 12_000.0,
        }
    }
}

/// Who is in control, in the words of the pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// The AI works, or did a moment ago.
    Working,
    /// The AI waits for the person's answer to an approval question.
    Approval,
    /// The person touched the mouse or the keyboard.
    Paused,
    /// The person took control with the tray or the console.
    HandedOver,
    Stopped,
}

/// What the pill says while the AI works.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Activity {
    Thinking,
    /// Control came back to the AI.
    Resumed,
    Doing {
        action: LiveAction,
        name: Option<String>,
        /// In a window behind the person's.
        behind: bool,
    },
    Notice {
        level: NoticeLevel,
        text: String,
    },
    /// It shows the person where something is.
    Pointing,
}

/// The words next to the drawn pointer.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LabelText {
    Pointer,
    Typing,
    Keys(String),
    /// Here is what the person looks for, with the words of the AI if it has any.
    Here(Option<String>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WheelView {
    /// Direction the view moves in: -1, 0 or 1.
    pub dx: i32,
    pub dy: i32,
    /// Runs from 0 to 1 while one arrow passes.
    pub phase: f32,
    pub alpha: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PointerView {
    /// The hot spot, in screen pixels.
    pub x: f32,
    pub y: f32,
    pub alpha: f32,
    /// 1 at rest, smaller while the button is down.
    pub size: f32,
    /// Speed in pixels per millisecond.
    pub vx: f32,
    pub vy: f32,
    /// Strength of the light around the pointer, 0..=1.
    pub halo: f32,
    /// The mouse button is held (a drag).
    pub held: bool,
    pub wheel: Option<WheelView>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PressView {
    pub x: f32,
    pub y: f32,
    /// 0 when the click goes out, 1 when the ring is gone.
    pub age: f32,
    pub button: PointerButton,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LabelView {
    /// The pointer it belongs to.
    pub x: f32,
    pub y: f32,
    pub text: LabelText,
    pub alpha: f32,
    /// Phase of the live dot, 0..=1.
    pub pulse: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TargetView {
    pub rect: Rect,
    pub alpha: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StatusView {
    pub mode: Mode,
    pub activity: Activity,
    pub alpha: f32,
    pub pulse: f32,
    /// Control returns by itself: seconds left, and the part of the wait that is left.
    pub countdown: Option<(u32, f32)>,
}

/// How soon the next frame is needed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Pace {
    /// Something moves: every frame of the display.
    Smooth,
    /// Something breathes: a few frames per second are enough.
    Slow,
    /// Nothing changes before this time (`None`: before the next cue).
    Rest(Option<f64>),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Frame {
    pub pointer: Option<PointerView>,
    pub presses: [Option<PressView>; PRESSES],
    pub label: Option<LabelView>,
    pub target: Option<TargetView>,
    /// Brightness of the screen edges, 0..=1.
    pub edges: f32,
    pub status: Option<StatusView>,
    /// Where the AI works, to pick the screen for the pill.
    pub focus: Option<(f32, f32)>,
    pub pace: Pace,
}

struct Press {
    x: f32,
    y: f32,
    button: PointerButton,
    at: f64,
}

struct Track {
    path: Vec<(f32, f32)>,
    started: f64,
    length_ms: f64,
}

impl Track {
    /// Where the held pointer is at `now`: even speed along the path, as the input is sent.
    fn at(&self, now: f64) -> (f32, f32) {
        let done = ((now - self.started) / self.length_ms.max(1.0)).clamp(0.0, 1.0) as f32;
        let total: f32 = self
            .path
            .windows(2)
            .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
            .sum();
        let mut left = total * done;
        for w in self.path.windows(2) {
            let len = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
            if left <= len && len > 0.0 {
                let t = left / len;
                return (
                    w[0].0 + (w[1].0 - w[0].0) * t,
                    w[0].1 + (w[1].1 - w[0].1) * t,
                );
            }
            left -= len;
        }
        self.path.last().copied().unwrap_or_default()
    }

    fn over(&self, now: f64) -> bool {
        now - self.started >= self.length_ms
    }
}

pub(crate) struct Scene {
    options: Options,
    mode: Mode,
    mode_since: f64,
    activity: Activity,
    busy: bool,
    /// Time of the last cue that shows the AI at work.
    touched: f64,
    /// The AI did something with the desktop, not only looked at it.
    acted: bool,
    /// It works in a window behind the person's. Then only the pill says so: the pointer, the
    /// frame and the lit edges mean that the screen is not theirs at the moment.
    behind: bool,
    last_frame: f64,

    x: Spring,
    y: Spring,
    goal: (f32, f32),
    settle_ms: f32,
    track: Option<Track>,
    pointer_alpha: Fade,
    size: Spring,
    pressed_at: f64,
    presses: VecDeque<Press>,
    wheel: Option<(i32, i32, f64)>,

    label: LabelText,
    label_alpha: Fade,
    target: Option<Rect>,
    target_alpha: Fade,
    /// When the frame around the target starts to go.
    target_until: f64,
    /// What is pointed out stays until then.
    hold_until: f64,
    edges: Fade,
    status_alpha: Fade,
}

impl Scene {
    pub fn new(options: Options) -> Self {
        Self {
            options,
            mode: Mode::Working,
            mode_since: 0.0,
            activity: Activity::Thinking,
            busy: false,
            touched: f64::MIN,
            acted: false,
            behind: false,
            last_frame: 0.0,
            x: Spring::default(),
            y: Spring::default(),
            goal: (0.0, 0.0),
            settle_ms: 0.0,
            track: None,
            pointer_alpha: Fade::at(0.0),
            size: Spring::at(1.0),
            pressed_at: f64::MIN,
            presses: VecDeque::new(),
            wheel: None,
            label: LabelText::Pointer,
            label_alpha: Fade::at(0.0),
            target: None,
            target_alpha: Fade::at(0.0),
            target_until: f64::MAX,
            hold_until: f64::MIN,
            edges: Fade::at(0.0),
            status_alpha: Fade::at(0.0),
        }
    }

    pub fn set_options(&mut self, options: Options) {
        self.options = options;
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Take in a cue. `mouse` is where the person's mouse pointer is: the drawn pointer sets
    /// off from there the first time.
    pub fn handle(&mut self, cue: &LiveCue, now: f64, mouse: (f32, f32)) {
        match cue {
            LiveCue::State {
                state,
                resumes_after_idle_sec: _,
            } => self.enter_state(*state, now),
            LiveCue::Approval { waiting } => {
                let next = match (self.mode, waiting) {
                    (Mode::Working, true) => Mode::Approval,
                    (Mode::Approval, false) => Mode::Working,
                    _ => return,
                };
                self.set_mode(next, now);
                self.touched = now;
            }
            LiveCue::Notice { level, text } => {
                self.activity = Activity::Notice {
                    level: *level,
                    text: text.clone(),
                };
                self.touched = now;
            }
            // The person is in control: what an interrupted action still reports is not shown.
            _ if !matches!(self.mode, Mode::Working | Mode::Approval) => {}
            LiveCue::Point {
                point,
                target,
                text,
                duration_ms,
            } => {
                self.touch(now);
                self.busy = false;
                self.acted = false;
                self.behind = false;
                self.activity = Activity::Pointing;
                self.fly_to((point.0 as f32, point.1 as f32), now, mouse);
                self.say(LabelText::Here(text.clone()), now);
                self.hold_until = now + *duration_ms as f64;
                self.frame_target(*target, now);
                self.target_until = self.hold_until;
            }
            LiveCue::Aim {
                action,
                point,
                target,
                name,
                behind,
            } => {
                self.touch(now);
                self.busy = true;
                self.hold_until = f64::MIN;
                self.behind = *behind;
                self.activity = Activity::Doing {
                    action: *action,
                    name: name.clone(),
                    behind: *behind,
                };
                if *behind {
                    self.acted = false;
                    self.take_away(now);
                    return;
                }
                self.acted = !matches!(action, LiveAction::Look | LiveAction::Wait);
                if let Some(p) = point {
                    self.fly_to((p.0 as f32, p.1 as f32), now, mouse);
                }
                match action {
                    LiveAction::Type => self.say(LabelText::Typing, now),
                    LiveAction::Click
                    | LiveAction::Hover
                    | LiveAction::Scroll
                    | LiveAction::Drag => self.say(LabelText::Pointer, now),
                    _ => {}
                }
                self.frame_target(*target, now);
            }
            LiveCue::Press { .. }
            | LiveCue::Drag { .. }
            | LiveCue::Scroll { .. }
            | LiveCue::Typing { .. }
            | LiveCue::Keys { .. }
                if self.behind =>
            {
                self.touch(now);
            }
            LiveCue::Press {
                point,
                button,
                clicks,
            } => {
                self.touch(now);
                self.acted = true;
                let p = (point.0 as f32, point.1 as f32);
                self.fly_to(p, now, mouse);
                self.settle_ms = self.settle_ms.min(80.0);
                self.pressed_at = now;
                for n in 0..(*clicks).clamp(1, PRESSES as u32) {
                    if self.presses.len() >= PRESSES {
                        self.presses.pop_front();
                    }
                    self.presses.push_back(Press {
                        x: p.0,
                        y: p.1,
                        button: *button,
                        at: now + n as f64 * 95.0,
                    });
                }
                self.say(LabelText::Pointer, now);
                self.target_until = self.target_until.min(now + TARGET_REST_MS);
            }
            LiveCue::Drag { path, duration_ms } => {
                self.touch(now);
                self.acted = true;
                let path: Vec<(f32, f32)> = path.iter().map(|p| (p.0 as f32, p.1 as f32)).collect();
                let Some(&first) = path.first() else {
                    return;
                };
                self.fly_to(first, now, mouse);
                self.settle_ms = 70.0;
                self.track = Some(Track {
                    path,
                    started: now,
                    length_ms: *duration_ms as f64,
                });
                self.say(LabelText::Pointer, now);
            }
            LiveCue::Scroll { point, dx, dy } => {
                self.touch(now);
                self.acted = true;
                if let Some(p) = point {
                    self.fly_to((p.0 as f32, p.1 as f32), now, mouse);
                }
                self.wheel = Some((dx.signum(), dy.signum(), now));
                self.say(LabelText::Pointer, now);
            }
            LiveCue::Typing { chars: _ } => {
                self.touch(now);
                self.acted = true;
                self.say(LabelText::Typing, now);
            }
            LiveCue::Keys { chord } => {
                self.touch(now);
                self.acted = true;
                self.say(LabelText::Keys(chord.clone()), now);
            }
            LiveCue::Done { action: _, ok: _ } => {
                self.busy = false;
                self.touched = now;
                self.target_until = self.target_until.min(now + TARGET_REST_MS);
            }
        }
    }

    fn enter_state(&mut self, state: EngineState, now: f64) {
        let next = match state {
            EngineState::Ready | EngineState::Busy => Mode::Working,
            EngineState::UserYielded => Mode::Paused,
            EngineState::HumanTakeover => Mode::HandedOver,
            EngineState::EmergencyStopped => Mode::Stopped,
        };
        if next == self.mode {
            // Said again (a refused call): show it again.
            self.mode_since = now;
            return;
        }
        let from_person = !matches!(self.mode, Mode::Working | Mode::Approval);
        self.set_mode(next, now);
        if next != Mode::Working {
            // What the AI said before is over; what it asks for now comes after this.
            self.activity = Activity::Thinking;
        }
        self.busy = false;
        if next == Mode::Working {
            if from_person {
                self.activity = Activity::Resumed;
                self.touched = now;
            }
        } else {
            // The person is in control: nothing may look as if the AI still were.
            self.take_away(now);
        }
    }

    /// Take away everything that says that the AI uses the screen.
    fn take_away(&mut self, now: f64) {
        self.track = None;
        self.wheel = None;
        self.presses.clear();
        self.pointer_alpha.go(0.0, 160.0, now);
        self.label_alpha.go(0.0, 120.0, now);
        self.target_alpha.go(0.0, 120.0, now);
        self.edges.go(0.0, 200.0, now);
    }

    /// How long the pill stays while the person is in control.
    fn shown_ms(&self) -> f64 {
        match self.mode {
            Mode::HandedOver if self.asks() => ASKED_MS,
            Mode::HandedOver => HANDED_OVER_MS,
            Mode::Stopped => STOPPED_MS,
            _ => PAUSED_MS,
        }
    }

    /// The AI has handed control over and said what for.
    fn asks(&self) -> bool {
        self.mode == Mode::HandedOver && matches!(self.activity, Activity::Notice { .. })
    }

    fn set_mode(&mut self, mode: Mode, now: f64) {
        self.mode = mode;
        self.mode_since = now;
    }

    fn touch(&mut self, now: f64) {
        self.touched = now;
        if self.mode == Mode::Approval {
            self.set_mode(Mode::Working, now);
        }
    }

    /// Put the frame around `target`, or take it away.
    fn frame_target(&mut self, target: Option<Rect>, now: f64) {
        match target {
            Some(rect) if rect.is_valid() => {
                if self.target != Some(rect) {
                    self.target = Some(rect);
                    self.target_alpha = Fade::at(0.0);
                }
                self.target_alpha.go(1.0, 110.0, now);
                self.target_until = f64::MAX;
            }
            _ => self.target_alpha.go(0.0, 160.0, now),
        }
    }

    fn say(&mut self, text: LabelText, now: f64) {
        self.label = text;
        self.label_alpha.go(1.0, 140.0, now);
    }

    fn fly_to(&mut self, goal: (f32, f32), now: f64, mouse: (f32, f32)) {
        self.track = None;
        if self.pointer_alpha.value(now) <= 0.01 {
            self.x = Spring::at(mouse.0);
            self.y = Spring::at(mouse.1);
        }
        self.pointer_alpha.go(1.0, 90.0, now);
        if self.goal != goal || self.settle_ms == 0.0 {
            let far = (goal.0 - self.x.value).hypot(goal.1 - self.y.value);
            // 130 ms for a short hop, 210 ms across a screen.
            self.settle_ms = 130.0 + (far / 12.0).min(80.0);
        }
        self.goal = goal;
        if self.options.calm {
            self.settle_ms = 0.0;
        }
    }

    /// The picture at `now`. `resume_in` is the time left until control returns to the AI by
    /// itself, and the whole wait, in milliseconds.
    pub fn frame(&mut self, now: f64, resume_in: Option<(f64, f64)>) -> Frame {
        let dt = (now - self.last_frame).clamp(0.0, 100.0) as f32;
        self.last_frame = now;
        if self.busy && now - self.touched > LOST_ACTION_MS {
            self.busy = false;
        }
        self.wheel = self.wheel.filter(|(_, _, at)| now - at < WHEEL_MS);
        let working = matches!(self.mode, Mode::Working | Mode::Approval);
        let quiet = now - self.touched;
        let lit = working
            && (self.busy
                || self.mode == Mode::Approval
                || now < self.hold_until
                || quiet < self.options.linger_ms);

        self.time_fades(now, lit, quiet);
        let shown = self.options.pointer;
        let pointer = self.pointer(now, dt, quiet).filter(|_| shown);
        let presses = self.press_views(now);
        let pulse = if self.options.calm || self.options.still {
            1.0
        } else {
            breathe(now, PULSE_MS)
        };
        let label = self.label_view(now, pulse);
        let target = self.target_view(now);
        let status = self.status_view(now, pulse, resume_in);
        let edges = self.edges.value(now) * self.wave(now, quiet, 0.26);

        let pace = self.pace(now, quiet, &pointer, &status, edges);
        let focus = (self.pointer_alpha.target() > 0.0).then_some(self.goal);
        Frame {
            pointer,
            presses,
            label,
            target,
            edges: if self.options.edges { edges } else { 0.0 },
            status,
            focus,
            pace,
        }
    }

    /// Start the fades whose time has come.
    fn time_fades(&mut self, now: f64, lit: bool, quiet: f64) {
        if !lit {
            self.pointer_alpha.go(0.0, 320.0, now);
            self.label_alpha.go(0.0, 200.0, now);
            self.target_alpha.go(0.0, 200.0, now);
            self.edges.go(0.0, 500.0, now);
        } else {
            let level = match (self.mode, self.acted) {
                (Mode::Approval, _) => 1.0,
                _ if self.behind => 0.0,
                (_, true) if quiet < BREATHE_FOR_MS => 1.0,
                (_, true) => 0.6,
                (_, false) => 0.45,
            };
            self.edges.go(level, 240.0, now);
            if !self.busy && quiet > LABEL_REST_MS && now >= self.hold_until {
                self.label_alpha.go(0.0, 240.0, now);
            }
        }
        if now >= self.target_until {
            self.target_alpha.go(0.0, 260.0, now);
        }
        if !self.busy && self.mode == Mode::Working {
            let keep = match self.activity {
                Activity::Pointing => self.hold_until - self.touched,
                Activity::Notice { .. } => NOTICE_MS,
                Activity::Resumed => 1_200.0,
                _ => THINKING_AFTER_MS,
            };
            if quiet > keep {
                self.activity = Activity::Thinking;
            }
        }
        let shown_for = now - self.mode_since;
        let status = match self.mode {
            Mode::Working | Mode::Approval => lit,
            _ => shown_for < self.shown_ms(),
        };
        let (to, length) = if status { (1.0, 180.0) } else { (0.0, 320.0) };
        self.status_alpha.go(to, length, now);
    }

    fn pointer(&mut self, now: f64, dt: f32, quiet: f64) -> Option<PointerView> {
        if let Some(track) = &self.track {
            self.goal = track.at(now);
        }
        let held = self.track.as_ref().is_some_and(|t| !t.over(now));
        let alpha = self.pointer_alpha.value(now);
        if alpha <= 0.0 {
            return None;
        }
        let settle = if self.options.calm {
            0.0
        } else {
            self.settle_ms
        };
        self.x.step(self.goal.0, settle, dt);
        self.y.step(self.goal.1, settle, dt);
        let off = (self.x.value - self.goal.0).hypot(self.y.value - self.goal.1);
        if off < 0.3 && self.x.velocity.hypot(self.y.velocity) < 0.01 {
            // Close enough that nobody sees the rest: stand on the pixel that is clicked.
            self.x = Spring::at(self.goal.0);
            self.y = Spring::at(self.goal.1);
        }
        let down = held || now - self.pressed_at < 90.0;
        self.size.step(if down { 0.84 } else { 1.0 }, 110.0, dt);
        let wheel = self.wheel.map(|(dx, dy, at)| {
            let age = now - at;
            WheelView {
                dx,
                dy,
                phase: ((age / 420.0).fract()) as f32,
                alpha: (1.0 - ((age - 360.0) / 280.0).clamp(0.0, 1.0)) as f32,
            }
        });
        Some(PointerView {
            x: self.x.value,
            y: self.y.value,
            alpha,
            size: self.size.value,
            vx: self.x.velocity,
            vy: self.y.velocity,
            halo: self.wave(now, quiet, 0.35),
            held,
            wheel,
        })
    }

    /// 1, breathing down by `depth` for a while after the last action, then half way.
    fn wave(&self, now: f64, quiet: f64, depth: f32) -> f32 {
        if self.options.calm {
            return 1.0;
        }
        if self.breathing(quiet) {
            1.0 - depth * (1.0 - breathe(now, PULSE_MS))
        } else {
            1.0 - depth * 0.5
        }
    }

    fn breathing(&self, quiet: f64) -> bool {
        !self.options.calm
            && !self.options.still
            && (self.busy || self.mode == Mode::Approval || quiet < BREATHE_FOR_MS)
    }

    fn press_views(&mut self, now: f64) -> [Option<PressView>; PRESSES] {
        while self.presses.front().is_some_and(|p| now - p.at >= PRESS_MS) {
            self.presses.pop_front();
        }
        let mut out = [None; PRESSES];
        if self.options.pointer {
            for (slot, press) in out.iter_mut().zip(&self.presses) {
                if now >= press.at {
                    *slot = Some(PressView {
                        x: press.x,
                        y: press.y,
                        age: ((now - press.at) / PRESS_MS) as f32,
                        button: press.button,
                    });
                }
            }
        }
        out
    }

    fn label_view(&self, now: f64, pulse: f32) -> Option<LabelView> {
        let alpha = self.label_alpha.value(now) * self.pointer_alpha.value(now);
        (self.options.pointer && alpha > 0.0).then(|| LabelView {
            x: self.x.value,
            y: self.y.value,
            text: self.label.clone(),
            alpha,
            pulse,
        })
    }

    fn target_view(&self, now: f64) -> Option<TargetView> {
        let alpha = self.target_alpha.value(now);
        match self.target {
            Some(rect) if self.options.pointer && alpha > 0.0 => Some(TargetView { rect, alpha }),
            _ => None,
        }
    }

    fn status_view(
        &self,
        now: f64,
        pulse: f32,
        resume_in: Option<(f64, f64)>,
    ) -> Option<StatusView> {
        let alpha = self.status_alpha.value(now);
        if !self.options.status || alpha <= 0.0 {
            return None;
        }
        let countdown = resume_in
            .filter(|_| self.mode == Mode::Paused)
            .map(|(left, whole)| {
                let part = (left / whole.max(1.0)).clamp(0.0, 1.0) as f32;
                ((left / 1000.0).ceil().max(0.0) as u32, part)
            });
        Some(StatusView {
            mode: self.mode,
            activity: self.activity.clone(),
            alpha,
            pulse,
            countdown,
        })
    }

    fn pace(
        &self,
        now: f64,
        quiet: f64,
        pointer: &Option<PointerView>,
        status: &Option<StatusView>,
        edges: f32,
    ) -> Pace {
        let fades = [
            self.pointer_alpha,
            self.label_alpha,
            self.target_alpha,
            self.edges,
            self.status_alpha,
        ];
        let flying = pointer
            .as_ref()
            .is_some_and(|p| (p.x, p.y) != self.goal || (self.size.value - 1.0).abs() > 0.004);
        // The frame goes soon: that moment must not be missed.
        let framed = self.target_alpha.target() > 0.0 && self.target_until - now < 400.0;
        if flying
            || framed
            || self.track.as_ref().is_some_and(|t| !t.over(now))
            || !self.presses.is_empty()
            || self.wheel.is_some()
            || fades.iter().any(|f| f.moving(now))
        {
            return Pace::Smooth;
        }
        if status.as_ref().is_some_and(|s| s.countdown.is_some()) {
            return Pace::Slow;
        }
        let visible = pointer.is_some() || edges > 0.0 || status.is_some();
        if !visible {
            return Pace::Rest(None);
        }
        let working = matches!(self.mode, Mode::Working | Mode::Approval);
        if working && self.breathing(quiet) {
            return Pace::Slow;
        }
        // The next moment at which something starts to fade.
        let next = match self.mode {
            Mode::Working | Mode::Approval if self.busy => self.touched + LOST_ACTION_MS,
            Mode::Working | Mode::Approval if now < self.hold_until => self.hold_until - 399.0,
            Mode::Working | Mode::Approval => self.touched + self.options.linger_ms,
            _ => self.mode_since + self.shown_ms(),
        };
        Pace::Rest(Some(next + 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOUSE: (f32, f32) = (100.0, 100.0);

    fn aim(x: i32, y: i32) -> LiveCue {
        LiveCue::Aim {
            action: LiveAction::Click,
            point: Some((x, y)),
            target: Some(Rect::new(x - 40, y - 12, x + 40, y + 12)),
            name: Some("Save".into()),
            behind: false,
        }
    }

    fn press(x: i32, y: i32) -> LiveCue {
        LiveCue::Press {
            point: (x, y),
            button: PointerButton::Left,
            clicks: 1,
        }
    }

    fn done() -> LiveCue {
        LiveCue::Done {
            action: LiveAction::Click,
            ok: true,
        }
    }

    fn state(state: EngineState) -> LiveCue {
        LiveCue::State {
            state,
            resumes_after_idle_sec: None,
        }
    }

    /// Run the scene at 60 frames per second and return the last frame.
    fn run(scene: &mut Scene, from: f64, to: f64) -> Frame {
        let mut now = from;
        let mut frame = scene.frame(now, None);
        while now < to {
            now = (now + 16.0).min(to);
            frame = scene.frame(now, None);
        }
        frame
    }

    /// Pointing something out: the frame and the words stay for the time that was asked for,
    /// also when that is longer than everything else stays, and nothing looks like an action.
    #[test]
    fn what_is_pointed_out_stays_and_then_goes() {
        let mut scene = Scene::new(Options {
            linger_ms: 2_000.0,
            ..Options::default()
        });
        let cue = LiveCue::Point {
            point: (600, 400),
            target: Some(Rect::new(560, 388, 640, 412)),
            text: Some("Click here to export".into()),
            duration_ms: 6_000,
        };
        scene.handle(&cue, 0.0, MOUSE);
        scene.frame(1.0, None);
        for at in [300.0, 3_000.0, 5_500.0] {
            let f = scene.frame(at, None);
            assert!(f.target.is_some_and(|t| t.alpha > 0.9), "{at}");
            let words = LabelText::Here(Some("Click here to export".into()));
            assert_eq!(f.label.unwrap().text, words, "{at}");
            assert_eq!(f.status.unwrap().activity, Activity::Pointing, "{at}");
            assert!(f.presses.iter().all(Option::is_none));
        }
        // Nothing is drawn again and again meanwhile, and the end is not missed.
        let calm = scene.frame(5_550.0, None).pace;
        assert!(matches!(calm, Pace::Slow | Pace::Rest(Some(_))), "{calm:?}");
        let mut now = 5_550.0;
        while now < 7_500.0 {
            now += 16.0;
            scene.frame(now, None);
        }
        let f = scene.frame(now, None);
        assert!(f.target.is_none() && f.label.is_none() && f.status.is_none());
        assert_eq!(f.pace, Pace::Rest(None));
    }

    /// The person is asked to do something and takes a while. The pill waits for them without
    /// drawing itself over and over.
    #[test]
    fn a_request_stays_on_the_screen_and_costs_nothing() {
        let mut scene = Scene::new(Options::default());
        let state = LiveCue::State {
            state: EngineState::HumanTakeover,
            resumes_after_idle_sec: None,
        };
        scene.handle(&state, 0.0, MOUSE);
        let ask = LiveCue::Notice {
            level: NoticeLevel::Attention,
            text: "Please sign in".into(),
        };
        scene.handle(&ask, 1.0, MOUSE);
        for at in [1_000.0, 60_000.0, 300_000.0] {
            for more in 0..40 {
                scene.frame(at + f64::from(more) * 16.0, None);
            }
            let f = scene.frame(at + 700.0, None);
            assert!(f.status.is_some_and(|s| s.alpha > 0.9), "{at}");
            assert!(
                matches!(f.pace, Pace::Rest(Some(t)) if t > at + 700.0),
                "{:?}",
                f.pace
            );
        }
    }

    #[test]
    fn nothing_is_drawn_before_the_first_cue_and_nothing_is_scheduled() {
        let mut scene = Scene::new(Options::default());
        let f = scene.frame(5_000.0, None);
        assert!(f.pointer.is_none() && f.label.is_none() && f.status.is_none());
        assert_eq!(f.edges, 0.0);
        assert_eq!(f.pace, Pace::Rest(None));
    }

    #[test]
    fn the_pointer_sets_off_from_the_mouse_and_lands_exactly_on_the_target() {
        let mut scene = Scene::new(Options::default());
        scene.handle(&aim(900, 500), 1_000.0, MOUSE);
        let first = scene.frame(1_000.0, None).pointer.unwrap_or(PointerView {
            x: 0.0,
            y: 0.0,
            alpha: 0.0,
            size: 1.0,
            vx: 0.0,
            vy: 0.0,
            halo: 0.0,
            held: false,
            wheel: None,
        });
        assert!(first.x <= 130.0, "still at the mouse: {}", first.x);

        let mid = run(&mut scene, 1_000.0, 1_060.0).pointer.unwrap();
        assert!(mid.x > 150.0 && mid.x < 890.0 && mid.vx > 0.0);

        let f = run(&mut scene, 1_060.0, 1_500.0);
        let p = f.pointer.unwrap();
        assert_eq!((p.x, p.y), (900.0, 500.0), "on the pixel, not next to it");
        assert_eq!(f.focus, Some((900.0, 500.0)));
        assert_eq!(f.label.unwrap().text, LabelText::Pointer);
        assert!(f.target.unwrap().alpha > 0.99);
        assert!(f.edges > 0.7);
    }

    /// The click does not wait for the drawing, so the drawing has to catch up quickly.
    #[test]
    fn a_click_that_goes_out_early_makes_the_pointer_hurry() {
        let arrival = |early: bool| {
            let mut scene = Scene::new(Options::default());
            scene.handle(&aim(1800, 1000), 0.0, MOUSE);
            if early {
                scene.handle(&press(1800, 1000), 10.0, MOUSE);
            }
            let mut now = 0.0;
            loop {
                now += 4.0;
                let p = scene.frame(now, None).pointer;
                if p.is_some_and(|p| (p.x - 1800.0).hypot(p.y - 1000.0) < 20.0) {
                    return now;
                }
                assert!(now < 1_000.0);
            }
        };
        let (early, calm) = (arrival(true), arrival(false));
        assert!(early <= 100.0, "{early} ms after a click");
        assert!(calm <= 250.0, "{calm} ms without one");
        assert!(early < calm);
    }

    #[test]
    fn a_click_shows_a_ring_at_the_point_even_while_the_pointer_is_on_its_way() {
        let mut scene = Scene::new(Options::default());
        scene.handle(&press(1500, 700), 0.0, MOUSE);
        let f = scene.frame(16.0, None);
        let ring = f.presses[0].unwrap();
        assert_eq!((ring.x, ring.y), (1500.0, 700.0));
        assert_eq!(f.pace, Pace::Smooth);
        let f = run(&mut scene, 16.0, 500.0);
        assert_eq!(f.presses, [None; 3]);

        // A double click: the second ring starts a little later.
        let double = LiveCue::Press {
            point: (1500, 700),
            button: PointerButton::Left,
            clicks: 2,
        };
        scene.handle(&double, 1_000.0, MOUSE);
        assert_eq!(scene.frame(1_010.0, None).presses[1], None);
        assert!(scene.frame(1_120.0, None).presses[1].is_some());
    }

    #[test]
    fn everything_fades_after_the_linger_time_and_then_costs_nothing() {
        let mut scene = Scene::new(Options::default());
        scene.handle(&aim(400, 400), 0.0, MOUSE);
        scene.handle(&press(400, 400), 20.0, MOUSE);
        scene.handle(&done(), 60.0, MOUSE);

        let f = run(&mut scene, 60.0, 1_000.0);
        assert_eq!(f.status.unwrap().activity, Activity::Thinking);
        assert!(f.label.is_some());
        assert_eq!(f.pace, Pace::Slow, "only the light breathes");

        let f = run(&mut scene, 1_000.0, 3_000.0);
        assert!(f.label.is_none(), "the label goes first");
        assert!(f.pointer.is_some());

        let f = run(&mut scene, 3_000.0, 9_000.0);
        assert!(matches!(f.pace, Pace::Rest(Some(t)) if t > 12_000.0 && t < 12_100.0));

        let f = run(&mut scene, 9_000.0, 13_000.0);
        assert!(f.pointer.is_none() && f.status.is_none() && f.edges == 0.0);
        assert_eq!(f.pace, Pace::Rest(None));
    }

    #[test]
    fn a_long_action_stays_visible_and_a_lost_one_does_not() {
        let mut scene = Scene::new(Options::default());
        scene.handle(&aim(400, 400), 0.0, MOUSE);
        let f = run(&mut scene, 0.0, 60_000.0);
        assert!(f.pointer.is_some());
        assert!(matches!(
            f.status.unwrap().activity,
            Activity::Doing {
                action: LiveAction::Click,
                ..
            }
        ));
        let f = run(&mut scene, 180_000.0, 200_000.0);
        assert!(f.pointer.is_none() && f.status.is_none());
    }

    /// The moment the person takes the mouse, nothing may suggest that the AI is in control.
    #[test]
    fn everything_amber_goes_when_the_person_takes_over() {
        for (engine, mode) in [
            (EngineState::UserYielded, Mode::Paused),
            (EngineState::HumanTakeover, Mode::HandedOver),
            (EngineState::EmergencyStopped, Mode::Stopped),
        ] {
            let mut scene = Scene::new(Options::default());
            scene.handle(&aim(400, 400), 0.0, MOUSE);
            run(&mut scene, 0.0, 400.0);
            scene.handle(&state(engine), 400.0, MOUSE);
            // What the interrupted action still reports changes nothing.
            scene.handle(&press(400, 400), 405.0, MOUSE);
            scene.handle(&done(), 410.0, MOUSE);
            let f = run(&mut scene, 410.0, 700.0);
            assert!(f.pointer.is_none() && f.label.is_none() && f.target.is_none());
            assert_eq!(f.presses, [None; 3]);
            assert_eq!(f.edges, 0.0);
            let status = f.status.unwrap();
            assert_eq!(status.mode, mode);
            assert!(status.alpha > 0.99);
        }
    }

    #[test]
    fn the_pill_of_a_pause_counts_down_and_control_coming_back_is_said() {
        let mut scene = Scene::new(Options::default());
        scene.handle(&aim(400, 400), 0.0, MOUSE);
        scene.handle(&state(EngineState::UserYielded), 100.0, MOUSE);
        run(&mut scene, 100.0, 500.0);
        let f = scene.frame(516.0, Some((7_400.0, 10_000.0)));
        assert_eq!(f.status.unwrap().countdown, Some((8, 0.74)));
        assert_eq!(f.pace, Pace::Slow);

        scene.handle(&state(EngineState::Ready), 9_000.0, MOUSE);
        let f = run(&mut scene, 9_000.0, 9_300.0);
        let status = f.status.unwrap();
        assert_eq!(status.mode, Mode::Working);
        assert_eq!(status.activity, Activity::Resumed);
        assert_eq!(status.countdown, None);
        let f = run(&mut scene, 9_300.0, 11_000.0);
        assert_eq!(f.status.unwrap().activity, Activity::Thinking);
    }

    #[test]
    fn an_approval_question_keeps_the_pill_until_it_is_answered() {
        let mut scene = Scene::new(Options::default());
        scene.handle(&aim(400, 400), 0.0, MOUSE);
        scene.handle(&LiveCue::Approval { waiting: true }, 50.0, MOUSE);
        scene.handle(&done(), 60.0, MOUSE);
        let f = run(&mut scene, 60.0, 90_000.0);
        assert_eq!(f.status.unwrap().mode, Mode::Approval);
        scene.handle(&LiveCue::Approval { waiting: false }, 90_000.0, MOUSE);
        assert_eq!(scene.mode(), Mode::Working);
        let f = run(&mut scene, 90_000.0, 104_000.0);
        assert!(f.status.is_none());
    }

    /// The pointer, the frame and the lit edges say that the screen is not the person's at the
    /// moment. While the AI works behind their window it is, so only the pill tells about it.
    #[test]
    fn work_in_the_background_is_only_told_by_the_pill() {
        let mut scene = Scene::new(Options::default());
        scene.handle(&aim(500, 300), 0.0, MOUSE);
        let front = run(&mut scene, 0.0, 300.0);
        assert!(front.pointer.is_some() && front.edges > 0.5);
        let behind = LiveCue::Aim {
            action: LiveAction::Click,
            point: Some((800, 400)),
            target: Some(Rect::new(760, 388, 840, 412)),
            name: Some("Save".into()),
            behind: true,
        };
        scene.handle(&behind, 300.0, MOUSE);
        scene.handle(&press(800, 400), 320.0, MOUSE);
        scene.handle(&LiveCue::Typing { chars: 3 }, 340.0, MOUSE);
        let frame = run(&mut scene, 300.0, 900.0);
        assert_eq!(
            (frame.pointer, frame.target, frame.label),
            (None, None, None)
        );
        assert!(frame.presses.iter().all(Option::is_none));
        assert_eq!(frame.edges, 0.0);
        let status = frame.status.unwrap();
        assert!(matches!(
            status.activity,
            Activity::Doing { behind: true, .. }
        ));
        // And back.
        scene.handle(&aim(500, 300), 900.0, MOUSE);
        let front = run(&mut scene, 900.0, 1_200.0);
        assert!(front.pointer.is_some() && front.edges > 0.5);
    }

    #[test]
    fn looking_at_the_screen_moves_nothing() {
        let mut scene = Scene::new(Options::default());
        let look = LiveCue::Aim {
            action: LiveAction::Look,
            point: None,
            target: None,
            name: None,
            behind: false,
        };
        scene.handle(&look, 0.0, MOUSE);
        let f = run(&mut scene, 0.0, 400.0);
        assert!(f.pointer.is_none() && f.label.is_none() && f.focus.is_none());
        assert!(f.edges > 0.2 && f.edges < 0.6, "{}", f.edges);
        assert!(f.status.is_some());
    }

    #[test]
    fn a_drag_follows_its_path_with_the_button_down() {
        let mut scene = Scene::new(Options::default());
        let drag = LiveCue::Drag {
            path: vec![(200, 200), (600, 200), (600, 600)],
            duration_ms: 800,
        };
        scene.handle(&drag, 0.0, (200.0, 200.0));
        let p = run(&mut scene, 0.0, 400.0).pointer.unwrap();
        assert!(p.held && p.size < 0.9);
        assert!(p.x > 520.0 && p.y < 260.0, "half way: {} {}", p.x, p.y);
        let p = run(&mut scene, 400.0, 1_200.0).pointer.unwrap();
        assert!(!p.held);
        assert!((p.x - 600.0).abs() < 0.5 && (p.y - 600.0).abs() < 0.5);
        assert!((p.size - 1.0).abs() < 0.01);
    }

    #[test]
    fn calm_mode_jumps_and_does_not_breathe() {
        let mut scene = Scene::new(Options {
            calm: true,
            ..Options::default()
        });
        scene.handle(&aim(900, 500), 0.0, MOUSE);
        let p = scene.frame(16.0, None).pointer.unwrap();
        assert_eq!((p.x, p.y), (900.0, 500.0));
        scene.handle(&done(), 20.0, MOUSE);
        let f = run(&mut scene, 20.0, 2_500.0);
        assert!(matches!(f.pace, Pace::Rest(Some(_))));
        assert_eq!(f.pointer.unwrap().halo, 1.0);
    }

    #[test]
    fn parts_that_are_switched_off_are_not_in_the_frame() {
        let mut scene = Scene::new(Options {
            pointer: false,
            edges: false,
            status: true,
            ..Options::default()
        });
        scene.handle(&aim(900, 500), 0.0, MOUSE);
        scene.handle(&press(900, 500), 10.0, MOUSE);
        let f = run(&mut scene, 10.0, 200.0);
        assert!(f.pointer.is_none() && f.label.is_none() && f.target.is_none());
        assert_eq!(f.presses, [None; 3]);
        assert_eq!(f.edges, 0.0);
        assert!(f.status.is_some());
    }

    #[test]
    fn keys_and_wheel_are_shown_for_a_moment() {
        let mut scene = Scene::new(Options::default());
        scene.handle(&aim(300, 300), 0.0, MOUSE);
        let keys = LiveCue::Keys {
            chord: "Ctrl + F".into(),
        };
        scene.handle(&keys, 100.0, MOUSE);
        let f = run(&mut scene, 100.0, 200.0);
        assert_eq!(f.label.unwrap().text, LabelText::Keys("Ctrl + F".into()));

        let scroll = LiveCue::Scroll {
            point: Some((300, 300)),
            dx: 0,
            dy: 5,
        };
        scene.handle(&scroll, 300.0, MOUSE);
        let w = scene.frame(310.0, None).pointer.unwrap().wheel.unwrap();
        assert_eq!((w.dx, w.dy), (0, 1));
        let f = run(&mut scene, 310.0, 1_200.0);
        assert!(f.pointer.unwrap().wheel.is_none());
    }

    /// The wheel can turn while no pointer is on the screen (a scroll without a place). Its
    /// sign has to run out all the same, or the screen is redrawn for ever.
    #[test]
    fn a_wheel_without_a_pointer_does_not_keep_the_screen_busy() {
        let mut scene = Scene::new(Options::default());
        let scroll = LiveCue::Scroll {
            point: None,
            dx: 0,
            dy: 1,
        };
        scene.handle(&scroll, 0.0, MOUSE);
        let done = LiveCue::Done {
            action: LiveAction::Scroll,
            ok: true,
        };
        scene.handle(&done, 10.0, MOUSE);
        assert_eq!(run(&mut scene, 10.0, 1_500.0).pace, Pace::Slow);
        assert_eq!(run(&mut scene, 1_500.0, 14_000.0).pace, Pace::Rest(None));
    }
}
