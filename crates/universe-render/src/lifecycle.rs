//! When the world exists.
//!
//! The game may start on a menu, before any world is chosen. A world is loaded
//! by inserting [`WorldGen`]; the next frame runs [`WorldLoad`] (build world
//! resources and entities) and then [`WorldReady`] (things that need those,
//! such as the player on the camera). Per-frame world systems belong to the
//! [`InWorld`] set, which only runs while a world exists.

use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;

use crate::WorldGen;

/// Runs once when a world is inserted: create its resources and entities.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WorldLoad;

/// Runs once right after [`WorldLoad`]: spawn what depends on it.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WorldReady;

/// Present once [`WorldLoad`] and [`WorldReady`] have run.
#[derive(Resource, Debug)]
pub struct WorldLoaded;

/// Per-frame systems that need a loaded world.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct InWorld;

#[derive(Debug, Default)]
pub struct WorldLifecyclePlugin;

impl Plugin for WorldLifecyclePlugin {
    fn build(&self, app: &mut App) {
        app.init_schedule(WorldLoad)
            .init_schedule(WorldReady)
            // Not `WorldGen`: it can appear mid-frame, before the load ran.
            .configure_sets(Update, InWorld.run_if(resource_exists::<WorldLoaded>))
            .configure_sets(PostUpdate, InWorld.run_if(resource_exists::<WorldLoaded>))
            .add_systems(PreUpdate, load_world.run_if(resource_added::<WorldGen>));
    }
}

fn load_world(world: &mut World) {
    world.run_schedule(WorldLoad);
    world.run_schedule(WorldReady);
    world.insert_resource(WorldLoaded);
}
