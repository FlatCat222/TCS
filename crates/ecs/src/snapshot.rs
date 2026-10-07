//! Saving and restoring a whole [`World`] (handoff section 16: sim state
//! is serializable). Used for multiplayer state transfer later, save files,
//! replays, and tests.
//!
//! A snapshot holds the entity allocator's state (so entity ids, and the ids
//! handed out next, come back exactly) and every component, each written
//! through reflection as RON text. Components that hold entities (`Parent`,
//! `Children`) stay valid because ids are preserved. Resources are not
//! included: keep state that must be saved in components.
//!
//! Restoring needs every component type registered in the target world
//! (inserting a component registers its type; [`World::register_component`]
//! does it up front).

use bevy_reflect::serde::{TypedReflectDeserializer, TypedReflectSerializer};
use bevy_reflect::{FromType, PartialReflect};
use engine_core::{AllocatorState, HandleAllocator};
use serde::de::DeserializeSeed;
use serde::{Deserialize, Serialize};

use crate::{Component, Entity, World};

/// Type data registered for every component type: inserts a reflected value
/// as the concrete component. Lets a snapshot restore types by name.
#[derive(Clone)]
pub struct ReflectEcsComponent {
    insert: fn(&mut World, Entity, &dyn PartialReflect) -> bool,
}

impl<T: Component> FromType<T> for ReflectEcsComponent {
    fn from_type() -> Self {
        Self {
            insert: |world, entity, value| match T::from_reflect(value) {
                Some(component) => {
                    world.insert(entity, component);
                    true
                }
                None => false,
            },
        }
    }
}

/// A whole world as plain data.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub entities: AllocatorState,
    /// One entry per component type, sorted by type path.
    pub components: Vec<ComponentSnapshot>,
}

/// All values of one component type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentSnapshot {
    pub type_path: String,
    /// (entity index, entity generation, value as RON).
    pub values: Vec<(u32, u32, String)>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SnapshotError {
    #[error("component {type_path} could not be saved: {message}")]
    Save { type_path: String, message: String },
    #[error("component type {0} is not registered in this world")]
    UnknownType(String),
    #[error("component {type_path} could not be read: {message}")]
    Load { type_path: String, message: String },
    #[error("component {0} could not be rebuilt from its saved value")]
    Convert(String),
    #[error("the saved entities are inconsistent")]
    Entities,
}

impl World {
    /// Registers `T` so snapshots can restore it, even before any entity
    /// has one.
    pub fn register_component<T: Component>(&mut self) {
        self.column_mut::<T>();
    }

    /// Saves every entity and component.
    pub fn snapshot(&self) -> Result<WorldSnapshot, SnapshotError> {
        let mut components = Vec::new();
        for column in self.columns.values() {
            let type_path = column.type_path();
            let mut values = Vec::new();
            let mut failed = None;
            column.for_each_reflect(&mut |entity, value| {
                if failed.is_some() {
                    return;
                }
                let serializer =
                    TypedReflectSerializer::new(value.as_partial_reflect(), &self.registry);
                match ron::to_string(&serializer) {
                    Ok(text) => values.push((entity.index(), entity.generation(), text)),
                    Err(e) => failed = Some(e.to_string()),
                }
            });
            if let Some(message) = failed {
                return Err(SnapshotError::Save {
                    type_path: type_path.to_owned(),
                    message,
                });
            }
            if !values.is_empty() {
                components.push(ComponentSnapshot {
                    type_path: type_path.to_owned(),
                    values,
                });
            }
        }
        // Stable output: the same world always saves the same text.
        components.sort_by(|a, b| a.type_path.cmp(&b.type_path));
        Ok(WorldSnapshot {
            entities: self.entities.state(),
            components,
        })
    }

    /// Replaces everything in this world with `snapshot`. Everything is
    /// read and checked before the world changes; only a value that reads
    /// fine but can't become its component (a mismatched type) fails part
    /// way, leaving the world unusable until restored again.
    pub fn restore(&mut self, snapshot: &WorldSnapshot) -> Result<(), SnapshotError> {
        let entities = HandleAllocator::from_state(snapshot.entities.clone())
            .ok_or(SnapshotError::Entities)?;

        let mut decoded = Vec::new();
        for component in &snapshot.components {
            let path = &component.type_path;
            let registration = self
                .registry
                .get_with_type_path(path)
                .ok_or_else(|| SnapshotError::UnknownType(path.clone()))?;
            let insert = registration
                .data::<ReflectEcsComponent>()
                .ok_or_else(|| SnapshotError::UnknownType(path.clone()))?
                .insert;
            for (index, generation, text) in &component.values {
                let entity = Entity::from_raw(*index, *generation);
                if !entities.is_alive(entity.to_handle()) {
                    return Err(SnapshotError::Entities);
                }
                let load_error = |message: String| SnapshotError::Load {
                    type_path: path.clone(),
                    message,
                };
                let mut reader =
                    ron::Deserializer::from_str(text).map_err(|e| load_error(e.to_string()))?;
                let value = TypedReflectDeserializer::new(registration, &self.registry)
                    .deserialize(&mut reader)
                    .map_err(|e| load_error(e.to_string()))?;
                decoded.push((entity, insert, value, path));
            }
        }

        for column in self.columns.values_mut() {
            column.clear();
        }
        self.entities = entities;
        for (entity, insert, value, path) in decoded {
            if !insert(self, entity, value.as_ref()) {
                return Err(SnapshotError::Convert(path.clone()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_reflect::Reflect;

    #[derive(Reflect, Debug, Clone, PartialEq, Default)]
    struct Position {
        x: f32,
        y: f64,
    }

    #[derive(Reflect, Debug, Clone, PartialEq, Default)]
    struct Label {
        text: String,
        tags: Vec<u8>,
        best: Option<(u8, f32)>,
    }

    /// Points at another entity, like `Parent`.
    #[derive(Reflect, Debug, Clone, PartialEq)]
    struct Follows(Entity);

    fn world() -> (World, Entity, Entity) {
        let mut world = World::new();
        let a = world.spawn();
        let gone = world.spawn();
        let b = world.spawn();
        world.despawn(gone);
        world.insert(a, Position { x: 1.5, y: -2.25 });
        world.insert(
            a,
            Label {
                text: "ship".into(),
                tags: vec![1, 2],
                best: Some((3, 4.5)),
            },
        );
        world.insert(b, Position { x: 0.1, y: 1e9 });
        world.insert(b, Follows(a));
        (world, a, b)
    }

    fn registered() -> World {
        let mut world = World::new();
        world.register_component::<Position>();
        world.register_component::<Label>();
        world.register_component::<Follows>();
        world
    }

    #[test]
    fn a_snapshot_restores_components_and_entity_ids_exactly() {
        let (mut original, a, b) = world();
        let snapshot = original.snapshot().unwrap();
        // Through text and back, as a save file would.
        let text = ron::to_string(&snapshot).unwrap();
        let snapshot: WorldSnapshot = ron::from_str(&text).unwrap();

        let mut copy = registered();
        copy.restore(&snapshot).unwrap();
        assert_eq!(copy.entity_count(), 2);
        assert_eq!(
            *copy.get::<Position>(a).unwrap(),
            Position { x: 1.5, y: -2.25 }
        );
        assert_eq!(copy.get::<Label>(a).unwrap().best, Some((3, 4.5)));
        assert_eq!(copy.get::<Follows>(b).unwrap().0, a);
        assert_eq!(copy.get::<Position>(b).unwrap().y, 1e9);
        // Both hand out the same entity next.
        assert_eq!(copy.spawn(), original.spawn());
        // And saving again gives the same snapshot.
        assert_eq!(
            copy.snapshot().map(|s| s.components),
            original.snapshot().map(|s| s.components)
        );
    }

    #[test]
    fn restoring_replaces_what_was_there() {
        let (original, a, _) = world();
        let snapshot = original.snapshot().unwrap();
        let mut copy = registered();
        let extra = copy.spawn();
        copy.insert(extra, Position { x: 9.0, y: 9.0 });
        copy.restore(&snapshot).unwrap();
        assert_eq!(copy.query::<&Position>().iter().count(), 2);
        assert!(copy.get::<Position>(a).is_some());
    }

    #[test]
    fn unregistered_types_are_an_error_and_leave_the_world_alone() {
        let (original, _, _) = world();
        let snapshot = original.snapshot().unwrap();
        let mut copy = World::new();
        copy.register_component::<Position>();
        let keep = copy.spawn();
        copy.insert(keep, Position { x: 7.0, y: 7.0 });
        let err = copy.restore(&snapshot).unwrap_err();
        assert!(matches!(err, SnapshotError::UnknownType(_)), "{err}");
        assert_eq!(copy.get::<Position>(keep).unwrap().x, 7.0, "unchanged");
    }
}
