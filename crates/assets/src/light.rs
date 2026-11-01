//! Baked light (D-105, D-108): light stored at mesh corners, one level per
//! channel, worked out ahead of time by `engine-light-bake` and mixed while
//! playing by which lights are on.
//!
//! Each vertex has [`LIGHT_CHANNELS`] levels, 0 (none) to 255 (full). What a
//! channel means is up to the game (for TCS: channel 0 is the open sky, and
//! each light switch has one of its own).
//!
//! A bake can also hold a [`LightGrid`]: the light at points spaced evenly
//! through a box, for lighting things that move or aren't baked (D-110).

use engine_core::math::Vec3;
use serde::{Deserialize, Serialize};

/// Light levels stored per vertex.
pub const LIGHT_CHANNELS: usize = 8;

/// One vertex's baked light: a level per channel.
pub type VertexLight = [u8; LIGHT_CHANNELS];

/// A bake: per mesh (in the order they were baked), per vertex (in the
/// mesh's order), the light in each channel; and optionally a grid of light
/// in the same space.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LightBake {
    /// What was baked, as a hash of everything the bake depends on: when
    /// the inputs change, the key no longer matches and the bake is stale.
    pub key: u64,
    pub meshes: Vec<Vec<VertexLight>>,
    /// The light through the space between the meshes (D-110).
    pub grid: Option<LightGrid>,
}

impl LightBake {
    /// The bake's size in memory, bytes (for the budget).
    pub fn bytes(&self) -> usize {
        let meshes: usize = self.meshes.iter().map(|m| m.len() * LIGHT_CHANNELS).sum();
        meshes + self.grid.as_ref().map_or(0, LightGrid::bytes)
    }
}

/// Baked light at points spaced evenly through a box (D-110): a level per
/// channel at each point, like a mesh corner but with no surface. Points
/// inside something solid are closed: they hold no light and are left out
/// when sampling, so light doesn't seem to come through walls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LightGrid {
    /// Where point `(0, 0, 0)` is.
    pub origin: [f32; 3],
    /// Meters between neighboring points.
    pub spacing: f32,
    /// Points along each axis (at least 2).
    pub size: [u32; 3],
    /// Per point, x fastest, then y, then z.
    pub levels: Vec<VertexLight>,
    /// Per point, in the same order: false inside something solid.
    pub open: Vec<bool>,
}

impl LightGrid {
    /// A dark grid with every point open, covering `min` to `max` (and a
    /// little more, to the next whole spacing).
    pub fn covering(min: Vec3, max: Vec3, spacing: f32) -> Self {
        let spacing = spacing.max(0.01);
        let points = |d: f32| ((d / spacing).ceil().max(0.0) as u32 + 1).max(2);
        let extent = (max - min).max(Vec3::ZERO);
        let size = [points(extent.x), points(extent.y), points(extent.z)];
        let count = size.iter().map(|&n| n as usize).product();
        Self {
            origin: min.to_array(),
            spacing,
            size,
            levels: vec![[0; LIGHT_CHANNELS]; count],
            open: vec![true; count],
        }
    }

    /// The number of points.
    pub fn len(&self) -> usize {
        self.levels.len()
    }

    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    /// Where point `index` is.
    pub fn point(&self, index: usize) -> Vec3 {
        let [nx, ny, _] = self.size.map(|n| n as usize);
        let (x, y, z) = (index % nx, (index / nx) % ny, index / (nx * ny));
        Vec3::from(self.origin) + Vec3::new(x as f32, y as f32, z as f32) * self.spacing
    }

    /// The light at `p`, a level per channel (0 to 1): blended from the eight
    /// points around it by distance (trilinear), over the open ones only.
    /// Nothing outside the grid, or where all eight are closed.
    pub fn sample(&self, p: Vec3) -> [f32; LIGHT_CHANNELS] {
        let mut out = [0.0; LIGHT_CHANNELS];
        let f = (p - Vec3::from(self.origin)) / self.spacing;
        let mut base = [0usize; 3];
        let mut frac = [0.0f32; 3];
        for axis in 0..3 {
            let last = self.size[axis].saturating_sub(1) as f32;
            if !(0.0..=last).contains(&f[axis]) || self.size[axis] < 2 {
                return out;
            }
            let i = (f[axis].floor() as usize).min(self.size[axis] as usize - 2);
            base[axis] = i;
            frac[axis] = f[axis] - i as f32;
        }
        let [nx, ny, _] = self.size.map(|n| n as usize);
        let mut total = 0.0;
        for corner in 0..8 {
            let step = [corner & 1, (corner >> 1) & 1, (corner >> 2) & 1];
            let index = (base[0] + step[0]) + nx * ((base[1] + step[1]) + ny * (base[2] + step[2]));
            if !self.open[index] {
                continue;
            }
            let weight: f32 = (0..3)
                .map(|a| if step[a] == 1 { frac[a] } else { 1.0 - frac[a] })
                .product();
            total += weight;
            for (o, &level) in out.iter_mut().zip(&self.levels[index]) {
                *o += weight * f32::from(level);
            }
        }
        if total > 1e-6 {
            out = out.map(|o| o / (total * 255.0));
        } else {
            out = [0.0; LIGHT_CHANNELS];
        }
        out
    }

    /// The grid's size in memory, bytes.
    pub fn bytes(&self) -> usize {
        self.levels.len() * (LIGHT_CHANNELS + 1)
    }
}

/// FNV-1a, 64 bits: a small hash that stays the same across Rust versions
/// and machines (the standard library's does not promise that), for a
/// bake's key.
pub fn stable_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_fnv1a() {
        // Known FNV-1a 64 values.
        assert_eq!(stable_hash(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(stable_hash(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_ne!(stable_hash(b"ab"), stable_hash(b"ba"));
    }

    fn grid() -> LightGrid {
        // 3 x 2 x 2 points, 1 m apart, from the origin.
        let mut g = LightGrid::covering(Vec3::ZERO, Vec3::new(2.0, 1.0, 1.0), 1.0);
        assert_eq!(g.size, [3, 2, 2]);
        for i in 0..g.len() {
            // Channel 1 is 255 * x / 2: brighter toward +x.
            g.levels[i][1] = (g.point(i).x * 127.5) as u8;
        }
        g
    }

    #[test]
    fn points_are_laid_out_x_first() {
        let g = grid();
        assert_eq!(g.point(0), Vec3::ZERO);
        assert_eq!(g.point(1), Vec3::X);
        assert_eq!(g.point(3), Vec3::Y);
        assert_eq!(g.point(6), Vec3::Z);
        assert_eq!(g.point(11), Vec3::new(2.0, 1.0, 1.0));
    }

    #[test]
    fn a_grid_blends_between_its_points() {
        let g = grid();
        let at = |p: Vec3| g.sample(p)[1];
        assert!((at(Vec3::ZERO) - 0.0).abs() < 1e-3);
        assert!((at(Vec3::new(2.0, 1.0, 1.0)) - 1.0).abs() < 1e-3);
        assert!((at(Vec3::new(0.5, 0.3, 0.7)) - 0.25).abs() < 1e-2);
        assert!((at(Vec3::new(1.5, 0.5, 0.5)) - 0.75).abs() < 1e-2);
        assert_eq!(g.sample(Vec3::new(-0.1, 0.5, 0.5)), [0.0; LIGHT_CHANNELS]);
        assert_eq!(g.sample(Vec3::new(1.0, 1.5, 0.5)), [0.0; LIGHT_CHANNELS]);
    }

    #[test]
    fn closed_points_are_left_out() {
        let mut g = grid();
        // Close every point at x = 2: halfway to them, the light is the
        // open side's alone, not dimmed toward the wall's darkness.
        for i in 0..g.len() {
            if g.point(i).x > 1.5 {
                g.open[i] = false;
                g.levels[i] = [0; LIGHT_CHANNELS];
            }
        }
        assert!((g.sample(Vec3::new(1.5, 0.5, 0.5))[1] - 0.5).abs() < 1e-2);
        // All eight around closed: nothing.
        g.open.fill(false);
        assert_eq!(g.sample(Vec3::new(1.5, 0.5, 0.5)), [0.0; LIGHT_CHANNELS]);
    }
}
