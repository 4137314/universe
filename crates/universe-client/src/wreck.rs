//! The survivor's crashed ship: where it lies, its model, and repairing it.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use universe_procgen::craft::{Cargo, Station};
use universe_procgen::knowledge::{Graph, Mind};
use universe_procgen::wreck::{Condition, Part, Wreck, repair};

/// The wreck as saved: what is broken and where it lies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedWreck {
    pub wreck: Wreck,
    /// Body centre.
    pub pos: [f64; 3],
}

/// The wreck in this world, if any.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct Wreckage(pub Option<SavedWreck>);

/// Repairs part `index` (of [`Part::ALL`]) if the survivor knows how, carries
/// the materials and has the station at hand; returns what was done.
///
/// # Errors
/// Why it cannot be repaired, for the HUD.
pub fn try_repair(
    w: &mut SavedWreck,
    index: usize,
    cargo: &mut Cargo,
    mind: &Mind,
    stations: &[Station],
) -> Result<String, String> {
    let part = *Part::ALL.get(index).ok_or("no such part")?;
    let condition = w.wreck.parts[index];
    let fix = repair(part, condition).ok_or_else(|| format!("the {} works", part.name()))?;
    if !mind.can_repair(Graph::embedded(), &fix.id) {
        return Err(format!(
            "I do not know how to repair the {} yet",
            part.name()
        ));
    }
    cargo
        .pay(fix.station, &fix.inputs, stations)
        .map_err(|e| format!("{}: {e}", part.name()))?;
    w.wreck.parts[index] = Condition::Ok;
    Ok(match condition {
        Condition::Destroyed => format!("rebuilt the {}", part.name()),
        _ => format!("repaired the {}", part.name()),
    })
}

/// The wreck's model in the world.
#[derive(Component)]
struct WreckModel;

#[derive(Debug, Default)]
pub struct WreckPlugin;

impl Plugin for WreckPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Wreckage>()
            .add_systems(Update, model.in_set(universe_render::InWorld));
    }
}

/// How close the survivor must be to work on the wreck, metres.
pub const WORK_REACH: f64 = 10.0;

/// Whether `pos` is close enough to the wreck to repair it.
#[must_use]
pub fn within_reach(w: &SavedWreck, pos: [f64; 3]) -> bool {
    let d: f64 = (0..3).map(|i| (w.pos[i] - pos[i]).powi(2)).sum();
    d.sqrt() <= WORK_REACH
}

/// The shuttle on its side, scorched; respawned when the wreck changes.
fn model(
    mut commands: Commands,
    wreckage: Res<Wreckage>,
    models: Query<Entity, With<WreckModel>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !wreckage.is_changed() {
        return;
    }
    for e in &models {
        commands.entity(e).despawn();
    }
    let Some(w) = &wreckage.0 else { return };
    let scorched = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.3, 0.29),
        metallic: 0.7,
        perceptual_roughness: 0.7,
        ..default()
    });
    let dark = materials.add(StandardMaterial {
        base_color: Color::srgb(0.08, 0.08, 0.09),
        metallic: 0.5,
        perceptual_roughness: 0.8,
        ..default()
    });
    let at = Vec3::new(w.pos[0] as f32, w.pos[1] as f32, w.pos[2] as f32);
    commands
        .spawn((
            WreckModel,
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_z(1.4) * Quat::from_rotation_x(0.15)),
            Visibility::default(),
        ))
        .with_children(|p| {
            let mut part = |mesh: Mesh, material: &Handle<StandardMaterial>, y: f32| {
                p.spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(material.clone()),
                    Transform::from_xyz(0.0, y, 0.0),
                ));
            };
            // Tank and cabin of the shuttle, cone torn open, nozzle dark.
            part(Cylinder::new(1.6, 6.0).into(), &scorched, 0.0);
            part(Cylinder::new(1.4, 2.2).into(), &dark, 4.1);
            part(
                Cone {
                    radius: 1.4,
                    height: 1.8,
                }
                .into(),
                &scorched,
                6.1,
            );
            part(Cylinder::new(0.9, 0.9).into(), &dark, -3.4);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use universe_core::Seed;
    use universe_procgen::matter::Resource;

    fn broken_reactor() -> SavedWreck {
        let mut wreck = Wreck::generate(Seed(1));
        wreck.parts = [Condition::Ok; 6];
        wreck.parts[1] = Condition::Damaged;
        SavedWreck {
            wreck,
            pos: [0.0; 3],
        }
    }

    #[test]
    fn repairing_needs_knowledge_materials_and_station() {
        let g = Graph::embedded();
        let mut w = broken_reactor();
        let mut cargo = Cargo::default();
        for (r, kg) in [
            (Resource::Iron, 3.0),
            (Resource::Copper, 1.5),
            (Resource::Silicon, 0.5),
        ] {
            cargo.store(r, kg);
        }
        let mut mind = Mind::starting(g, Seed(2));
        let bench = [Station::Hand, Station::Workbench];
        assert!(
            try_repair(&mut w, 1, &mut cargo, &mind, &bench).is_err(),
            "no knowledge"
        );
        mind.known.insert("electric_motors".into());
        assert!(
            try_repair(&mut w, 1, &mut cargo, &mind, &[Station::Hand]).is_err(),
            "no bench"
        );
        assert!(try_repair(&mut w, 1, &mut cargo, &mind, &bench).is_ok());
        assert!(w.wreck.whole());
        assert!(cargo.kg(Resource::Iron) < 1e-3);
        assert!(
            try_repair(&mut w, 0, &mut cargo, &mind, &bench).is_err(),
            "nothing to fix"
        );
    }
}
