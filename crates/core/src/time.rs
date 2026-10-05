//! Time: fixed-timestep accumulation and render interpolation.
//!
//! The simulation always advances in fixed steps (60 Hz by default) so it is
//! deterministic and independent of frame rate. Rendering happens at whatever
//! rate the display allows and blends the last two sim states using
//! [`FixedTimestep::alpha`].
//!
//! This module is pure arithmetic over `Duration`s, with no clock reads, so it
//! can be tested exactly. The app reads the real clock and feeds frame times in.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Settings for the fixed-timestep loop. Loaded from config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TimestepConfig {
    /// Simulation ticks per second.
    pub tick_rate_hz: f64,
    /// Upper bound on sim ticks run for a single rendered frame. Stops a long
    /// stall (debugger, window drag) from causing a "spiral of death" where
    /// catching up takes longer than the time being caught up.
    pub max_ticks_per_frame: u32,
}

impl Default for TimestepConfig {
    fn default() -> Self {
        Self {
            tick_rate_hz: 60.0,
            max_ticks_per_frame: 8,
        }
    }
}

/// Accumulates real frame time and reports how many fixed sim ticks to run.
#[derive(Debug, Clone)]
pub struct FixedTimestep {
    step: Duration,
    max_ticks_per_frame: u32,
    accumulator: Duration,
    tick_count: u64,
    dropped_time: Duration,
}

impl FixedTimestep {
    /// # Panics
    /// If `tick_rate_hz` is not a positive finite number or
    /// `max_ticks_per_frame` is zero. Validate config before calling.
    pub fn new(config: &TimestepConfig) -> Self {
        assert!(
            config.tick_rate_hz.is_finite() && config.tick_rate_hz > 0.0,
            "tick_rate_hz must be positive, got {}",
            config.tick_rate_hz
        );
        assert!(
            config.max_ticks_per_frame > 0,
            "max_ticks_per_frame must be > 0"
        );
        Self {
            step: Duration::from_secs_f64(1.0 / config.tick_rate_hz),
            max_ticks_per_frame: config.max_ticks_per_frame,
            accumulator: Duration::ZERO,
            tick_count: 0,
            dropped_time: Duration::ZERO,
        }
    }

    /// Adds one frame's elapsed real time and returns the number of sim ticks
    /// to run now. Time beyond `max_ticks_per_frame` steps is discarded (the
    /// sim slows down rather than freezing the game).
    pub fn advance(&mut self, frame_time: Duration) -> u32 {
        self.accumulator += frame_time;
        let mut ticks = 0;
        while self.accumulator >= self.step && ticks < self.max_ticks_per_frame {
            self.accumulator -= self.step;
            ticks += 1;
        }
        if self.accumulator >= self.step {
            // Over budget: keep only the partial step so interpolation stays smooth.
            let keep =
                Duration::from_nanos((self.accumulator.as_nanos() % self.step.as_nanos()) as u64);
            self.dropped_time += self.accumulator - keep;
            self.accumulator = keep;
        }
        self.tick_count += u64::from(ticks);
        ticks
    }

    /// How far the current moment is between the last sim state and the next
    /// one, in `[0, 1)`. Renderers draw `lerp(previous, current, alpha)`.
    pub fn alpha(&self) -> f32 {
        (self.accumulator.as_secs_f64() / self.step.as_secs_f64()) as f32
    }

    /// Length of one sim tick.
    pub fn step(&self) -> Duration {
        self.step
    }

    /// Total sim ticks run since creation.
    pub fn tick_count(&self) -> u64 {
        self.tick_count
    }

    /// Total real time discarded because frames exceeded `max_ticks_per_frame`.
    /// A growing number means the sim cannot keep up.
    pub fn dropped_time(&self) -> Duration {
        self.dropped_time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timestep(hz: f64, max: u32) -> FixedTimestep {
        FixedTimestep::new(&TimestepConfig {
            tick_rate_hz: hz,
            max_ticks_per_frame: max,
        })
    }

    #[test]
    fn exact_frame_runs_one_tick() {
        let mut ts = timestep(60.0, 8);
        let ticks = ts.advance(ts.step());
        assert_eq!(ticks, 1);
        assert!(ts.alpha() < 1e-6);
    }

    #[test]
    fn short_frames_accumulate() {
        let mut ts = timestep(60.0, 8);
        let half = ts.step() / 2;
        assert_eq!(ts.advance(half), 0);
        assert!((ts.alpha() - 0.5).abs() < 1e-4);
        // The step may be an odd number of nanoseconds, so add the exact remainder.
        assert_eq!(ts.advance(ts.step() - half), 1);
    }

    #[test]
    fn long_frame_runs_several_ticks() {
        let mut ts = timestep(60.0, 8);
        let ticks = ts.advance(ts.step() * 3 + ts.step() / 4);
        assert_eq!(ticks, 3);
        assert!((ts.alpha() - 0.25).abs() < 1e-4);
        assert_eq!(ts.tick_count(), 3);
    }

    #[test]
    fn stall_is_clamped_and_reported() {
        let mut ts = timestep(60.0, 4);
        let ticks = ts.advance(Duration::from_secs(2));
        assert_eq!(ticks, 4);
        assert!(ts.alpha() < 1.0);
        assert!(ts.dropped_time() > Duration::from_millis(1900));
    }

    #[test]
    fn sixty_hz_over_one_second_is_sixty_ticks() {
        // 144 Hz display: frame times don't divide the step evenly.
        let mut ts = timestep(60.0, 8);
        let frame = Duration::from_secs(1) / 144;
        let total: u32 = (0..144).map(|_| ts.advance(frame)).sum();
        assert!((59..=60).contains(&total), "got {total}");
        assert_eq!(ts.dropped_time(), Duration::ZERO);
    }

    #[test]
    #[should_panic(expected = "tick_rate_hz")]
    fn zero_rate_is_rejected() {
        timestep(0.0, 8);
    }
}
