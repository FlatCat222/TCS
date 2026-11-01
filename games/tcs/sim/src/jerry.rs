//! Jerry, the fire dragon (GDD 9, D-093): at most one visit a night. He
//! shows first as a glow on the horizon and flies past the ship in a straight
//! line, near or far, and away over the other horizon (D-103: he passes by;
//! circling would mean he had seen the ship). He doesn't seek out light, but light
//! decides how far off he can see the ship: lit, from far away; dark, only
//! when his path passes close. A gunshot gives the ship away for a moment,
//! and fog shortens his sight as it does the player's.
//!
//! While he can see the ship a hidden suspicion builds (slowly: time to get
//! to the lights, not time to relax), and falls, more slowly, while he
//! can't. The player reads it from what he does: turning toward the ship,
//! then roaring. When it is full he comes in and breathes fire along the
//! ship once ([`JerryEvent::Breath`]), then leaves. What the breath breaks is
//! up to the sim (`Sim::run_jerry`).
//!
//! His pass is a straight line in ship space at a fixed height, set when he
//! arrives (where it comes closest, how close, which way he flies); where he
//! is is kept as a bearing and a distance from the ship. Tunables are in `config/jerry.ron`.

use bevy_reflect::Reflect;
use engine_core::math::Vec3;
use serde::{Deserialize, Serialize};

use crate::rng::SimRng;

/// Jerry's tunables (`config/jerry.ron`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct JerryConfig {
    /// Chance (0 to 1) that he comes on a given night.
    pub night_chance: f32,
    /// When he can come, as points in the night (progress, 0 to 1).
    pub window: (f32, f32),
    /// Height above the ship's deck level he flies at, meters.
    pub altitude: f32,
    /// Where he first shows (the glow on the horizon), meters from the ship.
    pub horizon_distance: f32,
    /// How fast he flies past, meters a second.
    pub speed: f32,
    /// How close his pass comes to the ship, meters (picked each visit):
    /// some visits pass close, most don't.
    pub pass_distance: (f32, f32),
    /// Seconds from breathing fire to gone over the horizon.
    pub leave_seconds: f32,
    /// How far off he can see the ship with its lights on, and dark, meters.
    pub lit_sight: f32,
    pub dark_sight: f32,
    /// Fog caps his sight at the sea state's `fog_end` times this.
    pub fog_sight: f32,
    /// A gunshot shows the ship as if lit for this many seconds.
    pub shot_reveal_seconds: f32,
    /// A shot aimed within this many degrees of him counts as shooting at
    /// him: it does him no harm, but adds `shot_at_suspicion` (0 to 1).
    pub shot_at_degrees: f32,
    pub shot_at_suspicion: f32,
    /// Seconds of seeing the ship to fill his suspicion from nothing, and of
    /// not seeing it to empty it again.
    pub suspicion_rise_seconds: f32,
    pub suspicion_fall_seconds: f32,
    /// With only the lights below deck on, it empties more slowly: over
    /// this many seconds instead (GDD 6.4, D-105).
    pub inside_lights_fall_seconds: f32,
    /// Seconds of seeing a dark ship (a close pass, lights out, no shot) to
    /// fill it: slower, so a close pass is a scare the player can ride out,
    /// unless something gives the ship away (D-098).
    pub dark_suspicion_rise_seconds: f32,
    /// From this much suspicion he turns toward the ship, and from this much
    /// he roars (what the player reads him by).
    pub turn_at: f32,
    pub roar_at: f32,
    /// Seconds from full suspicion to the breath, coming in, and how close
    /// he comes, meters.
    pub attack_seconds: f32,
    pub breath_distance: f32,
    /// The breath loosens this many crates' lashings (picked between) to
    /// this much (a lashing below the cargo's `loose_below` is loose).
    pub loosened_crates: (u32, u32),
    pub loosened_lashing: f32,
    /// The breath throws the COMPASS™ this far off course, degrees.
    pub compass_error_degrees: f32,
    /// Anyone on the open deck blacks out for this many seconds.
    pub blackout_seconds: f32,
    /// Something solid within this many meters above a player's head shelters
    /// them from the breath.
    pub shelter_height: f32,
    /// Presentation only (the sim ignores them): how long his body is,
    /// meters (the rest of the greybox figure scales with it), how his wings
    /// beat (times a second, and degrees up and down), and how much fog
    /// his fire gets (0 to 1: lower glows through more of it).
    pub body_length: f32,
    pub wing_beat_hz: f32,
    pub wing_beat_degrees: f32,
    pub glow_fog: f32,
    /// His glow never looks smaller than this, degrees across (so it shows
    /// as a few pixels on the horizon; up close it hides inside him).
    pub glow_min_degrees: f32,
    /// The glow he casts on the horizon, over the sky and the fog in his
    /// direction (D-102). Presentation only.
    pub horizon_glow: HorizonGlowConfig,
}

/// Jerry's glow on the horizon (D-102): full while he is far off, fading as
/// he comes close (by then he is in plain sight), faded in as he first shows
/// and out as he goes. Presentation only: the sim ignores it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HorizonGlowConfig {
    /// 0 to 1 at full.
    pub strength: f32,
    /// How far it reaches to either side of him, and above and below the
    /// horizon, in degrees.
    pub width_degrees: f32,
    pub height_degrees: f32,
    /// Full from this distance out; fading to `near_strength` at
    /// `near_distance`, meters.
    pub full_distance: f32,
    pub near_distance: f32,
    pub near_strength: f32,
    /// Seconds to fade in as he first shows, and out as he goes.
    pub fade_seconds: f32,
}

impl Default for HorizonGlowConfig {
    fn default() -> Self {
        Self {
            strength: 1.0,
            width_degrees: 70.0,
            height_degrees: 14.0,
            full_distance: 250.0,
            near_distance: 40.0,
            near_strength: 0.3,
            fade_seconds: 4.0,
        }
    }
}

impl Default for JerryConfig {
    fn default() -> Self {
        Self {
            night_chance: 0.7,
            window: (0.25, 0.75),
            altitude: 30.0,
            horizon_distance: 1000.0,
            speed: 22.0,
            pass_distance: (60.0, 220.0),
            leave_seconds: 25.0,
            lit_sight: 350.0,
            dark_sight: 90.0,
            fog_sight: 1.0,
            shot_reveal_seconds: 3.0,
            shot_at_degrees: 8.0,
            shot_at_suspicion: 0.5,
            suspicion_rise_seconds: 20.0,
            suspicion_fall_seconds: 40.0,
            inside_lights_fall_seconds: 60.0,
            dark_suspicion_rise_seconds: 45.0,
            turn_at: 0.35,
            roar_at: 0.7,
            attack_seconds: 6.0,
            breath_distance: 15.0,
            loosened_crates: (2, 4),
            loosened_lashing: 0.15,
            compass_error_degrees: 35.0,
            blackout_seconds: 15.0,
            shelter_height: 12.0,
            body_length: 20.0,
            wing_beat_hz: 0.4,
            wing_beat_degrees: 30.0,
            glow_fog: 0.3,
            glow_min_degrees: 1.2,
            horizon_glow: HorizonGlowConfig::default(),
        }
    }
}

impl JerryConfig {
    /// When he comes on a night drawn from `rng`, as a point in the night
    /// (progress), or none if he stays away.
    pub fn schedule(&self, rng: &mut SimRng) -> Option<f64> {
        let roll = rng.next_f32();
        let (lo, hi) = self.window;
        let at = rng.range(lo, hi.max(lo));
        (roll < self.night_chance).then_some(f64::from(at))
    }
}

/// Where Jerry is in his visit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Reflect)]
pub enum JerryPhase {
    /// Not about.
    #[default]
    Gone,
    /// Flying past, from one horizon to the other.
    Passing,
    /// Coming in to breathe fire.
    Attacking,
    /// Off over the horizon.
    Leaving,
}

/// What he is doing, as the player reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JerryMood {
    /// Hasn't noticed the ship (or not enough to show it).
    Unaware,
    /// Turned toward the ship.
    Turning,
    /// Roaring: very nearly coming in.
    Roaring,
    /// Coming in.
    Attacking,
}

/// Something that happened to Jerry this tick, for the sim to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JerryEvent {
    /// He showed on the horizon.
    Appeared,
    /// He saw the ship for good and is coming in.
    Spotted,
    /// He breathed fire along the ship.
    Breath,
    /// He is gone over the horizon.
    Gone,
}

/// What Jerry can see by this tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sight {
    /// Lights that show from outside the ship are on.
    pub lights_on: bool,
    /// Lights that don't show from outside (below deck) are on (D-105).
    pub inside_lights_on: bool,
    /// The sea state's fog end, meters.
    pub fog_end: f32,
}

/// Jerry's state (sim state, on his own entity).
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct Jerry {
    pub phase: JerryPhase,
    /// Seconds into the current phase, and how long it lasts.
    pub timer: f32,
    pub phase_seconds: f32,
    /// Where he is: the bearing from the ship (radians, ship space; 0 is
    /// dead ahead, toward -Z) and the distance, meters.
    pub bearing: f32,
    pub distance: f32,
    /// The distance when the current phase began (attacking and leaving go
    /// from there).
    pub from_distance: f32,
    /// This visit's pass: the bearing of its closest point, how close that
    /// is (meters), which way he flies along it (+1 or -1), and how far
    /// along it he is (meters from the closest point, negative before it).
    pub pass_bearing: f32,
    pub pass_distance: f32,
    pub side: f32,
    pub along: f32,
    /// 0 to 1: how sure he is there's a ship out there.
    pub suspicion: f32,
    /// Seconds left of a gunshot giving the ship away.
    pub reveal_left: f32,
    /// He sees the ship right now.
    pub sees_ship: bool,
    /// He has breathed fire this visit.
    pub breathed: bool,
    /// Visits and breaths in all (the client reacts to changes).
    pub visits: u32,
    pub breaths: u32,
}

impl Jerry {
    /// He is about (from the glow on the horizon until he is gone).
    pub fn present(&self) -> bool {
        self.phase != JerryPhase::Gone
    }

    /// A visit begins: a glow on the horizon, at the start of a pass picked
    /// now (where it comes closest, how close, which way he flies).
    pub fn arrive(&mut self, config: &JerryConfig, rng: &mut SimRng) {
        let (lo, hi) = config.pass_distance;
        *self = Self {
            visits: self.visits + 1,
            breaths: self.breaths,
            pass_bearing: rng.range(-std::f32::consts::PI, std::f32::consts::PI),
            side: if rng.next_f32() < 0.5 { -1.0 } else { 1.0 },
            pass_distance: rng.range(lo, hi.max(lo)),
            ..Self::default()
        };
        self.start_pass(config);
    }

    /// Starts this visit's pass at the horizon (`pass_bearing`,
    /// `pass_distance`, and `side` already set): the whole line, horizon to
    /// horizon, at `speed`.
    pub fn start_pass(&mut self, config: &JerryConfig) {
        let half = self.half_pass(config);
        self.enter(JerryPhase::Passing, config.horizon_distance);
        self.phase_seconds = 2.0 * half / config.speed.max(0.1);
        self.along = -half;
        self.place_on_pass();
    }

    /// Half the pass's length, meters: from the horizon to its closest point.
    fn half_pass(&self, config: &JerryConfig) -> f32 {
        let r = config.horizon_distance;
        let d = self.pass_distance.min(r);
        (r * r - d * d).max(0.0).sqrt()
    }

    /// The way he flies along his pass, ship space (unit, level).
    pub fn pass_direction(&self) -> Vec3 {
        let b = self.pass_bearing;
        Vec3::new(b.cos(), 0.0, -b.sin()) * self.side
    }

    /// Sets his bearing and distance from where he is along his pass.
    fn place_on_pass(&mut self) {
        let b = self.pass_bearing;
        let closest = Vec3::new(-b.sin(), 0.0, -b.cos()) * self.pass_distance;
        let p = closest + self.pass_direction() * self.along;
        self.distance = p.length();
        self.bearing = (-p.x).atan2(-p.z);
    }

    fn enter(&mut self, phase: JerryPhase, from: f32) {
        self.phase = phase;
        self.timer = 0.0;
        self.from_distance = from;
        self.distance = from;
    }

    /// Where he is, ship space.
    pub fn position(&self, config: &JerryConfig) -> Vec3 {
        Vec3::new(
            -self.bearing.sin() * self.distance,
            config.altitude,
            -self.bearing.cos() * self.distance,
        )
    }

    /// What the player reads from him.
    pub fn mood(&self, config: &JerryConfig) -> JerryMood {
        if self.phase == JerryPhase::Attacking {
            JerryMood::Attacking
        } else if self.suspicion >= config.roar_at {
            JerryMood::Roaring
        } else if self.suspicion >= config.turn_at {
            JerryMood::Turning
        } else {
            JerryMood::Unaware
        }
    }

    /// How far off he can see the ship right now, meters.
    pub fn sight_range(&self, config: &JerryConfig, sight: Sight) -> f32 {
        let range = if sight.lights_on || self.reveal_left > 0.0 {
            config.lit_sight
        } else {
            config.dark_sight
        };
        range.min(sight.fog_end * config.fog_sight)
    }

    /// A gunshot from `eye` along `dir` (ship space). It gives the ship away
    /// for a moment; aimed at him, it also brings him in faster.
    pub fn shot(&mut self, config: &JerryConfig, eye: Vec3, dir: Vec3) {
        if !self.watching() {
            return;
        }
        self.reveal_left = config.shot_reveal_seconds.max(self.reveal_left);
        let to = self.position(config) - eye;
        if to.length_squared() > 1e-6
            && dir.angle_between(to) <= config.shot_at_degrees.to_radians()
        {
            self.suspicion = (self.suspicion + config.shot_at_suspicion).min(1.0);
        }
    }

    /// He is looking for the ship (passing): when he can notice it.
    fn watching(&self) -> bool {
        self.phase == JerryPhase::Passing
    }

    /// One tick.
    pub fn step(&mut self, config: &JerryConfig, sight: Sight, dt: f32) -> Option<JerryEvent> {
        if !self.present() {
            return None;
        }
        let appeared = self.phase == JerryPhase::Passing && self.timer == 0.0;
        self.timer += dt;
        let mut event = appeared.then_some(JerryEvent::Appeared);

        // He moves.
        match self.phase {
            JerryPhase::Gone => {}
            JerryPhase::Passing => {
                let s = fraction(self.timer, self.phase_seconds);
                self.along = self.half_pass(config) * (2.0 * s - 1.0);
                self.place_on_pass();
                if s >= 1.0 {
                    return Some(self.gone());
                }
            }
            JerryPhase::Attacking => {
                let s = fraction(self.timer, config.attack_seconds);
                self.distance = lerp(self.from_distance, config.breath_distance, s);
                if s >= 1.0 {
                    self.breathed = true;
                    self.breaths += 1;
                    self.enter(JerryPhase::Leaving, config.breath_distance);
                    event = Some(JerryEvent::Breath);
                }
            }
            JerryPhase::Leaving => {
                let s = fraction(self.timer, config.leave_seconds);
                self.distance = lerp(self.from_distance, config.horizon_distance, s);
                if s >= 1.0 {
                    return Some(self.gone());
                }
            }
        }

        // He looks.
        self.sees_ship = self.watching() && self.distance <= self.sight_range(config, sight);
        self.reveal_left = (self.reveal_left - dt).max(0.0);
        if self.watching() {
            if self.sees_ship {
                let lit = sight.lights_on || self.reveal_left > 0.0;
                let rise = if lit {
                    config.suspicion_rise_seconds
                } else {
                    config.dark_suspicion_rise_seconds
                };
                self.suspicion += dt / rise.max(0.1);
            } else {
                let fall = if sight.inside_lights_on {
                    config.inside_lights_fall_seconds
                } else {
                    config.suspicion_fall_seconds
                };
                self.suspicion -= dt / fall.max(0.1);
            }
            self.suspicion = self.suspicion.clamp(0.0, 1.0);
            if self.suspicion >= 1.0 && !self.breathed {
                self.enter(JerryPhase::Attacking, self.distance);
                event = Some(JerryEvent::Spotted);
            }
        }
        event
    }

    /// He is over the horizon: the visit ends.
    fn gone(&mut self) -> JerryEvent {
        self.phase = JerryPhase::Gone;
        self.sees_ship = false;
        self.reveal_left = 0.0;
        JerryEvent::Gone
    }
}

fn fraction(t: f32, seconds: f32) -> f32 {
    if seconds <= 0.0 {
        1.0
    } else {
        (t / seconds).clamp(0.0, 1.0)
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLEAR: f32 = 900.0;

    fn sight(lights_on: bool) -> Sight {
        Sight {
            lights_on,
            inside_lights_on: false,
            fog_end: CLEAR,
        }
    }

    /// A visit whose pass comes no closer than `d` meters.
    fn visit_at(config: &JerryConfig, d: f32) -> Jerry {
        let mut j = Jerry::default();
        j.arrive(config, &mut SimRng::new(3));
        j.pass_distance = d;
        j.start_pass(config);
        j
    }

    /// A visit that never passes close (the farthest pass the config allows).
    fn visit(config: &JerryConfig) -> Jerry {
        visit_at(config, config.pass_distance.1)
    }

    /// Steps a dark ship's visit until he is within his lit sight but out of
    /// his dark sight.
    fn into_lit_sight(j: &mut Jerry, config: &JerryConfig) {
        while j.distance > config.lit_sight - 10.0 {
            j.step(config, sight(false), 1.0 / 60.0);
        }
        assert!(j.distance > config.dark_sight);
        assert_eq!(j.phase, JerryPhase::Passing);
    }

    /// Runs until he is gone (or `limit` seconds); the events seen.
    fn run(
        j: &mut Jerry,
        config: &JerryConfig,
        sight: Sight,
        hz: f32,
        limit: f32,
    ) -> Vec<(f32, JerryEvent)> {
        let mut events = Vec::new();
        let mut t = 0.0;
        while j.present() && t < limit {
            if let Some(e) = j.step(config, sight, 1.0 / hz) {
                events.push((t, e));
            }
            t += 1.0 / hz;
        }
        events
    }

    fn kinds(events: &[(f32, JerryEvent)]) -> Vec<JerryEvent> {
        events.iter().map(|&(_, e)| e).collect()
    }

    /// A straight line past the ship (D-103): in from the horizon, nearest
    /// at the middle, out over the horizon on the other side.
    #[test]
    fn he_flies_straight_past() {
        let config = JerryConfig::default();
        let mut j = visit_at(&config, 150.0);
        assert!((j.distance - config.horizon_distance).abs() < 1.0);
        let start = j.position(&config);
        let blind = Sight {
            lights_on: false,
            inside_lights_on: false,
            fog_end: 0.0,
        };
        let (mut nearest, mut t) = (f32::MAX, 0.0);
        let mut points = Vec::new();
        while j.present() {
            j.step(&config, blind, 1.0 / 60.0);
            t += 1.0 / 60.0;
            if j.present() {
                nearest = nearest.min(j.distance);
                points.push(j.position(&config));
            }
        }
        assert!((nearest - 150.0).abs() < 1.0, "nearest {nearest} m");
        let end = *points.last().unwrap();
        assert!(
            start.distance(end) > 1.8 * config.horizon_distance,
            "across the sea"
        );
        // Every point on the line from start to end.
        let line = (end - start).normalize();
        for p in &points {
            let off = (*p - start) - line * (*p - start).dot(line);
            assert!(off.length() < 0.5, "{p:?} off the line");
        }
        let expected =
            2.0 * (config.horizon_distance.powi(2) - 150.0f32.powi(2)).sqrt() / config.speed;
        assert!((t - expected).abs() < 0.1, "{t} s, expected {expected} s");
    }

    #[test]
    fn a_lit_ship_is_seen_and_breathed_on() {
        let config = JerryConfig::default();
        let mut j = visit(&config);
        let events = run(&mut j, &config, sight(true), 60.0, 300.0);
        assert_eq!(
            kinds(&events),
            [
                JerryEvent::Appeared,
                JerryEvent::Spotted,
                JerryEvent::Breath,
                JerryEvent::Gone
            ]
        );
        // The warning: some seconds from the glow before he can see the
        // ship, then the slow build-up.
        let spotted = events[1].0;
        let d = config.pass_distance.1;
        let to_closest = (config.horizon_distance.powi(2) - d * d).sqrt();
        let in_sight = (config.lit_sight.powi(2) - d * d).sqrt();
        let can_see = (to_closest - in_sight) / config.speed;
        let expected = can_see + config.suspicion_rise_seconds;
        assert!(
            (spotted - expected).abs() < 0.5,
            "spotted after {spotted} s, expected about {expected} s"
        );
        assert!(spotted > 40.0, "time to get to the lights: {spotted} s");
        assert_eq!(j.breaths, 1);
    }

    #[test]
    fn a_dark_ship_he_never_passes_close_to_goes_unseen() {
        let config = JerryConfig::default();
        let mut j = visit(&config);
        let events = run(&mut j, &config, sight(false), 60.0, 300.0);
        assert_eq!(kinds(&events), [JerryEvent::Appeared, JerryEvent::Gone]);
        assert_eq!(j.suspicion, 0.0);
        assert_eq!(j.breaths, 0);
    }

    #[test]
    fn a_close_pass_can_see_even_a_dark_ship() {
        let config = JerryConfig::default();
        let mut j = visit_at(&config, 20.0);
        let mut seen = false;
        while j.present() {
            j.step(&config, sight(false), 1.0 / 60.0);
            seen |= j.sees_ship;
        }
        assert!(seen);
    }

    /// The closest pass the config allows glimpses a dark ship, but too
    /// briefly to make him sure of anything: he flies on (D-098, D-103).
    #[test]
    fn the_closest_pass_glimpses_a_dark_ship_and_flies_on() {
        let config = JerryConfig::default();
        let mut j = visit_at(&config, config.pass_distance.0);
        let (mut seen, mut most) = (0.0, 0.0f32);
        while j.present() {
            j.step(&config, sight(false), 1.0 / 60.0);
            if j.sees_ship {
                seen += 1.0 / 60.0;
            }
            most = most.max(j.suspicion);
        }
        assert!(seen > 2.0, "seen for {seen} s");
        assert!(most > 0.0 && most < config.turn_at, "most {most}");
        assert_eq!(j.breaths, 0);
    }

    #[test]
    fn going_dark_lets_suspicion_fall_more_slowly_than_it_rose() {
        let config = JerryConfig::default();
        let mut j = visit(&config);
        // Lit until he is half sure, then dark.
        while j.suspicion < 0.5 {
            j.step(&config, sight(true), 1.0 / 60.0);
        }
        let mut dark = 0.0;
        while j.suspicion > 0.0 && j.present() {
            j.step(&config, sight(false), 1.0 / 60.0);
            dark += 1.0 / 60.0;
        }
        let expected = 0.5 * config.suspicion_fall_seconds;
        assert!((dark - expected).abs() < 0.5, "{dark} s to forget");
        assert!(dark > 0.5 * config.suspicion_rise_seconds);
        assert!(!j.breathed);
    }

    /// With only the lights below deck on, he forgets the ship more slowly
    /// than with the ship fully dark (GDD 6.4, D-105).
    #[test]
    fn lights_below_deck_slow_his_forgetting() {
        let config = JerryConfig::default();
        let forget = |inside_lights_on: bool| {
            let mut j = visit(&config);
            while j.suspicion < 0.5 {
                j.step(&config, sight(true), 1.0 / 60.0);
            }
            let below = Sight {
                inside_lights_on,
                ..sight(false)
            };
            let mut t = 0.0;
            while j.suspicion > 0.0 && j.present() {
                j.step(&config, below, 1.0 / 60.0);
                t += 1.0 / 60.0;
            }
            t
        };
        let (dark, below) = (forget(false), forget(true));
        assert!((dark - 0.5 * config.suspicion_fall_seconds).abs() < 0.5);
        assert!((below - 0.5 * config.inside_lights_fall_seconds).abs() < 0.5);
        assert!(below > dark);
    }

    #[test]
    fn he_reads_as_turning_then_roaring() {
        let config = JerryConfig::default();
        let mut j = visit(&config);
        let mut moods = Vec::new();
        while j.phase != JerryPhase::Leaving {
            j.step(&config, sight(true), 1.0 / 60.0);
            let mood = j.mood(&config);
            if moods.last() != Some(&mood) {
                moods.push(mood);
            }
        }
        assert_eq!(
            moods,
            [
                JerryMood::Unaware,
                JerryMood::Turning,
                JerryMood::Roaring,
                JerryMood::Attacking,
                // Leaving, still sure.
                JerryMood::Roaring
            ]
        );
    }

    #[test]
    fn a_gunshot_gives_a_dark_ship_away_for_a_moment() {
        let config = JerryConfig::default();
        let mut j = visit(&config);
        into_lit_sight(&mut j, &config);
        assert!(!j.sees_ship);
        // A shot straight down at the deck (not at him).
        j.shot(&config, Vec3::ZERO, Vec3::NEG_Y);
        let mut seen = 0.0;
        for _ in 0..60 * 10 {
            j.step(&config, sight(false), 1.0 / 60.0);
            if j.sees_ship {
                seen += 1.0 / 60.0;
            }
        }
        assert!(
            (seen - config.shot_reveal_seconds).abs() < 0.1,
            "seen for {seen} s"
        );
    }

    #[test]
    fn shooting_at_him_brings_him_in_faster() {
        let config = JerryConfig::default();
        let mut j = visit(&config);
        into_lit_sight(&mut j, &config);
        let eye = Vec3::Y * 2.0;
        j.shot(&config, eye, j.position(&config) - eye);
        assert!((j.suspicion - config.shot_at_suspicion).abs() < 1e-6);
        // A miss well wide of him only gives the ship away.
        let before = j.suspicion;
        j.shot(&config, eye, -(j.position(&config) - eye));
        assert_eq!(j.suspicion, before);
    }

    #[test]
    fn fog_hides_the_ship_from_him_too() {
        let config = JerryConfig::default();
        let mut j = visit(&config);
        let foggy = Sight {
            lights_on: true,
            inside_lights_on: false,
            fog_end: config.pass_distance.1 - 20.0,
        };
        let events = run(&mut j, &config, foggy, 60.0, 300.0);
        assert_eq!(kinds(&events), [JerryEvent::Appeared, JerryEvent::Gone]);
    }

    #[test]
    fn the_same_visit_at_30_and_60_hz() {
        let config = JerryConfig::default();
        let at = |hz: f32| {
            let mut j = visit(&config);
            let events = run(&mut j, &config, sight(true), hz, 300.0);
            (events, j)
        };
        let (a, ja) = at(30.0);
        let (b, jb) = at(60.0);
        assert_eq!(kinds(&a), kinds(&b));
        for (x, y) in a.iter().zip(&b) {
            assert!((x.0 - y.0).abs() < 0.1, "{a:?} vs {b:?}");
        }
        assert!((ja.bearing - jb.bearing).abs() < 0.01);
    }

    #[test]
    fn about_seven_nights_in_ten_have_a_visit_in_the_window() {
        let config = JerryConfig::default();
        let mut rng = SimRng::new(11);
        let nights: Vec<Option<f64>> = (0..1000).map(|_| config.schedule(&mut rng)).collect();
        let visits = nights.iter().flatten().count();
        assert!((640..760).contains(&visits), "{visits} of 1000");
        for &at in nights.iter().flatten() {
            assert!((0.25..=0.75).contains(&at), "{at}");
        }
    }
}
