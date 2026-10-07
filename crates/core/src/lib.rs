//! Engine core: math re-exports, typed handles, time, config loading,
//! logging, profiling hooks, crash logging, and error conventions.
//!
//! This crate has no GPU, windowing, or platform dependencies. Everything that
//! needs an OS-specific location (log folders, config folders) takes a path
//! from the caller.
//!
//! # Error conventions
//! - Library crates define their own error enums with `thiserror`, one per
//!   module or concern (see [`config::ConfigError`]), and return
//!   `Result<T, ThatError>`.
//! - Binaries (games, tools) use `anyhow` at the top level to add context and
//!   report.
//! - Panics are for bugs, not for bad input or missing files. The crash hook
//!   ([`crash::install_panic_hook`]) writes a crash log for every panic.

pub mod config;
pub mod crash;
pub mod handle;
pub mod jobs;
pub mod log;
pub mod memory;
pub mod profiling;
pub mod time;
pub mod waves;

/// Math types. The engine standardizes on `glam`; import from here so the
/// version is chosen in one place.
pub mod math {
    pub use glam::*;
}

pub use handle::{AllocatorState, Handle, HandleAllocator};

// Used by `profile_scope!` so callers need no direct `tracing` dependency.
#[doc(hidden)]
pub use tracing as __tracing;
