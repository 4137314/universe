//! glTF 2.0 binary (`.glb`) export: the bridge to Blender and other tools.
//!
//! Creatures export as a node per rigid part under a root, with PBR
//! materials and the standard clips of [`crate::anim`] as node animations;
//! terrain exports as a vertex-coloured mesh. Output is byte-for-byte
//! deterministic: the same seed always gives the same file, so a file's hash
//! identifies its content (peers can verify or skip transfers by hash).

use std::fmt::Write as _;

use crate::anim::{Clip, Joint};
use crate::creature::Model;
use crate::mesh::MeshData;

/// Collects binary data, buffer views and accessors.
#[derive(Default)]
struct Builder {
    bin: Vec<u8>,
    views: Vec<String>,
    accessors: Vec<String>,
}

const FLOAT: u32 = 5126;
const UINT: u32 = 5125;
const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;

fn num(v: f32) -> String {
    // JSON has no NaN or infinity; nothing we export should produce them.
    let v = if v.is_finite() { v } else { 0.0 };
    format!("{v}")
}

fn list(values: impl IntoIterator<Item = f32>) -> String {
    let items: Vec<String> = values.into_iter().map(num).collect();
    format!("[{}]", items.join(","))
}

impl Builder {
    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        while !self.bin.len().is_multiple_of(4) {
            self.bin.push(0);
        }
        let offset = self.bin.len();
        self.bin.extend_from_slice(bytes);
        let target = target.map_or(String::new(), |t| format!(",\"target\":{t}"));
        self.views.push(format!(
            "{{\"buffer\":0,\"byteOffset\":{offset},\"byteLength\":{}{target}}}",
            bytes.len()
        ));
        self.views.len() - 1
    }

    /// Float data of `width` components per element; with bounds when asked
    /// (positions and animation times need them).
    fn floats(&mut self, data: &[f32], width: usize, bounds: bool, target: Option<u32>) -> usize {
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes, target);
        let kind = match width {
            1 => "SCALAR",
            2 => "VEC2",
            3 => "VEC3",
            _ => "VEC4",
        };
        let count = data.len() / width;
        let mut acc = format!(
            "{{\"bufferView\":{view},\"componentType\":{FLOAT},\"count\":{count},\"type\":\"{kind}\""
        );
        if bounds && count > 0 {
            let column = |k: usize| data.iter().skip(k).step_by(width).copied();
            let min = (0..width).map(|k| column(k).fold(f32::INFINITY, f32::min));
            let max = (0..width).map(|k| column(k).fold(f32::NEG_INFINITY, f32::max));
            let _ = write!(acc, ",\"min\":{},\"max\":{}", list(min), list(max));
        }
        acc.push('}');
        self.accessors.push(acc);
        self.accessors.len() - 1
    }

    fn indices(&mut self, data: &[u32]) -> usize {
        let bytes: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        let view = self.view(&bytes, Some(ELEMENT_ARRAY_BUFFER));
        self.accessors.push(format!(
            "{{\"bufferView\":{view},\"componentType\":{UINT},\"count\":{},\"type\":\"SCALAR\"}}",
            data.len()
        ));
        self.accessors.len() - 1
    }

    /// A triangle mesh primitive's attribute JSON.
    fn primitive(&mut self, mesh: &MeshData, material: usize) -> String {
        let flat = |v: &[[f32; 3]]| v.iter().flatten().copied().collect::<Vec<f32>>();
        let pos = self.floats(&flat(&mesh.positions), 3, true, Some(ARRAY_BUFFER));
        let nor = self.floats(&flat(&mesh.normals), 3, false, Some(ARRAY_BUFFER));
        let mut attributes = format!("\"POSITION\":{pos},\"NORMAL\":{nor}");
        if mesh.colors.len() == mesh.positions.len() && !mesh.colors.is_empty() {
            let colors: Vec<f32> = mesh.colors.iter().flatten().copied().collect();
            let col = self.floats(&colors, 4, false, Some(ARRAY_BUFFER));
            let _ = write!(attributes, ",\"COLOR_0\":{col}");
        }
        let idx = self.indices(&mesh.indices);
        format!("{{\"attributes\":{{{attributes}}},\"indices\":{idx},\"material\":{material}}}")
    }

    /// Wraps everything into a GLB container.
    fn finish(self, rest: &str) -> Vec<u8> {
        let mut json = format!(
            "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"universe\"}},\
             \"buffers\":[{{\"byteLength\":{}}}],\"bufferViews\":[{}],\"accessors\":[{}],{rest}}}",
            self.bin.len().next_multiple_of(4),
            self.views.join(","),
            self.accessors.join(","),
        );
        while !json.len().is_multiple_of(4) {
            json.push(' ');
        }
        let mut bin = self.bin;
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let total = 12 + 8 + json.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(json.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(json.as_bytes());
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        out
    }
}

/// sRGB byte to linear.
fn linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// A box of `size` centred on the origin, flat-shaded.
fn cuboid(size: [f32; 3]) -> MeshData {
    let h = size.map(|k| k / 2.0);
    let mut m = MeshData::default();
    for axis in 0..3 {
        for sign in [1.0f32, -1.0] {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let base = m.positions.len() as u32;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let mut p = [0.0; 3];
                p[axis] = sign * h[axis];
                p[u] = a * h[u];
                p[v] = b * sign * h[v];
                m.positions.push(p);
                let mut n = [0.0; 3];
                n[axis] = sign;
                m.normals.push(n);
            }
            m.indices
                .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    m
}

fn joint_data(frames: &[&Joint]) -> (Vec<f32>, Vec<f32>) {
    let t = frames.iter().flat_map(|j| j.translation).collect();
    let r = frames.iter().flat_map(|j| j.rotation).collect();
    (t, r)
}

/// A creature with its animation clips, as GLB bytes.
#[must_use]
pub fn model_glb(name: &str, model: &Model, clips: &[Clip]) -> Vec<u8> {
    let mut b = Builder::default();
    let (mut meshes, mut materials, mut nodes) = (Vec::new(), Vec::new(), Vec::new());
    let children: Vec<String> = (1..=model.parts.len()).map(|i| i.to_string()).collect();
    nodes.push(format!(
        "{{\"name\":\"{}\",\"children\":[{}]}}",
        escape(name),
        children.join(",")
    ));
    for (i, p) in model.parts.iter().enumerate() {
        let color = p.color.map(linear);
        let glow = p.glow.min(1.0);
        materials.push(format!(
            "{{\"name\":\"part{i}\",\"pbrMetallicRoughness\":{{\"baseColorFactor\":{},\
             \"metallicFactor\":0.3,\"roughnessFactor\":0.6}},\"emissiveFactor\":{}}}",
            list([color[0], color[1], color[2], 1.0]),
            list(color.map(|c| c * glow)),
        ));
        let prim = b.primitive(&cuboid(p.size), i);
        meshes.push(format!("{{\"name\":\"part{i}\",\"primitives\":[{prim}]}}"));
        nodes.push(format!(
            "{{\"name\":\"part{i}\",\"mesh\":{i},\"translation\":{}}}",
            list(p.offset)
        ));
    }
    let mut animations = Vec::new();
    for clip in clips {
        let count = clip.frames.len().max(1);
        let times: Vec<f32> = (0..clip.frames.len())
            .map(|i| clip.duration * i as f32 / (count - 1).max(1) as f32)
            .collect();
        let input = b.floats(&times, 1, true, None);
        let (mut samplers, mut channels) = (Vec::new(), Vec::new());
        let mut track = |b: &mut Builder, node: usize, frames: Vec<&Joint>| {
            let (t, r) = joint_data(&frames);
            for (path, data, width) in [("translation", t, 3), ("rotation", r, 4)] {
                let output = b.floats(&data, width, false, None);
                channels.push(format!(
                    "{{\"sampler\":{},\"target\":{{\"node\":{node},\"path\":\"{path}\"}}}}",
                    samplers.len()
                ));
                samplers.push(format!(
                    "{{\"input\":{input},\"output\":{output},\"interpolation\":\"LINEAR\"}}"
                ));
            }
        };
        track(&mut b, 0, clip.frames.iter().map(|f| &f.0).collect());
        for part in 0..model.parts.len() {
            track(
                &mut b,
                part + 1,
                clip.frames.iter().map(|f| &f.1[part]).collect(),
            );
        }
        animations.push(format!(
            "{{\"name\":\"{}\",\"samplers\":[{}],\"channels\":[{}]}}",
            escape(clip.name),
            samplers.join(","),
            channels.join(",")
        ));
    }
    let mut rest = format!(
        "\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],\"nodes\":[{}],\"meshes\":[{}],\"materials\":[{}]",
        nodes.join(","),
        meshes.join(","),
        materials.join(",")
    );
    if !animations.is_empty() {
        let _ = write!(rest, ",\"animations\":[{}]", animations.join(","));
    }
    b.finish(&rest)
}

/// A mesh (terrain chunk) as GLB bytes.
#[must_use]
pub fn mesh_glb(name: &str, mesh: &MeshData) -> Vec<u8> {
    let mut b = Builder::default();
    let prim = b.primitive(mesh, 0);
    let name = escape(name);
    let rest = format!(
        "\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],\"nodes\":[{{\"name\":\"{name}\",\"mesh\":0}}],\
         \"meshes\":[{{\"name\":\"{name}\",\"primitives\":[{prim}]}}],\
         \"materials\":[{{\"name\":\"ground\",\"pbrMetallicRoughness\":{{\"metallicFactor\":0,\"roughnessFactor\":0.85}}}}]"
    );
    b.finish(&rest)
}

/// Escapes a string for JSON.
fn escape(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            '"' => vec!['\\', '"'],
            '\\' => vec!['\\', '\\'],
            c if c.is_control() => vec![' '],
            c => vec![c],
        })
        .collect()
}

/// FNV-1a 64-bit of some bytes: a stable content id for exported files.
#[must_use]
pub fn content_id(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::clips;
    use crate::creature::alien;
    use crate::mesh::mesh_chunk;
    use crate::voxel::{Chunk, Voxel};
    use universe_core::Seed;

    fn u32_at(b: &[u8], i: usize) -> u32 {
        u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
    }

    /// Checks the GLB container and returns (json, bin).
    fn parse(glb: &[u8]) -> (String, Vec<u8>) {
        assert_eq!(&glb[0..4], b"glTF");
        assert_eq!(u32_at(glb, 4), 2, "version");
        assert_eq!(u32_at(glb, 8) as usize, glb.len(), "total length");
        let json_len = u32_at(glb, 12) as usize;
        assert_eq!(&glb[16..20], b"JSON");
        assert_eq!(json_len % 4, 0);
        let json = String::from_utf8(glb[20..20 + json_len].to_vec()).unwrap();
        let bin_at = 20 + json_len;
        let bin_len = u32_at(glb, bin_at) as usize;
        assert_eq!(&glb[bin_at + 4..bin_at + 8], b"BIN\0");
        assert_eq!(bin_len % 4, 0);
        assert_eq!(bin_at + 8 + bin_len, glb.len());
        (json, glb[bin_at + 8..].to_vec())
    }

    fn balanced(json: &str) -> bool {
        let mut depth = 0i32;
        let mut in_string = false;
        for c in json.chars() {
            match c {
                '"' => in_string = !in_string,
                '{' | '[' if !in_string => depth += 1,
                '}' | ']' if !in_string => depth -= 1,
                _ => {}
            }
            if depth < 0 {
                return false;
            }
        }
        depth == 0 && !in_string
    }

    #[test]
    fn creatures_export_as_valid_deterministic_glb() {
        let model = alien(Seed(3)).1;
        let c = clips(&model);
        let glb = model_glb("Ix", &model, &c);
        assert_eq!(glb, model_glb("Ix", &model, &c), "deterministic");
        let (json, bin) = parse(&glb);
        assert!(balanced(&json), "{json}");
        assert!(json.contains("\"asset\":{\"version\":\"2.0\""));
        for name in ["idle", "walk", "hit", "die", "attack"] {
            assert!(
                json.contains(&format!("\"name\":\"{name}\"")),
                "clip {name}"
            );
        }
        // One node per part plus the root.
        assert_eq!(json.matches("\"mesh\":").count(), model.parts.len());
        assert!(json.contains(&format!("\"byteLength\":{}", bin.len())));
    }

    #[test]
    fn chunks_export_with_vertex_colours() {
        let mut chunk = Chunk::empty([0, 0, 0]);
        chunk.set(1, 1, 1, Voxel::ROCK);
        let mesh = mesh_chunk(&chunk, |_, _, _| false);
        let (json, bin) = parse(&mesh_glb("chunk", &mesh));
        assert!(balanced(&json));
        assert!(json.contains("\"COLOR_0\""));
        assert!(json.contains(&format!("\"count\":{}", mesh.positions.len())));
        assert!(json.contains(&format!("\"count\":{}", mesh.indices.len())));
        assert!(bin.len() >= mesh.positions.len() * 40 + mesh.indices.len() * 4);
    }

    #[test]
    fn content_ids_tell_files_apart() {
        let a = model_glb("a", &alien(Seed(1)).1, &[]);
        let b = model_glb("a", &alien(Seed(2)).1, &[]);
        assert_ne!(content_id(&a), content_id(&b));
        assert_eq!(content_id(&a), content_id(&a.clone()));
    }
}
