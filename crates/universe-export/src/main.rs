//! `universe-export`: writes the game's deterministic content as glTF 2.0
//! binary files, for Blender (see `tools/blender`) or any glTF tool.
//!
//! The same seed always produces the same bytes; the content id printed on
//! stderr is what peers use to name and verify a file.

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use universe_core::Seed;
use universe_procgen::anim::clips;
use universe_procgen::city::WorldParams;
use universe_procgen::creature::{alien, player_skin};
use universe_procgen::gltf::{content_id, mesh_glb, model_glb};
use universe_procgen::mesh::{MeshData, mesh_chunk};
use universe_procgen::palette::Palette;
use universe_procgen::smooth::smooth_chunk;
use universe_procgen::texture::Atlas;
use universe_procgen::voxel::{CHUNK, Chunk, MATERIALS};

#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    what: What,
    /// Output file.
    #[arg(short, long, default_value = "out.glb", global = true)]
    output: PathBuf,
}

#[derive(Subcommand, Debug)]
enum What {
    /// An alien species, with idle, walk, hit, die and attack clips.
    Creature { seed: u64 },
    /// The player's suit for a skin seed, with its clips.
    Player { skin: u32 },
    /// One 32³ terrain chunk of a planet (cubes, or `--smooth` ground).
    #[command(allow_negative_numbers = true)]
    Chunk {
        seed: u64,
        x: i32,
        y: i32,
        z: i32,
        #[arg(long)]
        smooth: bool,
    },
}

/// Bakes material colours into a cube mesh's light-only vertex colours, read
/// from the atlas tile each vertex samples.
fn colour_cubes(mut mesh: MeshData, colors: &[[f32; 4]; MATERIALS]) -> MeshData {
    for (c, uv) in mesh.colors.iter_mut().zip(&mesh.uvs) {
        let material = ((uv[0] * MATERIALS as f32) as usize).min(MATERIALS - 1);
        let m = colors[material];
        *c = [c[0] * m[0], c[1] * m[1], c[2] * m[2], 1.0];
    }
    mesh
}

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    let bytes = match cli.what {
        What::Creature { seed } => {
            let model = alien(Seed(seed)).1;
            model_glb(&format!("species-{seed:x}"), &model, &clips(&model))
        }
        What::Player { skin } => {
            let model = player_skin(Seed(u64::from(skin)));
            model_glb(&format!("player-{skin}"), &model, &clips(&model))
        }
        What::Chunk {
            seed,
            x,
            y,
            z,
            smooth,
        } => {
            let world = WorldParams::new(Seed(seed));
            let chunk = Chunk::generate(&world, [x, y, z]);
            let base = [x, y, z].map(|k| k * CHUNK as i32);
            let at = |dx: i32, dy: i32, dz: i32| {
                world.voxel_at(base[0] + dx, base[1] + dy, base[2] + dz)
            };
            let colors =
                Atlas::generate(Seed(seed), &Palette::generate(Seed(seed), 4)).mean_colors();
            let mesh = if smooth {
                smooth_chunk(&chunk, at, &colors)
            } else {
                colour_cubes(
                    mesh_chunk(&chunk, |a, b, c| at(a, b, c).is_solid()),
                    &colors,
                )
            };
            mesh_glb(&format!("chunk-{x}-{y}-{z}"), &mesh)
        }
    };
    if let Err(e) = std::fs::write(&cli.output, &bytes) {
        eprintln!("cannot write {}: {e}", cli.output.display());
        return std::process::ExitCode::FAILURE;
    }
    eprintln!(
        "{} bytes, content id {:016x} -> {}",
        bytes.len(),
        content_id(&bytes),
        cli.output.display()
    );
    std::process::ExitCode::SUCCESS
}
