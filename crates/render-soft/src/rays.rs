//! The view ray through each pixel center, kept per column and per row so
//! shading needs no matrix work per pixel.
//!
//! For a pixel, the view-space ray at depth `z = -1` is `(vx[x], vy[y], -1)`
//! (from the projection's x and y scale). A point drawn there with clip `w`
//! sits at `w * ray`, which is how the GPU's perspective-correct position
//! comes out too.

use engine_core::math::Vec3;

#[derive(Default)]
pub(crate) struct Rays {
    /// `ndc_x / proj_x` for each column.
    pub vx: Vec<f32>,
    /// `ndc_y / proj_y` for each row.
    pub vy: Vec<f32>,
    key: (u32, u32, u32, u32),
}

impl Rays {
    /// Rebuilds the tables when the frame size or projection changes.
    pub fn update(&mut self, size: (u32, u32), proj_x: f32, proj_y: f32) {
        let key = (size.0, size.1, proj_x.to_bits(), proj_y.to_bits());
        if key == self.key && !self.vx.is_empty() {
            return;
        }
        self.key = key;
        self.vx = (0..size.0)
            .map(|x| (2.0 * (x as f32 + 0.5) / size.0 as f32 - 1.0) / proj_x)
            .collect();
        self.vy = (0..size.1)
            .map(|y| (1.0 - 2.0 * (y as f32 + 0.5) / size.1 as f32) / proj_y)
            .collect();
    }

    /// The view-space ray through pixel `(x, y)` at depth `z = -1`.
    pub fn at(&self, x: u32, y: u32) -> Vec3 {
        Vec3::new(self.vx[x as usize], self.vy[y as usize], -1.0)
    }
}
