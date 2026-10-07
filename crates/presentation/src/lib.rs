//! Presentation: gets a finished low-res frame into the window.
//!
//! Every retro renderer produces a **palette-indexed** frame (one `u8`
//! palette index per pixel) at the internal resolution: on the GPU as an
//! `R8Uint` texture, or in CPU memory from the software renderer. This crate
//! turns it into window pixels: palette lookup, integer nearest-neighbor
//! upscale, centered letterbox (render-api `upscale` rules). It is shared by
//! all renderers so they all look identical on screen.
//!
//! It also owns GPU setup ([`Gpu`]), including the backend fallback chain
//! (D-042): Vulkan / DX12 / Metal first, then OpenGL. Without any usable GPU,
//! [`SoftPresenter`] shows frames through the CPU instead (D-072).

mod blit;
mod gpu;
mod present;
pub mod readback;
pub mod soft;
mod upload;

pub use blit::Blitter;
pub use gpu::{BackendPreference, Gpu, GpuError, GpuSettings};
pub use present::{Frame, Overlay, OverlayTarget, PresentError, Presenter};
pub use soft::{SoftPresentError, SoftPresenter};

/// The texture format of palette-indexed frames.
pub const INDEX_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Uint;
