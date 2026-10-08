//! The Cursed Sea executable.

mod audio;
mod controls;
mod look_test;

use engine_app::{AppContext, AppInfo, Game};
use engine_assets::{Assets, Mesh};
use engine_audio::{AudioSnapshot, Sound};
use engine_core::math::{DVec3, Quat, Vec2};
use engine_core::memory::{self, Category};
use engine_ecs::{Entity, World};
use engine_platform::{InputEvent, InputState, KeyCode};
use engine_render_api::{Camera, RenderSnapshot};
use engine_scene::{GlobalTransform, Name, PreviousGlobalTransform};
use tcs_sim::player::{PlayerConfig, PlayerState};
use tcs_sim::sea::{SeaStates, SeaStatesConfig};
use tcs_sim::ship::{ShipConfig, ShipMotion, ShipMotionConfig};
use tcs_sim::traversal::TraversalTimer;
use tcs_sim::voyage::VoyageConfig;
use tcs_sim::{Command, Sim, SimConfig};

use crate::audio::{AudioConfig, ShipAudio, ShipSounds};
use crate::controls::{Bob, Look, ViewConfig};
use crate::look_test::{LookTest, LookTestConfig};

/// Developer keys that switch the sea state: the first, second, and third
/// state in `config/sea_states.ron` (Calm, Moderate, Storm).
const SEA_STATE_KEYS: [KeyCode; 3] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3];

/// Developer key: switch between the player's view and the overview camera.
const OVERVIEW_KEY: KeyCode = KeyCode::F3;

/// Keys that step the comfort setting down and up, and by how much (until
/// an options menu exists).
const COMFORT_DOWN_KEY: KeyCode = KeyCode::BracketLeft;
const COMFORT_UP_KEY: KeyCode = KeyCode::BracketRight;
const COMFORT_STEP: f32 = 0.25;

struct Tcs {
    sim: Sim,
    /// Length of the last sim tick, for interpolating time between ticks.
    last_dt: f64,
    scene: LookTest,
    /// The scene entity holding the live `ViewConfig`.
    view_entity: Entity,
    /// The comfort value last sent to the sim (NaN: not yet sent).
    sent_comfort: f32,
    look: Look,
    bob: Bob,
    /// The mouse is captured, so mouse motion looks around.
    mouse_look: bool,
    /// The ship's sounds (presentation only).
    audio: ShipAudio,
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
        let voyage: VoyageConfig = ctx.load_config("voyage.ron")?;
        let view: ViewConfig = ctx.load_config("view.ron")?;
        let scene: LookTestConfig = ctx.load_config("look_test.ron")?;
        let audio: AudioConfig = ctx.load_config("audio.ron")?;
        let mut scene = LookTest::new(scene, ctx.look(), &ship.layout);
        // The host picks the seed; a new one each run.
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        let sim = Sim::new(SimConfig {
            seas,
            ship,
            player,
            voyage,
            seed,
        })?;
        scene.tick(&ship_pose(&sim), &player_pose(&sim));
        let audio = {
            let _memory = memory::scope(Category::Audio);
            ShipAudio::new(audio, ctx.assets_dir(), seed.rotate_left(17))
        };
        // The view settings live in the scene world, so the inspector can
        // tune them while playing.
        let world = scene.world_mut();
        let view_entity = world.spawn();
        world.insert(view_entity, Name::new("view"));
        world.insert(view_entity, view);
        Ok(Self {
            sim,
            last_dt: 0.0,
            scene,
            view_entity,
            sent_comfort: f32::NAN,
            look: Look::default(),
            bob: Bob::default(),
            mouse_look: false,
            overview: false,
            audio,
        })
    }

    /// The current view settings.
    fn view(&self) -> ViewConfig {
        self.scene
            .world()
            .get::<ViewConfig>(self.view_entity)
            .map(|v| *v)
            .unwrap_or_default()
    }

    /// Steps the comfort setting by `delta`, within 0 to 1.
    fn change_comfort(&mut self, delta: f32) {
        let world = self.scene.world_mut();
        if let Some(view) = world.get_mut::<ViewConfig>(self.view_entity) {
            view.comfort = (view.comfort + delta).clamp(0.0, 1.0);
            tracing::info!(
                comfort = format_args!("{:.0}%", view.comfort * 100.0),
                "comfort"
            );
        }
    }

    /// The player's camera: at eye height (plus head bob), looking where the
    /// player looks, following `camera_tilt` of the ship's pitch and roll,
    /// scaled by comfort.
    fn first_person_camera(&self, alpha: f32) -> Option<Camera> {
        let view = self.view();
        let world = self.sim.world();
        let player = self.sim.player(0)?;
        let body = interpolated(world, player, alpha)?;
        let eye_height = view.eye_height + self.bob.offset(alpha, &view);
        let eye = body.transform_point(DVec3::Y * f64::from(eye_height));
        let heading = world
            .get::<ShipMotionConfig>(self.sim.ship())
            .map_or(0.0, |c| c.heading_degrees.to_radians());
        // The player's own rotation is identity, so its world rotation is
        // the ship's.
        let level = Quat::from_rotation_y(heading);
        let tilt = (view.camera_tilt * view.comfort).clamp(0.0, 1.0);
        let deck = level.slerp(body.rotation(), tilt);
        let look = Quat::from_rotation_y(self.look.yaw) * Quat::from_rotation_x(self.look.pitch);
        Some(Camera {
            world_position: eye,
            rotation: deck * look,
            fov_y: view.fov_degrees.to_radians(),
            far: view.view_distance,
            ..Camera::default()
        })
    }

    /// Advances the head bob from the player's movement this tick.
    fn update_bob(&mut self, view: &ViewConfig, dt: f32) {
        let world = self.sim.world();
        let Some(player) = self.sim.player(0) else {
            return;
        };
        let (Some(state), Some(config)) = (
            world.get::<PlayerState>(player),
            world.get::<PlayerConfig>(player),
        ) else {
            return;
        };
        let speed = Vec2::new(state.velocity.x, state.velocity.z).length();
        let walking = state.grounded && !state.on_ladder;
        self.bob.tick(speed, walking, config.walk_speed, view, dt);
    }

    /// Lets the ship's sounds react to this tick's sim state.
    fn update_audio(&mut self, dt: f32) {
        let sim = &self.sim;
        let world = sim.world();
        let motion = world
            .get::<ShipMotion>(sim.ship())
            .map(|m| *m)
            .unwrap_or_default();
        let state = sim
            .player(0)
            .and_then(|p| world.get::<PlayerState>(p).map(|s| *s))
            .unwrap_or_default();
        let config = sim
            .player(0)
            .and_then(|p| {
                world
                    .get::<PlayerConfig>(p)
                    .map(|c| (c.walk_speed, c.run_speed))
            })
            .unwrap_or((3.0, 5.5));
        let now = ShipSounds {
            sea_state: &sim.sea().name,
            motion,
            velocity: state.velocity,
            on_ladder: state.on_ladder,
            grounded: state.grounded,
            walk_speed: config.0,
            run_speed: config.1,
        };
        self.audio.tick(&now, dt);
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
        let view = self.view();
        // The sim scales this player's stumbles by their comfort setting.
        if view.comfort != self.sent_comfort {
            self.sim.push_command(Command::SetPlayerComfort {
                player: 0,
                comfort: view.comfort,
            });
            self.sent_comfort = view.comfort;
        }
        self.look.gamepad(input, &view, dt as f32);
        let command = controls::player_command(input, self.look, &view, self.sim.ticks() + 1);
        self.sim.push_command(Command::Player(command));
        self.sim.tick(dt);
        self.scene
            .tick(&ship_pose(&self.sim), &player_pose(&self.sim));
        self.update_bob(&view, dt as f32);
        self.update_audio(dt as f32);
        self.last_dt = dt;
    }

    fn input_event(&mut self, event: &InputEvent) {
        match *event {
            InputEvent::MouseMotion { delta } if self.mouse_look && !self.overview => {
                self.look.mouse(delta, &self.view());
            }
            InputEvent::Key {
                code,
                pressed: true,
                repeat: false,
            } => {
                if code == OVERVIEW_KEY {
                    self.overview = !self.overview;
                    self.scene.show_body(self.overview);
                }
                if code == COMFORT_DOWN_KEY {
                    self.change_comfort(-COMFORT_STEP);
                }
                if code == COMFORT_UP_KEY {
                    self.change_comfort(COMFORT_STEP);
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

    fn audio(&mut self, snapshot: &mut AudioSnapshot) {
        self.audio.drain_into(snapshot);
    }

    fn sounds(&self) -> &Assets<Sound> {
        self.audio.sounds()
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

    fn debug_lines(&mut self, lines: &mut Vec<(&'static str, String)>) {
        let sim = &self.sim;
        lines.push(("sea state", sim.sea().name.clone()));
        lines.push(("sounds played", self.audio.played().to_string()));
        lines.push((
            "comfort",
            format!("{:.0}%  ([ and ] to change)", self.view().comfort * 100.0),
        ));
        let Some(player) = sim.player(0) else {
            return;
        };
        let world = sim.world();
        if let Some(state) = world.get::<PlayerState>(player) {
            let speed = Vec2::new(state.velocity.x, state.velocity.z).length();
            let what = if state.on_ladder {
                "on a ladder"
            } else if !state.grounded {
                "in the air"
            } else if state.stumble_left > 0.0 {
                "stumbling"
            } else {
                "on deck"
            };
            lines.push(("player", format!("{speed:.1} m/s, {what}")));
        }
        if let Some(config) = world.get::<PlayerConfig>(player) {
            lines.push((
                "walk / run",
                format!(
                    "{:.1} / {:.1} m/s (sim > player 0 > PlayerConfig)",
                    config.walk_speed, config.run_speed
                ),
            ));
        }
        if let Some(timer) = world.get::<TraversalTimer>(player) {
            let name = |i: u8| sim.marker_name(i).unwrap_or("?");
            if let Some((from, secs)) = timer.running(sim.elapsed_seconds()) {
                lines.push(("trip", format!("from {} {secs:.1} s", name(from))));
            }
            if let Some((from, to, secs)) = timer.last {
                lines.push((
                    "last trip",
                    format!("{} -> {}: {secs:.1} s", name(from), name(to)),
                ));
            }
        }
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
        config_dir: "config",
        assets_dir: "assets",
        version: env!("CARGO_PKG_VERSION"),
    };
    engine_app::run(info, Tcs::new)?;
    Ok(())
}
