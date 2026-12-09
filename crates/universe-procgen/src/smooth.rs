//! Smooth terrain: a surface-nets mesher for the high quality presets.
//!
//! Natural ground (rock, soil, sand, snow, ice, basalt, moss) becomes one
//! continuous surface instead of cubes: each grid cell the surface crosses
//! gets one vertex, placed where a blurred occupancy field crosses one half,
//! and every crossed grid edge becomes a quad between the four cells around
//! it. Normals are the blurred field's gradient, so lighting is smooth too,
//! and colours blend between neighbouring materials. Built blocks keep the
//! crisp cube mesher (see `mesh`), and collision stays on the voxel grid.

use crate::mesh::MeshData;
use crate::voxel::{CHUNK, Chunk, MATERIALS, Voxel};

/// Whether a voxel is natural ground, meshed smooth.
#[must_use]
pub fn is_natural(v: Voxel) -> bool {
    matches!(
        v,
        Voxel::ROCK
            | Voxel::SOIL
            | Voxel::SURFACE
            | Voxel::SAND
            | Voxel::SNOW
            | Voxel::ICE
            | Voxel::BASALT
            | Voxel::MOSS
            | Voxel::LEAF
            | Voxel::TRUNK
    )
}

/// A cube of samples over `lo..=hi` on every axis.
struct Grid<T> {
    lo: i32,
    size: usize,
    data: Vec<T>,
}

impl<T: Copy> Grid<T> {
    fn new(lo: i32, hi: i32, f: impl Fn(i32, i32, i32) -> T) -> Self {
        let size = (hi - lo + 1) as usize;
        let mut data = Vec::with_capacity(size * size * size);
        for z in lo..=hi {
            for y in lo..=hi {
                for x in lo..=hi {
                    data.push(f(x, y, z));
                }
            }
        }
        Self { lo, size, data }
    }

    fn at(&self, p: [i32; 3]) -> T {
        let [x, y, z] = p.map(|k| (k - self.lo) as usize);
        self.data[(z * self.size + y) * self.size + x]
    }
}

const CORNERS: [[i32; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [0, 1, 0],
    [1, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [0, 1, 1],
    [1, 1, 1],
];

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Meshes the natural ground of `chunk`; `outside` gives voxels beyond it
/// (chunk-local coordinates), `colors` the linear RGBA of each material.
#[must_use]
pub fn smooth_chunk(
    chunk: &Chunk,
    outside: impl Fn(i32, i32, i32) -> Voxel,
    colors: &[[f32; 4]; MATERIALS],
) -> MeshData {
    let n = CHUNK as i32;
    let base = chunk.coord.map(|k| k * n);
    let inside = 0..n;
    let voxels = Grid::new(-2, n + 1, |x, y, z| {
        if inside.contains(&x) && inside.contains(&y) && inside.contains(&z) {
            chunk.get(x, y, z)
        } else {
            outside(x, y, z)
        }
    });
    let solid = |p: [i32; 3]| voxels.at(p).is_solid();
    // Occupancy blurred over 3x3x3: a smooth field crossing 0.5 at the surface.
    let blurred = Grid::new(-1, n, |x, y, z| {
        let mut sum = 0u32;
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    sum += u32::from(solid([x + dx, y + dy, z + dz]));
                }
            }
        }
        sum as f32 / 27.0
    });
    let mut m = MeshData::default();
    let cells = (n + 1) as usize;
    let mut index = vec![u32::MAX; cells * cells * cells];
    let mut vertex = |m: &mut MeshData, c: [i32; 3]| -> u32 {
        let [x, y, z] = c.map(|k| (k + 1) as usize);
        let slot = &mut index[(z * cells + y) * cells + x];
        if *slot == u32::MAX {
            *slot = m.positions.len() as u32;
            place_vertex(m, c, base, &voxels, &blurred, colors);
        }
        *slot
    };
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let p = [x, y, z];
                for axis in 0..3 {
                    let mut e = [0; 3];
                    e[axis] = 1;
                    let q = add(p, e);
                    let (sp, sq) = (solid(p), solid(q));
                    if sp == sq || !is_natural(voxels.at(if sp { p } else { q })) {
                        continue;
                    }
                    let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
                    let mut eb = [0; 3];
                    eb[b] = -1;
                    let mut ec = [0; 3];
                    ec[c] = -1;
                    let quad = [add(add(p, eb), ec), add(p, ec), p, add(p, eb)]
                        .map(|cell| vertex(&mut m, cell));
                    // Faces point from solid to air.
                    let out = if sp { 1.0 } else { -1.0 };
                    emit_quad(&mut m, quad, axis, out);
                }
            }
        }
    }
    m
}

/// Puts a cell's vertex where the blurred field crosses one half.
fn place_vertex(
    m: &mut MeshData,
    cell: [i32; 3],
    base: [i32; 3],
    voxels: &Grid<Voxel>,
    blurred: &Grid<f32>,
    colors: &[[f32; 4]; MATERIALS],
) {
    let corner = |k: usize| add(cell, CORNERS[k]);
    let field: [f32; 8] = std::array::from_fn(|k| blurred.at(corner(k)));
    let occupied: [bool; 8] = std::array::from_fn(|k| voxels.at(corner(k)).is_solid());
    let (mut sum, mut count) = ([0.0f32; 3], 0.0f32);
    let (mut bsum, mut bcount) = ([0.0f32; 3], 0.0f32);
    for a in 0..8 {
        for axis in 0..3 {
            let b = a | (1 << axis);
            if b == a {
                continue;
            }
            let (fa, fb) = (field[a], field[b]);
            let (oa, ob) = (CORNERS[a].map(|k| k as f32), CORNERS[b].map(|k| k as f32));
            if (fa - 0.5) * (fb - 0.5) < 0.0 {
                let t = (0.5 - fa) / (fb - fa);
                for i in 0..3 {
                    sum[i] += oa[i] + (ob[i] - oa[i]) * t;
                }
                count += 1.0;
            }
            if occupied[a] != occupied[b] {
                for i in 0..3 {
                    bsum[i] += (oa[i] + ob[i]) * 0.5;
                }
                bcount += 1.0;
            }
        }
    }
    let local = if count > 0.0 {
        sum.map(|k| k / count)
    } else {
        bsum.map(|k| k / bcount.max(1.0))
    };
    m.positions
        .push(std::array::from_fn(|i| cell[i] as f32 + 0.5 + local[i]));
    // The field grows inwards; the normal is minus its gradient.
    let mut g = [0.0f32; 3];
    for (k, f) in field.iter().enumerate() {
        for i in 0..3 {
            g[i] += f * (2.0 * CORNERS[k][i] as f32 - 1.0);
        }
    }
    if g.iter().all(|k| k.abs() < 1e-6) {
        for (k, &o) in occupied.iter().enumerate() {
            for i in 0..3 {
                g[i] += f32::from(u8::from(o)) * (2.0 * CORNERS[k][i] as f32 - 1.0);
            }
        }
    }
    let len = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
    m.normals.push(if len > 1e-6 {
        g.map(|k| -k / len)
    } else {
        [0.0, 1.0, 0.0]
    });
    // Colour: the natural materials around the vertex, blended.
    let (mut rgba, mut weight) = ([0.0f32; 4], 0.0f32);
    for k in 0..8 {
        let v = voxels.at(corner(k));
        if is_natural(v) {
            let c = colors[v.0 as usize];
            for i in 0..4 {
                rgba[i] += c[i];
            }
            weight += 1.0;
        }
    }
    let shade = mottle(add(base, cell));
    m.colors.push(if weight > 0.0 {
        let c = rgba.map(|k| k / weight);
        [c[0] * shade, c[1] * shade, c[2] * shade, c[3]]
    } else {
        [1.0; 4]
    });
    m.uvs.push([0.0, 0.0]);
}

/// Brightness variation of a world cell: fine grain plus broad patches,
/// about ±12 % in all; a pure function of the cell, so chunks agree.
fn mottle(cell: [i32; 3]) -> f32 {
    let hash = |c: [i32; 3], salt: u64| {
        let mut h = salt;
        for k in c {
            h = universe_core::splitmix64(h ^ u64::from(k as u32));
        }
        (h >> 40) as f32 / (1u64 << 24) as f32
    };
    let fine = hash(cell, 0x5EED);
    let broad = hash(cell.map(|k| k.div_euclid(8)), 0xB10C);
    1.0 + 0.12 * (fine - 0.5) + 0.12 * (broad - 0.5)
}

/// Adds a quad facing `out` (±1) along `axis`, split along its shorter diagonal.
fn emit_quad(m: &mut MeshData, mut q: [u32; 4], axis: usize, out: f32) {
    let p = |i: u32| m.positions[i as usize];
    let (a, b, c) = (p(q[0]), p(q[1]), p(q[2]));
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    if cross[axis] * out < 0.0 {
        q.reverse();
    }
    let d = |i: u32, j: u32| {
        let (a, b) = (p(i), p(j));
        (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
    };
    if d(q[0], q[2]) <= d(q[1], q[3]) {
        m.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
    } else {
        m.indices.extend([q[1], q[2], q[3], q[1], q[3], q[0]]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const N: i32 = CHUNK as i32;

    fn colors() -> [[f32; 4]; MATERIALS] {
        std::array::from_fn(|i| [i as f32 / MATERIALS as f32, 0.5, 0.25, 1.0])
    }

    /// Meshes chunk `coord` of a world given by `at(world x, y, z)`.
    fn mesh(coord: [i32; 3], at: impl Fn(i32, i32, i32) -> Voxel) -> MeshData {
        let mut chunk = Chunk::empty(coord);
        let base = coord.map(|c| c * N);
        for x in 0..N {
            for y in 0..N {
                for z in 0..N {
                    chunk.set(
                        x as usize,
                        y as usize,
                        z as usize,
                        at(base[0] + x, base[1] + y, base[2] + z),
                    );
                }
            }
        }
        smooth_chunk(
            &chunk,
            |x, y, z| at(base[0] + x, base[1] + y, base[2] + z),
            &colors(),
        )
    }

    fn ground(height: i32, v: Voxel) -> impl Fn(i32, i32, i32) -> Voxel {
        move |_, y, _| if y < height { v } else { Voxel::AIR }
    }

    #[test]
    fn nothing_to_mesh_in_air_or_solid_rock() {
        assert!(mesh([0, 0, 0], |_, _, _| Voxel::AIR).is_empty());
        assert!(mesh([0, 0, 0], |_, _, _| Voxel::ROCK).is_empty());
    }

    #[test]
    fn flat_ground_is_a_flat_sheet_facing_up() {
        let m = mesh([0, 0, 0], ground(8, Voxel::SAND));
        assert!(!m.is_empty());
        for (p, n) in m.positions.iter().zip(&m.normals) {
            assert!((p[1] - 8.0).abs() < 1e-4, "vertex off the ground: {p:?}");
            assert!(n[1] > 0.99, "normal {n:?}");
        }
        // Sand-coloured, with a mottled variation of a few percent.
        let sand = colors()[Voxel::SAND.0 as usize];
        for c in &m.colors {
            for k in 0..3 {
                assert!((c[k] / sand[k] - 1.0).abs() < 0.2, "{c:?} vs {sand:?}");
            }
        }
        assert!(
            m.colors
                .iter()
                .any(|c| (c[0] - m.colors[0][0]).abs() > 1e-3),
            "flat colour"
        );
        // Triangles wind counter-clockwise seen from above.
        for t in m.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| m.positions[t[i] as usize]);
            let u = [b[0] - a[0], b[2] - a[2]];
            let v = [c[0] - a[0], c[2] - a[2]];
            // y of (b - a) x (c - a)
            assert!(u[1] * v[0] - u[0] * v[1] > 0.0, "facing down");
        }
    }

    #[test]
    fn colours_match_across_chunk_borders() {
        let m0 = mesh([0, 0, 0], ground(8, Voxel::SAND));
        let m1 = mesh([1, 0, 0], ground(8, Voxel::SAND));
        // Vertices on the shared plane x = 32 exist in both meshes' cell
        // ranges (chunk 1's cells at x = -1); same place, same colour.
        let at = |m: &MeshData, x: f32, z: f32| {
            m.positions
                .iter()
                .position(|p| (p[0] - x).abs() < 1e-3 && (p[2] - z).abs() < 1e-3)
                .map(|i| m.colors[i])
        };
        let mut shared = 0;
        for z in 1..N {
            let z = z as f32;
            if let (Some(a), Some(b)) = (at(&m0, 32.0, z), at(&m1, 0.0, z)) {
                assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits));
                shared += 1;
            }
        }
        assert!(shared > 0);
    }

    #[test]
    fn trees_are_smooth_too() {
        assert!(is_natural(Voxel::LEAF) && is_natural(Voxel::TRUNK));
        assert!(!is_natural(Voxel::PANEL) && !is_natural(Voxel::NEON));
    }

    #[test]
    fn built_blocks_are_left_to_the_cube_mesher() {
        assert!(mesh([0, 0, 0], ground(8, Voxel::PANEL)).is_empty());
    }

    #[test]
    fn a_lone_rock_is_a_closed_blob_facing_out() {
        let at = |x, y, z| {
            if [x, y, z] == [5, 5, 5] {
                Voxel::ROCK
            } else {
                Voxel::AIR
            }
        };
        let m = mesh([0, 0, 0], at);
        assert!(!m.is_empty());
        let centre = [5.5, 5.5, 5.5];
        for (p, n) in m.positions.iter().zip(&m.normals) {
            let d = [p[0] - centre[0], p[1] - centre[1], p[2] - centre[2]];
            assert!(d.iter().all(|k| k.abs() <= 1.0), "{p:?}");
            assert!(
                d[0] * n[0] + d[1] * n[1] + d[2] * n[2] > 0.0,
                "normal inwards at {p:?}"
            );
        }
    }

    #[test]
    fn surfaces_are_watertight_across_chunk_borders() {
        // A rounded hill straddling the border between chunks x = 0 and x = 1.
        let hill = |x: i32, y: i32, z: i32| {
            let (dx, dz) = ((x - N) as f32, (z - 16) as f32);
            if y < 3 || (y as f32) < 10.0 - (dx * dx + dz * dz) / 20.0 {
                Voxel::SOIL
            } else {
                Voxel::AIR
            }
        };
        let mut edges: HashMap<([i64; 3], [i64; 3]), u32> = HashMap::new();
        for cx in [0, 1] {
            let m = mesh([cx, 0, 0], hill);
            let key = |i: u32| {
                let p = m.positions[i as usize];
                [p[0] + (cx * N) as f32, p[1], p[2]].map(|k| (k * 1024.0).round() as i64)
            };
            for t in m.indices.chunks(3) {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    let (a, b) = (key(a), key(b));
                    *edges
                        .entry(if a < b { (a, b) } else { (b, a) })
                        .or_default() += 1;
                }
            }
        }
        // Only the outer rim of the two-chunk region may be open.
        let rim = |p: [i64; 3]| {
            let (x, z) = (p[0] as f32 / 1024.0, p[2] as f32 / 1024.0);
            x < 1.0 || x > (2 * N) as f32 - 1.0 || z < 1.0 || z > N as f32 - 1.0
        };
        let open: Vec<_> = edges
            .iter()
            .filter(|(e, n)| **n != 2 && !rim(e.0) && !rim(e.1))
            .collect();
        assert!(
            open.is_empty(),
            "{} open edges, e.g. {:?}",
            open.len(),
            open.first()
        );
    }
}
