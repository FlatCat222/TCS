//! A temporary scene for judging the retro look in 3D (feel question 1),
//! until the greybox ship replaces it (Phase 1 item 8). The real sea from the
//! simulation, a fixed camera, and a rolling box ship; no controller.
//!
//! The ship and camera are ECS entities (a ship root with one child per
//! part), so the inspector shows and edits them live. The roll is a
//! presentation stand-in for real ship motion, not sim state.

use bevy_reflect::Reflect;
use engine_assets::mesh::cuboid;
use engine_assets::{Assets, Mesh};
use engine_core::Handle;
use engine_core::math::{Mat4, Quat, Vec3};
use engine_core::memory::{self, Category};
use engine_ecs::{Entity, World};
use engine_render_api::{
    Camera, DirectionalLight, DrawItem, Fog, Lighting, Look, RenderSnapshot, Sky, Stars, Water,
};
use engine_scene::{
    GlobalTransform, Name, PreviousGlobalTransform, Transform, TransformPropagation,
    insert_transform, record_previous_transforms, set_parent,
};
use serde::{Deserialize, Serialize};
use tcs_sim::sea::SeaState;

/// `config/look_test.ron`. Fog distances come from the sea state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LookTestConfig {
    pub camera_position: (f32, f32, f32),
    pub camera_target: (f32, f32, f32),
    pub fov_degrees: f32,
    /// How far the camera can see at all, in meters (beyond the fog).
    pub view_distance: f32,
    pub fog_color: String,
    pub sky_color: String,
    pub ambient: f32,
    pub moon_direction: (f32, f32, f32),
    pub moon_intensity: f32,
    pub roll_degrees: f32,
    pub roll_period_secs: f32,
    /// The sky ramp spans this many degrees above the horizon.
    pub sky_gradient_degrees: f32,
    pub star_count: u32,
    pub star_seed: u32,
    pub star_min_elevation_degrees: f32,
    /// Average twinkles per second.
    pub star_twinkle_hz: f32,
}

impl Default for LookTestConfig {
    fn default() -> Self {
        Self {
            camera_position: (-14.0, 7.0, 22.0),
            camera_target: (0.0, 2.0, -4.0),
            fov_degrees: 70.0,
            view_distance: 3000.0,
            fog_color: "141a26".into(),
            sky_color: "0b0c10".into(),
            ambient: 0.15,
            moon_direction: (0.4, -1.0, 0.6),
            moon_intensity: 0.6,
            roll_degrees: 6.0,
            roll_period_secs: 9.0,
            sky_gradient_degrees: 35.0,
            star_count: 450,
            star_seed: 2026,
            star_min_elevation_degrees: 4.0,
            star_twinkle_hz: 0.6,
        }
    }
}

/// Draws a mesh at the entity's world transform.
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub struct MeshInstance {
    pub mesh: Handle<Mesh>,
}

/// Rolls the entity side to side about its forward (Z) axis. A stand-in for
/// real ship motion until the greybox samples the sea.
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub struct Roll {
    /// Peak angle.
    pub degrees: f32,
    /// Seconds per full roll.
    pub period_secs: f32,
}

/// The camera's lens.
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub struct Lens {
    pub fov_degrees: f32,
    /// How far the camera can see at all, in meters (beyond the fog).
    pub view_distance: f32,
}

pub struct LookTest {
    config: LookTestConfig,
    world: World,
    propagation: TransformPropagation,
    camera: Entity,
    meshes: Assets<Mesh>,
    sea_ramp: u8,
    sky_ramp: u8,
    star_ramp: u8,
    fog_color: u8,
    sky_color: u8,
}

impl LookTest {
    pub fn new(config: LookTestConfig, look: &Look) -> Self {
        // Fall back to the first ramp when a name is missing (for example
        // with the built-in grey look), rather than failing.
        let ramp = |name: &str| look.ramp_id(name).unwrap_or(0);
        let color = |hex: &str| palette_index(look, hex);

        let mut world = World::new();
        let mut meshes = Assets::new();

        let camera = spawn(&mut world, "camera", camera_transform(&config));
        world.insert(
            camera,
            Lens {
                fov_degrees: config.fov_degrees,
                view_distance: config.view_distance,
            },
        );

        let ship = spawn(&mut world, "ship", Transform::IDENTITY);
        world.insert(
            ship,
            Roll {
                degrees: config.roll_degrees,
                period_secs: config.roll_period_secs,
            },
        );
        let parts = [
            ("hull", (10.0, 6.0, 40.0), "wood", (0.0, 1.0, 0.0)),
            ("cabin", (8.0, 3.0, 9.0), "canvas", (0.0, 5.5, 12.0)),
            ("mast", (0.8, 18.0, 0.8), "wood", (0.0, 13.0, -4.0)),
            ("yard", (9.0, 0.5, 0.5), "wood", (0.0, 15.0, -4.0)),
            ("lantern", (0.6, 0.8, 0.6), "lantern", (4.2, 5.2, -16.0)),
            ("crate", (1.2, 1.2, 1.2), "iron", (-3.0, 4.6, -10.0)),
        ];
        for (name, size, material, offset) in parts {
            let offset = Vec3::from(offset).as_dvec3();
            let part = spawn(&mut world, name, Transform::from_translation(offset));
            let mesh = {
                let _memory = memory::scope(Category::Meshes);
                meshes.insert(cuboid(Vec3::from(size), ramp(material)))
            };
            world.insert(part, MeshInstance { mesh });
            set_parent(&mut world, part, ship).expect("freshly spawned entities");
        }

        let mut propagation = TransformPropagation::new();
        propagation.run(&world);
        record_previous_transforms(&world);

        Self {
            sea_ramp: ramp("sea"),
            sky_ramp: ramp("sky"),
            star_ramp: ramp("stars"),
            fog_color: color(&config.fog_color),
            sky_color: color(&config.sky_color),
            config,
            world,
            propagation,
            camera,
            meshes,
        }
    }

    pub fn meshes(&self) -> &Assets<Mesh> {
        &self.meshes
    }

    /// The scene's entities (for the inspector).
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    /// Advances the scene to sim time `t` seconds. Call once per sim tick.
    pub fn tick(&mut self, t: f64) {
        record_previous_transforms(&self.world);
        for (_, (transform, roll)) in self.world.query::<(&mut Transform, &Roll)>().iter() {
            let period = f64::from(roll.period_secs.max(0.1));
            let phase = (t / period * std::f64::consts::TAU).sin() as f32;
            transform.rotation = Quat::from_rotation_z(roll.degrees.to_radians() * phase);
        }
        self.propagation.run(&self.world);
    }

    /// Fills the snapshot. `alpha` blends between the last two ticks; `t`
    /// is the matching (interpolated) sim time in seconds, for the sea and
    /// stars; `sea` is the current sea state.
    pub fn extract(&self, alpha: f32, t: f64, sea: &SeaState, snapshot: &mut RenderSnapshot) {
        let c = &self.config;
        let at = |e: Entity| -> Option<GlobalTransform> {
            let current = self.world.get::<GlobalTransform>(e)?;
            let previous = self.world.get::<PreviousGlobalTransform>(e)?;
            Some(current.interpolate_from(&previous.0, alpha))
        };
        let camera = at(self.camera).unwrap_or_default();
        let lens = self.world.get::<Lens>(self.camera).map(|l| *l);
        let lens = lens.unwrap_or(Lens {
            fov_degrees: c.fov_degrees,
            view_distance: c.view_distance,
        });
        let eye = camera.translation();

        snapshot.camera = Camera {
            world_position: eye,
            rotation: camera.rotation(),
            fov_y: lens.fov_degrees.to_radians(),
            far: lens.view_distance,
            ..Camera::default()
        };
        snapshot.lighting = Lighting {
            ambient: c.ambient,
            directional: Some(DirectionalLight {
                direction: Vec3::from(c.moon_direction).normalize_or(Vec3::NEG_Y),
                intensity: c.moon_intensity,
            }),
        };
        snapshot.fog = Fog {
            start: sea.fog_start,
            end: sea.fog_end,
            color: self.fog_color,
        };
        snapshot.clear_color = self.sky_color;
        snapshot.water = Some(Water {
            center: eye,
            waves: sea.waves,
            time: t,
            ramp: self.sea_ramp,
        });
        snapshot.sky = Some(Sky {
            ramp: self.sky_ramp,
            gradient_degrees: c.sky_gradient_degrees,
            haze: sea.sky_haze,
            stars: Some(Stars {
                ramp: self.star_ramp,
                count: c.star_count,
                seed: c.star_seed,
                min_elevation_degrees: c.star_min_elevation_degrees,
                visibility: sea.star_visibility,
                twinkle_hz: c.star_twinkle_hz,
                time: t,
            }),
        });

        // Camera-relative placement (D-004).
        let mut draws = self
            .world
            .query::<(&MeshInstance, &GlobalTransform, &PreviousGlobalTransform)>();
        for (_, (instance, current, previous)) in draws.iter() {
            snapshot.draws.push(DrawItem {
                mesh: instance.mesh,
                model: current
                    .interpolate_from(&previous.0, alpha)
                    .relative_matrix(eye),
            });
        }
    }
}

/// Spawns a named entity with a transform and the previous-tick transform
/// used for interpolation.
fn spawn(world: &mut World, name: &str, transform: Transform) -> Entity {
    let e = world.spawn();
    world.insert(e, Name::new(name));
    insert_transform(world, e, transform);
    world.insert(e, PreviousGlobalTransform(GlobalTransform(transform)));
    e
}

/// The fixed camera: at `camera_position`, looking at `camera_target`.
fn camera_transform(c: &LookTestConfig) -> Transform {
    let eye = Vec3::from(c.camera_position);
    let forward = (Vec3::from(c.camera_target) - eye).normalize_or(Vec3::NEG_Z);
    let view = Mat4::look_to_rh(Vec3::ZERO, forward, Vec3::Y);
    let (_, rotation, _) = view.inverse().to_scale_rotation_translation();
    Transform::from_translation(eye.as_dvec3()).with_rotation(rotation)
}

/// Palette index of a `"rrggbb"` color, or 0 if it is not in the palette.
fn palette_index(look: &Look, hex: &str) -> u8 {
    let parse = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    let rgb = [parse(0), parse(2), parse(4)];
    look.palette().iter().position(|&c| c == rgb).unwrap_or(0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_look_test_config_is_valid() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/look_test.ron");
        let _: LookTestConfig = engine_core::config::load_ron(&path).unwrap();
    }

    /// Handoff section 13: no per-frame heap allocations in the sim or render
    /// extraction. Uses the real counting allocator (installed by `main.rs`
    /// in dev-tools builds), counting this thread's allocations under a
    /// category nothing else uses, so tests on other threads don't interfere.
    #[cfg(feature = "dev-tools")]
    #[test]
    fn ticks_and_extraction_do_not_allocate_after_warm_up() {
        use engine_render_api::LookConfig;
        use tcs_sim::sea::{SeaStates, SeaStatesConfig};

        let look = Look::new(&LookConfig::fallback()).unwrap();
        let mut scene = LookTest::new(LookTestConfig::default(), &look);
        let seas = SeaStates::new(&SeaStatesConfig::default()).unwrap();
        let mut snapshot = RenderSnapshot::default();
        let mut frame = |scene: &mut LookTest, i: u32| {
            let t = f64::from(i) / 60.0;
            scene.tick(t);
            snapshot.clear();
            scene.extract(0.5, t, seas.initial(), &mut snapshot);
        };
        for i in 0..10 {
            frame(&mut scene, i);
        }

        let counted = || memory::snapshot().unwrap().get(Category::Audio).allocations;
        let _audio = memory::scope(Category::Audio);
        let before = counted();
        for i in 10..250 {
            frame(&mut scene, i);
        }
        assert_eq!(counted() - before, 0, "allocations in tick or extract");
    }

    #[test]
    fn scene_is_entities_and_the_roll_moves_the_parts() {
        use engine_render_api::LookConfig;
        use tcs_sim::sea::{SeaStates, SeaStatesConfig};

        let look = Look::new(&LookConfig::fallback()).unwrap();
        let mut scene = LookTest::new(LookTestConfig::default(), &look);
        let seas = SeaStates::new(&SeaStatesConfig::default()).unwrap();
        let sea = seas.initial();

        // Camera, ship, and six parts, all named.
        assert_eq!(scene.world.entity_count(), 8);
        assert_eq!(scene.world.query::<&Name>().iter().count(), 8);

        let mut snapshot = RenderSnapshot::default();
        let hull_corner = |snapshot: &RenderSnapshot| {
            snapshot.draws[0]
                .model
                .transform_point3(Vec3::new(5.0, 3.0, 0.0))
        };
        scene.extract(1.0, 0.0, sea, &mut snapshot);
        assert_eq!(snapshot.draws.len(), 6);
        let at_rest = hull_corner(&snapshot);

        // A quarter roll period later the ship is at its peak angle.
        scene.tick(f64::from(LookTestConfig::default().roll_period_secs) / 4.0);
        snapshot.clear();
        scene.extract(1.0, 0.0, sea, &mut snapshot);
        let rolled = hull_corner(&snapshot);
        assert!(at_rest.distance(rolled) > 0.5, "{at_rest} vs {rolled}");

        // Halfway between the ticks is halfway along the arc.
        snapshot.clear();
        scene.extract(0.5, 0.0, sea, &mut snapshot);
        let half = hull_corner(&snapshot);
        let (d0, d1) = (at_rest.distance(half), rolled.distance(half));
        assert!((d0 - d1).abs() < 0.05, "{d0} vs {d1}");
    }
}
