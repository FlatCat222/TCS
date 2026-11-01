//! The ship's instruments and cargo as the player sees them (D-076): no HUD,
//! everything is read in the world. Presentation only: each tick they follow
//! the sim's voyage status.
//!
//! - **The bridge clock** (GDD 5.3), on the bridge's back wall: hour and
//!   minute hands. Walking up to it is part of the time management.
//! - **The COMPASS™** binnacle in front of the wheel: its needle swings off
//!   the forward mark as the course drifts (GDD 12).
//! - **The boiler's pressure gauge** beside the valve: the needle climbs
//!   toward the red mark during a problem (GDD 6.1).
//! - **The crates** in the hold, with two straps: one comes off as a lashing
//!   wears (a warning), both once it is loose; a collapsed shape when broken
//!   (GDD 6.5).
//!
//! Placement and sizes are in `config/instruments.ron`.

use engine_assets::Mesh;
use engine_assets::mesh::{MeshBuilder, cuboid};
use engine_core::Handle;
use engine_core::math::{DVec3, EulerRot, Quat, Vec3};
use engine_ecs::Entity;
use engine_render_api::{Hidden, Look, MeshInstance};
use engine_scene::Transform;
use serde::{Deserialize, Serialize};
use tcs_sim::VoyageStatus;
use tcs_sim::systems::Crate;
use tcs_sim::voyage::VoyageConfig;

use crate::look_test::LookTest;

/// Where the instruments are and how they look (`config/instruments.ron`).
/// Positions are ship space (x, y, z); the COMPASS™, boiler valve, and crates
/// are placed by `voyage.ron`, where the sim needs them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InstrumentsConfig {
    /// The clock face's center; it faces the bow (-Z).
    pub clock_position: (f32, f32, f32),
    /// Clock face width and height, meters.
    pub clock_size: f32,
    /// The pressure gauge's center, on the boiler's side; it faces
    /// starboard (+X).
    pub gauge_position: (f32, f32, f32),
    pub gauge_size: f32,
    /// The needle sweeps this many degrees from empty to the red line.
    pub gauge_sweep_degrees: f32,
    /// The COMPASS™ needle turns this many times the real heading error, so
    /// small drifts are visible at low resolution.
    pub compass_needle_gain: f32,
    /// The COMPASS™'s warning lamp, on the dial's far corner: dark while
    /// the course is fine, blinking this many times a second once the drift
    /// needs attention (D-081).
    pub compass_lamp_blink_hz: f32,
    /// A crate shows one strap (a warning) once its lashing wears below
    /// this (1 is tight), and none once it is loose (`voyage.ron`).
    pub strap_half_below: f32,
    /// The look ramp for the clock and gauge faces. A glowing (emissive)
    /// ramp reads in the dark before the ship has lights of its own.
    pub dial_ramp: String,
}

impl Default for InstrumentsConfig {
    fn default() -> Self {
        Self {
            clock_position: (-1.6, 6.6, 16.75),
            clock_size: 0.75,
            gauge_position: (1.52, 0.1, 8.0),
            gauge_size: 0.45,
            gauge_sweep_degrees: 270.0,
            compass_needle_gain: 2.0,
            compass_lamp_blink_hz: 2.0,
            strap_half_below: 0.65,
            dial_ramp: "lantern".into(),
        }
    }
}

/// How far the light switch's lever tilts up or down from level, degrees.
const SWITCH_TILT: f32 = 35.0;

pub struct Instruments {
    config: InstrumentsConfig,
    hour_hand: Entity,
    minute_hand: Entity,
    compass_needle: Entity,
    compass_lamp: Entity,
    lamp_off: Handle<Mesh>,
    lamp_on: Handle<Mesh>,
    lamp_lit: bool,
    gauge_needle: Entity,
    /// Each light switch's lever, in `voyage.ron`'s order: up while its
    /// lights are on (D-096, D-105).
    switch_levers: Vec<Entity>,
    /// Per crate (config order): the crate and its two straps.
    crates: Vec<(Entity, [Entity; 2])>,
    whole_crate: Handle<Mesh>,
    broken_crate: Handle<Mesh>,
    /// Reused each tick.
    crate_states: Vec<(engine_ecs::Entity, Crate)>,
    /// The crate states last shown, to change only what changed.
    shown: Vec<(bool, u8)>,
}

impl Instruments {
    pub fn new(
        config: InstrumentsConfig,
        scene: &mut LookTest,
        look: &Look,
        voyage: &VoyageConfig,
        weapons: &tcs_sim::weapons::WeaponsConfig,
    ) -> Self {
        let ramp = |name: &str| look.ramp_id(name).unwrap_or(0);
        let ship = scene.ship_root();
        let at = |p: (f32, f32, f32)| Transform::from_translation(Vec3::from(p).as_dvec3());

        // The clock: a pale face, quarter marks, two dark hands pivoting at
        // the center (each hand's mesh points up from its pivot).
        let s = config.clock_size;
        let face = scene.add_mesh(cuboid(Vec3::new(s, s, 0.04), ramp(&config.dial_ramp)));
        let clock = scene.add_part("clock", ship, at(config.clock_position), Some(face));
        let mark = scene.add_mesh(cuboid(Vec3::new(0.04, 0.08, 0.02), ramp("iron")));
        for (i, (x, y)) in [(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)]
            .into_iter()
            .enumerate()
        {
            let r = s * 0.4;
            // Faces -Z: the viewer's right is -X.
            let local =
                Transform::from_translation(DVec3::new(f64::from(-x * r), f64::from(y * r), -0.03))
                    .with_rotation(Quat::from_rotation_z(
                        i as f32 * std::f32::consts::FRAC_PI_2,
                    ));
            scene.add_part("clock mark", clock, local, Some(mark));
        }
        let hand = |scene: &mut LookTest, name: &str, length: f32, width: f32, z: f64| {
            let mut b = MeshBuilder::new();
            b.add_box(
                Vec3::new(0.0, length * 0.5, 0.0),
                Vec3::new(width, length, 0.02),
                ramp("iron"),
            );
            let mesh = scene.add_mesh(b.build().expect("one box"));
            let local = Transform::from_translation(DVec3::new(0.0, 0.0, z));
            scene.add_part(name, clock, local, Some(mesh))
        };
        let hour_hand = hand(scene, "hour hand", s * 0.26, 0.05, -0.04);
        let minute_hand = hand(scene, "minute hand", s * 0.4, 0.035, -0.06);

        // The COMPASS™: a binnacle, a dial on top, a forward mark, and a
        // needle turning about the vertical.
        let (cx, cy, cz) = voyage.compass.position;
        let top = Vec3::new(cx, cy, cz);
        let floor_y = top.y - 1.1;
        let post = scene.add_mesh(cuboid(Vec3::new(0.35, top.y - floor_y, 0.35), ramp("wood")));
        scene.add_part(
            "binnacle",
            ship,
            at((cx, (top.y + floor_y) * 0.5, cz)),
            Some(post),
        );
        let dial = scene.add_mesh(cuboid(Vec3::new(0.5, 0.04, 0.5), ramp("canvas")));
        let dial = scene.add_part("compass dial", ship, at((cx, top.y + 0.02, cz)), Some(dial));
        let lubber = scene.add_mesh(cuboid(Vec3::new(0.04, 0.03, 0.08), ramp("iron")));
        scene.add_part(
            "forward mark",
            dial,
            Transform::from_translation(DVec3::new(0.0, 0.03, -0.21)),
            Some(lubber),
        );
        let needle_mesh = {
            let mut b = MeshBuilder::new();
            // Points toward the bow (-Z) when on course.
            b.add_box(
                Vec3::new(0.0, 0.0, -0.09),
                Vec3::new(0.04, 0.02, 0.3),
                ramp("signal_red"),
            );
            scene.add_mesh(b.build().expect("one box"))
        };
        let compass_needle = scene.add_part(
            "compass needle",
            dial,
            Transform::from_translation(DVec3::new(0.0, 0.04, 0.0)),
            Some(needle_mesh),
        );
        // The warning lamp: dark iron, or the glowing fire ramp when lit.
        let lamp_off = scene.add_mesh(cuboid(Vec3::splat(0.08), ramp("iron")));
        let lamp_on = scene.add_mesh(cuboid(Vec3::splat(0.08), ramp("fire")));
        let compass_lamp = scene.add_part(
            "compass lamp",
            dial,
            Transform::from_translation(DVec3::new(0.19, 0.06, -0.19)),
            Some(lamp_off),
        );

        // The boiler: a valve wheel, and a gauge facing starboard with a red
        // mark at the red line.
        let valve = scene.add_mesh(cuboid(Vec3::new(0.1, 0.3, 0.3), ramp("iron")));
        scene.add_part("valve", ship, at(voyage.boiler.position), Some(valve));
        let g = config.gauge_size;
        let gauge_face = scene.add_mesh(cuboid(Vec3::new(0.04, g, g), ramp(&config.dial_ramp)));
        let gauge = scene.add_part("gauge", ship, at(config.gauge_position), Some(gauge_face));
        let sweep = config.gauge_sweep_degrees.to_radians();
        let red = scene.add_mesh(cuboid(Vec3::new(0.02, 0.08, 0.04), ramp("signal_red")));
        let red_angle = gauge_angle(1.0, sweep);
        let r = g * 0.4;
        scene.add_part(
            "red line",
            gauge,
            Transform::from_translation(DVec3::new(
                0.03,
                f64::from(r * red_angle.cos()),
                f64::from(-r * red_angle.sin()),
            ))
            .with_rotation(Quat::from_rotation_x(-red_angle)),
            Some(red),
        );
        let gauge_needle_mesh = {
            let mut b = MeshBuilder::new();
            b.add_box(
                Vec3::new(0.0, g * 0.19, 0.0),
                Vec3::new(0.02, g * 0.38, 0.03),
                ramp("iron"),
            );
            scene.add_mesh(b.build().expect("one box"))
        };
        let gauge_needle = scene.add_part(
            "gauge needle",
            gauge,
            Transform::from_translation(DVec3::new(0.04, 0.0, 0.0)),
            Some(gauge_needle_mesh),
        );

        // The ammunition locker on the bridge: a wooden chest with iron
        // bands (D-079).
        {
            let l = &weapons.locker;
            let size = Vec3::from(l.size);
            let (x, y, z) = l.position;
            let mut b = MeshBuilder::new();
            b.add_box(Vec3::ZERO, size, ramp("wood"));
            for band in [-0.3, 0.3] {
                b.add_box(
                    Vec3::new(0.0, size.y * band, 0.0),
                    Vec3::new(size.x + 0.02, 0.05, size.z + 0.02),
                    ramp("iron"),
                );
            }
            let mesh = scene.add_mesh(b.build().expect("boxes"));
            scene.add_part(
                "ammunition locker",
                ship,
                at((x, y + size.y * 0.5, z)),
                Some(mesh),
            );
        }

        // The light switches on their walls: an iron plate and a lever that
        // points out of the wall, up while its lights are on (D-096, D-105).
        // Each hangs from a pivot turned so its -X points out of the wall.
        let plate = scene.add_mesh(cuboid(Vec3::new(0.04, 0.26, 0.16), ramp("iron")));
        let lever = {
            let mut b = MeshBuilder::new();
            b.add_box(
                Vec3::new(-0.07, 0.0, 0.0),
                Vec3::new(0.14, 0.04, 0.04),
                ramp("canvas"),
            );
            scene.add_mesh(b.build().expect("one box"))
        };
        let switch_levers = voyage
            .lights
            .switches
            .iter()
            .map(|s| {
                let out = Vec3::from(s.facing);
                let yaw = out.z.atan2(-out.x);
                let mut pivot = at(s.position);
                pivot.rotation = Quat::from_rotation_y(yaw);
                let name = format!("{} light switch", s.name);
                let pivot = scene.add_part(&name, ship, pivot, None);
                scene.add_part(&name, pivot, at((0.03, 0.0, 0.0)), Some(plate));
                scene.add_part(&name, pivot, Transform::IDENTITY, Some(lever))
            })
            .collect();

        // The crates and their straps.
        let size = Vec3::from(voyage.cargo.crate_size);
        let whole_crate = scene.add_mesh(cuboid(size, ramp("wood")));
        // A broken crate: collapsed into a low heap on the floor (the crate
        // part is centered half a crate up).
        let broken_crate = {
            let mut b = MeshBuilder::new();
            let height = size.y * 0.35;
            b.add_box(
                Vec3::new(0.0, (height - size.y) * 0.5, 0.0),
                Vec3::new(size.x * 1.1, height, size.z * 1.1),
                ramp("wood"),
            );
            scene.add_mesh(b.build().expect("one box"))
        };
        // Two straps, each its own part: one comes off first as a warning.
        let strap = scene.add_mesh(cuboid(
            Vec3::new(size.x + 0.04, size.y + 0.04, 0.08),
            ramp("canvas"),
        ));
        let crates = voyage
            .cargo
            .crates
            .iter()
            .map(|&(x, y, z)| {
                let c = scene.add_part(
                    "crate",
                    ship,
                    at((x, y + size.y * 0.5, z)),
                    Some(whole_crate),
                );
                let strap_at = |z: f32| {
                    Transform::from_translation(DVec3::new(0.0, 0.0, f64::from(z * size.z)))
                };
                let s = [-0.25, 0.25].map(|z| scene.add_part("strap", c, strap_at(z), Some(strap)));
                (c, s)
            })
            .collect::<Vec<_>>();

        Self {
            shown: vec![(true, 2); crates.len()],
            config,
            hour_hand,
            minute_hand,
            compass_needle,
            compass_lamp,
            lamp_off,
            lamp_on,
            lamp_lit: false,
            gauge_needle,
            switch_levers,
            crates,
            whole_crate,
            broken_crate,
            crate_states: Vec::new(),
        }
    }

    /// Follows the sim after a tick. Call before the scene's own tick, so
    /// the moves are interpolated like everything else.
    pub fn tick(&mut self, scene: &mut LookTest, status: &VoyageStatus, sim: &tcs_sim::Sim) {
        let world = scene.world_mut();
        let turn = |world: &mut engine_ecs::World, e: Entity, rotation: Quat| {
            if let Some(t) = world.get_mut::<Transform>(e) {
                t.rotation = rotation;
            }
        };
        // The clock face looks toward the bow: seen from the front, a turn
        // about +Z is clockwise.
        let hours = status.clock_hour as f32;
        let tau = std::f32::consts::TAU;
        turn(
            world,
            self.hour_hand,
            Quat::from_rotation_z((hours % 12.0) / 12.0 * tau),
        );
        turn(
            world,
            self.minute_hand,
            Quat::from_rotation_z(hours.fract() * tau),
        );
        // Positive error: the needle swings to port of the forward mark.
        let error = (status.compass_error_degrees * self.config.compass_needle_gain).to_radians();
        turn(world, self.compass_needle, Quat::from_rotation_y(error));
        // The lamp blinks while the drift needs attention.
        let attention = sim.voyage_config().compass.attention_degrees;
        let blink =
            (sim.elapsed_seconds() * f64::from(self.config.compass_lamp_blink_hz)).fract() < 0.5;
        let lit = status.compass_error_degrees.abs() >= attention && blink;
        if lit != self.lamp_lit {
            self.lamp_lit = lit;
            let mesh = if lit { self.lamp_on } else { self.lamp_off };
            world.insert(self.compass_lamp, MeshInstance { mesh });
        }
        // Each switch's lever: tilted up with its lights on, down with them off.
        let lights = sim.ship_lights();
        for (i, &lever) in self.switch_levers.iter().enumerate() {
            let tilt = if lights.is_on(i) {
                -SWITCH_TILT
            } else {
                SWITCH_TILT
            };
            turn(world, lever, Quat::from_rotation_z(tilt.to_radians()));
        }
        let sweep = self.config.gauge_sweep_degrees.to_radians();
        let angle = gauge_angle(status.boiler_pressure.clamp(0.0, 1.0), sweep);
        turn(
            world,
            self.gauge_needle,
            Quat::from_euler(EulerRot::XYZ, -angle, 0.0, 0.0),
        );

        sim.crate_states(&mut self.crate_states);
        let loose_below = sim.voyage_config().cargo.loose_below;
        let half_below = self.config.strap_half_below;
        for (i, (_, c)) in self.crate_states.iter().enumerate() {
            let Some(&(entity, straps)) = self.crates.get(i) else {
                break;
            };
            let on = straps_on(c, loose_below, half_below);
            let now = (c.intact, on);
            if self.shown[i] == now {
                continue;
            }
            self.shown[i] = now;
            let mesh = if now.0 {
                self.whole_crate
            } else {
                self.broken_crate
            };
            world.insert(entity, MeshInstance { mesh });
            for (k, &strap) in straps.iter().enumerate() {
                if (k as u8) < now.1 {
                    world.remove::<Hidden>(strap);
                } else {
                    world.insert(strap, Hidden);
                }
            }
        }
    }
}

/// How many of a crate's two straps are on: both while tight, one as a
/// warning once the lashing has worn below `half_below`, none once it is
/// loose (below `loose_below`) or broken.
fn straps_on(c: &Crate, loose_below: f32, half_below: f32) -> u8 {
    if !c.intact || c.lashing < loose_below {
        0
    } else if c.lashing < half_below {
        1
    } else {
        2
    }
}

/// The gauge needle's angle for `pressure`, clockwise as seen from the front
/// (the needle turns about -X by this): from
/// half the sweep one way (empty) to half the other way (the red line).
fn gauge_angle(pressure: f32, sweep: f32) -> f32 {
    -sweep * 0.5 + sweep * pressure
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use engine_assets::Assets;
    use engine_core::math::Vec3;
    use engine_render_api::{Camera, Look, LookConfig, RenderSnapshot, Renderer};
    use engine_render_soft::SoftRenderer;
    use tcs_sim::sea::{SeaStates, SeaStatesConfig};
    use tcs_sim::systems::{Boiler, Crate};
    use tcs_sim::{Sim, SimConfig};

    use super::*;
    use crate::look_test::LookTestConfig;

    #[test]
    fn one_strap_comes_off_before_the_crate_is_loose() {
        let config: InstrumentsConfig = load("instruments.ron");
        let voyage: VoyageConfig = load("voyage.ron");
        let (loose, half) = (voyage.cargo.loose_below, config.strap_half_below);
        assert!(half > loose && half < 1.0);
        let at = |lashing| Crate {
            lashing,
            ..Crate::default()
        };
        assert_eq!(straps_on(&at(1.0), loose, half), 2);
        assert_eq!(straps_on(&at(half - 0.01), loose, half), 1);
        assert_eq!(straps_on(&at(loose - 0.01), loose, half), 0);
        let broken = Crate {
            intact: false,
            ..Crate::default()
        };
        assert_eq!(straps_on(&broken, loose, half), 0);
    }

    fn config_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config")
    }

    fn load<T: serde::de::DeserializeOwned>(file: &str) -> T {
        engine_core::config::load_ron(&config_dir().join(file)).unwrap()
    }

    #[test]
    fn shipped_instruments_config_is_valid() {
        let _: InstrumentsConfig = load("instruments.ron");
    }

    /// Times the software renderer on the game's own scene from a few
    /// viewpoints, with the ship's faces whole and split into cells (D-107).
    /// Run in release, with the threads of the machine to compare against:
    /// `RAYON_NUM_THREADS=2 cargo test --release -p tcs-game time_views -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn time_views() {
        let look = Look::new(&load::<LookConfig>("look.ron")).unwrap();
        let ship: tcs_sim::ship::ShipConfig = load("ship.ron");
        let seas = SeaStates::new(&load::<SeaStatesConfig>("sea_states.ron")).unwrap();
        let mut sim = Sim::new(SimConfig {
            seas,
            ship: ship.clone(),
            player: load("player.ron"),
            voyage: load("voyage.ron"),
            skeletons: load("skeletons.ron"),
            weapons: load("weapons.ron"),
            cameras: load("cameras.ron"),
            jerry: load("jerry.ron"),
            seed: 5,
        })
        .unwrap();
        sim.tick(1.0 / 60.0);
        let views = [
            (
                "bridge",
                Vec3::new(0.0, 6.6, 15.5),
                Vec3::new(0.0, 4.0, -18.0),
            ),
            (
                "deck",
                Vec3::new(1.5, 3.6, 6.5),
                Vec3::new(-1.0, 2.0, -18.0),
            ),
            (
                "hold",
                Vec3::new(0.0, -0.2, -3.0),
                Vec3::new(0.0, -1.0, -18.0),
            ),
        ];
        let base: LookTestConfig = load("look_test.ron");
        for cell in [0.0, base.light_cell] {
            let config = LookTestConfig {
                light_cell: cell,
                ..base.clone()
            };
            let bake_config = config.bake.clone();
            let mut scene = LookTest::new(config, &look, &ship.layout, &sim.voyage_config().lights);
            let (bake, _) = crate::light::load_or_bake(
                Some(&config_dir().join("../assets")),
                &scene,
                &ship.layout,
                &sim.voyage_config().lights,
                cell,
                &bake_config,
            );
            scene.set_light_bake(bake);
            let mut instruments = Instruments::new(
                load("instruments.ron"),
                &mut scene,
                &look,
                sim.voyage_config(),
                sim.weapons_config(),
            );
            for _ in 0..2 {
                instruments.tick(&mut scene, &sim.voyage_status(), &sim);
                scene.tick(&crate::ship_pose(&sim), &crate::player_pose(&sim));
            }
            let mut renderer = SoftRenderer::new(&look, (320, 180));
            let mut snapshot = RenderSnapshot::default();
            for (name, eye, target) in views {
                snapshot.clear();
                let camera = view_camera(&sim, eye, target);
                scene.extract(
                    1.0,
                    sim.elapsed_seconds(),
                    sim.sea(),
                    Some(camera),
                    &mut snapshot,
                );
                let triangles: usize = snapshot
                    .draws
                    .iter()
                    .filter_map(|d| scene.meshes().get(d.mesh))
                    .map(|m| m.triangle_count())
                    .sum();
                for _ in 0..10 {
                    renderer.render(&snapshot, scene.meshes()).unwrap();
                }
                let frames = 200;
                let mut worst = 0.0f64;
                let start = std::time::Instant::now();
                for _ in 0..frames {
                    let t = std::time::Instant::now();
                    renderer.render(&snapshot, scene.meshes()).unwrap();
                    worst = worst.max(t.elapsed().as_secs_f64());
                }
                let average = start.elapsed().as_secs_f64() / f64::from(frames);
                eprintln!(
                    "cell {cell} m, {name}: {triangles} triangles drawn, {:.2} ms average, {:.2} ms worst",
                    average * 1000.0,
                    worst * 1000.0
                );
            }
        }
    }

    /// Renders the instruments from three viewpoints with the software
    /// renderer and writes BMPs, for looking at by eye. Run with
    /// `TCS_VIEWS_DIR=<folder> cargo test -p tcs-game render_views -- --ignored`.
    #[test]
    #[ignore]
    fn render_views() {
        let Some(out) = std::env::var_os("TCS_VIEWS_DIR") else {
            eprintln!("set TCS_VIEWS_DIR to write the views");
            return;
        };
        let look = Look::new(&load::<LookConfig>("look.ron")).unwrap();
        let ship: tcs_sim::ship::ShipConfig = load("ship.ron");
        let seas = SeaStates::new(&load::<SeaStatesConfig>("sea_states.ron")).unwrap();
        let mut sim = Sim::new(SimConfig {
            seas,
            ship: ship.clone(),
            player: load("player.ron"),
            voyage: load("voyage.ron"),
            skeletons: load("skeletons.ron"),
            weapons: load("weapons.ron"),
            cameras: load("cameras.ron"),
            jerry: load("jerry.ron"),
            seed: 5,
        })
        .unwrap();
        let scene_config: LookTestConfig = load("look_test.ron");
        let (cell, bake_config) = (scene_config.light_cell, scene_config.bake.clone());
        let mut scene = LookTest::new(
            scene_config,
            &look,
            &ship.layout,
            &sim.voyage_config().lights,
        );
        // The ship's baked light, as the game has it (D-109).
        let (bake, _) = crate::light::load_or_bake(
            Some(&config_dir().join("../assets")),
            &scene,
            &ship.layout,
            &sim.voyage_config().lights,
            cell,
            &bake_config,
        );
        scene.set_light_bake(bake);
        let mut instruments = Instruments::new(
            load("instruments.ron"),
            &mut scene,
            &look,
            sim.voyage_config(),
            sim.weapons_config(),
        );
        // Two and a half minutes in: the COMPASS(TM) has drifted, the clock
        // reads about 9:30 PM.
        for _ in 0..60 * 150 {
            sim.tick(1.0 / 60.0);
        }
        // A boiler problem well on its way, one crate broken, one loose.
        {
            let world = sim.world_mut();
            for (_, b) in world.query::<&mut Boiler>().iter() {
                b.fault = true;
                b.pressure = 0.85;
            }
            for (_, c) in world.query::<&mut tcs_sim::systems::Compass>().iter() {
                c.error_degrees = 15.0; // off course: the lamp is on
            }
            for (i, (_, c)) in world.query::<&mut Crate>().iter().enumerate() {
                match i {
                    0 => c.intact = false,
                    1 => c.lashing = 0.1,
                    4 => c.lashing = 0.5, // one strap off
                    _ => {}
                }
            }
        }
        // Three skeletons: one climbing the starboard hull, one walking aft
        // along the main deck, one hitting a crate in the hold.
        for _ in 0..3 {
            sim.push_command(tcs_sim::Command::SpawnSkeleton);
        }
        sim.tick(1.0 / 60.0);
        {
            use tcs_sim::skeleton::{Skeleton, SkeletonPhase};
            let poses = [
                (
                    SkeletonPhase::Climbing,
                    Vec3::new(5.25, 1.2, -5.0),
                    std::f32::consts::FRAC_PI_2,
                    0.6,
                    0.0,
                ),
                (
                    SkeletonPhase::Wandering,
                    Vec3::new(2.0, 2.0, -2.0),
                    std::f32::consts::PI,
                    0.3,
                    0.0,
                ),
                (
                    SkeletonPhase::Smashing,
                    Vec3::new(-2.35, -1.8, -14.5),
                    std::f32::consts::FRAC_PI_2,
                    0.0,
                    0.3,
                ),
            ];
            let world = sim.world_mut();
            let mut skeletons = world.query::<(&mut Skeleton, &mut engine_scene::Transform)>();
            for ((_, (sk, t)), (phase, at, yaw, walked, timer)) in skeletons.iter().zip(poses) {
                sk.phase = phase;
                sk.yaw = yaw;
                sk.walked = walked;
                sk.timer = timer;
                t.translation = at.as_dvec3();
            }
        }
        let mut figures = crate::skeletons::Skeletons::new(
            load("figures.ron"),
            &mut scene,
            &look,
            sim.skeleton_config().max_aboard,
        );
        // The cameras switched on (no one watching), the battery a bit over
        // half: the console screen glows and three charge lamps are lit.
        let mut camera_props =
            crate::cameras::CameraProps::new(sim.cameras_config(), &mut scene, &look);
        for (_, c) in sim
            .world_mut()
            .query::<&mut tcs_sim::cameras::CameraSystem>()
            .iter()
        {
            c.power = tcs_sim::cameras::Power::On;
            // And the electrics damaged: the panel lamp lit (D-088).
            c.damaged = true;
            c.charge = 0.6;
        }
        for _ in 0..2 {
            let status = sim.voyage_status();
            instruments.tick(&mut scene, &status, &sim);
            camera_props.tick(&mut scene, &sim);
            figures.tick(&mut scene, &sim);
            scene.tick(&crate::ship_pose(&sim), &crate::player_pose(&sim));
        }
        // Water dripping off the skeleton on the hull (D-112), falling for a
        // moment; two scene ticks so the drops aren't caught mid-blend.
        figures.drip_for(&mut scene, 1.0);
        for _ in 0..2 {
            scene.tick(&crate::ship_pose(&sim), &crate::player_pose(&sim));
        }
        eprintln!("{:?}", sim.voyage_status());

        let ship_pose = crate::ship_pose(&sim);
        let views = [
            (
                "bridge",
                Vec3::new(0.8, 6.6, 13.2),
                Vec3::new(-0.6, 6.3, 16.8),
            ),
            (
                "boiler",
                Vec3::new(3.2, 0.1, 8.0),
                Vec3::new(1.5, -0.1, 8.0),
            ),
            (
                "hold",
                Vec3::new(0.0, 0.6, -10.5),
                Vec3::new(0.0, -1.4, -15.0),
            ),
            ("deck", Vec3::new(-1.0, 6.6, 9.0), Vec3::new(2.5, 2.4, -4.0)),
            (
                "hull",
                Vec3::new(9.0, 3.0, -1.5),
                Vec3::new(5.25, 2.0, -5.0),
            ),
            (
                "console",
                Vec3::new(-2.4, 3.7, 14.2),
                Vec3::new(-4.3, 2.9, 12.8),
            ),
            (
                "panel",
                Vec3::new(1.5, 3.6, 12.0),
                Vec3::new(4.55, 3.3, 13.0),
            ),
            (
                "deck_camera",
                Vec3::new(2.0, 3.8, -13.5),
                Vec3::new(0.0, 3.4, -17.6),
            ),
        ];
        let mut renderer = SoftRenderer::new(&look, (320, 180));
        let mut snapshot = RenderSnapshot::default();
        for (name, eye, target) in views {
            let dir = (target - eye).normalize();
            let yaw = (-dir.x).atan2(-dir.z);
            let pitch = dir.y.asin();
            let rotation =
                ship_pose.rotation() * Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
            let camera = Camera {
                world_position: ship_pose.transform_point(eye.as_dvec3()),
                rotation,
                fov_y: 70f32.to_radians(),
                near: 0.05,
                far: 800.0,
            };
            snapshot.clear();
            scene.extract(
                1.0,
                sim.elapsed_seconds(),
                sim.sea(),
                Some(camera),
                &mut snapshot,
            );
            // The prompt as a player would see it: on the bridge holding E,
            // at the boiler facing the valve on a PlayStation pad.
            let prompt = crate::prompt::Prompt::new(load("ui.ron"), &look);
            let job = |job, holding, fraction| tcs_sim::interact::PlayerWork {
                job,
                target: engine_ecs::Entity::from_raw(1, 0),
                holding,
                fraction,
                hands_free: true,
            };
            use tcs_sim::interact::Job;
            match name {
                "bridge" => prompt.draw(
                    Some(job(Job::Calibrate, true, 0.6)),
                    "E",
                    "F",
                    &mut snapshot,
                ),
                "boiler" => prompt.draw(
                    Some(job(Job::TurnValve, false, 0.0)),
                    "□",
                    "LB",
                    &mut snapshot,
                ),
                _ => {}
            }
            renderer.render(&snapshot, scene.meshes()).unwrap();
            let path = Path::new(&out).join(format!("{name}.bmp"));
            write_bmp(&path, renderer.frame().0, &look, 2);
            eprintln!("wrote {}", path.display());
            // And with the ship's lights off: starlight alone (D-095).
            if matches!(name, "bridge" | "hold" | "deck" | "hull") {
                scene.set_lights(false);
                snapshot.clear();
                scene.extract(
                    1.0,
                    sim.elapsed_seconds(),
                    sim.sea(),
                    Some(camera),
                    &mut snapshot,
                );
                scene.set_lights(true);
                renderer.render(&snapshot, scene.meshes()).unwrap();
                let path = Path::new(&out).join(format!("{name}_dark.bmp"));
                write_bmp(&path, renderer.frame().0, &look, 2);
                eprintln!("wrote {}", path.display());
            }
        }
        // The camera feed (D-086): booting, then each camera (the deck one
        // on a PlayStation pad, the rest on a keyboard and mouse), with the
        // battery a little low on the last one.
        {
            use engine_platform::labels::{GamepadStyle, InputDevice};
            use tcs_sim::cameras::Power;
            let cameras = sim.cameras_config().clone();
            let mut feed_view = crate::cameras::Feed::new(load("ui.ron"), load("feed.ron"), &look);
            let bindings = crate::prompt::CameraBindings::new(&load("controls.ron"));
            let t = sim.elapsed_seconds();
            // (name, power, camera, charge, flip static, battery static)
            let shots = [
                ("feed_booting", Power::Booting, 0, 1.0, 0.0, 0.0),
                ("feed_deck", Power::On, 0, 0.8, 0.0, 0.0),
                ("feed_hold", Power::On, 1, 0.8, 0.0, 0.0),
                ("feed_boiler", Power::On, 2, 0.8, 0.0, 0.0),
                ("feed_mast", Power::On, 3, 0.15, 0.0, 0.25),
                // Just after flipping to the hold, and a second later.
                ("feed_hold_flip", Power::On, 1, 0.8, 1.0, 0.0),
                ("feed_hold_flip_half", Power::On, 1, 0.8, 0.5, 0.0),
                // The battery nearly flat, and flat.
                ("feed_mast_low", Power::On, 3, 0.04, 0.0, 0.8),
                ("feed_deck_dying", Power::On, 0, 0.0, 0.0, 1.0),
                // The electrics damaged mid-watch (D-088).
                ("feed_no_signal", Power::NoSignal, 1, 0.8, 0.0, 0.0),
            ];
            for (name, power, camera, charge, flip_noise, battery_noise) in shots {
                let feed = tcs_sim::CameraFeed {
                    power,
                    boot_fraction: 0.6,
                    camera,
                    position: Vec3::ZERO,
                    yaw: 0.0,
                    pitch: 0.0,
                    charge,
                    flip_noise,
                    battery_noise,
                };
                let device = if camera == 0 {
                    InputDevice::Gamepad(GamepadStyle::PlayStation)
                } else {
                    InputDevice::KeyboardMouse
                };
                snapshot.clear();
                feed_view.extract(
                    &feed,
                    &cameras,
                    &scene,
                    &ship_pose,
                    (1.0, t),
                    sim.sea(),
                    800.0,
                    &mut snapshot,
                );
                feed_view.draw(&feed, &cameras, &bindings, device, t, &mut snapshot);
                renderer.render(&snapshot, scene.meshes()).unwrap();
                let path = Path::new(&out).join(format!("{name}.bmp"));
                write_bmp(&path, renderer.frame().0, &look, 2);
                eprintln!("wrote {}", path.display());
            }
        }
        // Over the shoulder: the flintlock just fired at the skeleton on the
        // deck (recoil, flash, crosshair, readout); then the same view with
        // that skeleton half fallen apart.
        let ui: crate::prompt::UiConfig = load("ui.ron");
        let mut held = crate::held::Held::new(load("held.ron"), ui.clone(), &mut scene, &look);
        let mut arms = tcs_sim::weapons::Arms::at_dusk(sim.weapons_config());
        arms.drawn = true;
        held.tick(Some(arms), 1.0 / 60.0);
        arms.flintlock_loaded = false;
        arms.shots = 1;
        arms.pouch = 5;
        held.tick(Some(arms), 0.0);
        let eye = Vec3::new(2.0, 3.6, 3.0);
        let pitch = ((3.0f32 - 3.6) / 5.0).atan();
        let rotation = ship_pose.rotation() * Quat::from_rotation_x(pitch);
        let camera = Camera {
            world_position: ship_pose.transform_point(eye.as_dvec3()),
            rotation,
            fov_y: 70f32.to_radians(),
            near: 0.05,
            far: 800.0,
        };
        let (deck_roll, deck_pitch) = sim
            .world()
            .get::<tcs_sim::ship::ShipMotion>(sim.ship())
            .map_or((0.0, 0.0), |m| (m.roll, m.pitch));
        let aim = crate::held::Aim {
            ship: ship_pose.rotation(),
            deck_roll,
            deck_pitch,
            yaw: 0.0,
            pitch,
            time: sim.elapsed_seconds(),
            comfort: 1.0,
        };
        for name in ["aim", "felled"] {
            if name == "felled" {
                let world = sim.world_mut();
                let mut skeletons = world.query::<&mut tcs_sim::skeleton::Skeleton>();
                if let Some((_, sk)) = skeletons
                    .iter()
                    .find(|(_, sk)| sk.phase == tcs_sim::skeleton::SkeletonPhase::Wandering)
                {
                    sk.fell(1.0);
                }
                drop(skeletons);
                figures.tick(&mut scene, &sim);
                scene.tick(&crate::ship_pose(&sim), &crate::player_pose(&sim));
                figures.tick(&mut scene, &sim);
                scene.tick(&crate::ship_pose(&sim), &crate::player_pose(&sim));
                held.tick(Some(arms), 1.0);
            }
            snapshot.clear();
            scene.extract(
                1.0,
                sim.elapsed_seconds(),
                sim.sea(),
                Some(camera),
                &mut snapshot,
            );
            held.draw(
                &camera,
                &aim,
                sim.weapons_config(),
                0.0,
                1.0 / 60.0,
                &mut snapshot,
            );
            renderer.render(&snapshot, scene.meshes()).unwrap();
            let path = Path::new(&out).join(format!("{name}.bmp"));
            write_bmp(&path, renderer.frame().0, &look, 2);
            eprintln!("wrote {}", path.display());
        }
        // A skeleton winding up at the camera on the deck, just after a hit
        // (the red border); then blacked out.
        {
            let world = sim.world_mut();
            let mut skeletons = world.query::<(
                &mut tcs_sim::skeleton::Skeleton,
                &mut engine_scene::Transform,
            )>();
            if let Some((_, (sk, t))) = skeletons
                .iter()
                .find(|(_, (sk, _))| sk.phase == tcs_sim::skeleton::SkeletonPhase::Felled)
            {
                sk.phase = tcs_sim::skeleton::SkeletonPhase::Swinging;
                sk.timer = 0.15;
                sk.windup = 0.6;
                sk.yaw = std::f32::consts::PI;
                t.translation = DVec3::new(2.0, 2.0, 1.6);
            }
        }
        figures.tick(&mut scene, &sim);
        scene.tick(&crate::ship_pose(&sim), &crate::player_pose(&sim));
        figures.tick(&mut scene, &sim);
        scene.tick(&crate::ship_pose(&sim), &crate::player_pose(&sim));
        // Just aboard: still dripping on the deck (D-112).
        figures.drip_for(&mut scene, 1.0);
        for _ in 0..2 {
            scene.tick(&crate::ship_pose(&sim), &crate::player_pose(&sim));
        }
        let player: tcs_sim::player::PlayerConfig = load("player.ron");
        let mut hurt = crate::hurt::Hurt::new(load("ui.ron"), &look);
        let mut health = tcs_sim::health::Health::default();
        hurt.tick(Some(health), 0.1);
        health.hit(&player);
        hurt.tick(Some(health), 0.05);
        for name in ["swing", "blackout"] {
            if name == "blackout" {
                while !health.blacked_out() {
                    health.hit(&player);
                }
            }
            snapshot.clear();
            scene.extract(
                1.0,
                sim.elapsed_seconds(),
                sim.sea(),
                Some(camera),
                &mut snapshot,
            );
            if !hurt.draw(Some(health), &player, &mut snapshot) {
                held.draw(
                    &camera,
                    &aim,
                    sim.weapons_config(),
                    0.0,
                    1.0 / 60.0,
                    &mut snapshot,
                );
            }
            renderer.render(&snapshot, scene.meshes()).unwrap();
            let path = Path::new(&out).join(format!("{name}.bmp"));
            write_bmp(&path, renderer.frame().0, &look, 2);
            eprintln!("wrote {}", path.display());
        }
        // The delivery report after a failed delivery, ready to sail again
        // (the card covers the last view).
        let mut card = crate::report::Report::new(ui.clone(), &look);
        let report = tcs_sim::voyage::DeliveryReport {
            delivery: 2,
            crates_intact: 5,
            crates_total: 8,
            crates_required: 6,
        };
        card.tick(Some(report), false, ui.report_min_seconds);
        card.draw(Some(report), "E", &mut snapshot);
        renderer.render(&snapshot, scene.meshes()).unwrap();
        let path = Path::new(&out).join("report.bmp");
        write_bmp(&path, renderer.frame().0, &look, 2);
        eprintln!("wrote {}", path.display());

        // Jerry (D-096, passing by since D-103): 150 m off the bow with the
        // lights on and his head turned to the ship, and
        // coming in from 600 m in a storm with the lights out. And the light
        // switch on the bridge with its prompt.
        let mut jerry = crate::jerry::JerryFigure::new(sim.jerry_config(), &mut scene, &look);
        let shots = [
            (
                "jerry",
                "Moderate",
                true,
                tcs_sim::jerry::JerryPhase::Passing,
                150.0,
                0.5,
            ),
            (
                "jerry_storm_dark",
                "Storm",
                false,
                tcs_sim::jerry::JerryPhase::Passing,
                600.0,
                0.0,
            ),
            // His glow on the horizon as he first comes, 900 m out (D-102).
            (
                "jerry_far",
                "Moderate",
                false,
                tcs_sim::jerry::JerryPhase::Passing,
                900.0,
                0.0,
            ),
            (
                "jerry_far_calm",
                "Calm",
                false,
                tcs_sim::jerry::JerryPhase::Passing,
                900.0,
                0.0,
            ),
        ];
        for (name, sea, lights, phase, distance, suspicion) in shots {
            sim.push_command(tcs_sim::Command::SetSeaState(sea.into()));
            sim.push_command(tcs_sim::Command::SetLights(lights));
            sim.tick(1.0 / 60.0);
            for (_, j) in sim.world_mut().query::<&mut tcs_sim::jerry::Jerry>().iter() {
                j.phase = phase;
                j.bearing = 0.2;
                j.distance = distance;
                j.suspicion = suspicion;
                j.pass_bearing = 0.2;
                j.side = 1.0;
                // Past the glow's fade-in, well before its fade-out.
                j.phase_seconds = 90.0;
                j.timer = 10.0;
            }
            for _ in 0..2 {
                jerry.tick(&mut scene, &sim);
                scene.set_switches(sim.ship_lights().on);
                scene.tick(&crate::ship_pose(&sim), &crate::player_pose(&sim));
            }
            let at = sim.jerry().unwrap().position(sim.jerry_config());
            let camera = view_camera(&sim, Vec3::new(0.0, 6.6, 9.0), at);
            snapshot.clear();
            scene.extract(
                1.0,
                sim.elapsed_seconds(),
                sim.sea(),
                Some(camera),
                &mut snapshot,
            );
            renderer.render(&snapshot, scene.meshes()).unwrap();
            let path = Path::new(&out).join(format!("{name}.bmp"));
            write_bmp(&path, renderer.frame().0, &look, 2);
            eprintln!("wrote {}", path.display());
        }
        sim.push_command(tcs_sim::Command::SetSeaState("Moderate".into()));
        sim.push_command(tcs_sim::Command::SetLights(true));
        sim.tick(1.0 / 60.0);
        for _ in 0..2 {
            instruments.tick(&mut scene, &sim.voyage_status(), &sim);
            scene.set_switches(sim.ship_lights().on);
            scene.tick(&crate::ship_pose(&sim), &crate::player_pose(&sim));
        }
        // Both switches with their prompts: on the bridge, and below deck by
        // the aft hatch ladder (D-105).
        let views = [
            ("switch", 0u8, Vec3::new(1.6, 6.6, 13.8)),
            ("switch_below", 1, Vec3::new(-3.2, -0.2, 5.8)),
        ];
        for (name, index, eye) in views {
            let switch =
                Vec3::from(sim.voyage_config().lights.switches[usize::from(index)].position);
            let camera = view_camera(&sim, eye, switch);
            snapshot.clear();
            scene.extract(
                1.0,
                sim.elapsed_seconds(),
                sim.sea(),
                Some(camera),
                &mut snapshot,
            );
            crate::prompt::Prompt::new(load("ui.ron"), &look).draw(
                Some(tcs_sim::interact::PlayerWork {
                    job: tcs_sim::interact::Job::LightsOff { switch: index },
                    target: engine_ecs::Entity::from_raw(1, 0),
                    holding: false,
                    fraction: 0.0,
                    hands_free: true,
                }),
                "E",
                "F",
                &mut snapshot,
            );
            renderer.render(&snapshot, scene.meshes()).unwrap();
            let path = Path::new(&out).join(format!("{name}.bmp"));
            write_bmp(&path, renderer.frame().0, &look, 2);
            eprintln!("wrote {}", path.display());
        }
        let _ = Assets::<engine_assets::Mesh>::new();
    }

    /// A camera at `eye` looking at `target` (both ship space), on the ship
    /// as it is now.
    fn view_camera(sim: &Sim, eye: Vec3, target: Vec3) -> Camera {
        let ship_pose = crate::ship_pose(sim);
        let dir = (target - eye).normalize();
        let yaw = (-dir.x).atan2(-dir.z);
        let pitch = dir.y.asin();
        Camera {
            world_position: ship_pose.transform_point(eye.as_dvec3()),
            rotation: ship_pose.rotation()
                * Quat::from_rotation_y(yaw)
                * Quat::from_rotation_x(pitch),
            fov_y: 70f32.to_radians(),
            near: 0.05,
            far: 3000.0,
        }
    }

    fn write_bmp(path: &Path, frame: &[u8], look: &Look, scale: u32) {
        let (w0, h0) = (320u32, 180u32);
        let (w, h) = (w0 * scale, h0 * scale);
        let row_bytes = (w * 3).div_ceil(4) * 4;
        let pixel_bytes = row_bytes * h;
        let mut out = Vec::with_capacity(54 + pixel_bytes as usize);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(54 + pixel_bytes).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(w as i32).to_le_bytes());
        out.extend_from_slice(&(h as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&[0u8; 24]);
        for y in (0..h).rev() {
            let start = out.len();
            for x in 0..w {
                let index = frame[((y / scale) * w0 + x / scale) as usize];
                let [r, g, b] = look.palette()[usize::from(index)];
                out.extend_from_slice(&[b, g, r]);
            }
            out.resize(start + row_bytes as usize, 0);
        }
        std::fs::write(path, out).unwrap();
    }
}
