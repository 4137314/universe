//! Face-culling voxel mesher producing renderer-agnostic buffers.

use crate::texture::Atlas;
use crate::voxel::{CHUNK, Chunk};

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
                if !v.is_solid() {
                    continue;
                }
                let [u0, v0, u1, v1] = Atlas::tile_uv(v.0);
                for (normal, corners, light) in FACES {
                    if solid(x + normal[0], y + normal[1], z + normal[2]) {
                        continue;
                    }
                    let base = m.positions.len() as u32;
                    for corner in corners {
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
                    m.indices
                        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                }
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::Voxel;

    #[test]
    fn single_voxel_has_six_faces() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(3, 3, 3, Voxel::ROCK);
        let m = mesh_chunk(&c, |_, _, _| false);
        assert_eq!(m.positions.len(), 24);
        assert_eq!(m.indices.len(), 36);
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
        let [u0, v0, u1, v1] = crate::texture::Atlas::tile_uv(Voxel::PANEL.0);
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
