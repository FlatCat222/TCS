//! Entity ids.

use std::fmt;

use bevy_reflect::Reflect;
use engine_core::Handle;

/// Identifies one entity. A small `Copy` value; holding one does not keep the
/// entity alive. After despawn, the id is stale and every lookup with it fails,
/// even if the slot is reused.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Reflect)]
pub struct Entity {
    index: u32,
    generation: u32,
}

impl Entity {
    /// Slot index, for indexing dense per-entity storage.
    pub const fn index(self) -> u32 {
        self.index
    }

    pub const fn generation(self) -> u32 {
        self.generation
    }

    /// Builds an id from raw parts. For serialization and tests; normal code
    /// gets ids from [`crate::World::spawn`].
    pub const fn from_raw(index: u32, generation: u32) -> Self {
        Self { index, generation }
    }

    pub(crate) fn from_handle(handle: Handle<EntityTag>) -> Self {
        Self::from_raw(handle.index(), handle.generation())
    }

    pub(crate) fn to_handle(self) -> Handle<EntityTag> {
        Handle::from_raw(self.index, self.generation)
    }
}

impl fmt::Debug for Entity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Entity({}v{})", self.index, self.generation)
    }
}

/// Type tag so entity handles can't be confused with other handles.
pub(crate) struct EntityTag;
