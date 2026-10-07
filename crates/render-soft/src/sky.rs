//! The sky gradient and stars on the CPU: the same rules as the GPU's
//! `sky.wgsl` (render-api `sky` module).

use engine_core::math::{Mat4, Quat, Vec3};
use engine_render_api::sky::{StarPoint, generate_stars};
use engine_render_api::{Look, Sky, Stars};

use crate::shade::{clamp_ramp, fog_density};

/// Twinkle clock wraps after this many cycles to stay precise in `f32` (as
/// on the GPU).
const TWINKLE_WRAP: f64 = 1000.0;

/// What a band needs to draw the sky for one frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SkyFrame {
    /// World up in view space: a view ray's world height is `dot(up, ray)`.
    pub up: Vec3,
    pub ramp: u8,
    pub gradient_radians: f32,
    pub haze: f32,
}

impl SkyFrame {
    pub fn new(sky: &Sky, camera_rotation: Quat) -> Self {
        Self {
            up: camera_rotation.inverse() * Vec3::Y,
            ramp: sky.ramp,
            gradient_radians: sky.gradient_degrees.to_radians(),
            haze: sky.haze,
        }
    }

    /// The sky's palette index at pixel `(x, y)`, whose view ray is `ray`.
    pub fn color(&self, look: &Look, fog_color: u8, ray: Vec3, x: u32, y: u32) -> u8 {
        let sin_elevation = self.up.dot(ray) / ray.length();
        let elevation = sin_elevation.clamp(-1.0, 1.0).asin();
        let light = 1.0 - (elevation / self.gradient_radians.max(0.0001)).clamp(0.0, 1.0);
        crate::shade::shade(look, self.ramp, light, self.haze, fog_color, x, y)
    }
}

/// One star on screen this frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StarPixel {
    pub x: u32,
    pub y: u32,
    pub color: u8,
}

/// The generated star field, rebuilt only when its settings change.
#[derive(Default)]
pub(crate) struct StarField {
    key: Option<(u32, u32, u32)>,
    points: Vec<StarPoint>,
}

impl StarField {
    /// Projects the visible stars into `out` (cleared first). Hazy pixels
    /// are left out with the same banded dither as fog.
    pub fn project(
        &mut self,
        look: &Look,
        stars: &Stars,
        haze: f32,
        view_proj: Mat4,
        size: (u32, u32),
        out: &mut Vec<StarPixel>,
    ) {
        out.clear();
        let key = (
            stars.count,
            stars.seed,
            stars.min_elevation_degrees.to_bits(),
        );
        if self.key != Some(key) {
            self.points = generate_stars(stars.count, stars.seed, stars.min_elevation_degrees);
            self.key = Some(key);
        }
        let Some(ramp) = clamp_ramp(look, stars.ramp) else {
            return;
        };
        let colors = &look.ramps()[ramp as usize].colors;
        let last = colors.len() as u32 - 1;
        let clock = (stars.time * f64::from(stars.twinkle_hz)).rem_euclid(TWINKLE_WRAP) as f32;
        let density = fog_density(look, haze);
        for s in &self.points {
            if s.rank >= stars.visibility {
                continue;
            }
            // A direction (w = 0) projects to infinity.
            let c = view_proj * s.direction.extend(0.0);
            if c.w <= 0.0 || c.x.abs() > c.w || c.y.abs() > c.w {
                continue;
            }
            let sx = (c.x / c.w * 0.5 + 0.5) * size.0 as f32;
            let sy = (0.5 - c.y / c.w * 0.5) * size.1 as f32;
            let (x, y) = (sx.floor() as u32, sy.floor() as u32);
            if x >= size.0 || y >= size.1 || look.bayer(x, y) < density {
                continue;
            }
            let base = (s.brightness * last as f32).floor() as u32;
            // Triangle wave 0..1..0; the dimmer half is one step darker.
            let t = clock * s.rate + s.phase;
            let tw = ((t - t.floor()) * 2.0 - 1.0).abs();
            let step = (base + u32::from(tw > 0.5)).min(last);
            out.push(StarPixel {
                x,
                y,
                color: colors[step as usize],
            });
        }
    }
}
