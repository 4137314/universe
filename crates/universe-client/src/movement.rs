//! Movement feel: acceleration, friction, coyote time and jump buffering.
//!
//! Pure functions on plain numbers, so the feel is tuned by tests, not by
//! guessing in game.

/// Horizontal acceleration on the ground and in the air, voxels/s².
const GROUND_ACCEL: f32 = 70.0;
const AIR_ACCEL: f32 = 14.0;
/// Seconds after leaving a ledge during which a jump still counts.
pub const COYOTE: f32 = 0.12;
/// Seconds a jump press is remembered before landing.
pub const BUFFER: f32 = 0.12;

/// Moves the horizontal velocity `v` towards `wish * speed`.
///
/// On the ground the change per frame is capped by `GROUND_ACCEL`, so
/// starting and stopping take a few frames instead of being instant; in the
/// air steering is weaker but momentum is kept.
#[must_use]
pub fn accelerate(v: [f32; 2], wish: [f32; 2], speed: f32, grounded: bool, dt: f32) -> [f32; 2] {
    let idle = wish[0] == 0.0 && wish[1] == 0.0;
    // In the air, momentum carries on unless the player steers.
    if idle && !grounded {
        return v;
    }
    let target = [wish[0] * speed, wish[1] * speed];
    let accel = if grounded { GROUND_ACCEL } else { AIR_ACCEL };
    let delta = [target[0] - v[0], target[1] - v[1]];
    let dist = delta[0].hypot(delta[1]);
    let step = accel * dt;
    if dist <= step {
        return target;
    }
    let k = step / dist;
    [v[0] + delta[0] * k, v[1] + delta[1] * k]
}

/// Timers that decide when a jump fires.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct JumpTimers {
    /// Seconds since the body last stood on something.
    pub since_ground: f32,
    /// Seconds since jump was last pressed (`f32::INFINITY` if never).
    pub since_press: f32,
}

impl JumpTimers {
    #[must_use]
    pub fn new() -> Self {
        Self {
            since_ground: f32::INFINITY,
            since_press: f32::INFINITY,
        }
    }

    /// Advances the timers; returns whether to jump this frame.
    pub fn tick(&mut self, dt: f32, grounded: bool, pressed: bool) -> bool {
        self.since_ground += dt;
        self.since_press += dt;
        if grounded {
            self.since_ground = 0.0;
        }
        if pressed {
            self.since_press = 0.0;
        }
        let jump = self.since_press <= BUFFER && self.since_ground <= COYOTE;
        if jump {
            self.since_ground = f32::INFINITY;
            self.since_press = f32::INFINITY;
        }
        jump
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn len(v: [f32; 2]) -> f32 {
        v[0].hypot(v[1])
    }

    #[test]
    fn ground_speed_builds_up_and_caps() {
        let mut v = [0.0, 0.0];
        v = accelerate(v, [1.0, 0.0], 4.5, true, DT);
        assert!(v[0] > 0.0 && v[0] < 4.5, "first frame {v:?}");
        for _ in 0..30 {
            v = accelerate(v, [1.0, 0.0], 4.5, true, DT);
        }
        assert!((v[0] - 4.5).abs() < 1e-4, "reaches walk speed: {v:?}");
        assert!(v[1].abs() < 1e-6);
    }

    #[test]
    fn letting_go_stops_quickly_on_ground_but_not_in_air() {
        let mut ground = [4.5, 0.0];
        let mut air = [4.5, 0.0];
        for _ in 0..10 {
            ground = accelerate(ground, [0.0, 0.0], 4.5, true, DT);
            air = accelerate(air, [0.0, 0.0], 4.5, false, DT);
        }
        assert!(len(ground) < 0.01, "ground stops in 1/6 s: {ground:?}");
        assert!(len(air) > 3.0, "air keeps momentum: {air:?}");
    }

    #[test]
    fn turning_never_exceeds_speed() {
        let mut v = [4.5, 0.0];
        for _ in 0..60 {
            v = accelerate(v, [0.0, 1.0], 4.5, true, DT);
            assert!(len(v) <= 4.5 + 1e-4);
        }
        assert!((v[1] - 4.5).abs() < 1e-4);
    }

    #[test]
    fn coyote_time_allows_late_jumps() {
        let mut t = JumpTimers::new();
        assert!(!t.tick(DT, true, false));
        // Walk off the ledge, press within the window.
        assert!(!t.tick(0.05, false, false));
        assert!(t.tick(0.05, false, true), "jump inside coyote time");
        // Once used, it cannot fire again mid-air.
        assert!(!t.tick(DT, false, true));
    }

    #[test]
    fn coyote_time_expires() {
        let mut t = JumpTimers::new();
        t.tick(DT, true, false);
        t.tick(COYOTE + 0.01, false, false);
        assert!(!t.tick(DT, false, true));
    }

    #[test]
    fn early_presses_are_buffered_until_landing() {
        let mut t = JumpTimers::new();
        assert!(!t.tick(DT, false, true), "pressed mid-air");
        assert!(!t.tick(0.05, false, false));
        assert!(t.tick(DT, true, false), "fires on landing");
        assert!(!t.tick(DT, true, false), "only once");
    }
}
