//! Streams generated voxel chunks around the world camera.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use universe_core::Seed;
use universe_procgen::city::WorldParams;
use universe_procgen::edits::Edits;
use universe_procgen::mesh::{MeshData, mesh_chunk_where};
use universe_procgen::palette::Palette;
use universe_procgen::smooth::{is_natural, smooth_chunk};
use universe_procgen::texture::{Atlas, TILE, VARIANTS};
use universe_procgen::voxel::{CHUNK, Chunk, MATERIALS, Voxel};

use crate::lifecycle::{InWorld, WorldLoad};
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
    /// Player changes; shared copy-on-write with in-flight chunk jobs.
    pub edits: Arc<Edits>,
}

impl WorldGen {
    #[must_use]
    pub fn new(seed: Seed) -> Self {
        Self {
            world: WorldParams::new(seed),
            palette: Palette::generate(seed, PALETTE_SLOTS),
            edits: Arc::default(),
        }
    }

    /// A world of a given generation (1 intact, 2 ruins) with saved edits.
    #[must_use]
    pub fn generated(seed: Seed, generation: u8, edits: universe_procgen::edits::Edits) -> Self {
        Self {
            world: WorldParams::with_generation(seed, generation),
            edits: Arc::new(edits),
            ..Self::new(seed)
        }
    }

    /// A world with the player's saved edits applied.
    #[must_use]
    pub fn with_edits(seed: Seed, edits: universe_procgen::edits::Edits) -> Self {
        Self {
            edits: Arc::new(edits),
            ..Self::new(seed)
        }
    }

    /// The voxel at a world cell, player edits included.
    #[must_use]
    pub fn voxel(&self, x: i32, y: i32, z: i32) -> Voxel {
        self.edits.voxel_at(&self.world, [x, y, z])
    }

    /// Changes a cell and queues the affected chunks for remeshing.
    pub fn set(&mut self, cell: [i32; 3], voxel: Voxel, dirty: &mut DirtyChunks) {
        let chunks = Arc::make_mut(&mut self.edits).set(cell, voxel);
        dirty.0.extend(chunks.into_iter().map(IVec3::from_array));
    }
}

/// Chunks whose voxels changed and must be meshed again.
#[derive(Resource, Debug, Default)]
pub struct DirtyChunks(pub Vec<IVec3>);

/// Meshes of one chunk: crisp cubes, and smooth ground on modern presets.
struct ChunkMeshes {
    cubes: MeshData,
    smooth: Option<MeshData>,
}

#[derive(Component)]
struct ChunkJob(Task<ChunkMeshes>);

/// The smooth-ground child of a chunk.
#[derive(Component)]
struct SmoothPart;

/// Vertex-coloured material for smooth ground, and each material's colour.
#[derive(Resource)]
struct SmoothMaterial {
    handle: Handle<StandardMaterial>,
    colors: Arc<[[f32; 4]; MATERIALS]>,
}

#[derive(Resource, Default)]
struct LoadedChunks(HashMap<IVec3, Entity>);

#[derive(Resource)]
struct ChunkMaterial(Handle<StandardMaterial>);

/// The albedo atlas, for UI icons of voxel materials.
#[derive(Resource, Debug, Clone)]
pub struct AtlasImage {
    pub albedo: Handle<Image>,
}

impl AtlasImage {
    /// Pixel rectangle of a material's tile in the atlas.
    #[must_use]
    pub fn tile_rect(material: u8) -> Rect {
        let x = f32::from(material) * TILE as f32;
        Rect::new(x, 0.0, x + TILE as f32, TILE as f32)
    }
}

/// Generates and meshes chunks on worker threads, unloads distant ones.
#[derive(Debug, Default)]
pub struct ChunkStreamingPlugin;

impl Plugin for ChunkStreamingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LoadedChunks>()
            .init_resource::<DirtyChunks>()
            .add_systems(WorldLoad, setup_material)
            .add_systems(
                Update,
                (
                    restyle,
                    remesh_dirty,
                    request_chunks,
                    finish_chunks,
                    unload_chunks,
                )
                    .chain()
                    .in_set(InWorld),
            );
    }
}

/// Brightness of emissive texels (neon, lit windows) in HDR; bloom picks them up.
const EMISSIVE_STRENGTH: f32 = 8.0;

fn atlas_image(data: Vec<u8>, width: u32, format: TextureFormat) -> Image {
    Image::new(
        Extent3d {
            width,
            height: TILE * VARIANTS,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        format,
        // The main-world copy (18 KiB) lets UI icons measure their tiles.
        RenderAssetUsages::default(),
    )
}

fn setup_material(
    mut commands: Commands,
    world: Res<WorldGen>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let atlas = Atlas::generate(world.world.seed, &world.palette);
    commands.insert_resource(SmoothMaterial {
        handle: materials.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.85,
            metallic: 0.0,
            reflectance: 0.35,
            ..default()
        }),
        colors: Arc::new(atlas.mean_colors()),
    });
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
    commands.insert_resource(AtlasImage {
        albedo: albedo.clone(),
    });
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
    smooth: Res<SmoothMaterial>,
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

    for coord in wanted.into_iter().take(quality.chunk_jobs_per_frame()) {
        let entity = commands
            .spawn((
                spawn_job(&gen_params, coord, smooth_colors(*quality, &smooth)),
                Transform::from_translation((coord * CHUNK as i32).as_vec3()),
                Visibility::default(),
            ))
            .id();
        loaded.0.insert(coord, entity);
    }
}

/// The colours to mesh smooth ground with, if the preset wants it.
fn smooth_colors(quality: Quality, smooth: &SmoothMaterial) -> Option<Arc<[[f32; 4]; MATERIALS]>> {
    quality.smooth_terrain().then(|| Arc::clone(&smooth.colors))
}

fn spawn_job(
    world: &WorldGen,
    coord: IVec3,
    smooth: Option<Arc<[[f32; 4]; MATERIALS]>>,
) -> ChunkJob {
    let (params, edits) = (world.world, Arc::clone(&world.edits));
    ChunkJob(AsyncComputeTaskPool::get().spawn(async move {
        let mut chunk = Chunk::generate(&params, coord.to_array());
        edits.apply(&mut chunk);
        let base = coord * CHUNK as i32;
        let at =
            |x: i32, y: i32, z: i32| edits.voxel_at(&params, [base.x + x, base.y + y, base.z + z]);
        match smooth {
            Some(colors) => ChunkMeshes {
                cubes: mesh_chunk_where(
                    &chunk,
                    |x, y, z| at(x, y, z).is_solid(),
                    |v| !is_natural(v),
                ),
                smooth: Some(smooth_chunk(&chunk, at, &colors)),
            },
            None => ChunkMeshes {
                cubes: mesh_chunk_where(&chunk, |x, y, z| at(x, y, z).is_solid(), |_| true),
                smooth: None,
            },
        }
    }))
}

/// Remeshes everything when the preset switches between cubes and smooth ground.
fn restyle(
    quality: Res<Quality>,
    loaded: Res<LoadedChunks>,
    mut dirty: ResMut<DirtyChunks>,
    mut last: Local<Option<bool>>,
) {
    let smooth = quality.smooth_terrain();
    if last.replace(smooth).is_some_and(|was| was != smooth) {
        dirty.0.extend(loaded.0.keys().copied());
    }
}

/// Re-meshes edited chunks in place; the old mesh stays until the new one is
/// ready, so edits never flicker.
fn remesh_dirty(
    mut commands: Commands,
    world: Res<WorldGen>,
    quality: Res<Quality>,
    smooth: Res<SmoothMaterial>,
    mut dirty: ResMut<DirtyChunks>,
    loaded: Res<LoadedChunks>,
) {
    for coord in dirty.0.drain(..) {
        if let Some(&entity) = loaded.0.get(&coord) {
            commands.entity(entity).insert(spawn_job(
                &world,
                coord,
                smooth_colors(*quality, &smooth),
            ));
        }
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
    smooth_material: Res<SmoothMaterial>,
) {
    for (entity, mut job) in &mut jobs {
        let Some(ChunkMeshes {
            cubes: data,
            smooth,
        }) = check_ready(&mut job.0)
        else {
            continue;
        };
        let mut e = commands.entity(entity);
        e.remove::<ChunkJob>();
        e.despawn_related::<Children>();
        if let Some(ground) = smooth.filter(|m| !m.is_empty()) {
            e.with_child((
                SmoothPart,
                Mesh3d(meshes.add(to_bevy_mesh(ground))),
                MeshMaterial3d(smooth_material.handle.clone()),
                Transform::default(),
            ));
        }
        debug!("chunk ready: {} triangles", data.indices.len() / 3);
        if data.is_empty() {
            e.remove::<(Mesh3d, MeshMaterial3d<StandardMaterial>)>();
        } else {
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
