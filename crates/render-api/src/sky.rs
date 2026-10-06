//! The sky: a banded gradient from horizon to zenith, haze, and stars.
//!
//! The gradient reuses the look algorithm (D-034): elevation stands in for
//! light level, so `Look::shade(sky_ramp, 1 - elevation / gradient, haze, ...)`
//! gives the exact palette index for a sky pixel (see [`sky_light`]).

use engine_core::math::Vec3;

/// The sky for one frame (in [`crate::RenderSnapshot::sky`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sky {
    /// Ramp from horizon (first color) to zenith (last color).
    pub ramp: u8,
    /// Elevation in degrees over which the ramp spans; above it, the last
    /// (zenith) color.
    pub gradient_degrees: f32,
    /// How much the sky is veiled by haze, 0 (clear) to 1 (fully the fog
    /// color), drawn as banded dither like fog.
    pub haze: f32,
    pub stars: Option<Stars>,
}

/// Stars: single pixels at infinity that twinkle by stepping through a ramp.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stars {
    /// Star colors, brightest first. Each star has a base brightness step and
    /// twinkles one step dimmer and back.
    pub ramp: u8,
    pub count: u32,
    pub seed: u32,
    /// Stars sit at least this high above the horizon, in degrees.
    pub min_elevation_degrees: f32,
    /// Fraction of stars visible, 0 to 1 (clouds, storms). The same stars
    /// disappear first as it drops.
    pub visibility: f32,
    /// Average twinkles per second.
    pub twinkle_hz: f32,
    /// Twinkle clock in seconds.
    pub time: f64,
}

/// The light level the gradient uses at `elevation_degrees` (see module docs).
pub fn sky_light(elevation_degrees: f32, gradient_degrees: f32) -> f32 {
    let t = (elevation_degrees / gradient_degrees.max(0.001)).clamp(0.0, 1.0);
    1.0 - t
}

/// One generated star.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StarPoint {
    /// Unit direction (world space).
    pub direction: Vec3,
    /// 0..1: stars below `visibility` are shown.
    pub rank: f32,
    /// 0..1: base brightness (0 brightest).
    pub brightness: f32,
    /// Twinkle phase offset (cycles) and rate multiplier.
    pub phase: f32,
    pub rate: f32,
}

/// Deterministic star field: the same `seed` always gives the same sky, on
/// every renderer. Directions are uniform over the dome above
/// `min_elevation_degrees`.
pub fn generate_stars(count: u32, seed: u32, min_elevation_degrees: f32) -> Vec<StarPoint> {
    let mut state = u64::from(seed) ^ 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        // SplitMix64: small, fast, good enough for a star field.
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    };
    let min_y = min_elevation_degrees.to_radians().sin().clamp(0.0, 1.0);
    (0..count)
        .map(|_| {
            // Uniform on the sphere band y in [min_y, 1].
            let y = min_y + next() * (1.0 - min_y);
            let azimuth = next() * std::f32::consts::TAU;
            let r = (1.0 - y * y).max(0.0).sqrt();
            StarPoint {
                direction: Vec3::new(r * azimuth.cos(), y, r * azimuth.sin()),
                rank: next(),
                // Most stars dim, a few bright.
                brightness: next().powf(0.5),
                phase: next(),
                rate: 0.5 + next(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_are_deterministic_and_above_the_horizon() {
        let a = generate_stars(500, 7, 5.0);
        let b = generate_stars(500, 7, 5.0);
        assert_eq!(a, b);
        assert_ne!(a, generate_stars(500, 8, 5.0));
        let min_y = 5f32.to_radians().sin();
        for s in &a {
            assert!(s.direction.y >= min_y - 1e-6);
            assert!((s.direction.length() - 1.0).abs() < 1e-4);
            assert!((0.0..1.0).contains(&s.rank));
        }
    }

    #[test]
    fn sky_light_spans_the_gradient() {
        assert_eq!(sky_light(0.0, 30.0), 1.0);
        assert_eq!(sky_light(15.0, 30.0), 0.5);
        assert_eq!(sky_light(80.0, 30.0), 0.0);
        assert_eq!(
            sky_light(-10.0, 30.0),
            1.0,
            "below the horizon: horizon color"
        );
    }
}
