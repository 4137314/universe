//! Parametric PBR texture atlas.
//!
//! One `TILE`×`TILE` tile per voxel material, laid out in a single row. Three
//! RGBA8 images share the layout: albedo (sRGB), emissive (sRGB) and
//! metallic-roughness (linear, glTF channels: G = roughness, B = metallic).

use crate::palette::Palette;
use crate::voxel::MATERIALS;
use universe_core::Seed;

/// Edge length of one material tile, in texels.
pub const TILE: u32 = 16;
/// Seeded variants of every tile, stacked as rows, so neighbouring voxels of
/// one material do not repeat the same pattern.
pub const VARIANTS: u32 = 4;

/// The variant a world cell uses: a cheap, well-mixed hash of its coordinates.
#[must_use]
pub fn variant_of(cell: [i32; 3]) -> u8 {
    let h = universe_core::splitmix64(
        (cell[0] as u64).wrapping_mul(0x9E37_79B9)
            ^ (cell[1] as u64).wrapping_mul(0x85EB_CA6B) << 21
            ^ (cell[2] as u64).wrapping_mul(0xC2B2_AE35) << 42,
    );
    (h % u64::from(VARIANTS)) as u8
}

/// Generated texture atlas.
#[derive(Debug, Clone, PartialEq)]
pub struct Atlas {
    /// Width in texels (`TILE * MATERIALS`); the height is `TILE * VARIANTS`.
    pub size: u32,
    pub albedo: Vec<u8>,
    pub emissive: Vec<u8>,
    pub metal_rough: Vec<u8>,
}

impl Atlas {
    /// Generates every material tile from the seed and the planet palette.
    #[must_use]
    pub fn generate(seed: Seed, palette: &Palette) -> Self {
        let size = TILE * MATERIALS as u32;
        let len = (size * TILE * VARIANTS * 4) as usize;
        let mut atlas = Self {
            size,
            albedo: vec![0; len],
            emissive: vec![0; len],
            metal_rough: vec![0; len],
        };
        let seed = seed.derive("atlas");
        let mut rng = seed.derive("neon").rng();
        // Cyberpunk neon: magenta, cyan or a seeded hue, always fully saturated.
        let neon_hue = match rng.next_u64() % 3 {
            0 => 0.88,
            1 => 0.5,
            _ => rng.next_f32(),
        };
        for (material, variant) in
            (0..MATERIALS as u8).flat_map(|m| (0..VARIANTS).map(move |v| (m, v)))
        {
            let tile_seed = seed.derive_coords([i32::from(material), variant as i32, 0]);
            for y in 0..TILE {
                for x in 0..TILE {
                    let t = texel(material, x, y, tile_seed, palette, neon_hue);
                    let row = variant * TILE + y;
                    let i = ((row * size + u32::from(material) * TILE + x) * 4) as usize;
                    atlas.albedo[i..i + 4].copy_from_slice(&[
                        t.albedo[0],
                        t.albedo[1],
                        t.albedo[2],
                        255,
                    ]);
                    atlas.emissive[i..i + 4].copy_from_slice(&[
                        t.emissive[0],
                        t.emissive[1],
                        t.emissive[2],
                        255,
                    ]);
                    atlas.metal_rough[i..i + 4].copy_from_slice(&[0, t.roughness, t.metallic, 255]);
                }
            }
        }
        atlas
    }

    /// Mean linear RGBA of each material over all its variants, for meshes
    /// that colour by vertex instead of sampling the atlas.
    #[must_use]
    pub fn mean_colors(&self) -> [[f32; 4]; MATERIALS] {
        let linear = |c: u8| {
            let c = f32::from(c) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        std::array::from_fn(|m| {
            let mut sum = [0.0f32; 3];
            let mut n = 0.0f32;
            for row in 0..TILE * VARIANTS {
                for x in 0..TILE {
                    let i = ((row * self.size + m as u32 * TILE + x) * 4) as usize;
                    for (k, total) in sum.iter_mut().enumerate() {
                        *total += linear(self.albedo[i + k]);
                    }
                    n += 1.0;
                }
            }
            [sum[0] / n, sum[1] / n, sum[2] / n, 1.0]
        })
    }

    /// Texture coordinates of a material variant's tile: `[u0, v0, u1, v1]`, inset by a
    /// hundredth of a texel so nearest sampling never reads the neighbour tile.
    #[must_use]
    pub fn tile_uv(material: u8, variant: u8) -> [f32; 4] {
        let width = (TILE * MATERIALS as u32) as f32;
        let height = (TILE * VARIANTS) as f32;
        let inset = 0.01;
        let u0 = f32::from(material) * TILE as f32;
        let v0 = f32::from(variant) * TILE as f32;
        [
            (u0 + inset) / width,
            (v0 + inset) / height,
            (u0 + TILE as f32 - inset) / width,
            (v0 + TILE as f32 - inset) / height,
        ]
    }
}

struct Texel {
    albedo: [u8; 3],
    emissive: [u8; 3],
    roughness: u8,
    metallic: u8,
}

impl Texel {
    fn matte(albedo: [u8; 3], roughness: f32) -> Self {
        Self {
            albedo,
            emissive: [0; 3],
            roughness: unit(roughness),
            metallic: 0,
        }
    }
}

fn unit(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn noise(seed: Seed, x: u32, y: u32, salt: i32) -> f32 {
    seed.derive_coords([x as i32, y as i32, salt])
        .rng()
        .next_f32()
}

fn scale(c: [u8; 3], k: f32) -> [u8; 3] {
    c.map(|v| unit(f32::from(v) / 255.0 * k))
}

fn to_srgb8(linear: [f32; 3]) -> [u8; 3] {
    linear.map(|c| {
        let s = if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        unit(s)
    })
}

fn hue_rgb(h: f32) -> [u8; 3] {
    let f = |n: f32| {
        let k = (n + h * 6.0).rem_euclid(6.0);
        1.0 - (k.min(4.0 - k).clamp(0.0, 1.0))
    };
    [unit(f(5.0)), unit(f(3.0)), unit(f(1.0))]
}

/// Natural materials: a palette ramp picked per texel by noise.
fn natural(ramp: &crate::palette::Ramp, n: f32, roughness: f32) -> Texel {
    let shade = 1 + (n * 3.0) as usize; // middle shades, extremes left to lighting
    Texel::matte(to_srgb8(ramp[shade.min(4)]), roughness)
}

fn texel(material: u8, x: u32, y: u32, seed: Seed, palette: &Palette, neon_hue: f32) -> Texel {
    let n = noise(seed, x, y, 0);
    let edge = x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1;
    match material {
        1 => natural(palette.ramp(0), n, 0.95),
        2 => natural(palette.ramp(1), n, 1.0),
        3 => natural(palette.ramp(2), n, 0.9),
        4 => {
            let mut t = natural(palette.ramp(3), n, 0.2);
            t.emissive = scale(t.albedo, 0.25);
            t
        }
        // Concrete: speckled grey, formwork seam along the bottom row.
        5 => {
            let g = 92.0 + 34.0 * n - if y == TILE - 1 { 30.0 } else { 0.0 };
            Texel::matte([g as u8, g as u8, (g + 4.0) as u8], 0.9)
        }
        // Panel: dark blue-grey metal, bevelled seams, rivets, vent slots.
        6 => {
            let base = [52, 58, 70];
            let rivet = [2, TILE - 3].contains(&x) && [2, TILE - 3].contains(&y);
            let vent = (5..11).contains(&x) && (6..10).contains(&y) && y.is_multiple_of(2);
            let c = if x == 0 || y == 0 {
                scale(base, 0.55)
            } else if x == TILE - 1 || y == TILE - 1 {
                scale(base, 1.35)
            } else if rivet {
                scale(base, 1.6)
            } else if vent {
                scale(base, 0.35)
            } else {
                scale(base, 0.92 + 0.16 * n)
            };
            Texel {
                albedo: c,
                emissive: [0; 3],
                roughness: unit(0.35 + 0.2 * n),
                metallic: unit(0.9),
            }
        }
        // Glass: framed panes, a seeded share of them lit from inside.
        7 => {
            if edge || x == TILE / 2 || y == TILE / 2 {
                return Texel {
                    albedo: [40, 44, 52],
                    emissive: [0; 3],
                    roughness: unit(0.5),
                    metallic: unit(0.8),
                };
            }
            let pane = i32::from(x > TILE / 2) + 2 * i32::from(y > TILE / 2);
            let lit = noise(seed, 0, 0, 10 + pane) < 0.45;
            let warm = noise(seed, 0, 0, 20 + pane) < 0.6;
            let light = if warm {
                [255, 176, 96]
            } else {
                [120, 220, 255]
            };
            Texel {
                albedo: if lit { scale(light, 0.5) } else { [14, 22, 34] },
                emissive: if lit {
                    scale(light, 0.55 + 0.1 * n)
                } else {
                    [0; 3]
                },
                roughness: unit(0.05),
                metallic: unit(0.1),
            }
        }
        // Neon: a bright tube across the middle, glowing housing around it.
        8 => {
            let c = hue_rgb(neon_hue);
            let tube = (6..10).contains(&y);
            Texel {
                albedo: c,
                // The tube core burns towards white, the housing glows in the hue.
                emissive: if tube {
                    c.map(|v| v.max(200))
                } else {
                    scale(c, 0.35)
                },
                roughness: unit(0.3),
                metallic: 0,
            }
        }
        // Wet asphalt: dark, glossy, sparse aggregate flecks.
        9 => {
            let g = if n > 0.97 { 70.0 } else { 26.0 + 14.0 * n };
            Texel::matte([g as u8, g as u8, (g + 3.0) as u8], 0.25)
        }
        _ => nature_texel(material, x, y, seed, palette, n),
    }
}

/// Biome materials: sand, snow, ice, basalt, lava, moss, trunk, leaves.
fn nature_texel(material: u8, x: u32, y: u32, seed: Seed, palette: &Palette, n: f32) -> Texel {
    match material {
        // Sand: warm grains with wind ripples, tinted by the planet's soil hue.
        10 => {
            let ripple = if (y + x / 4).is_multiple_of(5) {
                0.85
            } else {
                1.0
            };
            let c = tint([196, 168, 118], palette.ramp(1), 0.2);
            Texel::matte(scale(c, ripple * (0.9 + 0.2 * n)), 0.95)
        }
        // Snow: bright, faintly blue in the hollows.
        11 => {
            let g = 214.0 + 30.0 * n;
            Texel::matte([g as u8, (g + 4.0).min(255.0) as u8, 255], 0.7)
        }
        // Ice: glossy blue with white crack lines.
        12 => {
            let crack = (x + 2 * y).is_multiple_of(11) && n > 0.4;
            let c = if crack {
                [210, 235, 250]
            } else {
                scale([120, 180, 220], 0.85 + 0.2 * n)
            };
            Texel {
                albedo: c,
                emissive: [0; 3],
                roughness: unit(0.08),
                metallic: 0,
            }
        }
        // Basalt: near-black rock veined with faintly glowing magma.
        13 => {
            let vein = noise(seed, x / 2, y / 2, 3) > 0.86;
            let g = 30.0 + 22.0 * n;
            Texel {
                albedo: if vein {
                    [120, 40, 10]
                } else {
                    [g as u8, (g * 0.9) as u8, (g * 0.9) as u8]
                },
                emissive: if vein { [140, 40, 4] } else { [0; 3] },
                roughness: unit(0.85),
                metallic: 0,
            }
        }
        // Lava: molten, brightest where the crust breaks.
        14 => {
            let hot = 0.6 + 0.4 * n;
            let c = [255, (90.0 + 120.0 * hot) as u8, (20.0 * hot) as u8];
            Texel {
                albedo: c,
                emissive: scale(c, 0.6 + 0.4 * hot),
                roughness: unit(0.6),
                metallic: 0,
            }
        }
        // Moss: alien ground cover with bioluminescent spores.
        15 => {
            let mut t = natural(palette.ramp(2), n, 0.95);
            if noise(seed, x, y, 4) > 0.94 {
                t.albedo = [120, 255, 230];
                t.emissive = [40, 200, 180];
            }
            t
        }
        // Trunk: vertical bark grooves.
        16 => {
            let groove = if x.is_multiple_of(4) { 0.6 } else { 1.0 };
            let c = tint([92, 64, 48], palette.ramp(1), 0.3);
            Texel::matte(scale(c, groove * (0.85 + 0.3 * n)), 1.0)
        }
        // Leaves: dense canopy in the planet's flora hue, a few glowing pods.
        17 => {
            let mut t = natural(palette.ramp(3), n, 0.8);
            if noise(seed, x, y, 5) > 0.95 {
                t.emissive = scale(t.albedo, 0.6);
            }
            t
        }
        21..=24 => artefact_texel(material, x, y, n),
        _ => station_texel(material, x, y, n),
    }
}

/// Crafting stations: readable at a glance by shape and colour.
/// Books, drives, devices and terminals left in the ruins.
fn artefact_texel(material: u8, x: u32, y: u32, n: f32) -> Texel {
    let edge = x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1;
    match material {
        // Book: a stack of coloured spines with pale page edges.
        21 => {
            let spine = y / 4;
            let pages = x >= TILE - 3;
            let colours = [[120, 40, 36], [40, 70, 110], [60, 96, 52], [140, 110, 60]];
            let c = if pages {
                scale([220, 210, 180], 0.9 + 0.1 * n)
            } else if y.is_multiple_of(4) {
                [30, 26, 22]
            } else {
                scale(colours[(spine % 4) as usize], 0.85 + 0.3 * n)
            };
            Texel::matte(c, 0.85)
        }
        // Data drive: a dark slab with a cyan status LED.
        22 => {
            if (11..13).contains(&x) && (3..5).contains(&y) {
                let c = [40, 220, 230];
                return Texel {
                    albedo: c,
                    emissive: scale(c, 0.8),
                    roughness: unit(0.2),
                    metallic: 0,
                };
            }
            let c = if edge {
                [20, 22, 26]
            } else {
                scale([44, 48, 56], 0.9 + 0.2 * n)
            };
            Texel {
                albedo: c,
                emissive: [0; 3],
                roughness: unit(0.3),
                metallic: unit(0.6),
            }
        }
        // Device: grey housing with copper coil windings.
        23 => {
            let coil = (4..12).contains(&x) && (4..12).contains(&y);
            let c = if coil {
                if y.is_multiple_of(2) {
                    scale([184, 115, 51], 0.9 + 0.2 * n)
                } else {
                    [110, 66, 30]
                }
            } else if edge {
                [60, 62, 66]
            } else {
                scale([120, 124, 130], 0.9 + 0.15 * n)
            };
            Texel {
                albedo: c,
                emissive: [0; 3],
                roughness: unit(0.45),
                metallic: unit(0.8),
            }
        }
        // Terminal: a dark screen with a dim green glow and a bezel.
        24 => {
            let screen = (2..14).contains(&x) && (2..10).contains(&y);
            if screen {
                let line = y.is_multiple_of(2) && x < 4 + (n * 8.0) as u32;
                let c = if line { [60, 200, 90] } else { [10, 40, 20] };
                return Texel {
                    albedo: c,
                    emissive: scale(c, 0.5),
                    roughness: unit(0.1),
                    metallic: 0,
                };
            }
            Texel {
                albedo: scale([70, 74, 80], 0.9 + 0.15 * n),
                emissive: [0; 3],
                roughness: unit(0.4),
                metallic: unit(0.7),
            }
        }
        _ => Texel::matte([0; 3], 1.0),
    }
}

fn station_texel(material: u8, x: u32, y: u32, n: f32) -> Texel {
    let edge = x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1;
    match material {
        // Workbench: planked timber top, darker legs, a steel vice.
        18 => {
            let plank = if y.is_multiple_of(4) { 0.7 } else { 1.0 };
            let vice = (10..14).contains(&x) && (2..5).contains(&y);
            if vice {
                return Texel {
                    albedo: [120, 124, 130],
                    emissive: [0; 3],
                    roughness: unit(0.4),
                    metallic: unit(0.9),
                };
            }
            Texel::matte(scale([150, 104, 62], plank * (0.85 + 0.3 * n)), 0.9)
        }
        // Furnace: fire bricks with mortar lines and a glowing mouth.
        19 => {
            let mortar = y.is_multiple_of(4)
                || (x + if (y / 4).is_multiple_of(2) { 0 } else { 4 }).is_multiple_of(8);
            let mouth = (5..11).contains(&x) && (8..13).contains(&y);
            if mouth {
                let c = [255, (120.0 + 80.0 * n) as u8, 30];
                return Texel {
                    albedo: c,
                    emissive: scale(c, 0.9),
                    roughness: unit(0.8),
                    metallic: 0,
                };
            }
            let c = if mortar {
                [150, 140, 125]
            } else {
                scale([160, 70, 48], 0.85 + 0.3 * n)
            };
            Texel::matte(c, 0.95)
        }
        // Fabricator: steel cabinet, cyan status screen, hazard stripe.
        20 => {
            let screen = (3..13).contains(&x) && (3..8).contains(&y);
            let stripe = y >= TILE - 3 && ((x + y) >> 1).is_multiple_of(2);
            if screen {
                let c = [40, (200.0 + 50.0 * n) as u8, 220];
                return Texel {
                    albedo: c,
                    emissive: scale(c, 0.7),
                    roughness: unit(0.1),
                    metallic: 0,
                };
            }
            let c = if stripe {
                [230, 190, 30]
            } else if edge {
                [60, 64, 70]
            } else {
                scale([150, 156, 164], 0.9 + 0.15 * n)
            };
            Texel {
                albedo: c,
                emissive: [0; 3],
                roughness: unit(0.35),
                metallic: unit(0.85),
            }
        }
        _ => Texel::matte([0; 3], 1.0),
    }
}

/// Mixes a fixed base colour with the middle shade of a palette ramp.
fn tint(base: [u8; 3], ramp: &crate::palette::Ramp, k: f32) -> [u8; 3] {
    let mid = to_srgb8(ramp[2]);
    std::array::from_fn(|i| (f32::from(base[i]) * (1.0 - k) + f32::from(mid[i]) * k) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::Voxel;

    fn atlas(seed: u64) -> Atlas {
        Atlas::generate(Seed(seed), &Palette::generate(Seed(seed), 4))
    }

    fn tile_pixels(buf: &[u8], size: u32, material: u8) -> impl Iterator<Item = [u8; 4]> + '_ {
        (0..TILE).flat_map(move |y| {
            (0..TILE).map(move |x| {
                let i = ((y * size + u32::from(material) * TILE + x) * 4) as usize;
                [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
            })
        })
    }

    #[test]
    fn atlas_has_expected_size() {
        let a = atlas(1);
        assert_eq!(a.size, TILE * MATERIALS as u32);
        let len = (a.size * TILE * VARIANTS * 4) as usize;
        assert_eq!(a.albedo.len(), len);
        assert_eq!(a.emissive.len(), len);
        assert_eq!(a.metal_rough.len(), len);
    }

    #[test]
    fn atlas_is_seeded() {
        assert_eq!(atlas(3), atlas(3));
        assert_ne!(atlas(3), atlas(4));
    }

    #[test]
    fn only_lit_materials_emit() {
        let a = atlas(7);
        for m in [
            Voxel::ROCK,
            Voxel::CONCRETE,
            Voxel::ASPHALT,
            Voxel::PANEL,
            Voxel::SAND,
            Voxel::SNOW,
            Voxel::ICE,
            Voxel::TRUNK,
        ] {
            assert!(
                tile_pixels(&a.emissive, a.size, m.0).all(|p| p[..3] == [0, 0, 0]),
                "material {} must not emit",
                m.0
            );
        }
        assert!(
            tile_pixels(&a.emissive, a.size, Voxel::NEON.0)
                .any(|p| p[..3].iter().any(|&c| c > 200))
        );
    }

    #[test]
    fn lava_burns_and_snow_is_bright() {
        let a = atlas(11);
        assert!(
            tile_pixels(&a.emissive, a.size, Voxel::LAVA.0).all(|p| p[0] > 150),
            "lava glows everywhere"
        );
        let luma = |m: Voxel| {
            tile_pixels(&a.albedo, a.size, m.0)
                .map(|p| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]))
                .sum::<u32>()
        };
        assert!(luma(Voxel::SNOW) > 2 * luma(Voxel::BASALT));
    }

    #[test]
    fn every_material_has_a_texture() {
        let a = atlas(5);
        for m in 1..MATERIALS as u8 {
            assert!(
                tile_pixels(&a.albedo, a.size, m).any(|p| p[..3] != [0, 0, 0]),
                "material {m} is untextured"
            );
        }
    }

    #[test]
    fn variants_stack_in_rows() {
        let a = atlas(2);
        assert_eq!(a.albedo.len(), (a.size * TILE * VARIANTS * 4) as usize);
        for v in 0..VARIANTS as u8 - 1 {
            let (top, below) = (Atlas::tile_uv(3, v), Atlas::tile_uv(3, v + 1));
            assert!(top[3] <= below[1], "variant rows overlap");
            assert!((top[0] - below[0]).abs() < 1e-6, "same column");
        }
    }

    #[test]
    fn windows_vary_between_variants() {
        let a = atlas(9);
        let row = |v: u32| {
            (0..TILE)
                .flat_map(|y| (0..TILE).map(move |x| (x, y)))
                .map(|(x, y)| {
                    let i = (((v * TILE + y) * a.size + u32::from(Voxel::GLASS.0) * TILE + x) * 4)
                        as usize;
                    a.emissive[i]
                })
                .collect::<Vec<u8>>()
        };
        let distinct: std::collections::HashSet<_> = (0..VARIANTS).map(row).collect();
        assert!(
            distinct.len() >= 3,
            "only {} window patterns",
            distinct.len()
        );
    }

    #[test]
    fn variant_hash_spreads() {
        let seen: std::collections::HashSet<u8> =
            (0..64).map(|i| variant_of([i, 3, -i * 7])).collect();
        assert_eq!(seen.len(), VARIANTS as usize);
    }

    #[test]
    fn tile_uvs_are_disjoint() {
        for m in 0..(MATERIALS as u8 - 1) {
            let (a, b) = (Atlas::tile_uv(m, 0), Atlas::tile_uv(m + 1, 0));
            assert!(a[2] <= b[0]);
            assert!(a[0] < a[2] && a[1] < a[3]);
        }
    }

    #[test]
    fn mean_colours_are_linear_and_tell_materials_apart() {
        let atlas = Atlas::generate(Seed(9), &Palette::generate(Seed(9), MATERIALS));
        let c = atlas.mean_colors();
        for m in &c {
            assert!(m.iter().all(|k| (0.0..=1.0).contains(k)));
            assert!((m[3] - 1.0).abs() < 1e-6);
        }
        let sand = c[crate::voxel::Voxel::SAND.0 as usize];
        let snow = c[crate::voxel::Voxel::SNOW.0 as usize];
        assert!(sand.iter().zip(&snow).any(|(a, b)| (a - b).abs() > 1e-3));
        // Snow is bright: linear luminance well above mid-grey in sRGB terms.
        assert!(snow[0] + snow[1] + snow[2] > 1.0, "{snow:?}");
    }
}
