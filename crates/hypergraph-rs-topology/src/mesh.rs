//! Batches of coloured strokes and dots, rebuilt into one mesh each frame they change.
//!
//! Every batch is flat, lies on the plane at a given height, faces up, and carries a colour on
//! each vertex. Its material is unlit and additive, so where strokes cross they brighten.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// Vertices and triangles of one batch, in scene coordinates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Batch {
    /// Vertex positions.
    pub positions: Vec<[f32; 3]>,
    /// Vertex colours, linear RGBA.
    pub colors: Vec<[f32; 4]>,
    /// Triangle indices.
    pub indices: Vec<u32>,
}

impl Batch {
    /// An empty batch.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties the batch and keeps its memory.
    pub fn clear(&mut self) {
        self.positions.clear();
        self.colors.clear();
        self.indices.clear();
    }

    /// The count of vertices.
    #[must_use]
    pub fn len(&self) -> usize {
        self.positions.len()
    }

    /// Whether the batch holds nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }

    fn quad(&mut self, corners: [Vec3; 4], colors: [[f32; 4]; 4]) {
        let base = self.positions.len() as u32;
        self.positions.extend(corners.map(|c| c.to_array()));
        self.colors.extend(colors);
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base + 1, base + 3, base + 2]);
    }

    /// A stroke from `a` to `b` (scene points), `width` wide, coloured `ca` at `a` and `cb` at
    /// `b`. A stroke shorter than `1e-6` is skipped.
    pub fn stroke(&mut self, a: Vec3, b: Vec3, width: f32, ca: [f32; 4], cb: [f32; 4]) {
        let d = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
        let len = d.length();
        if !(len.is_finite() && len >= 1e-6) {
            return;
        }
        let side = Vec3::new(-d.z, 0.0, d.x) / len * (width / 2.0);
        self.quad([a + side, a - side, b + side, b - side], [ca, ca, cb, cb]);
    }

    /// A closed path of scene points, each segment a stroke of one colour.
    pub fn ring(&mut self, path: &[Vec3], width: f32, color: [f32; 4]) {
        for (i, a) in path.iter().enumerate() {
            let b = path[(i + 1) % path.len()];
            self.stroke(*a, b, width, color, color);
        }
    }

    /// A diamond of half-diagonal `r` at `at`, pointed along `dir` (any length; zero points
    /// along x).
    pub fn diamond(&mut self, at: Vec3, dir: Vec3, r: f32, color: [f32; 4]) {
        let flat = Vec3::new(dir.x, 0.0, dir.z);
        let u = flat.try_normalize().unwrap_or(Vec3::X);
        let v = Vec3::new(-u.z, 0.0, u.x);
        let long = u * (r * 1.8);
        let wide = v * (r * 0.7);
        self.quad([at + long, at + wide, at - wide, at - long], [color; 4]);
    }

    /// Moves the batch into `mesh`, replacing its positions, normals, colours and indices. The
    /// batch is left empty.
    pub fn write_to(&mut self, mesh: &mut Mesh) {
        let normals = vec![[0.0_f32, 1.0, 0.0]; self.positions.len()];
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            std::mem::take(&mut self.positions),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, std::mem::take(&mut self.colors));
        mesh.insert_indices(Indices::U32(std::mem::take(&mut self.indices)));
    }

    /// A new mesh holding the batch.
    #[must_use]
    pub fn to_mesh(&self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        self.clone().write_to(&mut mesh);
        mesh
    }
}

/// `c` times `k` in its colour channels, alpha kept.
#[must_use]
pub fn scaled(c: LinearRgba, k: f32) -> [f32; 4] {
    [c.red * k, c.green * k, c.blue * k, c.alpha]
}
