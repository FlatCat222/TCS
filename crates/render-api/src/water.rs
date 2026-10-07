//! Water: the sea surface the renderer draws from the shared wave function.

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::waves::WaveSet;
use serde::{Deserialize, Serialize};

/// The sea for one frame (in [`crate::RenderSnapshot::water`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Water {
    /// World position the water grid centers on (usually the camera). The
    /// renderer snaps it to the grid's cell size so the grid doesn't swim.
    pub center: DVec3,
    /// The same waves the simulation uses (one parameter source).
    pub waves: WaveSet,
    /// Wave time in seconds (sim time, interpolated).
    pub time: f64,
    /// Material ramp for the water surface.
    pub ramp: u8,
    /// Where the sea is not drawn: the inside of a hull, so the waves don't
    /// show through a ship's decks.
    pub dry: Option<DryBox>,
}

/// A box (world pose and half size) inside which the water surface is
/// skipped, for example a hull following its ship.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DryBox {
    pub center: DVec3,
    pub rotation: Quat,
    pub half_extents: Vec3,
}

/// How the water grid is built: a graphics-quality setting (the coarse grid
/// is one of the low-end fallbacks, D-042). In `config/app.ron`
/// (`render.water`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WaterGrid {
    /// Fine cells on each side of the center.
    pub inner_half_cells: u32,
    /// Size of a fine cell in meters.
    pub cell_size: f32,
    /// Growing cells beyond the fine area, out toward the horizon.
    pub outer_steps: u32,
    /// Each outer cell is this much larger than the previous one.
    pub growth: f32,
    /// Wave height fades out between these distances from the camera, so
    /// distant coarse cells don't shimmer.
    pub fade_start: f32,
    pub fade_end: f32,
}

impl Default for WaterGrid {
    fn default() -> Self {
        Self {
            inner_half_cells: 48,
            cell_size: 2.0,
            outer_steps: 40,
            growth: 1.12,
            fade_start: 150.0,
            fade_end: 600.0,
        }
    }
}
