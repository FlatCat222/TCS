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
//! waves), the ship with its motion and layout, the player, and the voyage:
//! the night clock and progress, the director, and the ship's systems (the
//! COMPASS™, the boiler, the cargo) that players work on (D-076); the
//! skeletons, the players' weapons, and their health (D-079 to D-081); the
//! camera system (D-083); Jerry and the ship's lights (D-093).

pub mod cameras;
pub mod health;
pub mod interact;
pub mod jerry;
pub mod layout;
pub mod nav;
pub mod player;
pub mod rng;
pub mod sea;
pub mod ship;
pub mod skeleton;
pub mod systems;
pub mod traversal;
pub mod voyage;
pub mod weapons;

use engine_ecs::{Entity, SnapshotError, World, WorldSnapshot};
use engine_scene::{
    Children, GlobalTransform, Name, Parent, PreviousGlobalTransform, Transform,
    TransformPropagation, despawn_recursive, insert_transform, record_previous_transforms,
    set_parent,
};
use serde::{Deserialize, Serialize};

use engine_core::math::Vec3;

use crate::cameras::{CameraSystem, CamerasConfig, ElectricalPanel, Power, ViewerInput};
use crate::health::Health;
use crate::interact::{Job, PlayerAction, PlayerWork, Workable};
use crate::jerry::{Jerry, JerryConfig, JerryEvent, JerryPhase, Sight};
use crate::layout::{Box3, LayoutError, Marker, ShipGeometry};
use crate::nav::{NavError, NavGraph};
use crate::player::{Player, PlayerCommand, PlayerConfig, PlayerInput, PlayerState, ShipFrame};
use crate::rng::SimRng;
use crate::sea::{SeaState, SeaStates};
use crate::ship::{ShipConfig, ShipMotion, ShipMotionConfig};
use crate::skeleton::{
    CrateSpot, PanelSpot, Skeleton, SkeletonConfig, SkeletonEvent, SkeletonPhase, Surroundings,
};
use crate::systems::{Boiler, Compass, Crate, LightSwitch, ShipLights};
use crate::traversal::TraversalTimer;
use crate::voyage::{Delivery, DeliveryReport, Voyage, VoyageConfig};
use crate::weapons::{AmmoLocker, Arms, ArmsInput, Target, WeaponsConfig};

/// Everything the sim needs to start.
#[derive(Debug, Clone)]
pub struct SimConfig {
    pub seas: SeaStates,
    pub ship: ShipConfig,
    pub player: PlayerConfig,
    /// The night, its pacing, and the ship's systems (`config/voyage.ron`).
    pub voyage: VoyageConfig,
    /// The skeletons (`config/skeletons.ron`).
    pub skeletons: SkeletonConfig,
    /// The weapons and ammunition (`config/weapons.ron`).
    pub weapons: WeaponsConfig,
    /// The ship's cameras (`config/cameras.ron`).
    pub cameras: CamerasConfig,
    /// Jerry (`config/jerry.ron`).
    pub jerry: JerryConfig,
    /// Seeds all sim randomness. The host picks it.
    pub seed: u64,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SimError {
    #[error("invalid ship layout: {0}")]
    Layout(#[from] LayoutError),
    #[error("invalid ship nav graph: {0}")]
    Nav(#[from] NavError),
    #[error("player spawn marker {0:?} is not in the ship layout")]
    UnknownSpawnMarker(String),
    #[error("skeleton wander point {0:?} is not in the ship's nav graph")]
    UnknownWanderPoint(String),
    #[error("electrical panel nav point {0:?} is not in the ship's nav graph")]
    UnknownPanelPoint(String),
    #[error("lamp {lamp:?} names switch {switch:?}, which is not in voyage.ron")]
    UnknownLampSwitch { lamp: String, switch: String },
    #[error("{0} light switches; at most {max}", max = crate::systems::MAX_SWITCHES)]
    TooManySwitches(usize),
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
    /// A player joins: spawned at the spawn marker. Ignored if that id is
    /// already playing. (Single-player is the host, player 0, alone.)
    AddPlayer { player: u8 },
    /// A player leaves.
    RemovePlayer { player: u8 },
    /// A player's motion-comfort setting, 0 to 1 (GDD 19): it scales their
    /// stumbles.
    SetPlayerComfort { player: u8, comfort: f32 },
    /// Developer tool: start a boiler problem now (if the boiler is free),
    /// to test without waiting for the director. Not part of the schedule.
    StartBoilerProblem,
    /// Developer tool: a skeleton starts climbing now (if fewer than the
    /// most allowed are aboard), on top of the director's schedule.
    SpawnSkeleton,
    /// Developer tool: damage the electrics now (as a skeleton smashing the
    /// panel would). Not part of the schedule.
    DamageElectrics,
    /// Developer tool: Jerry shows on the horizon now (if he isn't already
    /// about), on top of the night's schedule.
    SummonJerry,
    /// All of the ship's lights on or off (GDD 6.4; a test and developer
    /// tool: players use the switches).
    SetLights(bool),
    /// One light switch on or off, by index (`voyage.ron`, D-105).
    SetSwitch { switch: u8, on: bool },
    /// After arrival, set off again from dusk: the next delivery if this
    /// one passed, the same delivery (same seed) if it failed (GDD 5.2,
    /// D-078). Ignored before arrival.
    SailAgain,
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
    /// Layout markers by index: names and ship-space positions.
    marker_names: Vec<String>,
    marker_positions: Vec<Vec3>,
    /// Where new players start (ship space) and their tunables.
    spawn: Vec3,
    player_config: PlayerConfig,
    voyage_config: VoyageConfig,
    skeleton_config: SkeletonConfig,
    weapons_config: WeaponsConfig,
    cameras_config: CamerasConfig,
    jerry_config: JerryConfig,
    /// Where creatures walk, and the points skeletons wander between.
    nav: NavGraph,
    wander_points: Vec<usize>,
    /// Where skeletons stand to smash the electrical panel (ship space).
    panel_stand: Vec3,
    /// Reused each tick (no allocation per tick).
    workables: Vec<Workable>,
    jobs_done: Vec<(Entity, Entity)>,
    targets: Vec<Target>,
    felled: Vec<(Entity, Entity)>,
    gone: Vec<Entity>,
    crate_spots: Vec<CrateSpot>,
    events: Vec<SkeletonEvent>,
    /// Players skeletons can hit this tick: entity and feet.
    hittable: Vec<(Entity, Vec3)>,
    /// Shots fired this tick: the eye and the aim, ship space (Jerry hears
    /// them).
    shots: Vec<(Vec3, Vec3)>,
}

impl Sim {
    /// Builds the starting state, with one player (id 0) at the spawn
    /// marker.
    pub fn new(config: SimConfig) -> Result<Self, SimError> {
        let mut geometry = config.ship.layout.geometry()?;
        // Cargo crates are solid: players walk around them.
        let cargo = &config.voyage.cargo;
        let size = Vec3::from(cargo.crate_size);
        for &position in &cargo.crates {
            let floor = Vec3::from(position);
            let half = Vec3::new(size.x * 0.5, 0.0, size.z * 0.5);
            geometry
                .solids
                .push(Box3::new(floor - half, floor + half + Vec3::Y * size.y));
        }
        // So is the ammunition locker.
        let locker = &config.weapons.locker;
        {
            let floor = Vec3::from(locker.position);
            let size = Vec3::from(locker.size);
            let half = Vec3::new(size.x * 0.5, 0.0, size.z * 0.5);
            geometry
                .solids
                .push(Box3::new(floor - half, floor + half + Vec3::Y * size.y));
        }
        // And the camera console.
        {
            let floor = Vec3::from(config.cameras.station);
            let size = Vec3::from(config.cameras.station_size);
            let half = Vec3::new(size.x * 0.5, 0.0, size.z * 0.5);
            geometry
                .solids
                .push(Box3::new(floor - half, floor + half + Vec3::Y * size.y));
        }
        let nav = NavGraph::new(&config.ship.layout.nav)?;
        let wander_points = config
            .skeletons
            .wander_points
            .iter()
            .map(|n| {
                nav.index(n)
                    .ok_or_else(|| SimError::UnknownWanderPoint(n.clone()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let panel_stand = nav
            .index(&config.cameras.panel_nav_point)
            .map(|i| nav.position(i))
            .ok_or_else(|| SimError::UnknownPanelPoint(config.cameras.panel_nav_point.clone()))?;
        let switches = &config.voyage.lights;
        if switches.switches.len() > crate::systems::MAX_SWITCHES {
            return Err(SimError::TooManySwitches(switches.switches.len()));
        }
        if let Some(lamp) = config
            .ship
            .layout
            .lamps
            .iter()
            .find(|l| switches.switch_index(&l.switch).is_none())
        {
            return Err(SimError::UnknownLampSwitch {
                lamp: lamp.name.clone(),
                switch: lamp.switch.clone(),
            });
        }
        let mut rng = SimRng::new(config.seed);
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

        // The voyage and the ship's systems.
        let voyage = world.spawn();
        world.insert(voyage, Name::new("voyage"));
        // Each delivery's night comes from its own seed, so a retry can sail
        // the same one again (D-078).
        let delivery = Delivery {
            number: 1,
            seed: rng.next_u64(),
        };
        let Night {
            voyage: night_voyage,
            compass: night_compass,
            crate_wear,
        } = night(
            &config.voyage,
            &config.skeletons,
            &config.jerry,
            delivery.seed,
        );
        world.insert(voyage, delivery);
        world.insert(voyage, night_voyage);
        let mut part = |name: String, position: (f32, f32, f32)| {
            let e = world.spawn();
            world.insert(e, Name::new(name));
            let local = Vec3::from(position).as_dvec3();
            insert_transform(&mut world, e, Transform::from_translation(local));
            set_parent(&mut world, e, ship).expect("freshly spawned entities");
            e
        };
        let compass = part("compass".into(), config.voyage.compass.position);
        let boiler = part("boiler".into(), config.voyage.boiler.position);
        let locker_entity = part("ammunition locker".into(), locker.position);
        let station = part("camera station".into(), config.cameras.station);
        let panel = part("electrical panel".into(), config.cameras.panel);
        let switches: Vec<Entity> = config
            .voyage
            .lights
            .switches
            .iter()
            .map(|s| part(format!("{} light switch", s.name), s.position))
            .collect();
        let crates: Vec<Entity> = cargo
            .crates
            .iter()
            .enumerate()
            .map(|(i, &p)| part(format!("crate {}", i + 1), p))
            .collect();
        world.insert(compass, night_compass);
        world.insert(boiler, Boiler::new(&config.voyage.boiler));
        world.insert(
            locker_entity,
            AmmoLocker {
                stock: locker.stock,
            },
        );
        for (e, wear) in crates.into_iter().zip(crate_wear) {
            world.insert(e, Crate::new(wear));
        }
        world.insert(station, CameraSystem::default());
        world.insert(panel, ElectricalPanel);
        for (i, e) in switches.into_iter().enumerate() {
            world.insert(e, LightSwitch { index: i as u8 });
        }
        // The lights are on at dusk.
        world.insert(
            ship,
            ShipLights::all_on(config.voyage.lights.switches.len()),
        );
        // Jerry: not about until his visit (sea space is ship space for him;
        // he has no transform).
        let jerry = world.spawn();
        world.insert(jerry, Name::new("jerry"));
        world.insert(jerry, Jerry::default());

        register_components(&mut world);
        let spawn = Vec3::from(spawn);
        spawn_player(&mut world, ship, 0, spawn, &config.player, &config.weapons);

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
            rng,
            spawn,
            player_config: config.player,
            voyage_config: config.voyage,
            skeleton_config: config.skeletons,
            weapons_config: config.weapons,
            cameras_config: config.cameras,
            jerry_config: config.jerry,
            nav,
            wander_points,
            panel_stand,
            workables: Vec::new(),
            jobs_done: Vec::new(),
            targets: Vec::new(),
            felled: Vec::new(),
            gone: Vec::new(),
            crate_spots: Vec::new(),
            events: Vec::new(),
            hittable: Vec::new(),
            shots: Vec::new(),
            marker_names: config
                .ship
                .layout
                .markers
                .iter()
                .map(|m| m.name.clone())
                .collect(),
            marker_positions: config
                .ship
                .layout
                .markers
                .iter()
                .map(|m| Vec3::from(m.position))
                .collect(),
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
        self.work(dt as f32);
        self.run_arms(dt as f32);
        self.run_jerry(dt as f32);
        self.run_skeletons(dt as f32);
        self.run_health(dt as f32);
        self.run_voyage(dt);
        self.run_cameras(dt as f32);
        self.time_trips();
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
                Command::SetPlayerComfort { player, comfort } => {
                    let mut players = self.world.query::<(&Player, &mut PlayerState)>();
                    for (_, (p, state)) in players.iter() {
                        if p.id == player {
                            state.comfort = comfort.clamp(0.0, 1.0);
                        }
                    }
                }
                Command::AddPlayer { player } => {
                    if self.player(player).is_none() {
                        let config = self.player_config.clone();
                        spawn_player(
                            &mut self.world,
                            self.ship,
                            player,
                            self.spawn,
                            &config,
                            &self.weapons_config,
                        );
                        tracing::info!(player, "player joined");
                    }
                }
                Command::DamageElectrics => {
                    for (_, cameras) in self.world.query::<&mut CameraSystem>().iter() {
                        cameras.damage(&self.cameras_config);
                        tracing::info!("electrics damaged (developer key)");
                    }
                }
                Command::SummonJerry => {
                    if !self.arrived() {
                        let config = &self.jerry_config;
                        for (_, jerry) in self.world.query::<&mut Jerry>().iter() {
                            if !jerry.present() {
                                jerry.arrive(config, &mut self.rng);
                                tracing::info!("Jerry summoned (developer key)");
                            }
                        }
                    }
                }
                Command::SetLights(on) => {
                    let all = ShipLights::all_on(self.voyage_config.lights.switches.len());
                    let want = if on { all } else { ShipLights::default() };
                    if let Some(lights) = self.world.get_mut::<ShipLights>(self.ship)
                        && *lights != want
                    {
                        *lights = want;
                        tracing::info!(on, "all the ship's lights switched");
                    }
                }
                Command::SetSwitch { switch, on } => {
                    if let Some(lights) = self.world.get_mut::<ShipLights>(self.ship)
                        && lights.is_on(usize::from(switch)) != on
                    {
                        lights.set(usize::from(switch), on);
                        tracing::info!(switch, on, "a light switch flipped");
                    }
                }
                Command::SpawnSkeleton => {
                    if !self.arrived() {
                        self.spawn_skeleton();
                    }
                }
                Command::StartBoilerProblem => {
                    for (_, boiler) in self.world.query::<&mut Boiler>().iter() {
                        if boiler.can_fault() {
                            boiler.fault = true;
                            tracing::info!("boiler problem (developer key)");
                        }
                    }
                }
                Command::SailAgain => self.sail_again(),
                Command::RemovePlayer { player } => {
                    if let Some(e) = self.player(player) {
                        despawn_recursive(&mut self.world, e);
                        tracing::info!(player, "player left");
                    }
                }
                Command::Player(command) => {
                    // In port, players only look around until they sail
                    // again (the report is on screen).
                    let arrived = self.arrived();
                    let mut players = self.world.query::<(&Player, &mut PlayerInput, &Health)>();
                    for (_, (player, input, health)) in players.iter() {
                        if player.id == command.player {
                            *input = PlayerInput::from(&command);
                            // (Blacked out, they can't do anything at all.)
                            if arrived || health.blacked_out() {
                                *input = PlayerInput {
                                    yaw: input.yaw,
                                    pitch: input.pitch,
                                    ..PlayerInput::default()
                                };
                            }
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

    /// Times each player's walks between markers and logs finished trips.
    fn time_trips(&mut self) {
        let now = self.elapsed_seconds;
        let mut players = self.world.query::<(&Transform, &mut TraversalTimer)>();
        for (_, (transform, timer)) in players.iter() {
            let feet = transform.translation.as_vec3();
            if let Some((from, to, secs)) = timer.update(feet, &self.marker_positions, now) {
                let name = |i: u8| {
                    self.marker_names
                        .get(usize::from(i))
                        .map_or("?", String::as_str)
                };
                tracing::info!(
                    from = name(from),
                    to = name(to),
                    seconds = format_args!("{secs:.1}"),
                    "trip timed"
                );
            }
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
        let viewer = camera_viewer(world);
        let mut players = world.query::<(
            &mut Transform,
            &mut PlayerState,
            &PlayerInput,
            &PlayerConfig,
        )>();
        for (e, (transform, state, input, config)) in players.iter() {
            // Out cold, a player lies still where they fell (no sliding on
            // the tilting deck). At the camera station, they stand at the
            // console (moving steps away: `run_cameras`).
            if viewer == Some(e) || world.get::<Health>(e).is_some_and(|h| h.blacked_out()) {
                state.velocity = Vec3::ZERO;
                continue;
            }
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

    /// Players working on things: whoever holds interact while facing a job
    /// that needs doing, for long enough, gets it done (D-076).
    fn work(&mut self, dt: f32) {
        let config = &self.voyage_config;
        let world = &self.world;
        // What needs doing right now, in ship space. Reused buffers: no
        // allocation per tick.
        let mut workables = std::mem::take(&mut self.workables);
        workables.clear();
        for (e, (compass, t)) in world.query::<(&Compass, &Transform)>().iter() {
            if compass.error_degrees != 0.0 {
                workables.push(Workable {
                    entity: e,
                    position: t.translation.as_vec3(),
                    hold_seconds: config.compass.calibrate_seconds,
                });
            }
        }
        for (e, (boiler, t)) in world.query::<(&Boiler, &Transform)>().iter() {
            if boiler.fault {
                workables.push(Workable {
                    entity: e,
                    position: t.translation.as_vec3(),
                    hold_seconds: config.boiler.fix_seconds,
                });
            }
        }
        let crate_middle = Vec3::Y * config.cargo.crate_size.1 * 0.5;
        for (e, (c, t)) in world.query::<(&Crate, &Transform)>().iter() {
            if c.intact && c.lashing < 1.0 {
                workables.push(Workable {
                    entity: e,
                    position: t.translation.as_vec3() + crate_middle,
                    hold_seconds: config.cargo.tighten_seconds,
                });
            }
        }
        let weapons = &self.weapons_config;
        let locker_middle = Vec3::Y * weapons.locker.size.1 * 0.5;
        for (e, (locker, t)) in world.query::<(&AmmoLocker, &Transform)>().iter() {
            if locker.stock > 0 {
                workables.push(Workable {
                    entity: e,
                    position: t.translation.as_vec3() + locker_middle,
                    hold_seconds: weapons.locker.take_seconds,
                });
            }
        }
        for (e, (cameras, t)) in world.query::<(&CameraSystem, &Transform)>().iter() {
            if cameras.can_start() {
                workables.push(Workable {
                    entity: e,
                    position: t.translation.as_vec3()
                        + Vec3::Y * self.cameras_config.station_size.1,
                    hold_seconds: self.cameras_config.start_seconds,
                });
            }
        }
        // The light switches, always (a press, not a hold).
        for (e, (_, t)) in world.query::<(&LightSwitch, &Transform)>().iter() {
            workables.push(Workable {
                entity: e,
                position: t.translation.as_vec3(),
                hold_seconds: 0.0,
            });
        }
        // The electrical panel, while the electrics are damaged.
        let damaged = world
            .query::<&CameraSystem>()
            .iter()
            .any(|(_, c)| c.damaged);
        if damaged {
            for (e, (_, t)) in world.query::<(&ElectricalPanel, &Transform)>().iter() {
                workables.push(Workable {
                    entity: e,
                    position: t.translation.as_vec3(),
                    hold_seconds: self.cameras_config.repair_seconds,
                });
            }
        }

        let viewer = camera_viewer(world);
        let mut done = std::mem::take(&mut self.jobs_done);
        done.clear();
        let mut players = world.query::<(&Transform, &PlayerInput, &mut PlayerAction, &Arms)>();
        for (player, (t, input, action, arms)) in players.iter() {
            // Watching the cameras, a player works on nothing else.
            if viewer == Some(player) {
                action.facing = None;
                action.step(false, None, dt);
                continue;
            }
            let target = interact::facing(
                t.translation.as_vec3(),
                input.yaw,
                input.pitch,
                &config.interact,
                &workables,
            )
            // A full pouch has no use for the locker.
            .filter(|w| {
                arms.pouch < weapons.pouch_size || world.get::<AmmoLocker>(w.entity).is_none()
            });
            action.facing = target.map(|w| w.entity);
            // Work needs both hands: with a weapon out, holding interact does
            // nothing (the client says to put it away).
            // (A switch is pressed, weapon or not.)
            let press = target.is_some_and(|w| w.hold_seconds <= 0.0);
            let holding = input.interact && (arms.hands_free() || press);
            if let Some(e) = action.step(holding, target, dt) {
                done.push((e, player));
            }
        }
        drop(players);
        for &(e, player) in &done {
            if let Some(mut stock) = self.world.get::<AmmoLocker>(e).map(|l| l.stock) {
                if let Some(arms) = self.world.get_mut::<Arms>(player) {
                    arms.refill(&mut stock, &self.weapons_config);
                    tracing::info!(
                        pouch = arms.pouch,
                        left = stock,
                        "shot taken from the locker"
                    );
                }
                if let Some(locker) = self.world.get_mut::<AmmoLocker>(e) {
                    locker.stock = stock;
                }
            } else if let Some(compass) = self.world.get_mut::<Compass>(e) {
                compass.calibrate(&self.voyage_config.compass, &mut self.rng);
                tracing::info!("COMPASS calibrated");
            } else if let Some(boiler) = self.world.get_mut::<Boiler>(e) {
                boiler.fix();
                tracing::info!("boiler fixed");
            } else if let Some(c) = self.world.get_mut::<Crate>(e) {
                c.tighten();
            } else if let Some(cameras) = self.world.get_mut::<CameraSystem>(e) {
                // (Two players finishing on the same tick: the first gets it.)
                if cameras.can_start() {
                    cameras.start(player, &self.cameras_config);
                    tracing::info!(charge = cameras.charge, "cameras booting");
                }
            } else if self.world.get::<ElectricalPanel>(e).is_some() {
                for (_, cameras) in self.world.query::<&mut CameraSystem>().iter() {
                    cameras.repair();
                }
                tracing::info!("electrics repaired");
            } else if let Some(index) = self.world.get::<LightSwitch>(e).map(|s| s.index) {
                let i = usize::from(index);
                for (_, lights) in self.world.query::<&mut ShipLights>().iter() {
                    let on = !lights.is_on(i);
                    lights.set(i, on);
                    tracing::info!(switch = i, on, "a light switch flipped");
                }
            }
        }
        self.workables = workables;
        self.jobs_done = done;
    }

    /// Players' weapons (D-079): presses of fire, reload, and switch; a shot
    /// fells the first standing skeleton it meets before the ship's boxes.
    fn run_arms(&mut self, dt: f32) {
        let world = &self.world;
        let weapons = &self.weapons_config;
        let eye_height = self.voyage_config.interact.eye_height;
        let (roll, pitch) = world
            .get::<ShipMotion>(self.ship)
            .map_or((0.0, 0.0), |m| (m.roll, m.pitch));
        let Some(geometry) = world.get::<ShipGeometry>(self.ship) else {
            return;
        };
        let mut targets = std::mem::take(&mut self.targets);
        targets.clear();
        for (e, (sk, t)) in world.query::<(&Skeleton, &Transform)>().iter() {
            if sk.standing() {
                targets.push(Target {
                    entity: e,
                    feet: t.translation.as_vec3(),
                });
            }
        }
        let mut felled = std::mem::take(&mut self.felled);
        felled.clear();
        let mut shots = std::mem::take(&mut self.shots);
        shots.clear();
        let time = self.elapsed_seconds;
        let viewer = camera_viewer(world);
        let mut players = world.query::<(&Transform, &PlayerInput, &PlayerState, &mut Arms)>();
        for (player, (t, input, state, arms)) in players.iter() {
            // Watching the cameras, the weapon stays put away.
            let buttons = if viewer == Some(player) {
                ArmsInput::default()
            } else {
                ArmsInput {
                    fire: input.fire,
                    reload: input.reload,
                    switch: input.switch,
                    holster: input.holster,
                }
            };
            if !arms.step(buttons, weapons, dt) {
                continue;
            }
            let weapon = weapons.weapon(arms.held);
            let (drift_yaw, drift_pitch) =
                weapons::aim_drift(weapon, roll, pitch, time, state.comfort);
            let eye = t.translation.as_vec3() + Vec3::Y * eye_height;
            shots.push((
                eye,
                weapons::direction(input.yaw + drift_yaw, input.pitch + drift_pitch),
            ));
            let hit = weapons::shoot(
                weapon,
                weapons,
                eye,
                (input.yaw + drift_yaw, input.pitch + drift_pitch),
                &geometry.solids,
                &targets,
                &mut self.rng,
            );
            tracing::info!(weapon = ?arms.held, hit = hit.is_some(), "shot");
            if let Some(e) = hit {
                arms.hits += 1;
                felled.push((e, player));
                targets.retain(|t| t.entity != e);
            }
        }
        drop(players);
        drop(geometry);
        let seconds = self.weapons_config.felled_seconds;
        for &(e, _) in &felled {
            if let Some(sk) = self.world.get_mut::<Skeleton>(e) {
                sk.fell(seconds);
            }
        }
        self.targets = targets;
        self.felled = felled;
        self.shots = shots;
    }

    /// Jerry (GDD 9, D-093): his visit starts when the night's schedule says
    /// (or the developer key), he hears this tick's shots, looks for the
    /// ship by its lights through the fog, and if he spots it he breathes
    /// fire along it once.
    fn run_jerry(&mut self, dt: f32) {
        let config = &self.jerry_config;
        let world = &self.world;
        let mut voyages = world.query::<&mut Voyage>();
        let Some((_, voyage)) = voyages.iter().next() else {
            return;
        };
        let mut jerries = world.query::<&mut Jerry>();
        let Some((_, jerry)) = jerries.iter().next() else {
            return;
        };
        if voyage.arrived {
            // No visits in port.
            jerry.phase = JerryPhase::Gone;
            return;
        }
        if voyage.jerry_at.is_some_and(|at| voyage.progress >= at) && !jerry.present() {
            voyage.jerry_at = None;
            jerry.arrive(config, &mut self.rng);
        }
        for &(eye, dir) in &self.shots {
            jerry.shot(config, eye, dir);
        }
        let lights = world
            .get::<ShipLights>(self.ship)
            .map(|l| *l)
            .unwrap_or_default();
        let (lights_on, inside_lights_on) = self.voyage_config.lights.seen(&lights);
        let sight = Sight {
            lights_on,
            inside_lights_on,
            fog_end: self.sea.fog_end,
        };
        let event = jerry.step(config, sight, dt);
        drop(jerries);
        drop(voyages);
        match event {
            Some(JerryEvent::Appeared) => tracing::info!("Jerry's glow on the horizon"),
            Some(JerryEvent::Spotted) => tracing::info!("Jerry spotted the ship"),
            Some(JerryEvent::Gone) => tracing::info!("Jerry is gone"),
            Some(JerryEvent::Breath) => self.breath(),
            None => {}
        }
    }

    /// Jerry's fire breath along the ship (GDD 9, 1.0): the electrics break,
    /// several lashings come loose, the COMPASS™ is thrown off course, and
    /// anyone on the open deck blacks out. (The fire it starts comes in
    /// milestone 4b.)
    fn breath(&mut self) {
        let config = &self.jerry_config;
        let world = &self.world;
        for (_, cameras) in world.query::<&mut CameraSystem>().iter() {
            cameras.damage(&self.cameras_config);
        }
        let max = self.voyage_config.compass.max_error_degrees.max(0.0);
        for (_, compass) in world.query::<&mut Compass>().iter() {
            compass.error_degrees =
                (compass.drift_sign * config.compass_error_degrees).clamp(-max, max);
            compass.hold = 0.0;
        }
        // Some intact crates, picked at random. (Once a night at most: the
        // allocation doesn't matter.)
        let mut intact: Vec<Entity> = world
            .query::<&Crate>()
            .iter()
            .filter(|(_, c)| c.intact)
            .map(|(e, _)| e)
            .collect();
        intact.sort_unstable_by_key(|e| e.index());
        let (lo, hi) = config.loosened_crates;
        let mut count = lo + (self.rng.next_u64() % u64::from(hi.saturating_sub(lo) + 1)) as u32;
        let mut picked = Vec::new();
        while count > 0 && !intact.is_empty() {
            let i = (self.rng.next_u64() % intact.len() as u64) as usize;
            picked.push(intact.swap_remove(i));
            count -= 1;
        }
        for (e, c) in world.query::<&mut Crate>().iter() {
            if picked.contains(&e) {
                c.lashing = c.lashing.min(config.loosened_lashing);
            }
        }
        let loosened = picked.len();
        // Anyone out in the open.
        let Some(geometry) = world.get::<ShipGeometry>(self.ship) else {
            return;
        };
        let eye_height = self.voyage_config.interact.eye_height;
        let mut out = 0;
        for (_, (t, health)) in world.query::<(&Transform, &mut Health)>().iter() {
            let eye = t.translation.as_vec3() + Vec3::Y * eye_height;
            let sheltered = geometry
                .solids
                .iter()
                .filter_map(|b| weapons::ray_box(eye, Vec3::Y, b))
                .any(|d| d <= config.shelter_height);
            if !sheltered && health.knock_out(config.blackout_seconds) {
                out += 1;
            }
        }
        tracing::info!(
            crates_loosened = loosened,
            players_out = out,
            "Jerry breathed fire along the ship"
        );
    }

    /// Skeletons (D-079): the director sends the next one when it is due
    /// (and there is room), and each one goes about its night; crates they
    /// finish smashing break.
    fn run_skeletons(&mut self, dt: f32) {
        if self.arrived() {
            return;
        }
        let due = self
            .world
            .query::<&Voyage>()
            .iter()
            .next()
            .is_some_and(|(_, v)| {
                v.skeleton_times
                    .get(v.next_skeleton as usize)
                    .is_some_and(|&t| v.progress >= t)
            });
        // No new skeletons while Jerry is about (D-093): the schedule waits
        // for him (`run_voyage`).
        let jerry = self
            .world
            .query::<&Jerry>()
            .iter()
            .any(|(_, j)| j.present());
        if due && !jerry && self.spawn_skeleton() {
            for (_, v) in self.world.query::<&mut Voyage>().iter() {
                v.next_skeleton += 1;
            }
        }

        let world = &self.world;
        let config = &self.voyage_config;
        let mut spots = std::mem::take(&mut self.crate_spots);
        spots.clear();
        for (e, (c, t)) in world.query::<(&Crate, &Transform)>().iter() {
            spots.push(CrateSpot {
                entity: e,
                position: t.translation.as_vec3(),
                intact: c.intact,
            });
        }
        // Players skeletons can hit (awake, and past their grace).
        let mut hittable = std::mem::take(&mut self.hittable);
        hittable.clear();
        for (e, (t, health)) in world.query::<(&Transform, &Health)>().iter() {
            if health.can_be_hit() {
                hittable.push((e, t.translation.as_vec3()));
            }
        }
        let intact = world
            .query::<&CameraSystem>()
            .iter()
            .next()
            .is_some_and(|(_, c)| !c.damaged);
        let panel = world
            .query::<(&ElectricalPanel, &Transform)>()
            .iter()
            .next()
            .map(|(entity, (_, t))| PanelSpot {
                entity,
                position: t.translation.as_vec3(),
                stand: self.panel_stand,
                intact,
            });
        let surroundings = Surroundings {
            config: &self.skeleton_config,
            nav: &self.nav,
            wander: &self.wander_points,
            crates: &spots,
            panel,
            crate_half_width: config.cargo.crate_size.0 * 0.5,
            players: &hittable,
        };
        let mut events = std::mem::take(&mut self.events);
        events.clear();
        for (_, (sk, t)) in world.query::<(&mut Skeleton, &mut Transform)>().iter() {
            let mut feet = t.translation.as_vec3();
            if let Some(event) = skeleton::step(sk, &mut feet, &surroundings, &mut self.rng, dt) {
                events.push(event);
            }
            t.translation = feet.as_dvec3();
            t.rotation = engine_core::math::Quat::from_rotation_y(sk.yaw);
        }
        // Shot skeletons are gone once they have fallen apart.
        let mut gone = std::mem::take(&mut self.gone);
        gone.clear();
        gone.extend(
            world
                .query::<&Skeleton>()
                .iter()
                .filter(|(_, sk)| !sk.standing() && sk.timer <= 0.0)
                .map(|(e, _)| e),
        );
        self.crate_spots = spots;
        self.hittable = hittable;
        for &e in &gone {
            despawn_recursive(&mut self.world, e);
        }
        self.gone = gone;
        for &event in &events {
            match event {
                SkeletonEvent::Smashed(e) => {
                    if let Some(c) = self.world.get_mut::<Crate>(e) {
                        c.intact = false;
                        tracing::info!("a skeleton smashed a crate");
                    } else if self.world.get::<ElectricalPanel>(e).is_some() {
                        for (_, cameras) in self.world.query::<&mut CameraSystem>().iter() {
                            cameras.damage(&self.cameras_config);
                        }
                        tracing::info!("a skeleton smashed the electrical panel");
                    }
                }
                SkeletonEvent::Hit(player) => {
                    let config = self.world.get::<PlayerConfig>(player).map(|c| c.clone());
                    if let (Some(config), Some(health)) =
                        (config, self.world.get_mut::<Health>(player))
                    {
                        let out = health.hit(&config);
                        tracing::info!(
                            hits = health.hits,
                            blacked_out = out,
                            "a skeleton hit a player"
                        );
                    }
                    // A hit knocks the player off the camera feed (GDD 6.3).
                    for (_, cameras) in self.world.query::<&mut CameraSystem>().iter() {
                        if cameras.viewer == Some(player) {
                            cameras.power_down();
                            tracing::info!("knocked off the cameras");
                        }
                    }
                }
            }
        }
        self.events = events;
    }

    /// Players healing, and coming to after a blackout, where they fell.
    fn run_health(&mut self, dt: f32) {
        for (_, (health, config)) in self.world.query::<(&mut Health, &PlayerConfig)>().iter() {
            if health.step(config, dt) {
                tracing::info!("a player came to");
            }
        }
    }

    /// A skeleton starts climbing the hull at a random place, if fewer than
    /// the most allowed are about. True if one came.
    fn spawn_skeleton(&mut self) -> bool {
        let config = &self.skeleton_config;
        let count = self.world.query::<&Skeleton>().iter().count() as u32;
        if count >= config.max_aboard {
            return false;
        }
        let side = if self.rng.next_f32() < 0.5 { -1.0 } else { 1.0 };
        let (lo, hi) = config.board_z;
        let z = self.rng.range(lo, hi.max(lo));
        let (skeleton, start) = Skeleton::climbing(config, side, z);
        let mut number = 0;
        for (_, v) in self.world.query::<&mut Voyage>().iter() {
            v.skeletons_spawned += 1;
            number = v.skeletons_spawned;
        }
        let e = self.world.spawn();
        self.world
            .insert(e, Name::new(format!("skeleton {number}")));
        let local = Transform::from_translation(start.as_dvec3())
            .with_rotation(engine_core::math::Quat::from_rotation_y(skeleton.yaw));
        insert_transform(&mut self.world, e, local);
        self.world
            .insert(e, PreviousGlobalTransform(GlobalTransform(local)));
        self.world.insert(e, skeleton);
        set_parent(&mut self.world, e, self.ship).expect("the ship and a fresh entity");
        tracing::info!(
            side = if side > 0.0 { "starboard" } else { "port" },
            z = format_args!("{z:.1}"),
            "a skeleton is climbing the hull"
        );
        true
    }

    /// The night: the clock, the director, the ship's systems, and progress
    /// toward arrival (GDD 5.3, 5.4).
    fn run_voyage(&mut self, dt: f64) {
        let config = &self.voyage_config;
        let world = &self.world;
        let step = dt as f32;
        let (roll, roll_rate) = world
            .get::<ShipMotion>(self.ship)
            .map_or((0.0, 0.0), |m| (m.roll, m.roll_rate));
        let mut voyages = world.query::<&mut Voyage>();
        let Some((_, voyage)) = voyages.iter().next() else {
            return;
        };
        if voyage.arrived {
            // The night is over: nothing wears, drifts, or breaks in port.
            voyage.advance(config, 1.0, false, dt);
            return;
        }
        let mut busy = false;

        let mut course = 1.0;
        for (_, compass) in world.query::<&mut Compass>().iter() {
            compass.step(&config.compass, step);
            course = compass.course_factor(&config.compass);
            busy |= compass.needs_attention(&config.compass);
        }

        let mut speed = 1.0;
        for (_, boiler) in world.query::<&mut Boiler>().iter() {
            // The director: start the next scheduled problem once the boiler
            // is free of the last one.
            let due = voyage
                .boiler_faults
                .get(voyage.next_fault as usize)
                .is_some_and(|&t| voyage.progress >= t);
            if due && !voyage.arrived && boiler.can_fault() {
                boiler.fault = true;
                voyage.next_fault += 1;
                tracing::info!(problem = voyage.next_fault, "boiler problem");
            }
            let vents = boiler.vents;
            boiler.step(&config.boiler, step);
            if boiler.vents > vents {
                tracing::info!("boiler vented: the ship slows");
                // The surge trips the electrics (D-088).
                if self.cameras_config.vent_trips_electrics {
                    for (_, cameras) in world.query::<&mut CameraSystem>().iter() {
                        cameras.damage(&self.cameras_config);
                    }
                    tracing::info!("the boiler venting tripped the electrics");
                }
            }
            speed = boiler.speed_factor(&config.boiler);
            busy |= boiler.needs_attention();
        }
        // Damaged electrics need the player (no cameras until repaired).
        busy |= world
            .query::<&CameraSystem>()
            .iter()
            .any(|(_, c)| c.damaged);
        // A skeleton anywhere on (or climbing) the ship needs the player.
        busy |= world
            .query::<&Skeleton>()
            .iter()
            .any(|(_, sk)| sk.standing());
        // So does Jerry, from his glow on the horizon until he is gone.
        let jerry = world.query::<&Jerry>().iter().any(|(_, j)| j.present());
        busy |= jerry;

        // Lashings loosen with the sea; a roll turning around steeply makes
        // loose crates shift.
        let wear = config.cargo.wear(&self.sea.name);
        let lurch = voyage.last_roll_rate * roll_rate < 0.0
            && roll.abs().to_degrees() >= config.cargo.shift_tilt_degrees;
        voyage.last_roll_rate = roll_rate;
        let mut intact = 0;
        for (_, c) in world.query::<&mut Crate>().iter() {
            c.wear(wear, step);
            if lurch {
                let was = c.intact;
                c.lurch(&config.cargo, &mut self.rng);
                if was && !c.intact {
                    tracing::info!("a loose crate broke");
                }
            }
            busy |= c.is_loose(&config.cargo);
            intact += u32::from(c.intact);
        }

        let before = voyage.progress;
        voyage.advance(config, course * speed, busy, dt);
        if jerry {
            // The skeletons still to come wait while he is about, keeping
            // their spacing.
            let moved = voyage.progress - before;
            let next = voyage.next_skeleton as usize;
            for t in voyage.skeleton_times.iter_mut().skip(next) {
                *t += moved;
            }
        }
        if voyage.arrived {
            voyage.crates_delivered = intact;
            // Dawn: he is gone, wherever he was.
            for (_, j) in world.query::<&mut Jerry>().iter() {
                j.phase = JerryPhase::Gone;
            }
            tracing::info!(
                crates = intact,
                required = config.cargo.required,
                late_seconds = format_args!("{:.1}", voyage.late_seconds(config)),
                quiet = format_args!("{:.0}%", voyage.quiet_fraction() * 100.0),
                "arrived"
            );
        }
    }

    /// The camera system (GDD 6.3, D-083): the viewer's flips, stepping
    /// away, the battery draining while it shows a feed and charging from
    /// the boiler while it is off.
    fn run_cameras(&mut self, dt: f32) {
        let config = &self.cameras_config;
        let world = &self.world;
        let arrived = world
            .query::<&Voyage>()
            .iter()
            .next()
            .is_some_and(|(_, v)| v.arrived);
        // The boiler charges the battery: slower with a problem, not at all
        // with its steam vented.
        let charge_rate = world
            .query::<&Boiler>()
            .iter()
            .next()
            .map_or(1.0, |(_, b)| {
                if b.vent_left > 0.0 {
                    config.boiler_vented_charge
                } else if b.fault {
                    config.boiler_fault_charge
                } else {
                    1.0
                }
            });
        for (_, cameras) in world.query::<&mut CameraSystem>().iter() {
            let mut input = ViewerInput::default();
            if let Some(viewer) = cameras.viewer {
                match world.get::<PlayerInput>(viewer) {
                    Some(i) => {
                        input.flip = i.camera_flip.signum();
                        // Moving steps away from the console; blacking out
                        // or arriving in port ends the watch too.
                        input.leave = i.movement.length() >= config.step_away
                            || arrived
                            || world.get::<Health>(viewer).is_some_and(|h| h.blacked_out());
                    }
                    // The viewer left the game.
                    None => input.leave = true,
                }
            }
            let was = cameras.power;
            if cameras.step(config, input, charge_rate, config.cameras.len(), dt) {
                tracing::info!("the camera battery ran flat");
            } else if was != Power::Off && cameras.power == Power::Off {
                tracing::info!(charge = cameras.charge, "cameras off");
            }
        }
    }

    /// The camera tunables in use.
    pub fn cameras_config(&self) -> &CamerasConfig {
        &self.cameras_config
    }

    /// The camera system's state.
    pub fn camera_system(&self) -> Option<CameraSystem> {
        self.world
            .query::<&CameraSystem>()
            .iter()
            .next()
            .map(|(_, c)| *c)
    }

    /// The camera feed player `id` is watching, if they are at the station
    /// (booting or on), for the client to show.
    pub fn camera_feed(&self, id: u8) -> Option<CameraFeed> {
        let player = self.player(id)?;
        let cameras = self.camera_system()?;
        if cameras.viewer != Some(player) {
            return None;
        }
        let config = &self.cameras_config;
        let camera = config.cameras.get(usize::from(cameras.selected));
        let (yaw, pitch) = camera.map_or((0.0, 0.0), |c| c.look(self.elapsed_seconds));
        Some(CameraFeed {
            power: cameras.power,
            boot_fraction: cameras.boot_fraction(config),
            camera: cameras.selected,
            position: camera.map_or(Vec3::ZERO, |c| c.position()),
            yaw,
            pitch,
            charge: cameras.charge,
            flip_noise: cameras.flip_noise(config),
            battery_noise: cameras.battery_noise(config),
        })
    }

    /// The voyage tunables in use.
    pub fn voyage_config(&self) -> &VoyageConfig {
        &self.voyage_config
    }

    /// The ship has arrived (the night is over).
    fn arrived(&self) -> bool {
        self.world
            .query::<&Voyage>()
            .iter()
            .next()
            .is_some_and(|(_, v)| v.arrived)
    }

    /// The delivery report, once the ship has arrived (GDD 5): the crates
    /// that arrived intact against those required.
    pub fn delivery_report(&self) -> Option<DeliveryReport> {
        let mut voyages = self.world.query::<(&Voyage, &Delivery)>();
        let (_, (voyage, delivery)) = voyages.iter().next()?;
        voyage.arrived.then_some(DeliveryReport {
            delivery: delivery.number,
            crates_intact: voyage.crates_delivered,
            crates_total: self.voyage_config.cargo.crates.len() as u32,
            crates_required: self.voyage_config.cargo.required,
        })
    }

    /// Sets off again from dusk after arrival (`Command::SailAgain`): the
    /// next delivery after a pass, the same one after a failure. The ship's
    /// systems, the cargo, and the players start over; the sea, the ship's
    /// motion, and players' comfort carry on.
    fn sail_again(&mut self) {
        let Some(report) = self.delivery_report() else {
            return;
        };
        let config = &self.voyage_config;
        let world = &self.world;
        let mut next = None;
        for (_, (voyage, delivery)) in world.query::<(&mut Voyage, &mut Delivery)>().iter() {
            if report.passed() {
                delivery.number += 1;
                delivery.seed = self.rng.next_u64();
            }
            let n = night(
                config,
                &self.skeleton_config,
                &self.jerry_config,
                delivery.seed,
            );
            *voyage = n.voyage.clone();
            next = Some(n);
        }
        let Some(next) = next else {
            return;
        };
        for (_, compass) in world.query::<&mut Compass>().iter() {
            *compass = next.compass;
        }
        for (_, boiler) in world.query::<&mut Boiler>().iter() {
            *boiler = Boiler::new(&config.boiler);
        }
        // In config order (the order the crates were spawned in).
        let mut order: Vec<u32> = world
            .query::<&Crate>()
            .iter()
            .map(|(e, _)| e.index())
            .collect();
        order.sort_unstable();
        for (e, c) in world.query::<&mut Crate>().iter() {
            let i = order.binary_search(&e.index()).unwrap_or(0);
            *c = Crate::new(next.crate_wear.get(i).copied().unwrap_or(1.0));
        }
        // Skeletons still aboard stay behind in port.
        let skeletons: Vec<Entity> = world.query::<&Skeleton>().iter().map(|(e, _)| e).collect();
        for e in skeletons {
            despawn_recursive(&mut self.world, e);
        }
        let world = &self.world;
        let spawn = self.spawn.as_dvec3();
        let mut players = world.query::<(
            &mut Transform,
            &mut PlayerState,
            &mut PlayerInput,
            &mut PlayerAction,
        )>();
        for (_, (t, state, input, action)) in players.iter() {
            t.translation = spawn;
            *state = PlayerState {
                comfort: state.comfort,
                ..PlayerState::default()
            };
            *input = PlayerInput {
                yaw: input.yaw,
                pitch: input.pitch,
                ..PlayerInput::default()
            };
            *action = PlayerAction::default();
        }
        drop(players);
        for (_, timer) in world.query::<&mut TraversalTimer>().iter() {
            *timer = TraversalTimer::default();
        }
        for (_, arms) in world.query::<&mut Arms>().iter() {
            *arms = Arms::at_dusk(&self.weapons_config);
        }
        for (_, health) in world.query::<&mut Health>().iter() {
            *health = Health::default();
        }
        for (_, locker) in world.query::<&mut AmmoLocker>().iter() {
            locker.stock = self.weapons_config.locker.stock;
        }
        // Off, with a full battery, on the first camera.
        for (_, cameras) in world.query::<&mut CameraSystem>().iter() {
            *cameras = CameraSystem::default();
        }
        // Lights on at dusk; Jerry not about (his visits counted on).
        for (_, lights) in world.query::<&mut ShipLights>().iter() {
            *lights = ShipLights::all_on(self.voyage_config.lights.switches.len());
        }
        for (_, jerry) in world.query::<&mut Jerry>().iter() {
            *jerry = Jerry {
                visits: jerry.visits,
                breaths: jerry.breaths,
                ..Jerry::default()
            };
        }
        // So players don't slide from where they stood to the spawn point.
        self.propagation.run(&self.world);
        tracing::info!(
            delivery = report.delivery + u32::from(report.passed()),
            retry = !report.passed(),
            "sailing again"
        );
    }

    /// The voyage as the client shows it: clock, progress, and the ship's
    /// systems.
    pub fn voyage_status(&self) -> VoyageStatus {
        let config = &self.voyage_config;
        let world = &self.world;
        let mut s = VoyageStatus {
            crates_required: config.cargo.required,
            ..VoyageStatus::default()
        };
        if let Some((_, v)) = world.query::<&Voyage>().iter().next() {
            s.clock_hour = v.clock_hour(config);
            s.hours_since_dusk = v.hours_since_dusk(config);
            s.phase = v.phase(config);
            s.progress = v.progress;
            s.arrived = v.arrived;
            s.late_seconds = v.late_seconds(config);
            s.quiet_fraction = v.quiet_fraction();
        }
        if let Some((_, c)) = world.query::<&Compass>().iter().next() {
            s.compass_error_degrees = c.error_degrees;
            s.course_factor = c.course_factor(&config.compass);
        }
        if let Some((_, b)) = world.query::<&Boiler>().iter().next() {
            s.boiler_pressure = b.pressure;
            s.boiler_fault = b.fault;
            s.boiler_venting = b.vent_left > 0.0;
            s.boiler_vents = b.vents;
        }
        for (_, c) in world.query::<&Crate>().iter() {
            s.crates_total += 1;
            s.crates_intact += u32::from(c.intact);
            s.crates_loose += u32::from(c.is_loose(&config.cargo));
            if c.intact {
                s.lashing_total += c.lashing;
            }
        }
        if let Some((_, v)) = world.query::<&Voyage>().iter().next() {
            s.skeletons_spawned = v.skeletons_spawned;
        }
        if let Some((_, c)) = world.query::<&CameraSystem>().iter().next() {
            s.electrics_damaged = c.damaged;
        }
        let lights = world
            .get::<ShipLights>(self.ship)
            .map(|l| *l)
            .unwrap_or_default();
        s.lights_on = lights.any();
        s.switches_on = lights.on;
        if let Some((_, j)) = world.query::<&Jerry>().iter().next() {
            s.jerry = j.phase;
            s.jerry_breaths = j.breaths;
        }
        for (_, sk) in world.query::<&Skeleton>().iter() {
            match sk.phase {
                SkeletonPhase::Climbing => s.skeletons_climbing += 1,
                SkeletonPhase::Smashing => s.skeletons_smashing += 1,
                SkeletonPhase::Swinging => s.skeletons_swinging += 1,
                _ => {}
            }
            s.skeletons_aboard += u32::from(sk.aboard());
        }
        s
    }

    /// Jerry's tunables in use.
    pub fn jerry_config(&self) -> &JerryConfig {
        &self.jerry_config
    }

    /// Jerry's state, for drawing and sounds (whether or not he is about).
    pub fn jerry(&self) -> Option<Jerry> {
        self.world.query::<&Jerry>().iter().next().map(|(_, j)| *j)
    }

    /// The ship's lights are on.
    pub fn lights_on(&self) -> bool {
        self.ship_lights().any()
    }

    /// Which of the ship's light switches are on.
    pub fn ship_lights(&self) -> ShipLights {
        self.world
            .get::<ShipLights>(self.ship)
            .map(|l| *l)
            .unwrap_or_default()
    }

    /// The skeletons tunables in use.
    pub fn skeleton_config(&self) -> &SkeletonConfig {
        &self.skeleton_config
    }

    /// The weapons tunables in use.
    pub fn weapons_config(&self) -> &WeaponsConfig {
        &self.weapons_config
    }

    /// Player `id`'s weapons and ammunition.
    pub fn arms(&self, id: u8) -> Option<Arms> {
        let player = self.player(id)?;
        self.world.get::<Arms>(player).map(|a| *a)
    }

    /// Player `id`'s health.
    pub fn health(&self, id: u8) -> Option<Health> {
        let player = self.player(id)?;
        self.world.get::<Health>(player).map(|h| *h)
    }

    /// Shots left in the ammunition locker.
    pub fn locker_stock(&self) -> u32 {
        self.world
            .query::<&AmmoLocker>()
            .iter()
            .next()
            .map_or(0, |(_, l)| l.stock)
    }

    /// Every skeleton, for drawing (`out` is cleared first and reused).
    pub fn skeletons(&self, out: &mut Vec<SkeletonView>) {
        out.clear();
        out.extend(self.world.query::<(&Skeleton, &Transform)>().iter().map(
            |(entity, (sk, t))| SkeletonView {
                entity,
                position: t.translation.as_vec3(),
                yaw: sk.yaw,
                phase: sk.phase,
                walked: sk.walked,
                timer: sk.timer,
                windup: sk.windup,
            },
        ));
    }

    /// Every crate's state, in the order of the voyage config's `crates`
    /// (`out` is cleared first and reused).
    pub fn crate_states(&self, out: &mut Vec<(Entity, Crate)>) {
        out.clear();
        out.extend(self.world.query::<&Crate>().iter().map(|(e, c)| (e, *c)));
        out.sort_by_key(|(e, _)| e.index());
    }

    /// The job player `id` faces, and how far along it is while they hold
    /// interact (for the client's prompt and progress bar).
    pub fn player_work(&self, id: u8) -> Option<PlayerWork> {
        let player = self.player(id)?;
        let action = *self.world.get::<PlayerAction>(player)?;
        let target = action.facing?;
        let (job, seconds) = self.job_of(target)?;
        let holding = action.target == Some(target);
        // (A switch needs no free hands.)
        let hands_free = seconds <= 0.0
            || self
                .world
                .get::<Arms>(player)
                .is_none_or(|a| a.hands_free());
        Some(PlayerWork {
            job,
            target,
            holding,
            hands_free,
            fraction: if holding {
                action.fraction(seconds)
            } else {
                0.0
            },
        })
    }

    /// What kind of job `entity` is, and how long it takes to hold.
    fn job_of(&self, entity: Entity) -> Option<(Job, f32)> {
        let config = &self.voyage_config;
        let world = &self.world;
        if world.get::<Compass>(entity).is_some() {
            Some((Job::Calibrate, config.compass.calibrate_seconds))
        } else if world.get::<Boiler>(entity).is_some() {
            Some((Job::TurnValve, config.boiler.fix_seconds))
        } else if world.get::<Crate>(entity).is_some() {
            Some((Job::Tighten, config.cargo.tighten_seconds))
        } else if world.get::<AmmoLocker>(entity).is_some() {
            Some((Job::TakeShot, self.weapons_config.locker.take_seconds))
        } else if world.get::<CameraSystem>(entity).is_some() {
            Some((Job::StartCameras, self.cameras_config.start_seconds))
        } else if world.get::<ElectricalPanel>(entity).is_some() {
            Some((Job::RepairElectrics, self.cameras_config.repair_seconds))
        } else if let Some(index) = world.get::<LightSwitch>(entity).map(|s| s.index) {
            let job = if self.ship_lights().is_on(usize::from(index)) {
                Job::LightsOff { switch: index }
            } else {
                Job::LightsOn { switch: index }
            };
            Some((job, 0.0))
        } else {
            None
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

    /// The name of layout marker `index` (as in `TraversalTimer`).
    pub fn marker_name(&self, index: u8) -> Option<&str> {
        self.marker_names
            .get(usize::from(index))
            .map(String::as_str)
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

    /// Saves the whole sim state, between ticks (handoff section 16). Queued
    /// commands are input, not state, and are not included.
    pub fn snapshot(&self) -> Result<SimSnapshot, SnapshotError> {
        Ok(SimSnapshot {
            ticks: self.ticks,
            elapsed_seconds: self.elapsed_seconds,
            sea: self.sea.name.clone(),
            rng: self.rng.state(),
            ship: (self.ship.index(), self.ship.generation()),
            world: self.world.snapshot()?,
        })
    }

    /// Replaces the sim state with `snapshot`. The sim must have been built
    /// from the same configuration (sea states, ship, player tunables). Clears
    /// queued commands.
    pub fn restore(&mut self, snapshot: &SimSnapshot) -> Result<(), RestoreError> {
        let sea = self
            .seas
            .get(&snapshot.sea)
            .ok_or_else(|| RestoreError::UnknownSeaState(snapshot.sea.clone()))?
            .clone();
        self.world.restore(&snapshot.world)?;
        self.ticks = snapshot.ticks;
        self.elapsed_seconds = snapshot.elapsed_seconds;
        self.sea = sea;
        self.rng = SimRng::new(snapshot.rng);
        self.ship = Entity::from_raw(snapshot.ship.0, snapshot.ship.1);
        self.commands.clear();
        Ok(())
    }
}

/// The voyage at a glance (`Sim::voyage_status`), plain data for the client
/// and the voyage runner.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct VoyageStatus {
    /// The bridge clock, 0 to 24.
    pub clock_hour: f64,
    pub hours_since_dusk: f64,
    /// Index into the voyage config's phases.
    pub phase: usize,
    /// 0 at dusk, 1 on arrival.
    pub progress: f64,
    pub arrived: bool,
    /// How late the ship is (or arrived), real seconds.
    pub late_seconds: f64,
    /// Share of the voyage so far in which nothing needed the player.
    pub quiet_fraction: f64,
    pub compass_error_degrees: f32,
    pub course_factor: f32,
    /// 0 to 1 (1 is the red line).
    pub boiler_pressure: f32,
    pub boiler_fault: bool,
    pub boiler_venting: bool,
    pub boiler_vents: u32,
    pub crates_total: u32,
    pub crates_intact: u32,
    pub crates_loose: u32,
    /// The intact crates' lashings added up (each 0 to 1): rises when one
    /// is tightened.
    pub lashing_total: f32,
    pub crates_required: u32,
    /// Skeletons on the hull or aboard: climbing, aboard (over the rail),
    /// and hitting a crate right now; and how many have come this voyage.
    pub skeletons_climbing: u32,
    pub skeletons_aboard: u32,
    pub skeletons_smashing: u32,
    /// Skeletons winding up a swing at a player right now.
    pub skeletons_swinging: u32,
    pub skeletons_spawned: u32,
    /// The electrics are damaged: no cameras until repaired at the panel.
    pub electrics_damaged: bool,
    /// Any of the ship's lights are on, and which switches are (a bit each,
    /// `ShipLights`).
    pub lights_on: bool,
    pub switches_on: u32,
    /// Where Jerry is in his visit, and how many times he has breathed fire
    /// on the ship (all deliveries).
    pub jerry: JerryPhase,
    pub jerry_breaths: u32,
}

/// A skeleton as the client draws it (`Sim::skeletons`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkeletonView {
    pub entity: Entity,
    /// Feet, ship space.
    pub position: Vec3,
    pub yaw: f32,
    pub phase: SkeletonPhase,
    /// Meters walked or climbed so far (for the stride).
    pub walked: f32,
    /// Seconds left in a timed phase.
    pub timer: f32,
    /// The current swing's wind-up, seconds (its timer counts down from it).
    pub windup: f32,
}

/// The camera feed a player at the station is watching (`Sim::camera_feed`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraFeed {
    /// Booting (no picture yet) or on.
    pub power: Power,
    /// 0 to 1 while booting.
    pub boot_fraction: f32,
    /// The camera on the feed (index into the cameras config).
    pub camera: u8,
    /// Where the camera is and where it looks right now, ship space.
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    /// The battery, 0 to 1.
    pub charge: f32,
    /// The heavy static after a flip (1 just after, fading to 0) and the
    /// static of a low battery (0 until it runs low, 1 when empty).
    pub flip_noise: f32,
    pub battery_noise: f32,
}

/// The player watching the cameras, if anyone is.
fn camera_viewer(world: &World) -> Option<Entity> {
    world
        .query::<&CameraSystem>()
        .iter()
        .next()
        .and_then(|(_, c)| c.viewer)
}

/// The whole sim state as plain data (`Sim::snapshot`): save files,
/// replays, and in future multiplayer state transfer. Serialize it with
/// serde (for example to RON).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimSnapshot {
    pub ticks: u64,
    pub elapsed_seconds: f64,
    /// The current sea state's name.
    pub sea: String,
    pub rng: u64,
    /// The ship entity (index, generation).
    pub ship: (u32, u32),
    pub world: WorldSnapshot,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RestoreError {
    #[error("the snapshot's sea state {0:?} is not configured")]
    UnknownSeaState(String),
    #[error(transparent)]
    World(#[from] SnapshotError),
}

/// Registers every component type the sim uses, so a snapshot can be
/// restored into a sim that hasn't created them yet.
fn register_components(world: &mut World) {
    world.register_component::<Name>();
    world.register_component::<Transform>();
    world.register_component::<GlobalTransform>();
    world.register_component::<PreviousGlobalTransform>();
    world.register_component::<Parent>();
    world.register_component::<Children>();
    world.register_component::<ShipMotion>();
    world.register_component::<ShipMotionConfig>();
    world.register_component::<ShipGeometry>();
    world.register_component::<Marker>();
    world.register_component::<Player>();
    world.register_component::<PlayerInput>();
    world.register_component::<PlayerState>();
    world.register_component::<PlayerConfig>();
    world.register_component::<TraversalTimer>();
    world.register_component::<PlayerAction>();
    world.register_component::<Voyage>();
    world.register_component::<Delivery>();
    world.register_component::<Skeleton>();
    world.register_component::<Arms>();
    world.register_component::<Health>();
    world.register_component::<AmmoLocker>();
    world.register_component::<Compass>();
    world.register_component::<Boiler>();
    world.register_component::<Crate>();
    world.register_component::<CameraSystem>();
    world.register_component::<ElectricalPanel>();
    world.register_component::<ShipLights>();
    world.register_component::<Jerry>();
    world.register_component::<LightSwitch>();
}

/// Mixed into a night's seed for Jerry's schedule ("JERRY").
const JERRY_STREAM: u64 = 0x4A_45_52_52_59;

/// A delivery's night, all drawn from its seed (the same seed gives the same
/// night, D-078).
struct Night {
    /// The director's schedule for the boiler and the skeletons.
    voyage: Voyage,
    /// Which way the COMPASS™ drifts, and how long it holds at dusk.
    compass: Compass,
    /// How fast each crate's lashing wears, in config order (D-081).
    crate_wear: Vec<f32>,
}

fn night(
    config: &VoyageConfig,
    skeletons: &SkeletonConfig,
    jerry: &JerryConfig,
    seed: u64,
) -> Night {
    let mut rng = SimRng::new(seed);
    let mut voyage = Voyage::new(config, &mut rng);
    voyage.skeleton_times = skeleton::schedule(
        skeletons,
        &config.phases,
        config.night_hours,
        config.length_seconds,
        &mut rng,
    );
    // Jerry draws from his own stream, so the rest of a seed's night stays
    // as it was before him.
    voyage.jerry_at = jerry.schedule(&mut SimRng::new(seed ^ JERRY_STREAM));
    let compass = Compass::new(&config.compass, &mut rng);
    let (lo, hi) = config.cargo.wear_spread;
    let crate_wear = config
        .cargo
        .crates
        .iter()
        .map(|_| rng.range(lo, hi.max(lo)))
        .collect();
    Night {
        voyage,
        compass,
        crate_wear,
    }
}

/// A player entity: a child of the ship, standing at `spawn` (ship space).
fn spawn_player(
    world: &mut World,
    ship: Entity,
    id: u8,
    spawn: Vec3,
    config: &PlayerConfig,
    weapons: &WeaponsConfig,
) -> Entity {
    let player = world.spawn();
    world.insert(player, Name::new(format!("player {id}")));
    world.insert(player, Player { id });
    let local = Transform::from_translation(spawn.as_dvec3());
    insert_transform(world, player, local);
    world.insert(player, PreviousGlobalTransform(GlobalTransform(local)));
    world.insert(player, PlayerInput::default());
    world.insert(player, PlayerState::default());
    world.insert(player, TraversalTimer::default());
    world.insert(player, PlayerAction::default());
    world.insert(player, Arms::at_dusk(weapons));
    world.insert(player, Health::default());
    world.insert(player, config.clone());
    set_parent(world, player, ship).expect("the ship and a fresh entity");
    player
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sea::SeaStatesConfig;

    fn sim() -> Sim {
        Sim::new(test_config()).unwrap()
    }

    /// The shipped config files, seed 1.
    fn test_config() -> SimConfig {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config");
        let seas: SeaStatesConfig =
            engine_core::config::load_ron(&dir.join("sea_states.ron")).unwrap();
        SimConfig {
            seas: SeaStates::new(&seas).unwrap(),
            ship: engine_core::config::load_ron(&dir.join("ship.ron")).unwrap(),
            player: engine_core::config::load_ron(&dir.join("player.ron")).unwrap(),
            voyage: engine_core::config::load_ron(&dir.join("voyage.ron")).unwrap(),
            skeletons: engine_core::config::load_ron(&dir.join("skeletons.ron")).unwrap(),
            weapons: engine_core::config::load_ron(&dir.join("weapons.ron")).unwrap(),
            cameras: engine_core::config::load_ron(&dir.join("cameras.ron")).unwrap(),
            jerry: engine_core::config::load_ron(&dir.join("jerry.ron")).unwrap(),
            seed: 1,
        }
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
                interact: false,
                ..Default::default()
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
                    interact: false,
                    ..Default::default()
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
            voyage: engine_core::config::load_ron(&dir.join("voyage.ron")).unwrap(),
            skeletons: engine_core::config::load_ron(&dir.join("skeletons.ron")).unwrap(),
            weapons: engine_core::config::load_ron(&dir.join("weapons.ron")).unwrap(),
            cameras: engine_core::config::load_ron(&dir.join("cameras.ron")).unwrap(),
            jerry: engine_core::config::load_ron(&dir.join("jerry.ron")).unwrap(),
            seed: 1,
        });
        assert_eq!(
            result.err(),
            Some(SimError::UnknownSpawnMarker("crow's nest".into()))
        );
    }

    /// Every lamp in `ship.ron` names a switch in `voyage.ron` (D-105).
    #[test]
    fn a_lamp_must_name_a_switch() {
        let mut config = test_config();
        assert!(!config.ship.layout.lamps.is_empty());
        assert!(Sim::new(config.clone()).is_ok());
        config.ship.layout.lamps[0].switch = "crow's nest".into();
        assert_eq!(
            Sim::new(config).err(),
            Some(SimError::UnknownLampSwitch {
                lamp: "bridge_lantern".into(),
                switch: "crow's nest".into()
            })
        );
    }

    #[test]
    fn switches_are_bits_of_the_ship_lights() {
        let mut lights = ShipLights::all_on(2);
        assert!(lights.is_on(0) && lights.is_on(1) && !lights.is_on(2));
        lights.set(0, false);
        assert!(!lights.is_on(0) && lights.any());
        lights.set(1, false);
        assert!(!lights.any());
        assert_eq!(ShipLights::all_on(32).on, u32::MAX);
    }

    /// Walks toward `target` (ship-space x, z) at walking pace until within
    /// 0.2 m, facing it. Panics if it takes more than `max_secs`.
    fn walk_to(sim: &mut Sim, x: f32, z: f32, max_secs: f32) {
        for _ in 0..(max_secs * 60.0) as usize {
            let p = feet(sim);
            let (dx, dz) = (x - p.x, z - p.z);
            if (dx * dx + dz * dz).sqrt() < 0.2 {
                return;
            }
            let yaw = (-dx).atan2(-dz);
            hold(sim, yaw, 0.0, 1.0, 1.0 / 60.0);
        }
        panic!("did not reach ({x}, {z}) from {}", feet(sim));
    }

    /// Backs (facing `yaw`) until the feet are at or below `y`.
    fn back_down_to(sim: &mut Sim, yaw: f32, y: f32, max_secs: f32) {
        for _ in 0..(max_secs * 60.0) as usize {
            if feet(sim).y <= y + 0.02 {
                return;
            }
            hold(sim, yaw, 0.0, -1.0, 1.0 / 60.0);
        }
        panic!("did not get down to y {y} from {}", feet(sim));
    }

    /// Feel question 4 baseline: the whole route from the bridge to the
    /// boiler room is walkable at the default speeds, using both ladders,
    /// and the trip timer measures it.
    #[test]
    fn the_bridge_to_boiler_room_route_is_walkable_and_timed() {
        use std::f32::consts::PI;
        let mut sim = sim();
        calm(&mut sim);
        hold(&mut sim, 0.0, 0.0, 0.0, 0.5);
        // Out of the bridge door and over to the quarterdeck ladder.
        walk_to(&mut sim, 0.0, 9.2, 10.0);
        walk_to(&mut sim, 3.0, 9.0, 10.0);
        walk_to(&mut sim, 3.0, 8.45, 10.0);
        // Back down the ladder facing aft, onto the main deck.
        back_down_to(&mut sim, PI, 2.0, 10.0);
        // Around the aft hatch to its forward edge.
        walk_to(&mut sim, 2.2, 3.6, 10.0);
        walk_to(&mut sim, 0.0, 3.75, 10.0);
        // Back down the hatch ladder, facing forward, into the boiler room.
        back_down_to(&mut sim, 0.0, -1.8, 10.0);
        walk_to(&mut sim, 2.6, 7.0, 10.0);
        hold(&mut sim, 0.0, 0.0, 0.0, 0.2);

        let player = sim.player(0).unwrap();
        let timer = *sim.world().get::<TraversalTimer>(player).unwrap();
        let (from, to, secs) = timer.last.expect("a trip was timed");
        assert_eq!(sim.marker_name(from), Some("bridge"));
        assert_eq!(sim.marker_name(to), Some("boiler_room"));
        // Handoff section 14 targets about 8 s; tuned by feel, so only a
        // sanity range here.
        assert!(
            (4.0..20.0).contains(&secs),
            "bridge to boiler room took {secs:.1} s"
        );
        println!("bridge -> boiler room: {secs:.1} s at the default speeds");
    }

    fn sim_with_seed(seed: u64) -> Sim {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config");
        let seas: SeaStatesConfig =
            engine_core::config::load_ron(&dir.join("sea_states.ron")).unwrap();
        Sim::new(SimConfig {
            seas: SeaStates::new(&seas).unwrap(),
            ship: engine_core::config::load_ron(&dir.join("ship.ron")).unwrap(),
            player: engine_core::config::load_ron(&dir.join("player.ron")).unwrap(),
            voyage: engine_core::config::load_ron(&dir.join("voyage.ron")).unwrap(),
            skeletons: engine_core::config::load_ron(&dir.join("skeletons.ron")).unwrap(),
            weapons: engine_core::config::load_ron(&dir.join("weapons.ron")).unwrap(),
            cameras: engine_core::config::load_ron(&dir.join("cameras.ron")).unwrap(),
            jerry: engine_core::config::load_ron(&dir.join("jerry.ron")).unwrap(),
            seed,
        })
        .unwrap()
    }

    /// The same ticks of input: walk forward, turning slowly.
    fn drive(sim: &mut Sim, ticks: u32) {
        for i in 0..ticks {
            sim.push_command(Command::Player(PlayerCommand {
                player: 0,
                tick: sim.ticks() + 1,
                movement: engine_core::math::Vec2::new(0.2, 1.0),
                run: i % 120 < 60,
                yaw: i as f32 * 0.01,
                pitch: 0.0,
                interact: false,
                ..Default::default()
            }));
            sim.tick(1.0 / 60.0);
        }
    }

    /// Handoff section 16: sim state is serializable. A snapshot taken mid-
    /// voyage, saved as text, and restored into a fresh sim (with a different
    /// seed) continues exactly like the original, stumbles included.
    #[test]
    fn a_restored_snapshot_continues_exactly_like_the_original() {
        let mut original = sim_with_seed(7);
        original.push_command(Command::SetSeaState("Storm".into()));
        place(&mut original, Vec3::new(0.0, 2.0, -3.0));
        drive(&mut original, 300);

        let snapshot = original.snapshot().unwrap();
        let text = ron::to_string(&snapshot).unwrap();
        let snapshot: SimSnapshot = ron::from_str(&text).unwrap();
        let mut copy = sim_with_seed(12345);
        copy.restore(&snapshot).unwrap();

        drive(&mut original, 600);
        drive(&mut copy, 600);
        assert_eq!(copy.ticks(), original.ticks());
        assert_eq!(copy.sea().name, "Storm");
        assert_eq!(
            feet(&copy),
            feet(&original),
            "player positions match exactly"
        );
        assert_eq!(ship_pose(&copy), ship_pose(&original));
        let state = |s: &Sim| *s.world().get::<PlayerState>(s.player(0).unwrap()).unwrap();
        assert_eq!(state(&copy), state(&original));
        assert_eq!(copy.snapshot().unwrap(), original.snapshot().unwrap());
    }

    #[test]
    fn players_join_move_independently_and_leave() {
        let mut sim = sim();
        calm(&mut sim);
        sim.push_command(Command::AddPlayer { player: 1 });
        sim.push_command(Command::AddPlayer { player: 1 }); // already playing
        sim.tick(1.0 / 60.0);
        assert!(sim.player(1).is_some());
        assert_eq!(sim.world().query::<&Player>().iter().count(), 2);

        // Only player 1 walks (forward out of the bridge).
        for _ in 0..60 {
            sim.push_command(Command::Player(PlayerCommand {
                player: 1,
                tick: sim.ticks() + 1,
                movement: engine_core::math::Vec2::new(0.0, 1.0),
                ..Default::default()
            }));
            sim.tick(1.0 / 60.0);
        }
        let at = |sim: &Sim, id: u8| {
            sim.world()
                .get::<Transform>(sim.player(id).unwrap())
                .unwrap()
                .translation
                .as_vec3()
        };
        assert!(
            (at(&sim, 0).z - 14.6).abs() < 0.05,
            "player 0 stayed: {}",
            at(&sim, 0)
        );
        assert!(at(&sim, 1).z < 13.0, "player 1 walked: {}", at(&sim, 1));

        sim.push_command(Command::RemovePlayer { player: 1 });
        sim.tick(1.0 / 60.0);
        assert!(sim.player(1).is_none());
        assert!(sim.player(0).is_some());
    }
}
