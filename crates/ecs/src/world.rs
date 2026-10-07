//! The `World`: entities, component columns, and resources.

use std::any::{Any, TypeId, type_name};
use std::cell::{Ref, RefCell, RefMut};
use std::collections::HashMap;

use bevy_reflect::{Reflect, TypeRegistry};
use engine_core::HandleAllocator;

use crate::entity::EntityTag;
use crate::query::{Query, QueryData, QueryFilter};
use crate::storage::{AnyColumn, Column, SparseSet};
use crate::{Component, Entity};

/// All entities, their components, and global resources.
pub struct World {
    pub(crate) entities: HandleAllocator<EntityTag>,
    pub(crate) columns: HashMap<TypeId, Box<dyn AnyColumn>>,
    resources: HashMap<TypeId, RefCell<Box<dyn Any + Send>>>,
    pub(crate) registry: TypeRegistry,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    pub fn new() -> Self {
        let mut registry = TypeRegistry::default();
        registry.register::<Entity>();
        Self {
            entities: HandleAllocator::new(),
            columns: HashMap::new(),
            resources: HashMap::new(),
            registry,
        }
    }

    // ---- Entities ---------------------------------------------------------

    /// Creates an entity with no components.
    pub fn spawn(&mut self) -> Entity {
        Entity::from_handle(self.entities.allocate())
    }

    /// Removes an entity and all its components. Returns `false` if it was
    /// already gone. Does not touch children; see `engine-scene` for that.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        if !self.entities.free(entity.to_handle()) {
            return false;
        }
        for column in self.columns.values_mut() {
            column.remove_entity(entity);
        }
        true
    }

    pub fn is_alive(&self, entity: Entity) -> bool {
        self.entities.is_alive(entity.to_handle())
    }

    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }

    /// All live entities, in slot order.
    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.entities.iter().map(Entity::from_handle)
    }

    // ---- Components -------------------------------------------------------

    /// Adds `component` to `entity`, replacing (and returning) any existing
    /// component of the same type.
    ///
    /// # Panics
    /// If `entity` is not alive, or if that component type is currently
    /// borrowed by a live query.
    pub fn insert<T: Component>(&mut self, entity: Entity, component: T) -> Option<T> {
        assert!(
            self.is_alive(entity),
            "insert {} on dead entity {entity:?}",
            type_name::<T>()
        );
        self.column_mut::<T>().insert(entity, component)
    }

    /// Removes and returns `entity`'s `T`, if it has one.
    pub fn remove<T: Component>(&mut self, entity: Entity) -> Option<T> {
        let column = self.columns.get_mut(&TypeId::of::<T>())?;
        downcast_mut::<T>(column.as_mut()).get_mut().remove(entity)
    }

    pub fn has<T: Component>(&self, entity: Entity) -> bool {
        self.column::<T>()
            .is_some_and(|c| borrow(c).contains(entity))
    }

    /// Reads `entity`'s `T`. The returned guard must be dropped before `T`
    /// is borrowed mutably elsewhere.
    pub fn get<T: Component>(&self, entity: Entity) -> Option<Ref<'_, T>> {
        Ref::filter_map(borrow(self.column::<T>()?), |set| set.get(entity)).ok()
    }

    pub fn get_mut<T: Component>(&mut self, entity: Entity) -> Option<&mut T> {
        let column = self.columns.get_mut(&TypeId::of::<T>())?;
        downcast_mut::<T>(column.as_mut()).get_mut().get_mut(entity)
    }

    /// Iterates entities matching `D`, e.g. `world.query::<(&mut A, &B)>()`.
    ///
    /// # Panics
    /// If the query borrows a component type in a conflicting way (for
    /// example `&mut A` twice, or `&mut A` while another query holds `&A`).
    pub fn query<D: QueryData>(&self) -> Query<'_, D, ()> {
        Query::new(self)
    }

    /// Like [`World::query`], with filters, e.g.
    /// `world.query_filtered::<&A, (With<B>, Without<C>)>()`.
    pub fn query_filtered<D: QueryData, F: QueryFilter>(&self) -> Query<'_, D, F> {
        Query::new(self)
    }

    // ---- Reflection (inspector, scenes) ------------------------------------

    /// Every registered component and resource type. Component types are
    /// registered automatically on first insert.
    pub fn type_registry(&self) -> &TypeRegistry {
        &self.registry
    }

    /// `entity`'s components as reflected values, with their type paths.
    /// Order is unspecified; sort by type path for display.
    pub fn components(
        &self,
        entity: Entity,
    ) -> impl Iterator<Item = (&'static str, Ref<'_, dyn Reflect>)> {
        self.columns
            .values()
            .filter_map(move |c| c.reflect(entity).map(|r| (c.type_path(), r)))
    }

    /// Mutable reflected access to one of `entity`'s components, by type path.
    pub fn component_reflect_mut(
        &mut self,
        entity: Entity,
        type_path: &str,
    ) -> Option<&mut dyn Reflect> {
        self.columns
            .values_mut()
            .find(|c| c.type_path() == type_path)?
            .reflect_mut(entity)
    }

    // ---- Resources --------------------------------------------------------

    /// Stores a global value, replacing any existing one of the same type.
    pub fn insert_resource<R: Any + Send>(&mut self, resource: R) {
        self.resources
            .insert(TypeId::of::<R>(), RefCell::new(Box::new(resource)));
    }

    pub fn remove_resource<R: Any + Send>(&mut self) -> Option<R> {
        let cell = self.resources.remove(&TypeId::of::<R>())?;
        cell.into_inner().downcast::<R>().ok().map(|b| *b)
    }

    pub fn has_resource<R: Any + Send>(&self) -> bool {
        self.resources.contains_key(&TypeId::of::<R>())
    }

    /// # Panics
    /// If `R` is missing or currently borrowed mutably.
    pub fn resource<R: Any + Send>(&self) -> Ref<'_, R> {
        let cell = self.resource_cell::<R>();
        let guard = cell.try_borrow().unwrap_or_else(|_| {
            panic!("resource {} is already borrowed mutably", type_name::<R>())
        });
        Ref::map(guard, |b| {
            b.downcast_ref::<R>().expect("resource type mismatch")
        })
    }

    /// # Panics
    /// If `R` is missing or currently borrowed.
    pub fn resource_mut<R: Any + Send>(&self) -> RefMut<'_, R> {
        let cell = self.resource_cell::<R>();
        let guard = cell
            .try_borrow_mut()
            .unwrap_or_else(|_| panic!("resource {} is already borrowed", type_name::<R>()));
        RefMut::map(guard, |b| {
            b.downcast_mut::<R>().expect("resource type mismatch")
        })
    }

    fn resource_cell<R: Any + Send>(&self) -> &RefCell<Box<dyn Any + Send>> {
        self.resources
            .get(&TypeId::of::<R>())
            .unwrap_or_else(|| panic!("resource {} does not exist", type_name::<R>()))
    }

    // ---- Internals --------------------------------------------------------

    /// The column for `T`, if any `T` was ever inserted.
    pub(crate) fn column<T: Component>(&self) -> Option<&RefCell<SparseSet<T>>> {
        let column = self.columns.get(&TypeId::of::<T>())?;
        let column = column
            .as_any()
            .downcast_ref::<Column<T>>()
            .expect("column type mismatch");
        Some(&column.0)
    }

    pub(crate) fn column_mut<T: Component>(&mut self) -> &mut SparseSet<T> {
        let column = self.columns.entry(TypeId::of::<T>()).or_insert_with(|| {
            self.registry.register::<T>();
            self.registry
                .register_type_data::<T, crate::snapshot::ReflectEcsComponent>();
            Box::new(Column::<T>(RefCell::new(SparseSet::new())))
        });
        downcast_mut::<T>(column.as_mut()).get_mut()
    }
}

fn downcast_mut<T: Component>(column: &mut dyn AnyColumn) -> &mut RefCell<SparseSet<T>> {
    &mut column
        .as_any_mut()
        .downcast_mut::<Column<T>>()
        .expect("column type mismatch")
        .0
}

/// Shared borrow with a readable panic on conflict.
pub(crate) fn borrow<T: Component>(cell: &RefCell<SparseSet<T>>) -> Ref<'_, SparseSet<T>> {
    cell.try_borrow().unwrap_or_else(|_| {
        panic!(
            "component {} is already borrowed mutably (conflicting queries?)",
            type_name::<T>()
        )
    })
}

/// Exclusive borrow with a readable panic on conflict.
pub(crate) fn borrow_mut<T: Component>(cell: &RefCell<SparseSet<T>>) -> RefMut<'_, SparseSet<T>> {
    cell.try_borrow_mut().unwrap_or_else(|_| {
        panic!(
            "component {} is already borrowed (conflicting queries, or `&mut` twice in one query?)",
            type_name::<T>()
        )
    })
}
