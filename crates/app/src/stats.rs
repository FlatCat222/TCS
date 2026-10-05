//! Frame and sim-tick timing, summarized over fixed reporting windows.

use std::time::Duration;

/// One reporting window's timing summary.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimingReport {
    pub window: Duration,
    pub frames: u32,
    pub frame_time_avg: Duration,
    pub frame_time_max: Duration,
    pub ticks: u32,
    pub tick_time_avg: Duration,
    pub tick_time_max: Duration,
}

impl TimingReport {
    pub fn fps(&self) -> f64 {
        f64::from(self.frames) / self.window.as_secs_f64()
    }

    pub fn ticks_per_second(&self) -> f64 {
        f64::from(self.ticks) / self.window.as_secs_f64()
    }
}

/// Accumulates timings and yields a [`TimingReport`] once per `interval`.
/// No allocation.
#[derive(Debug)]
pub struct TimingStats {
    interval: Duration,
    elapsed: Duration,
    frames: u32,
    frame_time_sum: Duration,
    frame_time_max: Duration,
    ticks: u32,
    tick_time_sum: Duration,
    tick_time_max: Duration,
}

impl TimingStats {
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            elapsed: Duration::ZERO,
            frames: 0,
            frame_time_sum: Duration::ZERO,
            frame_time_max: Duration::ZERO,
            ticks: 0,
            tick_time_sum: Duration::ZERO,
            tick_time_max: Duration::ZERO,
        }
    }

    /// Records how long one sim tick took to compute.
    pub fn record_tick(&mut self, cost: Duration) {
        self.ticks += 1;
        self.tick_time_sum += cost;
        self.tick_time_max = self.tick_time_max.max(cost);
    }

    /// Records one frame (`frame_time` is the real time since the previous
    /// frame). Returns a report when a reporting window has filled.
    pub fn record_frame(&mut self, frame_time: Duration) -> Option<TimingReport> {
        self.frames += 1;
        self.frame_time_sum += frame_time;
        self.frame_time_max = self.frame_time_max.max(frame_time);
        self.elapsed += frame_time;
        if self.elapsed < self.interval {
            return None;
        }
        let report = TimingReport {
            window: self.elapsed,
            frames: self.frames,
            frame_time_avg: self.frame_time_sum / self.frames,
            frame_time_max: self.frame_time_max,
            ticks: self.ticks,
            tick_time_avg: self
                .tick_time_sum
                .checked_div(self.ticks)
                .unwrap_or_default(),
            tick_time_max: self.tick_time_max,
        };
        *self = Self::new(self.interval);
        Some(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_once_per_interval() {
        let mut stats = TimingStats::new(Duration::from_secs(1));
        let frame = Duration::from_millis(20);
        let mut report = None;
        for i in 0..50 {
            stats.record_tick(Duration::from_micros(100 + i));
            let r = stats.record_frame(frame);
            if i < 49 {
                assert!(r.is_none(), "reported early at frame {i}");
            }
            report = r;
        }
        let r = report.expect("report after one second");
        assert_eq!(r.frames, 50);
        assert!((r.fps() - 50.0).abs() < 1e-9);
        assert_eq!(r.ticks, 50);
        assert_eq!(r.frame_time_avg, frame);
        assert_eq!(r.tick_time_max, Duration::from_micros(149));
    }

    #[test]
    fn frame_without_ticks_reports_zero_tick_time() {
        let mut stats = TimingStats::new(Duration::from_millis(10));
        let r = stats.record_frame(Duration::from_millis(10)).unwrap();
        assert_eq!(r.ticks, 0);
        assert_eq!(r.tick_time_avg, Duration::ZERO);
    }

    #[test]
    fn resets_after_report() {
        let mut stats = TimingStats::new(Duration::from_millis(10));
        stats.record_tick(Duration::from_millis(5));
        stats.record_frame(Duration::from_millis(10)).unwrap();
        let r = stats.record_frame(Duration::from_millis(10)).unwrap();
        assert_eq!(r.frames, 1);
        assert_eq!(r.ticks, 0);
    }
}
