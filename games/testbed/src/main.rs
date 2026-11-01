//! The testbed: a small second project on the engine with no TCS code
//! (handoff section 1, rule 2; Phase 1 item 9). If something here needs a
//! TCS crate, the engine has become TCS-shaped.
//!
//! A daytime scene in its own look: blocks orbit a pillar and spin, one
//! carries a moon (a child entity), and the camera circles. Game logic is
//! plain ECS systems with no separate sim crate, the opposite of TCS's
//! layout, and it starts on the forward render path. Every speed is in
//! seconds, so it runs the same at 30 and 60 ticks per second.

use bevy_reflect::Reflect;
use engine_app::{AppContext, AppInfo, Game};
use engine_assets::mesh::cuboid;
use engine_assets::{Assets, Mesh};
use engine_core::math::{DVec3, Mat4, Quat, Vec3};
use engine_core::memory::{self, Category};
use engine_ecs::World;
use engine_platform::InputState;
use engine_render_api::{
    Camera, DirectionalLight, DrawLight, Fog, Lighting, MeshInstance, RenderSnapshot,
    extract_meshes,
};
use engine_scene::{
    Name, PreviousGlobalTransform, Transform, TransformPropagation, insert_transform,
    record_previous_transforms, set_parent,
};
use serde::{Deserialize, Serialize};

/// `config/testbed.ron` (in `games/testbed/config`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct TestbedConfig {
    blocks: u32,
    orbit_radius: f32,
    orbit_height: f32,
    orbit_degrees_per_sec: f32,
    spin_degrees_per_sec: f32,
    camera_radius: f32,
    camera_height: f32,
    camera_degrees_per_sec: f32,
}

impl Default for TestbedConfig {
    fn default() -> Self {
        Self {
            blocks: 8,
            orbit_radius: 7.0,
            orbit_height: 1.5,
            orbit_degrees_per_sec: 20.0,
            spin_degrees_per_sec: 90.0,
            camera_radius: 18.0,
            camera_height: 9.0,
            camera_degrees_per_sec: 6.0,
        }
    }
}

/// Moves the entity around the world's vertical axis.
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
struct Orbit {
    radius: f32,
    height: f32,
    /// Radians per second.
    speed: f32,
    /// Where it is now, radians.
    angle: f32,
}

/// Turns the entity about its own vertical axis.
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
struct Spin {
    /// Radians per second.
    speed: f32,
}

struct Testbed {
    config: TestbedConfig,
    world: World,
    propagation: TransformPropagation,
    meshes: Assets<Mesh>,
    /// Seconds simulated, for the camera.
    time: f64,
    last_dt: f64,
    clear_color: u8,
}

impl Testbed {
    fn new(ctx: &AppContext) -> anyhow::Result<Self> {
        let config: TestbedConfig = ctx.load_config("testbed.ron")?;
        let look = ctx.look();
        let ramp = |name: &str| look.ramp_id(name).unwrap_or(0);
        let mut world = World::new();
        let mut meshes = Assets::new();
        let mut mesh = |m: Mesh| {
            let _memory = memory::scope(Category::Meshes);
            meshes.insert(m)
        };
        let spawn = |world: &mut World, name: &str, at: Vec3, mesh: engine_core::Handle<Mesh>| {
            let e = world.spawn();
            world.insert(e, Name::new(name));
            insert_transform(world, e, Transform::from_translation(at.as_dvec3()));
            world.insert(e, PreviousGlobalTransform::default());
            world.insert(e, MeshInstance { mesh });
            e
        };

        let ground = mesh(cuboid(Vec3::new(30.0, 0.2, 30.0), ramp("grass")));
        spawn(&mut world, "ground", Vec3::new(0.0, -0.1, 0.0), ground);
        let pillar = mesh(cuboid(Vec3::new(1.2, 4.0, 1.2), ramp("stone")));
        spawn(&mut world, "pillar", Vec3::new(0.0, 2.0, 0.0), pillar);

        let block = mesh(cuboid(Vec3::splat(1.2), ramp("clay")));
        let moon = mesh(cuboid(Vec3::splat(0.4), ramp("stone")));
        for i in 0..config.blocks {
            let angle = i as f32 / config.blocks.max(1) as f32 * std::f32::consts::TAU;
            let e = spawn(&mut world, &format!("block_{i}"), Vec3::ZERO, block);
            world.insert(
                e,
                Orbit {
                    radius: config.orbit_radius,
                    height: config.orbit_height,
                    speed: config.orbit_degrees_per_sec.to_radians(),
                    angle,
                },
            );
            world.insert(
                e,
                Spin {
                    speed: config.spin_degrees_per_sec.to_radians(),
                },
            );
            if i == 0 {
                // A moon in the block's local space: the block's spin
                // carries it around (the transform hierarchy at work).
                let m = spawn(&mut world, "moon", Vec3::new(1.6, 0.6, 0.0), moon);
                set_parent(&mut world, m, e).expect("freshly spawned entities");
            }
        }

        let mut testbed = Self {
            config,
            world,
            propagation: TransformPropagation::new(),
            meshes,
            time: 0.0,
            last_dt: 0.0,
            clear_color: if look.material_count() > 0 {
                look.ramp(ramp("sky"), 0).colors[0]
            } else {
                0
            },
        };
        testbed.step(0.0);
        record_previous_transforms(&testbed.world);
        Ok(testbed)
    }

    /// The systems, in order. `dt` in seconds.
    fn step(&mut self, dt: f32) {
        for (_, (orbit, transform)) in self.world.query::<(&mut Orbit, &mut Transform)>().iter() {
            orbit.angle = (orbit.angle + orbit.speed * dt).rem_euclid(std::f32::consts::TAU);
            let (sin, cos) = orbit.angle.sin_cos();
            transform.translation = DVec3::new(
                f64::from(cos * orbit.radius),
                f64::from(orbit.height),
                f64::from(sin * orbit.radius),
            );
        }
        for (_, (spin, transform)) in self.world.query::<(&Spin, &mut Transform)>().iter() {
            transform.rotation =
                (transform.rotation * Quat::from_rotation_y(spin.speed * dt)).normalize();
        }
        self.propagation.run(&self.world);
    }

    /// The camera circling the scene at time `t`, looking at its middle.
    fn camera(&self, t: f64) -> Camera {
        let c = &self.config;
        let angle = (t * f64::from(c.camera_degrees_per_sec.to_radians())) as f32;
        let eye = Vec3::new(
            angle.cos() * c.camera_radius,
            c.camera_height,
            angle.sin() * c.camera_radius,
        );
        let forward = (Vec3::new(0.0, 1.5, 0.0) - eye).normalize_or(Vec3::NEG_Z);
        let view = Mat4::look_to_rh(Vec3::ZERO, forward, Vec3::Y);
        let (_, rotation, _) = view.inverse().to_scale_rotation_translation();
        Camera {
            world_position: eye.as_dvec3(),
            rotation,
            fov_y: 60f32.to_radians(),
            far: 500.0,
            ..Camera::default()
        }
    }
}

impl Game for Testbed {
    fn tick(&mut self, dt: f64, _input: &InputState) {
        record_previous_transforms(&self.world);
        self.step(dt as f32);
        self.time += dt;
        self.last_dt = dt;
    }

    fn extract(&mut self, alpha: f32, snapshot: &mut RenderSnapshot) {
        let t = self.time - f64::from(1.0 - alpha) * self.last_dt;
        snapshot.camera = self.camera(t);
        snapshot.lighting = Lighting {
            ambient: 0.35,
            directional: Some(DirectionalLight {
                direction: Vec3::new(-0.4, -1.0, -0.3).normalize(),
                intensity: 0.9,
            }),
            tint: 0,
            channels: Default::default(),
        };
        snapshot.fog = Fog {
            start: 200.0,
            end: 400.0,
            color: self.clear_color,
        };
        snapshot.clear_color = self.clear_color;
        extract_meshes(
            &self.world,
            alpha,
            snapshot.camera.world_position,
            DrawLight::NONE,
            snapshot,
        );
    }

    fn meshes(&self) -> &Assets<Mesh> {
        &self.meshes
    }

    fn worlds(&mut self) -> Vec<(&'static str, &mut World)> {
        vec![("testbed", &mut self.world)]
    }
}

#[cfg(feature = "dev-tools")]
#[global_allocator]
static ALLOC: memory::CountingAllocator = memory::CountingAllocator;

fn main() -> anyhow::Result<()> {
    let info = AppInfo {
        name: "Testbed",
        title: "Engine Testbed",
        version: env!("CARGO_PKG_VERSION"),
        config_dir: "games/testbed/config",
        assets_dir: "games/testbed/assets",
    };
    engine_app::run(info, Testbed::new)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_ecs::Entity;
    use engine_render_api::Look;

    fn config_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("config")
    }

    #[test]
    fn shipped_configs_are_valid() {
        let config: TestbedConfig =
            engine_core::config::load_ron(&config_dir().join("testbed.ron")).unwrap();
        assert_eq!(config, TestbedConfig::default());
        let look: engine_render_api::LookConfig =
            engine_core::config::load_ron(&config_dir().join("look.ron")).unwrap();
        let look = Look::new(&look).unwrap();
        for ramp in ["sky", "grass", "clay", "stone"] {
            assert!(look.ramp_id(ramp).is_some(), "{ramp}");
        }
        let app: engine_app::AppConfig =
            engine_core::config::load_ron(&config_dir().join("app.ron")).unwrap();
        assert_eq!(app.render.path, "forward");
    }

    fn orbit(e: Entity, world: &World) -> (f32, Quat) {
        let o = world.get::<Orbit>(e).map(|o| o.angle).unwrap();
        let r = world.get::<Transform>(e).map(|t| t.rotation).unwrap();
        (o, r)
    }

    #[test]
    fn same_motion_at_30_and_60_hz() {
        let run = |hz: u32| {
            let mut world = World::new();
            let e = world.spawn();
            insert_transform(&mut world, e, Transform::IDENTITY);
            world.insert(
                e,
                Orbit {
                    radius: 5.0,
                    height: 1.0,
                    speed: 0.5,
                    angle: 0.0,
                },
            );
            world.insert(e, Spin { speed: 2.0 });
            let mut testbed = Testbed {
                config: TestbedConfig::default(),
                world,
                propagation: TransformPropagation::new(),
                meshes: Assets::new(),
                time: 0.0,
                last_dt: 0.0,
                clear_color: 0,
            };
            for _ in 0..hz * 4 {
                testbed.tick(1.0 / f64::from(hz), &InputState::default());
            }
            orbit(e, &testbed.world)
        };
        let ((a30, r30), (a60, r60)) = (run(30), run(60));
        assert!((a30 - a60).abs() < 1e-4, "{a30} vs {a60}");
        assert!(r30.angle_between(r60) < 1e-3);
    }
}
