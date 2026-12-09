//! Other players: poses, edits and chat over the world's p2p topic.
//!
//! Only the minimum travels: where each player stands and looks, which
//! voxel changed, and chat lines. Remote avatars are animated locally from
//! their motion with the same deterministic `anim::pose` as everything else,
//! so walking looks identical on every screen without sending any bones.

use universe_procgen::moves::{MoveId, MoveTable};

/// Seconds between pose updates (10 Hz).
pub const SEND_EVERY: f32 = 0.1;
/// A still player re-sends their pose this often, so peers know they're there.
pub const KEEPALIVE: f32 = 1.0;
/// A peer silent for this long is gone.
pub const STALE: f32 = 5.0;
/// Further than this from where we drew them, a peer snaps instead of gliding.
pub const SNAP: f32 = 8.0;

/// Most remote avatars drawn at once; further peers are ignored.
pub const MAX_PEERS: usize = 32;
/// A peer can only change voxels within this distance of where it stands.
pub const EDIT_REACH: f32 = 8.0;
/// Edits per second a peer may make, and how many it may save up.
pub const EDIT_RATE: f32 = 12.0;
pub const EDIT_BURST: f32 = 24.0;

/// A remote peer's right to change the world: rate budget and reach.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EditBudget {
    pub tokens: f32,
}

impl Default for EditBudget {
    fn default() -> Self {
        Self { tokens: EDIT_BURST }
    }
}

impl EditBudget {
    /// Refills the budget over `dt` seconds.
    pub fn refill(&mut self, dt: f32) {
        self.tokens = (self.tokens + EDIT_RATE * dt).min(EDIT_BURST);
    }

    /// Whether a peer standing at `feet` (if seen) may set `cell`; spends a
    /// token when it may.
    pub fn allow(&mut self, feet: Option<[f32; 3]>, cell: [i32; 3]) -> bool {
        let Some(feet) = feet else {
            return false;
        };
        let centre = cell.map(|c| c as f32 + 0.5);
        let d2: f32 = (0..3).map(|a| (centre[a] - feet[a]).powi(2)).sum();
        if d2 > EDIT_REACH * EDIT_REACH || self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        true
    }
}

/// With every slot taken, which tracked peer (by index into `tracked`
/// distances from us) a newcomer `distance` away should replace: the
/// farthest, if the newcomer is nearer. Peers that fill the slots from far
/// away cannot keep nearby players out.
#[must_use]
pub fn evict(tracked: &[f32], distance: f32) -> Option<usize> {
    let (far, d) = tracked
        .iter()
        .copied()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    (distance < d).then_some(far)
}

/// The pose last sent: position, yaw, pitch and the move under way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sent {
    pub pos: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    /// Wire id of the move (0 = none).
    pub act: u8,
}

/// The move a peer reports; ids this build does not know count as none.
#[must_use]
pub fn act_of(act: u8) -> Option<MoveId> {
    MoveId::from_act(act)
}

/// A remote move `t` seconds in, advanced by `dt`: it ends once past its
/// duration, so a lost packet cannot leave a peer rolling forever.
#[must_use]
pub fn advance_act(act: Option<MoveId>, t: f32, dt: f32) -> (Option<MoveId>, f32) {
    let t = t + dt;
    match act {
        Some(m) if t <= MoveTable::embedded().get(m).duration => (Some(m), t),
        _ => (None, 0.0),
    }
}

/// Whether to send `now`, `since` seconds after `last` went out.
#[must_use]
pub fn should_send(last: Option<Sent>, now: Sent, since: f32) -> bool {
    let Some(last) = last else {
        return true;
    };
    let moved = (0..3).any(|a| (now.pos[a] - last.pos[a]).abs() > 0.01)
        || (now.yaw - last.yaw).abs() > 0.01
        || (now.pitch - last.pitch).abs() > 0.01;
    // A move starting or ending goes out at once: peers see it on time.
    now.act != last.act || since >= KEEPALIVE || (moved && since >= SEND_EVERY)
}

/// Where to draw a remote player this frame: glides toward the latest pose,
/// snapping on teleports.
#[must_use]
pub fn glide(drawn: [f32; 3], target: [f32; 3], dt: f32) -> [f32; 3] {
    let far = (0..3).map(|a| (target[a] - drawn[a]).powi(2)).sum::<f32>() > SNAP * SNAP;
    if far {
        return target;
    }
    // Catches up within about one update interval and a half.
    std::array::from_fn(|a| crate::movement::approach(drawn[a], target[a], 12.0, dt))
}

#[cfg(test)]
mod tests {
    use super::*;
    use universe_procgen::moves::{MoveId, MoveTable};

    #[test]
    fn unknown_act_is_ignored() {
        assert_eq!(act_of(0), None);
        assert_eq!(act_of(u8::MAX), None);
        assert_eq!(act_of(MoveId::Roll.act()), Some(MoveId::Roll));
    }

    const HERE: Sent = Sent {
        pos: [1.0, 2.0, 3.0],
        yaw: 0.5,
        pitch: 0.0,
        act: 0,
    };

    #[test]
    fn a_new_move_is_sent_at_once() {
        let rolling = Sent {
            act: MoveId::Roll.act(),
            ..HERE
        };
        assert!(should_send(Some(HERE), rolling, 0.0));
        assert!(!should_send(Some(rolling), rolling, 0.0));
    }

    #[test]
    fn remote_move_ends_after_its_duration() {
        let d = MoveTable::embedded().get(MoveId::Roll).duration;
        assert_eq!(
            advance_act(Some(MoveId::Roll), 0.0, 0.1),
            (Some(MoveId::Roll), 0.1)
        );
        assert_eq!(advance_act(Some(MoveId::Roll), d, 0.1), (None, 0.0));
        assert_eq!(advance_act(None, 0.3, 0.1), (None, 0.0));
    }

    #[test]
    fn packet_velocity_is_steady_and_ignores_steps() {
        let v = packet_velocity([0.0, 10.0, 0.0], [0.16, 10.0, 0.0], 0.1, 1.05);
        assert!((v[0] - 1.6).abs() < 1e-4 && v[1].abs() < 1e-6, "{v:?}");
        let up = packet_velocity([0.0, 10.0, 0.0], [0.1, 11.0, 0.0], 0.1, 1.05);
        assert!(up[1].abs() < 1e-6, "a step up is not a jump: {up:?}");
        let fall = packet_velocity([0.0, 10.0, 0.0], [0.0, 8.0, 0.0], 0.1, 1.05);
        assert!((fall[1] + 20.0).abs() < 1e-3, "{fall:?}");
        let still = packet_velocity([0.0; 3], [5.0; 3], 0.0, 1.05);
        assert!(
            still.iter().all(|c| c.abs() < f32::EPSILON),
            "no time, no speed"
        );
    }

    #[test]
    fn poses_go_out_at_ten_hertz_and_only_when_they_change() {
        assert!(should_send(None, HERE, 0.0), "the first pose always goes");
        assert!(!should_send(Some(HERE), HERE, 0.5), "still: wait");
        assert!(should_send(Some(HERE), HERE, KEEPALIVE), "keepalive");
        let moved = Sent {
            pos: [1.2, 2.0, 3.0],
            ..HERE
        };
        assert!(!should_send(Some(HERE), moved, 0.05), "too soon");
        assert!(should_send(Some(HERE), moved, SEND_EVERY));
        let turned = Sent { yaw: 0.6, ..HERE };
        assert!(should_send(Some(HERE), turned, SEND_EVERY));
    }

    #[test]
    fn peers_only_edit_near_themselves_and_at_a_human_rate() {
        let mut b = EditBudget::default();
        assert!(!b.allow(None, [0, 0, 0]), "an unseen peer edits nothing");
        assert!(!b.allow(Some([0.0, 0.0, 0.0]), [40, 0, 0]), "out of reach");
        assert!(b.allow(Some([0.0, 0.0, 0.0]), [3, 1, -2]));
        let mut granted = 1;
        while b.allow(Some([0.0; 3]), [1, 0, 0]) {
            granted += 1;
            assert!(granted < 1000, "the budget must run out");
        }
        assert_eq!(granted, EDIT_BURST as i32);
        b.refill(0.5);
        let mut more = 0;
        while b.allow(Some([0.0; 3]), [1, 0, 0]) {
            more += 1;
        }
        assert_eq!(more, (EDIT_RATE * 0.5) as i32);
        b.refill(1e6);
        assert!(b.tokens <= EDIT_BURST);
    }

    #[test]
    fn a_full_table_gives_way_to_nearer_players() {
        assert_eq!(evict(&[5.0, 300.0, 40.0], 10.0), Some(1));
        assert_eq!(evict(&[5.0, 300.0, 40.0], 400.0), None);
        assert_eq!(evict(&[], 1.0), None);
    }

    #[test]
    fn remote_players_glide_but_snap_on_teleports() {
        let a = glide([0.0; 3], [1.0, 0.0, 0.0], 1.0 / 60.0);
        assert!(a[0] > 0.0 && a[0] < 1.0, "{a:?}");
        let mut p = [0.0f32; 3];
        for _ in 0..30 {
            p = glide(p, [1.0, 0.0, 0.0], 1.0 / 60.0);
        }
        assert!(
            (p[0] - 1.0).abs() < 0.01,
            "caught up in half a second: {p:?}"
        );
        #[allow(clippy::float_cmp, reason = "a snap copies the target exactly")]
        let snapped = glide([0.0; 3], [100.0, 0.0, 0.0], 0.016) == [100.0, 0.0, 0.0];
        assert!(snapped);
    }
}

/// A remote's velocity from two pose packets `elapsed` seconds apart. A
/// vertical move of at most `step` is a stair step, not a jump or a fall.
#[must_use]
pub fn packet_velocity(before: [f32; 3], after: [f32; 3], elapsed: f32, step: f32) -> [f32; 3] {
    if elapsed <= 0.0 || !elapsed.is_finite() {
        return [0.0; 3];
    }
    let mut d: [f32; 3] = std::array::from_fn(|a| after[a] - before[a]);
    if d[1].abs() <= step {
        d[1] = 0.0;
    }
    d.map(|c| c / elapsed)
}

pub use systems::PeersPlugin;

mod systems {
    use std::collections::HashMap;

    use bevy::prelude::*;
    use universe_net::protocol::{GameMessage, MATERIALS};
    use universe_procgen::voxel::Voxel;
    use universe_render::{DirtyChunks, InWorld, WorldCamera, WorldGen};

    use universe_procgen::moves::MoveId;

    use super::{
        EditBudget, MAX_PEERS, STALE, Sent, act_of, advance_act, evict, glide, packet_velocity,
        should_send,
    };
    use crate::avatar::{SURVIVOR_SCALE, turn_rate};
    use crate::character::{BodyState, Survivor, SurvivorAssets, lod_for, spawn_survivor};
    use crate::dialogue::News;
    use crate::moves::Moves;
    use crate::network::{Inbox, Network, Outbox};
    use crate::player::{Player, PlayerMove, STEP};
    use crate::settings::Settings;

    /// Vertical speed (m/s) above which a remote counts as airborne.
    const AIRBORNE: f32 = 1.5;

    /// Another player's avatar.
    #[derive(Component)]
    struct Remote {
        target: Vec3,
        yaw: f32,
        pitch: f32,
        /// Smoothed velocity from consecutive pose packets, m/s.
        vel: Vec3,
        silent: f32,
        budget: EditBudget,
        /// The move the peer reports and seconds into it, advanced locally.
        act: Option<MoveId>,
        act_t: f32,
    }

    /// Remote avatars by peer id.
    #[derive(Resource, Default)]
    struct Remotes(HashMap<String, Entity>);

    #[derive(Debug, Default)]
    pub struct PeersPlugin;

    impl Plugin for PeersPlugin {
        fn build(&self, app: &mut App) {
            app.init_resource::<Remotes>().add_systems(
                Update,
                (
                    send_pose.after(PlayerMove),
                    receive.run_if(resource_exists::<Network>),
                    move_remotes,
                )
                    .chain()
                    .in_set(InWorld),
            );
        }
    }

    fn send_pose(
        time: Res<Time>,
        net: Option<Res<Network>>,
        (player, moves): (Single<&Player>, Res<Moves>),
        mut outbox: ResMut<Outbox>,
        mut last: Local<(Option<Sent>, f32)>,
    ) {
        let Some(net) = net else {
            return;
        };
        let (sent, since) = &mut *last;
        *since += time.delta_secs();
        let b = &player.body;
        let now = Sent {
            pos: [b.pos[0], b.pos[1] - f64::from(b.half[1]), b.pos[2]],
            yaw: player.yaw,
            pitch: player.pitch,
            act: moves.current().map_or(0, MoveId::act),
        };
        if !should_send(*sent, now, *since) {
            return;
        }
        *sent = Some(now);
        *since = 0.0;
        let id = net.handle.local_peer_id().to_string();
        outbox.0.push(GameMessage::Pose {
            pos: now.pos,
            yaw: now.yaw,
            pitch: now.pitch,
            // Everyone plays the survivor; the field stays for older peers.
            skin: 0,
            act: now.act,
            act_t: moves.state.current.map_or(0, |(_, t)| {
                (t * 1000.0).clamp(0.0, f32::from(u16::MAX)) as u16
            }),
            name: id[id.len().saturating_sub(6)..].to_owned(),
        });
    }

    #[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
    fn receive(
        mut commands: Commands,
        inbox: Res<Inbox>,
        mut remotes: ResMut<Remotes>,
        mut avatars: Query<&mut Remote>,
        mut world: ResMut<WorldGen>,
        mut dirty: ResMut<DirtyChunks>,
        mut news: ResMut<News>,
        assets: Res<SurvivorAssets>,
        player: Single<&Player>,
    ) {
        let me = Vec3::new(
            player.body.pos[0] as f32,
            player.body.pos[1] as f32,
            player.body.pos[2] as f32,
        );
        for (peer, message) in &inbox.0 {
            match message {
                GameMessage::Pose {
                    pos,
                    yaw,
                    pitch,
                    act,
                    act_t,
                    ..
                } => {
                    let (act, act_t) = (act_of(*act), f32::from(*act_t) / 1000.0);
                    let target = Vec3::new(pos[0] as f32, pos[1] as f32, pos[2] as f32);
                    if let Some(mut r) = remotes.0.get(peer).and_then(|&e| avatars.get_mut(e).ok())
                    {
                        let est =
                            packet_velocity(r.target.to_array(), target.to_array(), r.silent, STEP);
                        r.vel = r.vel.lerp(Vec3::from_array(est), 0.5);
                        r.target = target;
                        r.yaw = *yaw;
                        r.pitch = *pitch;
                        r.silent = 0.0;
                        r.act = act;
                        r.act_t = act_t;
                        continue;
                    }
                    if remotes.0.len() >= MAX_PEERS {
                        let tracked: Vec<(String, Entity, f32)> = remotes
                            .0
                            .iter()
                            .filter_map(|(p, &e)| {
                                avatars
                                    .get(e)
                                    .ok()
                                    .map(|r| (p.clone(), e, r.target.distance(me)))
                            })
                            .collect();
                        let distances: Vec<f32> = tracked.iter().map(|t| t.2).collect();
                        let Some(i) = evict(&distances, target.distance(me)) else {
                            continue;
                        };
                        let (gone, entity, _) = &tracked[i];
                        commands.entity(*entity).despawn();
                        remotes.0.remove(gone);
                    }
                    let root = spawn_survivor(&mut commands, &assets, 2);
                    commands.entity(root).insert((
                        Remote {
                            target,
                            yaw: *yaw,
                            pitch: *pitch,
                            vel: Vec3::ZERO,
                            silent: 0.0,
                            budget: EditBudget::default(),
                            act,
                            act_t,
                        },
                        Transform::from_translation(target).with_scale(Vec3::splat(SURVIVOR_SCALE)),
                    ));
                    info!("avatar of {peer} at {target}");
                    remotes.0.insert(peer.clone(), root);
                    news.post(&["a traveller arrived".to_owned()]);
                }
                GameMessage::Edit { cell, voxel } if *voxel < MATERIALS => {
                    // Only a peer we can see, standing near the cell, at a
                    // human rate: a hostile peer cannot rewrite the world.
                    let sender = remotes.0.get(peer).and_then(|&e| avatars.get_mut(e).ok());
                    let allowed = sender.is_some_and(|mut r| {
                        let feet = r.target.to_array();
                        r.budget.allow(Some(feet), *cell)
                    });
                    if allowed {
                        debug!("{peer} set {cell:?} to {voxel}");
                        world.set(*cell, Voxel(*voxel), &mut dirty);
                    } else {
                        debug!("refused edit of {cell:?} from {peer}");
                    }
                }
                GameMessage::Edit { .. } => {}
                GameMessage::Chat(line) => {
                    let who = &peer[peer.len().saturating_sub(6)..];
                    news.post(&[format!("{who}: {line}")]);
                }
            }
        }
    }

    /// Glides remote avatars to their latest pose, animates them from how
    /// they move, and drops the silent ones.
    fn move_remotes(
        mut commands: Commands,
        time: Res<Time>,
        settings: Res<Settings>,
        mut remotes: ResMut<Remotes>,
        camera: Single<&Transform, (With<WorldCamera>, Without<Remote>)>,
        mut avatars: Query<(Entity, &mut Remote, &mut Transform, &mut Survivor)>,
    ) {
        let dt = time.delta_secs();
        for (entity, mut r, mut transform, mut survivor) in &mut avatars {
            r.silent += dt;
            r.budget.refill(dt);
            if r.silent > STALE {
                commands.entity(entity).despawn();
                remotes.0.retain(|_, e| *e != entity);
                continue;
            }
            let before = transform.translation;
            transform.translation =
                Vec3::from_array(glide(before.to_array(), r.target.to_array(), dt));
            let yaw_rate = turn_rate(transform.rotation.to_euler(EulerRot::YXZ).0, r.yaw, dt);
            transform.rotation = Quat::from_rotation_y(r.yaw);
            // Arrived and no newer packet: the peer has stopped.
            if transform.translation.distance(r.target) < 0.02 {
                r.vel = r.vel.lerp(Vec3::ZERO, (6.0 * dt).min(1.0));
            }
            let vel = r.vel;
            (r.act, r.act_t) = advance_act(r.act, r.act_t, dt);
            survivor.state = BodyState {
                speed: vel.xz().length(),
                grounded: vel.y.abs() < AIRBORNE,
                fall_speed: -vel.y,
                act: r.act,
                ..BodyState::default()
            };
            survivor.look_pitch = r.pitch;
            survivor.yaw_rate = yaw_rate;
            survivor.lod = lod_for(
                settings.quality,
                camera.translation.distance(transform.translation),
            );
        }
    }
}
