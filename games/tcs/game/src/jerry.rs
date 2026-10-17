//! Jerry as the player sees him (D-093, D-096): a blocky greybox dragon,
//! placed from the sim each tick. Presentation only.
//!
//! His body, head, and tail are in the glowing fire ramp and get only part
//! of the fog (`glow_fog`), so his fire reads from far off and through fog
//! (GDD 9); his wings are dark red, seen only up close or against the
//! glow. He flies level (not riding the ship's pitch and roll), faces the
//! way he is going, and turns toward the ship once he has noticed it. The
//! ship's lights don't light him.

use engine_assets::mesh::MeshBuilder;
use engine_core::math::{DVec3, Quat, Vec3};
use engine_ecs::Entity;
use engine_render_api::{DrawLight, Hidden, Look};
use engine_scene::{GlobalTransform, Transform};
use tcs_sim::jerry::{Jerry, JerryConfig, JerryMood, JerryPhase};

use crate::look_test::LookTest;

pub struct JerryFigure {
    root: Entity,
    /// Every part with a mesh (shown and hidden together).
    parts: Vec<Entity>,
    /// The wings' pivots, port then starboard.
    wings: [Entity; 2],
    /// The glow around his fire: a box scaled with his distance so it never
    /// looks smaller than `glow_min_degrees`.
    glow: Entity,
    shown: bool,
}

impl JerryFigure {
    pub fn new(config: &JerryConfig, scene: &mut LookTest, look: &Look) -> Self {
        let ramp = |name: &str| look.ramp_id(name).unwrap_or(0);
        let (fire, wing) = (ramp("fire"), ramp("signal_red"));
        // Built for a 12 m body, scaled to the configured length; the head
        // points along -Z (forward).
        let k = config.body_length.max(0.1) / 12.0;
        let at = |x: f32, y: f32, z: f32| {
            Transform::from_translation(DVec3::new(
                f64::from(x * k),
                f64::from(y * k),
                f64::from(z * k),
            ))
        };
        let boxed = |scene: &mut LookTest, size: Vec3, ramp: u8| {
            let mut b = MeshBuilder::new();
            b.add_box(Vec3::ZERO, size * k, ramp);
            scene.add_mesh(b.build().expect("one box"))
        };
        let root = scene.add_root("jerry", Transform::IDENTITY);
        let glow = DrawLight {
            light: 0.0,
            fog: config.glow_fog,
            tint: 0,
        };
        let dark = DrawLight {
            light: 0.0,
            fog: 1.0,
            tint: 0,
        };
        let mut parts = Vec::new();
        let mut piece = |scene: &mut LookTest, name, parent, local, size, ramp, light| {
            let mesh = boxed(scene, size, ramp);
            let e = scene.add_part(name, parent, local, Some(mesh));
            scene.world_mut().insert(e, light);
            scene.world_mut().insert(e, Hidden);
            parts.push(e);
            e
        };
        piece(
            scene,
            "jerry body",
            root,
            at(0.0, 0.0, 0.0),
            Vec3::new(3.0, 2.5, 12.0),
            fire,
            glow,
        );
        piece(
            scene,
            "jerry head",
            root,
            at(0.0, 0.8, -7.5),
            Vec3::new(1.6, 1.6, 4.0),
            fire,
            glow,
        );
        piece(
            scene,
            "jerry tail",
            root,
            at(0.0, 0.0, 10.5),
            Vec3::new(1.0, 1.0, 9.0),
            fire,
            glow,
        );
        // The glow: a unit box, scaled each tick.
        let glow_part = piece(
            scene,
            "jerry glow",
            root,
            at(0.0, 0.0, 0.0),
            Vec3::splat(1.0 / k),
            fire,
            glow,
        );
        let mut wings = [root; 2];
        for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            let pivot = scene.add_part("jerry wing", root, at(1.5 * side, 0.6, -1.0), None);
            piece(
                scene,
                "jerry wing",
                pivot,
                at(5.0 * side, 0.0, 0.0),
                Vec3::new(10.0, 0.4, 5.0),
                wing,
                dark,
            );
            wings[i] = pivot;
        }
        Self {
            root,
            parts,
            wings,
            glow: glow_part,
            shown: false,
        }
    }

    /// Follows the sim after a tick. Call before the scene's own tick, so
    /// the moves are interpolated like everything else.
    pub fn tick(&mut self, scene: &mut LookTest, sim: &tcs_sim::Sim) {
        let config = sim.jerry_config();
        let jerry = sim.jerry().filter(Jerry::present);
        let world = scene.world_mut();
        let show = jerry.is_some();
        if show != self.shown {
            self.shown = show;
            for &p in &self.parts {
                if show {
                    world.remove::<Hidden>(p);
                } else {
                    world.insert(p, Hidden);
                }
            }
        }
        let Some(jerry) = jerry else {
            return;
        };
        // Level with the sea, where the ship is (he keeps his place around
        // it, not its pitch and roll).
        let ship = sim
            .world()
            .get::<GlobalTransform>(sim.ship())
            .map_or(DVec3::ZERO, |g| g.translation());
        let at = ship + jerry.position(config).as_dvec3();
        let yaw = facing(&jerry, config);
        if let Some(t) = world.get_mut::<Transform>(self.root) {
            t.translation = at;
            t.rotation = Quat::from_rotation_y(yaw);
        }
        let size = jerry.distance * config.glow_min_degrees.to_radians().tan();
        if let Some(t) = world.get_mut::<Transform>(self.glow) {
            t.scale = Vec3::splat(size.max(0.01));
        }
        let beat = (sim.elapsed_seconds() * f64::from(config.wing_beat_hz) * std::f64::consts::TAU)
            .sin() as f32;
        let angle = config.wing_beat_degrees.to_radians() * beat;
        for (i, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            if let Some(t) = world.get_mut::<Transform>(self.wings[i]) {
                t.rotation = Quat::from_rotation_z(-side * angle);
            }
        }
    }
}

/// Which way he faces (yaw; 0 faces -Z): toward the ship while coming in or
/// once he has noticed it, away while leaving, and along his circle
/// otherwise.
fn facing(jerry: &Jerry, config: &JerryConfig) -> f32 {
    let p = jerry.position(config);
    let toward = Vec3::new(-p.x, 0.0, -p.z);
    let dir = match jerry.phase {
        JerryPhase::Leaving => -toward,
        JerryPhase::Circling if jerry.mood(config) == JerryMood::Unaware => {
            // The way the bearing turns him.
            let b = jerry.bearing;
            Vec3::new(-b.cos(), 0.0, b.sin()) * jerry.circle_sign
        }
        _ => toward,
    };
    (-dir.x).atan2(-dir.z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_faces_the_ship_coming_in_and_away_leaving() {
        let config = JerryConfig::default();
        let mut j = Jerry {
            phase: JerryPhase::Approaching,
            bearing: 0.0, // dead ahead of the ship, at -Z
            distance: 500.0,
            ..Jerry::default()
        };
        // Facing +Z (toward the ship) is a half turn.
        assert!((facing(&j, &config).abs() - std::f32::consts::PI).abs() < 1e-4);
        j.phase = JerryPhase::Leaving;
        assert!(facing(&j, &config).abs() < 1e-4);
    }
}
