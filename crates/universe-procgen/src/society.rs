//! Alien societies: factions, the player's standing with each, and a story
//! that unfolds from what the player does and from the factions' own
//! politics over time.
//!
//! Everything is deterministic from the seed plus the sequence of deeds and
//! ticks, so a saved world replays the same politics.

use universe_core::Seed;

use crate::biome::PlanetKind;
use crate::matter::Resource;

/// How a faction tends to behave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Temperament {
    /// Values trade; forgives slights for profit.
    Mercantile,
    /// Values knowledge; warms to those who learn its language.
    Scholarly,
    /// Values strength; respects fighters, quick to war.
    Militant,
}

/// A civilisation the player can deal with.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Faction {
    pub name: String,
    pub temperament: Temperament,
    /// Member of the interplanetary coalition.
    pub coalition: bool,
}

/// Standing bands, from worst to best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Enemy,
    Hostile,
    Neutral,
    Friendly,
    Allied,
    Honoured,
}

impl Rank {
    #[must_use]
    pub fn of(standing: f32) -> Rank {
        match standing {
            s if s < -50.0 => Rank::Enemy,
            s if s < -15.0 => Rank::Hostile,
            s if s < 25.0 => Rank::Neutral,
            s if s < 60.0 => Rank::Friendly,
            s if s < 85.0 => Rank::Allied,
            _ => Rank::Honoured,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Rank::Enemy => "enemy",
            Rank::Hostile => "hostile",
            Rank::Neutral => "neutral",
            Rank::Friendly => "friendly",
            Rank::Allied => "allied",
            Rank::Honoured => "honoured",
        }
    }
}

/// Something the player did that factions care about.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Deed {
    /// Sold goods worth `credits` to a faction.
    Trade { faction: usize, credits: f32 },
    /// Finished a job for a faction.
    Contract { faction: usize },
    /// Killed a member of a faction.
    Kill { faction: usize },
    /// Killed a member of `target` on a contract from `client`.
    Assassination { client: usize, target: usize },
    /// Learned another word of a faction's language.
    Learned { faction: usize },
}

/// The player's record, which decides their title.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct Record {
    pub traded: f32,
    pub contracts: u32,
    pub kills: u32,
    pub assassinations: u32,
    pub words: u32,
}

/// Work a faction offers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Job {
    /// Bring `kg` of a resource; pays `reward` credits.
    Deliver {
        faction: usize,
        resource: Resource,
        kg: f32,
        reward: f32,
    },
    /// Kill a member of `target`; pays `reward` credits.
    Eliminate {
        faction: usize,
        target: usize,
        reward: f32,
    },
}

impl Job {
    #[must_use]
    pub fn faction(&self) -> usize {
        match *self {
            Job::Deliver { faction, .. } | Job::Eliminate { faction, .. } => faction,
        }
    }

    #[must_use]
    pub fn reward(&self) -> f32 {
        match *self {
            Job::Deliver { reward, .. } | Job::Eliminate { reward, .. } => reward,
        }
    }
}

/// One line of the unfolding story.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    /// Game seconds since the world began.
    pub at: f64,
    pub text: String,
}

/// Commodity reference prices, credits per kg (credits track US dollars:
/// iron ore ~0.1, aluminium ~2.5, copper ~9, neon ~300 per kg).
#[must_use]
pub fn base_price(r: Resource) -> f32 {
    match r {
        Resource::Iron => 0.1,
        Resource::Silicon | Resource::Calcium => 2.0,
        Resource::Aluminium => 2.5,
        Resource::Magnesium => 3.0,
        Resource::Copper => 9.0,
        Resource::Carbon => 0.4,
        Resource::Water => 0.01,
        Resource::Neon => 300.0,
    }
}

/// How scarce a resource is on a kind of planet (multiplies its price).
#[must_use]
pub fn scarcity(kind: PlanetKind, r: Resource) -> f32 {
    match (kind, r) {
        // Dry worlds pay for water like fuel.
        (PlanetKind::Desert | PlanetKind::Volcanic, Resource::Water) => 200.0,
        (PlanetKind::Frozen, Resource::Water) => 0.2,
        (PlanetKind::Frozen | PlanetKind::Crystalline, Resource::Carbon) => 8.0,
        (PlanetKind::Jungle, Resource::Carbon)
        | (PlanetKind::Volcanic, Resource::Iron | Resource::Magnesium) => 0.5,
        (PlanetKind::Crystalline, Resource::Silicon) => 0.3,
        _ => 1.0,
    }
}

/// The politics of one world.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Society {
    pub factions: Vec<Faction>,
    /// The player's standing with each faction, `-100..=100`.
    pub standing: Vec<f32>,
    /// Feelings between factions, symmetric, `-100..=100`.
    pub relations: Vec<Vec<f32>>,
    /// Credits offered for the player's head, per faction.
    pub bounty: Vec<f32>,
    pub credits: f32,
    pub record: Record,
    pub chronicle: Vec<Entry>,
    /// Game seconds elapsed.
    pub clock: f64,
    seed: Seed,
}

/// Game seconds between political shifts.
const POLITICS_STEP: f64 = 600.0;

impl Society {
    /// Factions named by the caller (e.g. in their own language).
    #[must_use]
    pub fn generate(seed: Seed, names: &[String]) -> Self {
        let mut rng = seed.derive("society").rng();
        let factions: Vec<Faction> = names
            .iter()
            .map(|name| Faction {
                name: name.clone(),
                temperament: match rng.next_u64() % 3 {
                    0 => Temperament::Mercantile,
                    1 => Temperament::Scholarly,
                    _ => Temperament::Militant,
                },
                coalition: rng.next_f32() < 0.5,
            })
            .collect();
        let n = factions.len();
        let mut relations = vec![vec![100.0; n]; n];
        for (i, j) in (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j))) {
            let r = rng.range_f32(-40.0, 40.0);
            relations[i][j] = r;
            relations[j][i] = r;
        }
        Self {
            factions,
            standing: vec![0.0; n],
            relations,
            bounty: vec![0.0; n],
            credits: 250.0,
            record: Record::default(),
            chronicle: Vec::new(),
            clock: 0.0,
            seed,
        }
    }

    #[must_use]
    pub fn rank(&self, faction: usize) -> Rank {
        Rank::of(self.standing[faction])
    }

    /// Whether members of `faction` attack the player on sight.
    #[must_use]
    pub fn hostile(&self, faction: usize) -> bool {
        match self.rank(faction) {
            Rank::Enemy => true,
            Rank::Hostile => {
                self.factions[faction].temperament == Temperament::Militant
                    || self.bounty[faction] > 0.0
            }
            _ => false,
        }
    }

    /// Factions at war with each other (relations below -60).
    #[must_use]
    pub fn at_war(&self, a: usize, b: usize) -> bool {
        a != b && self.relations[a][b] < -60.0
    }

    /// The player's title, from what they have mostly done.
    #[must_use]
    pub fn title(&self) -> &'static str {
        let r = &self.record;
        let scores = [
            ("trader", r.traded / 200.0),
            ("mercenary", r.contracts as f32),
            (
                "assassin",
                r.assassinations as f32 * 2.0 + r.kills as f32 * 0.5,
            ),
            ("envoy", r.words as f32 / 4.0),
        ];
        scores
            .into_iter()
            .filter(|&(_, s)| s >= 1.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map_or("wanderer", |(t, _)| t)
    }

    /// Changes standing with a faction, reporting rank changes.
    fn adjust(&mut self, f: usize, delta: f32, news: &mut Vec<String>) {
        let before = self.rank(f);
        self.standing[f] = (self.standing[f] + delta).clamp(-100.0, 100.0);
        let after = self.rank(f);
        if after != before {
            news.push(format!(
                "The {} now regard you as {}.",
                self.factions[f].name,
                after.name()
            ));
        }
    }

    /// Applies a deed; returns the story lines it caused.
    pub fn deed(&mut self, deed: Deed) -> Vec<String> {
        let mut news = Vec::new();
        match deed {
            Deed::Trade { faction, credits } => {
                let k = if self.factions[faction].temperament == Temperament::Mercantile {
                    1.5
                } else {
                    1.0
                };
                self.record.traded += credits;
                self.adjust(faction, (credits / 50.0).min(4.0) * k, &mut news);
            }
            Deed::Contract { faction } => {
                self.record.contracts += 1;
                self.adjust(faction, 8.0, &mut news);
                for g in self.others(faction) {
                    let r = self.relations[faction][g];
                    if r > 40.0 {
                        self.adjust(g, 2.0, &mut news);
                    } else if r < -40.0 {
                        self.adjust(g, -4.0, &mut news);
                    }
                }
            }
            Deed::Kill { faction } => {
                self.record.kills += 1;
                self.killed(faction, &mut news);
            }
            Deed::Assassination { client, target } => {
                self.record.assassinations += 1;
                self.killed(target, &mut news);
                self.adjust(client, 10.0, &mut news);
            }
            Deed::Learned { faction } => {
                self.record.words += 1;
                let k = if self.factions[faction].temperament == Temperament::Scholarly {
                    2.0
                } else {
                    1.0
                };
                self.adjust(faction, k, &mut news);
            }
        }
        self.write(&news);
        news
    }

    fn others(&self, f: usize) -> Vec<usize> {
        (0..self.factions.len()).filter(|&g| g != f).collect()
    }

    /// A member of `f` died at the player's hand.
    fn killed(&mut self, f: usize, news: &mut Vec<String>) {
        // Killing those who were not hostile is murder, and murder has a price.
        if self.standing[f] > -15.0 {
            self.bounty[f] += 150.0;
            news.push(format!(
                "The {} post a bounty of {:.0} cr on your head.",
                self.factions[f].name, self.bounty[f]
            ));
        }
        self.adjust(f, -35.0, news);
        for g in self.others(f) {
            let r = self.relations[f][g];
            let allied = r > 40.0 || (self.factions[f].coalition && self.factions[g].coalition);
            if allied {
                self.adjust(g, -10.0, news);
            } else if r < -40.0 {
                self.adjust(g, 6.0, news);
            }
        }
    }

    fn write(&mut self, lines: &[String]) {
        let at = self.clock;
        self.chronicle.extend(lines.iter().map(|text| Entry {
            at,
            text: text.clone(),
        }));
    }

    /// Advances politics by `dt` game seconds; returns new story lines.
    pub fn tick(&mut self, dt: f64) -> Vec<String> {
        let steps =
            ((self.clock + dt) / POLITICS_STEP).floor() - (self.clock / POLITICS_STEP).floor();
        self.clock += dt;
        let mut news = Vec::new();
        for _ in 0..steps as u64 {
            self.shift(&mut news);
        }
        self.write(&news);
        news
    }

    /// One political step: feelings drift, wars start and end, grudges fade.
    fn shift(&mut self, news: &mut Vec<String>) {
        let mut rng = Seed(self.seed.0 ^ self.clock.to_bits())
            .derive("politics")
            .rng();
        let n = self.factions.len();
        for i in 0..n {
            for j in i + 1..n {
                let (a, b) = (&self.factions[i], &self.factions[j]);
                let mut bias = 0.0;
                if a.temperament == Temperament::Militant || b.temperament == Temperament::Militant
                {
                    bias -= 1.0;
                }
                if a.temperament == Temperament::Mercantile
                    && b.temperament == Temperament::Mercantile
                {
                    bias += 1.0;
                }
                if a.coalition && b.coalition {
                    bias += 1.0;
                }
                let was_war = self.at_war(i, j);
                let r =
                    (self.relations[i][j] + bias + rng.range_f32(-6.0, 6.0)).clamp(-100.0, 100.0);
                self.relations[i][j] = r;
                self.relations[j][i] = r;
                let (an, bn) = (&self.factions[i].name, &self.factions[j].name);
                if !was_war && self.at_war(i, j) {
                    news.push(format!("War: the {an} and the {bn} take up arms."));
                } else if was_war && r > -20.0 {
                    news.push(format!("The {an} and the {bn} sign a truce."));
                }
            }
        }
        for s in &mut self.standing {
            *s *= 0.99;
        }
        for b in &mut self.bounty {
            *b *= 0.98;
            if *b < 5.0 {
                *b = 0.0;
            }
        }
    }

    /// A job `faction` offers; `roll` varies it. Militant factions, and any
    /// faction at war, may ask for a killing; otherwise they want goods they
    /// value on this planet.
    #[must_use]
    pub fn offer_job(&self, faction: usize, kind: PlanetKind, roll: u64) -> Option<Job> {
        if self.rank(faction) <= Rank::Hostile {
            return None;
        }
        let mut rng = Seed(self.seed.0 ^ roll.wrapping_mul(0x9E37_79B9_7F4A_7C15))
            .derive("job")
            .rng();
        let enemies: Vec<usize> = self
            .others(faction)
            .into_iter()
            .filter(|&g| self.relations[faction][g] < -40.0)
            .collect();
        let warlike = self.factions[faction].temperament == Temperament::Militant
            || enemies.iter().any(|&g| self.at_war(faction, g));
        if warlike && !enemies.is_empty() && rng.next_f32() < 0.5 {
            let target = enemies[(rng.next_u64() % enemies.len() as u64) as usize];
            let hatred = -self.relations[faction][target];
            return Some(Job::Eliminate {
                faction,
                target,
                reward: (150.0 + 2.0 * hatred).round(),
            });
        }
        // Goods, weighted towards what is scarce on this planet.
        let weights: Vec<f32> = Resource::ALL
            .iter()
            .map(|&r| scarcity(kind, r).sqrt())
            .collect();
        let mut pick = rng.next_f32() * weights.iter().sum::<f32>();
        let mut resource = Resource::ALL[0];
        for (&r, &w) in Resource::ALL.iter().zip(&weights) {
            resource = r;
            if pick < w {
                break;
            }
            pick -= w;
        }
        // About 40 credits of goods: small amounts of precious things.
        let unit = base_price(resource) * scarcity(kind, resource);
        let kg = ((40.0 / unit).clamp(0.5, 10.0) * 10.0).round() / 10.0;
        let reward = (self.price(faction, kind, resource) * kg * 1.6 + 15.0).round();
        Some(Job::Deliver {
            faction,
            resource,
            kg,
            reward,
        })
    }

    /// What `faction` pays per kg of `r` on a `kind` planet, given standing.
    #[must_use]
    pub fn price(&self, faction: usize, kind: PlanetKind, r: Resource) -> f32 {
        if self.rank(faction) <= Rank::Hostile {
            return 0.0;
        }
        let trader = if self.factions[faction].temperament == Temperament::Mercantile {
            1.1
        } else {
            1.0
        };
        base_price(r) * scarcity(kind, r) * (1.0 + self.standing[faction] / 200.0) * trader
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp, reason = "exact copies are compared")]
mod tests {
    use super::*;

    fn society() -> Society {
        Society::generate(Seed(7), &["Ix".into(), "Vash".into(), "Zel".into()])
    }

    #[test]
    fn generation_is_seeded_and_neutral() {
        let a = society();
        assert_eq!(a, society());
        assert_eq!(a.factions.len(), 3);
        assert!(a.standing.iter().all(|&s| s == 0.0));
        assert!(a.credits > 0.0, "a little starting money");
        for i in 0..3 {
            for j in 0..3 {
                assert_eq!(a.relations[i][j], a.relations[j][i]);
            }
        }
        let other = Society::generate(Seed(8), &["Ix".into(), "Vash".into(), "Zel".into()]);
        assert_ne!(a.relations, other.relations);
    }

    #[test]
    fn who_attacks_on_sight() {
        let mut s = society();
        s.factions[0].temperament = Temperament::Militant;
        s.factions[1].temperament = Temperament::Mercantile;
        assert!(!s.hostile(0), "neutral warriors leave you be");
        s.standing[0] = -30.0;
        s.standing[1] = -30.0;
        assert!(s.hostile(0), "hostile warriors attack");
        assert!(!s.hostile(1), "hostile traders just refuse to deal");
        s.bounty[1] = 100.0;
        assert!(s.hostile(1), "a bounty makes anyone a hunter");
        s.bounty[1] = 0.0;
        s.standing[1] = -80.0;
        assert!(s.hostile(1), "enemies attack");
    }

    #[test]
    fn ranks_band_standing() {
        assert_eq!(Rank::of(-80.0), Rank::Enemy);
        assert_eq!(Rank::of(0.0), Rank::Neutral);
        assert_eq!(Rank::of(30.0), Rank::Friendly);
        assert_eq!(Rank::of(100.0), Rank::Honoured);
    }

    #[test]
    fn killing_angers_the_victims_and_pleases_their_enemies() {
        let mut s = society();
        s.relations[0][1] = -80.0;
        s.relations[1][0] = -80.0;
        let lines = s.deed(Deed::Kill { faction: 0 });
        assert!(s.standing[0] < -25.0);
        assert!(s.standing[1] > 0.0, "the enemy of my enemy");
        assert!(s.bounty[0] > 0.0, "murdering the peaceful earns a bounty");
        assert!(!lines.is_empty());
    }

    #[test]
    fn coalition_members_stand_together() {
        let mut s = society();
        s.factions[0].coalition = true;
        s.factions[2].coalition = true;
        s.relations = vec![vec![0.0; 3]; 3];
        s.deed(Deed::Kill { faction: 0 });
        assert!(s.standing[2] < 0.0, "the coalition hears of it");
        assert!(s.standing[1].abs() < 1e-6, "outsiders do not care");
    }

    #[test]
    fn standing_and_titles_follow_deeds() {
        let mut s = society();
        assert_eq!(s.title(), "wanderer");
        for _ in 0..20 {
            s.deed(Deed::Trade {
                faction: 1,
                credits: 100.0,
            });
        }
        assert_eq!(s.title(), "trader");
        assert!(s.rank(1) >= Rank::Friendly);
        assert!(s.standing.iter().all(|&x| (-100.0..=100.0).contains(&x)));
        for _ in 0..6 {
            s.deed(Deed::Assassination {
                client: 1,
                target: 2,
            });
        }
        assert_eq!(s.title(), "assassin");
        assert_eq!(s.rank(2), Rank::Enemy);
    }

    #[test]
    fn crossing_a_rank_is_news() {
        let mut s = society();
        let mut news = Vec::new();
        for _ in 0..4 {
            news.extend(s.deed(Deed::Contract { faction: 2 }));
        }
        assert!(
            news.iter()
                .any(|l| l.contains("Zel") && l.contains("friendly")),
            "{news:?}"
        );
    }

    #[test]
    fn politics_move_on_their_own() {
        let mut s = society();
        let before = s.relations.clone();
        let mut news = Vec::new();
        for _ in 0..2_000 {
            news.extend(s.tick(30.0));
        }
        assert_ne!(s.relations, before);
        assert!((s.clock - 60_000.0).abs() < 1e-6);
        // Over ~17 hours of game time something happens.
        assert!(!news.is_empty() && !s.chronicle.is_empty());
        // Deterministic.
        let mut t = society();
        for _ in 0..2_000 {
            t.tick(30.0);
        }
        assert_eq!(s, t);
    }

    #[test]
    fn jobs_ask_for_what_matters_here() {
        let mut s = society();
        for f in &mut s.factions {
            f.temperament = Temperament::Mercantile;
        }
        for roll in 0..20 {
            let Some(Job::Deliver {
                faction,
                resource,
                kg,
                reward,
            }) = s.offer_job(0, PlanetKind::Desert, roll)
            else {
                panic!("peaceful traders want goods");
            };
            assert_eq!(faction, 0);
            assert!((0.5..=10.0).contains(&kg), "{kg} kg is carryable");
            assert!(
                reward > s.price(0, PlanetKind::Desert, resource) * kg,
                "pays above market"
            );
        }
        // Water is what a desert world needs most.
        let wants_water = (0..20)
            .filter(|&r| {
                matches!(
                    s.offer_job(0, PlanetKind::Desert, r),
                    Some(Job::Deliver {
                        resource: Resource::Water,
                        ..
                    })
                )
            })
            .count();
        assert!(wants_water >= 5, "{wants_water}");
    }

    #[test]
    fn at_war_they_want_their_enemies_dead() {
        let mut s = society();
        s.relations[0][2] = -90.0;
        s.relations[2][0] = -90.0;
        let kills = (0..40)
            .filter_map(|r| s.offer_job(0, PlanetKind::Temperate, r))
            .filter(|j| matches!(j, Job::Eliminate { target: 2, .. }))
            .count();
        assert!(kills > 0);
        assert!(
            (0..40).all(|r| !matches!(
                s.offer_job(0, PlanetKind::Temperate, r),
                Some(Job::Eliminate { target: 1, .. })
            )),
            "only enemies"
        );
        s.standing[0] = -80.0;
        assert_eq!(
            s.offer_job(0, PlanetKind::Temperate, 1),
            None,
            "no work for enemies"
        );
    }

    #[test]
    fn prices_follow_scarcity_and_standing() {
        let mut s = society();
        let desert = s.price(0, PlanetKind::Desert, Resource::Water);
        let frozen = s.price(0, PlanetKind::Frozen, Resource::Water);
        assert!(desert > 100.0 * frozen);
        let neutral = s.price(0, PlanetKind::Temperate, Resource::Copper);
        s.standing[0] = 90.0;
        assert!(s.price(0, PlanetKind::Temperate, Resource::Copper) > neutral);
        s.standing[0] = -90.0;
        assert_eq!(
            s.price(0, PlanetKind::Temperate, Resource::Copper),
            0.0,
            "enemies do not trade"
        );
    }
}
