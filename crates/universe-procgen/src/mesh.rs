//! Face-culling voxel mesher producing renderer-agnostic buffers.

use crate::texture::{Atlas, variant_of};
use crate::voxel::{CHUNK, Chunk, Voxel};

/// Plain mesh buffers ready to upload to any GPU API.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Linear RGBA vertex tint: per-face baked light multiplied with the texture.
    pub colors: Vec<[f32; 4]>,
    /// Atlas texture coordinates.
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl MeshData {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// (normal, the four corners of the face in counter-clockwise order, baked light).
/// Baked per-face light keeps voxel edges readable at low resolution.
#[rustfmt::skip]
const FACES: [([i32; 3], [[f32; 3]; 4], f32); 6] = [
    ([1, 0, 0], [[1., 0., 0.], [1., 1., 0.], [1., 1., 1.], [1., 0., 1.]], 0.85),
    ([-1, 0, 0], [[0., 0., 1.], [0., 1., 1.], [0., 1., 0.], [0., 0., 0.]], 0.75),
    ([0, 1, 0], [[0., 1., 0.], [0., 1., 1.], [1., 1., 1.], [1., 1., 0.]], 1.0),
    ([0, -1, 0], [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]], 0.55),
    ([0, 0, 1], [[1., 0., 1.], [1., 1., 1.], [0., 1., 1.], [0., 0., 1.]], 0.8),
    ([0, 0, -1], [[0., 0., 0.], [0., 1., 0.], [1., 1., 0.], [1., 0., 0.]], 0.7),
];

/// Light kept at a corner touched by 3, 2, 1 or 0 occluding neighbours.
const AO: [f32; 4] = [0.42, 0.62, 0.8, 1.0];

/// Classic voxel ambient occlusion: 0 (darkest) to 3 (open) for the corner `c`
/// of the face with `normal` on cell `p`.
fn corner_ao(
    solid: &impl Fn(i32, i32, i32) -> bool,
    p: [i32; 3],
    normal: [i32; 3],
    c: [f32; 3],
) -> usize {
    // The two axes spanning the face, stepping towards this corner.
    let (a, b) = if normal[0] != 0 {
        (1, 2)
    } else if normal[1] != 0 {
        (0, 2)
    } else {
        (0, 1)
    };
    let towards = |a: usize| if c[a] > 0.5 { 1 } else { -1 };
    let air = [p[0] + normal[0], p[1] + normal[1], p[2] + normal[2]];
    let at = |offsets: &[(usize, i32)]| {
        let mut q = air;
        for &(a, d) in offsets {
            q[a] += d;
        }
        solid(q[0], q[1], q[2])
    };
    let side1 = at(&[(a, towards(a))]);
    let side2 = at(&[(b, towards(b))]);
    let corner = at(&[(a, towards(a)), (b, towards(b))]);
    if side1 && side2 {
        0
    } else {
        3 - usize::from(side1) - usize::from(side2) - usize::from(corner)
    }
}

/// Local face coordinates in `[0, 1]²`, upright on vertical faces.
fn face_uv(normal: [i32; 3], c: [f32; 3]) -> [f32; 2] {
    if normal[0] != 0 {
        [c[2], 1.0 - c[1]]
    } else if normal[1] != 0 {
        [c[0], c[2]]
    } else {
        [c[0], 1.0 - c[1]]
    }
}

/// Builds one quad per voxel face that touches air. `outside(x, y, z)` reports
/// whether a cell just beyond the chunk (local coordinates, one of them out of
/// `0..CHUNK`) is solid, so faces hidden by neighbouring chunks are skipped.
#[must_use]
pub fn mesh_chunk(chunk: &Chunk, outside: impl Fn(i32, i32, i32) -> bool) -> MeshData {
    mesh_chunk_where(chunk, outside, |_| true)
}

/// Like [`mesh_chunk`], but only for the voxels `include` accepts; the rest
/// still hide the faces they touch (another mesher draws them).
pub fn mesh_chunk_where(
    chunk: &Chunk,
    outside: impl Fn(i32, i32, i32) -> bool,
    include: impl Fn(Voxel) -> bool,
) -> MeshData {
    let range = 0..CHUNK as i32;
    let solid = |x: i32, y: i32, z: i32| {
        if range.contains(&x) && range.contains(&y) && range.contains(&z) {
            chunk.get(x, y, z).is_solid()
        } else {
            outside(x, y, z)
        }
    };
    let mut m = MeshData::default();
    let n = CHUNK as i32;
    for y in 0..n {
        for z in 0..n {
            for x in 0..n {
                let v = chunk.get(x, y, z);
                if !v.is_solid() || !include(v) {
                    continue;
                }
                let world = [
                    chunk.coord[0] * n + x,
                    chunk.coord[1] * n + y,
                    chunk.coord[2] * n + z,
                ];
                let [u0, v0, u1, v1] = Atlas::tile_uv(v.0, variant_of(world));
                for (normal, corners, light) in FACES {
                    if solid(x + normal[0], y + normal[1], z + normal[2]) {
                        continue;
                    }
                    let base = m.positions.len() as u32;
                    let ao = corners.map(|c| corner_ao(&solid, [x, y, z], normal, c));
                    for (corner, level) in corners.into_iter().zip(ao) {
                        let light = light * AO[level];
                        m.positions.push([
                            x as f32 + corner[0],
                            y as f32 + corner[1],
                            z as f32 + corner[2],
                        ]);
                        m.normals.push(normal.map(|k| k as f32));
                        m.colors.push([light, light, light, 1.0]);
                        let [fu, fv] = face_uv(normal, corner);
                        m.uvs.push([u0 + (u1 - u0) * fu, v0 + (v1 - v0) * fv]);
                    }
                    // Split the quad along the brighter diagonal so occlusion
                    // gradients stay symmetric instead of creasing.
                    if ao[0] + ao[2] >= ao[1] + ao[3] {
                        m.indices
                            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                    } else {
                        m.indices
                            .extend([base + 1, base + 2, base + 3, base + 1, base + 3, base]);
                    }
                }
            }
        }
    }
    m
}

#[cfg(test)]
#[allow(
    clippy::float_cmp,
    reason = "mesh vertices sit exactly on integer grid points"
)]
mod tests {
    use super::*;

    #[test]
    fn single_voxel_has_six_faces() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(3, 3, 3, Voxel::ROCK);
        let m = mesh_chunk(&c, |_, _, _| false);
        assert_eq!(m.positions.len(), 24);
        assert_eq!(m.indices.len(), 36);
    }

    #[test]
    fn filtered_meshes_skip_excluded_blocks_but_cull_against_them() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(4, 4, 4, Voxel::ROCK);
        c.set(4, 5, 4, Voxel::PANEL);
        let m = mesh_chunk_where(&c, |_, _, _| false, |v| v != Voxel::ROCK);
        // The panel's five open faces; its bottom touches the rock.
        assert_eq!(m.indices.len(), 5 * 6);
        assert!(m.positions.iter().all(|p| p[1] >= 5.0));
    }

    #[test]
    fn shared_face_is_culled() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(3, 3, 3, Voxel::ROCK);
        c.set(4, 3, 3, Voxel::ROCK);
        assert_eq!(mesh_chunk(&c, |_, _, _| false).indices.len(), 10 * 6);
    }

    #[test]
    fn uvs_stay_inside_their_tile() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(3, 3, 3, Voxel::PANEL);
        let m = mesh_chunk(&c, |_, _, _| false);
        assert_eq!(m.uvs.len(), m.positions.len());
        let variant = crate::texture::variant_of([3, 3, 3]);
        let [u0, v0, u1, v1] = crate::texture::Atlas::tile_uv(Voxel::PANEL.0, variant);
        for [u, v] in &m.uvs {
            assert!((u0..=u1).contains(u) && (v0..=v1).contains(v), "uv {u},{v}");
        }
    }

    #[test]
    fn faces_against_solid_neighbours_are_culled() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(0, 0, 0, Voxel::ROCK);
        // Everything outside the chunk is solid: only the 3 inner faces remain.
        let m = mesh_chunk(&c, |_, _, _| true);
        assert_eq!(m.indices.len(), 3 * 6);
    }

    /// Brightness of the vertices of the top face of `(1, 0, 1)` at a given x.
    fn top_light_at_x(m: &MeshData, x: f32) -> Vec<f32> {
        m.positions
            .iter()
            .zip(&m.normals)
            .zip(&m.colors)
            .filter(|((p, n), _)| {
                n[1] > 0.5 && p[1] == 1.0 && p[0] == x && (1.0..=2.0).contains(&p[2])
            })
            .map(|(_, c)| c[0])
            .collect()
    }

    #[test]
    fn corners_next_to_walls_are_occluded() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(1, 0, 1, Voxel::ROCK);
        c.set(2, 1, 1, Voxel::ROCK);
        let m = mesh_chunk(&c, |_, _, _| false);
        let open = top_light_at_x(&m, 1.0);
        let walled = top_light_at_x(&m, 2.0);
        assert_eq!((open.len(), walled.len()), (2, 2));
        assert!(
            walled.iter().all(|w| open.iter().all(|o| w < o)),
            "{walled:?} vs {open:?}"
        );
    }

    #[test]
    fn neighbouring_voxels_use_different_variants() {
        let mut c = Chunk::empty([0, 0, 0]);
        for x in 0..8 {
            for z in 0..8 {
                c.set(x, 0, z, Voxel::ROCK);
            }
        }
        let m = mesh_chunk(&c, |_, _, _| false);
        let rows: std::collections::HashSet<u32> = m
            .uvs
            .iter()
            .map(|uv| (uv[1] * crate::texture::VARIANTS as f32).floor() as u32)
            .collect();
        assert!(rows.len() >= 3, "variants used: {rows:?}");
    }

    #[test]
    fn open_faces_are_unoccluded() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(4, 4, 4, Voxel::ROCK);
        let m = mesh_chunk(&c, |_, _, _| false);
        let top: Vec<f32> = m
            .normals
            .iter()
            .zip(&m.colors)
            .filter(|(n, _)| n[1] > 0.5)
            .map(|(_, c)| c[0])
            .collect();
        assert!(top.iter().all(|&l| (l - 1.0).abs() < 1e-6), "{top:?}");
    }

    #[test]
    fn triangles_face_outwards() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(0, 0, 0, Voxel::ROCK);
        let m = mesh_chunk(&c, |_, _, _| false);
        for tri in m.indices.chunks(3) {
            let [a, b, cc] = [0, 1, 2].map(|i| m.positions[tri[i] as usize]);
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let v = [cc[0] - a[0], cc[1] - a[1], cc[2] - a[2]];
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let n = m.normals[tri[0] as usize];
            let dot = cross[0] * n[0] + cross[1] * n[1] + cross[2] * n[2];
            assert!(dot > 0.0, "triangle winding must match its normal");
        }
    }
}
