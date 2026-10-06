//! Profiling hooks.
//!
//! Zones are ordinary `tracing` spans, so the same instrumentation shows up in
//! logs and, with the `tracy` feature, as zones in the Tracy profiler. Without
//! the feature, a disabled span costs roughly one atomic load.
//!
//! ```
//! fn update() {
//!     engine_core::profile_scope!("update");
//!     // ... work measured as one zone ...
//! }
//! ```

/// Whether this build streams zones to Tracy.
pub const TRACY_ENABLED: bool = cfg!(feature = "tracy");

/// Opens a profiling zone that lasts until the end of the enclosing scope.
#[macro_export]
macro_rules! profile_scope {
    ($name:expr) => {
        let _profile_scope_guard = $crate::__tracing::trace_span!($name).entered();
    };
}

/// Marks the end of a rendered frame, so Tracy can group zones by frame.
/// No-op without the `tracy` feature.
#[inline]
pub fn frame_mark() {
    #[cfg(feature = "tracy")]
    if let Some(client) = tracing_tracy::client::Client::running() {
        client.frame_mark();
    }
}
