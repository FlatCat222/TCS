//! The `Renderer` trait: what every renderer (GPU now, software later)
//! provides.
//!
//! A renderer owns its GPU or CPU resources and nothing else. It never owns
//! or changes game state; it reads a [`RenderSnapshot`] and the CPU-side
//! assets, and produces a frame. Showing that frame in the window is the
//! presentation layer's job.
//!
//! **Render paths** are the looks a renderer can produce ("retro",
//! "forward"). Switching path or renderer at runtime must not lose game state;
//! GPU resources are rebuilt from the CPU-side assets (handoff section 6).
//!
//! This trait is a first version. It will be refined when `render-wgpu`
//! implements it (Phase 1, items 4 to 6).

use engine_assets::{Assets, Mesh};

use crate::look::Look;
use crate::snapshot::RenderSnapshot;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RenderError {
    #[error("unknown render path {0:?}")]
    UnknownPath(String),
    #[error("renderer failure: {0}")]
    Backend(String),
}

pub trait Renderer {
    /// Short name for logs and the inspector, e.g. `"wgpu"`.
    fn name(&self) -> &'static str;

    /// The render paths this renderer offers.
    fn paths(&self) -> &[&'static str];

    fn active_path(&self) -> &'static str;

    /// Switches the render path, live. Takes effect from the next frame.
    fn set_path(&mut self, path: &str) -> Result<(), RenderError>;

    /// Replaces the look (palette, ramps, dither). Used at startup and for
    /// hot reload.
    fn set_look(&mut self, look: &Look) -> Result<(), RenderError>;

    /// Sets the low-res internal resolution. Callers clamp it with
    /// `upscale::clamp_internal_resolution` first.
    fn set_internal_resolution(&mut self, width: u32, height: u32);

    /// Renders one frame. Draws whose mesh is missing or still loading are
    /// skipped.
    fn render(
        &mut self,
        snapshot: &RenderSnapshot,
        meshes: &Assets<Mesh>,
    ) -> Result<(), RenderError>;
}
