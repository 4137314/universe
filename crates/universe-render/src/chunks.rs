//! Streams generated voxel chunks around the world camera.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use universe_core::Seed;
use universe_procgen::mesh::{MeshData, mesh_chunk};
use universe_procgen::palette::Palette;
use universe_procgen::voxel::{CHUNK, Chunk, TerrainParams};

use crate::pixel::WorldCamera;
use crate::quality::Quality;

/// Material slots in the generated palette (rock, soil, surface, crystal).
const PALETTE_SLOTS: usize = 4;
/// Vertical chunk layers generated around the terrain.
const LAYERS: std::ops::RangeInclusive<i32> = 0..=2;

/// Everything needed to generate the current planet.
#[derive(Resource, Debug, Clone)]
pub struct WorldGen {
    pub seed: Seed,
    pub terrain: TerrainParams,
    pub palette: Palette,
}

impl WorldGen {
    #[must_use]
    pub fn new(seed: Seed) -> Self {
        Self {
            seed,
            terrain: TerrainParams::for_planet(seed),
            palette: Palette::generate(seed, PALETTE_SLOTS),
        }
    }
}

#[derive(Component)]
struct ChunkJob(Task<MeshData>);

#[derive(Resource, Default)]
struct LoadedChunks(HashMap<IVec3, Entity>);

#[derive(Resource)]
struct ChunkMaterial(Handle<StandardMaterial>);

/// Generates and meshes chunks on worker threads, unloads distant ones.
#[derive(Debug, Default)]
pub struct ChunkStreamingPlugin;

impl Plugin for ChunkStreamingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LoadedChunks>()
            .add_systems(Startup, setup_material)
            .add_systems(Update, (request_chunks, finish_chunks, unload_chunks));
    }
}

fn setup_material(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    // White base: the colour comes from the palette baked into vertex colours.
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    });
    commands.insert_resource(ChunkMaterial(material));
}

fn camera_chunk(transform: &Transform) -> IVec3 {
    (transform.translation / CHUNK as f32).floor().as_ivec3()
}

fn request_chunks(
    mut commands: Commands,
    gen_params: Res<WorldGen>,
    quality: Res<Quality>,
    mut loaded: ResMut<LoadedChunks>,
    camera: Single<&Transform, With<WorldCamera>>,
) {
    let centre = camera_chunk(&camera);
    let r = quality.view_radius();
    let mut wanted: Vec<IVec3> = (-r..=r)
        .flat_map(|dz| (-r..=r).map(move |dx| IVec2::new(dx, dz)))
        .filter(|d| d.length_squared() <= r * r)
        .flat_map(|d| LAYERS.map(move |y| IVec3::new(centre.x + d.x, y, centre.z + d.y)))
        .filter(|c| !loaded.0.contains_key(c))
        .collect();
    wanted.sort_by_key(|c| (c.xz() - centre.xz()).length_squared());

    let pool = AsyncComputeTaskPool::get();
    for coord in wanted.into_iter().take(quality.chunk_jobs_per_frame()) {
        let wg = gen_params.clone();
        let task = pool.spawn(async move {
            let chunk = Chunk::generate(wg.seed, coord.to_array(), &wg.terrain);
            mesh_chunk(&chunk, &wg.palette)
        });
        let entity = commands
            .spawn((
                ChunkJob(task),
                Transform::from_translation((coord * CHUNK as i32).as_vec3()),
                Visibility::default(),
            ))
            .id();
        loaded.0.insert(coord, entity);
    }
}

fn to_bevy_mesh(data: MeshData) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, data.colors)
    .with_inserted_indices(Indices::U32(data.indices))
}

fn finish_chunks(
    mut commands: Commands,
    mut jobs: Query<(Entity, &mut ChunkJob)>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<ChunkMaterial>,
) {
    for (entity, mut job) in &mut jobs {
        let Some(data) = check_ready(&mut job.0) else {
            continue;
        };
        let mut e = commands.entity(entity);
        e.remove::<ChunkJob>();
        debug!("chunk ready: {} triangles", data.indices.len() / 3);
        if !data.is_empty() {
            e.insert((
                Mesh3d(meshes.add(to_bevy_mesh(data))),
                MeshMaterial3d(material.0.clone()),
            ));
        }
    }
}

fn unload_chunks(
    mut commands: Commands,
    quality: Res<Quality>,
    mut loaded: ResMut<LoadedChunks>,
    camera: Single<&Transform, With<WorldCamera>>,
) {
    let centre = camera_chunk(&camera).xz();
    let keep = (quality.view_radius() + 2).pow(2);
    loaded.0.retain(|coord, entity| {
        let inside = (coord.xz() - centre).length_squared() <= keep;
        if !inside {
            commands.entity(*entity).despawn();
        }
        inside
    });
}
