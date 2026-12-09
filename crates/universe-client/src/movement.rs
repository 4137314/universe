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

/// Seconds a pull-up over a ledge takes.
pub const MANTLE_TIME: f32 = 0.45;
/// Seconds a slide lasts.
pub const SLIDE_TIME: f32 = 0.8;
/// Speed at the start of a slide, voxels/s.
pub const SLIDE_SPEED: f32 = 11.0;

/// Body centre `t` (`0..=1`) of the way through a pull-up from `from` to
/// `to`: the body rises first, then rolls forward over the edge.
#[must_use]
pub fn mantle_path(from: [f64; 3], to: [f64; 3], t: f32) -> [f64; 3] {
    let smooth = |a: f32, b: f32| {
        let k = ((t - a) / (b - a)).clamp(0.0, 1.0);
        f64::from(k * k * (3.0 - 2.0 * k))
    };
    let (up, over) = (smooth(0.0, 0.6), smooth(0.4, 1.0));
    [
        from[0] + (to[0] - from[0]) * over,
        from[1] + (to[1] - from[1]) * up,
        from[2] + (to[2] - from[2]) * over,
    ]
}

/// Horizontal speed `t` seconds into a slide, ending at `end`.
#[must_use]
pub fn slide_speed(t: f32, end: f32) -> f32 {
    let k = (t / SLIDE_TIME).clamp(0.0, 1.0);
    // Friction bleeds speed fast at first, then eases into a run.
    end + (SLIDE_SPEED - end) * (1.0 - k) * (1.0 - k)
}

/// Head bob for `distance` walked at `pace` (0 standing, 1 sprinting):
/// (vertical offset, roll), one dip per footfall.
#[must_use]
pub fn head_bob(distance: f32, pace: f32) -> (f32, f32) {
    if pace <= 0.0 {
        return (0.0, 0.0);
    }
    // A footfall every 0.8 m: the head dips on each, sways once per stride.
    let step = distance * std::f32::consts::PI / 0.8;
    let pace = pace.min(1.0);
    (
        -0.045 * pace * step.sin().abs(),
        0.012 * pace * (step / 2.0).sin(),
    )
}

/// Seconds until a body `drop` voxels above the ground, falling at
/// `down` voxels/s, touches down under `gravity`.
#[must_use]
pub fn time_to_ground(drop: f32, down: f32, gravity: f32) -> f32 {
    if drop <= 0.0 {
        return 0.0;
    }
    if gravity <= f32::EPSILON {
        return if down > 0.0 {
            drop / down
        } else {
            f32::INFINITY
        };
    }
    (-down + (down * down + 2.0 * gravity * drop).sqrt()) / gravity
}

/// A move's velocity in the body's frame [right, up, forward] turned to the
/// world for a body facing `yaw` (forward is -Z at yaw 0).
#[must_use]
pub fn to_world(local: [f32; 3], yaw: f32) -> [f32; 3] {
    let (s, c) = yaw.sin_cos();
    // forward = (-sin, 0, -cos), right = (cos, 0, -sin)
    let [r, up, f] = local;
    [r * c - f * s, up, -r * s - f * c]
}

/// Exponential approach of `current` to `target` at `rate` per second:
/// frame-rate independent smoothing for camera effects.
#[must_use]
pub fn approach(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    target + (current - target) * (-rate * dt).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_bobs_only_when_moving_and_gently() {
        assert_eq!(head_bob(3.7, 0.0), (0.0, 0.0));
        let mut seen = (0.0f32, 0.0f32);
        for i in 0..200 {
            let (y, roll) = head_bob(i as f32 * 0.05, 1.0);
            assert!(y.abs() <= 0.06 && roll.abs() <= 0.02);
            seen = (seen.0.max(y.abs()), seen.1.max(roll.abs()));
        }
        assert!(seen.0 > 0.02 && seen.1 > 0.005, "{seen:?}");
    }

    #[test]
    fn smoothing_is_frame_rate_independent() {
        let mut a = 0.0;
        for _ in 0..60 {
            a = approach(a, 10.0, 5.0, 1.0 / 60.0);
        }
        let mut b = 0.0;
        for _ in 0..240 {
            b = approach(b, 10.0, 5.0, 1.0 / 240.0);
        }
        assert!((a - b).abs() < 1e-3, "{a} vs {b}");
        assert!((a - 10.0 * (1.0 - (-5.0f32).exp())).abs() < 1e-3);
    }

    #[test]
    #[allow(clippy::float_cmp, reason = "the ends are exact")]
    fn mantles_rise_then_roll_over() {
        let (from, to) = ([0.0, 1.0, 0.0], [1.0, 3.0, 0.0]);
        assert_eq!(mantle_path(from, to, 0.0), from);
        assert_eq!(mantle_path(from, to, 1.0), to);
        let mid = mantle_path(from, to, 0.6);
        assert!((mid[1] - 3.0).abs() < 1e-6, "up by 60%: {mid:?}");
        assert!(mid[0] < 0.5, "still mostly at the wall: {mid:?}");
        let mut last = from;
        for i in 1..=20 {
            let p = mantle_path(from, to, i as f32 / 20.0);
            assert!(p[1] >= last[1] - 1e-9 && p[0] >= last[0] - 1e-9, "monotone");
            last = p;
        }
    }

    #[test]
    fn slides_burst_then_bleed_off() {
        assert!(slide_speed(0.0, 4.5) > 10.0);
        assert!((slide_speed(SLIDE_TIME, 4.5) - 4.5).abs() < 1e-3);
        assert!(slide_speed(5.0, 4.5) <= 4.5 + 1e-3);
        let mut last = f32::INFINITY;
        for i in 0..=16 {
            let v = slide_speed(i as f32 * SLIDE_TIME / 16.0, 4.5);
            assert!(v <= last);
            last = v;
        }
    }

    #[test]
    fn time_to_ground_solves_the_fall() {
        assert!(time_to_ground(0.0, 3.0, 25.0).abs() < 1e-6);
        assert!((time_to_ground(5.0, 0.0, 10.0) - 1.0).abs() < 1e-5);
        assert!(time_to_ground(5.0, 10.0, 10.0) < 1.0, "already falling");
    }

    #[test]
    fn moves_turn_with_the_body() {
        let w = to_world([0.0, 2.0, 4.0], 0.0);
        assert!(
            (w[2] + 4.0).abs() < 1e-5 && (w[1] - 2.0).abs() < 1e-6,
            "forward is -Z: {w:?}"
        );
        let w = to_world([3.0, 0.0, 0.0], 0.0);
        assert!((w[0] - 3.0).abs() < 1e-5, "right is +X: {w:?}");
        let w = to_world([0.0, 0.0, 1.0], std::f32::consts::FRAC_PI_2);
        assert!((w[0] + 1.0).abs() < 1e-5, "turned left: {w:?}");
    }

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
