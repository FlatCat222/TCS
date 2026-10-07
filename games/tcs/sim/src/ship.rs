//! Ship motion: the ship pitches, rolls, and heaves with the waves (GDD 6.7,
//! handoff section 10).
//!
//! Each tick the sea height is sampled at four points around the ship (bow,
//! stern, port, starboard). Their average is the target height; the
//! bow-stern and port-starboard differences give the target pitch and roll.
//! The ship eases toward the target with a response time per axis, so it
//! doesn't snap to the surface: a heavy ship lags and smooths short waves.
//!
//! Ship space: +Y up, the bow toward -Z, starboard toward +X, origin at the
//! waterline. Every tunable is in seconds or meters (CLAUDE.md rules 7, 11).

use bevy_reflect::Reflect;
use engine_core::math::{DVec3, EulerRot, Quat};
use engine_core::waves::WaveSet;
use serde::{Deserialize, Serialize};

use crate::layout::ShipLayout;

/// `config/ship.ron`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ShipConfig {
    pub motion: ShipMotionConfig,
    pub layout: ShipLayout,
}

/// Ship motion tunables (`config/ship.ron`, `motion`). Also a component on
/// the ship, so the inspector can tune them live.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Reflect)]
#[serde(default, deny_unknown_fields)]
pub struct ShipMotionConfig {
    /// Where the ship sits on the sea, in meters (x, z).
    pub position: (f64, f64),
    /// Which way the bow points, in degrees: 0 is toward -Z, 90 toward -X
    /// (turning about +Y).
    pub heading_degrees: f32,
    /// Distance between the bow and stern sample points, in meters.
    pub sample_length: f32,
    /// Distance between the port and starboard sample points, in meters.
    pub sample_beam: f32,
    /// Seconds for the height to cover about two thirds of the way to the
    /// sea's. Larger feels heavier.
    pub heave_response_secs: f32,
    /// The same for pitch and roll.
    pub tilt_response_secs: f32,
    /// Scales the wave-derived pitch and roll (1 follows the surface).
    pub tilt_scale: f32,
}

impl Default for ShipMotionConfig {
    fn default() -> Self {
        Self {
            position: (0.0, 0.0),
            heading_degrees: 0.0,
            sample_length: 36.0,
            sample_beam: 10.0,
            heave_response_secs: 1.0,
            tilt_response_secs: 1.5,
            tilt_scale: 1.0,
        }
    }
}

/// The ship's current motion (sim state; visible in the inspector).
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct ShipMotion {
    /// Height of the waterline origin above sea level, in meters.
    pub heave: f64,
    /// Bow up is positive, in radians.
    pub pitch: f32,
    /// Starboard down is positive, in radians.
    pub roll: f32,
    /// How fast pitch and roll are changing, in radians per second. The
    /// player controller uses these for stumbles.
    pub pitch_rate: f32,
    pub roll_rate: f32,
}

/// What the four samples ask for: height, pitch, roll.
fn target(config: &ShipMotionConfig, waves: &WaveSet, t: f64) -> (f64, f32, f32) {
    let heading = config.heading_degrees.to_radians();
    let (sin, cos) = (f64::from(heading).sin(), f64::from(heading).cos());
    // Ship-local (x, z) offsets turned by the heading, then placed at the
    // ship's position.
    let at = |x: f64, z: f64| {
        let wx = config.position.0 + x * cos + z * sin;
        let wz = config.position.1 - x * sin + z * cos;
        waves.height(wx, wz, t)
    };
    let half_length = f64::from(config.sample_length.max(0.1)) / 2.0;
    let half_beam = f64::from(config.sample_beam.max(0.1)) / 2.0;
    let bow = at(0.0, -half_length);
    let stern = at(0.0, half_length);
    let port = at(-half_beam, 0.0);
    let starboard = at(half_beam, 0.0);

    let height = (bow + stern + port + starboard) / 4.0;
    let pitch = (bow - stern).atan2(2.0 * half_length) as f32;
    let roll = (port - starboard).atan2(2.0 * half_beam) as f32;
    (height, pitch * config.tilt_scale, roll * config.tilt_scale)
}

impl ShipMotion {
    /// The motion exactly matching the sea at time `t` (no lag), for the
    /// first tick.
    pub fn settled(config: &ShipMotionConfig, waves: &WaveSet, t: f64) -> Self {
        let (heave, pitch, roll) = target(config, waves, t);
        Self {
            heave,
            pitch,
            roll,
            ..Self::default()
        }
    }

    /// Eases toward the sea at time `t` over `dt` seconds.
    pub fn step(&mut self, config: &ShipMotionConfig, waves: &WaveSet, t: f64, dt: f64) {
        let (heave, pitch, roll) = target(config, waves, t);
        // Exponential easing: the same curve at any tick rate.
        let ease = |secs: f32| 1.0 - (-dt / f64::from(secs.max(0.01))).exp();
        let (k_heave, k_tilt) = (
            ease(config.heave_response_secs),
            ease(config.tilt_response_secs) as f32,
        );
        let (old_pitch, old_roll) = (self.pitch, self.roll);
        self.heave += (heave - self.heave) * k_heave;
        self.pitch += (pitch - self.pitch) * k_tilt;
        self.roll += (roll - self.roll) * k_tilt;
        if dt > 0.0 {
            self.pitch_rate = ((self.pitch - old_pitch) as f64 / dt) as f32;
            self.roll_rate = ((self.roll - old_roll) as f64 / dt) as f32;
        }
    }

    /// The ship's world rotation: heading, then pitch, then roll.
    pub fn rotation(&self, config: &ShipMotionConfig) -> Quat {
        let heading = Quat::from_rotation_y(config.heading_degrees.to_radians());
        heading * Quat::from_euler(EulerRot::XZY, self.pitch, -self.roll, 0.0)
    }

    /// The ship's world position (its waterline origin).
    pub fn translation(&self, config: &ShipMotionConfig) -> DVec3 {
        DVec3::new(config.position.0, self.heave, config.position.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::math::Vec3;
    use engine_core::waves::Wave;

    fn waves(list: &[Wave]) -> WaveSet {
        WaveSet::new(list).unwrap()
    }

    /// One long swell travelling toward -Z (from stern to bow).
    fn head_sea() -> WaveSet {
        waves(&[Wave {
            amplitude: 1.0,
            wavelength: 144.0,
            direction_degrees: -90.0,
            speed: 15.0,
            phase: 0.0,
        }])
    }

    #[test]
    fn shipped_ship_config_is_valid() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/ship.ron");
        let config: ShipConfig = engine_core::config::load_ron(&path).unwrap();
        assert_eq!(
            config.motion,
            ShipMotionConfig::default(),
            "motion defaults match the shipped file"
        );
    }

    #[test]
    fn flat_sea_keeps_the_ship_level() {
        let flat = waves(&[]);
        let c = ShipMotionConfig::default();
        let m = ShipMotion::settled(&c, &flat, 3.0);
        assert_eq!((m.heave, m.pitch, m.roll), (0.0, 0.0, 0.0));
    }

    #[test]
    fn bow_higher_than_stern_pitches_the_bow_up() {
        let c = ShipMotionConfig::default();
        let sea = head_sea();
        // Find a moment when the bow sample is above the stern sample.
        let t = (0..400)
            .map(|i| f64::from(i) * 0.05)
            .find(|&t| sea.height(0.0, -18.0, t) > sea.height(0.0, 18.0, t) + 0.3)
            .unwrap();
        let m = ShipMotion::settled(&c, &sea, t);
        assert!(m.pitch > 0.0);
        assert!(m.roll.abs() < 1e-6, "a head sea doesn't roll the ship");
        // Positive pitch really lifts the bow (-Z) in world space.
        let bow = m.rotation(&c) * Vec3::new(0.0, 0.0, -18.0);
        assert!(bow.y > 0.0, "{bow}");
    }

    #[test]
    fn beam_sea_rolls_toward_the_low_side() {
        // A swell travelling along +X: port and starboard differ.
        let sea = waves(&[Wave {
            amplitude: 1.0,
            wavelength: 60.0,
            direction_degrees: 0.0,
            speed: 9.7,
            phase: 0.0,
        }]);
        let c = ShipMotionConfig::default();
        let t = (0..400)
            .map(|i| f64::from(i) * 0.05)
            .find(|&t| sea.height(5.0, 0.0, t) < sea.height(-5.0, 0.0, t) - 0.2)
            .unwrap();
        let m = ShipMotion::settled(&c, &sea, t);
        assert!(m.roll > 0.0, "starboard lower: positive roll");
        let starboard = m.rotation(&c) * Vec3::new(5.0, 0.0, 0.0);
        assert!(starboard.y < 0.0, "{starboard}");
        assert!(m.pitch.abs() < 1e-6);
    }

    #[test]
    fn heading_turns_where_the_ship_samples() {
        // Heading 90 degrees: the bow points toward -X, so the head sea now
        // comes from the side and rolls the ship instead of pitching it.
        let c = ShipMotionConfig {
            heading_degrees: 90.0,
            ..Default::default()
        };
        let sea = head_sea();
        let m = (0..400)
            .map(|i| ShipMotion::settled(&c, &sea, f64::from(i) * 0.05))
            .max_by(|a, b| a.roll.abs().total_cmp(&b.roll.abs()))
            .unwrap();
        assert!(m.roll.abs() > 0.02, "{m:?}");
        assert!(m.pitch.abs() < 1e-6, "{m:?}");
        let bow = m.rotation(&c) * Vec3::new(0.0, 0.0, -1.0);
        assert!(bow.x < -0.9, "bow points toward -X: {bow}");
    }

    #[test]
    fn the_ship_lags_the_sea_instead_of_snapping() {
        let c = ShipMotionConfig::default();
        let sea = head_sea();
        let mut m = ShipMotion::default();
        // One short tick moves only a little of the way.
        let (target_heave, _, _) = target(&c, &sea, 0.0);
        m.step(&c, &sea, 0.0, 1.0 / 60.0);
        assert!(m.heave.abs() < target_heave.abs() * 0.05 + 1e-9);
        // After many response times it has caught up with a still sea.
        let still = waves(&[Wave {
            amplitude: 0.5,
            wavelength: 50.0,
            direction_degrees: 0.0,
            speed: 0.0,
            phase: 0.4,
        }]);
        let mut m = ShipMotion::default();
        for _ in 0..600 {
            m.step(&c, &still, 0.0, 1.0 / 60.0);
        }
        let settled = ShipMotion::settled(&c, &still, 0.0);
        assert!((m.heave - settled.heave).abs() < 1e-3);
        assert!((m.roll - settled.roll).abs() < 1e-3);
    }

    #[test]
    fn same_motion_at_30_and_60_hz() {
        let c = ShipMotionConfig::default();
        let sea = head_sea();
        let run = |hz: u32| {
            let dt = 1.0 / f64::from(hz);
            let mut m = ShipMotion::settled(&c, &sea, 0.0);
            for i in 1..=hz * 20 {
                m.step(&c, &sea, f64::from(i) * dt, dt);
            }
            m
        };
        let (a, b) = (run(30), run(60));
        assert!((a.heave - b.heave).abs() < 0.02, "{a:?} vs {b:?}");
        assert!((a.pitch - b.pitch).abs() < 0.002, "{a:?} vs {b:?}");
        assert!((a.roll - b.roll).abs() < 0.002, "{a:?} vs {b:?}");
    }
}
