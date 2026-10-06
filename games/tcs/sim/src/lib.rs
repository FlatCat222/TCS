//! The Cursed Sea simulation. Headless: depends only on `engine-core`
//! (and later optionally `engine-ecs`). Must build and test without a GPU or window.
//!
//! Phase 0 holds only the sim clock, to prove the fixed-timestep wiring end to
//! end. Real systems (waves, ship motion, boiler, cargo) arrive in later phases.

/// The whole TCS simulation state.
#[derive(Debug, Default)]
pub struct Sim {
    ticks: u64,
    elapsed_seconds: f64,
}

impl Sim {
    pub fn new() -> Self {
        Self::default()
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

    /// Simulated time in seconds.
    pub fn elapsed_seconds(&self) -> f64 {
        self.elapsed_seconds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sim system must pass a test like this: the same real time at
    /// 30 Hz and 60 Hz gives the same result (D-040).
    #[test]
    fn same_result_at_30_and_60_hz() {
        let run = |hz: u32| {
            let mut sim = Sim::new();
            for _ in 0..hz * 10 {
                sim.tick(1.0 / f64::from(hz));
            }
            sim.elapsed_seconds()
        };
        assert!((run(30) - run(60)).abs() < 1e-9);
    }

    #[test]
    fn sixty_ticks_at_sixty_hz_is_one_second() {
        let mut sim = Sim::new();
        for _ in 0..60 {
            sim.tick(1.0 / 60.0);
        }
        assert_eq!(sim.ticks(), 60);
        assert!((sim.elapsed_seconds() - 1.0).abs() < 1e-12);
    }
}
