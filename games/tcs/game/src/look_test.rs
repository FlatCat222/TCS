//! A temporary scene for judging the retro look in 3D (feel question 1),
//! until the greybox ship replaces it (Phase 1 item 8). Plain meshes and a
//! fixed camera; no ECS, no controller.

use engine_assets::mesh::{cuboid, grid};
use engine_assets::{Assets, Mesh};
use engine_core::Handle;
use engine_core::math::{EulerRot, Mat4, Quat, Vec3};
use engine_render_api::{Camera, DirectionalLight, DrawItem, Fog, Lighting, Look, RenderSnapshot};
use serde::{Deserialize, Serialize};

/// `config/look_test.ron`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LookTestConfig {
    pub camera_position: (f32, f32, f32),
    pub camera_target: (f32, f32, f32),
    pub fov_degrees: f32,
    pub fog_start: f32,
    pub fog_end: f32,
    pub fog_color: String,
    pub sky_color: String,
    pub ambient: f32,
    pub moon_direction: (f32, f32, f32),
    pub moon_intensity: f32,
    pub roll_degrees: f32,
    pub roll_period_secs: f32,
}

impl Default for LookTestConfig {
    fn default() -> Self {
        Self {
            camera_position: (-14.0, 7.0, 22.0),
            camera_target: (0.0, 2.0, -4.0),
            fov_degrees: 70.0,
            fog_start: 40.0,
            fog_end: 260.0,
            fog_color: "141a26".into(),
            sky_color: "0b0c10".into(),
            ambient: 0.25,
            moon_direction: (0.4, -1.0, 0.6),
            moon_intensity: 0.55,
            roll_degrees: 6.0,
            roll_period_secs: 9.0,
        }
    }
}

/// One mesh placed on the ship, in ship space.
struct Part {
    mesh: Handle<Mesh>,
    offset: Vec3,
}

pub struct LookTest {
    config: LookTestConfig,
    meshes: Assets<Mesh>,
    sea: Handle<Mesh>,
    ship: Vec<Part>,
    fog_color: u8,
    sky_color: u8,
}

impl LookTest {
    pub fn new(config: LookTestConfig, look: &Look) -> Self {
        // Fall back to the first ramp when a name is missing (for example
        // with the built-in grey look), rather than failing.
        let ramp = |name: &str| look.ramp_id(name).unwrap_or(0);
        let color = |hex: &str| palette_index(look, hex);

        let mut meshes = Assets::new();
        let sea = meshes.insert(grid(64, 64, 8.0, ramp("sea")).expect("sea grid fits u16 indices"));
        let mut part = |mesh: Mesh, offset: Vec3| Part {
            mesh: meshes.insert(mesh),
            offset,
        };
        let ship = vec![
            part(
                cuboid(Vec3::new(10.0, 6.0, 40.0), ramp("wood")),
                Vec3::new(0.0, 1.0, 0.0),
            ),
            part(
                cuboid(Vec3::new(8.0, 3.0, 9.0), ramp("canvas")),
                Vec3::new(0.0, 5.5, 12.0),
            ),
            part(
                cuboid(Vec3::new(0.8, 18.0, 0.8), ramp("wood")),
                Vec3::new(0.0, 13.0, -4.0),
            ),
            part(
                cuboid(Vec3::new(9.0, 0.5, 0.5), ramp("wood")),
                Vec3::new(0.0, 15.0, -4.0),
            ),
            part(
                cuboid(Vec3::new(0.6, 0.8, 0.6), ramp("lantern")),
                Vec3::new(4.2, 5.2, -16.0),
            ),
            part(
                cuboid(Vec3::new(1.2, 1.2, 1.2), ramp("iron")),
                Vec3::new(-3.0, 4.6, -10.0),
            ),
        ];
        Self {
            fog_color: color(&config.fog_color),
            sky_color: color(&config.sky_color),
            config,
            meshes,
            sea,
            ship,
        }
    }

    pub fn meshes(&self) -> &Assets<Mesh> {
        &self.meshes
    }

    /// Fills the snapshot for time `t` seconds (sim time, interpolated).
    pub fn extract(&self, t: f64, snapshot: &mut RenderSnapshot) {
        let c = &self.config;
        let eye = Vec3::from(c.camera_position);
        let forward = (Vec3::from(c.camera_target) - eye).normalize_or(Vec3::NEG_Z);
        let view = Mat4::look_to_rh(Vec3::ZERO, forward, Vec3::Y);
        let (_, rotation, _) = view.inverse().to_scale_rotation_translation();

        snapshot.camera = Camera {
            world_position: eye.as_dvec3(),
            rotation,
            fov_y: c.fov_degrees.to_radians(),
            ..Camera::default()
        };
        snapshot.lighting = Lighting {
            ambient: c.ambient,
            directional: Some(DirectionalLight {
                direction: Vec3::from(c.moon_direction).normalize_or(Vec3::NEG_Y),
                intensity: c.moon_intensity,
            }),
        };
        snapshot.fog = Fog {
            start: c.fog_start,
            end: c.fog_end,
            color: self.fog_color,
        };
        snapshot.clear_color = self.sky_color;

        // Camera-relative placement (D-004): subtract the eye position.
        snapshot.draws.push(DrawItem {
            mesh: self.sea,
            model: Mat4::from_translation(-eye),
        });
        let period = f64::from(c.roll_period_secs.max(0.1));
        let roll = c.roll_degrees.to_radians() * (t / period * std::f64::consts::TAU).sin() as f32;
        let ship = Mat4::from_translation(-eye)
            * Mat4::from_quat(Quat::from_euler(EulerRot::ZXY, roll, 0.0, 0.0));
        for part in &self.ship {
            snapshot.draws.push(DrawItem {
                mesh: part.mesh,
                model: ship * Mat4::from_translation(part.offset),
            });
        }
    }
}

/// Palette index of a `"rrggbb"` color, or 0 if it is not in the palette.
fn palette_index(look: &Look, hex: &str) -> u8 {
    let parse = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    let rgb = [parse(0), parse(2), parse(4)];
    look.palette().iter().position(|&c| c == rgb).unwrap_or(0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_look_test_config_is_valid() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/look_test.ron");
        let _: LookTestConfig = engine_core::config::load_ron(&path).unwrap();
    }
}
