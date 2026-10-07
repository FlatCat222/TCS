//! The Cursed Sea simulation. Headless: depends only on `engine-core`,
//! `engine-ecs`, and `engine-scene` (D-062). Must build and test without a GPU
//! or window.
//!
//! The sim owns the game state in an ECS [`World`] and is its only writer
//! (handoff section 16): input arrives as plain-data [`Command`]s, queued
//! with [`Sim::push_command`] and applied at the start of the next tick.
//! Randomness comes from a seeded [`SimRng`] stored in the sim.
//!
//! Current contents: the sim clock, the sea (current sea state and its
//! waves), the ship with its motion and layout, and the player.

pub mod layout;
pub mod player;
pub mod rng;
pub mod sea;
pub mod ship;

use engine_ecs::{Entity, World};
use engine_scene::{
    GlobalTransform, Name, PreviousGlobalTransform, Transform, TransformPropagation,
    insert_transform, record_previous_transforms, set_parent,
};

use engine_core::math::Vec3;

use crate::layout::{LayoutError, Marker, ShipGeometry};
use crate::player::{Player, PlayerCommand, PlayerConfig, PlayerInput, PlayerState, ShipFrame};
use crate::rng::SimRng;
use crate::sea::{SeaState, SeaStates};
use crate::ship::{ShipConfig, ShipMotion, ShipMotionConfig};

/// Everything the sim needs to start.
#[derive(Debug, Clone)]
pub struct SimConfig {
    pub seas: SeaStates,
    pub ship: ShipConfig,
    pub player: PlayerConfig,
    /// Seeds all sim randomness. The host picks it.
    pub seed: u64,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SimError {
    #[error("invalid ship layout: {0}")]
    Layout(#[from] LayoutError),
    #[error("player spawn marker {0:?} is not in the ship layout")]
    UnknownSpawnMarker(String),
}

/// A request for the sim, as plain data. Applied at the start of the next
/// tick, in the order pushed.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Switch to the named sea state (the sea-state hotkeys). Unknown names
    /// are ignored with a warning.
    SetSeaState(String),
    /// One tick of a player's input.
    Player(PlayerCommand),
}

/// The whole TCS simulation state.
pub struct Sim {
    ticks: u64,
    elapsed_seconds: f64,
    seas: SeaStates,
    sea: SeaState,
    world: World,
    propagation: TransformPropagation,
    ship: Entity,
    commands: Vec<Command>,
    rng: SimRng,
}

impl Sim {
    /// Builds the starting state, with one player (id 0) at the spawn
    /// marker.
    pub fn new(config: SimConfig) -> Result<Self, SimError> {
        let geometry = config.ship.layout.geometry()?;
        let spawn = config
            .ship
            .layout
            .markers
            .iter()
            .find(|m| m.name == config.player.spawn_marker)
            .ok_or_else(|| SimError::UnknownSpawnMarker(config.player.spawn_marker.clone()))?
            .position;
        let sea = config.seas.initial().clone();
        let mut world = World::new();

        let ship = world.spawn();
        world.insert(ship, Name::new("ship"));
        let ship_motion = config.ship.motion;
        let motion = ShipMotion::settled(&ship_motion, &sea.waves, 0.0);
        let transform = Transform::from_translation(motion.translation(&ship_motion))
            .with_rotation(motion.rotation(&ship_motion));
        insert_transform(&mut world, ship, transform);
        world.insert(ship, PreviousGlobalTransform(GlobalTransform(transform)));
        world.insert(ship, motion);
        world.insert(ship, ship_motion);
        world.insert(ship, geometry);

        // Named points on the ship, in ship space.
        for marker in &config.ship.layout.markers {
            let e = world.spawn();
            world.insert(e, Name::new(marker.name.clone()));
            world.insert(e, Marker);
            let local = Vec3::from(marker.position).as_dvec3();
            insert_transform(&mut world, e, Transform::from_translation(local));
            set_parent(&mut world, e, ship).expect("freshly spawned entities");
        }

        // The player: a child of the ship, so its transform is ship space.
        let player = world.spawn();
        world.insert(player, Name::new("player"));
        world.insert(player, Player { id: 0 });
        let local = Transform::from_translation(Vec3::from(spawn).as_dvec3());
        insert_transform(&mut world, player, local);
        world.insert(player, PreviousGlobalTransform::default());
        world.insert(player, PlayerInput::default());
        world.insert(player, PlayerState::default());
        world.insert(player, config.player);
        set_parent(&mut world, player, ship).expect("freshly spawned entities");

        let mut propagation = TransformPropagation::new();
        propagation.run(&world);
        record_previous_transforms(&world);
        Ok(Self {
            ticks: 0,
            elapsed_seconds: 0.0,
            seas: config.seas,
            sea,
            world,
            propagation,
            ship,
            commands: Vec::new(),
            rng: SimRng::new(config.seed),
        })
    }

    /// Queues a command for the next tick.
    pub fn push_command(&mut self, command: Command) {
        self.commands.push(command);
    }

    /// Advances the simulation by one fixed step of `dt` seconds.
    pub fn tick(&mut self, dt: f64) {
        self.apply_commands();
        self.ticks += 1;
        self.elapsed_seconds += dt;
        record_previous_transforms(&self.world);
        self.move_ship(dt);
        self.move_players(dt);
        self.propagation.run(&self.world);
    }

    fn apply_commands(&mut self) {
        // Swap out the queue so applying can borrow `self` (no allocation:
        // both vectors keep their capacity).
        let mut commands = std::mem::take(&mut self.commands);
        for command in commands.drain(..) {
            match command {
                Command::SetSeaState(name) => match self.seas.get(&name) {
                    Some(state) => {
                        tracing::info!(sea_state = %name, "sea state changed");
                        self.sea = state.clone();
                    }
                    None => tracing::warn!(sea_state = %name, "unknown sea state"),
                },
                Command::Player(command) => {
                    let mut players = self.world.query::<(&Player, &mut PlayerInput)>();
                    for (_, (player, input)) in players.iter() {
                        if player.id == command.player {
                            *input = PlayerInput::from(&command);
                        }
                    }
                }
            }
        }
        self.commands = commands;
    }

    fn move_ship(&mut self, dt: f64) {
        let mut ships = self
            .world
            .query::<(&mut ShipMotion, &ShipMotionConfig, &mut Transform)>();
        for (_, (motion, config, transform)) in ships.iter() {
            motion.step(config, &self.sea.waves, self.elapsed_seconds, dt);
            transform.translation = motion.translation(config);
            transform.rotation = motion.rotation(config);
        }
    }

    fn move_players(&mut self, dt: f64) {
        let world = &self.world;
        let (Some(geometry), Some(motion), Some(config)) = (
            world.get::<ShipGeometry>(self.ship),
            world.get::<ShipMotion>(self.ship),
            world.get::<ShipMotionConfig>(self.ship),
        ) else {
            return;
        };
        let ship = ShipFrame {
            geometry: &geometry,
            motion: &motion,
            rotation: motion.rotation(&config),
        };
        let mut players = world.query::<(
            &mut Transform,
            &mut PlayerState,
            &PlayerInput,
            &PlayerConfig,
        )>();
        for (_, (transform, state, input, config)) in players.iter() {
            let mut feet = transform.translation.as_vec3();
            player::step(
                &mut feet,
                state,
                input,
                config,
                &ship,
                &mut self.rng,
                dt as f32,
            );
            transform.translation = feet.as_dvec3();
        }
    }

    /// Number of ticks run so far.
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// Simulated time in seconds. Also the wave clock.
    pub fn elapsed_seconds(&self) -> f64 {
        self.elapsed_seconds
    }

    /// The current sea state.
    pub fn sea(&self) -> &SeaState {
        &self.sea
    }

    /// Every sea state, in config order.
    pub fn sea_states(&self) -> &SeaStates {
        &self.seas
    }

    /// Sea surface height at world `(x, z)` right now.
    pub fn sea_height(&self, x: f64, z: f64) -> f64 {
        self.sea.waves.height(x, z, self.elapsed_seconds)
    }

    /// The ship entity.
    pub fn ship(&self) -> Entity {
        self.ship
    }

    /// The entity of the player with this id.
    pub fn player(&self, id: u8) -> Option<Entity> {
        self.world
            .query::<&Player>()
            .iter()
            .find(|(_, p)| p.id == id)
            .map(|(e, _)| e)
    }

    /// The game state. Read it to draw; only the sim writes it (the
    /// inspector's live edits are the developer-only exception, D-056).
    pub fn world(&self) -> &World {
        &self.world
    }

    /// For the inspector.
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sea::SeaStatesConfig;

    fn sim() -> Sim {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config");
        let seas: SeaStatesConfig =
            engine_core::config::load_ron(&dir.join("sea_states.ron")).unwrap();
        Sim::new(SimConfig {
            seas: SeaStates::new(&seas).unwrap(),
            ship: engine_core::config::load_ron(&dir.join("ship.ron")).unwrap(),
            player: engine_core::config::load_ron(&dir.join("player.ron")).unwrap(),
            seed: 1,
        })
        .unwrap()
    }

    fn ship_pose(sim: &Sim) -> GlobalTransform {
        *sim.world().get::<GlobalTransform>(sim.ship()).unwrap()
    }

    /// Every sim system must pass a test like this: the same real time at
    /// 30 Hz and 60 Hz gives the same result (D-040).
    #[test]
    fn same_result_at_30_and_60_hz() {
        let run = |hz: u32| {
            let mut sim = sim();
            for _ in 0..hz * 10 {
                sim.tick(1.0 / f64::from(hz));
            }
            (
                sim.elapsed_seconds(),
                sim.sea_height(12.0, -4.0),
                ship_pose(&sim),
            )
        };
        let (t30, h30, ship30) = run(30);
        let (t60, h60, ship60) = run(60);
        assert!((t30 - t60).abs() < 1e-9);
        assert!((h30 - h60).abs() < 1e-6, "sea height {h30} vs {h60}");
        assert!(
            ship30.translation().distance(ship60.translation()) < 0.02,
            "{ship30:?} vs {ship60:?}"
        );
        assert!(ship30.rotation().angle_between(ship60.rotation()) < 0.003);
    }

    #[test]
    fn sixty_ticks_at_sixty_hz_is_one_second() {
        let mut sim = sim();
        for _ in 0..60 {
            sim.tick(1.0 / 60.0);
        }
        assert_eq!(sim.ticks(), 60);
        assert!((sim.elapsed_seconds() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn sea_height_follows_the_wave_function() {
        let mut sim = sim();
        sim.tick(2.5);
        let expected = sim.sea().waves.height(3.0, 7.0, 2.5);
        assert_eq!(sim.sea_height(3.0, 7.0), expected);
    }

    #[test]
    fn the_ship_rides_the_waves_and_its_world_transform_follows() {
        let mut sim = sim();
        let mut heights = Vec::new();
        for _ in 0..600 {
            sim.tick(1.0 / 60.0);
            heights.push(ship_pose(&sim).translation().y);
        }
        let (lo, hi) = heights
            .iter()
            .fold((f64::MAX, f64::MIN), |(lo, hi), &h| (lo.min(h), hi.max(h)));
        assert!(
            hi - lo > 0.2,
            "the ship heaves on a moderate sea: {lo}..{hi}"
        );
        let motion = *sim.world().get::<ShipMotion>(sim.ship()).unwrap();
        assert!((ship_pose(&sim).translation().y - motion.heave).abs() < 1e-9);
    }

    #[test]
    fn sea_state_commands_apply_on_the_next_tick() {
        let mut sim = sim();
        assert_eq!(sim.sea().name, "Moderate");
        sim.push_command(Command::SetSeaState("Storm".into()));
        assert_eq!(sim.sea().name, "Moderate", "nothing changes until a tick");
        sim.tick(1.0 / 60.0);
        assert_eq!(sim.sea().name, "Storm");
        sim.push_command(Command::SetSeaState("Glassy".into()));
        sim.tick(1.0 / 60.0);
        assert_eq!(sim.sea().name, "Storm", "unknown names are ignored");
    }

    #[test]
    fn storms_move_the_ship_more_than_calm_seas() {
        let swing = |state: &str| {
            let mut sim = sim();
            sim.push_command(Command::SetSeaState(state.into()));
            // Let the ship settle into the new sea first.
            for _ in 0..60 * 10 {
                sim.tick(1.0 / 60.0);
            }
            let mut max_tilt: f32 = 0.0;
            for _ in 0..60 * 30 {
                sim.tick(1.0 / 60.0);
                let m = sim
                    .world()
                    .get::<ShipMotion>(sim.ship())
                    .map(|m| *m)
                    .unwrap();
                max_tilt = max_tilt.max(m.pitch.abs()).max(m.roll.abs());
            }
            max_tilt
        };
        let (calm, storm) = (swing("Calm"), swing("Storm"));
        assert!(storm > 2.0 * calm, "calm {calm} vs storm {storm}");
    }

    fn feet(sim: &Sim) -> Vec3 {
        let player = sim.player(0).unwrap();
        sim.world()
            .get::<Transform>(player)
            .unwrap()
            .translation
            .as_vec3()
    }

    fn place(sim: &mut Sim, at: Vec3) {
        let player = sim.player(0).unwrap();
        sim.world_mut()
            .get_mut::<Transform>(player)
            .unwrap()
            .translation = at.as_dvec3();
    }

    /// Holds one input for `seconds` at 60 Hz.
    fn hold(sim: &mut Sim, yaw: f32, pitch: f32, forward: f32, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            sim.push_command(Command::Player(PlayerCommand {
                player: 0,
                tick: sim.ticks() + 1,
                movement: engine_core::math::Vec2::new(0.0, forward),
                run: false,
                yaw,
                pitch,
            }));
            sim.tick(1.0 / 60.0);
        }
    }

    fn calm(sim: &mut Sim) {
        sim.push_command(Command::SetSeaState("Calm".into()));
    }

    #[test]
    fn the_player_starts_at_the_bridge_and_stands_on_the_deck() {
        let mut sim = sim();
        calm(&mut sim);
        hold(&mut sim, 0.0, 0.0, 0.0, 1.0);
        let p = feet(&sim);
        assert!((p.y - 5.0).abs() < 0.02 && (p.z - 14.6).abs() < 0.05, "{p}");
    }

    #[test]
    fn climbing_from_the_main_deck_to_the_quarterdeck() {
        let mut sim = sim();
        calm(&mut sim);
        // At the foot of the quarterdeck ladder, facing aft (+Z).
        place(&mut sim, Vec3::new(3.0, 2.0, 7.7));
        hold(&mut sim, std::f32::consts::PI, 0.0, 1.0, 3.0);
        let p = feet(&sim);
        assert!((p.y - 5.0).abs() < 0.05 && p.z > 8.3, "{p}");
    }

    #[test]
    fn climbing_out_of_the_boiler_room_through_the_aft_hatch() {
        let mut sim = sim();
        calm(&mut sim);
        // At the foot of the aft hatch ladder, facing forward (-Z).
        place(&mut sim, Vec3::new(0.0, -1.8, 4.2));
        hold(&mut sim, 0.0, 0.0, 1.0, 3.5);
        let p = feet(&sim);
        assert!((p.y - 2.0).abs() < 0.05 && p.z < 3.8, "{p}");
    }

    #[test]
    fn a_standing_player_rides_out_a_storm_on_deck() {
        let mut sim = sim();
        sim.push_command(Command::SetSeaState("Storm".into()));
        place(&mut sim, Vec3::new(0.0, 2.0, -3.0));
        hold(&mut sim, 0.0, 0.0, 0.0, 20.0);
        let p = feet(&sim);
        assert!((p.y - 2.0).abs() < 0.05, "still on the main deck: {p}");
        assert!(p.x.abs() < 4.4 && p.z.abs() < 18.0, "still aboard: {p}");
    }

    #[test]
    fn same_walk_on_the_ship_at_30_and_60_hz() {
        let run = |hz: u32| {
            let mut sim = sim();
            calm(&mut sim);
            place(&mut sim, Vec3::new(0.0, 2.0, -3.0));
            let dt = 1.0 / f64::from(hz);
            for _ in 0..hz * 3 {
                sim.push_command(Command::Player(PlayerCommand {
                    player: 0,
                    tick: sim.ticks() + 1,
                    movement: engine_core::math::Vec2::new(0.0, 1.0),
                    run: false,
                    yaw: 0.0,
                    pitch: 0.0,
                }));
                sim.tick(dt);
            }
            feet(&sim)
        };
        let (a, b) = (run(30), run(60));
        assert!(a.distance(b) < 0.1, "{a} vs {b}");
    }

    #[test]
    fn a_missing_spawn_marker_is_an_error() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config");
        let seas: SeaStatesConfig =
            engine_core::config::load_ron(&dir.join("sea_states.ron")).unwrap();
        let result = Sim::new(SimConfig {
            seas: SeaStates::new(&seas).unwrap(),
            ship: engine_core::config::load_ron(&dir.join("ship.ron")).unwrap(),
            player: PlayerConfig {
                spawn_marker: "crow's nest".into(),
                ..PlayerConfig::default()
            },
            seed: 1,
        });
        assert_eq!(
            result.err(),
            Some(SimError::UnknownSpawnMarker("crow's nest".into()))
        );
    }
}
