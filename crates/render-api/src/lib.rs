//! The render boundary (ENGINE_HANDOFF.md section 6). Plain data only: no GPU
//! types ever appear here.
//!
//! - [`look`]: the retro look as **data plus a specified algorithm**: palette,
//!   material ramps, banded lighting and fog, ordered dithering. The CPU
//!   functions here are the reference: GPU shaders must match them, and the
//!   software renderer (`engine-render-soft`) calls them directly.
//! - [`upscale`]: integer nearest-neighbor scaling and letterboxing rules.
//! - [`snapshot`]: [`RenderSnapshot`], what the game hands the renderer each
//!   frame.
//! - [`renderer`]: the [`Renderer`] trait every renderer implements.
//! - [`glow`]: a glow on the horizon tinting the sky and fog (D-102).
//! - [`font`] and [`ui`]: the built-in pixel font and the in-game UI layer
//!   in the snapshot, with the one CPU rasterizer both retro renderers use
//!   (D-077).

pub mod extract;
pub mod font;
pub mod glow;
pub mod look;
pub mod renderer;
pub mod sky;
pub mod snapshot;
pub mod ui;
pub mod upscale;
pub mod vhs;
pub mod water;

pub use extract::{
    DrawLight, Hidden, LightScale, MeshInstance, extract_meshes, extract_meshes_lit,
};
pub use glow::{Glow, GlowFrame};
pub use look::{Look, LookConfig, LookError, RampId};
pub use renderer::{RenderError, Renderer};
pub use sky::{Sky, Stars};
pub use snapshot::{
    Camera, ChannelLight, DirectionalLight, DrawItem, Fog, Lighting, RenderSnapshot,
};
pub use ui::{Anchor, UiItem, UiLayer};
pub use upscale::{MAX_INTERNAL_RESOLUTION, Viewport, clamp_internal_resolution, integer_viewport};
pub use vhs::Vhs;
pub use water::{DryBox, Water, WaterGrid};
