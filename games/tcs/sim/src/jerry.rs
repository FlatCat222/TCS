//! Jerry, the fire dragon (GDD 9, D-093): at most one visit a night. He
//! shows first as a glow on the horizon, comes in to circle the ship at a
//! distance for a while, and leaves. He doesn't seek out light, but light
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
//! His path is kept as a bearing and a distance from the ship, ship space,
//! at a fixed height. Tunables are in `config/jerry.ron`.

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
    /// Seconds from the glow on the horizon to circling the ship.
    pub approach_seconds: f32,
    /// How long he circles, seconds (picked between).
    pub linger_seconds: (f32, f32),
    /// While circling he starts and ends this far off, meters...
    pub circle_distance: f32,
    /// ...and comes in to somewhere in this range at the middle of it
    /// (picked each visit): some visits pass close, most don't.
    pub closest_distance: (f32, f32),
    /// How fast he circles, degrees a second.
    pub circle_degrees_per_second: f32,
    /// Seconds from leaving to gone over the horizon.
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
            approach_seconds: 30.0,
            linger_seconds: (60.0, 90.0),
            circle_distance: 300.0,
            closest_distance: (60.0, 220.0),
            circle_degrees_per_second: 3.0,
            leave_seconds: 25.0,
            lit_sight: 350.0,
            dark_sight: 90.0,
            fog_sight: 1.0,
            shot_reveal_seconds: 3.0,
            shot_at_degrees: 8.0,
            shot_at_suspicion: 0.5,
            suspicion_rise_seconds: 20.0,
            suspicion_fall_seconds: 40.0,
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
    /// From the horizon toward the ship.
    Approaching,
    /// Circling at a distance.
    Circling,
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
    /// The ship's lights are on.
    pub lights_on: bool,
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
    /// This visit's closest pass while circling, meters.
    pub closest: f32,
    /// +1 or -1: which way he circles.
    pub circle_sign: f32,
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

    /// A visit begins: a glow on the horizon at a random bearing.
    pub fn arrive(&mut self, config: &JerryConfig, rng: &mut SimRng) {
        let (lo, hi) = config.closest_distance;
        *self = Self {
            visits: self.visits + 1,
            breaths: self.breaths,
            bearing: rng.range(-std::f32::consts::PI, std::f32::consts::PI),
            circle_sign: if rng.next_f32() < 0.5 { -1.0 } else { 1.0 },
            closest: rng.range(lo, hi.max(lo)),
            ..Self::default()
        };
        // How long he circles is picked now too, so the visit is set once
        // it starts.
        let (lo, hi) = config.linger_seconds;
        self.phase_seconds = rng.range(lo, hi.max(lo));
        self.enter(JerryPhase::Approaching, config.horizon_distance);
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

    /// He is looking for the ship (approaching or circling): the phases in
    /// which he can notice it.
    fn watching(&self) -> bool {
        matches!(self.phase, JerryPhase::Approaching | JerryPhase::Circling)
    }

    /// One tick.
    pub fn step(&mut self, config: &JerryConfig, sight: Sight, dt: f32) -> Option<JerryEvent> {
        if !self.present() {
            return None;
        }
        let appeared = self.phase == JerryPhase::Approaching && self.timer == 0.0;
        self.timer += dt;
        let mut event = appeared.then_some(JerryEvent::Appeared);

        // He moves.
        match self.phase {
            JerryPhase::Gone => {}
            JerryPhase::Approaching => {
                let s = fraction(self.timer, config.approach_seconds);
                self.distance = lerp(self.from_distance, config.circle_distance, s);
                if s >= 1.0 {
                    self.enter(JerryPhase::Circling, config.circle_distance);
                }
            }
            JerryPhase::Circling => {
                let s = fraction(self.timer, self.phase_seconds);
                // In to his closest pass at the middle, and out again.
                let dip = (s * std::f32::consts::PI).sin();
                self.distance = lerp(config.circle_distance, self.closest, dip);
                self.bearing +=
                    self.circle_sign * config.circle_degrees_per_second.to_radians() * dt;
                if s >= 1.0 {
                    self.enter(JerryPhase::Leaving, self.distance);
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
                    self.phase = JerryPhase::Gone;
                    self.sees_ship = false;
                    self.reveal_left = 0.0;
                    return Some(JerryEvent::Gone);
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
                self.suspicion -= dt / config.suspicion_fall_seconds.max(0.1);
            }
            self.suspicion = self.suspicion.clamp(0.0, 1.0);
            if self.suspicion >= 1.0 && !self.breathed {
                self.enter(JerryPhase::Attacking, self.distance);
                event = Some(JerryEvent::Spotted);
            }
        }
        event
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
            fog_end: CLEAR,
        }
    }

    /// A visit that never passes close (closest pass at the circling
    /// distance).
    fn visit(config: &JerryConfig) -> Jerry {
        let mut j = Jerry::default();
        j.arrive(config, &mut SimRng::new(3));
        j.closest = config.circle_distance;
        j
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
        let can_see = config.approach_seconds * (config.horizon_distance - config.lit_sight)
            / (config.horizon_distance - config.circle_distance);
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
        let mut j = visit(&config);
        j.closest = 20.0;
        let mut seen = false;
        while j.present() {
            j.step(&config, sight(false), 1.0 / 60.0);
            seen |= j.sees_ship;
        }
        assert!(seen);
    }

    /// The closest, longest pass the config allows sees a dark ship for
    /// longer than a lit one takes to fill his suspicion, but a dark ship
    /// fills it more slowly (D-098): he turns and roars, and leaves.
    #[test]
    fn the_closest_longest_pass_scares_a_dark_ship_but_spares_it() {
        let config = JerryConfig::default();
        let mut j = visit(&config);
        j.closest = config.closest_distance.0;
        j.phase_seconds = config.linger_seconds.1;
        let (mut seen, mut most) = (0.0, 0.0f32);
        while j.present() {
            j.step(&config, sight(false), 1.0 / 60.0);
            if j.sees_ship {
                seen += 1.0 / 60.0;
            }
            most = most.max(j.suspicion);
        }
        assert!(seen > config.suspicion_rise_seconds, "seen for {seen} s");
        assert!(most >= config.turn_at && most < 1.0, "most {most}");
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
        // Circling, out of dark sight but within lit sight.
        while j.phase != JerryPhase::Circling {
            j.step(&config, sight(false), 1.0 / 60.0);
        }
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
        while j.phase != JerryPhase::Circling {
            j.step(&config, sight(false), 1.0 / 60.0);
        }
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
            fog_end: 220.0,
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
