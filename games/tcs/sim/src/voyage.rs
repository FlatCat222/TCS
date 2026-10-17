//! The voyage: the night clock, progress toward arrival, and the director
//! (GDD 5.3, 5.4; D-076).
//!
//! The night runs from dusk to dawn over `length_seconds`. Arrival comes
//! from **progress**, not the clock: the ship covers the route at a rate
//! scaled by how well it is sailing (on course, with steam). With no
//! mistakes it arrives exactly at dawn; mistakes make it late, never early,
//! and a floor on the rate keeps the delay bounded.
//!
//! The director picks, from the voyage's seed, when the boiler acts up, and
//! measures how much of the night something needed the player (the quiet
//! time target is about 10%, GDD 5.4; it only becomes meaningful once
//! enemies exist).

use bevy_reflect::Reflect;
use serde::{Deserialize, Serialize};

use crate::rng::SimRng;
use crate::systems::{BoilerConfig, CargoConfig, CompassConfig, LightsConfig};

/// Voyage tunables (`config/voyage.ron`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VoyageConfig {
    /// Real seconds from dusk to dawn for a voyage with no mistakes.
    pub length_seconds: f64,
    /// The clock at dusk (24-hour, e.g. 20.0 for 8 PM).
    pub dusk_hour: f32,
    /// In-game hours from dusk to dawn.
    pub night_hours: f32,
    /// Progress never falls below this fraction of the normal rate, however
    /// badly the ship is sailing (keeps lateness bounded).
    pub min_progress_rate: f32,
    /// Phases of the night, in order: each ends this many in-game hours
    /// after dusk. The last one lasts until arrival.
    pub phases: Vec<PhaseConfig>,
    pub interact: InteractConfig,
    pub compass: CompassConfig,
    pub boiler: BoilerConfig,
    pub cargo: CargoConfig,
    /// The ship's lights and their switch (GDD 6.4, D-093).
    pub lights: LightsConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhaseConfig {
    pub name: String,
    pub ends_after_hours: f32,
}

/// How players work on things (calibrate, fix, tighten).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InteractConfig {
    /// How far from the eyes something can be reached, meters.
    pub reach: f32,
    /// How far off the look direction it can be, degrees.
    pub cone_degrees: f32,
    /// Eye height above the feet, meters (where reaching starts).
    pub eye_height: f32,
}

impl Default for VoyageConfig {
    fn default() -> Self {
        let phase = |name: &str, ends_after_hours| PhaseConfig {
            name: name.to_owned(),
            ends_after_hours,
        };
        Self {
            length_seconds: 960.0,
            dusk_hour: 20.0,
            night_hours: 10.0,
            min_progress_rate: 0.75,
            phases: vec![
                phase("dusk", 2.0),
                phase("early night", 5.0),
                phase("witching hours", 8.0),
                phase("before dawn", 10.0),
            ],
            interact: InteractConfig::default(),
            compass: CompassConfig::default(),
            boiler: BoilerConfig::default(),
            cargo: CargoConfig::default(),
            lights: LightsConfig::default(),
        }
    }
}

impl Default for InteractConfig {
    fn default() -> Self {
        Self {
            reach: 1.8,
            cone_degrees: 40.0,
            eye_height: 1.6,
        }
    }
}

/// The voyage's state (sim state, on the voyage entity).
#[derive(Debug, Clone, Default, PartialEq, Reflect)]
pub struct Voyage {
    /// Real seconds since dusk.
    pub elapsed: f64,
    /// 0 at dusk, 1 on arrival.
    pub progress: f64,
    pub arrived: bool,
    /// `elapsed` when the ship arrived.
    pub arrival_seconds: f64,
    /// Seconds (before arrival) in which something needed the player.
    pub busy_seconds: f64,
    /// When the boiler acts up, as points in the night (progress, 0 to 1),
    /// chosen at the start.
    pub boiler_faults: Vec<f64>,
    /// The next entry of `boiler_faults` still to happen.
    pub next_fault: u32,
    /// The ship's roll rate last tick (crates shift when a roll turns).
    pub last_roll_rate: f32,
    /// When skeletons come, as points in the night (progress, 0 to 1),
    /// chosen at the start (D-079).
    pub skeleton_times: Vec<f64>,
    /// The next entry of `skeleton_times` still to come.
    pub next_skeleton: u32,
    /// Skeletons that have started climbing this voyage (including any
    /// from the developer key).
    pub skeletons_spawned: u32,
    /// When Jerry comes, as a point in the night (progress), until his
    /// visit starts; none if he stays away tonight (D-093).
    pub jerry_at: Option<f64>,
    /// Intact crates when the ship arrived (the delivery report counts
    /// these, not whatever happens after).
    pub crates_delivered: u32,
}

/// Which delivery this is (sim state, on the voyage entity; GDD 5.2). It
/// outlives each voyage: passing moves on to the next delivery with a new
/// seed, failing retries the same delivery with the same seed, so the same
/// night comes again (D-078).
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct Delivery {
    /// 1 for the first delivery.
    pub number: u32,
    /// Seeds this delivery's voyage: the director's schedule and the
    /// COMPASS™'s drift.
    pub seed: u64,
}

/// What arrived, against what was needed (`Sim::delivery_report`): plain
/// data for the client and the voyage runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryReport {
    pub delivery: u32,
    pub crates_intact: u32,
    pub crates_total: u32,
    pub crates_required: u32,
}

impl DeliveryReport {
    /// Enough crates arrived intact to move on (GDD 5.2).
    pub fn passed(&self) -> bool {
        self.crates_intact >= self.crates_required
    }
}

impl Voyage {
    /// A new voyage with its boiler problems scheduled from `rng`.
    pub fn new(config: &VoyageConfig, rng: &mut SimRng) -> Self {
        Self {
            boiler_faults: schedule_faults(&config.boiler, config.length_seconds, rng),
            ..Self::default()
        }
    }

    /// In-game hours since dusk. The clock follows the voyage's progress,
    /// not real time: a slow ship makes the clock run slow (and the night
    /// longer in real time), and dawn always comes on arrival (GDD 5.3).
    pub fn hours_since_dusk(&self, config: &VoyageConfig) -> f64 {
        self.progress * f64::from(config.night_hours)
    }

    /// The clock on the bridge, 0 to 24 (e.g. 23.5 is 11:30 PM).
    pub fn clock_hour(&self, config: &VoyageConfig) -> f64 {
        (f64::from(config.dusk_hour) + self.hours_since_dusk(config)).rem_euclid(24.0)
    }

    /// The current phase's index in `config.phases`.
    pub fn phase(&self, config: &VoyageConfig) -> usize {
        let h = self.hours_since_dusk(config);
        config
            .phases
            .iter()
            .position(|p| h < f64::from(p.ends_after_hours))
            .unwrap_or(config.phases.len().saturating_sub(1))
    }

    /// Advances the clock and progress by `dt` seconds, sailing at `rate`
    /// (1 = no mistakes; already includes the course and steam factors).
    /// `busy`: something needs the player right now.
    pub fn advance(&mut self, config: &VoyageConfig, rate: f32, busy: bool, dt: f64) {
        self.elapsed += dt;
        if self.arrived {
            return;
        }
        if busy {
            self.busy_seconds += dt;
        }
        let rate = f64::from(rate.clamp(config.min_progress_rate, 1.0));
        self.progress += rate * dt / config.length_seconds.max(1.0);
        if self.progress >= 1.0 {
            self.progress = 1.0;
            self.arrived = true;
            self.arrival_seconds = self.elapsed;
        }
    }

    /// How late the ship is (or arrived), in real seconds: 0 if on time.
    pub fn late_seconds(&self, config: &VoyageConfig) -> f64 {
        let end = if self.arrived {
            self.arrival_seconds
        } else {
            self.elapsed
        };
        // Late means: the time past dusk + length still needed or spent.
        let remaining = if self.arrived {
            0.0
        } else {
            (1.0 - self.progress) * config.length_seconds
        };
        (end + remaining - config.length_seconds).max(0.0)
    }

    /// The fraction of the voyage so far in which nothing needed the player.
    pub fn quiet_fraction(&self) -> f64 {
        let span = if self.arrived {
            self.arrival_seconds
        } else {
            self.elapsed
        };
        if span <= 0.0 {
            return 1.0;
        }
        1.0 - (self.busy_seconds / span).clamp(0.0, 1.0)
    }
}

/// Picks when the boiler acts up: a count between the configured bounds,
/// spread through the voyage window with a minimum gap (GDD 6.1). The
/// times are points in the night (progress), so they keep their place on the
/// clock however fast the ship sails.
fn schedule_faults(config: &BoilerConfig, length: f64, rng: &mut SimRng) -> Vec<f64> {
    let (lo, hi) = config.faults_per_voyage;
    let count = lo + (rng.next_u64() % u64::from(hi.saturating_sub(lo) + 1)) as u32;
    let start = f64::from(config.window.0);
    let end = f64::from(config.window.1);
    // The gap is in seconds at full speed; as progress, divide by the length.
    let gap = f64::from(config.min_gap_seconds) / length.max(1.0);
    // Even slots with a random place inside each: always spread, always
    // within the window, and the gap holds whenever it fits.
    let slot = (end - start) / f64::from(count.max(1));
    let mut times: Vec<f64> = (0..count)
        .map(|i| {
            let jitter = f64::from(rng.next_f32()) * (slot - gap).max(0.0);
            start + slot * f64::from(i) + jitter
        })
        .collect();
    times.sort_by(f64::total_cmp);
    times
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_perfect_voyage_arrives_exactly_at_dawn() {
        let config = VoyageConfig::default();
        let mut v = Voyage::default();
        let dt = 1.0 / 60.0;
        while !v.arrived {
            v.advance(&config, 1.0, false, dt);
        }
        assert!((v.arrival_seconds - config.length_seconds).abs() < 0.05);
        assert!(v.late_seconds(&config) < 0.05);
        assert!((v.clock_hour(&config) - 6.0).abs() < 0.01, "dawn at 6 AM");
    }

    #[test]
    fn mistakes_make_it_late_but_bounded() {
        let config = VoyageConfig::default();
        let mut v = Voyage::default();
        while !v.arrived {
            v.advance(&config, 0.0, true, 0.5); // the worst possible sailing
        }
        let late = v.late_seconds(&config);
        let worst = config.length_seconds * (1.0 / f64::from(config.min_progress_rate) - 1.0);
        assert!((late - worst).abs() < 1.0, "late {late}, bound {worst}");
        assert_eq!(v.quiet_fraction(), 0.0);
        // The clock ran slow with the ship: still dawn on arrival.
        assert!((v.clock_hour(&config) - 6.0).abs() < 1e-9);
    }

    #[test]
    fn clock_and_phases_follow_the_night() {
        let config = VoyageConfig::default();
        let mut v = Voyage::default();
        assert_eq!(v.clock_hour(&config), 20.0);
        assert_eq!(config.phases[v.phase(&config)].name, "dusk");
        v.progress = 0.5; // halfway: 5 hours in, 1 AM
        assert!((v.clock_hour(&config) - 1.0).abs() < 1e-9);
        assert_eq!(config.phases[v.phase(&config)].name, "witching hours");
    }

    #[test]
    fn boiler_problems_are_two_or_three_spread_out_and_seeded() {
        let config = VoyageConfig::default();
        for seed in 0..200 {
            let a = Voyage::new(&config, &mut SimRng::new(seed));
            let b = Voyage::new(&config, &mut SimRng::new(seed));
            assert_eq!(a.boiler_faults, b.boiler_faults);
            let n = a.boiler_faults.len();
            assert!((2..=3).contains(&n), "{n} faults");
            for w in a.boiler_faults.windows(2) {
                let gap = f64::from(config.boiler.min_gap_seconds) / config.length_seconds;
                assert!(w[1] - w[0] >= gap - 1e-9);
            }
            let (lo, hi) = config.boiler.window;
            for t in &a.boiler_faults {
                assert!(*t >= f64::from(lo));
                assert!(*t <= f64::from(hi));
            }
        }
    }
}
