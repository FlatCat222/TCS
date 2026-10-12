//! The sim's random numbers: seeded by the host and stored in the sim, so a
//! voyage replays the same way from the same seed and state (handoff
//! section 16). SplitMix64: tiny, fast on a Pi Zero, good enough for
//! gameplay.

/// A seeded random number generator. Part of the sim state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimRng {
    state: u64,
}

impl SimRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The generator's whole state, for snapshots; `SimRng::new(state)`
    /// restores it.
    pub fn state(&self) -> u64 {
        self.state
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `[0, 1)`.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A number in `[lo, hi)`.
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }

    /// A number in `[lo, hi]`, most often near `mode` (a triangular
    /// distribution: likelier the closer to `mode`).
    pub fn triangular(&mut self, lo: f32, mode: f32, hi: f32) -> f32 {
        let (lo, hi) = (lo.min(hi), lo.max(hi));
        let mode = mode.clamp(lo, hi);
        let span = hi - lo;
        if span <= 0.0 {
            return lo;
        }
        let u = self.next_f32();
        let split = (mode - lo) / span;
        if u < split {
            lo + (u * span * (mode - lo)).sqrt()
        } else {
            hi - ((1.0 - u) * span * (hi - mode)).sqrt()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_numbers_different_seed_different_numbers() {
        let (mut a, mut b, mut c) = (SimRng::new(7), SimRng::new(7), SimRng::new(8));
        let xs: Vec<u64> = (0..5).map(|_| a.next_u64()).collect();
        let ys: Vec<u64> = (0..5).map(|_| b.next_u64()).collect();
        let zs: Vec<u64> = (0..5).map(|_| c.next_u64()).collect();
        assert_eq!(xs, ys);
        assert_ne!(xs, zs);
    }

    #[test]
    fn triangular_numbers_cluster_near_the_mode() {
        let mut rng = SimRng::new(3);
        let xs: Vec<f32> = (0..20_000).map(|_| rng.triangular(0.4, 0.6, 0.7)).collect();
        assert!(xs.iter().all(|&x| (0.4..=0.7).contains(&x)));
        let mean = xs.iter().sum::<f32>() / xs.len() as f32;
        assert!((mean - (0.4 + 0.6 + 0.7) / 3.0).abs() < 0.005, "{mean}");
        // Near the mode is far likelier than near the low end.
        let near = |c: f32| xs.iter().filter(|&&x| (x - c).abs() < 0.025).count();
        assert!(
            near(0.6) > 3 * near(0.425),
            "{} vs {}",
            near(0.6),
            near(0.425)
        );
    }

    #[test]
    fn floats_stay_in_range_and_spread_out() {
        let mut rng = SimRng::new(1);
        let samples: Vec<f32> = (0..10_000).map(|_| rng.range(-2.0, 3.0)).collect();
        assert!(samples.iter().all(|&x| (-2.0..3.0).contains(&x)));
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        assert!((mean - 0.5).abs() < 0.1, "{mean}");
    }
}
