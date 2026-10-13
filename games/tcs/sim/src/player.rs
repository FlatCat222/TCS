//! The player: a first-person walker on the moving ship (handoff section 10).
//!
//! A player is an ordinary entity (handoff section 16), a child of the ship,
//! so its `Transform` is in ship space: walking a rolling deck needs no
//! special math. Its position is the bottom of a vertical capsule (the feet).
//!
//! Each tick, in order:
//! 1. **Input** from the latest [`PlayerCommand`]: a movement direction
//!    relative to where the player looks, run, and the look angles.
//! 2. **Ladders:** standing in a ladder volume (below its top margin)
//!    climbs instead of walking: forward climbs up, back climbs down, and
//!    forward while looking down climbs down. Gravity is off on a ladder.
//! 3. **Walking:** the velocity eases toward the wished velocity (limited
//!    by acceleration). The deck's tilt adds a sideways drift: a share of
//!    gravity's pull along the tilted deck. Gravity pulls down.
//! 4. **Stumbles:** when the ship pitches or rolls quickly, a grounded
//!    player gets a short shove, roughly downhill in a seeded-random
//!    direction, with reduced control for a moment. Scaled by comfort.
//! 5. **Collision:** the capsule moves in small steps and is pushed out of
//!    every solid box; it steps up ledges up to `step_height`.
//!
//! Every tunable is in seconds and meters (CLAUDE.md rules 7 and 11).

use bevy_reflect::Reflect;
use engine_core::math::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::layout::{Box3, ShipGeometry};
use crate::rng::SimRng;
use crate::ship::ShipMotion;

/// Gravity's strength, m/s². A physical constant, not a feel value.
const GRAVITY: f32 = 9.81;
/// Fastest fall, m/s.
const MAX_FALL_SPEED: f32 = 20.0;
/// Longest move per collision step, in meters (smaller than any wall).
const MAX_STEP: f32 = 0.1;
/// Push-out passes per collision step.
const SOLVER_PASSES: usize = 4;
/// Steepest contact normal (its y) that still counts as floor.
const FLOOR_NORMAL_Y: f32 = 0.7;

/// Player tunables (`config/player.ron`). Also a component on each player,
/// so the inspector can tune them live.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Reflect)]
#[serde(default, deny_unknown_fields)]
pub struct PlayerConfig {
    /// Where players start: the name of a layout marker.
    pub spawn_marker: String,
    /// Walking and running speeds, m/s.
    pub walk_speed: f32,
    pub run_speed: f32,
    /// How quickly the player reaches the wished speed on the deck, m/s².
    pub acceleration: f32,
    /// The same in the air (falling down a hatch), m/s².
    pub air_acceleration: f32,
    /// Climbing speed on ladders, m/s.
    pub ladder_speed: f32,
    /// Looking down further than this (degrees) turns "forward" into
    /// climbing down.
    pub ladder_look_down_degrees: f32,
    /// The top part of a ladder volume, in meters, where you walk instead
    /// of climb, so you can step off onto the deck.
    pub ladder_top_margin: f32,
    /// Capsule size, meters.
    pub radius: f32,
    pub height: f32,
    /// Ledges up to this tall are stepped onto, meters.
    pub step_height: f32,
    /// Sideways drift from the deck's tilt: seconds of gravity's pull along
    /// the deck that turn into drift speed (0 turns drift off).
    pub tilt_drift_secs: f32,
    /// The ship's pitch or roll rate (degrees per second) above which a
    /// standing player stumbles.
    pub stumble_rate_degrees: f32,
    /// How hard a stumble shoves, m/s.
    pub stumble_speed: f32,
    /// How long a stumble reduces control, seconds.
    pub stumble_secs: f32,
    /// Share of normal control during a stumble, 0 to 1.
    pub stumble_control: f32,
    /// Shortest time between stumbles, seconds.
    pub stumble_cooldown_secs: f32,
    /// Stumbles go roughly downhill, give or take this many degrees.
    pub stumble_spread_degrees: f32,
    /// Health (D-079): skeleton hits before blacking out, seconds without
    /// a hit to heal one, seconds blacked out (lying where they fell), and
    /// seconds after coming to when skeletons leave them alone.
    pub hits_to_black_out: u32,
    pub heal_seconds: f32,
    pub blackout_seconds: f32,
    pub grace_seconds: f32,
}

impl Default for PlayerConfig {
    fn default() -> Self {
        Self {
            spawn_marker: "bridge".into(),
            walk_speed: 3.0,
            run_speed: 5.5,
            acceleration: 25.0,
            air_acceleration: 4.0,
            ladder_speed: 2.2,
            ladder_look_down_degrees: 25.0,
            ladder_top_margin: 1.0,
            radius: 0.3,
            height: 1.75,
            step_height: 0.3,
            tilt_drift_secs: 0.3,
            stumble_rate_degrees: 9.0,
            stumble_speed: 1.5,
            stumble_secs: 0.5,
            stumble_control: 0.2,
            stumble_cooldown_secs: 2.0,
            stumble_spread_degrees: 40.0,
            hits_to_black_out: 3,
            heal_seconds: 25.0,
            blackout_seconds: 30.0,
            grace_seconds: 3.0,
        }
    }
}

/// Marks a player entity. Players are ordinary entities with an id.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Reflect)]
pub struct Player {
    pub id: u8,
}

/// One tick of a player's input, as plain data (handoff section 16).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerCommand {
    pub player: u8,
    /// The sim tick this input is meant for.
    pub tick: u64,
    /// x: strafe right, y: forward. Length at most 1 (longer is shortened).
    pub movement: Vec2,
    pub run: bool,
    /// Where the player looks, in ship space: yaw turns left from the bow
    /// (radians); pitch looks up.
    pub yaw: f32,
    pub pitch: f32,
    /// Holding the interact input: work on what the player faces.
    pub interact: bool,
    /// Holding the trigger, the reload button, and the switch-weapon
    /// button (the sim acts on presses).
    pub fire: bool,
    pub reload: bool,
    pub switch: bool,
    pub holster: bool,
    /// At the camera station: held flip input, -1 back, +1 on, 0 neither
    /// (the sim acts on presses).
    pub camera_flip: i8,
}

/// The input a player is currently acting on (sim state).
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct PlayerInput {
    pub movement: Vec2,
    pub run: bool,
    pub yaw: f32,
    pub pitch: f32,
    /// Holding the interact input (calibrate, fix, tighten).
    pub interact: bool,
    pub fire: bool,
    pub reload: bool,
    pub switch: bool,
    pub holster: bool,
    pub camera_flip: i8,
}

impl From<&PlayerCommand> for PlayerInput {
    fn from(c: &PlayerCommand) -> Self {
        Self {
            movement: c.movement.clamp_length_max(1.0),
            run: c.run,
            yaw: c.yaw,
            pitch: c.pitch.clamp(-1.55, 1.55),
            interact: c.interact,
            fire: c.fire,
            reload: c.reload,
            switch: c.switch,
            holster: c.holster,
            camera_flip: c.camera_flip.signum(),
        }
    }
}

/// How a player is moving (sim state).
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub struct PlayerState {
    /// Ship-space velocity, m/s.
    pub velocity: Vec3,
    pub grounded: bool,
    pub on_ladder: bool,
    /// Seconds left in the current stumble.
    pub stumble_left: f32,
    /// Seconds until another stumble may happen.
    pub stumble_cooldown: f32,
    /// The player's motion-comfort setting, 0 to 1 (GDD 19): scales
    /// stumbles. Set by `Command::SetPlayerComfort` from the player's view
    /// settings.
    pub comfort: f32,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            velocity: Vec3::ZERO,
            grounded: false,
            on_ladder: false,
            stumble_left: 0.0,
            stumble_cooldown: 0.0,
            comfort: 1.0,
        }
    }
}

/// The ship as one player sees it this tick.
pub struct ShipFrame<'a> {
    pub geometry: &'a ShipGeometry,
    pub motion: &'a ShipMotion,
    /// The ship's world rotation.
    pub rotation: Quat,
}

/// Flat directions for a yaw: forward (yaw 0 is toward the bow, -Z) and
/// right.
pub fn yaw_axes(yaw: f32) -> (Vec3, Vec3) {
    let (sin, cos) = yaw.sin_cos();
    (Vec3::new(-sin, 0.0, -cos), Vec3::new(cos, 0.0, -sin))
}

/// Advances one player by `dt` seconds. `feet` is the ship-space position.
pub fn step(
    feet: &mut Vec3,
    state: &mut PlayerState,
    input: &PlayerInput,
    config: &PlayerConfig,
    ship: &ShipFrame<'_>,
    rng: &mut SimRng,
    dt: f32,
) {
    let (forward, right) = yaw_axes(input.yaw);
    state.stumble_left = (state.stumble_left - dt).max(0.0);
    state.stumble_cooldown = (state.stumble_cooldown - dt).max(0.0);

    // Gravity in ship space: on a tilted deck part of it pulls sideways.
    let gravity = ship.rotation.inverse() * Vec3::new(0.0, -GRAVITY, 0.0);
    let downhill = Vec3::new(gravity.x, 0.0, gravity.z);

    let ladder = ship
        .geometry
        .ladders
        .iter()
        .find(|l| on_ladder(*feet, l, config.ladder_top_margin));
    let climb = {
        let looking_down = input.pitch < -config.ladder_look_down_degrees.to_radians();
        let sign = if looking_down { -1.0 } else { 1.0 };
        input.movement.y * sign
    };
    // At the bottom, stepping back off the ladder walks normally.
    state.on_ladder = ladder.is_some() && !(state.grounded && climb < 0.0);

    if state.on_ladder {
        state.velocity = Vec3::Y * (climb * config.ladder_speed)
            + right * (input.movement.x * config.ladder_speed * 0.5);
    } else {
        let speed = if input.run {
            config.run_speed
        } else {
            config.walk_speed
        };
        let wish = (right * input.movement.x + forward * input.movement.y) * speed;
        let drift = if state.grounded {
            downhill * config.tilt_drift_secs
        } else {
            Vec3::ZERO
        };
        let mut accel = if state.grounded {
            config.acceleration
        } else {
            config.air_acceleration
        };
        if state.stumble_left > 0.0 {
            accel *= config.stumble_control;
        }
        let horizontal = Vec3::new(state.velocity.x, 0.0, state.velocity.z);
        let change = (wish + drift - horizontal).clamp_length_max(accel * dt);
        state.velocity += change;
        state.velocity.y = (state.velocity.y - GRAVITY * dt).max(-MAX_FALL_SPEED);

        let rate = ship
            .motion
            .pitch_rate
            .abs()
            .max(ship.motion.roll_rate.abs());
        if state.grounded
            && state.stumble_cooldown <= 0.0
            && rate > config.stumble_rate_degrees.to_radians()
        {
            let base = if downhill.length_squared() > 1e-6 {
                downhill.normalize()
            } else {
                forward
            };
            let spread = config.stumble_spread_degrees.to_radians();
            let dir = Quat::from_rotation_y(rng.range(-spread, spread)) * base;
            state.velocity += dir * (config.stumble_speed * state.comfort.clamp(0.0, 1.0));
            state.stumble_left = config.stumble_secs;
            state.stumble_cooldown = config.stumble_cooldown_secs;
        }
    }

    // Move in small steps so nothing tunnels through a wall or floor.
    let travel = state.velocity * dt;
    let steps = (travel.length() / MAX_STEP).ceil().max(1.0) as usize;
    state.grounded = false;
    for _ in 0..steps {
        *feet += travel / steps as f32;
        collide(feet, state, config, &ship.geometry.solids);
    }
}

/// Whether feet at `feet` are on `ladder`: inside its footprint and below
/// its top margin.
fn on_ladder(feet: Vec3, ladder: &Box3, top_margin: f32) -> bool {
    feet.x >= ladder.min.x
        && feet.x <= ladder.max.x
        && feet.z >= ladder.min.z
        && feet.z <= ladder.max.z
        && feet.y >= ladder.min.y - 0.05
        && feet.y < ladder.max.y - top_margin
}

/// Pushes the capsule out of every solid it overlaps.
fn collide(feet: &mut Vec3, state: &mut PlayerState, config: &PlayerConfig, solids: &[Box3]) {
    let r = config.radius;
    for _ in 0..SOLVER_PASSES {
        let mut moved = false;
        for b in solids {
            let Some((normal, depth)) = penetration(*feet, r, config.height, b) else {
                continue;
            };
            // A low ledge in the way: step onto it.
            let rise = b.max.y - feet.y;
            if normal.y.abs() < FLOOR_NORMAL_Y && rise > 0.0 && rise <= config.step_height {
                feet.y = b.max.y;
                state.grounded = true;
                state.velocity.y = state.velocity.y.max(0.0);
                moved = true;
                continue;
            }
            *feet += normal * depth;
            if normal.y > FLOOR_NORMAL_Y {
                state.grounded = true;
                state.velocity.y = state.velocity.y.max(0.0);
            } else if normal.y < -FLOOR_NORMAL_Y {
                state.velocity.y = state.velocity.y.min(0.0);
            } else {
                let into = state.velocity.dot(normal);
                if into < 0.0 {
                    state.velocity -= normal * into;
                }
            }
            moved = true;
        }
        if !moved {
            break;
        }
    }
}

/// How the vertical capsule standing at `feet` overlaps box `b`: the
/// direction to push it out and how far. `None` if they don't overlap.
fn penetration(feet: Vec3, radius: f32, height: f32, b: &Box3) -> Option<(Vec3, f32)> {
    // The capsule's core segment, and the closest points between it and
    // the box. The segment is vertical, so this is exact.
    let (y0, y1) = (feet.y + radius, feet.y + height - radius);
    let bx = feet.x.clamp(b.min.x, b.max.x);
    let bz = feet.z.clamp(b.min.z, b.max.z);
    let (seg_y, box_y) = if y1 < b.min.y {
        (y1, b.min.y)
    } else if y0 > b.max.y {
        (y0, b.max.y)
    } else {
        let mid = (y0.max(b.min.y) + y1.min(b.max.y)) * 0.5;
        (mid, mid)
    };
    let gap = Vec3::new(feet.x, seg_y, feet.z) - Vec3::new(bx, box_y, bz);
    let dist = gap.length();
    if dist >= radius {
        return None;
    }
    if dist > 1e-5 {
        return Some((gap / dist, radius - dist));
    }
    // The core is inside the box: leave by the shortest way (sideways, or
    // up onto it, or down under it).
    let options = [
        (Vec3::NEG_X, feet.x - (b.min.x - radius)),
        (Vec3::X, (b.max.x + radius) - feet.x),
        (Vec3::NEG_Z, feet.z - (b.min.z - radius)),
        (Vec3::Z, (b.max.z + radius) - feet.z),
        (Vec3::Y, b.max.y - feet.y),
        (Vec3::NEG_Y, (feet.y + height) - b.min.y),
    ];
    options
        .into_iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(n, d)| (n, d.max(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floor_and_wall() -> ShipGeometry {
        ShipGeometry {
            solids: vec![
                // A big floor with its top at y = 0.
                Box3::new(Vec3::new(-20.0, -1.0, -20.0), Vec3::new(20.0, 0.0, 20.0)),
                // A 3 m tall platform ahead, its face at z = -5.
                Box3::new(Vec3::new(-20.0, 0.0, -10.0), Vec3::new(20.0, 3.0, -5.0)),
                // A wide 0.2 m step and a 0.6 m crate.
                Box3::new(Vec3::new(4.0, 0.0, -2.0), Vec3::new(14.0, 0.2, 2.0)),
                Box3::new(Vec3::new(-6.0, 0.0, -2.0), Vec3::new(-4.0, 0.6, 2.0)),
            ],
            ladders: vec![
                // Up the platform's face, reaching 1 m above its top.
                Box3::new(Vec3::new(-0.5, 0.0, -5.0), Vec3::new(0.5, 4.0, -4.6)),
            ],
        }
    }

    struct World {
        geometry: ShipGeometry,
        motion: ShipMotion,
        rotation: Quat,
        feet: Vec3,
        state: PlayerState,
        config: PlayerConfig,
        rng: SimRng,
    }

    impl World {
        fn new() -> Self {
            Self {
                geometry: floor_and_wall(),
                motion: ShipMotion::default(),
                rotation: Quat::IDENTITY,
                feet: Vec3::new(0.0, 0.0, 0.0),
                state: PlayerState::default(),
                config: PlayerConfig::default(),
                rng: SimRng::new(1),
            }
        }

        fn run(&mut self, input: PlayerInput, seconds: f32, hz: f32) {
            let ticks = (seconds * hz).round() as usize;
            for _ in 0..ticks {
                let ship = ShipFrame {
                    geometry: &self.geometry,
                    motion: &self.motion,
                    rotation: self.rotation,
                };
                step(
                    &mut self.feet,
                    &mut self.state,
                    &input,
                    &self.config,
                    &ship,
                    &mut self.rng,
                    1.0 / hz,
                );
            }
        }
    }

    fn walk(x: f32, y: f32) -> PlayerInput {
        PlayerInput {
            movement: Vec2::new(x, y),
            ..Default::default()
        }
    }

    #[test]
    fn standing_still_stays_on_the_floor() {
        let mut w = World::new();
        w.feet.y = 0.5;
        w.run(PlayerInput::default(), 2.0, 60.0);
        assert!(w.feet.y.abs() < 0.01, "{}", w.feet);
        assert!(w.state.grounded);
        assert!(w.feet.x.abs() < 1e-4 && w.feet.z.abs() < 1e-4);
    }

    #[test]
    fn walking_reaches_walk_speed_and_running_is_faster() {
        let mut w = World::new();
        w.feet = Vec3::new(0.0, 0.0, 10.0);
        w.run(walk(0.0, -1.0), 1.0, 60.0); // backward: toward +Z
        let speed = w.state.velocity.length();
        assert!((speed - w.config.walk_speed).abs() < 0.05, "{speed}");
        let mut run = walk(0.0, -1.0);
        run.run = true;
        w.run(run, 1.0, 60.0);
        assert!((w.state.velocity.length() - w.config.run_speed).abs() < 0.05);
    }

    #[test]
    fn yaw_turns_the_walking_direction() {
        let mut w = World::new();
        // Yaw a quarter turn left: forward is now -X.
        let mut input = walk(0.0, 1.0);
        input.yaw = std::f32::consts::FRAC_PI_2;
        w.run(input, 1.0, 60.0);
        assert!(w.feet.x < -1.5 && w.feet.z.abs() < 0.05, "{}", w.feet);
    }

    #[test]
    fn walls_stop_the_capsule_at_its_radius() {
        let mut w = World::new();
        w.feet = Vec3::new(3.0, 0.0, 0.0); // beside the ladder, not on it
        w.run(walk(0.0, 1.0), 4.0, 60.0); // forward: into the wall at z = -5
        let stop = -5.0 + w.config.radius;
        assert!((w.feet.z - stop).abs() < 0.02, "{}", w.feet);
        assert!(w.feet.y.abs() < 0.01);
    }

    #[test]
    fn low_ledges_are_stepped_onto_and_high_ones_block() {
        let mut w = World::new();
        w.run(walk(1.0, 0.0), 2.5, 60.0); // strafe right onto the 0.2 m step
        assert!(
            (w.feet.y - 0.2).abs() < 0.01 && w.feet.x > 4.0,
            "{}",
            w.feet
        );

        let mut w = World::new();
        w.run(walk(-1.0, 0.0), 2.5, 60.0); // strafe left into the 0.6 m crate
        assert!(w.feet.y.abs() < 0.01, "{}", w.feet);
        assert!(
            (w.feet.x - (-4.0 + w.config.radius)).abs() < 0.02,
            "{}",
            w.feet
        );
    }

    #[test]
    fn ladders_climb_up_and_back_down() {
        let mut w = World::new();
        w.feet = Vec3::new(0.0, 0.0, -4.7);
        w.run(walk(0.0, 1.0), 1.0, 60.0);
        assert!(w.state.on_ladder);
        assert!(
            (w.feet.y - w.config.ladder_speed).abs() < 0.05,
            "{}",
            w.feet
        );
        // Looking down while pressing forward climbs down to the floor.
        let mut down = walk(0.0, 1.0);
        down.pitch = -0.8;
        w.run(down, 2.0, 60.0);
        assert!(w.feet.y.abs() < 0.01, "{}", w.feet);
        // No input on a ladder holds still (no gravity).
        w.run(walk(0.0, 1.0), 0.5, 60.0);
        let held = w.feet.y;
        w.run(PlayerInput::default(), 1.0, 60.0);
        assert!((w.feet.y - held).abs() < 1e-4);
    }

    #[test]
    fn climbing_out_at_the_top_steps_onto_the_platform() {
        let mut w = World::new();
        w.feet = Vec3::new(0.0, 0.0, -4.7);
        // Forward climbs to the top margin (y 4 - 1 = 3, the platform top),
        // then walks forward onto the platform.
        w.run(walk(0.0, 1.0), 3.0, 60.0);
        assert!(!w.state.on_ladder);
        assert!(
            (w.feet.y - 3.0).abs() < 0.02 && w.feet.z < -5.5,
            "{}",
            w.feet
        );
        assert!(w.state.grounded);
    }

    #[test]
    fn a_tilted_deck_drifts_the_player_downhill() {
        let mut w = World::new();
        // Starboard down by 10 degrees: drift toward +X.
        w.rotation = Quat::from_rotation_z(-10f32.to_radians());
        w.run(PlayerInput::default(), 2.0, 60.0);
        assert!(w.feet.x > 0.3, "{}", w.feet);
        w.config.tilt_drift_secs = 0.0;
        let x = w.feet.x;
        w.run(PlayerInput::default(), 2.0, 60.0);
        assert!((w.feet.x - x).abs() < 0.01, "drift off");
    }

    #[test]
    fn fast_rolls_cause_stumbles_scaled_by_comfort() {
        let shove = |comfort: f32| {
            let mut w = World::new();
            w.state.comfort = comfort;
            w.run(PlayerInput::default(), 0.5, 60.0); // settle on the floor
            w.motion.roll_rate = 20f32.to_radians();
            let before = w.feet;
            w.run(PlayerInput::default(), 0.3, 60.0);
            (w.feet - before).length()
        };
        assert!(shove(1.0) > 0.15, "{}", shove(1.0));
        assert!(shove(0.0) < 0.01, "comfort 0 turns stumbles off");
    }

    #[test]
    fn same_walk_at_30_and_60_hz() {
        let run = |hz: f32| {
            let mut w = World::new();
            w.feet = Vec3::new(-10.0, 0.5, 8.0);
            w.run(walk(0.6, 0.8), 3.0, hz);
            w.feet
        };
        let (a, b) = (run(30.0), run(60.0));
        assert!(a.distance(b) < 0.05, "{a} vs {b}");
    }

    #[test]
    fn penetration_pushes_out_the_short_way() {
        let b = Box3::new(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 1.0, 1.0));
        // Feet just inside the top: pushed up.
        let (n, d) = penetration(Vec3::new(0.0, 0.9, 0.0), 0.3, 1.75, &b).unwrap();
        assert_eq!(n, Vec3::Y);
        assert!((d - 0.1).abs() < 1e-5);
        // Beside the box, touching it: pushed sideways.
        let (n, _) = penetration(Vec3::new(1.2, 0.0, 0.0), 0.3, 1.75, &b).unwrap();
        assert!(n.abs_diff_eq(Vec3::X, 1e-5), "{n}");
        assert!(penetration(Vec3::new(2.0, 0.0, 0.0), 0.3, 1.75, &b).is_none());
    }

    #[test]
    fn shipped_player_config_is_valid() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/player.ron");
        let config: PlayerConfig = engine_core::config::load_ron(&path).unwrap();
        assert_eq!(
            config,
            PlayerConfig::default(),
            "defaults match the shipped file"
        );
    }
}
