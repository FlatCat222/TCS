//! The wave function: the sea surface as a sum of directional sine waves.
//!
//! This is the **one** definition of the sea's shape (handoff section 10).
//! The simulation samples it for ship motion; the renderer's water shader
//! evaluates exactly the same formula. Both read the same [`WaveSet`], so
//! what the player sees is what the ship rides on.
//!
//! Height at world position `(x, z)` and time `t` seconds:
//!
//! `h = sum_i a_i * sin(k_i * (d_i . (x, z)) - k_i * c_i * t + phi_i)`
//!
//! with amplitude `a`, wavenumber `k = 2 pi / wavelength`, unit travel
//! direction `d` (degrees counter-clockwise from +X toward +Z), phase speed
//! `c` (m/s), and phase offset `phi` (radians).
//!
//! For the GPU, [`WaveSet::gpu_phases`] folds the large terms (world origin
//! and time) into one phase per wave in `f64`, so the shader only adds small
//! local offsets in `f32`. This keeps precision far from the world origin.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

/// The most waves a set may hold (the shader evaluates this many).
pub const MAX_WAVES: usize = 4;

/// One directional sine wave.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wave {
    /// Peak height above the mean surface, in meters.
    pub amplitude: f32,
    /// Crest-to-crest distance, in meters.
    pub wavelength: f32,
    /// Travel direction in degrees, counter-clockwise from +X toward +Z.
    pub direction_degrees: f32,
    /// Phase speed in meters per second.
    pub speed: f32,
    /// Phase offset in radians.
    #[serde(default)]
    pub phase: f32,
}

impl Wave {
    /// A flat wave (no height), used to fill unused slots.
    pub const FLAT: Self = Self {
        amplitude: 0.0,
        wavelength: 1.0,
        direction_degrees: 0.0,
        speed: 0.0,
        phase: 0.0,
    };

    fn wavenumber(&self) -> f64 {
        TAU / f64::from(self.wavelength.max(1e-3))
    }

    fn direction(&self) -> (f64, f64) {
        let r = f64::from(self.direction_degrees).to_radians();
        (r.cos(), r.sin())
    }
}

/// Validation errors for wave settings.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum WaveError {
    #[error("{0} waves given; the limit is {MAX_WAVES}")]
    TooManyWaves(usize),
    #[error("wave {0}: wavelength must be a positive number")]
    BadWavelength(usize),
    #[error("wave {0}: amplitude must be a non-negative number")]
    BadAmplitude(usize),
}

/// Up to [`MAX_WAVES`] waves describing one sea state. Unused slots are flat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveSet {
    pub waves: [Wave; MAX_WAVES],
}

impl Default for WaveSet {
    fn default() -> Self {
        Self::FLAT
    }
}

impl WaveSet {
    /// A perfectly flat sea.
    pub const FLAT: Self = Self {
        waves: [Wave::FLAT; MAX_WAVES],
    };

    /// Builds a set from config, checking every wave.
    pub fn new(waves: &[Wave]) -> Result<Self, WaveError> {
        if waves.len() > MAX_WAVES {
            return Err(WaveError::TooManyWaves(waves.len()));
        }
        let mut set = Self::FLAT;
        for (i, w) in waves.iter().enumerate() {
            if !w.wavelength.is_finite() || w.wavelength <= 0.0 {
                return Err(WaveError::BadWavelength(i));
            }
            if !w.amplitude.is_finite() || w.amplitude < 0.0 {
                return Err(WaveError::BadAmplitude(i));
            }
            set.waves[i] = *w;
        }
        Ok(set)
    }

    /// Surface height at world `(x, z)` at time `t` seconds.
    pub fn height(&self, x: f64, z: f64, t: f64) -> f64 {
        self.waves
            .iter()
            .map(|w| {
                let k = w.wavenumber();
                let (dx, dz) = w.direction();
                let theta = k * (dx * x + dz * z) - k * f64::from(w.speed) * t + f64::from(w.phase);
                f64::from(w.amplitude) * theta.sin()
            })
            .sum()
    }

    /// The highest the surface can ever be (sum of amplitudes).
    pub fn max_height(&self) -> f64 {
        self.waves.iter().map(|w| f64::from(w.amplitude)).sum()
    }

    /// Per-wave data for a shader evaluating heights relative to `origin`:
    /// returns `(dir_x, dir_z, k, amplitude)` and the folded phase for each
    /// wave, so that `height(origin + l) = sum a * sin(k * (d . l) + phase)`.
    pub fn gpu_params(
        &self,
        origin_x: f64,
        origin_z: f64,
        t: f64,
    ) -> ([[f32; 4]; MAX_WAVES], [f32; MAX_WAVES]) {
        let mut params = [[0.0; 4]; MAX_WAVES];
        let mut phases = [0.0; MAX_WAVES];
        for (i, w) in self.waves.iter().enumerate() {
            let k = w.wavenumber();
            let (dx, dz) = w.direction();
            let phase = k * (dx * origin_x + dz * origin_z) - k * f64::from(w.speed) * t
                + f64::from(w.phase);
            params[i] = [dx as f32, dz as f32, k as f32, w.amplitude];
            phases[i] = phase.rem_euclid(TAU) as f32;
        }
        (params, phases)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> WaveSet {
        WaveSet::new(&[
            Wave {
                amplitude: 0.8,
                wavelength: 40.0,
                direction_degrees: 0.0,
                speed: 6.0,
                phase: 0.0,
            },
            Wave {
                amplitude: 0.3,
                wavelength: 13.0,
                direction_degrees: 60.0,
                speed: 3.5,
                phase: 1.0,
            },
        ])
        .unwrap()
    }

    #[test]
    fn flat_sea_is_zero_everywhere() {
        assert_eq!(WaveSet::FLAT.height(123.0, -45.0, 99.0), 0.0);
    }

    #[test]
    fn golden_heights() {
        // Recorded values, each also checked by hand: any change to the wave
        // formula breaks these.
        let w = sample();
        let cases = [
            ((0.0, 0.0, 0.0), 0.252441),
            ((10.0, 0.0, 0.0), 0.718531),
            ((3.0, 7.0, 2.5), -0.636903),
            ((-120.0, 55.0, 600.0), -0.262219),
        ];
        for ((x, z, t), expected) in cases {
            let h = w.height(x, z, t);
            assert!(
                (h - expected).abs() < 1e-5,
                "height({x}, {z}, {t}) = {h:.6}, expected {expected}"
            );
        }
    }

    #[test]
    fn single_wave_shape() {
        let w = WaveSet::new(&[Wave {
            amplitude: 2.0,
            wavelength: 8.0,
            direction_degrees: 0.0,
            speed: 0.0,
            phase: 0.0,
        }])
        .unwrap();
        // Peak a quarter wavelength from a zero crossing, trough three quarters.
        assert!((w.height(2.0, 0.0, 0.0) - 2.0).abs() < 1e-9);
        assert!((w.height(6.0, 0.0, 0.0) + 2.0).abs() < 1e-9);
        // Constant along the crest line (perpendicular to travel).
        assert!((w.height(2.0, 50.0, 0.0) - 2.0).abs() < 1e-9);
        assert_eq!(w.max_height(), 2.0);
    }

    #[test]
    fn waves_travel_at_their_speed() {
        let w = sample();
        // A single wave pattern shifted by speed * t matches the original.
        let one = WaveSet::new(&[w.waves[0]]).unwrap();
        let t = 3.0;
        let shift = f64::from(w.waves[0].speed) * t;
        assert!((one.height(5.0 + shift, 0.0, t) - one.height(5.0, 0.0, 0.0)).abs() < 1e-9);
    }

    #[test]
    fn gpu_params_reproduce_height_far_from_origin() {
        // The shader's split (folded phase + small local offset) must equal
        // the direct formula, even 10,000 km out and an hour in.
        let w = sample();
        let (ox, oz, t) = (1.0e7, -3.3e6, 3600.0);
        let (params, phases) = w.gpu_params(ox, oz, t);
        for (lx, lz) in [(0.0, 0.0), (12.5, -7.0), (-300.0, 410.0)] {
            let gpu: f64 = (0..MAX_WAVES)
                .map(|i| {
                    let [dx, dz, k, a] = params[i].map(f64::from);
                    a * (k * (dx * lx + dz * lz) + f64::from(phases[i])).sin()
                })
                .sum();
            let direct = w.height(ox + lx, oz + lz, t);
            assert!(
                (gpu - direct).abs() < 1e-3,
                "local ({lx}, {lz}): gpu {gpu} vs direct {direct}"
            );
        }
    }

    #[test]
    fn validation() {
        let mut bad = sample().waves;
        bad[0].wavelength = 0.0;
        assert_eq!(WaveSet::new(&bad[..1]), Err(WaveError::BadWavelength(0)));
        bad[0].wavelength = 1.0;
        bad[0].amplitude = -1.0;
        assert_eq!(WaveSet::new(&bad[..1]), Err(WaveError::BadAmplitude(0)));
        assert_eq!(
            WaveSet::new(&[Wave::FLAT; 5]),
            Err(WaveError::TooManyWaves(5))
        );
    }
}
