//! Deterministic procedural animation: the one source of truth for poses.
//!
//! A pose is a pure function of a [`Model`] and an [`AnimState`]: the game
//! evaluates it every frame, the glTF exporter samples it into keyframes for
//! Blender, and peers on the network only exchange the small state (phase,
//! stride, action), never bone data. Same input, same pose, everywhere.
//!
//! Parts are rigid (glTF node animation): limbs swing about their top edge,
//! heads bob, everything breathes a little at rest; the root flinches when
//! hit and topples when killed.

use crate::creature::{Model, Motion};

/// Seconds a hit flinch lasts.
pub const HIT_TIME: f32 = 0.35;
/// Seconds of an attack lunge.
pub const ATTACK_TIME: f32 = 0.5;
/// Seconds a death fall takes.
pub const DEATH_TIME: f32 = 0.7;
/// Peak swing of a limb at full stride, radians.
pub const SWING: f32 = 0.7;
/// Metres walked per walk cycle.
pub const STRIDE_LENGTH: f32 = 1.6;

/// A rigid transform relative to the parent: rotation as a unit quaternion
/// `[x, y, z, w]`, then translation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Joint {
    pub rotation: [f32; 4],
    pub translation: [f32; 3],
}

impl Joint {
    pub const IDENTITY: Joint = Joint {
        rotation: [0.0, 0.0, 0.0, 1.0],
        translation: [0.0; 3],
    };

    /// Applies the joint to a point.
    #[must_use]
    pub fn apply(&self, p: [f32; 3]) -> [f32; 3] {
        let [x, y, z, w] = self.rotation;
        // v' = v + 2w (q x v) + 2 q x (q x v)
        let q = [x, y, z];
        let c1 = cross(q, p);
        let c2 = cross(q, c1);
        std::array::from_fn(|i| p[i] + 2.0 * w * c1[i] + 2.0 * c2[i] + self.translation[i])
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Rotation about the X axis (pitch: forward is -Z).
#[must_use]
pub fn about_x(angle: f32) -> [f32; 4] {
    let (s, c) = (angle / 2.0).sin_cos();
    [s, 0.0, 0.0, c]
}

/// What the body is doing besides walking.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Move,
    /// Seconds since a hit.
    Hit(f32),
    /// Seconds since death.
    Die(f32),
    /// Seconds since a lunge began.
    Attack(f32),
}

/// Everything a pose depends on; small enough to send over the network.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimState {
    /// Walk cycles completed (grows with distance walked).
    pub phase: f32,
    /// 0 standing, 1 full stride.
    pub stride: f32,
    /// Seconds alive, for breathing.
    pub time: f32,
    pub action: Action,
}

impl AnimState {
    pub const REST: AnimState = AnimState {
        phase: 0.0,
        stride: 0.0,
        time: 0.0,
        action: Action::Move,
    };
}

/// The root joint and one joint per part (relative to the root).
#[must_use]
pub fn pose(model: &Model, s: &AnimState) -> (Joint, Vec<Joint>) {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let breath = 0.01 * (s.time * TAU / BREATH).sin();
    let parts = model
        .parts
        .iter()
        .map(|p| match p.motion {
            Motion::Rigid => Joint {
                rotation: Joint::IDENTITY.rotation,
                translation: p.offset,
            },
            Motion::Swing { phase } => {
                let angle = ((s.phase + phase) * TAU).sin() * SWING * s.stride;
                let half = p.size[1] / 2.0;
                let rotation = about_x(angle);
                let turned = Joint {
                    rotation,
                    translation: [0.0; 3],
                }
                .apply([0.0, half, 0.0]);
                Joint {
                    rotation,
                    translation: [
                        p.offset[0] - turned[0],
                        p.offset[1] + half - turned[1],
                        p.offset[2] - turned[2],
                    ],
                }
            }
            Motion::Bob => {
                let bob = (2.0 * s.phase * TAU).sin().abs() * 0.04 * s.stride + breath;
                Joint {
                    rotation: Joint::IDENTITY.rotation,
                    translation: [p.offset[0], p.offset[1] + bob, p.offset[2]],
                }
            }
        })
        .collect();
    let root = match s.action {
        Action::Move => Joint::IDENTITY,
        Action::Hit(t) if !(0.0..HIT_TIME).contains(&t) => Joint::IDENTITY,
        Action::Hit(t) => Joint {
            rotation: about_x(-0.3 * (PI * t / HIT_TIME).sin()),
            translation: [0.0; 3],
        },
        Action::Attack(t) if !(0.0..ATTACK_TIME).contains(&t) => Joint::IDENTITY,
        Action::Attack(t) => {
            // Lean into the blow and step through it.
            let k = (PI * t / ATTACK_TIME).sin();
            Joint {
                rotation: about_x(0.35 * k),
                translation: [0.0, 0.0, -0.35 * k],
            }
        }
        Action::Die(t) => {
            // Gravity: the fall accelerates.
            let k = (t / DEATH_TIME).clamp(0.0, 1.0);
            Joint {
                rotation: about_x(-FRAC_PI_2 * k * k),
                translation: [0.0; 3],
            }
        }
    };
    (root, parts)
}

/// Seconds per breath at rest.
const BREATH: f32 = 3.0;

/// A sampled animation.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub name: &'static str,
    pub duration: f32,
    /// Samples at `i / FPS` seconds, `0..=duration`: (root, parts).
    pub frames: Vec<(Joint, Vec<Joint>)>,
}

/// Keyframe rate of exported clips.
pub const FPS: u32 = 30;

/// The standard clips of a model: idle, walk (one looping cycle), hit, die,
/// attack.
#[must_use]
pub fn clips(model: &Model) -> Vec<Clip> {
    let walk = STRIDE_LENGTH / model.speed.max(0.1);
    let specs: [(&'static str, f32); 5] = [
        ("idle", BREATH),
        ("walk", walk),
        ("hit", HIT_TIME),
        ("die", DEATH_TIME),
        ("attack", ATTACK_TIME),
    ];
    specs
        .into_iter()
        .map(|(name, duration)| {
            let count = (duration * FPS as f32).round() as usize + 1;
            let frames = (0..count)
                .map(|i| {
                    let t = duration * i as f32 / (count - 1) as f32;
                    let state = match name {
                        "walk" => AnimState {
                            phase: t / duration,
                            stride: 1.0,
                            ..AnimState::REST
                        },
                        "hit" => AnimState {
                            action: Action::Hit(t),
                            ..AnimState::REST
                        },
                        "die" => AnimState {
                            action: Action::Die(t),
                            ..AnimState::REST
                        },
                        "attack" => AnimState {
                            action: Action::Attack(t),
                            ..AnimState::REST
                        },
                        _ => AnimState {
                            time: t,
                            ..AnimState::REST
                        },
                    };
                    pose(model, &state)
                })
                .collect();
            Clip {
                name,
                duration,
                frames,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::creature::alien;
    use universe_core::Seed;

    fn model() -> Model {
        alien(Seed(5)).1
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    #[test]
    fn standing_still_is_the_rest_pose_give_or_take_a_breath() {
        let m = model();
        let (root, parts) = pose(&m, &AnimState::REST);
        assert_eq!(root, Joint::IDENTITY);
        for (j, p) in parts.iter().zip(&m.parts) {
            let d = (0..3)
                .map(|i| (j.translation[i] - p.offset[i]).abs())
                .fold(0.0, f32::max);
            assert!(d < 0.02, "part moved {d} at rest");
        }
    }

    #[test]
    fn limbs_swing_about_their_top_edge_in_opposition() {
        let m = model();
        let s = AnimState {
            phase: 0.25,
            stride: 1.0,
            ..AnimState::REST
        };
        let (_, parts) = pose(&m, &s);
        let swings: Vec<(usize, f32)> = m
            .parts
            .iter()
            .enumerate()
            .filter_map(|(i, p)| match p.motion {
                Motion::Swing { phase } => Some((i, phase)),
                _ => None,
            })
            .collect();
        assert!(!swings.is_empty());
        for &(i, _) in &swings {
            let p = &m.parts[i];
            let half = p.size[1] / 2.0;
            // The top of the limb stays put while it swings.
            let top = parts[i].apply([0.0, half, 0.0]);
            assert!(
                close(top, [p.offset[0], p.offset[1] + half, p.offset[2]]),
                "{top:?}"
            );
            let angle = 2.0 * parts[i].rotation[0].asin();
            assert!(angle.abs() > 0.5, "full stride swings: {angle}");
        }
        let a = |phase: f32| {
            let (i, _) = swings
                .iter()
                .find(|(_, p)| (*p - phase).abs() < 1e-6)
                .copied()
                .unwrap();
            parts[i].rotation[0]
        };
        if swings.iter().any(|(_, p)| p.abs() < 1e-6)
            && swings.iter().any(|(_, p)| (p - 0.5).abs() < 1e-6)
        {
            assert!((a(0.0) + a(0.5)).abs() < 1e-5, "opposite limbs mirror");
        }
    }

    #[test]
    fn hits_flinch_and_recover() {
        let m = model();
        let at = |t| {
            pose(
                &m,
                &AnimState {
                    action: Action::Hit(t),
                    ..AnimState::REST
                },
            )
            .0
        };
        assert!(at(HIT_TIME * 0.3).rotation[0].abs() > 0.05, "flinches");
        assert_eq!(at(HIT_TIME), Joint::IDENTITY, "recovered");
    }

    #[test]
    fn attacks_lunge_forward_against_a_flinch_and_recover() {
        let m = model();
        let at = |action| {
            pose(
                &m,
                &AnimState {
                    action,
                    ..AnimState::REST
                },
            )
            .0
        };
        let lunge = at(Action::Attack(ATTACK_TIME * 0.5));
        let flinch = at(Action::Hit(HIT_TIME * 0.5));
        assert!(
            lunge.rotation[0] * flinch.rotation[0] < 0.0,
            "leans the other way"
        );
        assert!(lunge.translation[2] < -0.1, "steps forward (-Z)");
        assert_eq!(
            at(Action::Attack(ATTACK_TIME)),
            Joint::IDENTITY,
            "recovered"
        );
    }

    #[test]
    fn the_dead_topple_over_and_stay_down() {
        let m = model();
        let tilt = |t| {
            2.0 * pose(
                &m,
                &AnimState {
                    action: Action::Die(t),
                    ..AnimState::REST
                },
            )
            .0
            .rotation[0]
                .asin()
        };
        let mut last = 0.0;
        for i in 0..=10 {
            let a = tilt(DEATH_TIME * i as f32 / 10.0).abs();
            assert!(a >= last - 1e-6, "monotone fall");
            last = a;
        }
        assert!(
            (last - std::f32::consts::FRAC_PI_2).abs() < 1e-3,
            "lying flat"
        );
        assert!((tilt(10.0).abs() - last).abs() < 1e-6, "stays down");
    }

    #[test]
    fn clips_are_deterministic_and_the_walk_loops() {
        let m = model();
        let c = clips(&m);
        assert_eq!(c, clips(&m));
        let names: Vec<_> = c.iter().map(|c| c.name).collect();
        assert_eq!(names, ["idle", "walk", "hit", "die", "attack"]);
        let walk = &c[1];
        assert!((walk.duration - STRIDE_LENGTH / m.speed).abs() < 1e-4);
        let (first, last) = (&walk.frames[0], walk.frames.last().unwrap());
        for (a, b) in first.1.iter().zip(&last.1) {
            assert!(close(a.translation, b.translation));
            assert!((a.rotation[0] - b.rotation[0]).abs() < 1e-4, "loop seam");
        }
        for clip in &c {
            assert_eq!(
                clip.frames.len(),
                (clip.duration * FPS as f32).round() as usize + 1
            );
        }
    }
}
