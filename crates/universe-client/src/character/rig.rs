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

use bevy::animation::AnimationTargetId;

use super::clips::{
    ANCHORS, BONES, BodyState, Clip, Layer, OneShot, Shown, UPPER, fallback, layered,
    playback_rate, restart, select,
};
use super::ik::{Skeleton, ik};
use super::inertia::{Inertia, apply_inertia, capture_inertia};
use crate::combat::Hitstop;

/// Mask group of the legs, hips and lower spine.
const LOWER: u32 = 0;
/// Mask group of `spine_02` and everything above it.
const UPPER_GROUP: u32 = 1;
/// The bone the upper body hangs from.
const UPPER_ROOT: &str = "spine_02";
/// Inertial half-lives, s: between base clips, and into a one-shot.
const HALF_LIFE: f32 = 0.1;
const HALF_LIFE_SHOT: f32 = 0.05;

/// The local player's survivor: always gets the full fluidity layer.
#[derive(Component, Debug, Default)]
pub struct FullLayer;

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
    /// Masked copies: legs-only locomotion, arms-and-chest-only upper clips.
    pub split: HashMap<Clip, AnimationNodeIndex>,
    /// Whether the bones have been sorted into the mask groups.
    masked: bool,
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
    /// Weights of the masked copies (see `SurvivorAssets::split`).
    split: [f32; Clip::ALL.len()],
    /// Set when the shown clip changes: the inertial half-life to fade the
    /// old pose out over.
    pub transition: Option<f32>,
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
            split: [0.0; Clip::ALL.len()],
            transition: None,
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
                split: HashMap::new(),
                masked: false,
                durations: HashMap::new(),
            })
            .add_systems(
                Update,
                (build_graph, attach, show_lod, drive, capture_inertia).chain(),
            )
            .add_systems(
                PostUpdate,
                (apply_inertia, ik)
                    .chain()
                    .after(AnimationSystems)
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
    let (mut nodes, mut durations, mut split) = (HashMap::new(), HashMap::new(), HashMap::new());
    for clip in Clip::ALL {
        let Some(handle) = gltf.named_animations.get(clip.name()) else {
            warn!("survivor.glb lacks the clip {}", clip.name());
            continue;
        };
        nodes.insert(clip, graph.add_clip(handle.clone(), 1.0, graph.root));
        // A bit set in the mask keeps the node off that group.
        let mask = if UPPER.contains(&clip) {
            Some(1 << LOWER)
        } else if LOCOMOTION.contains(&clip) || clip == Clip::CrouchWalk {
            Some(1 << UPPER_GROUP)
        } else {
            None
        };
        if let Some(mask) = mask {
            let root = graph.root;
            split.insert(
                clip,
                graph.add_clip_with_mask(handle.clone(), mask, 1.0, root),
            );
        }
        durations.insert(clip, clips.get(handle).map_or(0.0, AnimationClip::duration));
    }
    info!("survivor: {} clips in the animation graph", nodes.len());
    assets.nodes = nodes;
    assets.split = split;
    assets.durations = durations;
    assets.graph = Some(graphs.add(graph));
}

/// Gives each spawned survivor skeleton the graph, and its survivor a
/// link to the player.
fn attach(
    mut commands: Commands,
    mut assets: ResMut<SurvivorAssets>,
    players: Query<Entity, (With<AnimationPlayer>, Without<AnimationGraphHandle>)>,
    (parents, children, names): (Query<&ChildOf>, Query<&Children>, Query<&Name>),
    mut survivors: Query<&mut Survivor>,
    (targets, mut graphs): (Query<&AnimationTargetId>, ResMut<Assets<AnimationGraph>>),
) {
    let Some(graph) = assets.graph.clone() else {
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
                if !assets.masked
                    && let Some(mut g) = graphs.get_mut(&graph)
                {
                    assets.masked = true;
                    sort_bones(up, &mut g, (&children, &names, &targets));
                }
                commands
                    .entity(up)
                    .insert((Skeleton(bones), Inertia::default()));
                commands
                    .entity(player)
                    .insert(AnimationGraphHandle(graph.clone()));
                break;
            }
        }
    }
}

/// Puts every animated bone of the survivor at `up` into the upper or
/// lower mask group (the same for every survivor: one skeleton).
fn sort_bones(
    up: Entity,
    graph: &mut AnimationGraph,
    (children, names, targets): (&Query<&Children>, &Query<&Name>, &Query<&AnimationTargetId>),
) {
    let root = children
        .iter_descendants(up)
        .find(|e| names.get(*e).is_ok_and(|n| n.as_str() == UPPER_ROOT));
    let upper: Vec<Entity> = root
        .into_iter()
        .flat_map(|r| std::iter::once(r).chain(children.iter_descendants(r)))
        .collect();
    for e in children.iter_descendants(up) {
        if let Ok(id) = targets.get(e) {
            let group = if upper.contains(&e) {
                UPPER_GROUP
            } else {
                LOWER
            };
            graph.add_target_to_mask_group(*id, group);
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

/// Target weights for what the body is doing, `(full, split)` (see
/// `clips::layered`); an upper clip with no masked copy takes the body.
fn targets(
    survivor: &Survivor,
    split_nodes: &HashMap<Clip, AnimationNodeIndex>,
) -> ([f32; Clip::ALL.len()], [f32; Clip::ALL.len()]) {
    let base = select(&survivor.state);
    let shown = survivor.layer.current(base);
    let (full, split) = layered(base, shown, survivor.state.speed);
    let complete = Clip::ALL
        .iter()
        .zip(split)
        .all(|(c, w)| w == 0.0 || split_nodes.contains_key(c));
    if complete {
        (full, split)
    } else {
        layered(base, shown, 0.0)
    }
}

/// Crossfades toward the target clips and keeps locomotion in step with
/// the ground speed; holds still during a hitstop.
fn drive(
    time: Res<Time>,
    assets: Res<SurvivorAssets>,
    hitstop: Option<Res<Hitstop>>,
    mut survivors: Query<&mut Survivor>,
    mut players: Query<&mut AnimationPlayer>,
) {
    let dt = time.delta_secs();
    let k = (dt / FADE).min(1.0);
    let frozen = hitstop.is_some_and(|h| h.left > 0.0);
    for mut survivor in &mut survivors {
        let Some(mut player) = survivor.player.and_then(|p| players.get_mut(p).ok()) else {
            survivor.layer.tick(dt);
            continue;
        };
        if frozen {
            player.pause_all();
            continue;
        }
        player.resume_all();
        survivor.layer.tick(dt);
        let base = select(&survivor.state);
        let now = Shown {
            clip: Some(survivor.layer.current(base)),
            started: survivor.layer.started(),
        };
        let replay = restart(survivor.shown, now).then_some(now.clip).flatten();
        if now.clip != survivor.shown.clip || replay.is_some() {
            survivor.transition = Some(if now.clip == Some(base) {
                HALF_LIFE
            } else {
                HALF_LIFE_SHOT
            });
        }
        survivor.shown = now;
        let (full, split) = targets(&survivor, &assets.split);
        let target = fallback(full, |c| assets.nodes.contains_key(&c));
        // Moving each weight a fraction k toward a partition keeps the sum at 1.
        for (w, t) in survivor.weights.iter_mut().zip(target) {
            *w += (t - *w) * k;
        }
        for (w, t) in survivor.split.iter_mut().zip(split) {
            *w += (t - *w) * k;
        }
        advance_phase(&mut survivor, &assets, dt);
        let survivor = &*survivor;
        for (nodes, weights) in [
            (&assets.nodes, &survivor.weights),
            (&assets.split, &survivor.split),
        ] {
            for clip in Clip::ALL {
                let Some(&node) = nodes.get(&clip) else {
                    continue;
                };
                play(
                    &mut player,
                    node,
                    clip,
                    weights[clip.index()],
                    replay == Some(clip),
                    survivor,
                    &assets,
                );
            }
        }
    }
}

/// Advances the shared locomotion phase at the blended cycle rate.
fn advance_phase(survivor: &mut Survivor, assets: &SurvivorAssets, dt: f32) {
    let lw: [f32; 4] = LOCOMOTION.map(|c| survivor.weights[c.index()] + survivor.split[c.index()]);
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
}

/// Plays one graph node at weight `w`: locomotion pinned to the shared
/// phase, loops repeating, one-shots restarted on `replay`.
fn play(
    player: &mut AnimationPlayer,
    node: AnimationNodeIndex,
    clip: Clip,
    w: f32,
    replay: bool,
    survivor: &Survivor,
    assets: &SurvivorAssets,
) {
    if w < 1e-3 {
        if player.is_playing_animation(node) {
            player.stop(node);
        }
        return;
    }
    let anim = player.play(node);
    if replay {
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
        let none = HashMap::new();
        let (t, _) = targets(&s, &none);
        assert!((t.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        assert!(t[Clip::Walk.index()] > 0.0 && t[Clip::Run.index()] > 0.0);
        s.layer.play(OneShot::Fire, 0.15);
        // Without masked copies an upper clip takes the whole body.
        let (t, split) = targets(&s, &none);
        assert!((t[Clip::Fire.index()] - 1.0).abs() < f32::EPSILON);
        assert!(split.iter().all(|w| *w == 0.0));
    }
}
