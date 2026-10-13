//! The ship's cameras as the player sees them in the world (GDD 6.3,
//! D-083): the console in the cabin under the quarterdeck, the electrical
//! panel across from it, and the four cameras themselves. Presentation
//! only: each tick they follow the sim's camera system.
//!
//! - **The console:** a wooden desk with a screen, dark while off and
//!   glowing while booting or on, and a row of charge lamps showing the
//!   battery even while off (so the player knows what a look will cost).
//! - **The electrical panel:** an iron cabinet on the starboard wall (it is
//!   repaired here later, step 5).
//! - **The cameras:** small iron boxes with a lens, turning as they pan, and
//!   a red lamp lit while the system is on. The deck camera stands on a post.
//!
//! Placement is in `config/cameras.ron`, where the sim needs it.

use engine_assets::Mesh;
use engine_assets::mesh::{MeshBuilder, cuboid};
use engine_core::Handle;
use engine_core::math::{DVec3, Quat, Vec3};
use engine_ecs::Entity;
use engine_render_api::{Look, MeshInstance};
use engine_scene::Transform;
use tcs_sim::cameras::{CamerasConfig, Power};

use crate::look_test::LookTest;

/// Lamps on the console showing the battery's charge.
const CHARGE_LAMPS: usize = 4;

pub struct CameraProps {
    /// Per camera: the turning head, and its recording lamp.
    heads: Vec<(Entity, Entity)>,
    screen: Entity,
    charge_lamps: [Entity; CHARGE_LAMPS],
    screen_off: Handle<Mesh>,
    screen_on: Handle<Mesh>,
    lamp_off: Handle<Mesh>,
    lamp_lit: Handle<Mesh>,
    rec_off: Handle<Mesh>,
    rec_on: Handle<Mesh>,
    /// What was shown last (screen lit, charge lamps lit), to change only
    /// what changed.
    shown: Option<(bool, usize)>,
}

impl CameraProps {
    pub fn new(config: &CamerasConfig, scene: &mut LookTest, look: &Look) -> Self {
        let ramp = |name: &str| look.ramp_id(name).unwrap_or(0);
        let ship = scene.ship_root();
        let at = |p: Vec3| Transform::from_translation(p.as_dvec3());

        // The console: a desk against the port wall. The player stands on
        // its +X side, facing port.
        let size = Vec3::from(config.station_size);
        let floor = Vec3::from(config.station);
        let desk = scene.add_mesh(cuboid(size, ramp("wood")));
        let console = scene.add_part(
            "camera console",
            ship,
            at(floor + Vec3::Y * size.y * 0.5),
            Some(desk),
        );
        // The screen stands up from the back of the desk, facing +X.
        let screen_size = Vec3::new(0.06, 0.5, size.z * 0.7);
        let screen_off = scene.add_mesh(cuboid(screen_size, ramp("iron")));
        let screen_on = scene.add_mesh(cuboid(screen_size, ramp("lantern")));
        let screen = scene.add_part(
            "camera screen",
            console,
            Transform::from_translation(DVec3::new(
                f64::from(-size.x * 0.3),
                f64::from(size.y * 0.5 + screen_size.y * 0.5),
                0.0,
            )),
            Some(screen_off),
        );
        // The frame around the screen.
        let frame = {
            let mut b = MeshBuilder::new();
            let (h, w) = (screen_size.y + 0.1, screen_size.z + 0.1);
            b.add_box(
                Vec3::new(-0.02, 0.0, 0.0),
                Vec3::new(0.06, h, w),
                ramp("iron"),
            );
            scene.add_mesh(b.build().expect("one box"))
        };
        scene.add_part(
            "camera screen frame",
            screen,
            Transform::from_translation(DVec3::new(-0.02, 0.0, 0.0)),
            Some(frame),
        );
        // The charge lamps, in a row along the desk's front edge.
        let lamp = Vec3::new(0.08, 0.05, 0.08);
        let lamp_off = scene.add_mesh(cuboid(lamp, ramp("iron")));
        let lamp_lit = scene.add_mesh(cuboid(lamp, ramp("lantern")));
        let charge_lamps = std::array::from_fn(|i| {
            let along = (i as f32 + 0.5) / CHARGE_LAMPS as f32 - 0.5;
            scene.add_part(
                "charge lamp",
                console,
                Transform::from_translation(DVec3::new(
                    f64::from(size.x * 0.3),
                    f64::from(size.y * 0.5 + lamp.y * 0.5),
                    // Facing port, the player's left is +Z: the lamps
                    // fill from left to right.
                    f64::from(-along * size.z * 0.6),
                )),
                Some(lamp_off),
            )
        });

        // The electrical panel: an iron cabinet with a canvas label plate.
        let panel_size = Vec3::from(config.panel_size);
        let panel = {
            let mut b = MeshBuilder::new();
            b.add_box(Vec3::ZERO, panel_size, ramp("iron"));
            b.add_box(
                Vec3::new(-panel_size.x * 0.5, panel_size.y * 0.3, 0.0),
                Vec3::new(0.02, 0.1, panel_size.z * 0.5),
                ramp("canvas"),
            );
            scene.add_mesh(b.build().expect("boxes"))
        };
        scene.add_part(
            "electrical panel",
            ship,
            at(Vec3::from(config.panel)),
            Some(panel),
        );

        // The cameras: a body with the lens toward -Z (where it looks), on
        // a head that turns as it pans.
        let body = {
            let mut b = MeshBuilder::new();
            b.add_box(
                Vec3::new(0.0, 0.0, 0.05),
                Vec3::new(0.2, 0.18, 0.34),
                ramp("iron"),
            );
            b.add_box(
                Vec3::new(0.0, 0.0, -0.15),
                Vec3::new(0.12, 0.12, 0.06),
                ramp("canvas"),
            );
            scene.add_mesh(b.build().expect("boxes"))
        };
        let rec = Vec3::splat(0.04);
        let rec_off = scene.add_mesh(cuboid(rec, ramp("iron")));
        let rec_on = scene.add_mesh(cuboid(rec, ramp("signal_red")));
        let heads = config
            .cameras
            .iter()
            .map(|c| {
                let p = c.position();
                // A camera on a post (the others hang on walls or the
                // mast): the post runs from the floor up to just under it.
                if let Some(floor) = c.post_from {
                    let height = (p.y - 0.1 - floor).max(0.1);
                    let post = scene.add_mesh(cuboid(Vec3::new(0.12, height, 0.12), ramp("wood")));
                    let t = at(Vec3::new(p.x, floor + height * 0.5, p.z));
                    scene.add_part("camera post", ship, t, Some(post));
                }
                let head = scene.add_part(&format!("camera {}", c.name), ship, at(p), Some(body));
                let lamp = scene.add_part(
                    "camera lamp",
                    head,
                    Transform::from_translation(DVec3::new(0.06, 0.11, -0.05)),
                    Some(rec_off),
                );
                (head, lamp)
            })
            .collect();

        Self {
            heads,
            screen,
            charge_lamps,
            screen_off,
            screen_on,
            lamp_off,
            lamp_lit,
            rec_off,
            rec_on,
            shown: None,
        }
    }

    /// Follows the sim after a tick. Call before the scene's own tick, so
    /// the cameras' turning is interpolated like everything else.
    pub fn tick(&mut self, scene: &mut LookTest, sim: &tcs_sim::Sim) {
        let config = sim.cameras_config();
        let time = sim.elapsed_seconds();
        let world = scene.world_mut();
        for (c, &(head, _)) in config.cameras.iter().zip(&self.heads) {
            let (yaw, pitch) = c.look(time);
            if let Some(t) = world.get_mut::<Transform>(head) {
                t.rotation = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
            }
        }
        let Some(cameras) = sim.camera_system() else {
            return;
        };
        let on = cameras.power != Power::Off;
        let lit = lamps_lit(cameras.charge, CHARGE_LAMPS);
        if self.shown == Some((on, lit)) {
            return;
        }
        let was_on = self.shown.map(|(on, _)| on);
        self.shown = Some((on, lit));
        let screen = if on { self.screen_on } else { self.screen_off };
        world.insert(self.screen, MeshInstance { mesh: screen });
        for (i, &lamp) in self.charge_lamps.iter().enumerate() {
            let mesh = if i < lit {
                self.lamp_lit
            } else {
                self.lamp_off
            };
            world.insert(lamp, MeshInstance { mesh });
        }
        if was_on != Some(on) {
            let rec = if on { self.rec_on } else { self.rec_off };
            for &(_, lamp) in &self.heads {
                world.insert(lamp, MeshInstance { mesh: rec });
            }
        }
    }
}

/// How many of `lamps` charge lamps are lit at `charge` (0 to 1): each lamp
/// is a share of the battery, lit while any of its share is left, so the
/// last lamp goes dark only when the battery is empty.
fn lamps_lit(charge: f32, lamps: usize) -> usize {
    ((charge.clamp(0.0, 1.0) * lamps as f32).ceil() as usize).min(lamps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charge_lamps_go_out_one_share_at_a_time() {
        assert_eq!(lamps_lit(1.0, 4), 4);
        assert_eq!(lamps_lit(0.76, 4), 4);
        assert_eq!(lamps_lit(0.75, 4), 3);
        assert_eq!(lamps_lit(0.3, 4), 2);
        assert_eq!(lamps_lit(0.01, 4), 1);
        assert_eq!(lamps_lit(0.0, 4), 0);
    }
}
