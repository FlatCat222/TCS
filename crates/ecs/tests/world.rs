//! ECS behavior tests. Also run under Miri in CI to check the query `unsafe`.

use std::collections::HashMap;

use bevy_reflect::{GetPath, Reflect};
use engine_ecs::{Entity, With, Without, World};

#[derive(Reflect, Default, Debug, PartialEq, Clone, Copy)]
struct Pos(f32);

#[derive(Reflect, Default, Debug, PartialEq, Clone, Copy)]
struct Vel(f32);

#[derive(Reflect, Default, Debug, PartialEq)]
struct Name(String);

#[derive(Reflect, Default, Debug, PartialEq)]
struct Frozen;

#[derive(Reflect, Debug, PartialEq)]
struct Link {
    target: Entity,
}

impl Default for Link {
    fn default() -> Self {
        Self {
            target: Entity::from_raw(u32::MAX, 0),
        }
    }
}

fn spawn_with(world: &mut World, pos: f32, vel: Option<f32>) -> Entity {
    let e = world.spawn();
    world.insert(e, Pos(pos));
    if let Some(v) = vel {
        world.insert(e, Vel(v));
    }
    e
}

// ---- Entities ----------------------------------------------------------------

#[test]
fn despawn_makes_entity_stale_and_drops_components() {
    let mut world = World::new();
    let a = spawn_with(&mut world, 1.0, Some(1.0));
    assert!(world.despawn(a));
    assert!(!world.is_alive(a));
    assert!(!world.despawn(a), "double despawn");
    assert!(world.get::<Pos>(a).is_none());

    // The slot is reused with a new generation; the old id must not see it.
    let b = spawn_with(&mut world, 2.0, None);
    assert_eq!(a.index(), b.index());
    assert!(world.get::<Pos>(a).is_none());
    assert_eq!(world.get::<Pos>(b).map(|p| *p), Some(Pos(2.0)));
    assert_eq!(world.query::<&Vel>().count(), 0, "old Vel must be gone");
}

#[test]
fn entities_lists_live_ones() {
    let mut world = World::new();
    let a = world.spawn();
    let b = world.spawn();
    let c = world.spawn();
    world.despawn(b);
    assert_eq!(world.entities().collect::<Vec<_>>(), vec![a, c]);
    assert_eq!(world.entity_count(), 2);
}

#[test]
#[should_panic(expected = "dead entity")]
fn insert_on_dead_entity_panics() {
    let mut world = World::new();
    let e = world.spawn();
    world.despawn(e);
    world.insert(e, Pos(0.0));
}

// ---- Components --------------------------------------------------------------

#[test]
fn insert_get_replace_remove() {
    let mut world = World::new();
    let e = world.spawn();
    assert_eq!(world.insert(e, Pos(1.0)), None);
    assert_eq!(world.insert(e, Pos(2.0)), Some(Pos(1.0)));
    assert!(world.has::<Pos>(e));
    assert!(!world.has::<Vel>(e));
    world.get_mut::<Pos>(e).unwrap().0 = 3.0;
    assert_eq!(*world.get::<Pos>(e).unwrap(), Pos(3.0));
    assert_eq!(world.remove::<Pos>(e), Some(Pos(3.0)));
    assert!(!world.has::<Pos>(e));
    assert!(world.is_alive(e), "removing a component keeps the entity");
}

#[test]
fn matches_hashmap_model_under_random_operations() {
    // Deterministic pseudo-random sequence of spawn/despawn/insert/remove,
    // checked against a plain HashMap after every step.
    let mut world = World::new();
    let mut model: HashMap<Entity, (Option<f32>, Option<f32>)> = HashMap::new();
    let mut live: Vec<Entity> = Vec::new();
    let mut seed: u64 = 0x5EED;
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };

    // Miri is ~100x slower; fewer steps still exercise every operation.
    let steps = if cfg!(miri) { 200 } else { 2000 };
    for step in 0..steps {
        let op = next(6);
        if live.is_empty() || op == 0 {
            let e = world.spawn();
            live.push(e);
            model.insert(e, (None, None));
            continue;
        }
        let i = next(live.len() as u64) as usize;
        let e = live[i];
        let value = step as f32;
        match op {
            1 => {
                world.despawn(e);
                model.remove(&e);
                live.swap_remove(i);
            }
            2 => {
                world.insert(e, Pos(value));
                model.get_mut(&e).unwrap().0 = Some(value);
            }
            3 => {
                world.insert(e, Vel(value));
                model.get_mut(&e).unwrap().1 = Some(value);
            }
            4 => {
                world.remove::<Pos>(e);
                model.get_mut(&e).unwrap().0 = None;
            }
            _ => {
                world.remove::<Vel>(e);
                model.get_mut(&e).unwrap().1 = None;
            }
        }

        for (&e, &(pos, vel)) in &model {
            assert_eq!(
                world.get::<Pos>(e).map(|p| p.0),
                pos,
                "step {step} {e:?} Pos"
            );
            assert_eq!(
                world.get::<Vel>(e).map(|v| v.0),
                vel,
                "step {step} {e:?} Vel"
            );
        }
        let both = model
            .values()
            .filter(|(p, v)| p.is_some() && v.is_some())
            .count();
        assert_eq!(world.query::<(&Pos, &Vel)>().count(), both, "step {step}");
    }
}

// ---- Queries -----------------------------------------------------------------

#[test]
fn tuple_query_mutates_matching_entities_only() {
    let mut world = World::new();
    let moving = spawn_with(&mut world, 0.0, Some(2.0));
    let still = spawn_with(&mut world, 5.0, None);

    for (_, (pos, vel)) in world.query::<(&mut Pos, &Vel)>().iter() {
        pos.0 += vel.0;
    }
    assert_eq!(world.get::<Pos>(moving).unwrap().0, 2.0);
    assert_eq!(world.get::<Pos>(still).unwrap().0, 5.0);
}

#[test]
fn single_component_queries() {
    let mut world = World::new();
    for i in 0..5 {
        spawn_with(&mut world, i as f32, None);
    }
    for (_, pos) in world.query::<&mut Pos>().iter() {
        pos.0 *= 10.0;
    }
    let mut values: Vec<f32> = world.query::<&Pos>().iter().map(|(_, p)| p.0).collect();
    values.sort_by(f32::total_cmp);
    assert_eq!(values, vec![0.0, 10.0, 20.0, 30.0, 40.0]);
}

#[test]
fn query_drives_from_smallest_column_and_still_matches_all() {
    let mut world = World::new();
    let mut expected = Vec::new();
    for i in 0..100 {
        let vel = (i % 10 == 0).then_some(1.0);
        let e = spawn_with(&mut world, i as f32, vel);
        if vel.is_some() {
            expected.push(e);
        }
    }
    let mut got: Vec<Entity> = world
        .query::<(&Pos, &Vel)>()
        .iter()
        .map(|(e, _)| e)
        .collect();
    got.sort();
    expected.sort();
    assert_eq!(got, expected);
}

#[test]
fn four_element_tuple_query() {
    let mut world = World::new();
    let e = spawn_with(&mut world, 1.0, Some(2.0));
    world.insert(e, Name("ship".into()));
    world.insert(e, Frozen);
    let mut q = world.query::<(&Pos, &mut Vel, &Name, &Frozen)>();
    let (pos, vel, name, _) = q.get(e).unwrap();
    vel.0 += pos.0;
    assert_eq!(name.0, "ship");
    drop(q);
    assert_eq!(world.get::<Vel>(e).unwrap().0, 3.0);
}

#[test]
fn with_and_without_filters() {
    let mut world = World::new();
    let a = spawn_with(&mut world, 1.0, Some(1.0));
    let b = spawn_with(&mut world, 2.0, None);
    let c = spawn_with(&mut world, 3.0, Some(1.0));
    world.insert(c, Frozen);

    let with: Vec<Entity> = world
        .query_filtered::<&Pos, (With<Vel>,)>()
        .iter()
        .map(|(e, _)| e)
        .collect();
    assert_eq!(with.len(), 2);
    assert!(with.contains(&a) && with.contains(&c));

    let without: Vec<Entity> = world
        .query_filtered::<&Pos, (With<Vel>, Without<Frozen>)>()
        .iter()
        .map(|(e, _)| e)
        .collect();
    assert_eq!(without, vec![a]);

    let unfiltered_by_missing: Vec<Entity> = world
        .query_filtered::<&Pos, Without<Link>>()
        .iter()
        .map(|(e, _)| e)
        .collect();
    assert_eq!(
        unfiltered_by_missing.len(),
        3,
        "Without<never-inserted> matches all"
    );
    assert!(unfiltered_by_missing.contains(&b));

    assert_eq!(
        world.query_filtered::<&Pos, With<Link>>().count(),
        0,
        "With<never-inserted> matches nothing"
    );
}

#[test]
fn query_on_missing_component_type_is_empty() {
    let mut world = World::new();
    spawn_with(&mut world, 1.0, None);
    assert_eq!(world.query::<&Name>().count(), 0);
    assert_eq!(world.query::<(&Pos, &mut Name)>().count(), 0);
}

#[test]
fn query_get_respects_filters() {
    let mut world = World::new();
    let a = spawn_with(&mut world, 1.0, None);
    world.insert(a, Frozen);
    let mut q = world.query_filtered::<&Pos, Without<Frozen>>();
    assert!(q.get(a).is_none());
}

#[test]
#[should_panic(expected = "already borrowed")]
fn same_component_mut_and_shared_in_one_query_panics() {
    let mut world = World::new();
    spawn_with(&mut world, 1.0, None);
    let _ = world.query::<(&mut Pos, &Pos)>();
}

#[test]
#[should_panic(expected = "already borrowed")]
fn overlapping_queries_conflict() {
    let mut world = World::new();
    spawn_with(&mut world, 1.0, None);
    let _writer = world.query::<&mut Pos>();
    let _reader = world.query::<&Pos>();
}

#[test]
fn two_readers_coexist() {
    let mut world = World::new();
    spawn_with(&mut world, 1.0, Some(1.0));
    let mut a = world.query::<&Pos>();
    let mut b = world.query::<(&Pos, &Vel)>();
    assert_eq!(a.count() + b.count(), 2);
}

#[test]
fn query_mut_on_one_type_while_reading_another() {
    // A common system shape: write positions while reading velocities in a
    // separate query.
    let mut world = World::new();
    let e = spawn_with(&mut world, 0.0, Some(4.0));
    let mut vels = world.query::<&Vel>();
    let mut positions = world.query::<&mut Pos>();
    let v = vels.get(e).unwrap().0;
    positions.get(e).unwrap().0 += v;
    drop((vels, positions));
    assert_eq!(world.get::<Pos>(e).unwrap().0, 4.0);
}

// ---- Resources ---------------------------------------------------------------

#[derive(Debug, PartialEq)]
struct SeaState(u32);

#[test]
fn resources_insert_read_write_remove() {
    let mut world = World::new();
    assert!(!world.has_resource::<SeaState>());
    world.insert_resource(SeaState(1));
    assert_eq!(world.resource::<SeaState>().0, 1);
    world.resource_mut::<SeaState>().0 = 2;
    assert_eq!(*world.resource::<SeaState>(), SeaState(2));

    // A resource and a query can be borrowed together.
    spawn_with(&mut world, 0.0, None);
    let storm = world.resource::<SeaState>().0 as f32;
    for (_, pos) in world.query::<&mut Pos>().iter() {
        pos.0 += storm;
    }

    assert_eq!(world.remove_resource::<SeaState>(), Some(SeaState(2)));
    assert!(!world.has_resource::<SeaState>());
}

#[test]
#[should_panic(expected = "does not exist")]
fn missing_resource_panics_with_name() {
    let world = World::new();
    let _ = world.resource::<SeaState>();
}

#[test]
#[should_panic(expected = "already borrowed")]
fn resource_double_mut_borrow_panics() {
    let mut world = World::new();
    world.insert_resource(SeaState(0));
    let _a = world.resource_mut::<SeaState>();
    let _b = world.resource_mut::<SeaState>();
}

// ---- Reflection --------------------------------------------------------------

#[test]
fn components_are_registered_and_reflectable() {
    let mut world = World::new();
    let target = world.spawn();
    let e = spawn_with(&mut world, 1.5, None);
    world.insert(e, Link { target });

    let registry = world.type_registry();
    assert!(registry.get(std::any::TypeId::of::<Pos>()).is_some());
    assert!(registry.get(std::any::TypeId::of::<Link>()).is_some());

    let mut names: Vec<&str> = world.components(e).map(|(name, _)| name).collect();
    names.sort();
    assert_eq!(names.len(), 2);
    assert!(names.iter().any(|n| n.ends_with("::Pos")));
    assert!(names.iter().any(|n| n.ends_with("::Link")));
}

#[test]
fn component_edit_through_reflection() {
    // What the inspector will do: find a component by type path, set a field.
    let mut world = World::new();
    let e = spawn_with(&mut world, 1.0, None);
    let path = world
        .components(e)
        .map(|(name, _)| name)
        .find(|n| n.ends_with("::Pos"))
        .unwrap();
    let reflected = world.component_reflect_mut(e, path).unwrap();
    *reflected
        .reflect_path_mut(".0")
        .unwrap()
        .try_downcast_mut::<f32>()
        .unwrap() = 9.0;
    assert_eq!(world.get::<Pos>(e).unwrap().0, 9.0);
}
