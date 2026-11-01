//! A glow around a fire in the sky (D-102, centered on it in D-103): Jerry's,
//! lighting up the sky and the fog around him, out over the horizon.
//!
//! It is not light on surfaces. It changes two things:
//! - **The sky:** where the glow is, a pixel shows a glow color instead of
//!   the sky's.
//! - **The fog:** where a pixel would show the fog color (meshes and the sea
//!   far off), it shows a glow color instead.
//!
//! The strength at a view direction ([`GlowFrame::factor`]) is highest at the
//! glow's center (its bearing and its elevation) and falls to nothing at
//! `width_degrees` to either side and `height_degrees` above or below it. Both
//! falloffs
//! are measured in the cosine and sine of those angles (worked out once a
//! frame by [`Glow::prepare`]), so a pixel needs no trigonometry. It is banded
//! like fog and drawn as an ordered-dither density, and the glow color is
//! picked from the glow's ramp by the same strength (brighter in the middle).
//! See [`over`]. Every renderer must match it: the software renderer calls
//! these functions, and the retro GPU path mirrors them in `look.wgsl`.

use engine_core::math::Vec3;

use crate::look::{Look, RampId};

/// The glow for one frame (in [`crate::RenderSnapshot::glow`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glow {
    /// Toward the glow's center (the fire), in world space.
    pub toward: Vec3,
    /// 0 (none) to 1 (full).
    pub strength: f32,
    /// The glow reaches this many degrees to either side of its bearing.
    pub width_degrees: f32,
    /// The glow reaches this many degrees above and below its center.
    pub height_degrees: f32,
    /// The glow's colors, brightest first (a hand-made ramp, lit by white).
    pub ramp: RampId,
}

impl Glow {
    /// What every pixel of a frame needs (what the GPU's frame uniform holds).
    pub fn prepare(&self) -> GlowFrame {
        let center = self.toward.normalize_or_zero();
        let toward = Vec3::new(center.x, 0.0, center.z).normalize_or_zero();
        let strength = if toward == Vec3::ZERO {
            0.0
        } else {
            self.strength.clamp(0.0, 1.0)
        };
        GlowFrame {
            toward_x: toward.x,
            toward_z: toward.z,
            sin_elevation: center.y,
            cos_width: self.width_degrees.clamp(0.0, 180.0).to_radians().cos(),
            sin_height: self.height_degrees.clamp(0.0, 90.0).to_radians().sin(),
            strength,
            ramp: self.ramp,
        }
    }
}

/// A [`Glow`] ready to draw: its bearing as a unit (x, z), the sine of its
/// center's elevation, the cosine of its width and the sine of its height,
/// and its strength (0 for none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlowFrame {
    pub toward_x: f32,
    pub toward_z: f32,
    pub sin_elevation: f32,
    pub cos_width: f32,
    pub sin_height: f32,
    pub strength: f32,
    pub ramp: RampId,
}

impl GlowFrame {
    /// The glow's unbanded strength, 0 to 1, along a unit world-space view
    /// direction `dir`. Across: how far the cosine of the angle to its bearing
    /// is from the width's, 1 at the bearing. Up: 1 minus how far the sine
    /// of the elevation is from the center's, over the height's sine. Their
    /// product times the strength.
    pub fn factor(&self, dir: Vec3) -> f32 {
        let flat_len = (dir.x * dir.x + dir.z * dir.z).sqrt();
        if self.strength <= 0.0 || flat_len < 1e-6 {
            return 0.0;
        }
        let cos_angle = (dir.x * self.toward_x + dir.z * self.toward_z) / flat_len;
        let across = ((cos_angle - self.cos_width) / (1.0 - self.cos_width).max(1e-6)).max(0.0);
        let up = (1.0 - (dir.y - self.sin_elevation).abs() / self.sin_height.max(1e-6)).max(0.0);
        self.strength * across.min(1.0) * up
    }
}

/// The palette index at pixel `(x, y)` with the glow drawn over `base`, for
/// the unit world-space view direction `dir`. With no glow there (or a look
/// with no materials), `base`.
pub fn over(look: &Look, glow: &GlowFrame, dir: Vec3, base: u8, x: u32, y: u32) -> u8 {
    let g = glow.factor(dir);
    if g <= 0.0 || look.ramps().is_empty() {
        return base;
    }
    let bands = look.fog_bands() as f32;
    let density = (g * bands + 0.5).floor() / bands;
    if look.bayer(x, y) < density {
        look.lit_color(glow.ramp, 0, g, x, y)
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LookConfig;

    fn glow() -> Glow {
        Glow {
            toward: Vec3::X,
            strength: 1.0,
            width_degrees: 60.0,
            height_degrees: 20.0,
            ramp: 0,
        }
    }

    fn at(azimuth_degrees: f32, elevation_degrees: f32) -> Vec3 {
        let (a, e) = (azimuth_degrees.to_radians(), elevation_degrees.to_radians());
        Vec3::new(a.cos() * e.cos(), e.sin(), a.sin() * e.cos())
    }

    #[test]
    fn strongest_at_its_center_on_the_horizon() {
        let g = glow().prepare();
        assert!((g.factor(at(0.0, 0.0)) - 1.0).abs() < 1e-5);
        // Halfway out to either side: cos 30 is 0.866, cos 60 is 0.5.
        let side = (30f32.to_radians().cos() - 0.5) / 0.5;
        assert!((g.factor(at(30.0, 0.0)) - side).abs() < 1e-4);
        assert!((g.factor(at(-30.0, 0.0)) - side).abs() < 1e-4);
        // Halfway up, and as far down over the sea: about half.
        let up = 1.0 - 10f32.to_radians().sin() / 20f32.to_radians().sin();
        assert!((0.45..0.55).contains(&up));
        assert!((g.factor(at(0.0, 10.0)) - up).abs() < 1e-4);
        assert!((g.factor(at(0.0, -10.0)) - up).abs() < 1e-4);
        assert_eq!(g.factor(at(60.0, 0.0)), 0.0);
        assert_eq!(g.factor(at(180.0, 0.0)), 0.0);
        assert_eq!(g.factor(at(0.0, 25.0)), 0.0);
        assert_eq!(g.factor(Vec3::Y), 0.0, "straight up: no bearing");
    }

    /// Centered on a fire up in the sky (D-103): strongest there, and it
    /// reaches as far above it as below.
    #[test]
    fn centered_on_a_fire_up_in_the_sky() {
        let g = Glow {
            toward: at(0.0, 15.0),
            ..glow()
        }
        .prepare();
        assert!((g.factor(at(0.0, 15.0)) - 1.0).abs() < 1e-5);
        let (above, below) = (g.factor(at(0.0, 25.0)), g.factor(at(0.0, 5.0)));
        assert!(above > 0.4 && below > 0.4, "{above} {below}");
        assert!((above - below).abs() < 0.05, "{above} {below}");
        assert!(g.factor(at(0.0, 0.0)) < below, "fainter at the horizon");
        assert_eq!(g.factor(at(0.0, 40.0)), 0.0);
    }

    #[test]
    fn strength_scales_it_and_none_is_nothing() {
        let mut g = glow().prepare();
        g.strength = 0.5;
        assert!((g.factor(at(0.0, 0.0)) - 0.5).abs() < 1e-5);
        g.strength = 0.0;
        assert_eq!(g.factor(at(0.0, 0.0)), 0.0);
        let straight_up = Glow {
            toward: Vec3::Y,
            ..glow()
        };
        assert_eq!(straight_up.prepare().strength, 0.0, "no bearing, no glow");
    }

    #[test]
    fn over_draws_glow_colors_densest_in_the_middle() {
        let look = Look::new(&LookConfig::fallback()).unwrap();
        let g = glow().prepare();
        let base = 255;
        let count = |dir: Vec3| {
            (0..16)
                .flat_map(|y| (0..16).map(move |x| (x, y)))
                .filter(|&(x, y)| over(&look, &g, dir, base, x, y) != base)
                .count()
        };
        assert_eq!(count(at(0.0, 0.0)), 256, "full in the middle");
        let half = count(at(0.0, 10.0));
        assert!(half > 64 && half < 192, "{half}");
        assert_eq!(count(at(90.0, 0.0)), 0, "none outside it");
    }
}
