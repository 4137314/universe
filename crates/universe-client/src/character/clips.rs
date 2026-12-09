//! Which survivor clip plays, how locomotion blends, and how fast: pure
//! decisions, tested without Bevy. `rig.rs` applies them.

use universe_procgen::moves::{MoveId, MoveTable};

/// The clips in `assets/models/survivor.glb` (see `assets/specs/survivor.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Clip {
    Idle,
    Walk,
    Run,
    Sprint,
    CrouchWalk,
    Jump,
    Fall,
    LandSoft,
    LandHard,
    Climb,
    Mantle,
    Slide,
    Vault,
    AimRifle,
    Fire,
    Melee,
    HitFront,
    HitBack,
    Die,
    Interact,
    Dig,
    Craft,
    Roll,
    DodgeLeft,
    DodgeRight,
    DodgeBack,
    FlipFront,
    FlipBack,
    FlipLeft,
    FlipRight,
    LandRoll,
    Melee1,
    Melee2,
    Melee3,
    HeavyCharge,
    HeavyRelease,
    Reload,
    Holster,
    Draw,
    Stagger,
    Knockdown,
    GetUp,
    DieBack,
}

impl Clip {
    pub const ALL: [Clip; 43] = [
        Clip::Idle,
        Clip::Walk,
        Clip::Run,
        Clip::Sprint,
        Clip::CrouchWalk,
        Clip::Jump,
        Clip::Fall,
        Clip::LandSoft,
        Clip::LandHard,
        Clip::Climb,
        Clip::Mantle,
        Clip::Slide,
        Clip::Vault,
        Clip::AimRifle,
        Clip::Fire,
        Clip::Melee,
        Clip::HitFront,
        Clip::HitBack,
        Clip::Die,
        Clip::Interact,
        Clip::Dig,
        Clip::Craft,
        Clip::Roll,
        Clip::DodgeLeft,
        Clip::DodgeRight,
        Clip::DodgeBack,
        Clip::FlipFront,
        Clip::FlipBack,
        Clip::FlipLeft,
        Clip::FlipRight,
        Clip::LandRoll,
        Clip::Melee1,
        Clip::Melee2,
        Clip::Melee3,
        Clip::HeavyCharge,
        Clip::HeavyRelease,
        Clip::Reload,
        Clip::Holster,
        Clip::Draw,
        Clip::Stagger,
        Clip::Knockdown,
        Clip::GetUp,
        Clip::DieBack,
    ];

    /// The animation's name in the glTF.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Clip::Idle => "idle",
            Clip::Walk => "walk",
            Clip::Run => "run",
            Clip::Sprint => "sprint",
            Clip::CrouchWalk => "crouch_walk",
            Clip::Jump => "jump",
            Clip::Fall => "fall",
            Clip::LandSoft => "land_soft",
            Clip::LandHard => "land_hard",
            Clip::Climb => "climb",
            Clip::Mantle => "mantle",
            Clip::Slide => "slide",
            Clip::Vault => "vault",
            Clip::AimRifle => "aim_rifle",
            Clip::Fire => "fire",
            Clip::Melee => "melee",
            Clip::HitFront => "hit_front",
            Clip::HitBack => "hit_back",
            Clip::Die => "die",
            Clip::Interact => "interact",
            Clip::Dig => "dig",
            Clip::Craft => "craft",
            Clip::Roll => "roll",
            Clip::DodgeLeft => "dodge_left",
            Clip::DodgeRight => "dodge_right",
            Clip::DodgeBack => "dodge_back",
            Clip::FlipFront => "flip_front",
            Clip::FlipBack => "flip_back",
            Clip::FlipLeft => "flip_left",
            Clip::FlipRight => "flip_right",
            Clip::LandRoll => "land_roll",
            Clip::Melee1 => "melee_1",
            Clip::Melee2 => "melee_2",
            Clip::Melee3 => "melee_3",
            Clip::HeavyCharge => "heavy_charge",
            Clip::HeavyRelease => "heavy_release",
            Clip::Reload => "reload",
            Clip::Holster => "holster",
            Clip::Draw => "draw",
            Clip::Stagger => "stagger",
            Clip::Knockdown => "knockdown",
            Clip::GetUp => "get_up",
            Clip::DieBack => "die_back",
        }
    }

    /// Whether the clip cycles (`loop = true` in the spec); the others
    /// play once and hold their last frame.
    #[must_use]
    pub fn looping(self) -> bool {
        matches!(
            self,
            Clip::Idle
                | Clip::Walk
                | Clip::Run
                | Clip::Sprint
                | Clip::CrouchWalk
                | Clip::Fall
                | Clip::Climb
                | Clip::Dig
                | Clip::Craft
                | Clip::AimRifle
                | Clip::HeavyCharge
        )
    }

    /// The clip for a move: the one named in `assets/moves.toml`.
    ///
    /// # Panics
    /// If the table names a clip this enum lacks (a test pins it).
    #[must_use]
    pub fn for_move(m: MoveId) -> Clip {
        let name = &MoveTable::embedded().get(m).clip;
        Clip::ALL
            .into_iter()
            .find(|c| c.name() == name)
            .unwrap_or_else(|| panic!("no clip {name}"))
    }

    /// An older clip shown while an asset lacks this one; itself for those.
    #[must_use]
    pub fn stand_in(self) -> Clip {
        match self {
            Clip::Roll | Clip::DodgeLeft | Clip::DodgeRight => Clip::Slide,
            Clip::DodgeBack | Clip::GetUp => Clip::LandSoft,
            Clip::FlipFront | Clip::FlipBack | Clip::FlipLeft | Clip::FlipRight => Clip::Jump,
            Clip::LandRoll | Clip::Knockdown => Clip::LandHard,
            Clip::Melee1 | Clip::Melee2 | Clip::Melee3 | Clip::HeavyRelease => Clip::Melee,
            Clip::HeavyCharge => Clip::AimRifle,
            Clip::Reload | Clip::Holster | Clip::Draw => Clip::Interact,
            Clip::Stagger => Clip::HitFront,
            Clip::DieBack => Clip::Die,
            other => other,
        }
    }

    /// Index in `Clip::ALL`.
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }
}

/// The skeleton standard (`tools/blender/forge/skeleton.py`).
pub const BONES: [&str; 35] = [
    "root",
    "pelvis",
    "spine_01",
    "spine_02",
    "spine_03",
    "neck",
    "head",
    "crest_l",
    "crest_r",
    "clavicle_l",
    "upperarm_l",
    "forearm_l",
    "hand_l",
    "finger_a_l",
    "finger_b_l",
    "thigh_l",
    "shin_l",
    "ankle_l",
    "foot_l",
    "toe_l",
    "clavicle_r",
    "upperarm_r",
    "forearm_r",
    "hand_r",
    "finger_a_r",
    "finger_b_r",
    "thigh_r",
    "shin_r",
    "ankle_r",
    "foot_r",
    "toe_r",
    "tail_01",
    "tail_02",
    "tail_03",
    "tail_04",
];

/// Ground speeds (m/s) at which idle, walk, run and sprint play alone.
pub const ANCHORS: [f32; 4] = [0.0, 1.6, 4.5, 7.5];

/// What the body is doing, from the game's point of view.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BodyState {
    pub speed: f32,
    pub grounded: bool,
    pub crouched: bool,
    pub climbing: bool,
    pub mantling: bool,
    pub sliding: bool,
    pub aiming: bool,
    /// Downward speed, m/s (positive when falling).
    pub fall_speed: f32,
    pub dead: bool,
    /// The move or reaction under way, if any.
    pub act: Option<MoveId>,
}

/// Blend weights of idle, walk, run and sprint for a ground speed: linear
/// between neighbouring anchors, clamped at the ends; NaN counts as 0.
#[must_use]
pub fn locomotion_weights(speed: f32) -> [f32; 4] {
    let s = if speed.is_nan() { 0.0 } else { speed };
    let mut w = [0.0; 4];
    if s <= ANCHORS[0] {
        w[0] = 1.0;
        return w;
    }
    for i in 0..3 {
        if s <= ANCHORS[i + 1] {
            let k = (s - ANCHORS[i]) / (ANCHORS[i + 1] - ANCHORS[i]);
            w[i] = 1.0 - k;
            w[i + 1] = k;
            return w;
        }
    }
    w[3] = 1.0;
    w
}

/// Playback speed of a locomotion clip whose natural ground speed is
/// `natural` (stride / duration) when the body moves at `speed`, so feet
/// don't slide; bounded so a clip never crawls or races.
#[must_use]
pub fn playback_rate(speed: f32, natural: f32) -> f32 {
    if natural <= f32::EPSILON || !speed.is_finite() {
        return 1.0;
    }
    (speed / natural).clamp(0.6, 1.6)
}

/// The base-layer clip for a body state.
#[must_use]
pub fn select(state: &BodyState) -> Clip {
    // Faster than this downward, a jump has turned into a fall (m/s).
    const FALLING: f32 = 2.0;
    if state.dead {
        if state.act == Some(MoveId::DieBack) {
            Clip::DieBack
        } else {
            Clip::Die
        }
    } else if let Some(m) = state.act {
        Clip::for_move(m)
    } else if state.mantling {
        Clip::Mantle
    } else if state.sliding {
        Clip::Slide
    } else if state.climbing {
        Clip::Climb
    } else if !state.grounded {
        if state.fall_speed > FALLING {
            Clip::Fall
        } else {
            Clip::Jump
        }
    } else if state.crouched {
        Clip::CrouchWalk
    } else if state.aiming {
        Clip::AimRifle
    } else {
        // The dominant locomotion clip; rig.rs blends its neighbours.
        let w = locomotion_weights(state.speed);
        let i = (0..4).fold(0, |b, i| if w[i] > w[b] { i } else { b });
        [Clip::Idle, Clip::Walk, Clip::Run, Clip::Sprint][i]
    }
}

/// Short actions played over the base layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OneShot {
    Fire,
    Dig,
    LandSoft,
    LandHard,
    Interact,
}

impl OneShot {
    #[must_use]
    pub fn clip(self) -> Clip {
        match self {
            OneShot::Fire => Clip::Fire,
            OneShot::Dig => Clip::Dig,
            OneShot::LandSoft => Clip::LandSoft,
            OneShot::LandHard => Clip::LandHard,
            OneShot::Interact => Clip::Interact,
        }
    }
}

/// A one-shot in progress over the base layer.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Layer {
    shot: Option<(OneShot, f32)>,
    /// Bumped by every `play`, so a one-shot fired again restarts.
    started: u32,
}

impl Layer {
    /// Starts `shot`, lasting `duration` seconds (restarts a running one).
    pub fn play(&mut self, shot: OneShot, duration: f32) {
        self.shot = Some((shot, duration.max(0.0)));
        self.started = self.started.wrapping_add(1);
    }

    pub fn tick(&mut self, dt: f32) {
        if let Some((shot, left)) = self.shot {
            let left = left - dt;
            // A tolerance so float steps that add up to the duration end it.
            self.shot = (left > 1e-4).then_some((shot, left));
        }
    }

    /// How many one-shots have been started.
    #[must_use]
    pub fn started(self) -> u32 {
        self.started
    }

    /// The running one-shot, if any.
    #[must_use]
    pub fn shot(self) -> Option<OneShot> {
        self.shot.map(|(s, _)| s)
    }

    /// The clip to show: the one-shot while it runs, else `base`.
    #[must_use]
    pub fn current(self, base: Clip) -> Clip {
        self.shot.map_or(base, |(s, _)| s.clip())
    }
}

/// What the driver saw last frame: the clip shown and the layer's count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Shown {
    pub clip: Option<Clip>,
    pub started: u32,
}

/// Whether the clip shown now must play from its first frame: a clip that
/// plays once, newly shown or fired again.
#[must_use]
pub fn restart(before: Shown, now: Shown) -> bool {
    now.clip.is_some_and(|c| !c.looping())
        && (before.clip != now.clip || before.started != now.started)
}

/// Clips that move only the arms, chest and head when played over running
/// legs.
pub const UPPER: [Clip; 5] = [
    Clip::Fire,
    Clip::Reload,
    Clip::Holster,
    Clip::Draw,
    Clip::Melee,
];

/// Below this ground speed (m/s) an upper-body clip takes the whole body.
const LAYER_SPEED: f32 = 0.5;

/// Target weights for a `base` clip with `shown` playing over it, at
/// `speed`: `(full, split)`. Full weights drive whole-body clips; split
/// ones drive masked copies, the legs of locomotion under an upper-body
/// clip while moving.
#[must_use]
pub fn layered(
    base: Clip,
    shown: Clip,
    speed: f32,
) -> ([f32; Clip::ALL.len()], [f32; Clip::ALL.len()]) {
    const LEGS: [Clip; 4] = [Clip::Idle, Clip::Walk, Clip::Run, Clip::Sprint];
    let (mut full, mut split) = ([0.0; Clip::ALL.len()], [0.0; Clip::ALL.len()]);
    let walking = LEGS.contains(&base) || base == Clip::CrouchWalk;
    let legs = |out: &mut [f32; Clip::ALL.len()]| {
        if base == Clip::CrouchWalk {
            out[base.index()] = 1.0;
        } else {
            for (clip, w) in LEGS.iter().zip(locomotion_weights(speed)) {
                out[clip.index()] = w;
            }
        }
    };
    if shown == base && walking {
        legs(&mut full);
    } else if shown != base && walking && speed >= LAYER_SPEED && UPPER.contains(&shown) {
        legs(&mut split);
        split[shown.index()] = 1.0;
    } else {
        full[shown.index()] = 1.0;
    }
    (full, split)
}

/// Target weights with every clip the asset lacks (`has` is false) moved
/// onto its stand-in, else idle, so a missing clip never shows a T-pose.
#[must_use]
pub fn fallback(
    mut weights: [f32; Clip::ALL.len()],
    has: impl Fn(Clip) -> bool,
) -> [f32; Clip::ALL.len()] {
    for clip in Clip::ALL {
        if clip != Clip::Idle && !has(clip) {
            let to = Some(clip.stand_in())
                .filter(|&c| c != clip && has(c))
                .unwrap_or(Clip::Idle);
            weights[to.index()] += std::mem::take(&mut weights[clip.index()]);
        }
    }
    weights
}

#[cfg(test)]
mod tests {
    use super::*;
    use universe_procgen::moves::{MoveId, MoveTable};

    #[test]
    fn upper_layer_keeps_legs_running() {
        let (full, split) = layered(Clip::Run, Clip::Reload, 4.0);
        assert!(full.iter().all(|w| *w == 0.0), "{full:?}");
        assert!((split[Clip::Reload.index()] - 1.0).abs() < 1e-6);
        let legs: f32 = [Clip::Idle, Clip::Walk, Clip::Run, Clip::Sprint]
            .iter()
            .map(|c| split[c.index()])
            .sum();
        assert!((legs - 1.0).abs() < 1e-5, "legs sum {legs}");
        assert!(split[Clip::Run.index()] > 0.0);
    }

    #[test]
    fn standing_or_whole_body_moves_use_the_full_clip() {
        let (full, split) = layered(Clip::Idle, Clip::Reload, 0.0);
        assert!((full[Clip::Reload.index()] - 1.0).abs() < 1e-6);
        assert!(split.iter().all(|w| *w == 0.0));
        let (full, split) = layered(Clip::Run, Clip::Roll, 4.0);
        assert!((full[Clip::Roll.index()] - 1.0).abs() < 1e-6);
        assert!(split.iter().all(|w| *w == 0.0));
    }

    #[test]
    fn moves_select_their_clip() {
        for m in MoveId::ALL {
            assert_eq!(Clip::for_move(m).name(), MoveTable::embedded().get(m).clip);
            let s = BodyState {
                act: Some(m),
                speed: 5.0,
                grounded: true,
                ..BodyState::default()
            };
            if !matches!(m, MoveId::Die | MoveId::DieBack) {
                assert_eq!(select(&s), Clip::for_move(m), "{m:?}");
            }
        }
    }

    #[test]
    fn dead_beats_moves() {
        let mut s = BodyState {
            dead: true,
            act: Some(MoveId::FlipFront),
            ..BodyState::default()
        };
        assert_eq!(select(&s), Clip::Die);
        s.act = Some(MoveId::DieBack);
        assert_eq!(select(&s), Clip::DieBack);
    }

    #[test]
    fn missing_new_clips_borrow_an_old_one() {
        let old = |c: Clip| c.stand_in() == c;
        assert_eq!(Clip::ALL.iter().filter(|&&c| !old(c)).count(), 21);
        let mut w = [0.0; Clip::ALL.len()];
        w[Clip::Roll.index()] = 1.0;
        let out = fallback(w, old);
        assert!((out[Clip::Slide.index()] - 1.0).abs() < 1e-6);
        for c in Clip::ALL {
            assert!(old(c.stand_in()), "{c:?} stands in with a new clip");
        }
    }

    #[test]
    fn blend_weights_are_a_partition() {
        for s in [0.0, 0.8, 1.6, 3.0, 4.5, 6.0, 7.5, 20.0, -1.0, f32::NAN] {
            let w = locomotion_weights(s);
            assert!(w.iter().all(|x| x.is_finite() && *x >= 0.0), "{s}: {w:?}");
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-5, "{s}: {w:?}");
        }
        let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
        assert!(near(locomotion_weights(0.0), [1.0, 0.0, 0.0, 0.0]));
        assert!(near(locomotion_weights(20.0), [0.0, 0.0, 0.0, 1.0]));
        let mid = locomotion_weights(3.05);
        assert!(
            (mid[1] - 0.5).abs() < 1e-3 && (mid[2] - 0.5).abs() < 1e-3,
            "{mid:?}"
        );
    }

    #[test]
    fn playback_matches_ground_speed_within_bounds() {
        assert!((playback_rate(1.6, 1.6) - 1.0).abs() < 1e-6);
        assert!((playback_rate(2.0, 1.6) - 1.25).abs() < 1e-6);
        assert!(playback_rate(100.0, 1.6) <= 1.6);
        assert!(playback_rate(0.0, 1.6) >= 0.6);
        assert!(
            (playback_rate(3.0, 0.0) - 1.0).abs() < 1e-6,
            "idle has no ground speed"
        );
    }

    #[test]
    fn select_clip_priorities() {
        let base = BodyState {
            grounded: true,
            ..BodyState::default()
        };
        let every = BodyState {
            act: None,
            dead: true,
            mantling: true,
            sliding: true,
            climbing: true,
            aiming: true,
            crouched: true,
            speed: 5.0,
            fall_speed: 9.0,
            grounded: false,
        };
        assert_eq!(select(&every), Clip::Die);
        let air = BodyState {
            grounded: false,
            ..base
        };
        assert_eq!(
            select(&BodyState {
                mantling: true,
                ..air
            }),
            Clip::Mantle
        );
        assert_eq!(
            select(&BodyState {
                sliding: true,
                aiming: true,
                ..base
            }),
            Clip::Slide
        );
        assert_eq!(
            select(&BodyState {
                climbing: true,
                ..air
            }),
            Clip::Climb
        );
        assert_eq!(
            select(&BodyState {
                fall_speed: 1.0,
                ..air
            }),
            Clip::Jump
        );
        assert_eq!(
            select(&BodyState {
                fall_speed: 5.0,
                ..air
            }),
            Clip::Fall
        );
        assert_eq!(
            select(&BodyState {
                crouched: true,
                speed: 2.0,
                ..base
            }),
            Clip::CrouchWalk
        );
        assert_eq!(
            select(&BodyState {
                aiming: true,
                ..base
            }),
            Clip::AimRifle
        );
        assert_eq!(select(&BodyState { speed: 5.0, ..base }), Clip::Run);
        assert_eq!(select(&base), Clip::Idle);
    }

    #[test]
    fn one_shot_returns_to_locomotion() {
        let mut layer = Layer::default();
        layer.play(OneShot::Fire, 0.15);
        assert_eq!(layer.current(Clip::Walk), Clip::Fire);
        layer.tick(0.1);
        assert_eq!(layer.current(Clip::Walk), Clip::Fire);
        layer.tick(0.05);
        assert_eq!(
            layer.current(Clip::Walk),
            Clip::Walk,
            "ends at its duration"
        );
        layer.tick(1.0);
        assert_eq!(layer.current(Clip::Run), Clip::Run);
    }

    #[test]
    fn refiring_a_one_shot_restarts_it() {
        let mut layer = Layer::default();
        layer.play(OneShot::Fire, 0.15);
        let first = Shown {
            clip: Some(layer.current(Clip::Walk)),
            started: layer.started(),
        };
        assert!(
            restart(Shown::default(), first),
            "a new one-shot starts at frame 0"
        );
        layer.tick(0.05);
        let same = Shown {
            clip: Some(layer.current(Clip::Walk)),
            started: layer.started(),
        };
        assert!(!restart(first, same), "not every frame");
        layer.play(OneShot::Fire, 0.15);
        let again = Shown {
            clip: Some(layer.current(Clip::Walk)),
            started: layer.started(),
        };
        assert!(restart(same, again), "the next shot of an automatic weapon");
        let walk = Shown {
            clip: Some(Clip::Walk),
            started: 0,
        };
        let jump = Shown {
            clip: Some(Clip::Jump),
            started: 0,
        };
        assert!(
            restart(walk, jump),
            "a base clip that plays once, newly shown"
        );
        assert!(!restart(jump, walk), "looping clips keep their phase");
    }

    #[test]
    fn missing_clip_falls_back() {
        let mut w = [0.0; Clip::ALL.len()];
        w[Clip::Vault.index()] = 0.7;
        w[Clip::Walk.index()] = 0.3;
        let out = fallback(w, |c| c != Clip::Vault);
        assert!((out[Clip::Idle.index()] - 0.7).abs() < 1e-6);
        assert!((out[Clip::Walk.index()] - 0.3).abs() < 1e-6);
        assert!(out[Clip::Vault.index()].abs() < f32::EPSILON);
    }

    #[test]
    fn embedded_survivor_has_every_clip_and_bone() {
        let glb = include_bytes!("../../../../assets/models/survivor.glb");
        assert_eq!(&glb[0..4], b"glTF");
        let len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let gl: serde_json::Value = serde_json::from_slice(&glb[20..20 + len]).unwrap();
        let names = |key: &str| -> Vec<String> {
            gl[key]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|v| v["name"].as_str().map(str::to_owned))
                .collect()
        };
        let (animations, nodes) = (names("animations"), names("nodes"));
        // TODO(forge, plan Task 6): every clip, once the move clips are authored.
        for clip in Clip::ALL.into_iter().filter(|c| c.stand_in() == *c) {
            assert!(animations.iter().any(|a| a == clip.name()), "clip {clip:?}");
        }
        for bone in BONES {
            assert!(nodes.iter().any(|n| n == bone), "bone {bone}");
        }
    }
}
