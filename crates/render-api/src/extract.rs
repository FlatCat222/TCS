//! Turning a game's ECS world into draw items: the common case of "draw this
//! mesh where this entity is". Games call [`extract_meshes`] from their
//! `extract`; anything special (cameras, water, sky) they add themselves.
//! Plain data in, plain data out: no GPU types (CLAUDE.md rule 5).

use bevy_reflect::Reflect;
use engine_assets::Mesh;
use engine_core::Handle;
use engine_core::math::DVec3;
use engine_ecs::{Entity, Without, World};
use engine_scene::{GlobalTransform, PreviousGlobalTransform};

use crate::snapshot::{DrawItem, RenderSnapshot};

/// Draws `mesh` at the entity's world transform.
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub struct MeshInstance {
    pub mesh: Handle<Mesh>,
}

/// Gives an entity's draw its own added light and fog ([`DrawItem::light`],
/// [`DrawItem::fog`]) instead of the ones [`extract_meshes`] gives the rest:
/// for example something glowing that the ship's lights don't touch.
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub struct DrawLight {
    pub light: f32,
    pub fog: f32,
    /// The light's color (a look tint).
    pub tint: u8,
}

impl DrawLight {
    /// No light of its own, the usual fog.
    pub const NONE: Self = Self {
        light: 0.0,
        fog: 1.0,
        tint: 0,
    };
}

/// Scales the light [`extract_meshes_lit`] gives an entity's draw from where
/// it is (not a [`DrawLight`] of its own): above 1 for something that
/// catches the light more than the rest, like water (D-112).
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub struct LightScale(pub f32);

/// Marks an entity whose mesh is not drawn right now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Reflect)]
pub struct Hidden;

/// Adds a draw item for every visible [`MeshInstance`]: at its world
/// transform `alpha` of the way from the previous tick (entities without a
/// `PreviousGlobalTransform` draw where they are), placed relative to `eye`
/// (D-004), with `base`'s light, fog, and tint, unless it has a
/// [`DrawLight`] of its own. Does not allocate beyond the snapshot's reused
/// list.
pub fn extract_meshes(
    world: &World,
    alpha: f32,
    eye: DVec3,
    base: DrawLight,
    snapshot: &mut RenderSnapshot,
) {
    extract_meshes_lit(world, alpha, eye, |_| base, snapshot);
}

/// Like [`extract_meshes`], but the light of each draw without a
/// [`DrawLight`] of its own comes from `light_at` its (interpolated) world
/// position: for example from a grid of baked light (D-110), times its
/// [`LightScale`] if it has one (D-112).
pub fn extract_meshes_lit(
    world: &World,
    alpha: f32,
    eye: DVec3,
    light_at: impl Fn(DVec3) -> DrawLight,
    snapshot: &mut RenderSnapshot,
) {
    let lit = |e: Entity, mesh, pose: GlobalTransform| {
        let own = world.get::<DrawLight>(e).map_or_else(
            || {
                let mut light = light_at(pose.translation());
                if let Some(scale) = world.get::<LightScale>(e) {
                    light.light *= scale.0;
                }
                light
            },
            |d| *d,
        );
        DrawItem {
            mesh,
            model: pose.relative_matrix(eye),
            light: own.light,
            fog: own.fog,
            tint: own.tint,
        }
    };
    let mut moving = world.query_filtered::<
        (&MeshInstance, &GlobalTransform, &PreviousGlobalTransform),
        (Without<Hidden>,),
    >();
    for (e, (instance, current, previous)) in moving.iter() {
        snapshot.draws.push(lit(
            e,
            instance.mesh,
            current.interpolate_from(&previous.0, alpha),
        ));
    }
    let mut still = world.query_filtered::<
        (&MeshInstance, &GlobalTransform),
        (Without<Hidden>, Without<PreviousGlobalTransform>),
    >();
    for (e, (instance, current)) in still.iter() {
        snapshot.draws.push(lit(e, instance.mesh, *current));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::math::{Vec3, Vec4};
    use engine_scene::{
        Transform, TransformPropagation, insert_transform, record_previous_transforms,
    };

    #[test]
    fn meshes_are_drawn_interpolated_relative_to_the_eye_unless_hidden() {
        let mut world = World::new();
        let mesh = Handle::from_raw(0, 0);
        let mover = world.spawn();
        insert_transform(&mut world, mover, Transform::IDENTITY);
        world.insert(mover, PreviousGlobalTransform::default());
        world.insert(mover, MeshInstance { mesh });
        let still = world.spawn();
        insert_transform(
            &mut world,
            still,
            Transform::from_translation(DVec3::new(0.0, 0.0, -5.0)),
        );
        world.insert(still, MeshInstance { mesh });
        let hidden = world.spawn();
        insert_transform(&mut world, hidden, Transform::IDENTITY);
        world.insert(hidden, MeshInstance { mesh });
        world.insert(hidden, Hidden);

        let mut propagation = TransformPropagation::new();
        propagation.run(&world);
        record_previous_transforms(&world);
        // The mover moves 10 m along +X in one tick.
        *world.get_mut::<Transform>(mover).unwrap() =
            Transform::from_translation(DVec3::new(10.0, 0.0, 0.0));
        propagation.run(&world);

        let mut snapshot = RenderSnapshot::default();
        let eye = DVec3::new(0.0, 1.0, 0.0);
        extract_meshes(&world, 0.5, eye, DrawLight::NONE, &mut snapshot);
        assert_eq!(snapshot.draws.len(), 2, "the hidden one is skipped");
        assert!(
            snapshot
                .draws
                .iter()
                .all(|d| d.light == 0.0 && d.fog == 1.0)
        );

        let origin = |i: usize| snapshot.draws[i].model * Vec4::W;
        assert!(
            origin(0)
                .truncate()
                .abs_diff_eq(Vec3::new(5.0, -1.0, 0.0), 1e-5)
        );
        assert!(
            origin(1)
                .truncate()
                .abs_diff_eq(Vec3::new(0.0, -1.0, -5.0), 1e-5)
        );
    }

    #[test]
    fn meshes_take_the_given_light_unless_they_have_their_own() {
        let mut world = World::new();
        let mesh = Handle::from_raw(0, 0);
        let lit = world.spawn();
        insert_transform(&mut world, lit, Transform::IDENTITY);
        world.insert(lit, MeshInstance { mesh });
        let glow = world.spawn();
        insert_transform(&mut world, glow, Transform::IDENTITY);
        world.insert(glow, MeshInstance { mesh });
        world.insert(
            glow,
            DrawLight {
                light: 0.0,
                fog: 0.2,
                tint: 0,
            },
        );
        TransformPropagation::new().run(&world);

        let mut snapshot = RenderSnapshot::default();
        let base = DrawLight {
            light: 0.4,
            fog: 1.0,
            tint: 3,
        };
        extract_meshes(&world, 1.0, DVec3::ZERO, base, &mut snapshot);
        let mut got: Vec<(f32, f32, u8)> = snapshot
            .draws
            .iter()
            .map(|d| (d.light, d.fog, d.tint))
            .collect();
        got.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(got, [(0.0, 0.2, 0), (0.4, 1.0, 3)]);
    }

    #[test]
    fn meshes_can_take_light_by_where_they_are() {
        let mut world = World::new();
        let mesh = Handle::from_raw(0, 0);
        for x in [1.0, 3.0] {
            let e = world.spawn();
            insert_transform(
                &mut world,
                e,
                Transform::from_translation(DVec3::new(x, 0.0, 0.0)),
            );
            world.insert(e, MeshInstance { mesh });
        }
        TransformPropagation::new().run(&world);

        let mut snapshot = RenderSnapshot::default();
        let by_x = |p: DVec3| DrawLight {
            light: p.x as f32 / 10.0,
            fog: 1.0,
            tint: 2,
        };
        extract_meshes_lit(&world, 1.0, DVec3::ZERO, by_x, &mut snapshot);
        let mut got: Vec<f32> = snapshot.draws.iter().map(|d| d.light).collect();
        got.sort_by(f32::total_cmp);
        assert_eq!(got, [0.1, 0.3]);
    }

    #[test]
    fn a_light_scale_scales_the_light_from_where_it_is_only() {
        let mut world = World::new();
        let mesh = Handle::from_raw(0, 0);
        let scaled = world.spawn();
        insert_transform(&mut world, scaled, Transform::IDENTITY);
        world.insert(scaled, MeshInstance { mesh });
        world.insert(scaled, LightScale(2.5));
        // Its own light wins and isn't scaled.
        let own = world.spawn();
        insert_transform(&mut world, own, Transform::IDENTITY);
        world.insert(own, MeshInstance { mesh });
        world.insert(own, LightScale(2.5));
        world.insert(
            own,
            DrawLight {
                light: 0.1,
                fog: 1.0,
                tint: 0,
            },
        );
        TransformPropagation::new().run(&world);

        let mut snapshot = RenderSnapshot::default();
        let flat = |_| DrawLight {
            light: 0.2,
            fog: 1.0,
            tint: 2,
        };
        extract_meshes_lit(&world, 1.0, DVec3::ZERO, flat, &mut snapshot);
        let mut got: Vec<f32> = snapshot.draws.iter().map(|d| d.light).collect();
        got.sort_by(f32::total_cmp);
        assert_eq!(got, [0.1, 0.5]);
    }
}
