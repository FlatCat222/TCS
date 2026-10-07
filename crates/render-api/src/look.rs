//! The retro look, as data and a specified per-pixel algorithm (D-034).
//!
//! # The algorithm
//! For each pixel at low-res screen position `(x, y)`:
//! 1. **Light level** `l` in `[0, 1]` from [`light_level`] (ambient plus
//!    one directional light). Emissive ramps use `l = 1`.
//! 2. **Ramp step.** With `n` colors in the ramp, `s = (1 - l) * (n - 1)`.
//!    Take `floor(s)`, and step one further when `fract(s) > t`, where `t` is
//!    the dither threshold below. The step's color is the lit color.
//! 3. **Fog.** `f` in `[0, 1]` from [`fog_factor`]. It is banded into
//!    `fog_bands` levels: `k = floor(f * fog_bands + 0.5)`. The pixel shows the fog
//!    color when `bayer(x, y) < k / fog_bands`, else the lit color. Each band
//!    is therefore a fixed ordered-dither density, never a smooth blend.
//!
//! The dither threshold is `t = 0.5 + (bayer(x, y) - 0.5) * strength`, where
//! `bayer(x, y) = (B[y mod m][x mod m] + 0.5) / m^2` for the standard Bayer
//! matrix `B` of size `m`. At `strength = 0`, steps round to hard bands.
//!
//! Every output is a palette index, so no pixel can fall outside the palette.

use std::collections::HashMap;

use engine_core::math::Vec3;
use serde::{Deserialize, Serialize};

use crate::snapshot::{Fog, Lighting};

/// Index of a ramp in the look definition (what mesh vertices store).
pub type RampId = u8;

/// The most colors a ramp may have (GPU renderers store ramps in a fixed-width
/// table).
pub const MAX_RAMP_LEN: usize = 30;

/// The look as written in `config/look.ron`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookConfig {
    /// `"rrggbb"` hex colors.
    pub palette: Vec<String>,
    pub ramps: Vec<RampConfig>,
    pub dither: DitherConfig,
    pub fog_bands: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RampConfig {
    pub name: String,
    /// Brightest first, as palette hex colors.
    pub colors: Vec<String>,
    #[serde(default)]
    pub emissive: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DitherConfig {
    /// 2, 4, or 8.
    pub matrix_size: u32,
    /// 0 = hard bands, 1 = full ordered dithering.
    pub strength: f32,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum LookError {
    #[error("palette is empty")]
    EmptyPalette,
    #[error("palette has {0} colors; the limit is 256")]
    PaletteTooLarge(usize),
    #[error("{0:?} is not a valid \"rrggbb\" color")]
    BadColor(String),
    #[error("palette lists {0} twice")]
    DuplicateColor(String),
    #[error("ramp {ramp:?} uses {color}, which is not in the palette")]
    ColorNotInPalette { ramp: String, color: String },
    #[error("ramp {0:?} has no colors")]
    EmptyRamp(String),
    #[error("ramp {ramp:?} has {len} colors; the limit is {MAX_RAMP_LEN}")]
    RampTooLong { ramp: String, len: usize },
    #[error("two ramps are named {0:?}")]
    DuplicateRamp(String),
    #[error("{0} ramps; the limit is 256")]
    TooManyRamps(usize),
    #[error("dither matrix size must be 2, 4, or 8 (got {0})")]
    BadDitherSize(u32),
    #[error("dither strength must be in 0..=1 (got {0})")]
    BadDitherStrength(f32),
    #[error("fog_bands must be at least 1")]
    NoFogBands,
}

/// One validated ramp: palette indices, brightest first.
#[derive(Debug, Clone, PartialEq)]
pub struct Ramp {
    pub name: String,
    pub colors: Vec<u8>,
    pub emissive: bool,
}

/// The validated look, ready to render with.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    palette: Vec<[u8; 3]>,
    ramps: Vec<Ramp>,
    ramp_ids: HashMap<String, RampId>,
    bayer: Vec<f32>,
    matrix_size: u32,
    dither_strength: f32,
    fog_bands: u32,
}

impl LookConfig {
    /// A minimal grey look, used when `look.ron` is missing so the game still
    /// runs (handoff section 15). One ramp, "grey", from white to black.
    pub fn fallback() -> Self {
        let greys = ["ffffff", "c8c8c8", "969696", "646464", "323232", "000000"];
        Self {
            palette: greys.map(String::from).to_vec(),
            ramps: vec![RampConfig {
                name: "grey".into(),
                colors: greys.map(String::from).to_vec(),
                emissive: false,
            }],
            dither: DitherConfig {
                matrix_size: 4,
                strength: 1.0,
            },
            fog_bands: 4,
        }
    }
}

impl Look {
    /// Validates a config. Every problem an artist could make in the file is
    /// reported as a [`LookError`] instead of rendering wrong.
    pub fn new(config: &LookConfig) -> Result<Self, LookError> {
        if config.palette.is_empty() {
            return Err(LookError::EmptyPalette);
        }
        if config.palette.len() > 256 {
            return Err(LookError::PaletteTooLarge(config.palette.len()));
        }
        let mut palette = Vec::with_capacity(config.palette.len());
        let mut index_of = HashMap::new();
        for hex in &config.palette {
            let rgb = parse_hex(hex)?;
            if index_of.insert(rgb, palette.len() as u8).is_some() {
                return Err(LookError::DuplicateColor(hex.clone()));
            }
            palette.push(rgb);
        }

        if config.ramps.len() > 256 {
            return Err(LookError::TooManyRamps(config.ramps.len()));
        }
        let mut ramps = Vec::with_capacity(config.ramps.len());
        let mut ramp_ids = HashMap::new();
        for (i, r) in config.ramps.iter().enumerate() {
            if r.colors.is_empty() {
                return Err(LookError::EmptyRamp(r.name.clone()));
            }
            if r.colors.len() > MAX_RAMP_LEN {
                return Err(LookError::RampTooLong {
                    ramp: r.name.clone(),
                    len: r.colors.len(),
                });
            }
            if ramp_ids.insert(r.name.clone(), i as RampId).is_some() {
                return Err(LookError::DuplicateRamp(r.name.clone()));
            }
            let colors = r
                .colors
                .iter()
                .map(|hex| {
                    let rgb = parse_hex(hex)?;
                    index_of
                        .get(&rgb)
                        .copied()
                        .ok_or_else(|| LookError::ColorNotInPalette {
                            ramp: r.name.clone(),
                            color: hex.clone(),
                        })
                })
                .collect::<Result<Vec<u8>, _>>()?;
            ramps.push(Ramp {
                name: r.name.clone(),
                colors,
                emissive: r.emissive,
            });
        }

        let DitherConfig {
            matrix_size,
            strength,
        } = config.dither;
        if ![2, 4, 8].contains(&matrix_size) {
            return Err(LookError::BadDitherSize(matrix_size));
        }
        if !(0.0..=1.0).contains(&strength) {
            return Err(LookError::BadDitherStrength(strength));
        }
        if config.fog_bands == 0 {
            return Err(LookError::NoFogBands);
        }

        Ok(Self {
            palette,
            ramps,
            ramp_ids,
            bayer: bayer_thresholds(matrix_size),
            matrix_size,
            dither_strength: strength,
            fog_bands: config.fog_bands,
        })
    }

    pub fn palette(&self) -> &[[u8; 3]] {
        &self.palette
    }

    pub fn ramps(&self) -> &[Ramp] {
        &self.ramps
    }

    /// Looks up a ramp by name, e.g. `look.ramp_id("wood")`.
    pub fn ramp_id(&self, name: &str) -> Option<RampId> {
        self.ramp_ids.get(name).copied()
    }

    pub fn matrix_size(&self) -> u32 {
        self.matrix_size
    }

    pub fn dither_strength(&self) -> f32 {
        self.dither_strength
    }

    pub fn fog_bands(&self) -> u32 {
        self.fog_bands
    }

    /// The Bayer threshold `(B[y][x] + 0.5) / m^2` for a low-res pixel.
    pub fn bayer(&self, x: u32, y: u32) -> f32 {
        // The size is a power of two (validated), so `& (m - 1)` is `% m`
        // without a division: this runs for every pixel on the CPU renderer.
        let m = self.matrix_size;
        let mask = m - 1;
        self.bayer[((y & mask) * m + (x & mask)) as usize]
    }

    /// The full threshold table, row-major, for uploading to a shader.
    pub fn bayer_table(&self) -> &[f32] {
        &self.bayer
    }

    /// Step 2 of the algorithm: the palette index for `ramp` at light level
    /// `light`, dithered at pixel `(x, y)`.
    pub fn lit_color(&self, ramp: RampId, light: f32, x: u32, y: u32) -> u8 {
        let ramp = &self.ramps[ramp as usize];
        let light = if ramp.emissive {
            1.0
        } else {
            light.clamp(0.0, 1.0)
        };
        let last = ramp.colors.len() - 1;
        let s = (1.0 - light) * last as f32;
        let base = s.floor();
        let threshold = 0.5 + (self.bayer(x, y) - 0.5) * self.dither_strength;
        let step = base as usize + usize::from(s - base > threshold);
        ramp.colors[step.min(last)]
    }

    /// The full per-pixel algorithm: lit ramp color, then banded dithered fog.
    /// `fog` is the unbanded factor from [`fog_factor`]; `fog_color` a
    /// palette index.
    pub fn shade(&self, ramp: RampId, light: f32, fog: f32, fog_color: u8, x: u32, y: u32) -> u8 {
        let bands = self.fog_bands as f32;
        // floor(x + 0.5), not round(): WGSL rounds half to even, Rust half
        // away from zero, and the GPU must match exactly.
        let density = (fog.clamp(0.0, 1.0) * bands + 0.5).floor() / bands;
        if self.bayer(x, y) < density {
            fog_color
        } else {
            self.lit_color(ramp, light, x, y)
        }
    }
}

/// Step 1: light level at a surface with unit `normal` (world space).
/// `ambient + intensity * max(0, dot(normal, -direction))`, clamped to `[0, 1]`.
pub fn light_level(normal: Vec3, lighting: &Lighting) -> f32 {
    let direct = lighting.directional.map_or(0.0, |d| {
        d.intensity * normal.dot(-d.direction.normalize_or_zero()).max(0.0)
    });
    (lighting.ambient + direct).clamp(0.0, 1.0)
}

/// Step 3 input: unbanded fog factor for a point `distance` from the camera.
/// Linear from 0 at `fog.start` to 1 at `fog.end`.
pub fn fog_factor(distance: f32, fog: &Fog) -> f32 {
    if fog.end <= fog.start {
        return if distance >= fog.end { 1.0 } else { 0.0 };
    }
    ((distance - fog.start) / (fog.end - fog.start)).clamp(0.0, 1.0)
}

/// Row-major Bayer thresholds `(B + 0.5) / m^2` for an `m` x `m` matrix,
/// built by the standard recursion `B(2n) = [[4B, 4B+2], [4B+3, 4B+1]]`.
fn bayer_thresholds(m: u32) -> Vec<f32> {
    let mut matrix = vec![0u32];
    let mut size = 1;
    while size < m {
        let mut next = vec![0u32; (size * 2 * size * 2) as usize];
        for y in 0..size {
            for x in 0..size {
                let b = 4 * matrix[(y * size + x) as usize];
                let at = |dx: u32, dy: u32| ((y + dy * size) * size * 2 + x + dx * size) as usize;
                next[at(0, 0)] = b;
                next[at(1, 0)] = b + 2;
                next[at(0, 1)] = b + 3;
                next[at(1, 1)] = b + 1;
            }
        }
        matrix = next;
        size *= 2;
    }
    let cells = (m * m) as f32;
    matrix
        .into_iter()
        .map(|b| (b as f32 + 0.5) / cells)
        .collect()
}

fn parse_hex(hex: &str) -> Result<[u8; 3], LookError> {
    let bad = || LookError::BadColor(hex.to_owned());
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    if digits.len() != 6 || !digits.is_ascii() {
        return Err(bad());
    }
    let channel = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).map_err(|_| bad());
    Ok([channel(0)?, channel(2)?, channel(4)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::DirectionalLight;

    fn test_config() -> LookConfig {
        LookConfig {
            palette: ["000000", "404040", "808080", "c0c0c0", "ffffff", "ff8000"]
                .map(String::from)
                .to_vec(),
            ramps: vec![
                RampConfig {
                    name: "grey".into(),
                    colors: ["ffffff", "c0c0c0", "808080", "404040", "000000"]
                        .map(String::from)
                        .to_vec(),
                    emissive: false,
                },
                RampConfig {
                    name: "glow".into(),
                    colors: ["ff8000", "000000"].map(String::from).to_vec(),
                    emissive: true,
                },
            ],
            dither: DitherConfig {
                matrix_size: 4,
                strength: 1.0,
            },
            fog_bands: 4,
        }
    }

    fn look() -> Look {
        Look::new(&test_config()).unwrap()
    }

    #[test]
    fn bayer_4x4_golden() {
        // The standard 4x4 Bayer matrix.
        let expected = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
        let got: Vec<u32> = bayer_thresholds(4)
            .iter()
            .map(|t| (t * 16.0 - 0.5) as u32)
            .collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn bayer_thresholds_cover_zero_to_one_evenly() {
        for m in [2, 4, 8] {
            let mut t = bayer_thresholds(m);
            t.sort_by(f32::total_cmp);
            for (i, v) in t.iter().enumerate() {
                assert!((v - (i as f32 + 0.5) / (m * m) as f32).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn full_light_and_darkness_hit_ramp_ends() {
        let look = look();
        let grey = look.ramp_id("grey").unwrap();
        for (x, y) in [(0, 0), (1, 2), (3, 3)] {
            assert_eq!(look.lit_color(grey, 1.0, x, y), 4, "white palette index");
            assert_eq!(look.lit_color(grey, 0.0, x, y), 0, "black palette index");
        }
    }

    #[test]
    fn emissive_ramp_ignores_darkness() {
        let look = look();
        let glow = look.ramp_id("glow").unwrap();
        assert_eq!(look.lit_color(glow, 0.0, 2, 1), 5);
    }

    #[test]
    fn half_step_dithers_into_two_neighbours_evenly() {
        // Light exactly between two steps: half the pixels of a 4x4 tile pick
        // each neighbour.
        let look = look();
        let grey = look.ramp_id("grey").unwrap();
        let light = 1.0 - 0.5 / 4.0; // s = 0.5 between step 0 and step 1
        let mut counts = HashMap::new();
        for y in 0..4 {
            for x in 0..4 {
                *counts.entry(look.lit_color(grey, light, x, y)).or_insert(0) += 1;
            }
        }
        assert_eq!(counts.get(&4), Some(&8));
        assert_eq!(counts.get(&3), Some(&8));
    }

    #[test]
    fn zero_strength_gives_hard_bands() {
        let mut config = test_config();
        config.dither.strength = 0.0;
        let look = Look::new(&config).unwrap();
        let grey = look.ramp_id("grey").unwrap();
        let light = 1.0 - 0.4 / 4.0; // s = 0.4, rounds down everywhere
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(look.lit_color(grey, light, x, y), 4);
            }
        }
    }

    #[test]
    fn fog_bands_are_fixed_densities() {
        let look = look();
        let grey = look.ramp_id("grey").unwrap();
        let fogged = |f: f32| {
            (0..16)
                .filter(|i| look.shade(grey, 1.0, f, 2, i % 4, i / 4) == 2)
                .count()
        };
        assert_eq!(fogged(0.0), 0);
        assert_eq!(fogged(0.25), 4);
        assert_eq!(fogged(0.3), 4, "0.3 bands to the same density as 0.25");
        assert_eq!(fogged(0.5), 8);
        assert_eq!(fogged(1.0), 16);
    }

    #[test]
    fn light_level_combines_ambient_and_direct() {
        let lighting = Lighting {
            ambient: 0.2,
            directional: Some(DirectionalLight {
                direction: Vec3::NEG_Y,
                intensity: 0.6,
            }),
        };
        assert!((light_level(Vec3::Y, &lighting) - 0.8).abs() < 1e-6);
        assert!((light_level(Vec3::NEG_Y, &lighting) - 0.2).abs() < 1e-6);
        assert!((light_level(Vec3::X, &lighting) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn fog_factor_is_linear_between_start_and_end() {
        let fog = Fog {
            start: 10.0,
            end: 30.0,
            color: 0,
        };
        assert_eq!(fog_factor(5.0, &fog), 0.0);
        assert_eq!(fog_factor(20.0, &fog), 0.5);
        assert_eq!(fog_factor(99.0, &fog), 1.0);
    }

    #[test]
    fn validation_catches_artist_mistakes() {
        let check = |edit: fn(&mut LookConfig)| {
            let mut c = test_config();
            edit(&mut c);
            Look::new(&c).unwrap_err()
        };
        assert_eq!(check(|c| c.palette.clear()), LookError::EmptyPalette);
        assert_eq!(
            check(|c| c.palette[0] = "zz0000".into()),
            LookError::BadColor("zz0000".into())
        );
        assert_eq!(
            check(|c| c.palette[1] = "000000".into()),
            LookError::DuplicateColor("000000".into())
        );
        assert!(matches!(
            check(|c| c.ramps[0].colors.push("123456".into())),
            LookError::ColorNotInPalette { .. }
        ));
        assert_eq!(
            check(|c| c.ramps[1].name = "grey".into()),
            LookError::DuplicateRamp("grey".into())
        );
        assert_eq!(
            check(|c| c.ramps[0].colors.clear()),
            LookError::EmptyRamp("grey".into())
        );
        assert_eq!(
            check(|c| c.dither.matrix_size = 3),
            LookError::BadDitherSize(3)
        );
        assert_eq!(
            check(|c| c.dither.strength = 1.5),
            LookError::BadDitherStrength(1.5)
        );
        assert_eq!(check(|c| c.fog_bands = 0), LookError::NoFogBands);
    }

    #[test]
    fn fallback_look_is_valid() {
        let look = Look::new(&LookConfig::fallback()).unwrap();
        assert!(look.ramp_id("grey").is_some());
    }

    #[test]
    fn shipped_look_file_is_valid() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/look.ron");
        let config: LookConfig = engine_core::config::load_ron(&path).unwrap();
        let look = Look::new(&config).unwrap();
        assert_eq!(look.palette().len(), 32);
        for name in ["sea", "wood", "canvas", "iron", "bone", "lantern", "fire"] {
            assert!(look.ramp_id(name).is_some(), "missing ramp {name}");
        }
        assert!(look.ramps()[look.ramp_id("fire").unwrap() as usize].emissive);
    }
}
