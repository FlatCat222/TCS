//! Typed generational handles.
//!
//! A [`Handle<T>`] is a small `Copy` id (index plus generation) that refers to a
//! `T` stored somewhere else (an asset store, a GPU resource table, an entity
//! list). The type parameter stops a mesh handle from being used where a
//! texture handle is expected. The generation makes stale handles detectable
//! after a slot is freed and reused.
//!
//! Handles reflect as opaque values, so a component can hold one and still
//! show in the inspector (as its `Debug` text). `T` must implement
//! `TypePath`; asset types derive it.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use bevy_reflect::Reflect;

/// A typed, generational reference to a `T`.
#[derive(Reflect)]
#[reflect(opaque, Clone, Debug, PartialEq, Hash)]
pub struct Handle<T> {
    index: u32,
    generation: u32,
    // `fn() -> T` keeps the handle `Send + Sync` and covariant regardless of `T`.
    _marker: PhantomData<fn() -> T>,
}

impl<T> Handle<T> {
    /// Builds a handle from raw parts. Prefer getting handles from a
    /// [`HandleAllocator`]; this exists for serialization and tests.
    pub const fn from_raw(index: u32, generation: u32) -> Self {
        Self {
            index,
            generation,
            _marker: PhantomData,
        }
    }

    /// Slot index, for indexing dense storage.
    pub const fn index(self) -> u32 {
        self.index
    }

    /// Generation of the slot when this handle was issued.
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

// Manual impls: derives would wrongly require `T: Clone`, `T: Eq`, and so on.
impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Handle<T> {}
impl<T> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && self.generation == other.generation
    }
}
impl<T> Eq for Handle<T> {}
impl<T> Hash for Handle<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.index.hash(state);
        self.generation.hash(state);
    }
}
impl<T> fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let full = std::any::type_name::<T>();
        let short = full.rsplit("::").next().unwrap_or(full);
        write!(f, "Handle<{short}>({}v{})", self.index, self.generation)
    }
}

/// Issues and recycles [`Handle`]s. Tracks which handles are still alive.
///
/// Storage of the `T` values themselves is up to the owner; this only manages
/// ids. Freed slots are reused with a bumped generation.
pub struct HandleAllocator<T> {
    generations: Vec<u32>,
    alive: Vec<bool>,
    free: Vec<u32>,
    _marker: PhantomData<fn() -> T>,
}

/// Everything a [`HandleAllocator`] knows, as plain data, for saving and
/// restoring (sim snapshots). Restoring it reproduces the same future
/// handles.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AllocatorState {
    pub generations: Vec<u32>,
    pub alive: Vec<bool>,
    pub free: Vec<u32>,
}

impl<T> HandleAllocator<T> {
    /// A copy of the allocator's state.
    pub fn state(&self) -> AllocatorState {
        AllocatorState {
            generations: self.generations.clone(),
            alive: self.alive.clone(),
            free: self.free.clone(),
        }
    }

    /// Rebuilds an allocator from [`HandleAllocator::state`]. `None` if the
    /// state is inconsistent (mismatched lengths, or a free slot that is
    /// alive or out of range).
    pub fn from_state(state: AllocatorState) -> Option<Self> {
        let ok = state.generations.len() == state.alive.len()
            && state
                .free
                .iter()
                .all(|&i| state.alive.get(i as usize).is_some_and(|alive| !alive))
            && state.alive.iter().filter(|a| !**a).count() == state.free.len();
        ok.then_some(Self {
            generations: state.generations,
            alive: state.alive,
            free: state.free,
            _marker: PhantomData,
        })
    }
}

impl<T> Default for HandleAllocator<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> HandleAllocator<T> {
    pub const fn new() -> Self {
        Self {
            generations: Vec::new(),
            alive: Vec::new(),
            free: Vec::new(),
            _marker: PhantomData,
        }
    }

    /// Issues a new handle, reusing a freed slot if one is available.
    pub fn allocate(&mut self) -> Handle<T> {
        if let Some(index) = self.free.pop() {
            let i = index as usize;
            self.alive[i] = true;
            Handle::from_raw(index, self.generations[i])
        } else {
            let index = u32::try_from(self.generations.len()).expect("handle index overflow");
            self.generations.push(0);
            self.alive.push(true);
            Handle::from_raw(index, 0)
        }
    }

    /// Frees a handle. Returns `false` if it was already stale.
    pub fn free(&mut self, handle: Handle<T>) -> bool {
        if !self.is_alive(handle) {
            return false;
        }
        let i = handle.index as usize;
        self.alive[i] = false;
        self.generations[i] = self.generations[i].wrapping_add(1);
        self.free.push(handle.index);
        true
    }

    /// Whether `handle` refers to a currently allocated slot.
    pub fn is_alive(&self, handle: Handle<T>) -> bool {
        let i = handle.index as usize;
        i < self.generations.len() && self.alive[i] && self.generations[i] == handle.generation
    }

    /// Number of live handles.
    pub fn len(&self) -> usize {
        self.generations.len() - self.free.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// All live handles, in slot order.
    pub fn iter(&self) -> impl Iterator<Item = Handle<T>> + '_ {
        self.alive
            .iter()
            .zip(&self.generations)
            .enumerate()
            .filter(|(_, (alive, _))| **alive)
            .map(|(i, (_, &generation))| Handle::from_raw(i as u32, generation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Mesh;
    struct Texture;

    #[test]
    fn allocate_issues_distinct_live_handles() {
        let mut alloc = HandleAllocator::<Mesh>::new();
        let a = alloc.allocate();
        let b = alloc.allocate();
        assert_ne!(a, b);
        assert!(alloc.is_alive(a) && alloc.is_alive(b));
        assert_eq!(alloc.len(), 2);
    }

    #[test]
    fn freed_slot_is_reused_with_new_generation() {
        let mut alloc = HandleAllocator::<Mesh>::new();
        let a = alloc.allocate();
        assert!(alloc.free(a));
        let b = alloc.allocate();
        assert_eq!(a.index(), b.index());
        assert_ne!(a.generation(), b.generation());
        assert!(!alloc.is_alive(a), "stale handle must not be alive");
        assert!(alloc.is_alive(b));
    }

    #[test]
    fn double_free_is_rejected() {
        let mut alloc = HandleAllocator::<Mesh>::new();
        let a = alloc.allocate();
        assert!(alloc.free(a));
        assert!(!alloc.free(a));
        assert!(alloc.is_empty());
    }

    #[test]
    fn iter_yields_only_live_handles() {
        let mut alloc = HandleAllocator::<Mesh>::new();
        let a = alloc.allocate();
        let b = alloc.allocate();
        let c = alloc.allocate();
        alloc.free(b);
        assert_eq!(alloc.iter().collect::<Vec<_>>(), vec![a, c]);
    }

    #[test]
    fn handle_reflects_as_opaque_value() {
        use bevy_reflect::{FromReflect, ReflectRef, TypePath};

        #[derive(TypePath)]
        struct Asset;

        let h = Handle::<Asset>::from_raw(3, 7);
        let r: &dyn bevy_reflect::PartialReflect = &h;
        assert!(matches!(r.reflect_ref(), ReflectRef::Opaque(_)));
        assert_eq!(Handle::<Asset>::from_reflect(r), Some(h));
        assert_eq!(format!("{r:?}"), "Handle<Asset>(3v7)");
    }

    #[test]
    fn state_round_trip_issues_the_same_future_handles() {
        let mut alloc = HandleAllocator::<Mesh>::new();
        let a = alloc.allocate();
        let _b = alloc.allocate();
        alloc.free(a);
        let mut copy = HandleAllocator::<Mesh>::from_state(alloc.state()).unwrap();
        assert_eq!(copy.allocate(), alloc.allocate());
        assert_eq!(copy.allocate(), alloc.allocate());

        let broken = AllocatorState {
            generations: vec![0],
            alive: vec![true],
            free: vec![0],
        };
        assert!(HandleAllocator::<Mesh>::from_state(broken).is_none());
    }

    #[test]
    fn foreign_handle_is_not_alive() {
        let alloc = HandleAllocator::<Mesh>::new();
        assert!(!alloc.is_alive(Handle::from_raw(5, 0)));
    }

    #[test]
    fn handles_are_copy_and_debug_shows_type() {
        let h = Handle::<Texture>::from_raw(3, 1);
        let copy = h;
        assert_eq!(h, copy);
        assert_eq!(format!("{h:?}"), "Handle<Texture>(3v1)");
    }
}
