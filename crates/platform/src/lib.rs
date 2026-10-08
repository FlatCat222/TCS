//! Platform layer: window, input mapping (keyboard, mouse, gamepad),
//! filesystem locations, and the event loop.
//!
//! This is the only engine crate that talks to `winit` and `gilrs` directly.
//! Higher layers receive [`InputEvent`]s and read [`InputState`]. Key and
//! gamepad button enums are re-exported from those libraries rather than
//! duplicated (DECISIONS.md D-019).

pub mod input;
pub mod labels;
pub mod memory;
pub mod paths;
mod runner;

pub use input::{
    GamepadAxis, GamepadButton, GamepadId, InputEvent, InputState, KeyCode, MouseButton,
};
pub use runner::{Platform, PlatformApp, PlatformError, WindowConfig, WindowTarget, run};

/// winit itself, for developer tools that need raw window events
/// (`raw-events` feature). Game and engine code use [`InputEvent`] instead.
#[cfg(feature = "raw-events")]
pub use winit;
