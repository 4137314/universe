//! Who else is left on a world: drawn once from its seed.

use serde::{Deserialize, Serialize};
use universe_core::Seed;

/// The world's scenario (spec §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scenario {
    /// Animals, ruins and traces only.
    Alone,
    /// A few factions hold outposts and trade.
    Survivors,
    /// Natives with their own languages and slow trust.
    Natives,
}

impl Scenario {
    /// Drawn from the seed: Alone 35 %, Survivors 40 %, Natives 25 %.
    #[must_use]
    pub fn of(seed: Seed) -> Scenario {
        match seed.derive("scenario").rng().next_f32() {
            k if k < 0.35 => Scenario::Alone,
            k if k < 0.75 => Scenario::Survivors,
            _ => Scenario::Natives,
        }
    }

    /// Whether factions, dialogue and trade are active.
    #[must_use]
    pub fn people(self) -> bool {
        self != Scenario::Alone
    }

    /// How many artefacts the ruins hold, relative to Survivors.
    #[must_use]
    pub fn artefacts(self) -> f32 {
        match self {
            Scenario::Alone => 2.0,
            Scenario::Survivors => 1.0,
            Scenario::Natives => 0.5,
        }
    }

    /// The survivor's first impression, for the news line.
    #[must_use]
    pub fn impression(self) -> &'static str {
        match self {
            Scenario::Alone => "No smoke, no lights, no voices. I may be alone here.",
            Scenario::Survivors => "Smoke on the horizon: someone else survived.",
            Scenario::Natives => "Voices in a language I do not know. This world is not empty.",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenarios_follow_the_weights() {
        let mut n = [0u32; 3];
        for s in 0..4000 {
            n[Scenario::of(Seed(s)) as usize] += 1;
        }
        let share = |k: usize| f64::from(n[k]) / 4000.0;
        assert!((share(0) - 0.35).abs() < 0.03, "{n:?}");
        assert!((share(1) - 0.40).abs() < 0.03, "{n:?}");
        assert!((share(2) - 0.25).abs() < 0.03, "{n:?}");
    }

    #[test]
    fn a_seed_keeps_its_scenario() {
        use Scenario::{Alone, Natives, Survivors};
        // Pinned: changing the draw would change every saved world's peers.
        let pinned: Vec<Scenario> = (0..6).map(|s| Scenario::of(Seed(s))).collect();
        assert_eq!(
            pinned,
            [Survivors, Alone, Natives, Natives, Survivors, Alone]
        );
    }

    #[test]
    fn only_alone_worlds_are_empty_of_people() {
        assert!(!Scenario::Alone.people());
        assert!(Scenario::Survivors.people() && Scenario::Natives.people());
        assert!(Scenario::Alone.artefacts() > Scenario::Survivors.artefacts());
        assert!(Scenario::Natives.artefacts() < Scenario::Survivors.artefacts());
    }

    #[test]
    fn alone_worlds_hold_more_artefacts() {
        let count = |seed: u64| {
            let w = crate::city::WorldParams::with_generation(Seed(seed), 2);
            let mut k = 0;
            for x in -300..300 {
                for z in -300..300 {
                    k += usize::from(w.artefact_at(x, z) != crate::voxel::Voxel::AIR);
                }
            }
            k
        };
        let alone = (0..64)
            .find(|&s| Scenario::of(Seed(s)) == Scenario::Alone)
            .unwrap();
        let natives = (0..64)
            .find(|&s| Scenario::of(Seed(s)) == Scenario::Natives)
            .unwrap();
        assert!(
            count(alone) > count(natives) * 2,
            "{} vs {}",
            count(alone),
            count(natives)
        );
    }
}
