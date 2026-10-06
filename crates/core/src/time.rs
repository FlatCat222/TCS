//! Time: fixed-timestep accumulation, render interpolation, and the live
//! tick-rate fallback.
//!
//! The simulation advances in fixed steps so it is independent of frame rate.
//! Rendering happens at whatever rate the display allows and blends the last
//! two sim states using [`FixedTimestep::alpha`].
//!
//! The step size can change while running: 60 Hz normally, falling back to
//! 30 Hz on devices that can't keep up ([`TickRateGovernor`], D-040). Sim
//! systems must therefore express everything in seconds and use the tick's
//! `dt`, never count ticks.
//!
//! This module is pure arithmetic over `Duration`s, with no clock reads, so it
//! can be tested exactly. The app reads the real clock and feeds frame times in.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Which tick rate to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TickRateMode {
    /// Run at the normal rate; fall back automatically when the device can't
    /// keep up, and return when it can.
    Auto,
    /// Always the normal rate.
    Normal,
    /// Always the fallback rate.
    Fallback,
}

/// Settings for the fixed-timestep loop. Loaded from config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TimestepConfig {
    /// Normal simulation ticks per second.
    pub tick_rate_hz: f64,
    /// Ticks per second when falling back on weak hardware.
    pub fallback_tick_rate_hz: f64,
    pub mode: TickRateMode,
    /// Upper bound on sim ticks run for a single rendered frame. Stops a long
    /// stall (debugger, window drag) from causing a "spiral of death" where
    /// catching up takes longer than the time being caught up.
    pub max_ticks_per_frame: u32,
    /// When the automatic fallback kicks in and recovers.
    pub fallback: FallbackConfig,
}

/// Thresholds for [`TickRateGovernor`]. "Sim load" is the share of real time
/// spent computing sim ticks (0.5 = half of every second).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FallbackConfig {
    /// Fall back when sim load over a window exceeds this.
    pub max_sim_load: f64,
    /// Return to the normal rate when the load it *would* have stays below this.
    pub recover_sim_load: f64,
    /// Length of the measuring window at the normal rate, in seconds.
    pub window_secs: f64,
    /// How long the fallback rate must look comfortable before returning.
    pub recover_secs: f64,
    /// Fall back if at least this many frames in one window dropped time
    /// (one long frame alone is a stall, not a slow device).
    pub min_dropped_frames: u32,
}

impl Default for TimestepConfig {
    fn default() -> Self {
        Self {
            tick_rate_hz: 60.0,
            fallback_tick_rate_hz: 30.0,
            mode: TickRateMode::Auto,
            max_ticks_per_frame: 8,
            fallback: FallbackConfig::default(),
        }
    }
}

impl Default for FallbackConfig {
    fn default() -> Self {
        Self {
            max_sim_load: 0.5,
            recover_sim_load: 0.25,
            window_secs: 2.0,
            recover_secs: 10.0,
            min_dropped_frames: 2,
        }
    }
}

impl TimestepConfig {
    /// The rate to start at, given the mode.
    pub fn initial_rate_hz(&self) -> f64 {
        match self.mode {
            TickRateMode::Fallback => self.fallback_tick_rate_hz,
            TickRateMode::Auto | TickRateMode::Normal => self.tick_rate_hz,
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
    /// If a tick rate is not a positive finite number or
    /// `max_ticks_per_frame` is zero. Validate config before calling.
    pub fn new(config: &TimestepConfig) -> Self {
        assert!(
            config.max_ticks_per_frame > 0,
            "max_ticks_per_frame must be > 0"
        );
        assert_rate(config.fallback_tick_rate_hz);
        Self {
            step: step_for(config.initial_rate_hz()),
            max_ticks_per_frame: config.max_ticks_per_frame,
            accumulator: Duration::ZERO,
            tick_count: 0,
            dropped_time: Duration::ZERO,
        }
    }

    /// Changes the tick rate live. The interpolation position (`alpha`) is
    /// kept, so rendering does not jump.
    ///
    /// # Panics
    /// If `hz` is not a positive finite number.
    pub fn set_tick_rate(&mut self, hz: f64) {
        let alpha = self.accumulator.as_secs_f64() / self.step.as_secs_f64();
        self.step = step_for(hz);
        self.accumulator = self.step.mul_f64(alpha);
    }

    /// Current ticks per second.
    pub fn tick_rate_hz(&self) -> f64 {
        1.0 / self.step.as_secs_f64()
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

fn assert_rate(hz: f64) {
    assert!(
        hz.is_finite() && hz > 0.0,
        "tick rates must be positive, got {hz}"
    );
}

fn step_for(hz: f64) -> Duration {
    assert_rate(hz);
    Duration::from_secs_f64(1.0 / hz)
}

/// Decides when to fall back from the normal tick rate to the fallback rate,
/// and when to return (D-040). Pure: the app feeds in measurements each frame
/// and applies the rate it returns.
///
/// - **Fall back** at the end of a `window_secs` window if sim load exceeded
///   `max_sim_load`, or if at least `min_dropped_frames` frames in it dropped
///   time. A single stall (loading, a window drag, a render path switch) is
///   not a slow device and does not trigger it (D-055).
/// - **Return** after `recover_secs` at the fallback rate if the load the
///   normal rate *would* have (current load scaled by the rate ratio) stays
///   below `recover_sim_load` and nothing was dropped.
#[derive(Debug, Clone)]
pub struct TickRateGovernor {
    config: TimestepConfig,
    fallen_back: bool,
    window_elapsed: Duration,
    window_cost: Duration,
    window_dropped_frames: u32,
}

impl TickRateGovernor {
    pub fn new(config: &TimestepConfig) -> Self {
        Self {
            config: config.clone(),
            fallen_back: config.mode == TickRateMode::Fallback,
            window_elapsed: Duration::ZERO,
            window_cost: Duration::ZERO,
            window_dropped_frames: 0,
        }
    }

    /// Whether the fallback rate is in use.
    pub fn is_fallen_back(&self) -> bool {
        self.fallen_back
    }

    /// Records one frame: its real duration, the CPU time its sim ticks took,
    /// and whether the timestep dropped time this frame. Returns the new tick
    /// rate when it should change.
    pub fn observe(
        &mut self,
        frame_time: Duration,
        tick_cost: Duration,
        dropped: bool,
    ) -> Option<f64> {
        if self.config.mode != TickRateMode::Auto {
            return None;
        }
        self.window_elapsed += frame_time;
        self.window_cost += tick_cost;
        self.window_dropped_frames += u32::from(dropped);

        let fb = &self.config.fallback;
        if !self.fallen_back {
            if self.window_elapsed.as_secs_f64() >= fb.window_secs {
                let overloaded = self.load() > fb.max_sim_load
                    || self.window_dropped_frames >= fb.min_dropped_frames.max(1);
                self.reset_window();
                if overloaded {
                    return Some(self.switch(true));
                }
            }
        } else if self.window_elapsed.as_secs_f64() >= fb.recover_secs {
            let ratio = self.config.tick_rate_hz / self.config.fallback_tick_rate_hz;
            let comfortable =
                self.window_dropped_frames == 0 && self.load() * ratio < fb.recover_sim_load;
            self.reset_window();
            if comfortable {
                return Some(self.switch(false));
            }
        }
        None
    }

    fn load(&self) -> f64 {
        self.window_cost.as_secs_f64() / self.window_elapsed.as_secs_f64().max(f64::MIN_POSITIVE)
    }

    fn reset_window(&mut self) {
        self.window_elapsed = Duration::ZERO;
        self.window_cost = Duration::ZERO;
        self.window_dropped_frames = 0;
    }

    fn switch(&mut self, fall_back: bool) -> f64 {
        self.fallen_back = fall_back;
        self.reset_window();
        if fall_back {
            self.config.fallback_tick_rate_hz
        } else {
            self.config.tick_rate_hz
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timestep(hz: f64, max: u32) -> FixedTimestep {
        FixedTimestep::new(&TimestepConfig {
            tick_rate_hz: hz,
            max_ticks_per_frame: max,
            ..TimestepConfig::default()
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
    #[should_panic(expected = "tick rates must be positive")]
    fn zero_rate_is_rejected() {
        timestep(0.0, 8);
    }
}

#[cfg(test)]
mod rate_tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn set_tick_rate_keeps_alpha() {
        let mut ts = FixedTimestep::new(&TimestepConfig::default());
        ts.advance(ts.step() / 2);
        let before = ts.alpha();
        ts.set_tick_rate(30.0);
        assert!((ts.tick_rate_hz() - 30.0).abs() < 1e-6);
        assert!((ts.alpha() - before).abs() < 1e-4);
    }

    #[test]
    fn same_simulated_time_at_30_and_60_hz() {
        // Sim time advanced must not depend on the tick rate.
        for hz in [30.0, 60.0] {
            let mut ts = FixedTimestep::new(&TimestepConfig {
                tick_rate_hz: hz,
                ..TimestepConfig::default()
            });
            let frame = Duration::from_secs(1) / 144;
            let ticks: u32 = (0..144 * 3).map(|_| ts.advance(frame)).sum();
            let simulated = ts.step().as_secs_f64() * f64::from(ticks);
            assert!(
                (simulated - 3.0).abs() < 1.5 / hz,
                "{hz} Hz simulated {simulated}"
            );
        }
    }

    #[test]
    fn mode_fallback_starts_at_fallback_rate() {
        let config = TimestepConfig {
            mode: TickRateMode::Fallback,
            ..TimestepConfig::default()
        };
        assert!((FixedTimestep::new(&config).tick_rate_hz() - 30.0).abs() < 1e-6);
    }

    fn run(gov: &mut TickRateGovernor, secs: f64, load: f64) -> Option<f64> {
        let frame = 16 * MS;
        let cost = frame.mul_f64(load);
        let mut change = None;
        for _ in 0..(secs / 0.016) as u32 {
            change = change.or(gov.observe(frame, cost, false));
        }
        change
    }

    #[test]
    fn heavy_load_falls_back_and_light_load_recovers() {
        let mut gov = TickRateGovernor::new(&TimestepConfig::default());
        assert_eq!(run(&mut gov, 5.0, 0.3), None, "0.3 load is fine at 60 Hz");
        assert_eq!(run(&mut gov, 3.0, 0.7), Some(30.0));
        assert!(gov.is_fallen_back());

        // At 30 Hz, load 0.2 would be 0.4 at 60 Hz: above 0.25, so stay.
        assert_eq!(run(&mut gov, 12.0, 0.2), None);
        // Load 0.1 would be 0.2 at 60 Hz: comfortable, so recover.
        // Leftover heavy frames from earlier windows delay this by up to one
        // window, so allow two full recovery windows.
        assert_eq!(run(&mut gov, 25.0, 0.1), Some(60.0));
        assert!(!gov.is_fallen_back());
    }

    #[test]
    fn repeated_dropped_time_falls_back() {
        let mut gov = TickRateGovernor::new(&TimestepConfig::default());
        let mut change = None;
        for i in 0..200 {
            // Every frame takes long enough to drop time: a truly slow device.
            change = change.or(gov.observe(200 * MS, MS, i % 2 == 0));
        }
        assert_eq!(change, Some(30.0));
    }

    #[test]
    fn one_stall_does_not_fall_back() {
        // A single 900 ms hitch (loading, a render path switch) amid normal
        // frames is not a slow device (D-055).
        let mut gov = TickRateGovernor::new(&TimestepConfig::default());
        assert_eq!(gov.observe(900 * MS, MS, true), None);
        assert_eq!(run(&mut gov, 6.0, 0.2), None);
        assert!(!gov.is_fallen_back());
    }

    #[test]
    fn locked_modes_never_switch() {
        for mode in [TickRateMode::Normal, TickRateMode::Fallback] {
            let mut gov = TickRateGovernor::new(&TimestepConfig {
                mode,
                ..TimestepConfig::default()
            });
            assert_eq!(gov.observe(16 * MS, 16 * MS, true), None);
            assert_eq!(run(&mut gov, 20.0, 0.0), None);
        }
    }
}
