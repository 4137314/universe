//! Critically damped springs: secondary motion that settles without
//! wobbling (camera dips, head follow, weapon sway).

/// A value pulled toward a target with no overshoot.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spring {
    pub pos: f32,
    pub vel: f32,
}

impl Spring {
    /// Advances `dt` seconds toward `target` at stiffness `omega` (1/s):
    /// the exact critically damped solution, so any frame rate agrees.
    pub fn step(&mut self, target: f32, omega: f32, dt: f32) {
        let x = self.pos - target;
        let e = (-omega * dt).exp();
        let t = (self.vel + omega * x) * dt;
        self.vel = (self.vel - omega * t) * e;
        self.pos = target + (x + t) * e;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_without_overshoot() {
        let mut s = Spring::default();
        let mut peak: f32 = 0.0;
        for _ in 0..240 {
            s.step(1.0, 12.0, 1.0 / 120.0);
            peak = peak.max(s.pos);
        }
        assert!((s.pos - 1.0).abs() < 1e-3, "{s:?}");
        assert!(peak <= 1.0 + 1e-4, "overshoot {peak}");
    }

    #[test]
    fn spring_is_frame_rate_independent() {
        let (mut a, mut b) = (Spring::default(), Spring::default());
        for _ in 0..30 {
            a.step(1.0, 10.0, 1.0 / 60.0);
        }
        for _ in 0..120 {
            b.step(1.0, 10.0, 1.0 / 240.0);
        }
        assert!((a.pos - b.pos).abs() < 2e-3, "{a:?} {b:?}");
    }
}
