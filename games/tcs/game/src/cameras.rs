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
//!
//! [`Feed`] shows what the player at the console watches (D-086): fullscreen
//! from the selected camera, its picture changing `feed_fps` times a second
//! and holding in between, with the camera's name, a REC light, the
//! battery, and the controls in the bottom-right corner. While booting, a
//! dark card with a bar.

use engine_assets::Mesh;
use engine_assets::mesh::{MeshBuilder, cuboid};
use engine_core::Handle;
use engine_core::math::{DVec3, Quat, Vec3};
use engine_ecs::Entity;
use engine_platform::labels::InputDevice;
use engine_render_api::font::{ADVANCE, GLYPH_HEIGHT, text_width};
use engine_render_api::{Anchor, Camera, Look, MeshInstance, RenderSnapshot, UiLayer, Vhs};
use engine_scene::{GlobalTransform, Transform};
use tcs_sim::CameraFeed;
use tcs_sim::cameras::{CamerasConfig, Power};
use tcs_sim::sea::SeaState;

use crate::look_test::{LookTest, palette_index};
use crate::prompt::{CameraBindings, UiConfig};

/// Big enough to cover any internal resolution (the UI clips to the frame).
const WHOLE: u32 = 4096;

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
    /// The electrical panel's warning lamp, and whether it is lit.
    panel_lamp: Entity,
    warn_off: Handle<Mesh>,
    warn_on: Handle<Mesh>,
    warn_lit: bool,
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
        let panel = scene.add_part(
            "electrical panel",
            ship,
            at(Vec3::from(config.panel)),
            Some(panel),
        );
        // Its warning lamp, on the face toward the cabin (-X): dark iron, or
        // blinking in the glowing fire ramp while the electrics are damaged.
        let warn = Vec3::splat(0.08);
        let warn_off = scene.add_mesh(cuboid(warn, ramp("iron")));
        let warn_on = scene.add_mesh(cuboid(warn, ramp("fire")));
        let panel_lamp = scene.add_part(
            "panel lamp",
            panel,
            Transform::from_translation(DVec3::new(
                f64::from(-panel_size.x * 0.5 - 0.03),
                f64::from(panel_size.y * 0.05),
                f64::from(panel_size.z * 0.25),
            )),
            Some(warn_off),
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
            panel_lamp,
            warn_off,
            warn_on,
            warn_lit: false,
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
        // The panel lamp blinks while the electrics are damaged.
        let blink = (time * f64::from(config.panel_lamp_blink_hz)).fract() < 0.5;
        let warn = cameras.damaged && blink;
        if warn != self.warn_lit {
            self.warn_lit = warn;
            let mesh = if warn { self.warn_on } else { self.warn_off };
            world.insert(self.panel_lamp, MeshInstance { mesh });
        }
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

/// The feed's cheap-video look (`config/feed.ron`, D-087): each strength is
/// the normal amount, plus the extra after a flip (scaled by the fading flip
/// static), plus the extra of a low battery (scaled by how low).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FeedConfig {
    /// Palette hex colors for the snow.
    pub snow_colors: [String; 4],
    /// New snow this many times a second.
    pub static_fps: f32,
    pub snow: f32,
    pub jitter: f32,
    pub bleed: u32,
    pub band_height: f32,
    pub band_shift: u32,
    pub band_snow: f32,
    /// Seconds for the tracking band to roll from the bottom to the top.
    pub band_seconds: f32,
    pub flip_snow: f32,
    pub flip_jitter: f32,
    pub flip_bleed: u32,
    pub flip_band_height: f32,
    pub flip_band_shift: u32,
    pub battery_snow: f32,
    pub battery_jitter: f32,
    pub battery_bleed: u32,
    pub battery_band_height: f32,
    pub battery_band_shift: u32,
    /// The most snow there ever is (fairness: shapes stay readable).
    pub max_snow: f32,
}

impl Default for FeedConfig {
    fn default() -> Self {
        Self {
            snow_colors: ["e8e0cc", "62666d", "2b2e33", "0b0c10"].map(String::from),
            static_fps: 30.0,
            snow: 0.015,
            jitter: 0.03,
            bleed: 1,
            band_height: 0.05,
            band_shift: 2,
            band_snow: 0.08,
            band_seconds: 7.0,
            flip_snow: 0.1,
            flip_jitter: 0.6,
            flip_bleed: 1,
            flip_band_height: 0.3,
            flip_band_shift: 6,
            battery_snow: 0.25,
            battery_jitter: 0.3,
            battery_bleed: 1,
            battery_band_height: 0.25,
            battery_band_shift: 4,
            max_snow: 0.3,
        }
    }
}

impl FeedConfig {
    /// The look at render time `t` for a feed with this much flip static
    /// and battery static (each 0 to 1).
    pub fn vhs(&self, snow_colors: [u8; 4], flip: f32, battery: f32, t: f64) -> Vhs {
        let (f, b) = (flip.clamp(0.0, 1.0), battery.clamp(0.0, 1.0));
        let extra = |base: u32, flip: u32, battery: u32| {
            base + (f * flip as f32).round() as u32 + (b * battery as f32).round() as u32
        };
        let band_height =
            self.band_height + f * self.flip_band_height + b * self.battery_band_height;
        // Rolling up: from just below the bottom to just above the top.
        let roll = (t / f64::from(self.band_seconds.max(0.1))).rem_euclid(1.0) as f32;
        Vhs {
            seed: (t * f64::from(self.static_fps.max(1.0))).floor() as i64 as u32,
            snow: (self.snow + f * self.flip_snow + b * self.battery_snow).min(self.max_snow),
            snow_colors,
            bleed: extra(self.bleed, self.flip_bleed, self.battery_bleed),
            jitter: (self.jitter + f * self.flip_jitter + b * self.battery_jitter).min(1.0),
            band_top: 1.0 - roll * (1.0 + band_height),
            band_height,
            band_shift: extra(
                self.band_shift,
                self.flip_band_shift,
                self.battery_band_shift,
            ),
            band_snow: self.band_snow,
        }
    }
}

/// The fullscreen camera feed for the player at the console.
pub struct Feed {
    config: UiConfig,
    look: FeedConfig,
    snow_colors: [u8; 4],
    text: u8,
    shadow: u8,
    back: u8,
    red: u8,
    bar_back: u8,
    bar: u8,
    /// The picture on screen, held between refreshes (reused: no
    /// allocation once warmed up).
    held: RenderSnapshot,
    /// When the held picture was taken (render time), and from which
    /// camera.
    held_at: f64,
    held_camera: Option<u8>,
}

impl Feed {
    pub fn new(config: UiConfig, feed: FeedConfig, look: &Look) -> Self {
        Self {
            snow_colors: feed.snow_colors.each_ref().map(|c| palette_index(look, c)),
            look: feed,
            text: palette_index(look, &config.text_color),
            shadow: palette_index(look, &config.shadow_color),
            back: palette_index(look, &config.report_back_color),
            red: palette_index(look, &config.hurt_color),
            bar_back: palette_index(look, &config.bar_back_color),
            bar: palette_index(look, &config.bar_color),
            config,
            held: RenderSnapshot::default(),
            held_at: f64::NEG_INFINITY,
            held_camera: None,
        }
    }

    /// The camera the feed is seen from at render time `t`: a little in
    /// front of the selected camera's lens, turned as it pans, riding the
    /// ship (`ship` is its world pose at that moment).
    pub fn camera(
        feed: &CameraFeed,
        config: &CamerasConfig,
        ship: &GlobalTransform,
        t: f64,
        far: f32,
    ) -> Option<Camera> {
        let c = config.cameras.get(usize::from(feed.camera))?;
        let (yaw, pitch) = c.look(t);
        let turn = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
        let lens = c.position() + turn * Vec3::NEG_Z * config.feed_lens_offset;
        Some(Camera {
            world_position: ship.transform_point(lens.as_dvec3()),
            rotation: ship.rotation() * turn,
            fov_y: c.fov_degrees.to_radians(),
            far,
            ..Camera::default()
        })
    }

    /// Fills `snapshot` with the feed: the scene from the camera (a fresh
    /// picture `feed_fps` times a second, or straight after a flip; the held
    /// one in between) and the overlay. Call with an empty snapshot.
    #[allow(clippy::too_many_arguments)]
    pub fn extract(
        &mut self,
        feed: &CameraFeed,
        config: &CamerasConfig,
        scene: &LookTest,
        ship: &GlobalTransform,
        (alpha, t): (f32, f64),
        sea: &SeaState,
        far: f32,
        snapshot: &mut RenderSnapshot,
    ) {
        let camera = Self::camera(feed, config, ship, t, far);
        let period = 1.0 / f64::from(config.feed_fps.max(1.0));
        let due =
            self.held_camera != Some(feed.camera) || t - self.held_at >= period || t < self.held_at;
        if due {
            scene.extract(alpha, t, sea, camera, snapshot);
            self.held.copy_scene_from(snapshot);
            // On the beat, so the cadence stays steady.
            self.held_at = (t / period).floor() * period;
            self.held_camera = Some(feed.camera);
        } else {
            snapshot.copy_scene_from(&self.held);
        }
    }

    /// The overlay: while booting, a dark card with a bar; with the
    /// electrics just damaged, a dark "NO SIGNAL" card; once on, the
    /// camera's name, REC, the battery; and the controls bottom right.
    /// `t` blinks the REC light.
    pub fn draw(
        &self,
        feed: &CameraFeed,
        config: &CamerasConfig,
        bindings: &CameraBindings,
        device: InputDevice,
        t: f64,
        snapshot: &mut RenderSnapshot,
    ) {
        let c = &self.config;
        let ui = &mut snapshot.ui;
        let (w, h) = c.bar_size;
        if feed.power == Power::Booting {
            ui.rect(Anchor::TopLeft, (0, 0), (WHOLE, WHOLE), self.back);
            ui.text(
                Anchor::Center,
                (0, -(h as i32) - 4),
                self.text,
                Some(self.shadow),
                format_args!("{}", c.feed_starting),
            );
            ui.rect(Anchor::Center, (0, 4), (w, h), self.bar_back);
            let fill = ((w as f32) * feed.boot_fraction.clamp(0.0, 1.0)).round() as u32;
            if fill > 0 {
                // Filling from the bar's left end.
                let left = -(w as i32) / 2 + fill as i32 / 2;
                ui.rect(Anchor::Center, (left, 4), (fill, h), self.bar);
            }
        } else if feed.power == Power::NoSignal {
            // The electrics were damaged mid-watch (D-088): the picture is
            // gone, not fading like a flat battery.
            ui.rect(Anchor::TopLeft, (0, 0), (WHOLE, WHOLE), self.back);
            ui.text(
                Anchor::Center,
                (0, 0),
                self.text,
                Some(self.shadow),
                format_args!("{}", c.feed_no_signal),
            );
        } else {
            // The cheap-video look over the picture, under the overlay.
            snapshot.vhs =
                Some(
                    self.look
                        .vhs(self.snow_colors, feed.flip_noise, feed.battery_noise, t),
                );
            let name = config
                .cameras
                .get(usize::from(feed.camera))
                .map_or("", |cam| cam.name.as_str());
            // Each line sits on a dark box, so it reads over the static.
            let digits = (u32::from(feed.camera) + 1).ilog10() as usize + 1;
            let chars = c.feed_camera.chars().count() + 1 + digits + 3 + name.chars().count();
            back_box(ui, Anchor::TopLeft, (4, 4), chars_width(chars), self.back);
            ui.text(
                Anchor::TopLeft,
                (4, 4),
                self.text,
                Some(self.shadow),
                format_args!("{} {} - {}", c.feed_camera, feed.camera + 1, name),
            );
            // REC with a light blinking once a second.
            let light = 5;
            let rec_width = text_width(&c.feed_rec) + 3 + light;
            back_box(ui, Anchor::TopRight, (-4, 4), rec_width, self.back);
            if t.rem_euclid(1.0) < 0.5 {
                ui.rect(Anchor::TopRight, (-4, 5), (light, light), self.red);
            }
            ui.text(
                Anchor::TopRight,
                (-4 - light as i32 - 3, 4),
                self.text,
                Some(self.shadow),
                format_args!("{}", c.feed_rec),
            );
            // The battery: "BATT" and a bar, red once it runs low.
            let (bw, bh) = c.battery_bar_size;
            let y = 4 + c.feed_line_spacing as i32;
            let batt_width = bw + 4 + text_width(&c.feed_battery);
            back_box(ui, Anchor::TopRight, (-4, y - 1), batt_width, self.back);
            ui.rect(Anchor::TopRight, (-4, y), (bw, bh), self.bar_back);
            let fill = ((bw as f32) * feed.charge.clamp(0.0, 1.0)).ceil() as u32;
            if fill > 0 {
                let color = if feed.charge < config.low_charge {
                    self.red
                } else {
                    self.bar
                };
                // Filling from the bar's left end.
                ui.rect(
                    Anchor::TopRight,
                    (-4 - (bw - fill) as i32, y),
                    (fill, bh),
                    color,
                );
            }
            ui.text(
                Anchor::TopRight,
                (-4 - bw as i32 - 4, y - 1),
                self.text,
                Some(self.shadow),
                format_args!("{}", c.feed_battery),
            );
        }
        // The controls, bottom right: "LMB  NEXT CAMERA", ... (while booting
        // or with no signal, only stepping away does anything).
        let (next, prev, leave) = bindings.labels(device, c);
        let spacing = c.feed_line_spacing as i32;
        let lines = [
            (leave, &c.feed_leave),
            (prev, &c.feed_previous),
            (next, &c.feed_next),
        ];
        let shown = if feed.power == Power::On {
            lines.len()
        } else {
            1
        };
        for (i, (button, action)) in lines.into_iter().take(shown).enumerate() {
            let chars = button.chars().count() + 2 + action.chars().count();
            let offset = (-4, -4 - spacing * i as i32);
            back_box(
                ui,
                Anchor::BottomRight,
                offset,
                chars_width(chars),
                self.back,
            );
            ui.text(
                Anchor::BottomRight,
                (-4, -4 - spacing * i as i32),
                self.text,
                Some(self.shadow),
                format_args!("{button}  {action}"),
            );
        }
    }
}

/// The width in pixels of a line of `chars` characters.
fn chars_width(chars: usize) -> u32 {
    (chars as u32 * ADVANCE).saturating_sub(1)
}

/// A dark box behind a line of text `width` pixels wide at `offset` from
/// `anchor` (a corner), two pixels wider all round and covering the text's
/// shadow, so the line reads over static.
fn back_box(ui: &mut UiLayer, anchor: Anchor, offset: (i32, i32), width: u32, color: u8) {
    let (pad, shadow) = (2, 1);
    let right = matches!(anchor, Anchor::TopRight | Anchor::BottomRight);
    let bottom = matches!(anchor, Anchor::BottomLeft | Anchor::BottomRight);
    let x = if right {
        offset.0 + pad + shadow
    } else {
        offset.0 - pad
    };
    let y = if bottom {
        offset.1 + pad + shadow
    } else {
        offset.1 - pad
    };
    let extra = (2 * pad + shadow) as u32;
    ui.rect(anchor, (x, y), (width + extra, GLYPH_HEIGHT + extra), color);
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
    use crate::look_test::LookTestConfig;

    fn load<T: serde::de::DeserializeOwned>(file: &str) -> T {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../config")
            .join(file);
        engine_core::config::load_ron(&path).unwrap()
    }

    fn on(camera: u8) -> CameraFeed {
        CameraFeed {
            power: Power::On,
            boot_fraction: 1.0,
            camera,
            position: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            charge: 0.9,
            flip_noise: 0.0,
            battery_noise: 0.0,
        }
    }

    #[test]
    fn the_feed_holds_its_picture_between_refreshes_and_after_a_flip_refreshes_at_once() {
        let look = Look::new(&engine_render_api::LookConfig::fallback()).unwrap();
        let ship: tcs_sim::ship::ShipConfig = load("ship.ron");
        let seas = tcs_sim::sea::SeaStates::new(&load("sea_states.ron")).unwrap();
        let sea = seas.initial();
        let scene = LookTest::new(
            LookTestConfig::default(),
            &look,
            &ship.layout,
            &Default::default(),
        );
        let cameras: CamerasConfig = load("cameras.ron");
        let mut feed = Feed::new(load("ui.ron"), load("feed.ron"), &look);
        let pose = GlobalTransform::default();
        let frame = |feed: &mut Feed, f: CameraFeed, t: f64| {
            let mut s = RenderSnapshot::default();
            feed.extract(&f, &cameras, &scene, &pose, (1.0, t), sea, 500.0, &mut s);
            s.camera
        };
        // The deck camera is sweeping 2 s in: each fresh picture sees it
        // turned a little further.
        let period = 1.0 / f64::from(cameras.feed_fps);
        let first = frame(&mut feed, on(0), 2.0);
        let held = frame(&mut feed, on(0), 2.0 + period * 0.5);
        assert_eq!(held, first, "held between refreshes");
        let fresh = frame(&mut feed, on(0), 2.0 + period * 1.1);
        assert_ne!(fresh.rotation, first.rotation, "a new picture");
        let flipped = frame(&mut feed, on(1), 2.0 + period * 1.2);
        let hold = Vec3::from(cameras.cameras[1].position);
        assert!(
            (flipped.world_position.as_vec3() - hold).length() < cameras.feed_lens_offset + 0.01,
            "straight to the hold camera: {:?}",
            flipped.world_position
        );
    }

    #[test]
    fn static_adds_up_from_normal_flip_and_battery_and_never_passes_the_cap() {
        let config: FeedConfig = load("feed.ron");
        let colors = [1, 2, 3, 4];
        let normal = config.vhs(colors, 0.0, 0.0, 1.0);
        assert!((normal.snow - config.snow).abs() < 1e-6);
        assert_eq!(normal.band_shift, config.band_shift);
        let flip = config.vhs(colors, 1.0, 0.0, 1.0);
        assert!((flip.snow - (config.snow + config.flip_snow)).abs() < 1e-6);
        assert_eq!(flip.band_shift, config.band_shift + config.flip_band_shift);
        let half = config.vhs(colors, 0.5, 0.0, 1.0);
        assert!(half.snow > normal.snow && half.snow < flip.snow);
        let worst = config.vhs(colors, 1.0, 1.0, 1.0);
        assert!(worst.snow <= config.max_snow + 1e-6, "{}", worst.snow);
        // The band rolls upward over band_seconds, and the snow changes
        // static_fps times a second.
        let a = config.vhs(colors, 0.0, 0.0, 0.0);
        let b = config.vhs(colors, 0.0, 0.0, f64::from(config.band_seconds) * 0.25);
        assert!(
            b.band_top < a.band_top,
            "rolls up: {} then {}",
            a.band_top,
            b.band_top
        );
        let next = config.vhs(colors, 0.0, 0.0, 1.0 / f64::from(config.static_fps));
        assert_ne!(next.seed, a.seed);
    }

    #[test]
    fn the_overlay_names_the_camera_and_the_controls_for_the_device() {
        let look = Look::new(&engine_render_api::LookConfig::fallback()).unwrap();
        let ui: UiConfig = load("ui.ron");
        let cameras: CamerasConfig = load("cameras.ron");
        let bindings = CameraBindings::new(&load("controls.ron"));
        let feed = Feed::new(ui.clone(), load("feed.ron"), &look);
        let texts = |f: CameraFeed, device| {
            let mut s = RenderSnapshot::default();
            feed.draw(&f, &cameras, &bindings, device, 0.2, &mut s);
            s.ui.items()
                .iter()
                .filter(|i| matches!(i, engine_render_api::UiItem::Text { .. }))
                .map(|i| s.ui.text_of(i).to_owned())
                .collect::<Vec<_>>()
        };
        let keyboard = texts(on(1), InputDevice::KeyboardMouse);
        let name = &cameras.cameras[1].name;
        assert!(
            keyboard.contains(&format!("{} 2 - {name}", ui.feed_camera)),
            "{keyboard:?}"
        );
        assert!(keyboard.contains(&format!("{}  {}", ui.mouse_left, ui.feed_next)));
        assert!(keyboard.contains(&format!("{}  {}", ui.mouse_right, ui.feed_previous)));
        assert!(keyboard.contains(&format!("{}  {}", ui.move_keys, ui.feed_leave)));
        let pad = texts(
            on(1),
            InputDevice::Gamepad(engine_platform::labels::GamepadStyle::Xbox),
        );
        assert!(pad.contains(&format!("RB  {}", ui.feed_next)), "{pad:?}");
        assert!(pad.contains(&format!("{}  {}", ui.move_stick, ui.feed_leave)));
        let booting = texts(
            CameraFeed {
                power: Power::Booting,
                ..on(0)
            },
            InputDevice::KeyboardMouse,
        );
        assert_eq!(
            booting,
            [
                ui.feed_starting.clone(),
                format!("{}  {}", ui.move_keys, ui.feed_leave)
            ],
            "booting: the card and only stepping away"
        );
        for words in keyboard.iter().chain(&pad) {
            assert!(
                words.chars().all(engine_render_api::font::has_glyph),
                "{words}"
            );
        }
    }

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
