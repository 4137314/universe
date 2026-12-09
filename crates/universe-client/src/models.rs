//! Spawning and animating box models from `universe_procgen::creature`.

use bevy::prelude::*;
use universe_procgen::anim::{ATTACK_TIME, Action, AnimState, HIT_TIME, pose};
use universe_procgen::creature::Model;

/// One animated box of a model: its index in the model's parts.
#[derive(Component, Debug, Clone, Copy)]
pub struct Animated(usize);

/// The model a root animates, and its animation state (see
/// `universe_procgen::anim`: the same pose function the glTF export samples).
#[derive(Component, Debug, Clone)]
pub struct Rig(pub Model);

/// Walk-cycle state of a model root.
#[derive(Component, Debug)]
pub struct Gait {
    /// Advances with distance walked, in cycles.
    pub phase: f32,
    /// 0 when standing, 1 at full stride.
    pub stride: f32,
    /// Seconds alive (breathing).
    pub time: f32,
    pub action: Action,
}

impl Default for Gait {
    fn default() -> Self {
        Self {
            phase: 0.0,
            stride: 0.0,
            time: 0.0,
            action: Action::Move,
        }
    }
}

impl Gait {
    #[must_use]
    pub fn state(&self) -> AnimState {
        AnimState {
            phase: self.phase,
            stride: self.stride,
            time: self.time,
            action: self.action,
        }
    }

    /// Advances clocks; a finished flinch or lunge returns to moving.
    pub fn tick(&mut self, dt: f32) {
        self.time += dt;
        self.action = match self.action {
            Action::Hit(t) if t + dt >= HIT_TIME => Action::Move,
            Action::Hit(t) => Action::Hit(t + dt),
            Action::Attack(t) if t + dt >= ATTACK_TIME => Action::Move,
            Action::Attack(t) => Action::Attack(t + dt),
            Action::Die(t) => Action::Die(t + dt),
            Action::Move => Action::Move,
        };
    }
}

/// Spawns a model's parts as children of `root`.
pub fn spawn_model(
    commands: &mut Commands,
    root: Entity,
    model: &Model,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    commands
        .entity(root)
        .insert((Gait::default(), Rig(model.clone())));
    for (i, p) in model.parts.iter().enumerate() {
        let [r, g, b] = p.color;
        let color = Color::srgb_u8(r, g, b);
        let material = materials.add(StandardMaterial {
            base_color: color,
            emissive: LinearRgba::from(color) * p.glow,
            perceptual_roughness: 0.6,
            metallic: 0.3,
            ..default()
        });
        let child = commands
            .spawn((
                Mesh3d(meshes.add(Cuboid::from_size(Vec3::from_array(p.size)))),
                MeshMaterial3d(material),
                Transform::from_translation(Vec3::from_array(p.offset)),
                Animated(i),
            ))
            .id();
        commands.entity(root).add_child(child);
    }
}

/// Poses every part from its root's gait.
pub fn animate(
    time: Res<Time>,
    mut roots: Query<(&mut Gait, &Rig, &Children)>,
    mut parts: Query<(&Animated, &mut Transform)>,
) {
    let dt = time.delta_secs();
    for (mut gait, rig, children) in &mut roots {
        gait.tick(dt);
        let (root, joints) = pose(&rig.0, &gait.state());
        let root_rotation = Quat::from_array(root.rotation);
        for child in children {
            let Ok((part, mut transform)) = parts.get_mut(*child) else {
                continue;
            };
            let j = joints[part.0];
            transform.rotation = root_rotation * Quat::from_array(j.rotation);
            transform.translation = Vec3::from_array(root.apply(j.translation));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flinches_end_and_deaths_keep_counting() {
        let mut g = Gait {
            action: Action::Hit(0.0),
            ..Gait::default()
        };
        g.tick(HIT_TIME * 0.5);
        assert!(matches!(g.action, Action::Hit(_)));
        g.tick(HIT_TIME);
        assert_eq!(g.action, Action::Move);
        g.action = Action::Attack(0.0);
        g.tick(ATTACK_TIME * 0.5);
        assert!(matches!(g.action, Action::Attack(_)));
        g.tick(ATTACK_TIME);
        assert_eq!(g.action, Action::Move, "lunges end too");
        g.action = Action::Die(0.0);
        g.tick(5.0);
        assert_eq!(g.action, Action::Die(5.0));
    }
}
