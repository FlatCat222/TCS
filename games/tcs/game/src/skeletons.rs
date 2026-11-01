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
use engine_render_api::{Hidden, LightScale, Look};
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
    /// Water dripping off them (D-112).
    pub drips: DripsConfig,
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
            drips: DripsConfig::default(),
        }
    }
}

/// Water dripping off skeletons (`figures.ron`, `drips`; GDD 8, D-112).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DripsConfig {
    /// Drops a second off a skeleton climbing the hull or boarding.
    pub per_second: f32,
    /// Once aboard it keeps dripping this long, fewer and fewer, seconds.
    pub after_seconds: f32,
    /// How fast drops fall, meters per second per second.
    pub gravity: f32,
    /// A drop's size, meters (width, height, depth).
    pub size: (f32, f32, f32),
    /// The most drops falling at once, across all skeletons.
    pub max: u32,
    /// Drops catch the light more than bone does: the lamplight where one
    /// is, times this. In the dark they stay dark.
    pub glint: f32,
}

impl Default for DripsConfig {
    fn default() -> Self {
        Self {
            per_second: 20.0,
            after_seconds: 25.0,
            gravity: 9.8,
            size: (0.04, 0.1, 0.04),
            max: 96,
            glint: 3.0,
        }
    }
}

/// A falling drop, in ship space.
#[derive(Clone, Copy)]
struct Drop {
    entity: Entity,
    position: Vec3,
    speed: f32,
    /// It is gone once it falls below this height (the sea, or the deck it
    /// fell on).
    floor: f32,
    alive: bool,
    /// Shown from its second tick, so it isn't drawn blending in from where
    /// the last drop it reuses ended.
    fresh: bool,
}

/// Where drops start on a figure, meters around its feet: off its sides,
/// beside the ribs and arms (so they fall clear of the legs, against what
/// is behind; inside the body they read as lumps of bone), from the hips to
/// the shoulders, and front to back.
const DRIP_FROM: (std::ops::Range<f32>, f32, f32) = (0.18..0.34, 0.6, 0.15);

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
    /// Seconds of dripping left once aboard, and the drops it owes (a
    /// fraction carried from tick to tick).
    wet: f32,
    owed: f32,
}

pub struct Skeletons {
    config: FiguresConfig,
    figures: Vec<Figure>,
    /// Reused each tick.
    views: Vec<SkeletonView>,
    /// A fixed pool of drops (D-112), and where the drops' randomness is.
    drops: Vec<Drop>,
    rng: u32,
    /// The sim's clock at the last tick, for the time between ticks.
    last_seconds: f64,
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
                    wet: 0.0,
                    owed: 0.0,
                }
            })
            .collect();
        let drop_mesh = scene.add_mesh(cuboid_mesh(
            Vec3::from(config.drips.size),
            look.ramp_id("sea").unwrap_or(0),
        ));
        let drops = (0..config.drips.max)
            .map(|_| {
                let entity = scene.add_part("drop", ship, at(0.0, 0.0, 0.0), Some(drop_mesh));
                scene.world_mut().insert(entity, Hidden);
                scene
                    .world_mut()
                    .insert(entity, LightScale(config.drips.glint));
                Drop {
                    entity,
                    position: Vec3::ZERO,
                    speed: 0.0,
                    floor: 0.0,
                    alive: false,
                    fresh: false,
                }
            })
            .collect();
        Self {
            config,
            figures,
            views: Vec::new(),
            drops,
            rng: 0x2545_f491,
            last_seconds: 0.0,
        }
    }

    /// Runs the drops for `seconds` with the skeletons where they are, all
    /// of them as if just aboard (the views in tests, where the sim's clock
    /// doesn't move).
    #[cfg(test)]
    pub fn drip_for(&mut self, scene: &mut LookTest, seconds: f32) {
        for f in &mut self.figures {
            f.wet = self.config.drips.after_seconds;
        }
        for _ in 0..(seconds * 60.0).round() as u32 {
            drip(
                &mut self.figures,
                &self.views,
                &mut self.drops,
                &mut self.rng,
                &self.config.drips,
                1.0 / 60.0,
                scene.world_mut(),
            );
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
                    (f.wet, f.owed) = (0.0, 0.0);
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
        // The time since the last tick (none after the clock starts over).
        let now = sim.elapsed_seconds();
        let dt = (now - self.last_seconds).clamp(0.0, 0.25) as f32;
        self.last_seconds = now;
        drip(
            &mut self.figures,
            &self.views,
            &mut self.drops,
            &mut self.rng,
            &self.config.drips,
            dt,
            world,
        );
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

/// Starts and moves the drops for one tick of `dt` seconds (D-112). Each
/// skeleton drips at the full rate while it climbs and boards, then fewer
/// and fewer as it dries over `after_seconds`; a felled one stops. Drops
/// fall straight down in ship space until they reach the sea or the deck.
fn drip(
    figures: &mut [Figure],
    views: &[SkeletonView],
    drops: &mut [Drop],
    rng: &mut u32,
    c: &DripsConfig,
    dt: f32,
    world: &mut World,
) {
    for f in figures.iter_mut() {
        let Some(v) = f.showing.and_then(|e| views.iter().find(|v| v.entity == e)) else {
            continue;
        };
        let climbing = matches!(v.phase, SkeletonPhase::Climbing | SkeletonPhase::Boarding);
        if climbing {
            f.wet = c.after_seconds;
        } else {
            f.wet = (f.wet - dt).max(0.0);
        }
        if v.phase == SkeletonPhase::Felled {
            continue;
        }
        let rate = c.per_second * (f.wet / c.after_seconds.max(1e-3)).min(1.0);
        f.owed += rate * dt;
        while f.owed >= 1.0 {
            f.owed -= 1.0;
            let Some(d) = drops.iter_mut().find(|d| !d.alive) else {
                f.owed = 0.0;
                break;
            };
            let (across, y, z) = DRIP_FROM;
            let side = if random(rng) < 0.5 { -1.0 } else { 1.0 };
            let local = Vec3::new(
                side * (across.start + random(rng) * (across.end - across.start)),
                HIP + random(rng) * y,
                (random(rng) * 2.0 - 1.0) * z,
            );
            *d = Drop {
                position: v.position + Quat::from_rotation_y(v.yaw) * local,
                speed: 0.0,
                // Off the hull into the sea (the waterline); aboard, onto
                // the deck under its feet.
                floor: if climbing { 0.0 } else { v.position.y },
                alive: true,
                fresh: true,
                ..*d
            };
        }
    }
    for d in drops.iter_mut().filter(|d| d.alive) {
        if d.fresh {
            d.fresh = false;
        } else {
            d.speed += c.gravity * dt;
            d.position.y -= d.speed * dt;
            if d.position.y < d.floor {
                d.alive = false;
                world.insert(d.entity, Hidden);
                continue;
            }
            world.remove::<Hidden>(d.entity);
        }
        set(world, d.entity, |t| t.translation = d.position.as_dvec3());
    }
}

/// A number from 0 to 1 (xorshift; presentation only, not the sim's
/// randomness).
fn random(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One figure showing a skeleton, and a pool of drops, in a bare world.
    fn setup(world: &mut World) -> (Vec<Figure>, Vec<Drop>, Entity) {
        let mut e = || world.spawn();
        let skeleton = e();
        let figure = Figure {
            root: e(),
            body: e(),
            head: e(),
            legs: [e(), e()],
            arms: [e(), e()],
            drawn: Vec::new(),
            showing: Some(skeleton),
            wet: 0.0,
            owed: 0.0,
        };
        let drops = (0..64)
            .map(|_| Drop {
                entity: e(),
                position: Vec3::ZERO,
                speed: 0.0,
                floor: 0.0,
                alive: false,
                fresh: false,
            })
            .collect();
        (vec![figure], drops, skeleton)
    }

    fn view(entity: Entity, phase: SkeletonPhase, position: Vec3) -> SkeletonView {
        SkeletonView {
            entity,
            position,
            yaw: 0.0,
            phase,
            walked: 0.0,
            timer: 0.0,
            windup: 0.0,
        }
    }

    /// Runs `seconds` of ticks at `hz`.
    fn run(
        hz: f32,
        seconds: f32,
        v: SkeletonView,
        figures: &mut [Figure],
        drops: &mut [Drop],
        world: &mut World,
    ) {
        let c = DripsConfig::default();
        let mut rng = 1;
        for _ in 0..(seconds * hz).round() as u32 {
            drip(figures, &[v], drops, &mut rng, &c, 1.0 / hz, world);
        }
    }

    fn alive(drops: &[Drop]) -> usize {
        drops.iter().filter(|d| d.alive).count()
    }

    #[test]
    fn a_climbing_skeleton_drips_into_the_sea_at_any_tick_rate() {
        let c = DripsConfig::default();
        for hz in [30.0, 60.0] {
            let mut world = World::new();
            let (mut figures, mut drops, s) = setup(&mut world);
            let climbing = view(s, SkeletonPhase::Climbing, Vec3::new(4.8, 0.5, 0.0));
            // Before the first drops reach the sea: one per 1 / per_second.
            run(hz, 0.5, climbing, &mut figures, &mut drops, &mut world);
            let expected = (c.per_second * 0.5) as usize;
            assert!(
                (expected - 1..=expected).contains(&alive(&drops)),
                "{hz} Hz: {}",
                alive(&drops)
            );
            // Falling, and gone once below the waterline.
            run(hz, 3.0, climbing, &mut figures, &mut drops, &mut world);
            assert!(
                drops
                    .iter()
                    .filter(|d| d.alive)
                    .all(|d| d.position.y >= 0.0 && d.floor == 0.0)
            );
            assert!(alive(&drops) < drops.len(), "drops land and are reused");
        }
    }

    #[test]
    fn aboard_it_drips_onto_the_deck_less_and_less_then_stops() {
        let c = DripsConfig::default();
        let mut world = World::new();
        let (mut figures, mut drops, s) = setup(&mut world);
        run(
            60.0,
            1.0,
            view(s, SkeletonPhase::Climbing, Vec3::new(4.8, 1.0, 0.0)),
            &mut figures,
            &mut drops,
            &mut world,
        );
        let deck = Vec3::new(2.0, 2.0, 0.0);
        let wandering = view(s, SkeletonPhase::Wandering, deck);
        run(60.0, 1.0, wandering, &mut figures, &mut drops, &mut world);
        assert!(drops.iter().any(|d| d.alive && d.floor == deck.y));
        // Drying: well into it, fewer drops than at first.
        let count = |figures: &mut [Figure], drops: &mut [Drop], world: &mut World| {
            let mut spawned = 0;
            for _ in 0..60 {
                let was = alive(drops);
                run(60.0, 1.0 / 60.0, wandering, figures, drops, world);
                spawned += alive(drops).saturating_sub(was);
            }
            spawned
        };
        let early = count(&mut figures, &mut drops, &mut world);
        run(
            60.0,
            c.after_seconds * 0.6,
            wandering,
            &mut figures,
            &mut drops,
            &mut world,
        );
        let late = count(&mut figures, &mut drops, &mut world);
        assert!(late < early, "{late} drops a second late, {early} early");
        // Dry, and every drop has landed.
        run(
            60.0,
            c.after_seconds,
            wandering,
            &mut figures,
            &mut drops,
            &mut world,
        );
        assert_eq!(alive(&drops), 0);
    }

    #[test]
    fn shipped_figures_config_is_valid() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/figures.ron");
        let _: FiguresConfig = engine_core::config::load_ron(&path).unwrap();
    }
}
