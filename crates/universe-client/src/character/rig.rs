//! The survivor in Bevy: the embedded `survivor.glb`, its animation graph,
//! and the system that turns a `BodyState` into blended clips.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use bevy::animation::graph::{AnimationGraph, AnimationGraphHandle, AnimationNodeIndex};
use bevy::animation::{AnimationClip, AnimationPlayer, RepeatAnimation};
use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::gltf::{Gltf, GltfAssetLabel};
use bevy::prelude::*;
use bevy::world_serialization::{WorldAsset, WorldAssetRoot};

use bevy::app::AnimationSystems;
use bevy::transform::TransformSystems;

use super::clips::{
    ANCHORS, BONES, BodyState, Clip, Layer, OneShot, Shown, fallback, playback_rate, restart,
    select,
};
use super::ik::{Skeleton, ik};

/// Where the survivor lives in the `embedded` asset source.
const PATH: &str = "embedded://survivor.glb";
/// Crossfade time constant between clips, s.
const FADE: f32 = 0.12;
/// Ground speed of `crouch_walk` (assets/specs/survivor.toml).
const CROUCH_SPEED: f32 = 1.2;
/// Locomotion clips, in `ANCHORS` order.
const LOCOMOTION: [Clip; 4] = [Clip::Idle, Clip::Walk, Clip::Run, Clip::Sprint];

/// The loaded survivor: its scene, and once loaded, its animation graph.
#[derive(Resource)]
pub struct SurvivorAssets {
    gltf: Handle<Gltf>,
    pub scene: Handle<WorldAsset>,
    pub graph: Option<Handle<AnimationGraph>>,
    pub nodes: HashMap<Clip, AnimationNodeIndex>,
    /// Clip lengths, s.
    pub durations: HashMap<Clip, f32>,
}

impl SurvivorAssets {
    /// A clip's length (0 when the asset lacks it).
    #[must_use]
    pub fn duration(&self, clip: Clip) -> f32 {
        self.durations.get(&clip).copied().unwrap_or(0.0)
    }
}

/// A survivor in the world: what its body does and how its clips blend.
#[derive(Component, Debug, Clone)]
pub struct Survivor {
    pub state: BodyState,
    pub layer: Layer,
    /// Which LOD mesh shows (0 = full detail).
    pub lod: usize,
    /// Camera pitch the upper body follows (rad, up positive).
    pub look_pitch: f32,
    /// Turning speed (rad/s, left positive), for leaning into turns.
    pub yaw_rate: f32,
    /// Smoothed foot corrections (left, right), m; kept by the IK.
    pub feet: [f32; 2],
    shown: Shown,
    /// First person: the head and crests shrink away so the camera, which
    /// sits in the head, sees the body and not the inside of the skull.
    pub headless: bool,
    weights: [f32; Clip::ALL.len()],
    /// Shared cycle position of the locomotion clips, so feet stay in step.
    phase: f32,
    player: Option<Entity>,
    shown_lod: Option<usize>,
}

impl Survivor {
    #[must_use]
    pub fn new(lod: usize) -> Self {
        let mut weights = [0.0; Clip::ALL.len()];
        weights[Clip::Idle.index()] = 1.0;
        Self {
            state: BodyState {
                grounded: true,
                ..BodyState::default()
            },
            layer: Layer::default(),
            lod,
            look_pitch: 0.0,
            yaw_rate: 0.0,
            headless: false,
            feet: [0.0; 2],
            shown: Shown::default(),
            weights,
            phase: 0.0,
            player: None,
            shown_lod: None,
        }
    }

    /// Plays a one-shot over the base clip for its full length.
    pub fn trigger(&mut self, assets: &SurvivorAssets, shot: OneShot) {
        self.layer.play(shot, assets.duration(shot.clip()));
    }
}

/// One-shots the local player triggered this frame (shots, blows,
/// landings, edits); the avatar plays them.
#[derive(Resource, Debug, Default)]
pub struct OneShots(pub Vec<OneShot>);

/// Spawns a survivor (its scene is filled in when the asset is ready).
pub fn spawn_survivor(commands: &mut Commands, assets: &SurvivorAssets, lod: usize) -> Entity {
    commands
        .spawn((
            Survivor::new(lod),
            WorldAssetRoot(assets.scene.clone()),
            Transform::default(),
            Visibility::default(),
        ))
        .id()
}

pub struct SurvivorPlugin;

impl Plugin for SurvivorPlugin {
    fn build(&self, app: &mut App) {
        app.world_mut()
            .resource_mut::<EmbeddedAssetRegistry>()
            .insert_asset(
                PathBuf::from(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../assets/models/survivor.glb"
                )),
                Path::new("survivor.glb"),
                include_bytes!("../../../../assets/models/survivor.glb"),
            );
        let server = app.world().resource::<AssetServer>().clone();
        app.init_resource::<OneShots>()
            .insert_resource(SurvivorAssets {
                gltf: server.load(PATH),
                scene: server.load(GltfAssetLabel::Scene(0).from_asset(PATH)),
                graph: None,
                nodes: HashMap::new(),
                durations: HashMap::new(),
            })
            .add_systems(Update, (build_graph, attach, show_lod, drive).chain())
            .add_systems(
                PostUpdate,
                ik.after(AnimationSystems)
                    .before(TransformSystems::Propagate),
            );
    }
}

/// Builds the animation graph once the glTF and its clips are loaded.
fn build_graph(
    mut assets: ResMut<SurvivorAssets>,
    server: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    clips: Res<Assets<AnimationClip>>,
    mut graphs: ResMut<Assets<AnimationGraph>>,
) {
    if assets.graph.is_some() || !server.is_loaded_with_dependencies(&assets.gltf) {
        return;
    }
    let Some(gltf) = gltfs.get(&assets.gltf) else {
        return;
    };
    let mut graph = AnimationGraph::new();
    let (mut nodes, mut durations) = (HashMap::new(), HashMap::new());
    for clip in Clip::ALL {
        let Some(handle) = gltf.named_animations.get(clip.name()) else {
            warn!("survivor.glb lacks the clip {}", clip.name());
            continue;
        };
        nodes.insert(clip, graph.add_clip(handle.clone(), 1.0, graph.root));
        durations.insert(clip, clips.get(handle).map_or(0.0, AnimationClip::duration));
    }
    info!("survivor: {} clips in the animation graph", nodes.len());
    assets.nodes = nodes;
    assets.durations = durations;
    assets.graph = Some(graphs.add(graph));
}

/// Gives each spawned survivor skeleton the graph, and its survivor a
/// link to the player.
fn attach(
    mut commands: Commands,
    assets: Res<SurvivorAssets>,
    players: Query<Entity, (With<AnimationPlayer>, Without<AnimationGraphHandle>)>,
    parents: Query<&ChildOf>,
    children: Query<&Children>,
    names: Query<&Name>,
    mut survivors: Query<&mut Survivor>,
) {
    let Some(graph) = &assets.graph else {
        return;
    };
    for player in &players {
        for up in parents.iter_ancestors(player) {
            if let Ok(mut survivor) = survivors.get_mut(up) {
                survivor.player = Some(player);
                let bones = children
                    .iter_descendants(up)
                    .filter_map(|e| {
                        let name = names.get(e).ok()?;
                        BONES.iter().find(|b| **b == name.as_str()).map(|b| (*b, e))
                    })
                    .collect();
                commands.entity(up).insert(Skeleton(bones));
                commands
                    .entity(player)
                    .insert(AnimationGraphHandle(graph.clone()));
                break;
            }
        }
    }
}

/// Shows the survivor's LOD mesh and hides the others.
fn show_lod(
    mut survivors: Query<(Entity, &mut Survivor)>,
    children: Query<&Children>,
    mut nodes: Query<(&Name, &mut Visibility)>,
) {
    for (root, mut survivor) in &mut survivors {
        if survivor.shown_lod == Some(survivor.lod) {
            continue;
        }
        let mut found = false;
        for e in children.iter_descendants(root) {
            let Ok((name, mut vis)) = nodes.get_mut(e) else {
                continue;
            };
            if let Some(n) = lod_of(name.as_str()) {
                found = true;
                *vis = if n == survivor.lod {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
            }
        }
        if found {
            survivor.shown_lod = Some(survivor.lod);
        }
    }
}

/// The LOD a node of the survivor's scene is, by name: only the LOD nodes
/// themselves (`survivor_lod1`), not their mesh primitives
/// (`survivor_lod1.skin`), which inherit its visibility.
#[must_use]
pub fn lod_of(name: &str) -> Option<usize> {
    name.strip_prefix("survivor_lod")?.parse().ok()
}

/// Target weights for what the body is doing: a one-shot alone while it
/// plays, else the base clip, with neighbouring locomotion clips blended
/// by speed.
fn targets(survivor: &Survivor) -> [f32; Clip::ALL.len()] {
    let mut t = [0.0; Clip::ALL.len()];
    let base = select(&survivor.state);
    let shown = survivor.layer.current(base);
    if shown == base && LOCOMOTION.contains(&base) {
        let w = super::clips::locomotion_weights(survivor.state.speed);
        for (clip, w) in LOCOMOTION.iter().zip(w) {
            t[clip.index()] = w;
        }
    } else {
        t[shown.index()] = 1.0;
    }
    t
}

/// Crossfades toward the target clips and keeps locomotion in step with
/// the ground speed.
fn drive(
    time: Res<Time>,
    assets: Res<SurvivorAssets>,
    mut survivors: Query<&mut Survivor>,
    mut players: Query<&mut AnimationPlayer>,
) {
    let dt = time.delta_secs();
    let k = (dt / FADE).min(1.0);
    for mut survivor in &mut survivors {
        survivor.layer.tick(dt);
        let Some(mut player) = survivor.player.and_then(|p| players.get_mut(p).ok()) else {
            continue;
        };
        let now = Shown {
            clip: Some(survivor.layer.current(select(&survivor.state))),
            started: survivor.layer.started(),
        };
        let replay = restart(survivor.shown, now).then_some(now.clip).flatten();
        survivor.shown = now;
        let target = fallback(targets(&survivor), |c| assets.nodes.contains_key(&c));
        // Moving each weight a fraction k toward a partition keeps the sum at 1.
        for (w, t) in survivor.weights.iter_mut().zip(target) {
            *w += (t - *w) * k;
        }
        // Locomotion: one shared phase, advanced at the blended cycle rate.
        let lw: [f32; 4] = LOCOMOTION.map(|c| survivor.weights[c.index()]);
        let total: f32 = lw.iter().sum();
        if total > 1e-3 {
            let natural: f32 = lw.iter().zip(ANCHORS).map(|(w, a)| w * a).sum::<f32>() / total;
            let rate = playback_rate(survivor.state.speed, natural);
            let freq: f32 = LOCOMOTION
                .iter()
                .zip(lw)
                .map(|(c, w)| {
                    let d = assets.duration(*c);
                    if d > 0.0 { w / d } else { 0.0 }
                })
                .sum::<f32>()
                / total;
            survivor.phase = (survivor.phase + dt * freq * rate).fract();
        }
        for clip in Clip::ALL {
            let Some(&node) = assets.nodes.get(&clip) else {
                continue;
            };
            let w = survivor.weights[clip.index()];
            if w < 1e-3 {
                if player.is_playing_animation(node) {
                    player.stop(node);
                }
                continue;
            }
            let anim = player.play(node);
            if replay == Some(clip) {
                anim.replay();
            }
            anim.set_weight(w);
            if LOCOMOTION.contains(&clip) {
                anim.set_speed(0.0)
                    .seek_to(survivor.phase * assets.duration(clip));
            } else if clip.looping() {
                anim.set_repeat(RepeatAnimation::Forever);
                if clip == Clip::CrouchWalk {
                    let s = survivor.state.speed;
                    anim.set_speed(if s < 0.05 {
                        0.0
                    } else {
                        playback_rate(s, CROUCH_SPEED)
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lod_nodes_by_name() {
        assert_eq!(lod_of("survivor_lod0"), Some(0));
        assert_eq!(lod_of("survivor_lod2"), Some(2));
        assert_eq!(
            lod_of("survivor_lod0.skin"),
            None,
            "primitives follow their node"
        );
        assert_eq!(lod_of("survivor_rig"), None);
    }

    #[test]
    fn targets_are_a_partition_and_one_shots_take_over() {
        let assets_free = |state: BodyState| {
            let mut s = Survivor::new(0);
            s.state = state;
            s
        };
        let mut s = assets_free(BodyState {
            grounded: true,
            speed: 3.0,
            ..BodyState::default()
        });
        let t = targets(&s);
        assert!((t.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        assert!(t[Clip::Walk.index()] > 0.0 && t[Clip::Run.index()] > 0.0);
        s.layer.play(OneShot::Fire, 0.15);
        let t = targets(&s);
        assert!((t[Clip::Fire.index()] - 1.0).abs() < f32::EPSILON);
    }
}
