//! Local and world transforms, and propagation down the hierarchy.

use bevy_reflect::Reflect;
use engine_core::math::{DVec3, Mat4, Quat, Vec3};
use engine_ecs::{Entity, Without, World};

use crate::hierarchy::{Children, Parent};

/// Position, rotation, and scale relative to the parent (or the world, for a
/// root entity). Translation is `f64` so large worlds keep precision (D-004).
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub struct Transform {
    pub translation: DVec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Self = Self {
        translation: DVec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    pub fn from_translation(translation: DVec3) -> Self {
        Self {
            translation,
            ..Self::IDENTITY
        }
    }

    pub fn with_rotation(mut self, rotation: Quat) -> Self {
        self.rotation = rotation;
        self
    }

    pub fn with_scale(mut self, scale: Vec3) -> Self {
        self.scale = scale;
        self
    }
}

/// World-space transform, computed from the hierarchy by
/// [`TransformPropagation`]. Read it; don't write it.
///
/// Composition applies scale, then rotation, then translation. Non-uniform
/// scale on a parent combined with a rotated child cannot be represented
/// exactly (it would need shear); the greybox only uses uniform scale.
#[derive(Debug, Clone, Copy, PartialEq, Reflect, Default)]
pub struct GlobalTransform(pub Transform);

impl GlobalTransform {
    pub const IDENTITY: Self = Self(Transform::IDENTITY);

    pub fn translation(&self) -> DVec3 {
        self.0.translation
    }

    pub fn rotation(&self) -> Quat {
        self.0.rotation
    }

    pub fn scale(&self) -> Vec3 {
        self.0.scale
    }

    /// The world transform of a child whose local transform is `local`.
    pub fn mul_transform(&self, local: &Transform) -> Self {
        let parent = &self.0;
        let rotation = parent.rotation.as_dquat();
        let offset = rotation * (parent.scale.as_dvec3() * local.translation);
        Self(Transform {
            translation: parent.translation + offset,
            rotation: (parent.rotation * local.rotation).normalize(),
            scale: parent.scale * local.scale,
        })
    }

    /// The transform `alpha` of the way from `previous` to `self`
    /// (`alpha` in `[0, 1]`): translation and scale blend linearly, rotation
    /// along the shortest arc. Used to draw between two sim ticks.
    pub fn interpolate_from(&self, previous: &GlobalTransform, alpha: f32) -> Self {
        let (a, b) = (&previous.0, &self.0);
        Self(Transform {
            translation: a.translation.lerp(b.translation, f64::from(alpha)),
            rotation: a.rotation.slerp(b.rotation, alpha),
            scale: a.scale.lerp(b.scale, alpha),
        })
    }

    /// Maps a point from this entity's local space to world space.
    pub fn transform_point(&self, local: DVec3) -> DVec3 {
        let t = &self.0;
        t.translation + t.rotation.as_dquat() * (t.scale.as_dvec3() * local)
    }

    /// The model matrix relative to a camera (or other origin) at `origin`,
    /// in `f32`. This is how world positions reach the renderer: the large
    /// `f64` offset is removed first, so `f32` only holds small numbers (D-004).
    pub fn relative_matrix(&self, origin: DVec3) -> Mat4 {
        let t = &self.0;
        let relative = (t.translation - origin).as_vec3();
        Mat4::from_scale_rotation_translation(t.scale, t.rotation, relative)
    }
}

/// The `GlobalTransform` as of the previous sim tick. Entities that move and
/// are drawn carry it, so rendering can blend between the last two ticks
/// ([`GlobalTransform::interpolate_from`]) and motion stays smooth at 30 Hz.
/// [`record_previous_transforms`] updates it.
#[derive(Debug, Clone, Copy, PartialEq, Reflect, Default)]
pub struct PreviousGlobalTransform(pub GlobalTransform);

/// Copies each `GlobalTransform` into its entity's `PreviousGlobalTransform`.
/// Call once per sim tick, before anything moves.
pub fn record_previous_transforms(world: &World) {
    for (_, (previous, current)) in world
        .query::<(&mut PreviousGlobalTransform, &GlobalTransform)>()
        .iter()
    {
        previous.0 = *current;
    }
}

/// Inserts both a `Transform` and a matching `GlobalTransform`, which every
/// spatial entity needs. The global value is correct after the next
/// propagation.
pub fn insert_transform(world: &mut World, entity: Entity, transform: Transform) {
    world.insert(entity, transform);
    world.insert(entity, GlobalTransform(transform));
}

/// Recomputes every `GlobalTransform` from the hierarchy. Keep one instance
/// and call [`TransformPropagation::run`] once per sim tick: it reuses its
/// buffer, so it does not allocate after warming up.
#[derive(Debug, Default)]
pub struct TransformPropagation {
    stack: Vec<(Entity, GlobalTransform)>,
}

impl TransformPropagation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn run(&mut self, world: &World) {
        engine_core::profile_scope!("transform_propagation");
        let mut roots = world.query_filtered::<(&Transform,), Without<Parent>>();
        let mut locals = world.query::<&Transform>();
        let mut children = world.query::<&Children>();
        let mut globals = world.query::<&mut GlobalTransform>();

        self.stack.clear();
        for (root, (local,)) in roots.iter() {
            let global = GlobalTransform(*local);
            if let Some(g) = globals.get(root) {
                *g = global;
            }
            if let Some(kids) = children.get(root) {
                self.stack.extend(kids.iter().map(|&c| (c, global)));
            }
            while let Some((entity, parent_global)) = self.stack.pop() {
                let local = locals.get(entity).copied().unwrap_or(Transform::IDENTITY);
                let global = parent_global.mul_transform(&local);
                if let Some(g) = globals.get(entity) {
                    *g = global;
                }
                if let Some(kids) = children.get(entity) {
                    self.stack.extend(kids.iter().map(|&c| (c, global)));
                }
            }
        }
    }
}
