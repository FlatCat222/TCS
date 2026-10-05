//! Parent/child links. Always changed through these functions so `Parent` and
//! `Children` stay consistent.

use bevy_reflect::Reflect;
use engine_ecs::{Entity, World};

/// The entity this one is attached to. Its `Transform` is relative to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Reflect)]
pub struct Parent(pub Entity);

impl Default for Parent {
    fn default() -> Self {
        Self(Entity::from_raw(u32::MAX, 0))
    }
}

/// Entities attached to this one, in attachment order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Reflect)]
pub struct Children(Vec<Entity>);

impl Children {
    pub fn iter(&self) -> std::slice::Iter<'_, Entity> {
        self.0.iter()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, entity: Entity) -> bool {
        self.0.contains(&entity)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HierarchyError {
    #[error("entity {0:?} is not alive")]
    DeadEntity(Entity),
    #[error("cannot parent {child:?} to {parent:?}: that would create a cycle")]
    Cycle { child: Entity, parent: Entity },
}

/// Attaches `child` to `parent`, detaching it from any previous parent.
pub fn set_parent(world: &mut World, child: Entity, parent: Entity) -> Result<(), HierarchyError> {
    for e in [child, parent] {
        if !world.is_alive(e) {
            return Err(HierarchyError::DeadEntity(e));
        }
    }
    if is_ancestor_or_self(world, child, parent) {
        return Err(HierarchyError::Cycle { child, parent });
    }
    remove_parent(world, child);
    world.insert(child, Parent(parent));
    match world.get_mut::<Children>(parent) {
        Some(children) => children.0.push(child),
        None => {
            world.insert(parent, Children(vec![child]));
        }
    }
    Ok(())
}

/// Detaches `child` from its parent, making it a root. Its `Transform` is now
/// interpreted relative to the world (it is not adjusted).
pub fn remove_parent(world: &mut World, child: Entity) {
    let Some(Parent(parent)) = world.remove::<Parent>(child) else {
        return;
    };
    if let Some(children) = world.get_mut::<Children>(parent) {
        children.0.retain(|&c| c != child);
        if children.0.is_empty() {
            world.remove::<Children>(parent);
        }
    }
}

/// Despawns `entity` and everything attached below it.
pub fn despawn_recursive(world: &mut World, entity: Entity) {
    remove_parent(world, entity);
    let mut stack = vec![entity];
    while let Some(e) = stack.pop() {
        if let Some(children) = world.remove::<Children>(e) {
            stack.extend(children.0);
        }
        world.despawn(e);
    }
}

/// Whether `ancestor` is `entity` or above it in the hierarchy.
fn is_ancestor_or_self(world: &World, ancestor: Entity, entity: Entity) -> bool {
    let mut current = Some(entity);
    while let Some(e) = current {
        if e == ancestor {
            return true;
        }
        current = world.get::<Parent>(e).map(|p| p.0);
    }
    false
}
