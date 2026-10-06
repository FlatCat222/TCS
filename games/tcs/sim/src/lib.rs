//! The Cursed Sea simulation. Headless: depends only on `engine-core`
//! (and later optionally `engine-ecs`). Must build and test without a GPU or window.
//!
//! Current contents: the sim clock and the sea (current sea state and its
//! waves). Ship motion, the boiler, and cargo arrive in later items.

pub mod sea;

use crate::sea::SeaState;

/// The whole TCS simulation state.
#[derive(Debug, Clone)]
pub struct Sim {
    ticks: u64,
    elapsed_seconds: f64,
    sea: SeaState,
}

impl Sim {
    pub fn new(sea: SeaState) -> Self {
        Self {
            ticks: 0,
            elapsed_seconds: 0.0,
            sea,
        }
    }

    /// Advances the simulation by one fixed step of `dt` seconds.
    pub fn tick(&mut self, dt: f64) {
        self.ticks += 1;
        self.elapsed_seconds += dt;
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

    pub fn set_sea(&mut self, sea: SeaState) {
        self.sea = sea;
    }

    /// Sea surface height at world `(x, z)` right now.
    pub fn sea_height(&self, x: f64, z: f64) -> f64 {
        self.sea.waves.height(x, z, self.elapsed_seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sea::{SeaStates, SeaStatesConfig};

    fn sim() -> Sim {
        Sim::new(
            SeaStates::new(&SeaStatesConfig::default())
                .unwrap()
                .initial()
                .clone(),
        )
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
            (sim.elapsed_seconds(), sim.sea_height(12.0, -4.0))
        };
        let (t30, h30) = run(30);
        let (t60, h60) = run(60);
        assert!((t30 - t60).abs() < 1e-9);
        assert!((h30 - h60).abs() < 1e-6, "sea height {h30} vs {h60}");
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
}
