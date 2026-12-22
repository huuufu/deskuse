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
}

impl HandOnMouse {
    /// Take in one step. True when a person is moving the mouse on purpose; the count then
    /// starts again.
    pub fn step(&mut self, dx: i32, dy: i32, now_ms: f64) -> bool {
        let keep = (-(now_ms - self.at_ms).max(0.0) / MEMORY_MS).exp();
        let (dx, dy) = (f64::from(dx), f64::from(dy));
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
            ..Self::default()
        };
        true
    }
}

/// How close to a place, and how long after, a movement still counts as its echo.
const ECHO_PIXELS: i32 = 4;
const ECHO_MS: f64 = 1_000.0;
const PLACES: usize = 48;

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

    pub fn is_echo(&self, x: i32, y: i32, now_ms: f64) -> bool {
        self.places.iter().any(|&(px, py, at)| {
            now_ms - at <= ECHO_MS && (x - px).abs() <= ECHO_PIXELS && (y - py).abs() <= ECHO_PIXELS
        })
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
            if step > 0.0 && hand.step(step as i32, (step * 0.5) as i32, now) {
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
        // One large step (a remote client, or a slow report rate) counts at once.
        assert!(HandOnMouse::default().step(40, -3, 5.0));
    }

    #[test]
    fn a_shaking_desk_and_a_drifting_sensor_are_not_a_hand() {
        // Back and forth, 3 pixels each way, 25 times per second, for 20 seconds.
        let mut hand = HandOnMouse::default();
        for n in 0..500 {
            let dx = if n % 2 == 0 { 3 } else { -3 };
            assert!(!hand.step(dx, dx / 3, f64::from(n) * 40.0), "step {n}");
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
            assert!(!hand.step(dx, dy, f64::from(n)), "step {n}");
        }
        // A mouse that slides down a tilted desk, one pixel every 40 ms.
        assert_eq!(moving(25.0, 125.0, 20_000.0), None);
    }

    #[test]
    fn a_bump_is_forgotten() {
        let mut hand = HandOnMouse::default();
        assert!(!hand.step(9, 0, 0.0));
        assert!(!hand.step(9, 0, 900.0), "the first bump was long ago");
        assert!(hand.step(9, 0, 950.0));
        // The count starts again after a hit.
        assert!(!hand.step(9, 0, 951.0));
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
        assert!(!echoes.is_echo(100, 300, 5_000.0), "long ago");
        // Only the latest places are kept.
        for _ in 0..PLACES {
            echoes.placed(900, 900, 600.0);
        }
        assert!(!echoes.is_echo(100, 300, 610.0));
    }
}
