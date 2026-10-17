//! The sea on the CPU: the water grid displaced by the shared wave function,
//! exactly as `waves.wgsl` does it (same snapping, folded phases, distance
//! fade, and `f32` math), so every renderer draws the same sea.

use engine_assets::mesh::water_grid;
use engine_core::jobs;
use engine_core::math::{Mat4, Vec2, Vec3, Vec4};
use engine_render_api::look::light_level;
use engine_render_api::{Lighting, Water, WaterGrid};

use crate::raster::{ScreenTri, setup_triangle, trivially_outside};

/// Triangle batches set up in parallel (each one job).
const BATCHES: usize = 32;

/// Vertices per job when displacing the grid.
const VERTEX_CHUNK: usize = 2048;

/// One displaced grid vertex: camera-relative world position and clip
/// position.
#[derive(Debug, Clone, Copy, Default)]
struct WaterVertex {
    rel: Vec3,
    clip: Vec4,
}

pub(crate) struct WaterMesh {
    settings: WaterGrid,
    /// Grid positions relative to the snapped center (x, z), decoded like
    /// the GPU's dequantization.
    local: Vec<Vec2>,
    indices: Vec<u16>,
    /// Reused every frame.
    verts: Vec<WaterVertex>,
    /// Visible triangles, one list per batch (reused every frame).
    batches: Vec<Vec<ScreenTri>>,
}

impl WaterMesh {
    pub fn new(settings: &WaterGrid) -> Self {
        Self {
            settings: settings.clone(),
            local: Vec::new(),
            indices: Vec::new(),
            verts: Vec::new(),
            batches: (0..BATCHES).map(|_| Vec::new()).collect(),
        }
    }

    pub fn set_grid(&mut self, settings: &WaterGrid) {
        if *settings != self.settings {
            self.settings = settings.clone();
            self.local.clear();
        }
    }

    /// Builds the grid if needed. Returns false if the settings are invalid.
    fn ensure_grid(&mut self) -> bool {
        if !self.local.is_empty() {
            return true;
        }
        let s = &self.settings;
        match water_grid(s.inner_half_cells, s.cell_size, s.outer_steps, s.growth, 0) {
            Ok(mesh) => {
                let (min, extent) = (mesh.bounds.min, mesh.bounds.extent());
                self.local = mesh
                    .vertices
                    .iter()
                    .map(|v| {
                        let q = Vec2::new(v.position[0] as f32, v.position[2] as f32) / 65535.0;
                        Vec2::new(min.x, min.z) + q * Vec2::new(extent.x, extent.z)
                    })
                    .collect();
                self.indices = mesh.indices;
                self.verts = vec![WaterVertex::default(); self.local.len()];
                true
            }
            Err(e) => {
                tracing::error!("water grid settings are invalid: {e}");
                false
            }
        }
    }

    /// Displaces the grid for this frame and sets up its visible triangles
    /// (flat-shaded per facet, never culled) into [`Self::batches`].
    pub fn prepare(
        &mut self,
        water: &Water,
        camera_world: engine_core::math::DVec3,
        view_proj: Mat4,
        lighting: &Lighting,
        size: (u32, u32),
    ) {
        if !self.ensure_grid() {
            self.clear();
            return;
        }
        // Snap the grid to its fine cell size and fold the large world and
        // time terms into per-wave phases in f64 (as WaterPass::prepare).
        let cell = f64::from(self.settings.cell_size.max(0.01));
        let ox = (water.center.x / cell).round() * cell;
        let oz = (water.center.z / cell).round() * cell;
        let (params, phases) = water.waves.gpu_params(ox, oz, water.time);
        let origin = Vec3::new(
            (ox - camera_world.x) as f32,
            (0.0 - camera_world.y) as f32,
            (oz - camera_world.z) as f32,
        );
        let (fade_start, fade_end) = (self.settings.fade_start, self.settings.fade_end);
        let span = (fade_end - fade_start).max(0.001);

        let local = &self.local;
        jobs::for_each_chunk_mut(&mut self.verts, VERTEX_CHUNK, |chunk, verts| {
            let first = chunk * VERTEX_CHUNK;
            for (v, l) in verts.iter_mut().zip(&local[first..]) {
                let rel = origin + Vec3::new(l.x, 0.0, l.y);
                let dist = Vec2::new(rel.x, rel.z).length();
                let fade = ((fade_end - dist) / span).clamp(0.0, 1.0);
                // Skipped terms are exactly zero: faded-out vertices and
                // unused (flat) wave slots.
                let mut height = 0.0;
                if fade > 0.0 {
                    for (p, phase) in params.iter().zip(phases) {
                        if p[3] != 0.0 {
                            height += p[3] * (p[2] * (p[0] * l.x + p[1] * l.y) + phase).sin();
                        }
                    }
                }
                let rel = Vec3::new(rel.x, rel.y + height * fade, rel.z);
                *v = WaterVertex {
                    rel,
                    clip: view_proj * rel.extend(1.0),
                };
            }
        });

        let verts = &self.verts;
        let indices = &self.indices;
        let tri_count = indices.len() / 3;
        let per_batch = tri_count.div_ceil(self.batches.len()).max(1);
        jobs::for_each_mut(&mut self.batches, |batch, out| {
            out.clear();
            let first = (batch * per_batch).min(tri_count);
            let last = ((batch + 1) * per_batch).min(tri_count);
            for tri in indices[first * 3..last * 3].as_chunks::<3>().0 {
                let [a, b, c] = [0, 1, 2].map(|i| verts[usize::from(tri[i])]);
                let clip = [a.clip, b.clip, c.clip];
                if trivially_outside(&clip) {
                    continue; // skip the lighting work for off-screen facets
                }
                // One normal per facet, facing up (as `facet_normal`).
                let cross = (b.rel - a.rel).cross(c.rel - a.rel);
                let mut n = if cross.length_squared() > 1e-12 {
                    cross.normalize()
                } else {
                    Vec3::Y
                };
                if n.y < 0.0 {
                    n = -n;
                }
                let light = light_level(n, lighting);
                setup_triangle(
                    clip,
                    size,
                    false,
                    water.ramp,
                    lighting.tint,
                    light,
                    1.0,
                    true,
                    out,
                );
            }
        });
    }

    /// No water this frame.
    pub fn clear(&mut self) {
        for batch in &mut self.batches {
            batch.clear();
        }
    }

    /// This frame's visible water triangles, in batches (draw order is batch
    /// order, then order within each batch).
    pub fn batches(&self) -> &[Vec<ScreenTri>] {
        &self.batches
    }
}
