//! Transform hierarchy and spatial structures.
//!
//! - [`Transform`]: an entity's position, rotation, and scale relative to its
//!   parent (or the world, for roots). Positions are `f64` (D-004).
//! - [`GlobalTransform`]: the resulting world-space transform, written by
//!   [`TransformPropagation`] once per sim tick.
//! - [`Parent`] / [`Children`]: the hierarchy. Change it only through
//!   [`set_parent`], [`remove_parent`], and [`despawn_recursive`], which keep
//!   both sides consistent.
//! - [`PreviousGlobalTransform`]: last tick's world transform, for drawing
//!   between ticks; updated by [`record_previous_transforms`].
//! - [`Name`]: a readable label for the inspector.
//! - [`SpatialIndex`]: the hook for spatial queries. [`LinearIndex`] scans
//!   everything; a grid or BVH can replace it without changing game code.
//!
//! Example: the TCS player is a child of the ship, so the player's
//! `Transform` is ship-local and walking on a rolling deck needs no special
//! math.

mod hierarchy;
mod name;
mod spatial;
mod transform;

pub use hierarchy::{
    Children, HierarchyError, Parent, despawn_recursive, remove_parent, set_parent,
};
pub use name::Name;
pub use spatial::{LinearIndex, SpatialIndex};
pub use transform::{
    GlobalTransform, PreviousGlobalTransform, Transform, TransformPropagation, insert_transform,
    record_previous_transforms,
};
