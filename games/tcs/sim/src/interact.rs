//! Working on things: a player holds interact while facing something within
//! reach (the COMPASS™, the boiler valve, a crate), and when they have held
//! it long enough the job is done (D-076). Letting go, or turning to
//! something else, starts over.

use bevy_reflect::Reflect;
use engine_core::math::Vec3;
use engine_ecs::Entity;

use crate::player::yaw_axes;
use crate::voyage::InteractConfig;

/// What a player is working on (sim state, on each player).
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct PlayerAction {
    /// The thing being worked on.
    pub target: Option<Entity>,
    /// The job the player is facing right now (whether or not they hold
    /// interact), for the client's prompt.
    pub facing: Option<Entity>,
    /// Seconds held so far.
    pub held: f32,
    /// Interact was held last tick (jobs that take a press, not a hold,
    /// happen on a fresh press).
    pub was_held: bool,
}

/// The kinds of work on the ship (the client names them in its prompt).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    /// The COMPASS™: put the ship back on course.
    Calibrate,
    /// The boiler: turn the valve to fix a problem.
    TurnValve,
    /// A crate: tighten its lashings.
    Tighten,
    /// The ammunition locker: fill the pouch.
    TakeShot,
    /// The camera station: switch the cameras on (GDD 6.3).
    StartCameras,
    /// The electrical panel: repair the electrics (D-088).
    RepairElectrics,
    /// A light switch: put its lights out, or light them again (D-093;
    /// which switch, D-105). A press, not a hold, and allowed with a weapon
    /// out.
    LightsOff {
        switch: u8,
    },
    LightsOn {
        switch: u8,
    },
}

/// The job a player faces, for the client: what it is and, while they hold
/// interact, how far along.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerWork {
    pub job: Job,
    pub target: Entity,
    /// Holding interact on it right now.
    pub holding: bool,
    /// 0 to 1.
    pub fraction: f32,
    /// The player has no weapon out (work needs both hands).
    pub hands_free: bool,
}

/// Something a player could work on right now.
#[derive(Debug, Clone, Copy)]
pub struct Workable {
    pub entity: Entity,
    /// Ship space: where the player reaches for.
    pub position: Vec3,
    /// Seconds of holding interact the job takes.
    pub hold_seconds: f32,
}

/// The look direction for a yaw and pitch (ship space).
pub fn look_direction(yaw: f32, pitch: f32) -> Vec3 {
    let (forward, _) = yaw_axes(yaw);
    forward * pitch.cos() + Vec3::Y * pitch.sin()
}

/// The workable thing the player is facing, if any: within reach of the
/// eyes and inside the look cone, the most centered one.
pub fn facing(
    feet: Vec3,
    yaw: f32,
    pitch: f32,
    config: &InteractConfig,
    candidates: &[Workable],
) -> Option<Workable> {
    let eye = feet + Vec3::Y * config.eye_height;
    let look = look_direction(yaw, pitch);
    let max_angle = config.cone_degrees.to_radians();
    candidates
        .iter()
        .filter_map(|w| {
            let to = w.position - eye;
            let distance = to.length();
            if distance > config.reach {
                return None;
            }
            let angle = if distance < 1e-3 {
                0.0
            } else {
                look.angle_between(to)
            };
            (angle <= max_angle).then_some((angle, *w))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, w)| w)
}

impl PlayerAction {
    /// One tick with interact `held` (or not), facing `target`. Returns the
    /// entity whose job was just finished.
    /// A job that takes no time (`hold_seconds` 0 or less) is done on a
    /// fresh press, once.
    pub fn step(&mut self, held: bool, target: Option<Workable>, dt: f32) -> Option<Entity> {
        let pressed = held && !self.was_held;
        self.was_held = held;
        let Some(target) = target.filter(|_| held) else {
            (self.target, self.held) = (None, 0.0);
            return None;
        };
        if target.hold_seconds <= 0.0 {
            (self.target, self.held) = (None, 0.0);
            return pressed.then_some(target.entity);
        }
        if self.target != Some(target.entity) {
            self.target = Some(target.entity);
            self.held = 0.0;
        }
        self.held += dt;
        if self.held >= target.hold_seconds {
            (self.target, self.held) = (None, 0.0);
            return Some(target.entity);
        }
        None
    }

    /// How far along the job is, 0 to 1 (for the client to show).
    pub fn fraction(&self, hold_seconds: f32) -> f32 {
        (self.held / hold_seconds.max(0.01)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(position: Vec3) -> Workable {
        Workable {
            entity: Entity::from_raw(7, 0),
            position,
            hold_seconds: 2.0,
        }
    }

    #[test]
    fn only_things_in_reach_and_in_view_count() {
        let config = InteractConfig::default();
        let feet = Vec3::ZERO;
        let ahead = thing(Vec3::new(0.0, 1.2, -1.0)); // yaw 0 faces -Z
        assert!(facing(feet, 0.0, -0.3, &config, &[ahead]).is_some());
        assert!(
            facing(feet, std::f32::consts::PI, 0.0, &config, &[ahead]).is_none(),
            "behind"
        );
        let far = thing(Vec3::new(0.0, 1.6, -5.0));
        assert!(
            facing(feet, 0.0, 0.0, &config, &[far]).is_none(),
            "out of reach"
        );
    }

    #[test]
    fn holding_finishes_the_job_letting_go_starts_over() {
        let target = Some(thing(Vec3::ZERO));
        let mut a = PlayerAction::default();
        // Same at 30 and 60 Hz: done once 2 s are held.
        for hz in [30.0f32, 60.0] {
            a = PlayerAction::default();
            let mut done_at = None;
            for i in 1..=(3.0 * hz) as usize {
                if a.step(true, target, 1.0 / hz).is_some() {
                    done_at = Some(i as f32 / hz);
                    break;
                }
            }
            let t = done_at.unwrap();
            assert!((t - 2.0).abs() <= 1.0 / hz + 1e-4, "done at {t} at {hz} Hz");
        }
        a.step(true, target, 1.5);
        a.step(false, target, 0.1);
        assert_eq!(a.held, 0.0, "letting go starts over");
    }

    #[test]
    fn a_switch_flips_once_per_press() {
        let switch = Some(Workable {
            hold_seconds: 0.0,
            ..thing(Vec3::ZERO)
        });
        let mut a = PlayerAction::default();
        let presses = [true, true, true, false, true, false, false, true];
        let done: Vec<bool> = presses
            .iter()
            .map(|&held| a.step(held, switch, 1.0 / 60.0).is_some())
            .collect();
        assert_eq!(done, [true, false, false, false, true, false, false, true]);
        // Holding interact while turning to face it isn't a press.
        let mut a = PlayerAction::default();
        assert!(a.step(true, None, 1.0 / 60.0).is_none());
        assert!(a.step(true, switch, 1.0 / 60.0).is_none());
    }
}
