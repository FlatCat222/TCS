//! The engine's own entity component system.
//!
//! - **Entities** are generational ids ([`Entity`]); stale ids are detected.
//! - **Components** are any type that derives `Reflect` (D-028), so every
//!   component is visible to the inspector and, later, to scene files.
//! - **Storage** is one sparse set per component type (D-028): packed arrays
//!   for fast iteration, cheap add and remove.
//! - **Queries** are tuples: `world.query::<(&mut Transform, &Velocity)>()`,
//!   with `With<T>` / `Without<T>` filters via [`World::query_filtered`].
//!   Conflicting borrows (two `&mut` of the same type) panic with a clear
//!   message instead of causing undefined behavior.
//! - **Resources** are global singletons stored by type.
//! - There is no scheduler: systems are plain functions the game calls in a
//!   fixed order.
//!
//! The public API is deliberately small so storage can change later without
//! touching game code. No GPU, windowing, or platform dependencies.
//!
//! ```
//! use bevy_reflect::Reflect;
//! use engine_ecs::World;
//!
//! #[derive(Reflect, Default)]
//! struct Position(f32);
//! #[derive(Reflect, Default)]
//! struct Velocity(f32);
//!
//! let mut world = World::new();
//! let e = world.spawn();
//! world.insert(e, Position(0.0));
//! world.insert(e, Velocity(2.0));
//!
//! for (_entity, (pos, vel)) in world.query::<(&mut Position, &Velocity)>().iter() {
//!     pos.0 += vel.0;
//! }
//! assert_eq!(world.get::<Position>(e).unwrap().0, 2.0);
//! ```

mod entity;
mod query;
mod snapshot;
mod storage;
mod world;

use bevy_reflect::{FromReflect, GetTypeRegistration, Reflect, Typed};

pub use entity::Entity;
pub use query::{Query, QueryData, QueryFilter, QueryIter, With, Without};
pub use snapshot::{ComponentSnapshot, ReflectEcsComponent, SnapshotError, WorldSnapshot};
pub use world::World;

/// A component: any `Reflect` type (derive `Reflect` to make one).
///
/// Requiring reflection means every component can be listed and edited in
/// the inspector and saved in scene files (DECISIONS.md D-028).
pub trait Component: Reflect + FromReflect + Typed + GetTypeRegistration {}

impl<T: Reflect + FromReflect + Typed + GetTypeRegistration> Component for T {}
