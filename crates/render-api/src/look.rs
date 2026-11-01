//! The retro look, as data and a specified per-pixel algorithm (D-034,
//! D-100).
//!
//! # Colors
//! The palette is a **color cube**: a few levels per channel
//! ([`LevelsConfig`], closer together in the darks), every combination one
//! palette entry, plus any hand-picked `extra_colors`, at most 256 in all.
//! Colors snap to the nearest palette entry. Frames stay one palette index per
//! pixel.
//!
//! **Materials** have a base color (or, like the sky and the stars, a
//! hand-made list of colors). Light has a color too, from a small set of
//! **tints** (tint 0 is always white). For every material and tint the look
//! builds a **ramp**: `light_steps` colors from fully lit (base times tint)
//! down to black, each snapped to the nearest cube color. A hand-made list
//! is the same ramp for every tint; an emissive material ignores the tint.
//!
//! # The algorithm
//! For each pixel at low-res screen position `(x, y)`:
//! 1. **Light level** `l` in `[0, 1]` from [`light_level`] (ambient plus
//!    one directional light, plus a draw's own light) and a **tint**: the
//!    draw's when its own light is the stronger, the scene's otherwise.
//!    Emissive materials use `l = 1`.
//! 2. **Ramp step.** The ramp for the material and tint has `n` colors;
//!    `s = (1 - l) * (n - 1)`. Take `floor(s)`, and step one further when
//!    `fract(s) > t`, where `t` is the dither threshold below. The step's
//!    color is the lit color.
//! 3. **Fog.** `f` in `[0, 1]` from [`fog_factor`]. It is banded into
//!    `fog_bands` levels: `k = floor(f * fog_bands + 0.5)`. The pixel shows the fog
//!    color when `bayer(x, y) < k / fog_bands`, else the lit color. Each band
//!    is therefore a fixed ordered-dither density, never a smooth blend.
//!
//! The dither threshold is `t = 0.5 + (bayer(x, y) - 0.5) * strength`, where
//! `bayer(x, y) = (B[y mod m][x mod m] + 0.5) / m^2` for the standard Bayer
//! matrix `B` of size `m`. At `strength = 0`, steps round to hard bands.
//!
//! Every output is a palette index, so no pixel can fall outside the cube.
//! Ramps are stored as rows `material * tint_count + tint` (what the GPU
//! uploads).

use std::collections::HashMap;

use engine_core::math::Vec3;
use serde::{Deserialize, Serialize};

use crate::snapshot::{ChannelLight, Fog, Lighting};

/// Index of a material in the look definition (what mesh vertices store).
pub type RampId = u8;

/// Index of a light tint (0 is always white).
pub type TintId = u8;

/// The most colors a ramp may have (GPU renderers store ramps in a fixed-width
/// table).
pub const MAX_RAMP_LEN: usize = 30;

/// The most levels one channel of the color cube may have.
pub const MAX_LEVELS: usize = 8;

/// The most ramp rows (materials times tints): the GPU's ramp table height.
pub const MAX_RAMP_ROWS: usize = 2048;

/// The look as written in `config/look.ron`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LookConfig {
    pub levels: LevelsConfig,
    /// Colors added to the cube, as `"rrggbb"` (hand-picked shades the cube
    /// lacks). The cube and these together are at most 256.
    #[serde(default)]
    pub extra_colors: Vec<String>,
    /// Colors in each generated ramp, from fully lit to black.
    pub light_steps: u32,
    /// Light colors beyond white (tint 0), as `"rrggbb"` multipliers.
    #[serde(default)]
    pub tints: Vec<TintConfig>,
    pub materials: Vec<MaterialConfig>,
    pub dither: DitherConfig,
    pub fog_bands: u32,
}

/// The color cube: the values (0 to 255) each channel may take, ascending.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelsConfig {
    pub red: Vec<u8>,
    pub green: Vec<u8>,
    pub blue: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TintConfig {
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialConfig {
    pub name: String,
    /// The base color, fully lit by white light. Either this or `colors`
    /// (empty for none).
    #[serde(default)]
    pub color: String,
    /// A hand-made ramp, brightest first (the sky, the stars): the same for
    /// every tint.
    #[serde(default)]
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
    #[error("the {0} levels must be 1 to {MAX_LEVELS} values, ascending")]
    BadLevels(&'static str),
    #[error("the color cube has {0} colors; the limit is 256")]
    TooManyColors(usize),
    #[error("{0:?} is not a valid \"rrggbb\" color")]
    BadColor(String),
    #[error("material {0:?} needs a color or a list of colors (not both)")]
    MaterialNeedsColor(String),
    #[error("material {ramp:?} has {len} colors; the limit is {MAX_RAMP_LEN}")]
    RampTooLong { ramp: String, len: usize },
    #[error("two materials are named {0:?}")]
    DuplicateMaterial(String),
    #[error("two tints are named {0:?}")]
    DuplicateTint(String),
    #[error("{0} materials; the limit is 256")]
    TooManyMaterials(usize),
    #[error("{materials} materials times {tints} tints is over {MAX_RAMP_ROWS} ramps")]
    TooManyRamps { materials: usize, tints: usize },
    #[error("light_steps must be 2 to {MAX_RAMP_LEN} (got {0})")]
    BadLightSteps(u32),
    #[error("dither matrix size must be 2, 4, or 8 (got {0})")]
    BadDitherSize(u32),
    #[error("dither strength must be in 0..=1 (got {0})")]
    BadDitherStrength(f32),
    #[error("fog_bands must be at least 1")]
    NoFogBands,
}

/// One generated ramp: palette indices, brightest first.
#[derive(Debug, Clone, PartialEq)]
pub struct Ramp {
    /// The material's name.
    pub name: String,
    pub colors: Vec<u8>,
    pub emissive: bool,
}

/// The validated look, ready to render with.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    levels: [Vec<u8>; 3],
    palette: Vec<[u8; 3]>,
    /// Rows `material * tint_count + tint`.
    ramps: Vec<Ramp>,
    materials: usize,
    tints: usize,
    material_ids: HashMap<String, RampId>,
    tint_ids: HashMap<String, TintId>,
    bayer: Vec<f32>,
    matrix_size: u32,
    dither_strength: f32,
    fog_bands: u32,
}

impl LookConfig {
    /// A minimal grey look, used when `look.ron` is missing so the game still
    /// runs (handoff section 15). One material, "grey".
    pub fn fallback() -> Self {
        let levels = vec![0, 50, 100, 150, 200, 255];
        Self {
            levels: LevelsConfig {
                red: levels.clone(),
                green: levels.clone(),
                blue: levels,
            },
            extra_colors: Vec::new(),
            light_steps: 6,
            tints: Vec::new(),
            materials: vec![MaterialConfig {
                name: "grey".into(),
                color: "c8c8c8".into(),
                colors: Vec::new(),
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
        let check_levels = |name: &'static str, l: &[u8]| {
            let ascending = l.windows(2).all(|w| w[0] < w[1]);
            if l.is_empty() || l.len() > MAX_LEVELS || !ascending {
                Err(LookError::BadLevels(name))
            } else {
                Ok(l.to_vec())
            }
        };
        let levels = [
            check_levels("red", &config.levels.red)?,
            check_levels("green", &config.levels.green)?,
            check_levels("blue", &config.levels.blue)?,
        ];
        let count = levels.iter().map(Vec::len).product::<usize>() + config.extra_colors.len();
        if count > 256 {
            return Err(LookError::TooManyColors(count));
        }
        let mut palette = Vec::with_capacity(count);
        for &r in &levels[0] {
            for &g in &levels[1] {
                for &b in &levels[2] {
                    palette.push([r, g, b]);
                }
            }
        }
        for hex in &config.extra_colors {
            palette.push(parse_hex(hex)?);
        }

        if !(2..=MAX_RAMP_LEN as u32).contains(&config.light_steps) {
            return Err(LookError::BadLightSteps(config.light_steps));
        }
        let mut tint_colors = vec![[255u8; 3]];
        let mut tint_ids = HashMap::from([("white".to_owned(), 0)]);
        for t in &config.tints {
            let id = tint_colors.len() as TintId;
            if tint_ids.insert(t.name.clone(), id).is_some() {
                return Err(LookError::DuplicateTint(t.name.clone()));
            }
            tint_colors.push(parse_hex(&t.color)?);
        }
        if config.materials.len() > 256 {
            return Err(LookError::TooManyMaterials(config.materials.len()));
        }
        if config.materials.len() * tint_colors.len() > MAX_RAMP_ROWS {
            return Err(LookError::TooManyRamps {
                materials: config.materials.len(),
                tints: tint_colors.len(),
            });
        }

        let mut look = Self {
            levels,
            palette,
            ramps: Vec::new(),
            materials: config.materials.len(),
            tints: tint_colors.len(),
            material_ids: HashMap::new(),
            tint_ids,
            bayer: Vec::new(),
            matrix_size: 0,
            dither_strength: 0.0,
            fog_bands: 0,
        };
        for (i, m) in config.materials.iter().enumerate() {
            if look
                .material_ids
                .insert(m.name.clone(), i as RampId)
                .is_some()
            {
                return Err(LookError::DuplicateMaterial(m.name.clone()));
            }
            let ramp = |colors: Vec<u8>| Ramp {
                name: m.name.clone(),
                colors,
                emissive: m.emissive,
            };
            match (m.color.is_empty(), m.colors.is_empty()) {
                (true, false) => {
                    if m.colors.len() > MAX_RAMP_LEN {
                        return Err(LookError::RampTooLong {
                            ramp: m.name.clone(),
                            len: m.colors.len(),
                        });
                    }
                    let colors = m
                        .colors
                        .iter()
                        .map(|hex| Ok(look.nearest(parse_hex(hex)?)))
                        .collect::<Result<Vec<u8>, LookError>>()?;
                    for _ in 0..look.tints {
                        look.ramps.push(ramp(colors.clone()));
                    }
                }
                (false, true) => {
                    let base = parse_hex(&m.color)?;
                    for tint in &tint_colors {
                        // Glowing things ignore the light's color.
                        let tint = if m.emissive { &[255u8; 3] } else { tint };
                        let colors = look.generated_ramp(base, *tint, config.light_steps);
                        look.ramps.push(ramp(colors));
                    }
                }
                _ => return Err(LookError::MaterialNeedsColor(m.name.clone())),
            }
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
        look.bayer = bayer_thresholds(matrix_size);
        look.matrix_size = matrix_size;
        look.dither_strength = strength;
        look.fog_bands = config.fog_bands;
        Ok(look)
    }

    /// `steps` colors from `base` lit by `tint` down to black, each snapped
    /// to the cube.
    fn generated_ramp(&self, base: [u8; 3], tint: [u8; 3], steps: u32) -> Vec<u8> {
        (0..steps)
            .map(|j| {
                let f = 1.0 - j as f32 / (steps - 1) as f32;
                let c = |k: usize| f32::from(base[k]) * f32::from(tint[k]) / 255.0 * f;
                self.nearest_f([c(0), c(1), c(2)])
            })
            .collect()
    }

    /// The palette index of the color nearest `rgb` (cube or extra, from
    /// any palette color, hue weighed above brightness).
    pub fn nearest(&self, rgb: [u8; 3]) -> u8 {
        self.nearest_f(rgb.map(f32::from))
    }

    fn nearest_f(&self, rgb: [f32; 3]) -> u8 {
        // In luma and two color differences (YCoCg), with hue counting double
        // so a shade keeps its hue as it darkens rather than drifting toward a
        // closer color of another hue.
        let ycocg = |[r, g, b]: [f32; 3]| [(r + 2.0 * g + b) / 4.0, r - b, g - (r + b) / 2.0];
        let target = ycocg(rgb);
        let distance = |c: &[u8; 3]| {
            let p = ycocg(c.map(f32::from));
            let d = |k: usize| p[k] - target[k];
            d(0) * d(0) + 2.0 * (d(1) * d(1) + d(2) * d(2))
        };
        let mut best = 0;
        for (i, c) in self.palette.iter().enumerate() {
            if distance(c) < distance(&self.palette[best]) {
                best = i;
            }
        }
        best as u8
    }

    /// The cube's colors, by palette index.
    pub fn palette(&self) -> &[[u8; 3]] {
        &self.palette
    }

    /// Every ramp, row `material * tint_count + tint` (for uploading).
    pub fn ramps(&self) -> &[Ramp] {
        &self.ramps
    }

    /// The ramp for `material` lit with `tint`, clamped to the last row like
    /// the GPU's table lookup. Panics if the look has no materials.
    pub fn ramp(&self, material: RampId, tint: TintId) -> &Ramp {
        let row = self.row(material, tint);
        &self.ramps[row]
    }

    fn row(&self, material: RampId, tint: TintId) -> usize {
        let row = usize::from(material) * self.tints + usize::from(tint);
        row.min(self.ramps.len().saturating_sub(1))
    }

    /// Looks up a material by name, e.g. `look.ramp_id("wood")`.
    pub fn ramp_id(&self, name: &str) -> Option<RampId> {
        self.material_ids.get(name).copied()
    }

    /// Looks up a light tint by name ("white" is always 0).
    pub fn tint_id(&self, name: &str) -> Option<TintId> {
        self.tint_ids.get(name).copied()
    }

    pub fn material_count(&self) -> usize {
        self.materials
    }

    pub fn tint_count(&self) -> usize {
        self.tints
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

    /// Step 2 of the algorithm: the palette index for `material` lit with
    /// `tint` at light level `light`, dithered at pixel `(x, y)`.
    pub fn lit_color(&self, material: RampId, tint: TintId, light: f32, x: u32, y: u32) -> u8 {
        let ramp = self.ramp(material, tint);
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
    #[allow(clippy::too_many_arguments)]
    pub fn shade(
        &self,
        material: RampId,
        tint: TintId,
        light: f32,
        fog: f32,
        fog_color: u8,
        x: u32,
        y: u32,
    ) -> u8 {
        let bands = self.fog_bands as f32;
        // floor(x + 0.5), not round(): WGSL rounds half to even, Rust half
        // away from zero, and the GPU must match exactly.
        let density = (fog.clamp(0.0, 1.0) * bands + 0.5).floor() / bands;
        if self.bayer(x, y) < density {
            fog_color
        } else {
            self.lit_color(material, tint, light, x, y)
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

/// Step 1 for a draw with its own `light` and `tint` (`DrawItem`): the
/// level is the scene's plus the draw's, and the tint is the draw's when its
/// own light is the stronger, the scene's otherwise.
pub fn draw_light(scene_light: f32, scene_tint: TintId, light: f32, tint: TintId) -> (f32, TintId) {
    let tint = if light > scene_light {
        tint
    } else {
        scene_tint
    };
    (scene_light + light, tint)
}

/// Step 1 on a baked mesh (D-109), instead of [`light_level`], per pixel:
/// `levels` are the baked levels (0 to 1, a corner's level is its stored
/// byte over 255) interpolated across the triangle with perspective
/// correction. The level is the sum over channels of the channel's `scale`
/// times its level, clamped to `[0, 1]` like `light_level`; the tint is the
/// tint of the channel giving the most light there (the lowest channel on a
/// tie; channel 0's when none gives any). Then on through [`draw_light`].
/// Mixing per pixel (not per corner) means nothing depends on which corner
/// comes first, which graphics APIs disagree about.
pub fn baked_light(
    levels: &[f32; engine_assets::LIGHT_CHANNELS],
    channels: &[ChannelLight],
) -> (f32, TintId) {
    let mut sum = 0.0;
    let (mut most, mut tint) = (0.0, channels.first().map_or(0, |c| c.tint));
    for (level, channel) in levels.iter().zip(channels) {
        let light = channel.scale * level;
        sum += light;
        if light > most {
            most = light;
            tint = channel.tint;
        }
    }
    (sum.clamp(0.0, 1.0), tint)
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

/// Parses `"rrggbb"` (or `"#rrggbb"`).
pub fn parse_hex(hex: &str) -> Result<[u8; 3], LookError> {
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
        let levels = vec![0, 64, 128, 192, 255];
        LookConfig {
            levels: LevelsConfig {
                red: levels.clone(),
                green: levels.clone(),
                blue: levels,
            },
            extra_colors: Vec::new(),
            light_steps: 5,
            tints: vec![TintConfig {
                name: "blue".into(),
                color: "8080ff".into(),
            }],
            materials: vec![
                MaterialConfig {
                    name: "grey".into(),
                    color: "ffffff".into(),
                    colors: Vec::new(),
                    emissive: false,
                },
                MaterialConfig {
                    name: "glow".into(),
                    color: "ff8000".into(),
                    colors: Vec::new(),
                    emissive: true,
                },
                MaterialConfig {
                    name: "sky".into(),
                    color: String::new(),
                    colors: vec!["404040".into(), "000000".into()],
                    emissive: false,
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
    fn the_palette_is_the_cube_and_colors_snap_to_it() {
        let look = look();
        assert_eq!(look.palette().len(), 125);
        assert_eq!(look.palette()[0], [0, 0, 0]);
        assert_eq!(look.palette()[124], [255, 255, 255]);
        let i = look.nearest([70, 120, 250]);
        assert_eq!(look.palette()[i as usize], [64, 128, 255]);
    }

    #[test]
    fn generated_ramps_run_from_lit_to_black_in_the_lights_color() {
        let look = look();
        let grey = look.ramp_id("grey").unwrap();
        let white = look.ramp(grey, 0);
        assert_eq!(white.colors.len(), 5);
        let rgb = |i: u8| look.palette()[i as usize];
        assert_eq!(rgb(white.colors[0]), [255, 255, 255]);
        assert_eq!(rgb(white.colors[2]), [128, 128, 128]);
        assert_eq!(rgb(*white.colors.last().unwrap()), [0, 0, 0]);
        // Under blue light, white is blue.
        let blue = look.tint_id("blue").unwrap();
        assert_eq!(rgb(look.ramp(grey, blue).colors[0]), [128, 128, 255]);
        // A hand-made ramp is the same whatever the light.
        let sky = look.ramp_id("sky").unwrap();
        assert_eq!(look.ramp(sky, 0), look.ramp(sky, blue));
        assert_eq!(rgb(look.ramp(sky, 0).colors[0]), [64, 64, 64]);
    }

    #[test]
    fn full_light_and_darkness_hit_ramp_ends() {
        let look = look();
        let grey = look.ramp_id("grey").unwrap();
        let ramp = look.ramp(grey, 0).colors.clone();
        for (x, y) in [(0, 0), (1, 2), (3, 3)] {
            assert_eq!(look.lit_color(grey, 0, 1.0, x, y), ramp[0]);
            assert_eq!(look.lit_color(grey, 0, 0.0, x, y), ramp[4]);
        }
    }

    #[test]
    fn emissive_materials_ignore_darkness_and_the_lights_color() {
        let look = look();
        let glow = look.ramp_id("glow").unwrap();
        let blue = look.tint_id("blue").unwrap();
        let c = look.lit_color(glow, blue, 0.0, 2, 1);
        assert_eq!(look.palette()[c as usize], [255, 128, 0]);
    }

    #[test]
    fn half_step_dithers_into_two_neighbours_evenly() {
        // Light exactly between two steps: half the pixels of a 4x4 tile pick
        // each neighbour.
        let look = look();
        let grey = look.ramp_id("grey").unwrap();
        let ramp = look.ramp(grey, 0).colors.clone();
        let light = 1.0 - 0.5 / 4.0; // s = 0.5 between step 0 and step 1
        let mut counts = HashMap::new();
        for y in 0..4 {
            for x in 0..4 {
                *counts
                    .entry(look.lit_color(grey, 0, light, x, y))
                    .or_insert(0) += 1;
            }
        }
        assert_eq!(counts.get(&ramp[0]), Some(&8));
        assert_eq!(counts.get(&ramp[1]), Some(&8));
    }

    #[test]
    fn zero_strength_gives_hard_bands() {
        let mut config = test_config();
        config.dither.strength = 0.0;
        let look = Look::new(&config).unwrap();
        let grey = look.ramp_id("grey").unwrap();
        let top = look.ramp(grey, 0).colors[0];
        let light = 1.0 - 0.4 / 4.0; // s = 0.4, rounds down everywhere
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(look.lit_color(grey, 0, light, x, y), top);
            }
        }
    }

    #[test]
    fn fog_bands_are_fixed_densities() {
        let look = look();
        let grey = look.ramp_id("grey").unwrap();
        let fog = 7;
        let fogged = |f: f32| {
            (0..16)
                .filter(|i| look.shade(grey, 0, 1.0, f, fog, i % 4, i / 4) == fog)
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
            tint: 0,
            channels: Default::default(),
        };
        assert!((light_level(Vec3::Y, &lighting) - 0.8).abs() < 1e-6);
        assert!((light_level(Vec3::NEG_Y, &lighting) - 0.2).abs() < 1e-6);
        assert!((light_level(Vec3::X, &lighting) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn a_draws_own_light_wins_the_tint_when_stronger() {
        assert_eq!(draw_light(0.2, 1, 0.5, 2), (0.7, 2));
        assert_eq!(draw_light(0.6, 1, 0.5, 2), (1.1, 1));
        assert_eq!(draw_light(0.2, 1, 0.0, 2), (0.2, 1));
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
        assert_eq!(check(|c| c.levels.red.clear()), LookError::BadLevels("red"));
        assert_eq!(
            check(|c| c.levels.green = vec![0, 128, 64]),
            LookError::BadLevels("green")
        );
        assert_eq!(
            check(|c| {
                c.levels.red = vec![0, 1, 2, 3, 4, 5, 6, 7];
                c.levels.green = vec![0, 1, 2, 3, 4, 5, 6, 7];
            }),
            LookError::TooManyColors(320)
        );
        assert_eq!(
            check(|c| c.materials[0].color = "zz0000".into()),
            LookError::BadColor("zz0000".into())
        );
        assert_eq!(
            check(|c| c.materials[0].colors = vec!["000000".into()]),
            LookError::MaterialNeedsColor("grey".into())
        );
        assert_eq!(
            check(|c| c.materials[0].color.clear()),
            LookError::MaterialNeedsColor("grey".into())
        );
        assert_eq!(
            check(|c| c.materials[1].name = "grey".into()),
            LookError::DuplicateMaterial("grey".into())
        );
        assert_eq!(
            check(|c| c.tints[0].name = "white".into()),
            LookError::DuplicateTint("white".into())
        );
        assert_eq!(check(|c| c.light_steps = 1), LookError::BadLightSteps(1));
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
        assert!(look.palette().len() <= 256);
        for name in ["sea", "wood", "canvas", "iron", "bone", "lantern", "fire"] {
            assert!(look.ramp_id(name).is_some(), "missing material {name}");
        }
        for name in ["starlight", "lamplight", "fire"] {
            assert!(look.tint_id(name).is_some(), "missing tint {name}");
        }
        assert!(look.ramp(look.ramp_id("fire").unwrap(), 0).emissive);
    }

    /// Baked light (D-109): channels add up by their scales, and the one
    /// giving the most light picks the tint.
    #[test]
    fn baked_light_mixes_channels_by_scale() {
        let mut channels = [ChannelLight::default(); engine_assets::LIGHT_CHANNELS];
        channels[0] = ChannelLight {
            scale: 0.1,
            tint: 1,
        }; // the sky
        channels[1] = ChannelLight {
            scale: 1.0,
            tint: 2,
        }; // a lamp, on
        channels[2] = ChannelLight {
            scale: 0.0,
            tint: 2,
        }; // a lamp, off
        let open_deck = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let (light, tint) = baked_light(&open_deck, &channels);
        assert!((light - 0.1).abs() < 1e-6 && tint == 1);
        let by_lamp = [1.0, 0.4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let (light, tint) = baked_light(&by_lamp, &channels);
        assert!((light - 0.5).abs() < 1e-3, "{light}");
        assert_eq!(tint, 2, "the lamp gives more");
        let lamp_off = [0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(
            baked_light(&lamp_off, &channels),
            (0.0, 1),
            "dark: the sky's tint"
        );
        let bright = [1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(baked_light(&bright, &channels).0, 1.0, "clamped");
    }
}
