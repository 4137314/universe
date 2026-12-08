//! Streams generated voxel chunks around the world camera.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use universe_core::Seed;
use universe_procgen::city::WorldParams;
use universe_procgen::mesh::{MeshData, mesh_chunk};
use universe_procgen::palette::Palette;
use universe_procgen::texture::{Atlas, TILE};
use universe_procgen::voxel::{CHUNK, Chunk};

use crate::pixel::WorldCamera;
use crate::quality::Quality;

/// Material slots in the generated palette (rock, soil, surface, crystal).
const PALETTE_SLOTS: usize = 4;
/// Vertical chunk layers generated: terrain and the tallest towers fit in 128.
const LAYERS: std::ops::RangeInclusive<i32> = 0..=3;

/// Everything needed to generate the current planet.
#[derive(Resource, Debug, Clone)]
pub struct WorldGen {
    pub world: WorldParams,
    pub palette: Palette,
}

impl WorldGen {
    #[must_use]
    pub fn new(seed: Seed) -> Self {
        Self {
            world: WorldParams::new(seed),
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

/// Brightness of emissive texels (neon, lit windows) in HDR; bloom picks them up.
const EMISSIVE_STRENGTH: f32 = 8.0;

fn atlas_image(data: Vec<u8>, width: u32, format: TextureFormat) -> Image {
    Image::new(
        Extent3d {
            width,
            height: TILE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        format,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn setup_material(
    mut commands: Commands,
    world: Res<WorldGen>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let atlas = Atlas::generate(world.world.seed, &world.palette);
    let albedo = images.add(atlas_image(
        atlas.albedo,
        atlas.size,
        TextureFormat::Rgba8UnormSrgb,
    ));
    let emissive = images.add(atlas_image(
        atlas.emissive,
        atlas.size,
        TextureFormat::Rgba8UnormSrgb,
    ));
    let metal_rough = images.add(atlas_image(
        atlas.metal_rough,
        atlas.size,
        TextureFormat::Rgba8Unorm,
    ));
    let material = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        base_color_texture: Some(albedo),
        emissive: LinearRgba::rgb(EMISSIVE_STRENGTH, EMISSIVE_STRENGTH, EMISSIVE_STRENGTH),
        emissive_texture: Some(emissive),
        // Both scaled per texel by the metallic-roughness texture.
        metallic: 1.0,
        perceptual_roughness: 1.0,
        metallic_roughness_texture: Some(metal_rough),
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
            let chunk = Chunk::generate(&wg.world, coord.to_array());
            let base = coord * CHUNK as i32;
            mesh_chunk(&chunk, |x, y, z| {
                wg.world
                    .voxel_at(base.x + x, base.y + y, base.z + z)
                    .is_solid()
            })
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
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs)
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
