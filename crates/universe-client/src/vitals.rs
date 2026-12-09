//! Survival stats: health, suit energy and stamina.

use universe_procgen::moves::{STAMINA_DELAY, STAMINA_MAX, STAMINA_REGEN};

/// Most health and energy a player has.
pub const MAX: f32 = 100.0;
/// Sprinting drains energy at this rate (per second)...
const SPRINT_DRAIN: f32 = 18.0;
/// ...and it refills at this rate when not sprinting.
const ENERGY_REGEN: f32 = 12.0;
const HEALTH_REGEN: f32 = 1.5;
/// Lava burns through the suit at this rate.
const LAVA_DAMAGE: f32 = 35.0;
/// Landing faster than this (voxels/s) hurts, proportionally to the excess.
const SAFE_IMPACT: f32 = 15.0;
const IMPACT_DAMAGE: f32 = 5.0;

/// Health and energy, both in `0..=MAX`.
#[derive(bevy::prelude::Resource, Debug, Clone, Copy, PartialEq)]
pub struct Vitals {
    pub health: f32,
    pub energy: f32,
    /// Breath for moves (rolls, flips, strikes); not saved.
    pub stamina: f32,
    /// Seconds since stamina was last spent.
    pub rested: f32,
}

impl Default for Vitals {
    fn default() -> Self {
        Self {
            health: MAX,
            energy: MAX,
            stamina: STAMINA_MAX,
            rested: STAMINA_DELAY,
        }
    }
}

impl Vitals {
    /// Whether there is energy left to sprint.
    #[must_use]
    pub fn can_sprint(self) -> bool {
        self.energy > 0.0
    }

    /// Advances regeneration, sprint drain and lava damage by `dt` seconds.
    pub fn tick(&mut self, dt: f32, sprinting: bool, in_lava: bool) {
        self.energy += if sprinting {
            -SPRINT_DRAIN
        } else {
            ENERGY_REGEN
        } * dt;
        self.energy = self.energy.clamp(0.0, MAX);
        self.health += if in_lava { -LAVA_DAMAGE } else { HEALTH_REGEN } * dt;
        self.health = self.health.clamp(0.0, MAX);
    }

    /// Fall damage for a landing at `speed` voxels/s, times `factor` (a
    /// landing roll takes less).
    pub fn land_scaled(&mut self, speed: f32, factor: f32) {
        let excess = speed - SAFE_IMPACT;
        if excess > 0.0 {
            self.health = (self.health - excess * IMPACT_DAMAGE * factor).max(0.0);
        }
    }

    /// Spends stamina if there is enough; false (and nothing spent) if not.
    pub fn spend_stamina(&mut self, amount: f32) -> bool {
        if self.stamina < amount {
            return false;
        }
        if amount > 0.0 {
            self.stamina -= amount;
            self.rested = 0.0;
        }
        true
    }

    /// Catches breath: stamina returns once `STAMINA_DELAY` has passed.
    pub fn rest(&mut self, dt: f32) {
        let before = self.rested;
        self.rested += dt;
        let regen = (self.rested - before.max(STAMINA_DELAY)).max(0.0);
        self.stamina = (self.stamina + regen * STAMINA_REGEN).min(STAMINA_MAX);
    }

    /// Takes `amount` damage.
    pub fn hurt(&mut self, amount: f32) {
        self.health = (self.health - amount).clamp(0.0, MAX);
    }

    /// Spends suit energy if there is enough; false (and nothing spent) if not.
    pub fn spend(&mut self, energy: f32) -> bool {
        if self.energy < energy {
            return false;
        }
        self.energy -= energy;
        true
    }

    #[must_use]
    pub fn dead(self) -> bool {
        self.health <= 0.0
    }
}

/// The 8-point compass label for a yaw (radians, 0 = facing -Z = north).
#[must_use]
pub fn compass(yaw: f32) -> (&'static str, u32) {
    const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    // Bearing grows clockwise from north; yaw grows counter-clockwise.
    let bearing = (-yaw.to_degrees()).rem_euclid(360.0);
    let degrees = bearing.round() as u32 % 360;
    let point = ((bearing + 22.5) / 45.0) as usize % 8;
    (POINTS[point], degrees)
}

#[cfg(test)]
#[allow(clippy::float_cmp, reason = "clamped values are exact")]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_PI_2;
    use universe_procgen::moves::{LANDING_FACTOR, STAMINA_MAX};

    #[test]
    fn stamina_regens_after_delay() {
        let mut v = Vitals::default();
        assert!(v.spend_stamina(60.0));
        assert!(!v.spend_stamina(50.0), "only 40 left");
        v.rest(0.5);
        assert!((v.stamina - 40.0).abs() < 1e-3, "still resting");
        v.rest(0.5);
        assert!(v.stamina > 40.0);
        for _ in 0..100 {
            v.rest(0.1);
        }
        assert!((v.stamina - STAMINA_MAX).abs() < 1e-6);
    }

    #[test]
    fn landing_roll_cuts_fall_damage() {
        let (mut a, mut b) = (Vitals::default(), Vitals::default());
        a.land_scaled(SAFE_IMPACT + 10.0, 1.0);
        b.land_scaled(SAFE_IMPACT + 10.0, LANDING_FACTOR);
        let (da, db) = (MAX - a.health, MAX - b.health);
        assert!(
            da > 0.0 && (db - da * LANDING_FACTOR).abs() < 1e-3,
            "{da} {db}"
        );
    }

    #[test]
    fn sprinting_drains_then_regenerates() {
        let mut v = Vitals::default();
        v.tick(2.0, true, false);
        assert!((v.energy - (MAX - 2.0 * SPRINT_DRAIN)).abs() < 1e-3);
        v.tick(100.0, true, false);
        assert_eq!(v.energy, 0.0);
        assert!(!v.can_sprint());
        v.tick(1.0, false, false);
        assert!((v.energy - ENERGY_REGEN).abs() < 1e-3);
        v.tick(100.0, false, false);
        assert_eq!(v.energy, MAX);
    }

    #[test]
    fn lava_kills_and_health_regenerates_slowly() {
        let mut v = Vitals::default();
        v.tick(1.0, false, true);
        assert!(
            (v.health - (MAX - LAVA_DAMAGE)).abs() < 1e-3,
            "{}",
            v.health
        );
        v.tick(1.0, false, false);
        assert!((v.health - (MAX - LAVA_DAMAGE + HEALTH_REGEN)).abs() < 1e-3);
        v.tick(10.0, false, true);
        assert!(v.dead());
        assert_eq!(v.health, 0.0);
    }

    #[test]
    fn only_hard_landings_hurt() {
        let mut v = Vitals::default();
        v.land_scaled(SAFE_IMPACT, 1.0);
        assert_eq!(v.health, MAX);
        v.land_scaled(SAFE_IMPACT + 4.0, 1.0);
        assert!((v.health - (MAX - 4.0 * IMPACT_DAMAGE)).abs() < 1e-3);
        v.land_scaled(1000.0, 1.0);
        assert!(v.dead());
    }

    #[test]
    fn compass_points() {
        assert_eq!(compass(0.0), ("N", 0));
        // Yaw grows counter-clockwise seen from above: +90° faces west.
        assert_eq!(compass(FRAC_PI_2), ("W", 270));
        assert_eq!(compass(-FRAC_PI_2), ("E", 90));
        assert_eq!(compass(std::f32::consts::PI), ("S", 180));
        assert_eq!(compass(-FRAC_PI_2 / 2.0), ("NE", 45));
        assert_eq!(compass(4.0 * std::f32::consts::TAU), ("N", 0), "wraps");
    }

    #[test]
    fn hurting_and_spending() {
        let mut v = Vitals::default();
        v.hurt(30.0);
        assert_eq!(v.health, 70.0);
        v.hurt(500.0);
        assert_eq!(v.health, 0.0);
        assert!(v.spend(60.0));
        assert_eq!(v.energy, 40.0);
        assert!(!v.spend(50.0));
        assert_eq!(v.energy, 40.0, "a failed spend costs nothing");
    }
}
