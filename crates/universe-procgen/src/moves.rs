//! Moves: dodges, flips, strikes and reactions. One table (`assets/moves.toml`)
//! gives their timings; a pure state machine decides which one starts.

use std::sync::OnceLock;

use serde::Deserialize;

/// Stamina pool of the survivor.
pub const STAMINA_MAX: f32 = 100.0;
/// Stamina regained per second, once resting.
pub const STAMINA_REGEN: f32 = 25.0;
/// Seconds without spending before stamina comes back.
pub const STAMINA_DELAY: f32 = 0.8;
/// How long an early press is kept, seconds.
pub const BUFFER: f32 = 0.15;
/// A dodge pressed this long before touching down is a landing roll.
pub const LANDING_WINDOW: f32 = 0.25;
/// Fall damage left after a landing roll.
pub const LANDING_FACTOR: f32 = 0.4;
/// A melee tap within this long after a hit continues the combo, seconds.
pub const COMBO_WINDOW: f32 = 0.5;
/// Holding melee this long starts charging a heavy strike, seconds.
pub const HEAVY_HOLD: f32 = 0.25;
/// Damage of the three combo hits.
pub const MELEE_DAMAGE: [f32; 3] = [15.0, 18.0, 25.0];
/// Reach of melee hits, metres.
pub const MELEE_REACH: f32 = 1.8;
/// Reach of a heavy strike, metres.
pub const HEAVY_REACH: f32 = 2.0;

/// A hostile alien's telegraphed blow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlienBlow {
    /// Seconds of visible wind-up before it lands.
    pub windup: f32,
    pub damage: f32,
}

/// The next blow of an alien with random state `rng` and body `size`
/// (1 = human-sized): 0.5 ± 0.15 s of wind-up, 10 damage per size.
#[must_use]
pub fn blow(rng: u64, size: f32) -> AlienBlow {
    let r = universe_core::splitmix64(rng);
    let k = (r >> 40) as f32 / (1u64 << 24) as f32;
    AlienBlow {
        windup: 0.35 + 0.3 * k,
        damage: 10.0 * size,
    }
}

/// A dodge that began at most this long before the blow landed reads it.
pub const PERFECT: f32 = 0.2;

/// Whether a dodge started `before` seconds ahead of a blow was perfect.
#[must_use]
pub fn perfect(before: f32) -> bool {
    (0.0..=PERFECT).contains(&before)
}

/// How long a blow of `damage` freezes the bodies: 40 ms plus 1 ms per
/// point, at most 90 ms.
#[must_use]
pub fn hitstop_for(damage: f32) -> f32 {
    ((40.0 + damage.max(0.0)) / 1000.0).min(0.09)
}

/// Whether a weapon can fire: rounds loaded (unless it has no magazine), its
/// cycle done, and the hands free (not reloading or swapping).
#[must_use]
pub fn can_fire(rounds: u16, magazine: u16, cycle_left: f32, busy: bool) -> bool {
    (magazine == 0 || rounds > 0) && cycle_left <= 0.0 && !busy
}

/// Athletic events besides moves themselves, for learning by doing.
pub const EVENTS: [&str; 4] = ["sprint_jump", "land_3m", "full_combo", "dodge_under_attack"];

/// Every move and reaction, in `act` order (1-based on the wire).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MoveId {
    Roll,
    DodgeLeft,
    DodgeRight,
    DodgeBack,
    FlipFront,
    FlipBack,
    FlipLeft,
    FlipRight,
    LandRoll,
    Vault,
    Melee1,
    Melee2,
    Melee3,
    HeavyCharge,
    HeavyRelease,
    Reload,
    Holster,
    Draw,
    HitFront,
    HitBack,
    Stagger,
    Knockdown,
    GetUp,
    Die,
    DieBack,
}

impl MoveId {
    pub const ALL: [MoveId; 25] = [
        MoveId::Roll,
        MoveId::DodgeLeft,
        MoveId::DodgeRight,
        MoveId::DodgeBack,
        MoveId::FlipFront,
        MoveId::FlipBack,
        MoveId::FlipLeft,
        MoveId::FlipRight,
        MoveId::LandRoll,
        MoveId::Vault,
        MoveId::Melee1,
        MoveId::Melee2,
        MoveId::Melee3,
        MoveId::HeavyCharge,
        MoveId::HeavyRelease,
        MoveId::Reload,
        MoveId::Holster,
        MoveId::Draw,
        MoveId::HitFront,
        MoveId::HitBack,
        MoveId::Stagger,
        MoveId::Knockdown,
        MoveId::GetUp,
        MoveId::Die,
        MoveId::DieBack,
    ];

    /// The id used in `moves.toml`, the clip name and learning events.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            MoveId::Roll => "roll",
            MoveId::DodgeLeft => "dodge_left",
            MoveId::DodgeRight => "dodge_right",
            MoveId::DodgeBack => "dodge_back",
            MoveId::FlipFront => "flip_front",
            MoveId::FlipBack => "flip_back",
            MoveId::FlipLeft => "flip_left",
            MoveId::FlipRight => "flip_right",
            MoveId::LandRoll => "land_roll",
            MoveId::Vault => "vault",
            MoveId::Melee1 => "melee_1",
            MoveId::Melee2 => "melee_2",
            MoveId::Melee3 => "melee_3",
            MoveId::HeavyCharge => "heavy_charge",
            MoveId::HeavyRelease => "heavy_release",
            MoveId::Reload => "reload",
            MoveId::Holster => "holster",
            MoveId::Draw => "draw",
            MoveId::HitFront => "hit_front",
            MoveId::HitBack => "hit_back",
            MoveId::Stagger => "stagger",
            MoveId::Knockdown => "knockdown",
            MoveId::GetUp => "get_up",
            MoveId::Die => "die",
            MoveId::DieBack => "die_back",
        }
    }

    /// Wire id: 1-based index in [`MoveId::ALL`]; 0 means no move.
    #[must_use]
    pub fn act(self) -> u8 {
        let i = MoveId::ALL.iter().position(|&m| m == self).unwrap_or(0);
        u8::try_from(i + 1).unwrap_or(0)
    }

    /// The move for a wire id; `None` for 0 or ids this build does not know.
    #[must_use]
    pub fn from_act(act: u8) -> Option<MoveId> {
        MoveId::ALL.get(usize::from(act).checked_sub(1)?).copied()
    }

    fn evasive(self) -> bool {
        matches!(
            self,
            MoveId::Roll
                | MoveId::DodgeLeft
                | MoveId::DodgeRight
                | MoveId::DodgeBack
                | MoveId::FlipFront
                | MoveId::FlipBack
                | MoveId::FlipLeft
                | MoveId::FlipRight
                | MoveId::LandRoll
        )
    }

    fn melee_step(self) -> Option<usize> {
        match self {
            MoveId::Melee1 => Some(0),
            MoveId::Melee2 => Some(1),
            MoveId::Melee3 => Some(2),
            _ => None,
        }
    }

    fn attack(self) -> bool {
        self.melee_step().is_some() || matches!(self, MoveId::HeavyCharge | MoveId::HeavyRelease)
    }
}

/// A move the player starts, or a reaction to being hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Move,
    Reaction,
}

/// One entry of `assets/moves.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveSpec {
    pub id: MoveId,
    pub kind: Kind,
    pub clip: String,
    pub duration: f32,
    /// Ground covered, metres.
    pub distance: f32,
    /// Apex above the start, metres (flips).
    pub height: f32,
    /// Invulnerable between these times, seconds.
    pub iframes: Option<[f32; 2]>,
    /// From this time another move may interrupt it, seconds.
    pub cancel: f32,
    pub stamina: f32,
    /// Knowledge node that unlocks it.
    pub node: Option<String>,
    /// Turns of [pitch, roll] the first-person camera follows.
    pub camera_roll: [f32; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    id: String,
    kind: Kind,
    clip: String,
    duration: f32,
    #[serde(default)]
    distance: f32,
    #[serde(default)]
    height: f32,
    iframes: Option<[f32; 2]>,
    cancel: f32,
    #[serde(default)]
    stamina: f32,
    node: Option<String>,
    #[serde(default)]
    camera_roll: [f32; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(rename = "move")]
    moves: Vec<Raw>,
}

/// All moves, indexed by [`MoveId`].
#[derive(Debug)]
pub struct MoveTable {
    specs: Vec<MoveSpec>,
}

impl MoveTable {
    /// The table embedded from `assets/moves.toml`.
    ///
    /// # Panics
    /// If the embedded table is malformed or misses a move (a test pins it).
    #[must_use]
    pub fn embedded() -> &'static MoveTable {
        static TABLE: OnceLock<MoveTable> = OnceLock::new();
        TABLE.get_or_init(|| {
            let file: File = toml::from_str(include_str!("../../../assets/moves.toml"))
                .expect("assets/moves.toml parses");
            let specs = MoveId::ALL
                .iter()
                .map(|&m| {
                    let r = file
                        .moves
                        .iter()
                        .find(|r| r.id == m.id())
                        .unwrap_or_else(|| panic!("moves.toml lacks {}", m.id()));
                    MoveSpec {
                        id: m,
                        kind: r.kind,
                        clip: r.clip.clone(),
                        duration: r.duration,
                        distance: r.distance,
                        height: r.height,
                        iframes: r.iframes,
                        cancel: r.cancel,
                        stamina: r.stamina,
                        node: r.node.clone(),
                        camera_roll: r.camera_roll,
                    }
                })
                .collect();
            assert_eq!(
                file.moves.len(),
                MoveId::ALL.len(),
                "moves.toml has extra entries"
            );
            MoveTable { specs }
        })
    }

    #[must_use]
    pub fn get(&self, m: MoveId) -> &MoveSpec {
        &self.specs[usize::from(m.act()) - 1]
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.specs.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }

    /// Every entry, in [`MoveId::ALL`] order.
    pub fn iter(&self) -> impl Iterator<Item = &MoveSpec> {
        self.specs.iter()
    }
}

/// Controls this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Input {
    /// Held direction in the body's frame: x right, y forward; zero if none.
    pub dir: [f32; 2],
    pub jump: bool,
    pub dodge: bool,
    pub melee_pressed: bool,
    pub melee_held: bool,
    pub melee_released: bool,
    pub reload: bool,
}

impl Input {
    fn acts(&self) -> bool {
        self.jump || self.dodge || self.melee_pressed || self.reload
    }
}

/// What the body can do right now.
#[allow(missing_debug_implementations, reason = "holds a closure")]
pub struct Ctx<'a> {
    pub grounded: bool,
    pub sprinting: bool,
    pub stamina: f32,
    pub dead: bool,
    /// Predicted time until touching down, when airborne.
    pub seconds_to_ground: Option<f32>,
    /// The planet's gravity, voxels/s².
    pub gravity: f32,
    /// Whether a knowledge node is known.
    pub knows: &'a dyn Fn(&str) -> bool,
}

/// A melee blow landing this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub damage: f32,
    pub reach: f32,
}

/// What a frame of moves does to the body and the world.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Effects {
    pub started: Option<MoveId>,
    /// New velocity in the body's frame [right, up, forward], m/s.
    pub velocity: Option<[f32; 3]>,
    pub invulnerable: bool,
    pub hit: Option<Hit>,
    /// Stamina spent this frame.
    pub stamina: f32,
    /// A jump that is just a jump (no flip).
    pub plain_jump: bool,
    /// Touched down rolling: fall damage is cut.
    pub landing_roll: bool,
}

/// What the player is doing, frame to frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MoveState {
    /// The running move and seconds into it.
    pub current: Option<(MoveId, f32)>,
    /// Combo hits done (0..=3).
    combo: u8,
    since_melee: f32,
    buffered: Option<(Input, f32)>,
    armed_roll: f32,
    held: f32,
    charge: f32,
    hit_done: bool,
    /// The one flip allowed per airtime is spent.
    air_flipped: bool,
    /// The death move has played; it does not start again while still dead.
    died: bool,
}

/// What an input asks for.
enum Want {
    Nothing,
    Move(MoveId),
    Jump(Option<MoveId>),
    ArmRoll,
}

impl MoveState {
    /// One frame of moves.
    pub fn step(&mut self, t: &MoveTable, input: &Input, ctx: &Ctx, dt: f32) -> Effects {
        let mut fx = Effects::default();
        if ctx.dead {
            // Death wins at once and plays out; it ends so the client respawns.
            let (m, e) = match self.current {
                Some((m, e)) if matches!(m, MoveId::Die | MoveId::DieBack) => (m, e + dt),
                _ if self.died => return fx,
                _ => (MoveId::Die, 0.0),
            };
            *self = MoveState {
                died: true,
                ..MoveState::default()
            };
            if e == 0.0 {
                fx.started = Some(m);
                self.current = Some((m, e));
            } else if e < t.get(m).duration {
                self.current = Some((m, e));
            }
            return fx;
        }
        self.died = false;
        if ctx.grounded {
            self.air_flipped = false;
        }
        self.armed_roll = (self.armed_roll - dt).max(0.0);
        if let Some((_, age)) = &mut self.buffered {
            *age += dt;
            if *age > BUFFER {
                self.buffered = None;
            }
        }
        self.advance(t, input, dt, &mut fx);
        if input.melee_pressed {
            self.held = 0.0;
        }
        if input.melee_held {
            self.held += dt;
        }
        if ctx.grounded {
            if self.armed_roll > 0.0 {
                self.armed_roll = 0.0;
                self.start(t, MoveId::LandRoll, ctx, &mut fx);
                fx.landing_roll = true;
                return fx;
            }
            self.armed_roll = 0.0;
        }
        if self.heavy(t, input, ctx, &mut fx) {
            return fx;
        }
        let fresh = input.acts();
        let pending = if fresh {
            Some(*input)
        } else {
            self.buffered.map(|(i, _)| i)
        };
        let Some(pending) = pending else {
            return fx;
        };
        let want = self.want(&pending, ctx);
        if self.may_start(t, &want) {
            self.buffered = None;
            self.act(t, want, ctx, &mut fx);
        } else if fresh {
            self.buffered = Some((*input, 0.0));
        }
        fx
    }

    /// Takes a hit: the reaction replaces any move.
    pub fn react(&mut self, t: &MoveTable, damage: f32, from_behind: bool, dead: bool) -> MoveId {
        // A body already falling dead keeps falling: blows do not restart it.
        if let Some((m @ (MoveId::Die | MoveId::DieBack), _)) = self.current {
            return m;
        }
        let m = match (dead, from_behind) {
            (true, false) => MoveId::Die,
            (true, true) => MoveId::DieBack,
            _ if damage >= 35.0 => MoveId::Knockdown,
            _ if damage >= 15.0 => MoveId::Stagger,
            (_, false) => MoveId::HitFront,
            (_, true) => MoveId::HitBack,
        };
        self.force(t, m);
        m
    }

    /// Starts `m` regardless of rules (reactions, weapon swaps).
    pub fn force(&mut self, _t: &MoveTable, m: MoveId) {
        self.current = Some((m, 0.0));
        self.buffered = None;
        self.hit_done = false;
        if !m.attack() {
            self.combo = 0;
        }
    }

    /// The charge of the heavy strike being released (0..=1).
    #[must_use]
    pub fn charge(&self) -> f32 {
        self.charge
    }

    fn advance(&mut self, t: &MoveTable, input: &Input, dt: f32, fx: &mut Effects) {
        let Some((m, elapsed)) = self.current else {
            self.since_melee += dt;
            return;
        };
        let spec = t.get(m);
        let e = elapsed + dt;
        self.current = Some((m, e));
        fx.invulnerable = spec.iframes.is_some_and(|[a, b]| e >= a && e < b);
        if !self.hit_done && e >= spec.duration * 0.5 {
            if let Some(step) = m.melee_step() {
                self.hit_done = true;
                fx.hit = Some(Hit {
                    damage: MELEE_DAMAGE[step],
                    reach: MELEE_REACH,
                });
            } else if m == MoveId::HeavyRelease {
                self.hit_done = true;
                fx.hit = Some(Hit {
                    damage: 20.0 + 25.0 * self.charge,
                    reach: HEAVY_REACH,
                });
            }
        }
        // The charge holds until released; the release frame starts the blow.
        let looping = m == MoveId::HeavyCharge && (input.melee_held || input.melee_released);
        if e >= spec.duration && !looping {
            self.current = None;
            fx.invulnerable = false;
            if m.attack() {
                self.since_melee = 0.0;
            }
            if m == MoveId::Knockdown {
                self.force(t, MoveId::GetUp);
                fx.started = Some(MoveId::GetUp);
            }
        }
    }

    /// Charging and releasing a heavy strike; true when it took the frame.
    fn heavy(&mut self, t: &MoveTable, input: &Input, ctx: &Ctx, fx: &mut Effects) -> bool {
        let charging = matches!(self.current, Some((MoveId::HeavyCharge, _)));
        if charging && !input.melee_held {
            self.charge =
                ((self.held - HEAVY_HOLD) / t.get(MoveId::HeavyCharge).duration).clamp(0.0, 1.0);
            self.current = None;
            self.start(t, MoveId::HeavyRelease, ctx, fx);
            return true;
        }
        let ready = input.melee_held && self.held >= HEAVY_HOLD && !charging;
        let releasing = matches!(self.current, Some((MoveId::HeavyRelease, _)));
        if ready && !releasing && self.may_start(t, &Want::Move(MoveId::HeavyCharge)) {
            self.start(t, MoveId::HeavyCharge, ctx, fx);
            return fx.started.is_some();
        }
        false
    }

    fn want(&self, input: &Input, ctx: &Ctx) -> Want {
        if input.dodge {
            if !ctx.grounded {
                let near = ctx.seconds_to_ground.is_some_and(|s| s <= LANDING_WINDOW);
                return match (near, (ctx.knows)("landing_roll")) {
                    (true, true) => Want::ArmRoll,
                    (true, false) => Want::Nothing,
                    _ if self.air_flipped => Want::Nothing,
                    _ if input.dir[0] < 0.0 => Want::Move(MoveId::FlipLeft),
                    _ => Want::Move(MoveId::FlipRight),
                };
            }
            let [x, y] = input.dir;
            return Want::Move(if x.abs() > y.abs() {
                if x < 0.0 {
                    MoveId::DodgeLeft
                } else {
                    MoveId::DodgeRight
                }
            } else if y < 0.0 {
                MoveId::DodgeBack
            } else {
                MoveId::Roll
            });
        }
        if input.jump {
            if !ctx.grounded {
                return Want::Nothing;
            }
            let y = input.dir[1];
            return Want::Jump(if y < -0.5 {
                Some(MoveId::FlipBack)
            } else if y > 0.5 && ctx.sprinting {
                Some(MoveId::FlipFront)
            } else {
                None
            });
        }
        if input.melee_pressed {
            let running = self.current.is_some_and(|(m, _)| m.melee_step().is_some());
            let next =
                if self.combo > 0 && self.combo < 3 && (running || self.since_melee < COMBO_WINDOW)
                {
                    self.combo
                } else {
                    0
                };
            return Want::Move([MoveId::Melee1, MoveId::Melee2, MoveId::Melee3][usize::from(next)]);
        }
        if input.reload {
            return Want::Move(MoveId::Reload);
        }
        Want::Nothing
    }

    /// A move is running and not yet cancellable: plain jumps wait for it.
    #[must_use]
    pub fn busy(&self, t: &MoveTable) -> bool {
        self.current.is_some_and(|(m, e)| e < t.get(m).cancel)
    }

    fn may_start(&self, t: &MoveTable, want: &Want) -> bool {
        let Some((m, e)) = self.current else {
            return true;
        };
        let new_attack = matches!(want, Want::Move(n) if n.attack());
        e >= t.get(m).cancel && !(m.evasive() && new_attack)
    }

    fn act(&mut self, t: &MoveTable, want: Want, ctx: &Ctx, fx: &mut Effects) {
        match want {
            Want::Nothing => {}
            Want::ArmRoll => self.armed_roll = LANDING_WINDOW,
            Want::Jump(flip) => {
                if let Some(m) = flip {
                    self.start(t, m, ctx, fx);
                }
                fx.plain_jump = fx.started.is_none();
            }
            Want::Move(m) => {
                let m = match m.melee_step() {
                    Some(step) if step > 0 && !Self::allowed(t, m, ctx) => MoveId::Melee1,
                    _ => m,
                };
                self.start(t, m, ctx, fx);
                if let (Some(_), Some(step)) = (fx.started, m.melee_step()) {
                    self.combo = u8::try_from(step + 1).unwrap_or(0);
                }
            }
        }
    }

    fn allowed(t: &MoveTable, m: MoveId, ctx: &Ctx) -> bool {
        let spec = t.get(m);
        spec.node.as_deref().is_none_or(|n| (ctx.knows)(n)) && spec.stamina <= ctx.stamina
    }

    /// Starts `m` if known and affordable, setting its effects.
    fn start(&mut self, t: &MoveTable, m: MoveId, ctx: &Ctx, fx: &mut Effects) {
        if !Self::allowed(t, m, ctx) {
            return;
        }
        let spec = t.get(m);
        self.force(t, m);
        self.air_flipped |= !ctx.grounded;
        fx.started = Some(m);
        fx.stamina += spec.stamina;
        if spec.distance > 0.0 || spec.height > 0.0 {
            let v = spec.distance / spec.duration;
            let up = (2.0 * ctx.gravity * spec.height).sqrt();
            fx.velocity = Some(match m {
                MoveId::DodgeLeft | MoveId::FlipLeft => [-v, up, 0.0],
                MoveId::DodgeRight | MoveId::FlipRight => [v, up, 0.0],
                MoveId::DodgeBack | MoveId::FlipBack => [0.0, up, -v],
                _ => [0.0, up, v],
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(_: &str) -> bool {
        true
    }

    fn ground(stamina: f32, knows: &dyn Fn(&str) -> bool) -> Ctx<'_> {
        Ctx {
            grounded: true,
            sprinting: false,
            stamina,
            dead: false,
            seconds_to_ground: None,
            gravity: 25.0,
            knows,
        }
    }

    fn press(f: impl FnOnce(&mut Input)) -> Input {
        let mut i = Input::default();
        f(&mut i);
        i
    }

    fn run(s: &mut MoveState, ctx: &Ctx, secs: f32) -> Vec<Effects> {
        let t = MoveTable::embedded();
        let mut out = Vec::new();
        let steps = (secs / 0.01).round() as usize;
        for _ in 0..steps {
            out.push(s.step(t, &Input::default(), ctx, 0.01));
        }
        out
    }

    #[test]
    fn blows_are_seeded_and_bounded() {
        for r in 0..500u64 {
            let b = blow(r, 1.2);
            assert_eq!(b, blow(r, 1.2));
            assert!((0.35..=0.65).contains(&b.windup), "{b:?}");
            assert!((b.damage - 12.0).abs() < 1e-5);
        }
        let windups: std::collections::BTreeSet<u32> = (0..50)
            .map(|r| (blow(r, 1.0).windup * 100.0) as u32)
            .collect();
        assert!(windups.len() > 10, "jittered");
    }

    #[test]
    fn perfect_window() {
        assert!(perfect(0.0) && perfect(0.15) && perfect(0.2));
        assert!(!perfect(0.25));
    }

    #[test]
    fn hitstop_scales_and_caps() {
        assert!((hitstop_for(10.0) - 0.05).abs() < 1e-6);
        assert!((hitstop_for(45.0) - 0.085).abs() < 1e-6);
        assert!((hitstop_for(200.0) - 0.09).abs() < 1e-6);
    }

    #[test]
    fn empty_magazine_blocks_fire() {
        assert!(can_fire(5, 15, 0.0, false));
        assert!(!can_fire(0, 15, 0.0, false), "empty");
        assert!(!can_fire(5, 15, 0.1, false), "cycling");
        assert!(!can_fire(5, 15, 0.0, true), "busy reloading or swapping");
        assert!(can_fire(0, 0, 0.0, false), "no magazine: energy weapons");
    }

    #[test]
    fn table_matches_the_enum() {
        let t = MoveTable::embedded();
        for m in MoveId::ALL {
            assert_eq!(t.get(m).id, m);
            assert_eq!(t.get(m).clip, m.id());
        }
        assert_eq!(t.len(), MoveId::ALL.len());
    }

    #[test]
    fn act_round_trips() {
        for m in MoveId::ALL {
            assert_eq!(MoveId::from_act(m.act()), Some(m));
        }
    }

    #[test]
    fn unknown_act_is_ignored() {
        assert_eq!(MoveId::from_act(0), None);
        assert_eq!(MoveId::from_act(200), None);
    }

    #[test]
    fn dodge_direction_picks_the_move() {
        let t = MoveTable::embedded();
        let cases = [
            ([0.0, 0.0], MoveId::Roll),
            ([0.0, 1.0], MoveId::Roll),
            ([-1.0, 0.0], MoveId::DodgeLeft),
            ([1.0, 0.0], MoveId::DodgeRight),
            ([0.0, -1.0], MoveId::DodgeBack),
        ];
        for (dir, want) in cases {
            let mut s = MoveState::default();
            let e = s.step(
                t,
                &press(|i| {
                    i.dodge = true;
                    i.dir = dir;
                }),
                &ground(100.0, &all),
                0.01,
            );
            assert_eq!(e.started, Some(want), "{dir:?}");
            assert!(e.velocity.is_some());
        }
        let mut s = MoveState::default();
        let mut air = ground(100.0, &all);
        air.grounded = false;
        let e = s.step(
            t,
            &press(|i| {
                i.dodge = true;
                i.dir = [-1.0, 0.0];
            }),
            &air,
            0.01,
        );
        assert_eq!(e.started, Some(MoveId::FlipLeft));
    }

    #[test]
    fn sprint_jump_flips_only_when_known() {
        let t = MoveTable::embedded();
        let jump = press(|i| {
            i.jump = true;
            i.dir = [0.0, 1.0];
        });
        let mut ctx = ground(100.0, &all);
        ctx.sprinting = true;
        let mut s = MoveState::default();
        let e = s.step(t, &jump, &ctx, 0.01);
        assert_eq!(e.started, Some(MoveId::FlipFront));
        let v = e.velocity.unwrap();
        assert!(v[1] > 0.0 && v[2] > 0.0, "{v:?}");
        let basics = |n: &str| n == "body_control";
        let mut ctx = ground(100.0, &basics);
        ctx.sprinting = true;
        let mut s = MoveState::default();
        let e = s.step(t, &jump, &ctx, 0.01);
        assert_eq!(e.started, None);
        assert!(e.plain_jump);
        let back = press(|i| {
            i.jump = true;
            i.dir = [0.0, -1.0];
        });
        let mut s = MoveState::default();
        assert_eq!(
            s.step(t, &back, &ground(100.0, &all), 0.01).started,
            Some(MoveId::FlipBack)
        );
        let mut s = MoveState::default();
        let e = s.step(t, &press(|i| i.jump = true), &ground(100.0, &all), 0.01);
        assert!(e.plain_jump && e.started.is_none());
    }

    #[test]
    fn buffered_input_starts_when_cancel_opens() {
        let t = MoveTable::embedded();
        let ctx = ground(100.0, &all);
        let mut s = MoveState::default();
        s.step(t, &press(|i| i.dodge = true), &ctx, 0.01); // roll, cancel at 0.5
        run(&mut s, &ctx, 0.4);
        // Pressed 0.1 s before the cancel window: kept, not started.
        let e = s.step(
            t,
            &press(|i| {
                i.dodge = true;
                i.dir = [1.0, 0.0];
            }),
            &ctx,
            0.01,
        );
        assert_eq!(e.started, None);
        let started: Vec<_> = run(&mut s, &ctx, 0.2)
            .into_iter()
            .filter_map(|e| e.started)
            .collect();
        assert_eq!(started, vec![MoveId::DodgeRight]);
        // Pressed too early (more than BUFFER before the window): dropped.
        let mut s = MoveState::default();
        s.step(t, &press(|i| i.dodge = true), &ctx, 0.01);
        run(&mut s, &ctx, 0.1);
        s.step(
            t,
            &press(|i| {
                i.dodge = true;
                i.dir = [1.0, 0.0];
            }),
            &ctx,
            0.01,
        );
        let started: Vec<_> = run(&mut s, &ctx, 0.6)
            .into_iter()
            .filter_map(|e| e.started)
            .collect();
        assert!(started.is_empty(), "{started:?}");
    }

    #[test]
    fn no_stamina_falls_back() {
        let t = MoveTable::embedded();
        let mut s = MoveState::default();
        let e = s.step(t, &press(|i| i.dodge = true), &ground(5.0, &all), 0.01);
        assert_eq!(e.started, None);
        assert!(e.stamina.abs() < f32::EPSILON);
        let e = s.step(t, &press(|i| i.dodge = true), &ground(20.0, &all), 0.01);
        assert_eq!(e.started, Some(MoveId::Roll));
        assert!((e.stamina - 20.0).abs() < 1e-6);
    }

    #[test]
    fn combo_cycles_and_resets() {
        let t = MoveTable::embedded();
        let ctx = ground(1000.0, &all);
        let mut s = MoveState::default();
        let tap = press(|i| {
            i.melee_pressed = true;
            i.melee_released = true;
        });
        let mut seen = Vec::new();
        for _ in 0..4 {
            if let Some(m) = s.step(t, &tap, &ctx, 0.01).started {
                seen.push(m);
            }
            for e in run(&mut s, &ctx, 0.6) {
                seen.extend(e.started);
            }
        }
        assert_eq!(
            seen,
            vec![
                MoveId::Melee1,
                MoveId::Melee2,
                MoveId::Melee3,
                MoveId::Melee1
            ]
        );
        // A pause longer than the combo window starts over.
        let mut s = MoveState::default();
        s.step(t, &tap, &ctx, 0.01);
        run(&mut s, &ctx, 0.35 + 0.6);
        assert_eq!(s.step(t, &tap, &ctx, 0.01).started, Some(MoveId::Melee1));
        // Combo unknown: the second tap is a first hit again.
        let basics = |n: &str| n == "body_control";
        let ctx = ground(1000.0, &basics);
        let mut s = MoveState::default();
        s.step(t, &tap, &ctx, 0.01);
        run(&mut s, &ctx, 0.3);
        assert_eq!(s.step(t, &tap, &ctx, 0.01).started, Some(MoveId::Melee1));
    }

    #[test]
    fn heavy_charge_scales_damage() {
        let t = MoveTable::embedded();
        let ctx = ground(1000.0, &all);
        let hold = press(|i| {
            i.melee_pressed = true;
            i.melee_held = true;
        });
        let keep = press(|i| i.melee_held = true);
        let release = press(|i| i.melee_released = true);
        let damage = |secs: f32| {
            let mut s = MoveState::default();
            let mut started = vec![];
            started.extend(s.step(t, &hold, &ctx, 0.01).started);
            for _ in 0..(secs / 0.01) as usize {
                started.extend(s.step(t, &keep, &ctx, 0.01).started);
            }
            started.extend(s.step(t, &release, &ctx, 0.01).started);
            let mut hit = None;
            for e in run(&mut s, &ctx, 1.0) {
                hit = hit.or(e.hit);
            }
            (started, hit.map(|h| h.damage))
        };
        let (started, half) = damage(0.6);
        assert!(
            started.contains(&MoveId::HeavyCharge) && started.contains(&MoveId::HeavyRelease),
            "{started:?}"
        );
        let (_, full) = damage(2.0);
        assert!((full.unwrap() - 45.0).abs() < 1e-3, "{full:?}");
        assert!(half.unwrap() < full.unwrap() && half.unwrap() > 20.0);
    }

    #[test]
    fn iframes_follow_the_table() {
        let t = MoveTable::embedded();
        let ctx = ground(100.0, &all);
        let mut s = MoveState::default();
        let first = s.step(t, &press(|i| i.dodge = true), &ctx, 0.01);
        let rest = run(&mut s, &ctx, 0.7);
        let inv: Vec<bool> = std::iter::once(first)
            .chain(rest)
            .map(|e| e.invulnerable)
            .collect();
        assert!(!inv[0], "not from the very first frame");
        assert!(inv[10] && inv[30]);
        assert!(!inv[50]);
    }

    #[test]
    fn hit_fires_once_mid_swing() {
        let t = MoveTable::embedded();
        let ctx = ground(100.0, &all);
        let mut s = MoveState::default();
        let tap = press(|i| {
            i.melee_pressed = true;
            i.melee_released = true;
        });
        let mut hits: Vec<Hit> = s.step(t, &tap, &ctx, 0.01).hit.into_iter().collect();
        hits.extend(run(&mut s, &ctx, 0.5).into_iter().filter_map(|e| e.hit));
        assert_eq!(hits.len(), 1);
        assert!((hits[0].damage - 15.0).abs() < 1e-6);
    }

    #[test]
    fn death_interrupts_any_move() {
        let t = MoveTable::embedded();
        let mut s = MoveState::default();
        s.step(t, &press(|i| i.dodge = true), &ground(100.0, &all), 0.01);
        let mut dead = ground(100.0, &all);
        dead.dead = true;
        let e = s.step(t, &press(|i| i.dodge = true), &dead, 0.01);
        assert_eq!(e.started, Some(MoveId::Die));
        assert!(!e.invulnerable);
        let mut s = MoveState::default();
        s.step(t, &press(|i| i.dodge = true), &ground(100.0, &all), 0.01);
        assert_eq!(s.react(t, 5.0, true, true), MoveId::DieBack);
        assert_eq!(s.current.map(|c| c.0), Some(MoveId::DieBack));
    }

    #[test]
    fn jump_waits_for_the_cancel_window() {
        let t = MoveTable::embedded();
        let cancel = t.get(MoveId::Roll).cancel;
        let ctx = ground(100.0, &all);
        let mut s = MoveState::default();
        s.step(t, &press(|i| i.dodge = true), &ctx, 0.01);
        run(&mut s, &ctx, cancel - 0.1);
        assert!(s.busy(t));
        let e = s.step(t, &press(|i| i.jump = true), &ctx, 0.01);
        assert!(!e.plain_jump, "no jump inside the cancel window");
        let later = run(&mut s, &ctx, 0.12);
        assert!(
            later.iter().any(|e| e.plain_jump),
            "the buffered jump replays"
        );
        // Back + jump buffered during a roll becomes the backflip.
        let mut s = MoveState::default();
        s.step(t, &press(|i| i.dodge = true), &ctx, 0.01);
        run(&mut s, &ctx, cancel - 0.1);
        let back = press(|i| {
            i.jump = true;
            i.dir = [0.0, -1.0];
        });
        s.step(t, &back, &ctx, 0.01);
        let later = run(&mut s, &ctx, 0.12);
        assert!(later.iter().any(|e| e.started == Some(MoveId::FlipBack)));
    }

    #[test]
    fn one_air_flip_per_airtime() {
        let t = MoveTable::embedded();
        let mut air = ground(100.0, &all);
        air.grounded = false;
        let dodge = press(|i| i.dodge = true);
        let mut s = MoveState::default();
        assert_eq!(
            s.step(t, &dodge, &air, 0.01).started,
            Some(MoveId::FlipRight)
        );
        run(&mut s, &air, t.get(MoveId::FlipRight).duration + 0.05);
        assert_eq!(
            s.step(t, &dodge, &air, 0.01).started,
            None,
            "no second air flip"
        );
        s.step(t, &Input::default(), &ground(100.0, &all), 0.01);
        assert_eq!(
            s.step(t, &dodge, &air, 0.01).started,
            Some(MoveId::FlipRight)
        );
    }

    #[test]
    fn death_plays_out_before_respawn() {
        let t = MoveTable::embedded();
        let mut dead = ground(100.0, &all);
        dead.dead = true;
        let mut s = MoveState::default();
        s.react(t, 5.0, true, true);
        let d = t.get(MoveId::DieBack).duration;
        let mut seen = Vec::new();
        for _ in 0..((d + 0.1) / 0.01) as usize {
            s.step(t, &press(|i| i.dodge = true), &dead, 0.01);
            seen.push(s.current.map(|c| c.0));
        }
        assert!(
            seen[..(d / 0.01) as usize - 2]
                .iter()
                .all(|m| *m == Some(MoveId::DieBack))
        );
        assert_eq!(
            seen.last().copied().flatten(),
            None,
            "ends so the client can respawn"
        );
        // Blows on a body already dying do not restart its fall.
        let mut s = MoveState::default();
        s.react(t, 5.0, false, true);
        run(&mut s, &dead, 0.6);
        assert_eq!(s.react(t, 5.0, true, true), MoveId::Die);
        let (_, e) = s.current.unwrap();
        assert!(e > 0.5, "the death keeps its time: {e}");
    }

    #[test]
    fn landing_roll_window() {
        let t = MoveTable::embedded();
        let land = |before: f32, knows: &dyn Fn(&str) -> bool| {
            let mut s = MoveState::default();
            let mut air = ground(100.0, knows);
            air.grounded = false;
            air.seconds_to_ground = Some(before);
            s.step(t, &press(|i| i.dodge = true), &air, 0.01);
            air.seconds_to_ground = Some(0.0);
            let mut steps = ((before / 0.01) as usize).max(1);
            while steps > 1 {
                s.step(t, &Input::default(), &air, 0.01);
                steps -= 1;
            }
            s.step(t, &Input::default(), &ground(100.0, knows), 0.01)
        };
        let e = land(0.2, &all);
        assert!(e.landing_roll);
        assert_eq!(e.started, Some(MoveId::LandRoll));
        assert!(!land(0.3, &all).landing_roll, "pressed too early");
        let basics = |n: &str| n == "body_control";
        assert!(!land(0.2, &basics).landing_roll, "not learnt");
    }

    #[test]
    fn reactions_grade_by_damage() {
        let t = MoveTable::embedded();
        let mut s = MoveState::default();
        assert_eq!(s.react(t, 5.0, false, false), MoveId::HitFront);
        assert_eq!(s.react(t, 5.0, true, false), MoveId::HitBack);
        assert_eq!(s.react(t, 20.0, false, false), MoveId::Stagger);
        assert_eq!(s.react(t, 40.0, false, false), MoveId::Knockdown);
        let started: Vec<_> = run(&mut s, &ground(100.0, &all), 1.1)
            .into_iter()
            .filter_map(|e| e.started)
            .collect();
        assert_eq!(started, vec![MoveId::GetUp]);
        assert_eq!(s.react(t, 1.0, false, true), MoveId::Die);
    }
}
