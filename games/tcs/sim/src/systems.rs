//! The ship's systems for the first voyage (GDD 5.4, 6.1, 6.5, 12; D-076):
//! the COMPASS™ the autopilot steers by, the boiler, and the cargo crates
//! with their lashings. Each is sim state on its own entity (a child of the
//! ship, placed in ship space), so snapshots save it.

use bevy_reflect::Reflect;
use serde::{Deserialize, Serialize};

use crate::rng::SimRng;

/// The COMPASS™ (on the bridge). It drifts, so the autopilot wanders off
/// course; calibrating puts it right (GDD 12).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CompassConfig {
    /// Where it stands, ship space (x, y, z): the point players reach for.
    pub position: (f32, f32, f32),
    /// How fast the heading error grows, degrees per minute.
    pub drift_degrees_per_minute: f32,
    /// The error never grows past this, degrees.
    pub max_error_degrees: f32,
    /// At this error (or more) the ship makes `course_floor` of its normal
    /// progress; less error costs proportionally less.
    pub full_error_degrees: f32,
    pub course_floor: f32,
    /// From this error on, the COMPASS™ counts as needing the player.
    pub attention_degrees: f32,
    /// Seconds of holding interact to calibrate.
    pub calibrate_seconds: f32,
    /// After calibrating (and at dusk) it holds true for a random time in
    /// this range, seconds, before it starts to drift again.
    pub hold_seconds: (f32, f32),
}

impl Default for CompassConfig {
    fn default() -> Self {
        Self {
            position: (0.0, 6.1, 14.0),
            drift_degrees_per_minute: 1.2,
            max_error_degrees: 45.0,
            full_error_degrees: 30.0,
            course_floor: 0.85,
            attention_degrees: 10.0,
            calibrate_seconds: 3.0,
            hold_seconds: (20.0, 30.0),
        }
    }
}

/// The COMPASS™'s state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct Compass {
    /// How far off course the autopilot is steering, degrees (signed).
    pub error_degrees: f32,
    /// Which way it is drifting: +1 or -1.
    pub drift_sign: f32,
    /// Seconds it still holds true before drifting (after calibrating).
    pub hold: f32,
}

impl Compass {
    /// True at dusk, holding for a while before it starts to drift.
    pub fn new(config: &CompassConfig, rng: &mut SimRng) -> Self {
        let mut compass = Self::default();
        compass.calibrate(config, rng);
        compass
    }

    pub fn step(&mut self, config: &CompassConfig, dt: f32) {
        if self.hold > 0.0 {
            self.hold -= dt;
            return;
        }
        let max = config.max_error_degrees.max(0.0);
        self.error_degrees = (self.error_degrees
            + self.drift_sign * config.drift_degrees_per_minute * dt / 60.0)
            .clamp(-max, max);
    }

    /// The share of normal progress the ship makes at this error.
    pub fn course_factor(&self, config: &CompassConfig) -> f32 {
        let t = (self.error_degrees.abs() / config.full_error_degrees.max(0.01)).min(1.0);
        1.0 - (1.0 - config.course_floor) * t
    }

    pub fn needs_attention(&self, config: &CompassConfig) -> bool {
        self.error_degrees.abs() >= config.attention_degrees
    }

    /// Back on course: it holds true for a while, then the next drift goes
    /// a random way.
    pub fn calibrate(&mut self, config: &CompassConfig, rng: &mut SimRng) {
        self.error_degrees = 0.0;
        self.drift_sign = random_sign(rng);
        let (lo, hi) = config.hold_seconds;
        self.hold = rng.range(lo, hi.max(lo));
    }
}

fn random_sign(rng: &mut SimRng) -> f32 {
    if rng.next_u64() & 1 == 0 { 1.0 } else { -1.0 }
}

/// The boiler (GDD 6.1): a minor job, 2 or 3 times per voyage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BoilerConfig {
    /// Where its valve is, ship space (x, y, z).
    pub position: (f32, f32, f32),
    /// How many problems per voyage (picked between, inclusive).
    pub faults_per_voyage: (u32, u32),
    /// The part of the voyage they happen in (fractions of its length).
    pub window: (f32, f32),
    /// At least this long between problems, seconds.
    pub min_gap_seconds: f32,
    /// Normal pressure (the red line is 1.0).
    pub normal_pressure: f32,
    /// A problem drives pressure from normal to the red line in this many
    /// seconds: the time the player has to get there.
    pub rise_seconds: f32,
    /// At the red line the safety valve vents: the steam is lost and the
    /// ship sails at `vented_speed` for `vent_seconds`.
    pub vent_seconds: f32,
    pub vented_speed: f32,
    /// After a fix or a vent, pressure returns to normal at this rate
    /// (pressure units per second).
    pub settle_rate: f32,
    /// Seconds of holding interact to fix a problem.
    pub fix_seconds: f32,
}

impl Default for BoilerConfig {
    fn default() -> Self {
        Self {
            position: (3.4, -0.8, 8.0),
            faults_per_voyage: (2, 3),
            window: (0.1, 0.9),
            min_gap_seconds: 120.0,
            normal_pressure: 0.5,
            rise_seconds: 75.0,
            vent_seconds: 45.0,
            vented_speed: 0.5,
            settle_rate: 0.05,
            fix_seconds: 4.0,
        }
    }
}

/// The boiler's state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct Boiler {
    /// 0 to 1, where 1 is the red line.
    pub pressure: f32,
    /// A problem is driving the pressure up.
    pub fault: bool,
    /// Seconds left with the steam vented (the ship is slow).
    pub vent_left: f32,
    /// How many times the safety valve has vented this voyage.
    pub vents: u32,
}

impl Boiler {
    pub fn new(config: &BoilerConfig) -> Self {
        Self {
            pressure: config.normal_pressure,
            ..Self::default()
        }
    }

    /// Whether a new problem can start now (not already in trouble).
    pub fn can_fault(&self) -> bool {
        !self.fault && self.vent_left <= 0.0
    }

    pub fn step(&mut self, config: &BoilerConfig, dt: f32) {
        let normal = config.normal_pressure;
        if self.fault {
            let rise = (1.0 - normal) / config.rise_seconds.max(0.1);
            self.pressure += rise * dt;
            if self.pressure >= 1.0 {
                // The safety valve blows: steam gone, problem gone.
                self.fault = false;
                self.pressure = 0.0;
                self.vent_left = config.vent_seconds;
                self.vents += 1;
            }
            return;
        }
        if self.vent_left > 0.0 {
            self.vent_left = (self.vent_left - dt).max(0.0);
        }
        // Settle back toward normal (from above after a fix, from below
        // after a vent).
        let step = config.settle_rate * dt;
        self.pressure += (normal - self.pressure).clamp(-step, step);
    }

    /// The share of normal speed the ship makes.
    pub fn speed_factor(&self, config: &BoilerConfig) -> f32 {
        if self.vent_left > 0.0 {
            config.vented_speed
        } else {
            1.0
        }
    }

    pub fn needs_attention(&self) -> bool {
        self.fault
    }

    pub fn fix(&mut self) {
        self.fault = false;
    }
}

/// The most light switches a ship can have (one bit each in [`ShipLights`]).
pub const MAX_SWITCHES: usize = 32;

/// The ship's lights (GDD 6.4, D-093): every switch on at dusk. There is no
/// moon, so with them off the ship is nearly dark, and Jerry can only see it
/// up close. Each switch works a group of lights (D-105); its bit is set
/// while they are on (sim state, on the ship).
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct ShipLights {
    pub on: u32,
}

impl ShipLights {
    /// All of `count` switches on (dusk, and sailing again).
    pub fn all_on(count: usize) -> Self {
        let on = if count >= MAX_SWITCHES {
            u32::MAX
        } else {
            (1u32 << count) - 1
        };
        Self { on }
    }

    pub fn is_on(&self, switch: usize) -> bool {
        switch < MAX_SWITCHES && self.on & (1 << switch) != 0
    }

    pub fn set(&mut self, switch: usize, on: bool) {
        if switch < MAX_SWITCHES {
            if on {
                self.on |= 1 << switch;
            } else {
                self.on &= !(1 << switch);
            }
        }
    }

    /// Any light on the ship is on.
    pub fn any(&self) -> bool {
        self.on != 0
    }
}

/// The ship's light switches (`voyage.ron`, `lights`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LightsConfig {
    pub switches: Vec<SwitchConfig>,
}

/// One light switch (D-105). Pressing interact (not holding) flips it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwitchConfig {
    /// What lights name it by (`ship.ron`, `lamps`).
    pub name: String,
    /// Where it is, ship space (x, y, z): the point players reach for.
    pub position: (f32, f32, f32),
    /// Out of the wall it is on, ship space (the way its lever points).
    pub facing: (f32, f32, f32),
    /// Its lights show from outside the ship: Jerry sees the ship from far
    /// off while they are on. Lights below deck don't (GDD 6.4).
    pub seen_from_outside: bool,
}

impl Default for LightsConfig {
    fn default() -> Self {
        Self {
            switches: vec![
                SwitchConfig {
                    name: "bridge".into(),
                    position: (2.75, 6.3, 12.8),
                    facing: (-1.0, 0.0, 0.0),
                    seen_from_outside: true,
                },
                SwitchConfig {
                    name: "below deck".into(),
                    position: (-4.55, -0.5, 4.8),
                    facing: (1.0, 0.0, 0.0),
                    seen_from_outside: false,
                },
            ],
        }
    }
}

impl LightsConfig {
    /// The switch named `name`, by index.
    pub fn switch_index(&self, name: &str) -> Option<usize> {
        self.switches.iter().position(|s| s.name == name)
    }

    /// Which lights are on that show from outside, and which that don't.
    pub fn seen(&self, lights: &ShipLights) -> (bool, bool) {
        let (mut outside, mut inside) = (false, false);
        for (i, s) in self.switches.iter().enumerate() {
            if lights.is_on(i) {
                if s.seen_from_outside {
                    outside = true;
                } else {
                    inside = true;
                }
            }
        }
        (outside, inside)
    }
}

/// A switch for some of the ship's lights (on its own entity): which one,
/// by index into `LightsConfig::switches`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct LightSwitch {
    pub index: u8,
}

/// The cargo in the hold (GDD 6.5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CargoConfig {
    /// Each crate's floor-center position, ship space (x, y, z).
    pub crates: Vec<(f32, f32, f32)>,
    /// Crate size, meters (x, y, z).
    pub crate_size: (f32, f32, f32),
    /// Intact crates needed to pass the delivery (GDD 5.2).
    pub required: u32,
    /// How fast lashings loosen, per sea state name: lashing lost per
    /// minute (a tight lashing is 1). Unlisted sea states don't loosen.
    pub wear_per_minute: Vec<(String, f32)>,
    /// Below this, a lashing is loose: the crate can shift and break.
    pub loose_below: f32,
    /// A loose crate may shift when a roll turns around at this tilt or
    /// more, degrees.
    pub shift_tilt_degrees: f32,
    /// Each crate's lashing wears at its own rate: the sea's rate times a
    /// factor drawn from this range for the night, so crates go loose one
    /// or two at a time (D-081).
    pub wear_spread: (f32, f32),
    /// Chance that a shift breaks the crate, 0 to 1.
    pub break_chance: f32,
    /// Seconds of holding interact to tighten a crate's lashing.
    pub tighten_seconds: f32,
}

impl Default for CargoConfig {
    fn default() -> Self {
        Self {
            crates: Vec::new(),
            crate_size: (1.2, 1.0, 1.2),
            required: 0,
            wear_per_minute: Vec::new(),
            loose_below: 0.35,
            shift_tilt_degrees: 3.0,
            wear_spread: (0.6, 1.4),
            break_chance: 0.04,
            tighten_seconds: 2.0,
        }
    }
}

impl CargoConfig {
    /// Lashing lost per minute in `sea_state`.
    pub fn wear(&self, sea_state: &str) -> f32 {
        self.wear_per_minute
            .iter()
            .find(|(name, _)| name == sea_state)
            .map_or(0.0, |(_, w)| *w)
    }
}

/// One crate of cargo.
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub struct Crate {
    /// 1 tight, 0 fully loose.
    pub lashing: f32,
    pub intact: bool,
    /// How fast its lashing wears, relative to the sea's rate.
    pub wear_factor: f32,
}

impl Default for Crate {
    fn default() -> Self {
        Self {
            lashing: 1.0,
            intact: true,
            wear_factor: 1.0,
        }
    }
}

impl Crate {
    /// Tight and whole, wearing at `wear_factor` times the sea's rate.
    pub fn new(wear_factor: f32) -> Self {
        Self {
            wear_factor,
            ..Self::default()
        }
    }

    pub fn is_loose(&self, config: &CargoConfig) -> bool {
        self.intact && self.lashing < config.loose_below
    }

    pub fn wear(&mut self, per_minute: f32, dt: f32) {
        self.lashing = (self.lashing - per_minute * self.wear_factor * dt / 60.0).max(0.0);
    }

    /// The ship lurched (a roll turned around steeply): a loose crate may
    /// break.
    pub fn lurch(&mut self, config: &CargoConfig, rng: &mut SimRng) {
        if self.is_loose(config) && rng.next_f32() < config.break_chance {
            self.intact = false;
        }
    }

    pub fn tighten(&mut self) {
        self.lashing = 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compass_drifts_and_costs_progress_until_calibrated() {
        let config = CompassConfig::default();
        let mut rng = SimRng::new(3);
        let mut c = Compass::new(&config, &mut rng);
        assert_eq!(c.course_factor(&config), 1.0);
        // It holds true for a while at dusk.
        let hold = c.hold;
        assert!((config.hold_seconds.0..=config.hold_seconds.1).contains(&hold));
        for _ in 0..(hold * 60.0) as usize {
            c.step(&config, 1.0 / 60.0);
        }
        assert!(
            c.error_degrees.abs() < 0.05,
            "still true: {}",
            c.error_degrees
        );
        // Then it drifts: ten minutes on, 12 degrees off at 1.2 a minute.
        for _ in 0..60 * 60 * 10 {
            c.step(&config, 1.0 / 60.0);
        }
        let expected = config.drift_degrees_per_minute * 10.0;
        assert!(
            (c.error_degrees.abs() - expected).abs() < 0.1,
            "{}",
            c.error_degrees
        );
        assert!(c.needs_attention(&config));
        assert!(c.course_factor(&config) < 1.0);
        c.calibrate(&config, &mut rng);
        assert_eq!(c.course_factor(&config), 1.0);
        assert!(c.hold >= config.hold_seconds.0, "holds again");
        for _ in 0..60 * 60 * 60 {
            c.step(&config, 1.0 / 60.0); // an hour: capped
        }
        assert_eq!(c.error_degrees.abs(), config.max_error_degrees);
        assert!((c.course_factor(&config) - config.course_floor).abs() < 1e-6);
    }

    #[test]
    fn an_ignored_boiler_vents_and_slows_the_ship_then_recovers() {
        let config = BoilerConfig::default();
        let mut b = Boiler::new(&config);
        b.fault = true;
        let mut t = 0.0;
        while b.vents == 0 {
            b.step(&config, 0.1);
            t += 0.1;
        }
        assert!((t - config.rise_seconds).abs() < 0.2, "vented after {t} s");
        assert_eq!(b.speed_factor(&config), config.vented_speed);
        assert!(!b.needs_attention());
        for _ in 0..(config.vent_seconds * 10.0) as usize + 1 {
            b.step(&config, 0.1);
        }
        assert_eq!(b.speed_factor(&config), 1.0);
    }

    #[test]
    fn fixing_the_boiler_in_time_avoids_the_vent() {
        let config = BoilerConfig::default();
        let mut b = Boiler::new(&config);
        b.fault = true;
        for _ in 0..300 {
            b.step(&config, 0.1); // 30 s: high but not at the red line
        }
        assert!(b.pressure > config.normal_pressure && b.pressure < 1.0);
        b.fix();
        for _ in 0..600 {
            b.step(&config, 0.1);
        }
        assert_eq!(b.vents, 0);
        assert!((b.pressure - config.normal_pressure).abs() < 1e-4);
    }

    #[test]
    fn loose_crates_can_break_tight_ones_never() {
        let config = CargoConfig::default();
        let mut rng = SimRng::new(9);
        let mut tight = Crate::default();
        for _ in 0..1000 {
            tight.lurch(&config, &mut rng);
        }
        assert!(tight.intact);
        let mut loose = Crate::default();
        loose.wear(1.0, 60.0); // a minute at 1.0 per minute: fully loose
        assert!(loose.is_loose(&config));
        for _ in 0..100 {
            loose.lurch(&config, &mut rng);
        }
        assert!(!loose.intact);
        loose.tighten();
        assert!(!loose.is_loose(&config), "broken stays broken");
    }
}
