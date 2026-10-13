//! A cheap-video look over a palette-indexed frame (D-087): snow, a
//! tracking band that rolls up the picture shifting its rows sideways, rows
//! that jitter, and colors bleeding to the right. It uses only colors
//! already in the frame plus the snow colors (all palette indices), with no
//! gradients, so it stays inside the retro rules.
//!
//! [`apply`] is the reference: the software renderer calls it, and the GPU
//! retro path runs the same arithmetic in `vhs.wgsl`, matching it pixel for
//! pixel (integer hashing and integer thresholds only). The game fills a
//! [`Vhs`] in the snapshot; the renderer works out rows from its own frame
//! height, so the game never needs to know the resolution.

/// The effect's settings for one frame (in [`crate::RenderSnapshot::vhs`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vhs {
    /// Picks the pattern: a new seed, new snow (change it a few dozen
    /// times a second for live static).
    pub seed: u32,
    /// Share of pixels replaced by snow, 0 to 1.
    pub snow: f32,
    /// The snow's colors (palette indices); each snow pixel picks one.
    pub snow_colors: [u8; 4],
    /// Colors bleed to the right by this many pixels, on every other pixel
    /// (a checker), 0 for none.
    pub bleed: u32,
    /// Share of rows outside the band shifted one pixel, 0 to 1.
    pub jitter: f32,
    /// The tracking band: its top as a share of the frame's height (it may
    /// be partly off either edge), and its height as a share.
    pub band_top: f32,
    pub band_height: f32,
    /// Rows inside the band shift right by up to this many pixels.
    pub band_shift: u32,
    /// Extra snow inside the band, 0 to 1 (added to `snow`).
    pub band_snow: f32,
}

impl Default for Vhs {
    fn default() -> Self {
        Self {
            seed: 0,
            snow: 0.0,
            snow_colors: [0; 4],
            bleed: 0,
            jitter: 0.0,
            band_top: 0.0,
            band_height: 0.0,
            band_shift: 0,
            band_snow: 0.0,
        }
    }
}

/// The settings as the renderers use them: integers only, so the CPU and
/// the GPU agree exactly. Thresholds are out of 65536.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VhsParams {
    pub seed: u32,
    pub snow: u32,
    pub band_snow: u32,
    pub jitter: u32,
    pub snow_colors: [u32; 4],
    pub bleed: u32,
    /// The band's first row and how many rows it covers.
    pub band_top: i32,
    pub band_rows: u32,
    pub band_shift: u32,
}

/// A share (0 to 1) as a threshold out of 65536.
fn threshold(share: f32) -> u32 {
    (share.clamp(0.0, 1.0) * 65536.0).round() as u32
}

impl Vhs {
    /// The integer settings for a frame `height` pixels tall.
    pub fn params(&self, height: u32) -> VhsParams {
        let h = height as f32;
        VhsParams {
            seed: self.seed,
            snow: threshold(self.snow),
            band_snow: threshold(self.snow + self.band_snow),
            jitter: threshold(self.jitter),
            snow_colors: self.snow_colors.map(u32::from),
            bleed: self.bleed,
            band_top: (self.band_top * h).floor() as i32,
            band_rows: (self.band_height.max(0.0) * h).round() as u32,
            band_shift: self.band_shift,
        }
    }
}

/// An integer hash of a pixel and the seed (the same in `vhs.wgsl`).
pub fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = (x.wrapping_mul(0x8da6_b343))
        ^ (y.wrapping_mul(0xd816_3841))
        ^ (seed.wrapping_mul(0xcb1a_b31f));
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    h
}

/// The palette index at (`x`, `y`) after the effect, reading the untouched
/// frame through `source(x, y)` (`width` wide).
pub fn pixel(p: &VhsParams, width: u32, x: u32, y: u32, source: impl Fn(u32, u32) -> u8) -> u8 {
    let row = hash(0x5bd1_e995, y, p.seed);
    let in_band = (y as i32) >= p.band_top && (y as i32) < p.band_top + p.band_rows as i32;
    // Where along the row this pixel reads from: the band shifts rows
    // right; elsewhere a few rows jitter by one pixel.
    let shift = if in_band {
        row % (p.band_shift + 1)
    } else if (row & 0xffff) < p.jitter {
        1
    } else {
        0
    };
    // Bleed: every other pixel (a checker) shows the color from further
    // left, so colors smear rightward.
    let bleed = if (x + y) & 1 == 0 { p.bleed } else { 0 };
    let from = x.saturating_sub(shift + bleed).min(width.saturating_sub(1));
    let n = hash(x, y, p.seed);
    let snow = if in_band { p.band_snow } else { p.snow };
    if (n & 0xffff) < snow {
        return p.snow_colors[((n >> 16) & 3) as usize] as u8;
    }
    source(from, y)
}

/// Applies the effect to `frame` (palette indices, row-major, `size`) in
/// place. `scratch` holds a copy of the untouched frame (reused: no
/// allocation once it has grown to the frame's size).
pub fn apply(vhs: &Vhs, frame: &mut [u8], size: (u32, u32), scratch: &mut Vec<u8>) {
    let (w, h) = size;
    scratch.clear();
    scratch.extend_from_slice(frame);
    let p = vhs.params(h);
    for y in 0..h {
        for x in 0..w {
            frame[(y * w + x) as usize] =
                pixel(&p, w, x, y, |sx, sy| scratch[(sy * w + sx) as usize]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of vertical stripes: each column's index is its x mod 7.
    fn stripes(size: (u32, u32)) -> Vec<u8> {
        (0..size.1)
            .flat_map(|_| (0..size.0).map(|x| (x % 7) as u8))
            .collect()
    }

    #[test]
    fn nothing_changes_with_everything_off() {
        let size = (64, 36);
        let mut frame = stripes(size);
        let before = frame.clone();
        apply(&Vhs::default(), &mut frame, size, &mut Vec::new());
        assert_eq!(frame, before);
    }

    #[test]
    fn snow_covers_about_its_share_in_its_colors() {
        let size = (320, 180);
        let mut frame = vec![0u8; (size.0 * size.1) as usize];
        let vhs = Vhs {
            seed: 3,
            snow: 0.25,
            snow_colors: [9, 10, 11, 12],
            ..Vhs::default()
        };
        apply(&vhs, &mut frame, size, &mut Vec::new());
        let snowed = frame.iter().filter(|&&p| p != 0).count() as f32 / frame.len() as f32;
        assert!((snowed - 0.25).abs() < 0.01, "{snowed}");
        assert!(frame.iter().all(|&p| p == 0 || (9..=12).contains(&p)));
        // A new seed, new snow.
        let mut again = vec![0u8; frame.len()];
        apply(&Vhs { seed: 4, ..vhs }, &mut again, size, &mut Vec::new());
        assert_ne!(again, frame);
    }

    #[test]
    fn the_band_shifts_its_rows_and_nothing_else() {
        let size = (64, 100);
        let mut frame = stripes(size);
        let before = frame.clone();
        let vhs = Vhs {
            seed: 1,
            band_top: 0.4,
            band_height: 0.1,
            band_shift: 3,
            ..Vhs::default()
        };
        apply(&vhs, &mut frame, size, &mut Vec::new());
        let row = |f: &[u8], y: u32| f[(y * size.0) as usize..((y + 1) * size.0) as usize].to_vec();
        let mut shifted = 0;
        for y in 0..size.1 {
            if (40..50).contains(&y) {
                // Shifted right by 0 to 3: the colors still come from the
                // same row, a little to the left.
                let r = row(&frame, y);
                let s = (0..=3).find(|&s| {
                    (s..size.0).all(|x| r[x as usize] == before[(y * size.0 + x - s) as usize])
                });
                assert!(s.is_some(), "row {y}");
                shifted += u32::from(s != Some(0));
            } else {
                assert_eq!(row(&frame, y), row(&before, y), "row {y} untouched");
            }
        }
        assert!(shifted > 0, "some band rows shift");
    }

    #[test]
    fn band_shifts_spread_evenly_over_seeds() {
        // Each band row shifts 0 to band_shift pixels, about equally often.
        let mut counts = [0u32; 4];
        for seed in 0..500 {
            for y in 0..10 {
                let row = hash(0x5bd1_e995, y, seed);
                counts[(row % 4) as usize] += 1;
            }
        }
        for c in counts {
            assert!((c as f32 / 5000.0 - 0.25).abs() < 0.03, "{counts:?}");
        }
    }

    #[test]
    fn bleeding_smears_colors_right_on_a_checker() {
        let size = (16, 4);
        let mut frame = stripes(size);
        let before = frame.clone();
        let vhs = Vhs {
            bleed: 1,
            ..Vhs::default()
        };
        apply(&vhs, &mut frame, size, &mut Vec::new());
        for y in 0..size.1 {
            for x in 1..size.0 {
                let i = (y * size.0 + x) as usize;
                let expected = if (x + y) % 2 == 0 {
                    before[i - 1]
                } else {
                    before[i]
                };
                assert_eq!(frame[i], expected, "({x}, {y})");
            }
        }
    }

    #[test]
    fn rows_come_out_the_same_at_any_resolution_share() {
        // The band is placed by shares of the height.
        let p = Vhs {
            band_top: 0.5,
            band_height: 0.1,
            ..Vhs::default()
        };
        assert_eq!((p.params(180).band_top, p.params(180).band_rows), (90, 18));
        assert_eq!((p.params(360).band_top, p.params(360).band_rows), (180, 36));
    }
}
