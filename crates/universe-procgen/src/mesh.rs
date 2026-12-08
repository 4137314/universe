//! Face-culling voxel mesher producing renderer-agnostic buffers.

use crate::palette::{Palette, SHADES};
use crate::voxel::{CHUNK, Chunk};

/// Plain mesh buffers ready to upload to any GPU API.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Linear RGBA vertex colours.
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl MeshData {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// (normal, the four corners of the face in counter-clockwise order, shade index).
/// Top faces get the brightest shade (the highlight is left for lighting), bottoms the darkest: baked pixel-art lighting.
const FACES: [([i32; 3], [[f32; 3]; 4], usize); 6] = [
    (
        [1, 0, 0],
        [[1., 0., 0.], [1., 1., 0.], [1., 1., 1.], [1., 0., 1.]],
        2,
    ),
    (
        [-1, 0, 0],
        [[0., 0., 1.], [0., 1., 1.], [0., 1., 0.], [0., 0., 0.]],
        2,
    ),
    (
        [0, 1, 0],
        [[0., 1., 0.], [0., 1., 1.], [1., 1., 1.], [1., 1., 0.]],
        4,
    ),
    (
        [0, -1, 0],
        [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]],
        0,
    ),
    (
        [0, 0, 1],
        [[1., 0., 1.], [1., 1., 1.], [0., 1., 1.], [0., 0., 1.]],
        3,
    ),
    (
        [0, 0, -1],
        [[0., 0., 0.], [0., 1., 0.], [1., 1., 0.], [1., 0., 0.]],
        1,
    ),
];

/// Builds one quad per voxel face that touches air. Chunk borders are treated as
/// open, which is correct for isolated chunks and slightly conservative otherwise.
#[must_use]
pub fn mesh_chunk(chunk: &Chunk, palette: &Palette) -> MeshData {
    let mut m = MeshData::default();
    let n = CHUNK as i32;
    for y in 0..n {
        for z in 0..n {
            for x in 0..n {
                let v = chunk.get(x, y, z);
                if !v.is_solid() {
                    continue;
                }
                let ramp = palette.ramp(usize::from(v.0) - 1);
                for (normal, corners, shade) in FACES {
                    if chunk
                        .get(x + normal[0], y + normal[1], z + normal[2])
                        .is_solid()
                    {
                        continue;
                    }
                    let base = m.positions.len() as u32;
                    let c = ramp[shade.min(SHADES - 1)];
                    for corner in corners {
                        m.positions.push([
                            x as f32 + corner[0],
                            y as f32 + corner[1],
                            z as f32 + corner[2],
                        ]);
                        m.normals.push(normal.map(|k| k as f32));
                        m.colors.push([c[0], c[1], c[2], 1.0]);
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
    use universe_core::Seed;

    fn palette() -> Palette {
        Palette::generate(Seed(0), 4)
    }

    #[test]
    fn single_voxel_has_six_faces() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(3, 3, 3, Voxel::ROCK);
        let m = mesh_chunk(&c, &palette());
        assert_eq!(m.positions.len(), 24);
        assert_eq!(m.indices.len(), 36);
    }

    #[test]
    fn shared_face_is_culled() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(3, 3, 3, Voxel::ROCK);
        c.set(4, 3, 3, Voxel::ROCK);
        assert_eq!(mesh_chunk(&c, &palette()).indices.len(), 10 * 6);
    }

    #[test]
    fn triangles_face_outwards() {
        let mut c = Chunk::empty([0, 0, 0]);
        c.set(0, 0, 0, Voxel::ROCK);
        let m = mesh_chunk(&c, &palette());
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
