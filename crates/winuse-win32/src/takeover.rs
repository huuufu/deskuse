//! Tells a person who reaches for the mouse from a desk that shakes, and from a remote
//! desktop client that repeats what this program did.
//!
//! Plain numbers in, a decision out: the mouse hook feeds it, and tests replay whole
//! movements.

/// The hand has to cover this many pixels...
const REACH: f64 = 12.0;
/// ...within about this time: older steps fade out.
const MEMORY_MS: f64 = 250.0;
/// The distance covered has to be this part of the way travelled. A hand goes somewhere; a
/// shaking desk and a restless sensor go back and forth.
const STRAIGHT: f64 = 0.4;
/// A step this long from a remote desktop client is a jump. One alone is no hand: the client
/// repeats now and then where the pointer was a while ago. A hand goes on within this time.
const JUMP: f64 = 24.0;
const GOES_ON_MS: f64 = 400.0;

/// Adds up the steps of the physical mouse.
///
/// A single step says little: a mouse that reports 1,000 times per second moves one to three
/// pixels per step, however determined the hand is.
#[derive(Debug, Default)]
pub(crate) struct HandOnMouse {
    x: f64,
    y: f64,
    path: f64,
    at_ms: f64,
    /// When the last jump came that has not counted.
    jumped_ms: Option<f64>,
    /// When the last two steps came.
    steps_ms: Option<(f64, f64)>,
}

impl HandOnMouse {
    /// Take in one step. True when a person is moving the mouse on purpose; the count then
    /// starts again. `remote`: it comes from a client that may repeat old positions.
    pub fn step(&mut self, dx: i32, dy: i32, now_ms: f64, remote: bool) -> bool {
        let (dx, dy) = (f64::from(dx), f64::from(dy));
        let before = self.steps_ms.map_or(f64::NEG_INFINITY, |(_, last)| last);
        self.steps_ms = Some((before, now_ms));
        let goes_on = self.jumped_ms.is_some_and(|at| now_ms - at <= GOES_ON_MS);
        if remote && !goes_on && dx.hypot(dy) >= JUMP {
            self.jumped_ms = Some(now_ms);
            return false;
        }
        let keep = (-(now_ms - self.at_ms).max(0.0) / MEMORY_MS).exp();
        self.at_ms = now_ms;
        self.x = self.x * keep + dx;
        self.y = self.y * keep + dy;
        self.path = self.path * keep + dx.hypot(dy);
        let covered = self.x.hypot(self.y);
        if covered < REACH || covered < self.path * STRAIGHT {
            return false;
        }
        *self = Self {
            at_ms: now_ms,
            steps_ms: self.steps_ms,
            ..Self::default()
        };
        true
    }

    /// Whether the mouse is in motion: more than one step, and none of them long ago.
    pub fn is_moving(&self, now_ms: f64) -> bool {
        self.steps_ms
            .is_some_and(|(before, _)| now_ms - before <= GOES_ON_MS)
    }
}

/// How close to a place, and how long after, a movement still counts as its echo. On a busy PC
/// a client has taken more than a second to answer.
const ECHO_PIXELS: i32 = 4;
const ECHO_MS: f64 = 5_000.0;
const PLACES: usize = 512;
/// An echo that would pull the pointer this far does not happen. Shorter ones do no harm, and a
/// hand that works close to such a place has to get there.
const PULL: f64 = 8.0;

/// The places where programs have put the pointer lately.
///
/// When a program moves the pointer of a remote desktop session, the client moves its own
/// pointer there too and reports that movement back as if a hand had made it. The report
/// arrives late, when the pointer may be somewhere else already, and is off by a pixel or two
/// when the client scales the picture.
#[derive(Debug)]
pub(crate) struct Echoes {
    places: [(i32, i32, f64); PLACES],
    next: usize,
}

impl Echoes {
    pub const fn new() -> Self {
        Self {
            places: [(0, 0, f64::NEG_INFINITY); PLACES],
            next: 0,
        }
    }

    /// A program put the pointer here.
    pub fn placed(&mut self, x: i32, y: i32, now_ms: f64) {
        self.places[self.next] = (x, y, now_ms);
        self.next = (self.next + 1) % PLACES;
    }

    /// Whether a movement by (`dx`, `dy`) would pull the pointer out of the AI's work. To be
    /// asked about an echo while no hand moves the mouse.
    pub fn pulls(dx: i32, dy: i32) -> bool {
        f64::from(dx).hypot(f64::from(dy)) >= PULL
    }

    pub fn is_echo(&self, x: i32, y: i32, now_ms: f64) -> bool {
        self.places.iter().any(|&(px, py, at)| {
            now_ms - at <= ECHO_MS && (x - px).abs() <= ECHO_PIXELS && (y - py).abs() <= ECHO_PIXELS
        })
    }
}

/// What a server does with the mouse at one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Act {
    Press,
    Release,
    /// One notch of the wheel.
    Notch,
}

/// What did not come where it belongs, and was kept from every program.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Lost {
    pub press: bool,
    pub release: bool,
    pub notches: usize,
}

/// Watches what the server sends for one place on its way there.
///
/// Windows moves the pointer first, and then takes the button to where the pointer is. In a
/// remote desktop session an echo can come in between, and the click goes to an old place.
#[derive(Debug)]
pub(crate) struct Aim {
    at: Option<(i32, i32)>,
    pub lost: Lost,
}

impl Aim {
    pub const NOTHING: Self = Self {
        at: None,
        lost: Lost {
            press: false,
            release: false,
            notches: 0,
        },
    };

    pub fn at(place: (i32, i32)) -> Self {
        Self {
            at: Some(place),
            ..Self::NOTHING
        }
    }

    /// Whether the pointer may go to this point now.
    pub fn lets_move(&self, x: i32, y: i32) -> bool {
        /// More than any rounding.
        const NEAR: i32 = 2;
        self.at
            .is_none_or(|(ax, ay)| (x - ax).abs() <= NEAR && (y - ay).abs() <= NEAR)
    }

    /// It comes at this point. False when no program may get it.
    pub fn lets_pass(&mut self, act: Act, x: i32, y: i32) -> bool {
        // A release goes with its press, which has not happened for anybody.
        let alone = act == Act::Release && self.lost.press;
        if self.at.is_none() || !alone && self.lets_move(x, y) {
            return true;
        }
        match act {
            Act::Press => self.lost.press = true,
            Act::Release => self.lost.release = true,
            Act::Notch => self.lost.notches += 1,
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Move at `speed` pixels per second with a mouse that reports `hertz` times per second,
    /// for `ms`; the time at which the movement counted, if it did.
    fn moving(speed: f64, hertz: f64, ms: f64) -> Option<f64> {
        let mut hand = HandOnMouse::default();
        let (mut sent, mut now) = (0.0f64, 0.0);
        while now < ms {
            now += 1_000.0 / hertz;
            // Whole pixels only, along a slope.
            let at = speed * now / 1_000.0;
            let step = (at - sent).floor();
            sent += step;
            if step > 0.0 && hand.step(step as i32, (step * 0.5) as i32, now, false) {
                return Some(now);
            }
        }
        None
    }

    /// 2.1.1 looked at single steps of 8 pixels or more, so a mouse with a high report rate
    /// never got the AI to let go unless it was thrown across the desk.
    #[test]
    fn a_hand_that_moves_the_mouse_is_noticed_at_every_report_rate() {
        for hertz in [60.0, 125.0, 500.0, 1_000.0, 4_000.0] {
            let normal = moving(400.0, hertz, 1_000.0).expect("a normal movement");
            assert!(normal < 60.0, "{hertz} Hz: noticed after {normal} ms");
            let slow = moving(90.0, hertz, 1_000.0).expect("a slow movement");
            assert!(slow < 260.0, "{hertz} Hz: noticed after {slow} ms");
        }
        // One large step of a mouse with a slow report rate counts at once.
        assert!(HandOnMouse::default().step(40, -3, 5.0, false));
    }

    /// The AI was interrupted although nobody was there: the client of a remote desktop session
    /// had repeated a position from seconds ago.
    #[test]
    fn one_jump_of_a_remote_client_is_not_a_hand() {
        let mut hand = HandOnMouse::default();
        assert!(!hand.step(300, 180, 0.0, true));
        assert!(!hand.step(-300, -180, 900.0, true), "another one, later");
        // A hand goes on, in small steps or in large ones.
        assert!(!hand.step(8, 2, 1_000.0, true));
        assert!(hand.step(8, 2, 1_016.0, true));
        assert!(!hand.step(60, 0, 5_000.0, true));
        assert!(hand.step(60, 0, 5_016.0, true));
        // Small steps count as they do on the PC itself.
        let mut hand = HandOnMouse::default();
        assert!(!hand.step(7, 0, 0.0, true));
        assert!(hand.step(7, 0, 16.0, true));
    }

    /// The person comes to a place where the AI was a moment ago, and clicks there.
    #[test]
    fn a_hand_gets_to_every_place() {
        let mut hand = HandOnMouse::default();
        assert!(!hand.is_moving(0.0));
        hand.step(90, 0, 1_000.0, true);
        assert!(!hand.is_moving(1_001.0), "one jump is not a movement");
        hand.step(60, 0, 1_016.0, true);
        assert!(hand.is_moving(1_032.0));
        assert!(!hand.is_moving(1_800.0), "it has come to rest");
        // Close to the place every step passes.
        assert!(!Echoes::pulls(-5, 4) && Echoes::pulls(150, 0) && Echoes::pulls(-6, 6));
    }

    /// One click in 40 went to the place of a click a tenth of a second before.
    #[test]
    fn what_comes_somewhere_else_is_kept_from_every_program() {
        let click = |down: (i32, i32), up: (i32, i32)| {
            let mut aim = Aim::at((422, 278));
            let passed = [
                aim.lets_pass(Act::Press, down.0, down.1),
                aim.lets_pass(Act::Release, up.0, up.1),
            ];
            (passed, aim.lost.press, aim.lost.release)
        };
        let (there, old) = ((422, 278), (999, 649));
        assert_eq!(click(there, (423, 277)), ([true, true], false, false));
        assert_eq!(click(old, there), ([false, false], true, true));
        assert_eq!(click(old, old), ([false, false], true, true));
        assert_eq!(click(there, old), ([true, false], false, true));

        let mut wheel = Aim::at(there);
        assert!(wheel.lets_pass(Act::Notch, there.0, there.1));
        assert!(!wheel.lets_pass(Act::Notch, old.0, old.1));
        assert!(!wheel.lets_pass(Act::Notch, old.0, old.1));
        assert_eq!(wheel.lost.notches, 2);
        // Nothing is being aimed at.
        let mut nothing = Aim::NOTHING;
        assert!(wheel.lets_move(there.0 - 1, there.1) && !wheel.lets_move(old.0, old.1));
        assert!(nothing.lets_move(old.0, old.1));
        assert!(nothing.lets_pass(Act::Press, 5, 5) && nothing.lets_pass(Act::Release, 9, 9));
    }

    #[test]
    fn a_shaking_desk_and_a_drifting_sensor_are_not_a_hand() {
        // Back and forth, 3 pixels each way, 25 times per second, for 20 seconds.
        let mut hand = HandOnMouse::default();
        for n in 0..500 {
            let dx = if n % 2 == 0 { 3 } else { -3 };
            let now = f64::from(n) * 40.0;
            assert!(!hand.step(dx, dx / 3, now, false), "step {n}");
        }
        // Random single pixels at 1,000 Hz (a small generator with a fixed start).
        let mut hand = HandOnMouse::default();
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        for n in 0..20_000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let dx = (seed % 3) as i32 - 1;
            let dy = ((seed >> 20) % 3) as i32 - 1;
            assert!(!hand.step(dx, dy, f64::from(n), false), "step {n}");
        }
        // A mouse that slides down a tilted desk, one pixel every 40 ms.
        assert_eq!(moving(25.0, 125.0, 20_000.0), None);
    }

    #[test]
    fn a_bump_is_forgotten() {
        let mut hand = HandOnMouse::default();
        assert!(!hand.step(9, 0, 0.0, false));
        assert!(
            !hand.step(9, 0, 900.0, false),
            "the first bump was long ago"
        );
        assert!(hand.step(9, 0, 950.0, false));
        // The count starts again after a hit.
        assert!(!hand.step(9, 0, 951.0, false));
    }

    #[test]
    fn the_echo_of_a_placed_pointer_is_not_a_hand() {
        let mut echoes = Echoes::new();
        assert!(!echoes.is_echo(0, 0, 0.0), "nothing was placed yet");
        // A drag: one place every 16 ms, and the client answers 200 ms later.
        for n in 0..40 {
            echoes.placed(100 + n * 9, 300 + n * 4, f64::from(n) * 16.0);
        }
        for n in 0..40 {
            let late = f64::from(n) * 16.0 + 200.0;
            assert!(echoes.is_echo(101 + n * 9, 299 + n * 4, late));
        }
        assert!(
            !echoes.is_echo(100 + 20 * 9, 420, 500.0),
            "next to the path"
        );
        assert!(!echoes.is_echo(100, 300, 9_000.0), "long ago");
        // Only the latest places are kept.
        for _ in 0..PLACES {
            echoes.placed(900, 900, 600.0);
        }
        assert!(!echoes.is_echo(100, 300, 610.0));
    }
}
