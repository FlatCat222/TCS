//! Skeletons as the player sees them (D-079): chunky greybox figures in the
//! bone ramp, posed from the sim each tick. Presentation only.
//!
//! A fixed pool of figures (the most skeletons the sim allows at once) is
//! built up front and shown or hidden, so nothing is spawned while playing.
//! Legs and arms swing with the distance walked; climbing reaches overhead;
//! smashing chops with both arms; standing about turns the head. The
//! animation numbers are in `config/figures.ron`.

use engine_core::math::{DVec3, Quat, Vec3};
use engine_ecs::{Entity, World};
use engine_render_api::{Hidden, Look};
use engine_scene::Transform;
use serde::{Deserialize, Serialize};
use tcs_sim::SkeletonView;
use tcs_sim::skeleton::SkeletonPhase;

use crate::look_test::LookTest;
use engine_assets::mesh::cuboid as cuboid_mesh;

/// `config/figures.ron`: how the figures move.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FiguresConfig {
    /// Meters walked per full stride (both legs).
    pub stride_meters: f32,
    pub leg_swing_degrees: f32,
    pub arm_swing_degrees: f32,
    /// How far the body bobs with each step.
    pub bob_meters: f32,
    /// Arms raised this far while climbing (from hanging down).
    pub climb_reach_degrees: f32,
    /// One chop at a crate takes this long.
    pub chop_seconds: f32,
    /// The head turns this far each way while standing about.
    pub look_around_degrees: f32,
    /// Shot farther out than this from the centerline (on the hull), it
    /// drops into the sea.
    pub hull_x: f32,
}

impl Default for FiguresConfig {
    fn default() -> Self {
        Self {
            stride_meters: 1.1,
            leg_swing_degrees: 28.0,
            arm_swing_degrees: 22.0,
            bob_meters: 0.04,
            climb_reach_degrees: 150.0,
            chop_seconds: 1.1,
            look_around_degrees: 35.0,
            hull_x: 4.8,
        }
    }
}

/// One figure's parts: the root (at the feet, turned to face), the body
/// (bobs), the head, and the limbs (each pivots at its top).
struct Figure {
    root: Entity,
    body: Entity,
    head: Entity,
    legs: [Entity; 2],
    arms: [Entity; 2],
    /// Every part with a mesh (hidden together).
    drawn: Vec<Entity>,
    /// The sim skeleton shown, if any.
    showing: Option<Entity>,
}

pub struct Skeletons {
    config: FiguresConfig,
    figures: Vec<Figure>,
    /// Reused each tick.
    views: Vec<SkeletonView>,
}

/// Hip and shoulder heights, meters above the feet.
const HIP: f32 = 0.95;
const SHOULDER: f32 = 1.48;

impl Skeletons {
    pub fn new(config: FiguresConfig, scene: &mut LookTest, look: &Look, count: u32) -> Self {
        let bone = look.ramp_id("bone").unwrap_or(0);
        let dark = look.ramp_id("iron").unwrap_or(0);
        let mut mesh = |size: Vec3, ramp: u8| scene.add_mesh(cuboid_mesh(size, ramp));
        let pelvis = mesh(Vec3::new(0.36, 0.14, 0.2), bone);
        let spine = mesh(Vec3::new(0.08, 0.5, 0.08), bone);
        let rib = mesh(Vec3::new(0.42, 0.06, 0.24), bone);
        let skull = mesh(Vec3::new(0.26, 0.28, 0.28), bone);
        let socket = mesh(Vec3::new(0.08, 0.07, 0.04), dark);
        let jaw = mesh(Vec3::new(0.2, 0.07, 0.2), bone);
        let leg = mesh(Vec3::new(0.1, HIP, 0.1), bone);
        let arm = mesh(Vec3::new(0.08, 0.68, 0.08), bone);

        let ship = scene.ship_root();
        let at = |x: f32, y: f32, z: f32| {
            Transform::from_translation(DVec3::new(x.into(), y.into(), z.into()))
        };
        let figures = (0..count)
            .map(|_| {
                let mut drawn = Vec::new();
                let root = scene.add_part("skeleton", ship, at(0.0, 0.0, 0.0), None);
                let body = scene.add_part("skeleton body", root, at(0.0, 0.0, 0.0), None);
                let mut part = |scene: &mut LookTest, name, parent, local, m| {
                    let e = scene.add_part(name, parent, local, Some(m));
                    drawn.push(e);
                    e
                };
                part(scene, "pelvis", body, at(0.0, HIP, 0.0), pelvis);
                part(scene, "spine", body, at(0.0, HIP + 0.3, 0.0), spine);
                for i in 0..3 {
                    let y = HIP + 0.28 + i as f32 * 0.1;
                    part(scene, "rib", body, at(0.0, y, 0.0), rib);
                }
                let head = scene.add_part("head", body, at(0.0, SHOULDER + 0.2, 0.0), None);
                part(scene, "skull", head, at(0.0, 0.0, 0.0), skull);
                // The face looks toward -Z.
                for x in [-0.065, 0.065] {
                    part(scene, "eye socket", head, at(x, 0.03, -0.13), socket);
                }
                part(scene, "jaw", head, at(0.0, -0.16, -0.03), jaw);
                let limb = |scene: &mut LookTest,
                            drawn: &mut Vec<Entity>,
                            name,
                            x: f32,
                            top: f32,
                            length: f32,
                            m| {
                    let pivot = scene.add_part(name, body, at(x, top, 0.0), None);
                    let e = scene.add_part(name, pivot, at(0.0, -length * 0.5, 0.0), Some(m));
                    drawn.push(e);
                    pivot
                };
                let legs = [
                    limb(scene, &mut drawn, "leg", -0.11, HIP, HIP, leg),
                    limb(scene, &mut drawn, "leg", 0.11, HIP, HIP, leg),
                ];
                let arms = [
                    limb(scene, &mut drawn, "arm", -0.27, SHOULDER, 0.68, arm),
                    limb(scene, &mut drawn, "arm", 0.27, SHOULDER, 0.68, arm),
                ];
                for &e in &drawn {
                    scene.world_mut().insert(e, Hidden);
                }
                Figure {
                    root,
                    body,
                    head,
                    legs,
                    arms,
                    drawn,
                    showing: None,
                }
            })
            .collect();
        Self {
            config,
            figures,
            views: Vec::new(),
        }
    }

    /// Poses the figures from the sim after a tick.
    pub fn tick(&mut self, scene: &mut LookTest, sim: &tcs_sim::Sim) {
        sim.skeletons(&mut self.views);
        let felled_seconds = sim.weapons_config().felled_seconds;
        let skeletons = sim.skeleton_config();
        let recover_seconds = skeletons.recover_seconds;
        let world = scene.world_mut();
        // Free the figures of skeletons that are gone.
        for f in &mut self.figures {
            if let Some(e) = f.showing
                && !self.views.iter().any(|v| v.entity == e)
            {
                f.showing = None;
                for &p in &f.drawn {
                    world.insert(p, Hidden);
                }
            }
        }
        for v in &self.views {
            let index = match self
                .figures
                .iter()
                .position(|f| f.showing == Some(v.entity))
            {
                Some(i) => i,
                None => {
                    let Some(i) = self.figures.iter().position(|f| f.showing.is_none()) else {
                        continue; // more skeletons than figures
                    };
                    let f = &mut self.figures[i];
                    f.showing = Some(v.entity);
                    for &p in &f.drawn {
                        world.remove::<Hidden>(p);
                    }
                    i
                }
            };
            pose(
                &self.figures[index],
                v,
                &self.config,
                felled_seconds,
                recover_seconds,
                world,
            );
        }
    }
}

fn set(world: &mut World, e: Entity, f: impl FnOnce(&mut Transform)) {
    if let Some(t) = world.get_mut::<Transform>(e) {
        f(t);
    }
}

/// Puts one figure where its skeleton is, in the pose for what it is doing.
/// `recover_seconds`: how long the sim takes to recover after a swing.
fn pose(
    f: &Figure,
    v: &SkeletonView,
    c: &FiguresConfig,
    felled_seconds: f32,
    recover_seconds: f32,
    world: &mut World,
) {
    let tau = std::f32::consts::TAU;
    // Shot: how far it has fallen apart, 0 to 1.
    let fallen = if v.phase == SkeletonPhase::Felled {
        1.0 - (v.timer / felled_seconds.max(0.01)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    // Shot on the hull, it drops back into the sea.
    let overboard = v.position.x.abs() > c.hull_x;
    let drop = if overboard {
        fallen * fallen * 4.0
    } else {
        0.0
    };
    set(world, f.root, |t| {
        t.translation = (v.position - Vec3::Y * drop).as_dvec3();
        t.rotation = Quat::from_rotation_y(v.yaw);
    });
    let stride = v.walked / c.stride_meters.max(0.1) * tau;
    let swing = stride.sin();
    let (mut legs, mut arms) = (
        [swing, -swing].map(|s| s * c.leg_swing_degrees.to_radians()),
        [-swing, swing].map(|s| s * c.arm_swing_degrees.to_radians()),
    );
    let mut bob = (stride * 2.0).sin().abs() * c.bob_meters;
    let mut look = 0.0;
    match v.phase {
        SkeletonPhase::Climbing | SkeletonPhase::Boarding => {
            // Hand over hand: arms up, alternating; legs scrabbling.
            let reach = c.climb_reach_degrees.to_radians();
            arms = [reach + swing * 0.3, reach - swing * 0.3];
            legs = [swing * 0.5, -swing * 0.5];
            bob = 0.0;
        }
        SkeletonPhase::Smashing => {
            // Both arms up, then down on the crate.
            let chop = (v.timer / c.chop_seconds.max(0.1) * tau).sin() * 0.5 + 0.5;
            let up = 2.6 * chop + 0.6;
            arms = [up, up];
            legs = [0.15, -0.15];
            bob = 0.0;
        }
        SkeletonPhase::Swinging => {
            // Both arms drawn back over the head, slowly: a swing coming.
            let p = 1.0 - (v.timer / v.windup.max(0.01)).clamp(0.0, 1.0);
            let up = 1.2 + p * 2.0;
            arms = [up, up];
            legs = [0.25, -0.25];
            bob = 0.0;
        }
        SkeletonPhase::Recovering => {
            // The swing comes down fast, then the arms hang.
            let p = 1.0 - (v.timer / recover_seconds.max(0.01)).clamp(0.0, 1.0);
            let down = (1.0 - p * 4.0).max(0.0) * 3.2 + 0.4;
            arms = [down, down];
            legs = [0.25, -0.25];
            bob = 0.0;
        }
        SkeletonPhase::Pausing => {
            look = (v.timer * 1.3).sin() * c.look_around_degrees.to_radians();
            arms = [0.0, 0.0];
            legs = [0.0, 0.0];
            bob = 0.0;
        }
        SkeletonPhase::Wandering | SkeletonPhase::Going | SkeletonPhase::Felled => {}
    }
    // Falling apart: it tips over backward, limbs flung out.
    let mut tip = 0.0;
    if v.phase == SkeletonPhase::Felled {
        let p = fallen.min(0.6) / 0.6;
        tip = -p * 1.45;
        legs = [0.5 * p, -0.2 * p];
        arms = [2.4 * p, 1.1 * p];
        look = 0.6 * p;
        bob = 0.0;
    }
    set(world, f.body, |t| {
        t.translation = DVec3::new(0.0, f64::from(bob), 0.0);
        t.rotation = Quat::from_rotation_x(tip);
    });
    set(world, f.head, |t| t.rotation = Quat::from_rotation_y(look));
    // A positive turn about +X swings the limb forward (toward -Z).
    for (e, a) in f.legs.iter().zip(legs) {
        set(world, *e, |t| t.rotation = Quat::from_rotation_x(a));
    }
    for (e, a) in f.arms.iter().zip(arms) {
        set(world, *e, |t| t.rotation = Quat::from_rotation_x(a));
    }
}
