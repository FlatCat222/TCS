//! Assets: CPU-side data (meshes now; textures, sounds later) stored behind
//! typed handles, plus a versioned on-disk format.
//!
//! - [`Assets<T>`] stores one asset type. Handles are typed and generational,
//!   and [`Assets::remove`] unloads (stale handles then fail lookups).
//! - Loading is designed for async: [`Assets::reserve`] hands out a handle
//!   before the data exists ([`LoadState::Loading`]), and [`Assets::fill`]
//!   completes it later. Phase 1 fills immediately; a background loader can
//!   do the same from another thread without changing callers (D-031).
//! - [`mesh`]: the compact vertex format and procedural shapes.
//! - [`format`]: the versioned binary container (D-032).
//!
//! No GPU types: renderers upload from these CPU representations, so a GPU
//! renderer and a future software renderer read the same data.

pub mod format;
pub mod light;
pub mod mesh;
mod store;

pub use light::{LIGHT_CHANNELS, LightBake, LightGrid, VertexLight};
pub use mesh::{Aabb, Mesh, MeshBuilder, MeshError, MeshLod, Vertex};
pub use store::{Assets, LoadState};
