//! The Cursed Sea executable.

mod controls;
mod look_test;

use engine_app::{AppContext, AppInfo, Game};
use engine_assets::{Assets, Mesh};
use engine_core::math::{DVec3, Quat};
use engine_core::memory::{self, Category};
use engine_ecs::{Entity, World};
use engine_platform::{InputEvent, InputState, KeyCode};
use engine_render_api::{Camera, RenderSnapshot};
use engine_scene::{GlobalTransform, PreviousGlobalTransform};
use tcs_sim::player::PlayerConfig;
use tcs_sim::sea::{SeaStates, SeaStatesConfig};
use tcs_sim::ship::{ShipConfig, ShipMotionConfig};
use tcs_sim::{Command, Sim, SimConfig};

use crate::controls::{Look, ViewConfig};
use crate::look_test::{LookTest, LookTestConfig};

/// Developer keys that switch the sea state: the first, second, and third
/// state in `config/sea_states.ron` (Calm, Moderate, Storm).
const SEA_STATE_KEYS: [KeyCode; 3] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3];

/// Developer key: switch between the player's view and the overview camera.
const OVERVIEW_KEY: KeyCode = KeyCode::F3;

struct Tcs {
    sim: Sim,
    /// Length of the last sim tick, for interpolating time between ticks.
    last_dt: f64,
    scene: LookTest,
    view: ViewConfig,
    look: Look,
    /// The mouse is captured, so mouse motion looks around.
    mouse_look: bool,
    /// Showing the overview camera instead of the player's view.
    overview: bool,
}

impl Tcs {
    fn new(ctx: &AppContext) -> anyhow::Result<Self> {
        let _memory = memory::scope(Category::Sim);
        let seas: SeaStatesConfig = ctx.load_config("sea_states.ron")?;
        let seas = SeaStates::new(&seas)?;
        tracing::info!(sea_state = %seas.initial().name, "sea");
        let ship: ShipConfig = ctx.load_config("ship.ron")?;
        let player: PlayerConfig = ctx.load_config("player.ron")?;
        let view: ViewConfig = ctx.load_config("view.ron")?;
        let scene: LookTestConfig = ctx.load_config("look_test.ron")?;
        let mut scene = LookTest::new(scene, ctx.look(), &ship.layout);
        // The host picks the seed; a new one each run.
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        let sim = Sim::new(SimConfig {
            seas,
            ship,
            player,
            seed,
        })?;
        scene.tick(&ship_pose(&sim), &player_pose(&sim));
        Ok(Self {
            sim,
            last_dt: 0.0,
            scene,
            view,
            look: Look::default(),
            mouse_look: false,
            overview: false,
        })
    }

    /// The player's camera: at eye height, looking where the player looks,
    /// following `camera_tilt` of the ship's pitch and roll.
    fn first_person_camera(&self, alpha: f32) -> Option<Camera> {
        let world = self.sim.world();
        let player = self.sim.player(0)?;
        let body = interpolated(world, player, alpha)?;
        let eye = body.transform_point(DVec3::Y * f64::from(self.view.eye_height));
        let heading = world
            .get::<ShipMotionConfig>(self.sim.ship())
            .map_or(0.0, |c| c.heading_degrees.to_radians());
        // The player's own rotation is identity, so its world rotation is
        // the ship's.
        let level = Quat::from_rotation_y(heading);
        let deck = level.slerp(body.rotation(), self.view.camera_tilt.clamp(0.0, 1.0));
        let look = Quat::from_rotation_y(self.look.yaw) * Quat::from_rotation_x(self.look.pitch);
        Some(Camera {
            world_position: eye,
            rotation: deck * look,
            fov_y: self.view.fov_degrees.to_radians(),
            far: self.view.view_distance,
            ..Camera::default()
        })
    }
}

/// An entity's world transform `alpha` of the way from the previous tick.
fn interpolated(world: &World, entity: Entity, alpha: f32) -> Option<GlobalTransform> {
    let current = world.get::<GlobalTransform>(entity)?;
    let previous = world.get::<PreviousGlobalTransform>(entity)?;
    Some(current.interpolate_from(&previous.0, alpha))
}

/// The sim ship's world transform.
fn ship_pose(sim: &Sim) -> GlobalTransform {
    sim.world()
        .get::<GlobalTransform>(sim.ship())
        .map(|g| *g)
        .unwrap_or_default()
}

/// The sim player's world transform (feet).
fn player_pose(sim: &Sim) -> GlobalTransform {
    sim.player(0)
        .and_then(|p| sim.world().get::<GlobalTransform>(p).map(|g| *g))
        .unwrap_or_default()
}

impl Game for Tcs {
    fn tick(&mut self, dt: f64, input: &InputState) {
        self.look.gamepad(input, &self.view, dt as f32);
        let command = controls::player_command(input, self.look, &self.view, self.sim.ticks() + 1);
        self.sim.push_command(Command::Player(command));
        self.sim.tick(dt);
        self.scene
            .tick(&ship_pose(&self.sim), &player_pose(&self.sim));
        self.last_dt = dt;
    }

    fn input_event(&mut self, event: &InputEvent) {
        match *event {
            InputEvent::MouseMotion { delta } if self.mouse_look && !self.overview => {
                self.look.mouse(delta, &self.view);
            }
            InputEvent::Key {
                code,
                pressed: true,
                repeat: false,
            } => {
                if code == OVERVIEW_KEY {
                    self.overview = !self.overview;
                }
                if let Some(i) = SEA_STATE_KEYS.iter().position(|&k| k == code)
                    && let Some(state) = self.sim.sea_states().all().get(i)
                {
                    self.sim
                        .push_command(Command::SetSeaState(state.name.clone()));
                }
            }
            _ => {}
        }
    }

    fn extract(&mut self, alpha: f32, snapshot: &mut RenderSnapshot) {
        // Entities are drawn `alpha` of the way from the previous tick to the
        // latest one, so the sea and sky use that same moment.
        let t = self.sim.elapsed_seconds() - f64::from(1.0 - alpha) * self.last_dt;
        let camera = if self.overview {
            None
        } else {
            self.first_person_camera(alpha)
        };
        self.scene
            .extract(alpha, t, self.sim.sea(), camera, snapshot);
    }

    fn meshes(&self) -> &Assets<Mesh> {
        self.scene.meshes()
    }

    fn worlds(&mut self) -> Vec<(&'static str, &mut World)> {
        vec![
            ("sim", self.sim.world_mut()),
            ("scene", self.scene.world_mut()),
        ]
    }

    fn wants_cursor_capture(&self) -> bool {
        !self.overview
    }

    fn cursor_captured(&mut self, captured: bool) {
        self.mouse_look = captured;
    }
}

/// Counts game-owned memory by category for the inspector (developer builds
/// only, D-059).
#[cfg(feature = "dev-tools")]
#[global_allocator]
static ALLOC: memory::CountingAllocator = memory::CountingAllocator;

fn main() -> anyhow::Result<()> {
    let info = AppInfo {
        name: "TCS",
        title: "The Cursed Sea",
        version: env!("CARGO_PKG_VERSION"),
    };
    engine_app::run(info, Tcs::new)?;
    Ok(())
}
