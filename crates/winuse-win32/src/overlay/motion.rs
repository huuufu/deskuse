//! Movement and fading, as plain functions of time.

/// A value that is pulled to its target and never overshoots (a critically damped spring).
/// The step is the exact solution, so the path does not depend on the frame rate, and a new
/// target in mid-flight bends the path instead of restarting it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Spring {
    pub value: f32,
    pub velocity: f32,
}

impl Spring {
    pub fn at(value: f32) -> Self {
        Self {
            value,
            velocity: 0.0,
        }
    }

    /// Advance by `dt_ms`. `settle_ms` is about how long a move takes from rest to within two
    /// percent of the way.
    pub fn step(&mut self, target: f32, settle_ms: f32, dt_ms: f32) {
        if settle_ms <= 0.0 {
            *self = Self::at(target);
            return;
        }
        let omega = 5.83 / settle_ms;
        let x = self.value - target;
        let c = self.velocity + omega * x;
        let decay = (-omega * dt_ms).exp();
        self.value = target + (x + c * dt_ms) * decay;
        self.velocity = (self.velocity - omega * c * dt_ms) * decay;
    }
}

/// A fade between two values over a fixed time, quick at first and soft at the end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Fade {
    from: f32,
    to: f32,
    start_ms: f64,
    length_ms: f32,
}

impl Fade {
    pub const fn at(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start_ms: 0.0,
            length_ms: 0.0,
        }
    }

    pub fn value(&self, now_ms: f64) -> f32 {
        if self.length_ms <= 0.0 {
            return self.to;
        }
        let t = ((now_ms - self.start_ms) as f32 / self.length_ms).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * ease_out(t)
    }

    /// Head for `to` from wherever the fade is now. Asking for the same end again does not
    /// restart it.
    pub fn go(&mut self, to: f32, length_ms: f32, now_ms: f64) {
        if self.to == to {
            return;
        }
        *self = Self {
            from: self.value(now_ms),
            to,
            start_ms: now_ms,
            length_ms,
        };
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn moving(&self, now_ms: f64) -> bool {
        self.length_ms > 0.0
            && self.from != self.to
            && now_ms - self.start_ms < self.length_ms as f64
    }
}

/// Fast start, soft landing.
pub(crate) fn ease_out(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// A slow wave between 0 and 1 with the given period, starting at 1.
pub(crate) fn breathe(now_ms: f64, period_ms: f64) -> f32 {
    let phase = (now_ms / period_ms).fract() * std::f64::consts::TAU;
    (0.5 + 0.5 * phase.cos()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spring_arrives_on_time_without_overshoot_at_any_frame_rate() {
        let run = |dt: f32| {
            let mut s = Spring::at(0.0);
            let mut t = 0.0;
            let mut path = Vec::new();
            while t < 400.0 {
                s.step(1000.0, 160.0, dt);
                t += dt;
                assert!(s.value <= 1000.01, "overshoot at {t} ms: {}", s.value);
                path.push((t, s.value));
            }
            path
        };
        let fine = run(1.0);
        let coarse = run(16.0);
        let at =
            |p: &[(f32, f32)], ms: f32| p.iter().find(|(t, _)| *t >= ms).map(|(_, v)| *v).unwrap();
        assert!((at(&fine, 160.0) - at(&coarse, 160.0)).abs() < 1.0);
        assert!(at(&fine, 160.0) > 975.0);
        assert!(at(&fine, 400.0) > 999.9);
    }

    #[test]
    fn a_new_target_bends_the_path_and_keeps_the_speed() {
        let mut s = Spring::at(0.0);
        for _ in 0..5 {
            s.step(500.0, 160.0, 10.0);
        }
        let before = s;
        s.step(900.0, 160.0, 0.5);
        assert!((s.value - before.value).abs() < before.velocity * 1.2 + 1.0);
        assert!(s.velocity > before.velocity * 0.8);
    }

    #[test]
    fn a_fade_can_turn_around_halfway() {
        let mut f = Fade::at(0.0);
        assert_eq!(f.value(50.0), 0.0);
        assert!(!f.moving(50.0));
        f.go(1.0, 100.0, 100.0);
        assert!(f.moving(120.0));
        let half = f.value(130.0);
        assert!(half > 0.3 && half < 1.0);
        f.go(1.0, 100.0, 130.0);
        assert_eq!(f.value(130.0), half, "same end: nothing restarts");
        f.go(0.0, 100.0, 130.0);
        assert!((f.value(130.0) - half).abs() < 1e-6, "no jump");
        assert_eq!(f.value(240.0), 0.0);
        assert!(!f.moving(240.0));
        assert_eq!(f.target(), 0.0);
    }

    #[test]
    fn the_wave_starts_bright_and_repeats() {
        assert_eq!(breathe(0.0, 1600.0), 1.0);
        assert!(breathe(800.0, 1600.0) < 1e-6);
        assert!((breathe(1600.0 * 9.0, 1600.0) - 1.0).abs() < 1e-3);
    }
}
