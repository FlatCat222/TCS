//! Timing walks between marked points (handoff section 10): leave one
//! layout marker and reach another, and the trip's time is recorded. Used to
//! tune walk speeds and ship size against target times (for example about
//! 8 seconds from the bridge to the boiler room).
//!
//! Times are sim seconds, so they don't depend on frame or tick rate.

use bevy_reflect::Reflect;
use engine_core::math::Vec3;

/// A player is "at" a marker within this horizontal distance (meters) and
/// vertical distance (`MARKER_HEIGHT`) of it.
pub const MARKER_RADIUS: f32 = 1.5;
pub const MARKER_HEIGHT: f32 = 1.0;

/// One player's trip timer (sim state, shown in the inspector). Marker
/// numbers are indexes into the layout's marker list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct TraversalTimer {
    /// The marker the player is standing at, if any.
    pub at: Option<u8>,
    /// The marker the current trip started from, and when (sim seconds).
    pub from: Option<u8>,
    pub started: f64,
    /// The last finished trip: from, to, and seconds.
    pub last: Option<(u8, u8, f32)>,
}

impl TraversalTimer {
    /// Updates the timer for feet at `feet` (ship space) at sim time `now`.
    /// Returns the trip just finished, if one did.
    pub fn update(&mut self, feet: Vec3, markers: &[Vec3], now: f64) -> Option<(u8, u8, f32)> {
        let here = markers
            .iter()
            .position(|m| {
                let d = feet - *m;
                Vec3::new(d.x, 0.0, d.z).length() <= MARKER_RADIUS && d.y.abs() <= MARKER_HEIGHT
            })
            .map(|i| i as u8);
        let mut finished = None;
        match (self.at, here) {
            // Arrived somewhere other than where the trip started.
            (None, Some(to)) => {
                if let Some(from) = self.from
                    && from != to
                {
                    let trip = (from, to, (now - self.started) as f32);
                    self.last = Some(trip);
                    finished = Some(trip);
                }
                self.from = None;
            }
            // Left a marker: a trip starts.
            (Some(from), None) => {
                self.from = Some(from);
                self.started = now;
            }
            _ => {}
        }
        self.at = here;
        finished
    }

    /// Seconds into the current trip, if one is running.
    pub fn running(&self, now: f64) -> Option<(u8, f32)> {
        self.from.map(|from| (from, (now - self.started) as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARKERS: [Vec3; 2] = [Vec3::new(0.0, 0.0, 0.0), Vec3::new(20.0, -3.0, 0.0)];

    #[test]
    fn a_trip_from_one_marker_to_another_is_timed() {
        let mut timer = TraversalTimer::default();
        assert_eq!(timer.update(Vec3::ZERO, &MARKERS, 0.0), None);
        assert_eq!(timer.at, Some(0));
        // Leaves at 1.0 s...
        timer.update(Vec3::new(2.0, 0.0, 0.0), &MARKERS, 1.0);
        assert_eq!(timer.running(4.0), Some((0, 3.0)));
        // ...arrives at the second marker at 8.5 s.
        let trip = timer.update(Vec3::new(19.0, -3.0, 0.5), &MARKERS, 8.5);
        assert_eq!(trip, Some((0, 1, 7.5)));
        assert_eq!(timer.last, Some((0, 1, 7.5)));
        assert_eq!(timer.running(9.0), None);
    }

    #[test]
    fn coming_back_to_the_same_marker_is_not_a_trip() {
        let mut timer = TraversalTimer::default();
        timer.update(Vec3::ZERO, &MARKERS, 0.0);
        timer.update(Vec3::new(5.0, 0.0, 0.0), &MARKERS, 1.0);
        assert_eq!(timer.update(Vec3::ZERO, &MARKERS, 3.0), None);
        assert_eq!(timer.last, None);
    }

    #[test]
    fn a_marker_on_another_deck_does_not_count() {
        let mut timer = TraversalTimer::default();
        // Right above the second marker, but 3 m higher (another deck).
        timer.update(Vec3::new(20.0, 0.0, 0.0), &MARKERS, 0.0);
        assert_eq!(timer.at, None);
    }
}
