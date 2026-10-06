//! Spatial queries. Games ask "what is near here?" through [`SpatialIndex`];
//! the implementation behind it can change (grid, BVH, chunk streaming)
//! without touching game code (ENGINE_HANDOFF.md section 8).

use engine_core::math::DVec3;
use engine_ecs::{Entity, World};

use crate::transform::GlobalTransform;

/// Answers spatial queries over entities' world positions.
pub trait SpatialIndex {
    /// Brings the index up to date with the world's `GlobalTransform`s. Call
    /// after transform propagation.
    fn update(&mut self, world: &World);

    /// Appends every entity whose position lies within `radius` of `center`
    /// to `out` (`out` is not cleared, so callers can reuse a buffer).
    fn query_sphere(&self, center: DVec3, radius: f64, out: &mut Vec<Entity>);
}

/// The simplest index: a flat list, scanned in full for each query. Fine for
/// hundreds of entities. Reuses its buffer, so `update` does not allocate
/// after warming up.
#[derive(Debug, Default)]
pub struct LinearIndex {
    points: Vec<(Entity, DVec3)>,
}

impl LinearIndex {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SpatialIndex for LinearIndex {
    fn update(&mut self, world: &World) {
        self.points.clear();
        self.points.extend(
            world
                .query::<&GlobalTransform>()
                .iter()
                .map(|(e, g)| (e, g.translation())),
        );
    }

    fn query_sphere(&self, center: DVec3, radius: f64, out: &mut Vec<Entity>) {
        let r2 = radius * radius;
        out.extend(
            self.points
                .iter()
                .filter(|(_, p)| p.distance_squared(center) <= r2)
                .map(|(e, _)| *e),
        );
    }
}
