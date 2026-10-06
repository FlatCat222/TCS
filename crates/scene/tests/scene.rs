use std::f32::consts::FRAC_PI_2;

use engine_core::math::{DVec3, Quat, Vec3};
use engine_ecs::{Entity, World};
use engine_scene::{
    Children, GlobalTransform, HierarchyError, LinearIndex, Parent, PreviousGlobalTransform,
    SpatialIndex, Transform, TransformPropagation, despawn_recursive, insert_transform,
    record_previous_transforms, remove_parent, set_parent,
};

fn spatial(world: &mut World, transform: Transform) -> Entity {
    let e = world.spawn();
    insert_transform(world, e, transform);
    e
}

fn global(world: &World, e: Entity) -> GlobalTransform {
    *world.get::<GlobalTransform>(e).unwrap()
}

fn assert_near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-5, "{a} != {b}");
}

// ---- Propagation ---------------------------------------------------------------

#[test]
fn player_on_rolled_ship_follows_the_deck() {
    // The TCS case: the player is a child of the ship, positioned in
    // ship-local space. Rolling the ship 90 degrees about its forward (Z) axis
    // must carry the player with it.
    let mut world = World::new();
    let ship = spatial(
        &mut world,
        Transform::from_translation(DVec3::new(100.0, 0.0, 0.0))
            .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
    );
    let player = spatial(
        &mut world,
        Transform::from_translation(DVec3::new(0.0, 2.0, 0.0)),
    );
    set_parent(&mut world, player, ship).unwrap();

    TransformPropagation::new().run(&world);

    // Ship-local "up 2 m" becomes world "-X 2 m" after a +90 degree roll.
    assert_near(
        global(&world, player).translation(),
        DVec3::new(98.0, 0.0, 0.0),
    );
    let up = global(&world, player).rotation() * Vec3::Y;
    assert!(up.distance(Vec3::NEG_X) < 1e-5, "player up axis = {up}");
}

#[test]
fn three_levels_compose_translation_rotation_and_scale() {
    let mut world = World::new();
    let a = spatial(
        &mut world,
        Transform::from_translation(DVec3::new(1.0, 0.0, 0.0)).with_scale(Vec3::splat(2.0)),
    );
    let b = spatial(
        &mut world,
        Transform::from_translation(DVec3::new(0.0, 1.0, 0.0))
            .with_rotation(Quat::from_rotation_y(FRAC_PI_2)),
    );
    let c = spatial(
        &mut world,
        Transform::from_translation(DVec3::new(0.0, 0.0, 1.0)),
    );
    set_parent(&mut world, b, a).unwrap();
    set_parent(&mut world, c, b).unwrap();

    TransformPropagation::new().run(&world);

    // b = a.pos + a.scale * (0,1,0) = (1,2,0)
    assert_near(global(&world, b).translation(), DVec3::new(1.0, 2.0, 0.0));
    // c = b.pos + b.rot * (a.scale * (0,0,1)): +90 deg about Y maps +Z to +X.
    assert_near(global(&world, c).translation(), DVec3::new(3.0, 2.0, 0.0));
    assert_eq!(global(&world, c).scale(), Vec3::splat(2.0));
}

#[test]
fn propagation_follows_moves_after_reparenting() {
    let mut world = World::new();
    let ship = spatial(
        &mut world,
        Transform::from_translation(DVec3::new(10.0, 0.0, 0.0)),
    );
    let crate_ = spatial(
        &mut world,
        Transform::from_translation(DVec3::new(1.0, 0.0, 0.0)),
    );
    let mut propagation = TransformPropagation::new();

    set_parent(&mut world, crate_, ship).unwrap();
    propagation.run(&world);
    assert_near(
        global(&world, crate_).translation(),
        DVec3::new(11.0, 0.0, 0.0),
    );

    world.get_mut::<Transform>(ship).unwrap().translation.x = 20.0;
    propagation.run(&world);
    assert_near(
        global(&world, crate_).translation(),
        DVec3::new(21.0, 0.0, 0.0),
    );

    remove_parent(&mut world, crate_);
    propagation.run(&world);
    assert_near(
        global(&world, crate_).translation(),
        DVec3::new(1.0, 0.0, 0.0),
    );
}

#[test]
fn previous_transform_lets_rendering_blend_between_ticks() {
    let mut world = World::new();
    let ship = spatial(&mut world, Transform::IDENTITY);
    world.insert(ship, PreviousGlobalTransform::default());
    let mut propagation = TransformPropagation::new();
    propagation.run(&world);

    // One tick: remember where it was, then move and rotate it.
    record_previous_transforms(&world);
    *world.get_mut::<Transform>(ship).unwrap() =
        Transform::from_translation(DVec3::new(10.0, 0.0, 0.0))
            .with_rotation(Quat::from_rotation_z(FRAC_PI_2));
    propagation.run(&world);

    let previous = world.get::<PreviousGlobalTransform>(ship).unwrap().0;
    let current = global(&world, ship);
    assert_eq!(previous.translation(), DVec3::ZERO);

    let start = current.interpolate_from(&previous, 0.0);
    let half = current.interpolate_from(&previous, 0.5);
    let end = current.interpolate_from(&previous, 1.0);
    assert_near(start.translation(), DVec3::ZERO);
    assert_near(half.translation(), DVec3::new(5.0, 0.0, 0.0));
    assert_near(end.translation(), DVec3::new(10.0, 0.0, 0.0));
    let half_angle = half.rotation().angle_between(Quat::IDENTITY);
    assert!((half_angle - FRAC_PI_2 / 2.0).abs() < 1e-5, "{half_angle}");
}

#[test]
fn far_from_origin_keeps_millimetre_precision() {
    // D-004: a ship 10,000 km from the origin. Plain f32 world positions
    // would be ~1 m apart at this distance; f64 plus camera-relative matrices
    // keep a 1 mm child offset visible.
    let mut world = World::new();
    let far = DVec3::new(1.0e7, 0.0, 0.0);
    let ship = spatial(&mut world, Transform::from_translation(far));
    let bolt = spatial(
        &mut world,
        Transform::from_translation(DVec3::new(0.001, 0.0, 0.0)),
    );
    set_parent(&mut world, bolt, ship).unwrap();
    TransformPropagation::new().run(&world);

    let camera = far;
    let m = global(&world, bolt).relative_matrix(camera);
    let x = m.w_axis.x;
    assert!((x - 0.001).abs() < 1e-6, "camera-relative x = {x}");
}

// ---- Hierarchy -----------------------------------------------------------------

#[test]
fn set_parent_links_both_sides_and_reparent_moves_child() {
    let mut world = World::new();
    let a = world.spawn();
    let b = world.spawn();
    let child = world.spawn();

    set_parent(&mut world, child, a).unwrap();
    assert_eq!(*world.get::<Parent>(child).unwrap(), Parent(a));
    assert!(world.get::<Children>(a).unwrap().contains(child));

    set_parent(&mut world, child, b).unwrap();
    assert_eq!(*world.get::<Parent>(child).unwrap(), Parent(b));
    assert!(world.get::<Children>(b).unwrap().contains(child));
    assert!(!world.has::<Children>(a), "empty Children is removed");
}

#[test]
fn cycles_and_dead_entities_are_rejected() {
    let mut world = World::new();
    let a = world.spawn();
    let b = world.spawn();
    let c = world.spawn();
    set_parent(&mut world, b, a).unwrap();
    set_parent(&mut world, c, b).unwrap();

    assert_eq!(
        set_parent(&mut world, a, c),
        Err(HierarchyError::Cycle {
            child: a,
            parent: c
        })
    );
    assert_eq!(
        set_parent(&mut world, a, a),
        Err(HierarchyError::Cycle {
            child: a,
            parent: a
        })
    );
    world.despawn(c);
    assert_eq!(
        set_parent(&mut world, c, a),
        Err(HierarchyError::DeadEntity(c))
    );
    // The failed calls left the hierarchy unchanged.
    assert!(!world.has::<Parent>(a));
}

#[test]
fn despawn_recursive_removes_subtree_only() {
    let mut world = World::new();
    let root = world.spawn();
    let mid = world.spawn();
    let leaf = world.spawn();
    let sibling = world.spawn();
    set_parent(&mut world, mid, root).unwrap();
    set_parent(&mut world, leaf, mid).unwrap();
    set_parent(&mut world, sibling, root).unwrap();

    despawn_recursive(&mut world, mid);

    assert!(!world.is_alive(mid) && !world.is_alive(leaf));
    assert!(world.is_alive(root) && world.is_alive(sibling));
    let children: Vec<Entity> = world
        .get::<Children>(root)
        .unwrap()
        .iter()
        .copied()
        .collect();
    assert_eq!(children, vec![sibling]);
}

// ---- Spatial -------------------------------------------------------------------

#[test]
fn linear_index_finds_entities_in_sphere() {
    let mut world = World::new();
    let near = spatial(
        &mut world,
        Transform::from_translation(DVec3::new(1.0, 0.0, 0.0)),
    );
    let edge = spatial(
        &mut world,
        Transform::from_translation(DVec3::new(0.0, 3.0, 0.0)),
    );
    let far = spatial(
        &mut world,
        Transform::from_translation(DVec3::new(50.0, 0.0, 0.0)),
    );
    TransformPropagation::new().run(&world);

    let mut index = LinearIndex::new();
    index.update(&world);
    let mut found = Vec::new();
    index.query_sphere(DVec3::ZERO, 3.0, &mut found);
    found.sort();
    assert_eq!(found, {
        let mut v = vec![near, edge];
        v.sort();
        v
    });
    assert!(!found.contains(&far));
}
