//! Spawning and animating box models from `universe_procgen::creature`.

use bevy::prelude::*;
use universe_procgen::creature::{Model, Motion};

/// One animated box of a model.
#[derive(Component, Debug, Clone, Copy)]
pub struct Animated {
    /// Rest centre relative to the model root.
    rest: Vec3,
    half_height: f32,
    motion: Motion,
}

/// Walk-cycle state of a model root.
#[derive(Component, Debug, Default)]
pub struct Gait {
    /// Advances with distance walked, in cycles.
    pub phase: f32,
    /// 0 when standing, 1 at full stride.
    pub stride: f32,
}

/// Spawns a model's parts as children of `root`.
pub fn spawn_model(
    commands: &mut Commands,
    root: Entity,
    model: &Model,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    commands.entity(root).insert(Gait::default());
    for p in &model.parts {
        let [r, g, b] = p.color;
        let color = Color::srgb_u8(r, g, b);
        let material = materials.add(StandardMaterial {
            base_color: color,
            emissive: LinearRgba::from(color) * p.glow,
            perceptual_roughness: 0.6,
            metallic: 0.3,
            ..default()
        });
        let rest = Vec3::from_array(p.offset);
        let child = commands
            .spawn((
                Mesh3d(meshes.add(Cuboid::from_size(Vec3::from_array(p.size)))),
                MeshMaterial3d(material),
                Transform::from_translation(rest),
                Animated {
                    rest,
                    half_height: p.size[1] / 2.0,
                    motion: p.motion,
                },
            ))
            .id();
        commands.entity(root).add_child(child);
    }
}

/// Swings limbs around their top edge and bobs heads, by each root's gait.
pub fn animate(roots: Query<(&Gait, &Children)>, mut parts: Query<(&Animated, &mut Transform)>) {
    for (gait, children) in &roots {
        let t = gait.phase * std::f32::consts::TAU;
        for child in children {
            let Ok((a, mut transform)) = parts.get_mut(*child) else {
                continue;
            };
            match a.motion {
                Motion::Rigid => {}
                Motion::Swing { phase } => {
                    let angle = (t + phase * std::f32::consts::TAU).sin() * 0.7 * gait.stride;
                    let rotation = Quat::from_rotation_x(angle);
                    let top = a.rest + Vec3::Y * a.half_height;
                    transform.rotation = rotation;
                    transform.translation = top - rotation * Vec3::Y * a.half_height;
                }
                Motion::Bob => {
                    transform.translation =
                        a.rest + Vec3::Y * (2.0 * t).sin().abs() * 0.04 * gait.stride;
                }
            }
        }
    }
}
