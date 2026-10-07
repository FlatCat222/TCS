//! Per-component-type storage: a sparse set inside a `RefCell`.

use std::any::Any;
use std::cell::{Ref, RefCell};

use bevy_reflect::Reflect;

use crate::{Component, Entity};

const EMPTY: u32 = u32::MAX;

/// Components of one type, packed densely.
///
/// `sparse[entity.index]` holds the dense slot of that entity's component (or
/// `EMPTY`). `entities[slot]` and `data[slot]` hold the owner and the value.
/// Removal swaps the last element into the hole, so `data` stays packed.
#[doc(hidden)]
pub struct SparseSet<T> {
    sparse: Vec<u32>,
    pub(crate) entities: Vec<Entity>,
    pub(crate) data: Vec<T>,
}

impl<T> SparseSet<T> {
    pub(crate) fn new() -> Self {
        Self {
            sparse: Vec::new(),
            entities: Vec::new(),
            data: Vec::new(),
        }
    }

    /// Dense slot of `entity`'s component, if it has one. Checks the
    /// generation, so a stale entity never matches.
    pub(crate) fn slot(&self, entity: Entity) -> Option<usize> {
        let slot = *self.sparse.get(entity.index() as usize)?;
        if slot == EMPTY || self.entities[slot as usize] != entity {
            return None;
        }
        Some(slot as usize)
    }

    pub(crate) fn contains(&self, entity: Entity) -> bool {
        self.slot(entity).is_some()
    }

    pub(crate) fn get(&self, entity: Entity) -> Option<&T> {
        self.slot(entity).map(|slot| &self.data[slot])
    }

    pub(crate) fn get_mut(&mut self, entity: Entity) -> Option<&mut T> {
        self.slot(entity).map(|slot| &mut self.data[slot])
    }

    /// Inserts or replaces. Returns the previous value if there was one.
    pub(crate) fn insert(&mut self, entity: Entity, value: T) -> Option<T> {
        if let Some(slot) = self.slot(entity) {
            return Some(std::mem::replace(&mut self.data[slot], value));
        }
        let index = entity.index() as usize;
        if index >= self.sparse.len() {
            self.sparse.resize(index + 1, EMPTY);
        }
        let slot = u32::try_from(self.data.len()).expect("too many components of one type");
        self.sparse[index] = slot;
        self.entities.push(entity);
        self.data.push(value);
        None
    }

    pub(crate) fn remove(&mut self, entity: Entity) -> Option<T> {
        let slot = self.slot(entity)?;
        self.sparse[entity.index() as usize] = EMPTY;
        let last = self.data.len() - 1;
        if slot != last {
            let moved = self.entities[last];
            self.sparse[moved.index() as usize] = slot as u32;
        }
        self.entities.swap_remove(slot);
        Some(self.data.swap_remove(slot))
    }
}

/// Type-erased access to a column, for despawn, the inspector, and
/// snapshots.
pub(crate) trait AnyColumn: Send {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn type_path(&self) -> &'static str;
    fn remove_entity(&mut self, entity: Entity);
    fn reflect(&self, entity: Entity) -> Option<Ref<'_, dyn Reflect>>;
    fn reflect_mut(&mut self, entity: Entity) -> Option<&mut dyn Reflect>;
    /// Calls `f` for every component in the column, in storage order.
    fn for_each_reflect(&self, f: &mut dyn FnMut(Entity, &dyn Reflect));
    /// Removes every component.
    fn clear(&mut self);
}

/// One component type's storage. The `RefCell` lets queries borrow different
/// component types at once through `&World`, with conflicts caught at runtime.
pub(crate) struct Column<T>(pub(crate) RefCell<SparseSet<T>>);

impl<T: Component> AnyColumn for Column<T> {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn type_path(&self) -> &'static str {
        T::type_path()
    }

    fn remove_entity(&mut self, entity: Entity) {
        self.0.get_mut().remove(entity);
    }

    fn reflect(&self, entity: Entity) -> Option<Ref<'_, dyn Reflect>> {
        Ref::filter_map(self.0.borrow(), |set| {
            set.get(entity).map(|c| c as &dyn Reflect)
        })
        .ok()
    }

    fn for_each_reflect(&self, f: &mut dyn FnMut(Entity, &dyn Reflect)) {
        let set = self.0.borrow();
        for (entity, value) in set.entities.iter().zip(&set.data) {
            f(*entity, value);
        }
    }

    fn clear(&mut self) {
        *self.0.get_mut() = SparseSet::new();
    }

    fn reflect_mut(&mut self, entity: Entity) -> Option<&mut dyn Reflect> {
        self.0
            .get_mut()
            .get_mut(entity)
            .map(|c| c as &mut dyn Reflect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(index: u32) -> Entity {
        Entity::from_raw(index, 0)
    }

    #[test]
    fn insert_get_replace() {
        let mut set = SparseSet::new();
        assert_eq!(set.insert(e(5), "a"), None);
        assert_eq!(set.get(e(5)), Some(&"a"));
        assert_eq!(set.insert(e(5), "b"), Some("a"));
        assert_eq!(set.data.len(), 1);
    }

    #[test]
    fn remove_keeps_others_reachable() {
        let mut set = SparseSet::new();
        for i in 0..4 {
            set.insert(e(i), i * 10);
        }
        assert_eq!(set.remove(e(1)), Some(10));
        assert_eq!(set.remove(e(1)), None);
        assert_eq!(set.data.len(), 3);
        for i in [0, 2, 3] {
            assert_eq!(set.get(e(i)), Some(&(i * 10)), "entity {i}");
        }
        // Removing the last element (no swap needed).
        assert_eq!(set.remove(e(3)), Some(30));
        assert_eq!(set.get(e(2)), Some(&20));
    }

    #[test]
    fn stale_generation_does_not_match() {
        let mut set = SparseSet::new();
        set.insert(Entity::from_raw(2, 1), 'x');
        assert!(set.get(Entity::from_raw(2, 0)).is_none());
        assert!(set.get(Entity::from_raw(2, 2)).is_none());
        assert!(set.remove(Entity::from_raw(2, 0)).is_none());
        assert_eq!(set.data.len(), 1);
    }
}
