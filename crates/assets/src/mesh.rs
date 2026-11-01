//! Meshes: a compact vertex format and procedural shapes.
//!
//! # Vertex format (16 bytes, D-033)
//! - `position`: three `u16`, quantized within the mesh's [`Aabb`]. Decode as
//!   `bounds.min + q / 65535 * bounds.extent()`. A 50 m ship gets < 1 mm steps.
//! - `normal`: `i8` x4 (snorm, `w` unused). Flat-shaded meshes repeat the face
//!   normal on each of its three vertices.
//! - `ramp`: index of the material ramp in the look definition (D-034).
//!   Lighting and fog choose a step along the ramp, so final colors are always
//!   palette colors. Three reserved bytes keep the vertex at 16 bytes.
//!
//! Mesh data has no GPU types; `Vertex` is `bytemuck::Pod` so a renderer can
//! upload `vertices` directly.

use bevy_reflect::TypePath;
use bytemuck::{Pod, Zeroable};
use engine_core::Handle;
use engine_core::math::Vec3;
use serde::{Deserialize, Serialize};

/// One packed vertex. See the module docs for the encoding.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Pod, Zeroable, Serialize, Deserialize)]
pub struct Vertex {
    pub position: [u16; 3],
    pub _pad: u16,
    pub normal: [i8; 4],
    pub ramp: u8,
    pub _reserved: [u8; 3],
}

/// Axis-aligned bounding box in mesh space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn extent(&self) -> Vec3 {
        self.max - self.min
    }

    /// Smallest box containing all `points`. `None` if there are none.
    pub fn from_points(points: impl IntoIterator<Item = Vec3>) -> Option<Self> {
        let mut iter = points.into_iter();
        let first = iter.next()?;
        Some(iter.fold(
            Self {
                min: first,
                max: first,
            },
            |b, p| Self {
                min: b.min.min(p),
                max: b.max.max(p),
            },
        ))
    }
}

/// A lower-detail stand-in used beyond `min_distance` (D-033: the field exists
/// from the start, no renderer uses it yet).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshLod {
    pub min_distance: f32,
    pub mesh: Handle<Mesh>,
}

/// An indexed triangle mesh. `TypePath` lets components reflect a
/// `Handle<Mesh>`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TypePath)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    /// Triangle list. `u16` keeps index buffers small; low-poly meshes stay
    /// under 65,536 vertices.
    pub indices: Vec<u16>,
    /// Quantization range for `Vertex::position`.
    pub bounds: Aabb,
    /// Light baked at each vertex (D-109): empty for a mesh that isn't
    /// baked, else one entry per vertex, a level per channel
    /// (`crate::light`). Renderers mix the channels by the snapshot's
    /// `Lighting::channels`.
    pub light: Vec<crate::light::VertexLight>,
    /// Lower-detail versions, nearest first. Saved files reference LODs by
    /// path later, so handles are not serialized.
    #[serde(skip)]
    pub lods: Vec<MeshLod>,
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// It carries baked light, one entry per vertex.
    pub fn is_baked(&self) -> bool {
        !self.light.is_empty() && self.light.len() == self.vertices.len()
    }

    /// Decodes a vertex position back to mesh space.
    pub fn decode_position(&self, v: &Vertex) -> Vec3 {
        let q = Vec3::new(
            v.position[0] as f32,
            v.position[1] as f32,
            v.position[2] as f32,
        );
        self.bounds.min + q / 65535.0 * self.bounds.extent()
    }

    /// CPU memory used by vertex and index data, for the memory budget.
    pub fn byte_size(&self) -> usize {
        std::mem::size_of_val(self.vertices.as_slice())
            + std::mem::size_of_val(self.indices.as_slice())
            + std::mem::size_of_val(self.light.as_slice())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MeshError {
    #[error("mesh has no vertices")]
    Empty,
    #[error("mesh has {0} vertices; the limit is 65,536")]
    TooManyVertices(usize),
}

/// Builds meshes from `f32` positions, then quantizes them.
#[derive(Debug, Default, Clone)]
pub struct MeshBuilder {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    ramps: Vec<u8>,
    indices: Vec<u32>,
}

impl MeshBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one vertex and returns its index.
    pub fn vertex(&mut self, position: Vec3, normal: Vec3, ramp: u8) -> u32 {
        self.positions.push(position);
        self.normals.push(normal);
        self.ramps.push(ramp);
        (self.positions.len() - 1) as u32
    }

    pub fn triangle(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend([a, b, c]);
    }

    /// Adds a flat-shaded triangle (its own three vertices, face normal).
    /// Counter-clockwise winding faces the viewer.
    pub fn flat_triangle(&mut self, a: Vec3, b: Vec3, c: Vec3, ramp: u8) {
        let normal = (b - a).cross(c - a).normalize_or_zero();
        let i = self.vertex(a, normal, ramp);
        self.vertex(b, normal, ramp);
        self.vertex(c, normal, ramp);
        self.triangle(i, i + 1, i + 2);
    }

    /// Adds a flat-shaded quad `a b c d` (counter-clockwise) as two triangles.
    pub fn flat_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, ramp: u8) {
        let normal = (b - a).cross(c - a).normalize_or_zero();
        let i = self.vertex(a, normal, ramp);
        self.vertex(b, normal, ramp);
        self.vertex(c, normal, ramp);
        self.vertex(d, normal, ramp);
        self.triangle(i, i + 1, i + 2);
        self.triangle(i, i + 2, i + 3);
    }

    /// Quantizes and packs into a [`Mesh`].
    pub fn build(self) -> Result<Mesh, MeshError> {
        let bounds = Aabb::from_points(self.positions.iter().copied()).ok_or(MeshError::Empty)?;
        if self.positions.len() > u16::MAX as usize + 1 {
            return Err(MeshError::TooManyVertices(self.positions.len()));
        }
        // Flat axes (a quad lying in a plane) have zero extent; avoid dividing by 0.
        let extent = bounds.extent().max(Vec3::splat(f32::MIN_POSITIVE));
        let vertices = self
            .positions
            .iter()
            .zip(&self.normals)
            .zip(&self.ramps)
            .map(|((&p, &n), &ramp)| {
                let q = ((p - bounds.min) / extent * 65535.0).round();
                Vertex {
                    position: [q.x as u16, q.y as u16, q.z as u16],
                    _pad: 0,
                    normal: [snorm8(n.x), snorm8(n.y), snorm8(n.z), 0],
                    ramp,
                    _reserved: [0; 3],
                }
            })
            .collect();
        Ok(Mesh {
            vertices,
            indices: self.indices.into_iter().map(|i| i as u16).collect(),
            bounds,
            light: Vec::new(),
            lods: Vec::new(),
        })
    }
}

fn snorm8(v: f32) -> i8 {
    (v.clamp(-1.0, 1.0) * 127.0).round() as i8
}

/// A flat-shaded box centered on the origin.
pub fn cuboid(size: Vec3, ramp: u8) -> Mesh {
    let mut b = MeshBuilder::new();
    b.add_box(Vec3::ZERO, size, ramp);
    b.build().expect("a box has 24 vertices")
}

impl MeshBuilder {
    /// Adds a flat-shaded box (24 vertices, 12 triangles) of `size` around
    /// `center`. Several boxes make one mesh, for example a ladder.
    pub fn add_box(&mut self, center: Vec3, size: Vec3, ramp: u8) {
        let h = size / 2.0;
        let corner = |x: f32, y: f32, z: f32| center + Vec3::new(x * h.x, y * h.y, z * h.z);
        // Each face counter-clockwise when seen from outside.
        self.flat_quad(
            corner(-1., -1., 1.),
            corner(1., -1., 1.),
            corner(1., 1., 1.),
            corner(-1., 1., 1.),
            ramp,
        ); // +Z
        self.flat_quad(
            corner(1., -1., -1.),
            corner(-1., -1., -1.),
            corner(-1., 1., -1.),
            corner(1., 1., -1.),
            ramp,
        ); // -Z
        self.flat_quad(
            corner(1., -1., 1.),
            corner(1., -1., -1.),
            corner(1., 1., -1.),
            corner(1., 1., 1.),
            ramp,
        ); // +X
        self.flat_quad(
            corner(-1., -1., -1.),
            corner(-1., -1., 1.),
            corner(-1., 1., 1.),
            corner(-1., 1., -1.),
            ramp,
        ); // -X
        self.flat_quad(
            corner(-1., 1., 1.),
            corner(1., 1., 1.),
            corner(1., 1., -1.),
            corner(-1., 1., -1.),
            ramp,
        ); // +Y
        self.flat_quad(
            corner(-1., -1., -1.),
            corner(1., -1., -1.),
            corner(1., -1., 1.),
            corner(-1., -1., 1.),
            ramp,
        ); // -Y
    }

    /// Like [`add_box`](Self::add_box), with each face split into a grid of
    /// cells no bigger than `cell` on a side (D-107), so light stored at
    /// corners can change across a face. The vertices are shared within a
    /// face (each face keeps its own normal). A `cell` of 0 or less, or one
    /// bigger than the box, leaves the faces whole.
    pub fn add_box_cells(&mut self, center: Vec3, size: Vec3, ramp: u8, cell: f32) {
        let h = size / 2.0;
        let corner = |x: f32, y: f32, z: f32| center + Vec3::new(x * h.x, y * h.y, z * h.z);
        let faces = [
            [(-1., -1., 1.), (1., -1., 1.), (1., 1., 1.), (-1., 1., 1.)], // +Z
            [
                (1., -1., -1.),
                (-1., -1., -1.),
                (-1., 1., -1.),
                (1., 1., -1.),
            ], // -Z
            [(1., -1., 1.), (1., -1., -1.), (1., 1., -1.), (1., 1., 1.)], // +X
            [
                (-1., -1., -1.),
                (-1., -1., 1.),
                (-1., 1., 1.),
                (-1., 1., -1.),
            ], // -X
            [(-1., 1., 1.), (1., 1., 1.), (1., 1., -1.), (-1., 1., -1.)], // +Y
            [
                (-1., -1., -1.),
                (1., -1., -1.),
                (1., -1., 1.),
                (-1., -1., 1.),
            ], // -Y
        ];
        for [a, b, _, d] in faces {
            let a = corner(a.0, a.1, a.2);
            let (u, v) = (corner(b.0, b.1, b.2) - a, corner(d.0, d.1, d.2) - a);
            self.face_cells(a, u, v, ramp, cell);
        }
    }

    /// The flat quad `a`, `a + u`, `a + u + v`, `a + v` (counter-clockwise),
    /// split into a grid of cells no bigger than `cell` on a side.
    fn face_cells(&mut self, a: Vec3, u: Vec3, v: Vec3, ramp: u8, cell: f32) {
        let cells = |edge: Vec3| {
            if cell > 0.0 {
                ((edge.length() / cell).ceil() as u32).max(1)
            } else {
                1
            }
        };
        let (nu, nv) = (cells(u), cells(v));
        let normal = u.cross(v).normalize_or_zero();
        let first = self.positions.len() as u32;
        for j in 0..=nv {
            for i in 0..=nu {
                let p = a + u * (i as f32 / nu as f32) + v * (j as f32 / nv as f32);
                self.vertex(p, normal, ramp);
            }
        }
        let stride = nu + 1;
        for j in 0..nv {
            for i in 0..nu {
                let k = first + j * stride + i;
                // The same two triangles as `flat_quad`: a b c, then a c d.
                self.triangle(k, k + 1, k + stride + 1);
                self.triangle(k, k + stride + 1, k + stride);
            }
        }
    }
}

/// A flat grid in the XZ plane, centered on the origin, with shared vertices
/// (`(cols + 1) * (rows + 1)` of them). Used for the ocean, which is displaced
/// in the vertex shader and flat-shaded per face there.
pub fn grid(cols: u32, rows: u32, cell_size: f32, ramp: u8) -> Result<Mesh, MeshError> {
    let mut b = MeshBuilder::new();
    let origin = Vec3::new(cols as f32 * cell_size, 0.0, rows as f32 * cell_size) / -2.0;
    for z in 0..=rows {
        for x in 0..=cols {
            let p = origin + Vec3::new(x as f32 * cell_size, 0.0, z as f32 * cell_size);
            b.vertex(p, Vec3::Y, ramp);
        }
    }
    let stride = cols + 1;
    for z in 0..rows {
        for x in 0..cols {
            let i = z * stride + x;
            // Counter-clockwise seen from above (+Y).
            b.triangle(i, i + stride, i + 1);
            b.triangle(i + 1, i + stride, i + stride + 1);
        }
    }
    b.build()
}

/// Coordinates along one axis of a water grid: `inner_half_cells` cells of
/// `cell_size` on each side of 0, then `outer_steps` cells that each grow by
/// `growth`, so the grid reaches far (to the horizon) with few vertices.
pub fn water_grid_axis(
    inner_half_cells: u32,
    cell_size: f32,
    outer_steps: u32,
    growth: f32,
) -> Vec<f32> {
    let mut positive = Vec::new();
    let mut at = 0.0;
    for _ in 0..inner_half_cells {
        at += cell_size;
        positive.push(at);
    }
    let mut step = cell_size;
    for _ in 0..outer_steps {
        step *= growth;
        at += step;
        positive.push(at);
    }
    let mut axis: Vec<f32> = positive.iter().rev().map(|v| -v).collect();
    axis.push(0.0);
    axis.extend(positive);
    axis
}

/// A flat water grid in the XZ plane centered on the origin, fine near the
/// center and coarser outward (see [`water_grid_axis`]). Shared vertices; the
/// renderer displaces it with the wave function and flat-shades each facet.
pub fn water_grid(
    inner_half_cells: u32,
    cell_size: f32,
    outer_steps: u32,
    growth: f32,
    ramp: u8,
) -> Result<Mesh, MeshError> {
    let axis = water_grid_axis(inner_half_cells, cell_size, outer_steps, growth);
    let n = axis.len() as u32;
    let mut b = MeshBuilder::new();
    for &z in &axis {
        for &x in &axis {
            b.vertex(Vec3::new(x, 0.0, z), Vec3::Y, ramp);
        }
    }
    if (n * n) as usize > u16::MAX as usize + 1 {
        return Err(MeshError::TooManyVertices((n * n) as usize));
    }
    for z in 0..n - 1 {
        for x in 0..n - 1 {
            let i = z * n + x;
            b.triangle(i, i + n, i + 1);
            b.triangle(i + 1, i + n, i + n + 1);
        }
    }
    b.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WOOD: u8 = 3;

    #[test]
    fn vertex_is_sixteen_bytes() {
        assert_eq!(std::mem::size_of::<Vertex>(), 16);
    }

    #[test]
    fn boxes_combine_into_one_mesh_at_their_centers() {
        let mut b = MeshBuilder::new();
        b.add_box(Vec3::new(-2.0, 0.0, 0.0), Vec3::ONE, 3);
        b.add_box(Vec3::new(2.0, 1.0, 0.0), Vec3::ONE, 3);
        let mesh = b.build().unwrap();
        assert_eq!(mesh.vertices.len(), 48);
        assert_eq!(mesh.triangle_count(), 24);
        assert!(
            mesh.bounds
                .min
                .abs_diff_eq(Vec3::new(-2.5, -0.5, -0.5), 1e-6)
        );
        assert!(mesh.bounds.max.abs_diff_eq(Vec3::new(2.5, 1.5, 0.5), 1e-6));
    }

    /// A box split into cells (D-107): each face a grid of cells no bigger
    /// than asked, covering the same box and facing the same way as the
    /// whole box's faces.
    #[test]
    fn boxes_split_into_cells() {
        let size = Vec3::new(2.0, 1.0, 3.0);
        let mut b = MeshBuilder::new();
        b.add_box_cells(Vec3::ZERO, size, WOOD, 0.75);
        let mesh = b.build().unwrap();
        // Cells per edge: x 3, y 2, z 4.
        let (x, y, z) = (3, 2, 4);
        let quads = 2 * (x * y + y * z + x * z);
        assert_eq!(mesh.triangle_count(), 2 * quads);
        let verts = 2 * ((x + 1) * (y + 1) + (y + 1) * (z + 1) + (x + 1) * (z + 1));
        assert_eq!(mesh.vertices.len(), verts);
        assert!(mesh.bounds.min.abs_diff_eq(-size / 2.0, 1e-6));
        assert!(mesh.bounds.max.abs_diff_eq(size / 2.0, 1e-6));
        // The same total area facing each way as the whole box.
        let area_by_normal = |m: &MeshBuilder| {
            let mut sums = std::collections::BTreeMap::new();
            for t in m.indices.chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| m.positions[t[i] as usize]);
                let n = (b - a).cross(c - a);
                let key = n.normalize().to_array().map(|c| c.round() as i32);
                *sums.entry(key).or_insert(0.0) += n.length() / 2.0;
            }
            sums
        };
        let mut split = MeshBuilder::new();
        split.add_box_cells(Vec3::ZERO, size, WOOD, 0.75);
        let mut whole = MeshBuilder::new();
        whole.add_box(Vec3::ZERO, size, WOOD);
        let (s, w) = (area_by_normal(&split), area_by_normal(&whole));
        assert_eq!(s.len(), 6);
        for (k, area) in &w {
            assert!((s[k] - area).abs() < 1e-4, "{k:?}: {} vs {area}", s[k]);
        }
        // No cell size: whole faces, like `add_box`.
        let mut b = MeshBuilder::new();
        b.add_box_cells(Vec3::ZERO, size, WOOD, 0.0);
        assert_eq!(b.build().unwrap().triangle_count(), 12);
    }

    #[test]
    fn cuboid_is_closed_and_flat_shaded() {
        let mesh = cuboid(Vec3::new(2.0, 4.0, 6.0), WOOD);
        assert_eq!(mesh.triangle_count(), 12);
        assert_eq!(mesh.vertices.len(), 24);
        assert_eq!(mesh.bounds.min, Vec3::new(-1.0, -2.0, -3.0));

        // Every face normal points away from the center (outward winding).
        for tri in mesh.indices.chunks(3) {
            let [a, b, c] =
                [0, 1, 2].map(|k| mesh.decode_position(&mesh.vertices[tri[k] as usize]));
            let normal = (b - a).cross(c - a);
            let centroid = (a + b + c) / 3.0;
            assert!(
                normal.dot(centroid) > 0.0,
                "inward-facing triangle at {centroid}"
            );
            let stored = mesh.vertices[tri[0] as usize].normal;
            let stored = Vec3::new(stored[0] as f32, stored[1] as f32, stored[2] as f32) / 127.0;
            assert!(stored.dot(normal.normalize()) > 0.99);
        }
    }

    #[test]
    fn quantization_error_is_below_one_step() {
        let size = Vec3::new(50.0, 12.0, 9.0);
        let mesh = cuboid(size, WOOD);
        let step = size / 65535.0;
        for v in &mesh.vertices {
            let p = mesh.decode_position(v);
            let ideal = (p / (size / 2.0)).round() * (size / 2.0);
            let error = (p - ideal).abs();
            assert!(error.cmple(step).all(), "error {error} > step {step}");
        }
    }

    #[test]
    fn grid_counts_and_winding() {
        let mesh = grid(4, 3, 2.0, WOOD).unwrap();
        assert_eq!(mesh.vertices.len(), 5 * 4);
        assert_eq!(mesh.triangle_count(), 4 * 3 * 2);
        assert_eq!(mesh.bounds.min, Vec3::new(-4.0, 0.0, -3.0));
        for tri in mesh.indices.chunks(3) {
            let [a, b, c] =
                [0, 1, 2].map(|k| mesh.decode_position(&mesh.vertices[tri[k] as usize]));
            assert!((b - a).cross(c - a).y > 0.0, "grid triangle faces down");
        }
    }

    #[test]
    fn too_many_vertices_is_an_error() {
        assert_eq!(
            grid(256, 256, 1.0, WOOD),
            Err(MeshError::TooManyVertices(257 * 257))
        );
    }

    #[test]
    fn empty_builder_is_an_error() {
        assert_eq!(MeshBuilder::new().build(), Err(MeshError::Empty));
    }
}

#[cfg(test)]
mod water_tests {
    use super::*;

    #[test]
    fn axis_is_symmetric_fine_in_the_middle_and_growing_outward() {
        let axis = water_grid_axis(3, 2.0, 3, 2.0);
        assert_eq!(
            axis,
            vec![
                -34.0, -18.0, -10.0, -6.0, -4.0, -2.0, 0.0, 2.0, 4.0, 6.0, 10.0, 18.0, 34.0
            ]
        );
    }

    #[test]
    fn water_grid_fits_and_faces_up() {
        let mesh = water_grid(48, 2.0, 40, 1.12, 0).unwrap();
        let n = 2 * (48 + 40) + 1;
        assert_eq!(mesh.vertices.len(), n * n);
        assert!(
            mesh.bounds.max.x > 1500.0,
            "reaches toward the horizon: {}",
            mesh.bounds.max.x
        );
        let tri = &mesh.indices[0..3];
        let [a, b, c] = [0, 1, 2].map(|k| mesh.decode_position(&mesh.vertices[tri[k] as usize]));
        assert!((b - a).cross(c - a).y > 0.0);
    }

    #[test]
    fn oversized_water_grid_is_rejected() {
        assert!(matches!(
            water_grid(200, 1.0, 0, 1.0, 0),
            Err(MeshError::TooManyVertices(_))
        ));
    }
}
