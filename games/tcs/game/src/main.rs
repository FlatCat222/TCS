//! The Cursed Sea executable.

mod audio;
mod cameras;
mod controls;
mod held;
mod hurt;
mod instruments;
mod jerry;
mod light;
mod look_test;
mod prompt;
mod report;
mod skeletons;

use engine_app::{AppContext, AppInfo, Game};
use engine_assets::{Assets, Mesh};
use engine_audio::{AudioSnapshot, Sound};
use engine_core::math::{DVec3, Quat, Vec2};
use engine_core::memory::{self, Category};
use engine_ecs::{Entity, World};
use engine_platform::{InputEvent, InputState, KeyCode};
use engine_render_api::{Camera, RenderSnapshot};
use engine_scene::{GlobalTransform, Name, PreviousGlobalTransform};
use tcs_sim::cameras::CamerasConfig;
use tcs_sim::jerry::JerryConfig;
use tcs_sim::player::{PlayerConfig, PlayerState};
use tcs_sim::sea::{SeaStates, SeaStatesConfig};
use tcs_sim::ship::{ShipConfig, ShipMotion, ShipMotionConfig};
use tcs_sim::skeleton::SkeletonConfig;
use tcs_sim::traversal::TraversalTimer;
use tcs_sim::voyage::VoyageConfig;
use tcs_sim::weapons::WeaponsConfig;
use tcs_sim::{Command, Sim, SimConfig};

use crate::audio::{AudioConfig, ShipAudio, ShipSounds};
use crate::cameras::{CameraProps, Feed, FeedConfig};
use crate::controls::{Bob, Look, ViewConfig};
use crate::held::{Aim, Held, HeldConfig};
use crate::hurt::Hurt;
use crate::instruments::{Instruments, InstrumentsConfig};
use crate::jerry::JerryFigure;
use crate::look_test::{LookTest, LookTestConfig};
use crate::prompt::{
    CameraBindings, ControlsConfig, InteractBinding, Prompt, UiConfig, WeaponBindings,
};
use crate::report::Report;
use crate::skeletons::{FiguresConfig, Skeletons};

/// Developer keys that switch the sea state: the first, second, and third
/// state in `config/sea_states.ron` (Calm, Moderate, Storm).
const SEA_STATE_KEYS: [KeyCode; 3] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3];

/// Developer key: switch between the player's view and the overview camera.
const OVERVIEW_KEY: KeyCode = KeyCode::F3;

/// Developer key: start a boiler problem now, to test it without waiting
/// for the director (developer builds only).
#[cfg(feature = "dev-tools")]
const BOILER_PROBLEM_KEY: KeyCode = KeyCode::F4;

/// Developer key: a skeleton starts climbing the hull now (developer builds
/// only).
#[cfg(feature = "dev-tools")]
const SKELETON_KEY: KeyCode = KeyCode::F5;

/// Developer key: damage the electrics now (developer builds only).
#[cfg(feature = "dev-tools")]
const ELECTRICS_KEY: KeyCode = KeyCode::F6;

/// Developer key: Jerry shows on the horizon now (developer builds only).
#[cfg(feature = "dev-tools")]
const JERRY_KEY: KeyCode = KeyCode::F7;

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
    /// The bridge clock, gauges, and crates as drawn (presentation only).
    instruments: Instruments,
    /// The camera console, panel, and cameras in the world.
    camera_props: CameraProps,
    /// The camera feed while the player watches, and its bindings.
    feed: Feed,
    camera_bindings: CameraBindings,
    /// The skeletons as drawn (presentation only).
    skeletons: Skeletons,
    /// Jerry as drawn (presentation only).
    jerry: JerryFigure,
    /// The interact prompt and progress bar, and the binding it names.
    prompt: Prompt,
    interact: InteractBinding,
    weapons: WeaponBindings,
    /// The weapon in hand, the crosshair, and the readout.
    held: Held,
    /// Hits, the warning border, and the blackout card.
    hurt: Hurt,
    /// The delivery report on arrival.
    report: Report,
    /// The device the player used last (the prompt names its button).
    /// Where the ship's light bake came from (the inspector shows it).
    light_source: light::BakeSource,
    device: engine_platform::labels::InputDevice,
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
        let skeletons: SkeletonConfig = ctx.load_config("skeletons.ron")?;
        let weapons: WeaponsConfig = ctx.load_config("weapons.ron")?;
        let cameras: CamerasConfig = ctx.load_config("cameras.ron")?;
        let jerry: JerryConfig = ctx.load_config("jerry.ron")?;
        let view: ViewConfig = ctx.load_config("view.ron")?;
        let scene: LookTestConfig = ctx.load_config("look_test.ron")?;
        let audio: AudioConfig = ctx.load_config("audio.ron")?;
        let instruments: InstrumentsConfig = ctx.load_config("instruments.ron")?;
        let figures: FiguresConfig = ctx.load_config("figures.ron")?;
        let held: HeldConfig = ctx.load_config("held.ron")?;
        let ui: UiConfig = ctx.load_config("ui.ron")?;
        let controls: ControlsConfig = ctx.load_config("controls.ron")?;
        let feed: FeedConfig = ctx.load_config("feed.ron")?;
        let (light_cell, bake_config) = (scene.light_cell, scene.bake.clone());
        let layout = ship.layout.clone();
        let mut scene = LookTest::new(scene, ctx.look(), &ship.layout, &voyage.lights);
        // The host picks the seed; a new one each run.
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        let sim = Sim::new(SimConfig {
            seas,
            ship,
            player,
            voyage,
            skeletons,
            weapons,
            cameras,
            jerry,
            seed,
        })?;
        let instruments = Instruments::new(
            instruments,
            &mut scene,
            ctx.look(),
            sim.voyage_config(),
            sim.weapons_config(),
        );
        let camera_props = CameraProps::new(sim.cameras_config(), &mut scene, ctx.look());
        let held = Held::new(held, ui.clone(), &mut scene, ctx.look());
        let skeletons = Skeletons::new(
            figures,
            &mut scene,
            ctx.look(),
            sim.skeleton_config().max_aboard,
        );
        let jerry = JerryFigure::new(sim.jerry_config(), &mut scene, ctx.look());
        // The ship's baked light: shipped, or baked now if stale (D-108).
        let (bake, light_source) = light::load_or_bake(
            ctx.assets_dir(),
            &scene,
            &layout,
            &sim.voyage_config().lights,
            light_cell,
            &bake_config,
        );
        scene.set_light_bake(bake);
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
            instruments,
            camera_props,
            skeletons,
            jerry,
            hurt: Hurt::new(ui.clone(), ctx.look()),
            report: Report::new(ui.clone(), ctx.look()),
            feed: Feed::new(ui.clone(), feed, ctx.look()),
            prompt: Prompt::new(ui, ctx.look()),
            interact: InteractBinding::new(&controls),
            weapons: WeaponBindings::new(&controls),
            camera_bindings: CameraBindings::new(&controls),
            held,
            light_source,
            device: Default::default(),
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

    /// The player's aim `alpha` of the way into the tick (at sim time `t`), as
    /// the sim works it out (for the weapon and crosshair).
    fn aim(&self, alpha: f32, t: f64) -> Aim {
        let world = self.sim.world();
        let ship =
            interpolated(world, self.sim.ship(), alpha).map_or(Quat::IDENTITY, |g| g.rotation());
        let (deck_roll, deck_pitch) = world
            .get::<ShipMotion>(self.sim.ship())
            .map_or((0.0, 0.0), |m| (m.roll, m.pitch));
        Aim {
            ship,
            deck_roll,
            deck_pitch,
            yaw: self.look.yaw,
            pitch: self.look.pitch,
            time: t,
            comfort: self.view().comfort,
        }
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
            voyage: sim.voyage_status(),
            normal_pressure: sim.voyage_config().boiler.normal_pressure,
            work: sim.player_work(0),
            arms: sim.arms(0),
            health: sim.health(0),
            feed: sim.camera_feed(0),
            jerry: sim.jerry().map(|j| crate::audio::JerryHeard {
                phase: j.phase,
                mood: j.mood(sim.jerry_config()),
                distance: j.distance,
                visits: j.visits,
                breaths: j.breaths,
            }),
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
        self.device = input.last_device();
        // On arrival: a fresh press of interact, once the report has been
        // up a moment, sails again.
        let interact_down =
            input.key_down(self.interact.key) || input.gamepad_down(self.interact.button);
        if self
            .report
            .tick(self.sim.delivery_report(), interact_down, dt as f32)
        {
            self.sim.push_command(Command::SailAgain);
        }
        let command = controls::player_command(
            input,
            self.look,
            &view,
            self.sim.ticks() + 1,
            crate::prompt::Bindings {
                interact: &self.interact,
                weapons: &self.weapons,
                cameras: &self.camera_bindings,
            },
            self.mouse_look,
        );
        self.sim.push_command(Command::Player(command));
        self.sim.tick(dt);
        self.held.tick(self.sim.arms(0), dt as f32);
        self.hurt.tick(self.sim.health(0), dt as f32);
        let status = self.sim.voyage_status();
        self.instruments.tick(&mut self.scene, &status, &self.sim);
        self.camera_props.tick(&mut self.scene, &self.sim);
        self.skeletons.tick(&mut self.scene, &self.sim);
        self.jerry.tick(&mut self.scene, &self.sim);
        self.scene.set_switches(self.sim.ship_lights().on);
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
                #[cfg(feature = "dev-tools")]
                if code == BOILER_PROBLEM_KEY {
                    self.sim.push_command(Command::StartBoilerProblem);
                }
                #[cfg(feature = "dev-tools")]
                if code == SKELETON_KEY {
                    self.sim.push_command(Command::SpawnSkeleton);
                }
                #[cfg(feature = "dev-tools")]
                if code == ELECTRICS_KEY {
                    self.sim.push_command(Command::DamageElectrics);
                }
                #[cfg(feature = "dev-tools")]
                if code == JERRY_KEY {
                    self.sim.push_command(Command::SummonJerry);
                }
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
        // At the camera console: the feed fills the screen (D-086), with
        // the hit border still showing (a hit knocks the player off it).
        if !self.overview
            && let Some(feed) = self.sim.camera_feed(0)
        {
            let ship = interpolated(self.sim.world(), self.sim.ship(), alpha).unwrap_or_default();
            let config = self.sim.cameras_config();
            let far = self.view().view_distance;
            self.feed.extract(
                &feed,
                config,
                &self.scene,
                &ship,
                (alpha, t),
                self.sim.sea(),
                far,
                snapshot,
            );
            self.feed.draw(
                &feed,
                config,
                &self.camera_bindings,
                self.device,
                t,
                snapshot,
            );
            // (Borrowed, not cloned: the config holds a string.)
            if let Some(p) = self.sim.player(0)
                && let Some(player) = self.sim.world().get::<PlayerConfig>(p)
            {
                self.hurt.draw(self.sim.health(0), &player, snapshot);
            }
            return;
        }
        let camera = if self.overview {
            None
        } else {
            self.first_person_camera(alpha)
        };
        self.scene
            .extract(alpha, t, self.sim.sea(), camera, snapshot);
        if !self.overview {
            let button = self.interact.label(self.device);
            match self.sim.delivery_report() {
                Some(report) => self.report.draw(Some(report), button, snapshot),
                None => {
                    let health = self.sim.health(0);
                    let player = self
                        .sim
                        .player(0)
                        .and_then(|p| self.sim.world().get::<PlayerConfig>(p).map(|c| c.clone()))
                        .unwrap_or_default();
                    if self.hurt.draw(health, &player, snapshot) {
                        return; // blacked out: just the card
                    }
                    let holster = self.weapons.holster_label(self.device);
                    self.prompt
                        .draw(self.sim.player_work(0), button, holster, snapshot);
                    if let Some(camera) = camera {
                        let aim = self.aim(alpha, t);
                        let weapons = self.sim.weapons_config();
                        let tick = self.last_dt as f32;
                        let start = snapshot.draws.len();
                        self.held
                            .draw(&camera, &aim, weapons, alpha, tick, snapshot);
                        // In the player's hands, lit by the ship's light
                        // where they stand (D-110).
                        let light = self.scene.light_at_world(camera.world_position, alpha);
                        for draw in &mut snapshot.draws[start..] {
                            draw.light = light.light;
                            draw.tint = light.tint;
                        }
                    }
                }
            }
        }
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
            "light bake",
            format!(
                "{}, {} KB",
                match self.light_source {
                    light::BakeSource::Loaded => "shipped".to_string(),
                    light::BakeSource::Baked { seconds } => {
                        format!("baked at startup in {seconds:.1} s")
                    }
                },
                self.scene.light_bake().map_or(0, |b| b.bytes() / 1024)
            ),
        ));
        let v = sim.voyage_status();
        let phases = &sim.voyage_config().phases;
        let phase = phases.get(v.phase).map_or("?", |p| p.name.as_str());
        lines.push(("clock", format!("{} ({phase})", clock_text(v.clock_hour))));
        lines.push((
            "voyage",
            if v.arrived {
                format!("arrived, {:.0} s late", v.late_seconds)
            } else {
                format!(
                    "{:.0}% there, {:.0} s late so far",
                    v.progress * 100.0,
                    v.late_seconds
                )
            },
        ));
        if let Some(r) = sim.delivery_report() {
            lines.push((
                "delivery",
                format!(
                    "{}: {} of {} intact, need {} ({})",
                    r.delivery,
                    r.crates_intact,
                    r.crates_total,
                    r.crates_required,
                    if r.passed() { "passed" } else { "failed" }
                ),
            ));
        }
        lines.push(("quiet so far", format!("{:.0}%", v.quiet_fraction * 100.0)));
        lines.push((
            "skeletons",
            format!(
                "{} climbing, {} aboard, {} smashing; {} came",
                v.skeletons_climbing, v.skeletons_aboard, v.skeletons_smashing, v.skeletons_spawned
            ),
        ));
        lines.push((
            "COMPASS",
            format!(
                "{:+.1} deg off course ({:.0}% speed)",
                v.compass_error_degrees,
                v.course_factor * 100.0
            ),
        ));
        let boiler = if v.boiler_fault {
            "PROBLEM: pressure climbing"
        } else if v.boiler_venting {
            "vented: half speed"
        } else {
            "ok"
        };
        lines.push((
            "boiler",
            format!(
                "{boiler}, pressure {:.0}%, vented {} times",
                v.boiler_pressure * 100.0,
                v.boiler_vents
            ),
        ));
        lines.push((
            "cargo",
            format!(
                "{} of {} intact (need {}), {} loose",
                v.crates_intact, v.crates_total, v.crates_required, v.crates_loose
            ),
        ));
        if let Some(c) = sim.camera_system() {
            lines.push((
                "cameras",
                format!(
                    "{:?}, battery {:.0}%{}{}",
                    c.power,
                    c.charge * 100.0,
                    if c.flat { ", flat" } else { "" },
                    if c.damaged { ", ELECTRICS DAMAGED" } else { "" }
                ),
            ));
        }
        if let Some(work) = sim.player_work(0).filter(|w| w.holding) {
            lines.push(("working", format!("{:.0}%", work.fraction * 100.0)));
        }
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

/// The bridge clock as text, e.g. `11:42 PM` (for the inspector).
fn clock_text(hour: f64) -> String {
    let minutes = (hour * 60.0).floor() as u32 % (24 * 60);
    let (h, m) = (minutes / 60, minutes % 60);
    let half = if h < 12 { "AM" } else { "PM" };
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    format!("{h12}:{m:02} {half}")
}
