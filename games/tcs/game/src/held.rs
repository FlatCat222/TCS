//! The weapon in the player's hands (D-079), presentation only: the
//! flintlock or musket drawn in front of the camera, pointing where the
//! shot will go (the same aim drift the sim uses), with recoil, a muzzle
//! flash, and lowering while reloading or raising; a small crosshair drawn
//! in the scene along the aim; and a readout in the corner ("FLINTLOCK",
//! "RELOADING", "SHOT 5").
//!
//! Placement and motion are in `config/held.ron`; wording and colors in
//! `config/ui.ron`.

use engine_assets::Mesh;
use engine_assets::mesh::MeshBuilder;
use engine_core::Handle;
use engine_core::math::{Mat4, Quat, Vec3};
use engine_render_api::{Anchor, Camera, DrawItem, Look, RenderSnapshot};
use serde::{Deserialize, Serialize};
use tcs_sim::weapons::{Arms, WeaponKind, WeaponsConfig, aim_drift};

use crate::look_test::{LookTest, palette_index};
use crate::prompt::UiConfig;

/// `config/held.ron`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HeldConfig {
    /// Where each weapon sits in view (camera space: +X right, +Y up, -Z
    /// ahead), meters.
    pub flintlock_offset: (f32, f32, f32),
    pub musket_offset: (f32, f32, f32),
    /// How far it drops while reloading or raising, meters.
    pub lowered: f32,
    /// After a shot: how far it kicks up (degrees) and back (meters), and
    /// how long it takes to settle.
    pub recoil_degrees: f32,
    pub recoil_back: f32,
    pub recoil_seconds: f32,
    pub flash_seconds: f32,
    /// The crosshair: drawn this far along the aim, this big (meters).
    pub crosshair: bool,
    pub crosshair_distance: f32,
    pub crosshair_size: f32,
}

impl Default for HeldConfig {
    fn default() -> Self {
        Self {
            flintlock_offset: (0.17, -0.17, -0.3),
            musket_offset: (0.15, -0.16, -0.22),
            lowered: 0.18,
            recoil_degrees: 14.0,
            recoil_back: 0.06,
            recoil_seconds: 0.25,
            flash_seconds: 0.06,
            crosshair: true,
            crosshair_distance: 2.0,
            crosshair_size: 0.05,
        }
    }
}

pub struct Held {
    config: HeldConfig,
    ui: UiConfig,
    text: u8,
    shadow: u8,
    flintlock: Handle<Mesh>,
    musket: Handle<Mesh>,
    flash: Handle<Mesh>,
    cross: Handle<Mesh>,
    /// The player's arms after the last tick, and seconds since the last
    /// shot (for recoil and the flash).
    arms: Option<Arms>,
    since_shot: f32,
}

/// The aim at a moment, as the sim works it out: where the player looks in
/// ship space, plus the drift from the deck's tilt and the hands.
pub struct Aim {
    /// The ship's world rotation, its roll and pitch (radians).
    pub ship: Quat,
    pub deck_roll: f32,
    pub deck_pitch: f32,
    /// Where the player looks (ship space).
    pub yaw: f32,
    pub pitch: f32,
    pub time: f64,
    pub comfort: f32,
}

impl Held {
    pub fn new(config: HeldConfig, ui: UiConfig, scene: &mut LookTest, look: &Look) -> Self {
        let ramp = |name: &str| look.ramp_id(name).unwrap_or(0);
        let (iron, wood) = (ramp("iron"), ramp("wood"));
        let mut mesh = |boxes: &[(Vec3, Vec3, u8)]| {
            let mut b = MeshBuilder::new();
            for &(center, size, r) in boxes {
                b.add_box(center, size, r);
            }
            scene.add_mesh(b.build().expect("boxes"))
        };
        // Both point down -Z from a grip at the origin.
        let flintlock = mesh(&[
            (
                Vec3::new(0.0, 0.02, -0.17),
                Vec3::new(0.035, 0.035, 0.34),
                iron,
            ),
            (
                Vec3::new(0.0, -0.02, -0.02),
                Vec3::new(0.045, 0.07, 0.12),
                wood,
            ),
            (
                Vec3::new(0.0, -0.08, 0.03),
                Vec3::new(0.04, 0.12, 0.06),
                wood,
            ),
            (
                Vec3::new(0.0, 0.055, -0.03),
                Vec3::new(0.02, 0.03, 0.04),
                iron,
            ),
        ]);
        let musket = mesh(&[
            (
                Vec3::new(0.0, 0.02, -0.55),
                Vec3::new(0.03, 0.03, 0.9),
                iron,
            ),
            (
                Vec3::new(0.0, -0.005, -0.3),
                Vec3::new(0.05, 0.045, 0.55),
                wood,
            ),
            (
                Vec3::new(0.0, -0.04, 0.12),
                Vec3::new(0.055, 0.1, 0.32),
                wood,
            ),
            (
                Vec3::new(0.0, 0.05, -0.04),
                Vec3::new(0.02, 0.03, 0.04),
                iron,
            ),
        ]);
        let flash = mesh(&[(Vec3::ZERO, Vec3::splat(0.07), ramp("fire"))]);
        let s = config.crosshair_size;
        let pale = ramp("stars");
        let cross = mesh(&[
            (Vec3::ZERO, Vec3::new(s, s * 0.4, s * 0.4), pale),
            (Vec3::ZERO, Vec3::new(s * 0.4, s, s * 0.4), pale),
        ]);
        Self {
            text: palette_index(look, &ui.text_color),
            shadow: palette_index(look, &ui.shadow_color),
            ui,
            config,
            flintlock,
            musket,
            flash,
            cross,
            arms: None,
            since_shot: 10.0,
        }
    }

    /// Follows the sim after a tick of `dt` seconds.
    pub fn tick(&mut self, arms: Option<Arms>, dt: f32) {
        if let (Some(now), Some(before)) = (arms, self.arms)
            && now.shots > before.shots
        {
            self.since_shot = 0.0;
        } else {
            self.since_shot += dt;
        }
        self.arms = arms;
    }

    /// Draws the weapon and crosshair for `camera` (`alpha` of a tick of
    /// `tick_seconds` after the last one), and the readout.
    pub fn draw(
        &self,
        camera: &Camera,
        aim: &Aim,
        weapons: &WeaponsConfig,
        alpha: f32,
        tick_seconds: f32,
        snapshot: &mut RenderSnapshot,
    ) {
        let Some(arms) = self.arms.filter(|a| a.drawn) else {
            return; // hands free: nothing in them
        };
        let c = &self.config;
        let weapon = weapons.weapon(arms.held);
        let (drift_yaw, drift_pitch) =
            aim_drift(weapon, aim.deck_roll, aim.deck_pitch, aim.time, aim.comfort);
        // Exactly the sim's shot direction (ship space, turned to world).
        let aim_rotation = aim.ship
            * Quat::from_rotation_y(aim.yaw + drift_yaw)
            * Quat::from_rotation_x(aim.pitch + drift_pitch);

        // Recoil and the flash, from the moment of the shot.
        let since = self.since_shot + alpha * tick_seconds;
        let kick = (1.0 - since / c.recoil_seconds.max(0.01)).clamp(0.0, 1.0);
        let kick = kick * kick;
        let lowered = if arms.busy > 0.0 { c.lowered } else { 0.0 };
        let offset = Vec3::from(match arms.held {
            WeaponKind::Flintlock => c.flintlock_offset,
            WeaponKind::Musket => c.musket_offset,
        }) + Vec3::new(0.0, -lowered, c.recoil_back * kick);
        let rotation = aim_rotation * Quat::from_rotation_x(c.recoil_degrees.to_radians() * kick);
        let position = camera.rotation * offset;
        let mesh = match arms.held {
            WeaponKind::Flintlock => self.flintlock,
            WeaponKind::Musket => self.musket,
        };
        snapshot.draws.push(DrawItem {
            light: 0.0,
            fog: 1.0,
            tint: 0,
            mesh,
            model: Mat4::from_rotation_translation(rotation, position),
        });
        if since < c.flash_seconds {
            let length = match arms.held {
                WeaponKind::Flintlock => 0.36,
                WeaponKind::Musket => 1.02,
            };
            let muzzle = position + rotation * Vec3::new(0.0, 0.02, -length);
            snapshot.draws.push(DrawItem::new(
                self.flash,
                Mat4::from_rotation_translation(rotation, muzzle),
            ));
        }
        if c.crosshair && arms.busy <= 0.0 {
            let at = aim_rotation * Vec3::new(0.0, 0.0, -c.crosshair_distance);
            snapshot.draws.push(DrawItem::new(
                self.cross,
                Mat4::from_rotation_translation(aim_rotation, at),
            ));
        }

        // The readout, bottom left.
        let u = &self.ui;
        let name = match arms.held {
            WeaponKind::Flintlock => &u.flintlock,
            WeaponKind::Musket => &u.musket,
        };
        let state = if arms.reloading {
            &u.reloading
        } else if arms.busy > 0.0 {
            &u.raising
        } else if arms.loaded() {
            &u.loaded
        } else {
            &u.empty
        };
        let ui = &mut snapshot.ui;
        let (x, y) = u.readout_offset;
        ui.text(
            Anchor::BottomLeft,
            (x, y - u.report_line_spacing as i32),
            self.text,
            Some(self.shadow),
            format_args!("{name} - {state}"),
        );
        ui.text(
            Anchor::BottomLeft,
            (x, y),
            self.text,
            Some(self.shadow),
            format_args!("{} {}", u.shot, arms.pouch),
        );
    }
}

#[cfg(test)]
mod tests {
    use engine_render_api::LookConfig;

    use super::*;

    fn load<T: serde::de::DeserializeOwned>(file: &str) -> T {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../config")
            .join(file);
        engine_core::config::load_ron(&path).unwrap()
    }

    #[test]
    fn the_weapon_crosshair_and_readout_are_drawn() {
        let look = Look::new(&LookConfig::fallback()).unwrap();
        let ship: tcs_sim::ship::ShipConfig = load("ship.ron");
        let mut scene = LookTest::new(
            load("look_test.ron"),
            &look,
            &ship.layout,
            &Default::default(),
        );
        let ui: UiConfig = load("ui.ron");
        for words in [
            &ui.flintlock,
            &ui.musket,
            &ui.loaded,
            &ui.empty,
            &ui.reloading,
            &ui.raising,
            &ui.shot,
        ] {
            assert!(
                words.chars().all(engine_render_api::font::has_glyph),
                "{words}"
            );
        }
        let mut held = Held::new(load("held.ron"), ui, &mut scene, &look);
        let weapons: WeaponsConfig = load("weapons.ron");
        let camera = Camera::default();
        let aim = Aim {
            ship: Quat::IDENTITY,
            deck_roll: 0.0,
            deck_pitch: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            time: 0.0,
            comfort: 1.0,
        };
        let mut snapshot = RenderSnapshot::default();
        held.draw(&camera, &aim, &weapons, 0.0, 1.0 / 60.0, &mut snapshot);
        assert!(snapshot.draws.is_empty(), "no arms, nothing drawn");

        // Hands free at dusk: nothing in them.
        let mut arms = tcs_sim::weapons::Arms::at_dusk(&weapons);
        held.tick(Some(arms), 1.0);
        held.draw(&camera, &aim, &weapons, 0.0, 1.0 / 60.0, &mut snapshot);
        assert!(snapshot.draws.is_empty() && snapshot.ui.is_empty());
        arms.drawn = true;
        held.tick(Some(arms), 1.0);
        held.draw(&camera, &aim, &weapons, 0.0, 1.0 / 60.0, &mut snapshot);
        assert_eq!(snapshot.draws.len(), 2, "the flintlock and the crosshair");
        let text: Vec<_> = snapshot
            .ui
            .items()
            .iter()
            .map(|i| snapshot.ui.text_of(i).to_owned())
            .collect();
        assert_eq!(text, ["FLINTLOCK - LOADED", "SHOT 6"]);

        // Just fired: the flash; reloading the musket: lowered, no
        // crosshair.
        arms.flintlock_loaded = false;
        arms.shots = 1;
        held.tick(Some(arms), 1.0 / 60.0);
        snapshot.clear();
        held.draw(&camera, &aim, &weapons, 0.0, 1.0 / 60.0, &mut snapshot);
        assert_eq!(snapshot.draws.len(), 3, "gun, flash, crosshair");
        arms.held = WeaponKind::Musket;
        arms.reloading = true;
        arms.busy = 2.0;
        held.tick(Some(arms), 1.0);
        snapshot.clear();
        held.draw(&camera, &aim, &weapons, 0.0, 1.0 / 60.0, &mut snapshot);
        assert_eq!(snapshot.draws.len(), 1);
        assert_eq!(
            snapshot.ui.text_of(&snapshot.ui.items()[0]),
            "MUSKET - RELOADING"
        );
    }
}
