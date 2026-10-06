//! Presentation: gets a finished low-res frame into the window.
//!
//! Every renderer produces a **palette-indexed** frame (one `u8` palette
//! index per pixel, `R8Uint`) at the internal resolution. This crate turns it
//! into window pixels: palette lookup, integer nearest-neighbor upscale,
//! centered letterbox (render-api `upscale` rules). It is shared by all
//! renderers so they all look identical on screen.
//!
//! It also owns GPU setup ([`Gpu`]), including the backend fallback chain
//! (D-042): Vulkan / DX12 / Metal first, then OpenGL.

mod blit;
mod gpu;
mod present;
pub mod readback;

pub use blit::Blitter;
pub use gpu::{BackendPreference, Gpu, GpuError, GpuSettings};
pub use present::{Frame, Overlay, OverlayTarget, PresentError, Presenter};

/// The texture format of palette-indexed frames.
pub const INDEX_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Uint;
