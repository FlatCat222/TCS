//! Skeletons (GDD 8, D-079): they climb the hull from the sea, step aboard
//! dripping, dawdle about the main deck (wander, stop, sometimes the wrong
//! way), then go down to the hold and smash crates one at a time until
//! stopped.
//!
//! The director schedules them by phase of the night from the voyage's
//! seed ([`schedule`]); [`step`] moves one skeleton through its night.
//! Tunables are in `config/skeletons.ron`. Times are seconds and speeds
//! meters per second, so 30 and 60 Hz agree.

use bevy_reflect::Reflect;
use engine_core::math::Vec3;
use engine_ecs::Entity;
use serde::{Deserialize, Serialize};

use crate::nav::NavGraph;
use crate::rng::SimRng;
use crate::voyage::PhaseConfig;

/// `config/skeletons.ron`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SkeletonConfig {
    /// How many skeletons come in each phase of the night (the voyage's
    /// phases, in order): a range, picked from the voyage's seed.
    pub per_phase: Vec<(u32, u32)>,
    /// The night's first skeleton comes within this many seconds of dusk
    /// (but never later than it would have), so every night opens with a
    /// visitor (D-114).
    pub first_within_seconds: f32,
    /// At most this many at once; the next waits until one is gone.
    pub max_aboard: u32,
    /// Where along the ship they climb (ship-space z range, the open main
    /// deck), on either side.
    pub board_z: (f32, f32),
    /// The climb up the hull: from below the waterline to the rail, at
    /// this distance out from the centerline.
    pub hull_x: f32,
    pub climb_from_y: f32,
    pub rail_y: f32,
    /// Where they land on the deck (distance from the centerline, deck
    /// height).
    pub deck_x: f32,
    pub deck_y: f32,
    pub climb_seconds: f32,
    /// Over the rail and down onto the deck.
    pub board_seconds: f32,
    pub walk_speed: f32,
    pub ladder_speed: f32,
    /// How many places they wander to before heading for the cargo.
    pub wanders: (u32, u32),
    /// How long they stand about at each place.
    pub pause_seconds: (f32, f32),
    /// The nav points (`ship.ron`) they wander between.
    pub wander_points: Vec<String>,
    /// The chance that a skeleton done dawdling goes for the electrical
    /// panel instead of the cargo (while the electrics are intact; D-088).
    pub panel_chance: f32,
    /// Seconds of hitting to break a crate (or the panel).
    pub smash_seconds: f32,
    /// How far from a crate's side they stand to hit it.
    pub smash_gap: f32,
    /// A player closer than this (on the same deck) gets swung at: a
    /// wind-up, then the swing lands if the player is still within
    /// `hit_reach` and in front (within `hit_cone_degrees` either side).
    /// Then a pause before getting back to it.
    pub attack_reach: f32,
    pub hit_reach: f32,
    pub hit_cone_degrees: f32,
    /// Each wind-up's length is random: (shortest, most likely, longest),
    /// seconds, usually near the middle value.
    pub windup_seconds: (f32, f32, f32),
    pub recover_seconds: f32,
}

impl Default for SkeletonConfig {
    fn default() -> Self {
        Self {
            per_phase: vec![(3, 3), (3, 5), (5, 7), (2, 3)],
            first_within_seconds: 40.0,
            max_aboard: 3,
            board_z: (-16.0, 6.0),
            hull_x: 5.25,
            climb_from_y: -1.2,
            rail_y: 3.1,
            deck_x: 3.9,
            deck_y: 2.0,
            climb_seconds: 14.0,
            board_seconds: 1.2,
            walk_speed: 1.1,
            ladder_speed: 0.7,
            wanders: (1, 3),
            pause_seconds: (1.0, 4.0),
            wander_points: Vec::new(),
            panel_chance: 0.25,
            smash_seconds: 6.0,
            smash_gap: 0.45,
            attack_reach: 1.6,
            hit_reach: 2.0,
            hit_cone_degrees: 60.0,
            windup_seconds: (0.4, 0.6, 0.7),
            recover_seconds: 0.8,
        }
    }
}

/// What a skeleton is doing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Reflect)]
pub enum SkeletonPhase {
    /// Up the outside of the hull.
    #[default]
    Climbing,
    /// Over the rail onto the deck.
    Boarding,
    /// Walking somewhere for no good reason.
    Wandering,
    /// Standing about.
    Pausing,
    /// Walking to a crate.
    Going,
    /// Hitting a crate.
    Smashing,
    /// Winding up a swing at a player who came too close.
    Swinging,
    /// After the swing, before getting back to it.
    Recovering,
    /// Shot: falling apart (its bones are gone when `timer` runs out).
    Felled,
}

/// A skeleton (sim state). Its `Transform` (ship space, feet) is its
/// position, turned to `yaw`.
#[derive(Debug, Clone, Default, PartialEq, Reflect)]
pub struct Skeleton {
    pub phase: SkeletonPhase,
    /// Seconds left in a timed phase (climbing, boarding, pausing,
    /// smashing).
    pub timer: f32,
    /// Start and end of the climb or the step aboard.
    pub from: Vec3,
    pub to: Vec3,
    /// The points being walked through, and the next one.
    pub route: Vec<Vec3>,
    pub next: u32,
    pub wanders_left: u32,
    /// The crate (or the electrical panel) it is going for.
    pub target: Option<Entity>,
    /// Which way it faces (0 toward the bow, -Z).
    pub yaw: f32,
    /// Meters walked or climbed (the client swings its legs by this).
    pub walked: f32,
    /// The player it is swinging at, and whether to go back to the cargo
    /// afterwards (or wander).
    pub swing_at: Option<Entity>,
    /// This swing's wind-up, seconds.
    pub windup: f32,
    pub back_to_cargo: bool,
}

/// What a skeleton did this tick that the sim must act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkeletonEvent {
    /// Broke this crate (or the electrical panel).
    Smashed(Entity),
    /// Hit this player.
    Hit(Entity),
}

/// A crate as skeletons see it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrateSpot {
    pub entity: Entity,
    /// Floor center, ship space.
    pub position: Vec3,
    pub intact: bool,
}

/// The electrical panel as skeletons see it (D-088).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelSpot {
    pub entity: Entity,
    /// The panel itself, and where a skeleton stands to smash it (ship
    /// space).
    pub position: Vec3,
    pub stand: Vec3,
    /// The electrics are working (there is something to break).
    pub intact: bool,
}

/// What skeletons know about the ship this tick.
pub struct Surroundings<'a> {
    pub config: &'a SkeletonConfig,
    pub nav: &'a NavGraph,
    /// Nav point indices of `config.wander_points`.
    pub wander: &'a [usize],
    pub crates: &'a [CrateSpot],
    /// The electrical panel, if the ship has one.
    pub panel: Option<PanelSpot>,
    /// Half the crate width (x), meters.
    pub crate_half_width: f32,
    /// Players who can be hit (not blacked out): entity and feet.
    pub players: &'a [(Entity, Vec3)],
}

/// When skeletons come (points in the night, progress 0 to 1, sorted): a
/// count per phase from `config.per_phase`, spread through it (one at a
/// random point in each even slot), the first of the night within
/// `first_within_seconds` of dusk on a voyage of `length_seconds`.
pub fn schedule(
    config: &SkeletonConfig,
    phases: &[PhaseConfig],
    night_hours: f32,
    length_seconds: f64,
    rng: &mut SimRng,
) -> Vec<f64> {
    let mut times = Vec::new();
    let mut start = 0.0;
    let first = f64::from(config.first_within_seconds.max(0.0)) / length_seconds.max(1.0);
    for (phase, &(lo, hi)) in phases.iter().zip(&config.per_phase) {
        let end = (f64::from(phase.ends_after_hours) / f64::from(night_hours.max(0.1))).min(0.97);
        let count = lo + (rng.next_u64() % u64::from(hi.saturating_sub(lo) + 1)) as u32;
        // Even slots across the phase, each time somewhere in its slot: spread
        // out, never bunched, still unpredictable.
        let slot = (end - start).max(0.0) / f64::from(count.max(1));
        for i in 0..count {
            // The night's first comes early (the same draw, a narrower slot,
            // so the rest of the night is as it was).
            let width = if times.is_empty() {
                slot.min(first)
            } else {
                slot
            };
            times.push(start + slot * f64::from(i) + width * f64::from(rng.next_f32()));
        }
        start = end;
    }
    times.sort_by(f64::total_cmp);
    times
}

/// Facing along a flat direction (x, z): yaw 0 faces -Z.
fn yaw_toward(d: Vec3) -> f32 {
    (-d.x).atan2(-d.z)
}

impl Skeleton {
    /// A new skeleton at the foot of its climb: on the starboard side if
    /// `side` is positive, port otherwise, at ship-space `z`. Returns it and
    /// where it starts.
    pub fn climbing(config: &SkeletonConfig, side: f32, z: f32) -> (Self, Vec3) {
        let side = side.signum();
        let from = Vec3::new(side * config.hull_x, config.climb_from_y, z);
        let to = Vec3::new(side * config.hull_x, config.rail_y, z);
        (
            Self {
                phase: SkeletonPhase::Climbing,
                timer: config.climb_seconds,
                from,
                to,
                // Facing the hull.
                yaw: yaw_toward(Vec3::new(-side, 0.0, 0.0)),
                ..Self::default()
            },
            from,
        )
    }

    /// Aboard (over the rail, and not shot).
    pub fn aboard(&self) -> bool {
        !matches!(self.phase, SkeletonPhase::Climbing | SkeletonPhase::Felled)
    }

    /// Still a threat (not shot).
    pub fn standing(&self) -> bool {
        self.phase != SkeletonPhase::Felled
    }

    /// Shot: it falls apart for `seconds`, wherever it was (off the hull
    /// into the sea, or onto the deck).
    pub fn fell(&mut self, seconds: f32) {
        self.phase = SkeletonPhase::Felled;
        self.timer = seconds;
        self.target = None;
        self.swing_at = None;
        self.route.clear();
    }

    /// Going about its business on deck or below (it can stop to swing at
    /// someone).
    fn busy_aboard(&self) -> bool {
        matches!(
            self.phase,
            SkeletonPhase::Wandering
                | SkeletonPhase::Pausing
                | SkeletonPhase::Going
                | SkeletonPhase::Smashing
        )
    }

    /// Walks the route for `dt` seconds; true once at its end.
    fn walk(&mut self, position: &mut Vec3, config: &SkeletonConfig, dt: f32) -> bool {
        let mut left = dt;
        while left > 0.0 {
            let Some(&target) = self.route.get(self.next as usize) else {
                return true;
            };
            let d = target - *position;
            let flat = Vec3::new(d.x, 0.0, d.z);
            let climbing = d.y.abs() > flat.length();
            let speed = if climbing {
                config.ladder_speed
            } else {
                config.walk_speed
            }
            .max(0.01);
            let distance = d.length();
            if !climbing && flat.length() > 1e-3 {
                self.yaw = yaw_toward(flat);
            }
            if speed * left >= distance {
                *position = target;
                left -= distance / speed;
                self.walked += distance;
                self.next += 1;
            } else {
                *position += d / distance * speed * left;
                self.walked += speed * left;
                left = 0.0;
            }
        }
        self.next as usize >= self.route.len()
    }

    fn set_route(&mut self, from: Vec3, to: Vec3, nav: &NavGraph) {
        nav.route(from, to, &mut self.route);
        self.next = 0;
    }

    /// Off to a random wander point.
    fn wander(&mut self, position: Vec3, s: &Surroundings<'_>, rng: &mut SimRng) {
        self.phase = SkeletonPhase::Wandering;
        let Some(&point) = pick(s.wander, rng) else {
            self.route.clear();
            return;
        };
        self.set_route(position, s.nav.position(point), s.nav);
    }

    /// Done dawdling: off to the electrical panel (sometimes, while it
    /// works) or the cargo.
    fn go_for_something(&mut self, position: Vec3, s: &Surroundings<'_>, rng: &mut SimRng) {
        if let Some(panel) = s.panel.filter(|p| p.intact)
            && rng.next_f32() < s.config.panel_chance
        {
            self.target = Some(panel.entity);
            self.phase = SkeletonPhase::Going;
            self.set_route(position, panel.stand, s.nav);
            return;
        }
        self.go_for_cargo(position, s, rng);
    }

    /// Where the thing it is going for is, and whether it is still worth
    /// breaking.
    fn target_state(&self, s: &Surroundings<'_>) -> Option<(Vec3, bool)> {
        if let Some(panel) = s.panel.filter(|p| Some(p.entity) == self.target) {
            return Some((panel.position, panel.intact));
        }
        s.crates
            .iter()
            .find(|c| Some(c.entity) == self.target)
            .map(|c| (c.position, c.intact))
    }

    /// Off to a random intact crate; wanders instead if there are none.
    fn go_for_cargo(&mut self, position: Vec3, s: &Surroundings<'_>, rng: &mut SimRng) {
        let intact = s.crates.iter().filter(|c| c.intact).count();
        if intact == 0 {
            self.target = None;
            self.wander(position, s, rng);
            return;
        }
        let k = (rng.next_u64() % intact as u64) as usize;
        let spot = *s
            .crates
            .iter()
            .filter(|c| c.intact)
            .nth(k)
            .expect("k < intact");
        self.target = Some(spot.entity);
        self.phase = SkeletonPhase::Going;
        self.set_route(position, approach(&spot, s), s.nav);
    }
}

/// Where a skeleton stands to hit `spot`: beside it, on the aisle side.
fn approach(spot: &CrateSpot, s: &Surroundings<'_>) -> Vec3 {
    let inward = -spot.position.x.signum();
    spot.position + Vec3::X * inward * (s.crate_half_width + s.config.smash_gap)
}

fn pick<'a, T>(items: &'a [T], rng: &mut SimRng) -> Option<&'a T> {
    if items.is_empty() {
        None
    } else {
        items.get((rng.next_u64() % items.len() as u64) as usize)
    }
}

fn range_u32(rng: &mut SimRng, (lo, hi): (u32, u32)) -> u32 {
    lo + (rng.next_u64() % u64::from(hi.saturating_sub(lo) + 1)) as u32
}

/// The nearest player within `reach` of `position` on the same deck.
fn nearest_player(
    position: Vec3,
    reach: f32,
    players: &[(Entity, Vec3)],
) -> Option<(Entity, Vec3)> {
    players
        .iter()
        .filter(|(_, feet)| (feet.y - position.y).abs() < 1.0)
        .map(|&(e, feet)| (e, feet, flat(feet - position).length()))
        .filter(|&(_, _, d)| d <= reach)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(e, feet, _)| (e, feet))
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

/// Moves one skeleton through `dt` seconds of its night. Returns what it
/// did that the sim must act on (a crate broken, a player hit).
pub fn step(
    sk: &mut Skeleton,
    position: &mut Vec3,
    s: &Surroundings<'_>,
    rng: &mut SimRng,
    dt: f32,
) -> Option<SkeletonEvent> {
    let config = s.config;
    // Someone came too close: it stops what it is doing to swing at them.
    if sk.busy_aboard()
        && let Some((player, feet)) = nearest_player(*position, config.attack_reach, s.players)
    {
        sk.back_to_cargo = matches!(sk.phase, SkeletonPhase::Going | SkeletonPhase::Smashing);
        sk.phase = SkeletonPhase::Swinging;
        let (lo, mode, hi) = config.windup_seconds;
        sk.windup = rng.triangular(lo, mode, hi);
        sk.timer = sk.windup;
        sk.swing_at = Some(player);
        sk.yaw = yaw_toward(flat(feet - *position));
        return None;
    }
    match sk.phase {
        SkeletonPhase::Climbing => {
            sk.timer -= dt;
            let t = 1.0 - (sk.timer / config.climb_seconds.max(0.01)).clamp(0.0, 1.0);
            let before = *position;
            *position = sk.from.lerp(sk.to, t);
            sk.walked += position.distance(before);
            if sk.timer <= 0.0 {
                let side = sk.to.x.signum();
                sk.phase = SkeletonPhase::Boarding;
                sk.timer = config.board_seconds;
                sk.from = sk.to;
                sk.to = Vec3::new(side * config.deck_x, config.deck_y, sk.to.z);
            }
        }
        SkeletonPhase::Boarding => {
            sk.timer -= dt;
            let t = 1.0 - (sk.timer / config.board_seconds.max(0.01)).clamp(0.0, 1.0);
            // An arc over the rail.
            *position = sk.from.lerp(sk.to, t) + Vec3::Y * (t * std::f32::consts::PI).sin() * 0.6;
            if sk.timer <= 0.0 {
                *position = sk.to;
                sk.wanders_left = range_u32(rng, config.wanders);
                sk.wander(*position, s, rng);
            }
        }
        SkeletonPhase::Wandering => {
            if sk.walk(position, config, dt) {
                sk.phase = SkeletonPhase::Pausing;
                let (lo, hi) = config.pause_seconds;
                sk.timer = rng.range(lo, hi.max(lo));
            }
        }
        SkeletonPhase::Pausing => {
            sk.timer -= dt;
            if sk.timer <= 0.0 {
                if sk.wanders_left > 0 {
                    sk.wanders_left -= 1;
                    sk.wander(*position, s, rng);
                } else {
                    sk.go_for_something(*position, s, rng);
                }
            }
        }
        SkeletonPhase::Going => {
            let target = sk.target_state(s);
            if !target.is_some_and(|(_, intact)| intact) {
                // Someone (or the sea) got there first.
                sk.go_for_cargo(*position, s, rng);
            } else if sk.walk(position, config, dt) {
                sk.phase = SkeletonPhase::Smashing;
                sk.timer = config.smash_seconds;
                if let Some((at, _)) = target {
                    sk.yaw = yaw_toward(flat(at - *position));
                }
            }
        }
        SkeletonPhase::Felled => {
            sk.timer -= dt;
        }
        SkeletonPhase::Swinging => {
            let target = s.players.iter().find(|(e, _)| Some(*e) == sk.swing_at);
            sk.timer -= dt;
            if sk.timer > 0.0 {
                // Turning to follow them during the wind-up.
                if let Some(&(_, feet)) = target
                    && flat(feet - *position).length() > 1e-3
                {
                    sk.yaw = yaw_toward(flat(feet - *position));
                }
                return None;
            }
            sk.phase = SkeletonPhase::Recovering;
            sk.timer = config.recover_seconds;
            let player = sk.swing_at.take();
            // It lands only if they are still close and in front.
            let (&(e, feet), Some(_)) = (target?, player) else {
                return None;
            };
            let to = flat(feet - *position);
            let ahead = crate::weapons::direction(sk.yaw, 0.0);
            let in_front = to.length() < 1e-3
                || ahead.angle_between(to.normalize()) <= config.hit_cone_degrees.to_radians();
            if to.length() <= config.hit_reach && (feet.y - position.y).abs() < 1.0 && in_front {
                return Some(SkeletonEvent::Hit(e));
            }
        }
        SkeletonPhase::Recovering => {
            sk.timer -= dt;
            if sk.timer <= 0.0 {
                if sk.back_to_cargo {
                    sk.go_for_cargo(*position, s, rng);
                } else {
                    sk.wander(*position, s, rng);
                }
            }
        }
        SkeletonPhase::Smashing => {
            if !sk.target_state(s).is_some_and(|(_, intact)| intact) {
                sk.go_for_cargo(*position, s, rng);
                return None;
            }
            sk.timer -= dt;
            if sk.timer <= 0.0 {
                let broken = sk.target;
                sk.go_for_cargo(*position, s, rng);
                return broken.map(SkeletonEvent::Smashed);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voyage::VoyageConfig;

    #[test]
    fn each_phase_gets_its_skeletons_seeded_and_in_order() {
        let voyage = VoyageConfig::default();
        let config = SkeletonConfig::default();
        for seed in 0..100 {
            let a = schedule(
                &config,
                &voyage.phases,
                voyage.night_hours,
                voyage.length_seconds,
                &mut SimRng::new(seed),
            );
            let b = schedule(
                &config,
                &voyage.phases,
                voyage.night_hours,
                voyage.length_seconds,
                &mut SimRng::new(seed),
            );
            assert_eq!(a, b);
            let (lo, hi): (u32, u32) = config
                .per_phase
                .iter()
                .fold((0, 0), |(l, h), &(a, b)| (l + a, h + b));
            assert!((lo as usize..=hi as usize).contains(&a.len()));
            assert!(a.windows(2).all(|w| w[0] <= w[1]));
            assert!(a.iter().all(|&t| (0.0..0.97).contains(&t)));
            // Dusk (the first 2 of 10 hours) gets its own share.
            let dusk = a.iter().filter(|&&t| t < 0.2).count() as u32;
            let (lo, hi) = config.per_phase[0];
            assert!((lo..=hi).contains(&dusk), "{dusk} at dusk");
            // The first comes within first_within_seconds of dusk.
            assert!(a[0] * voyage.length_seconds <= f64::from(config.first_within_seconds));
        }
    }
}
