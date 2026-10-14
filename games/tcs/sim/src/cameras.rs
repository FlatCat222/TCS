//! The ship's cameras (GDD 6.3, D-083): a station on the electrical deck
//! that boots, then shows one camera at a time fullscreen while its battery
//! lasts. The boiler charges the battery while the system is off. Each flip
//! starts in heavy static; a low battery adds more until it shuts off, and a
//! flat battery won't boot again until it has charged back up a way.
//!
//! The cameras themselves pan on their own, like a fan, as a pure function
//! of sim time, so every viewer sees the same thing and snapshots need no
//! extra state.

use bevy_reflect::Reflect;
use engine_core::math::Vec3;
use engine_ecs::Entity;
use serde::{Deserialize, Serialize};

/// The camera system's tunables (`config/cameras.ron`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CamerasConfig {
    /// The station's console: its floor center, ship space (x, y, z), and
    /// its size (x, y, z), meters. It is solid; players reach for the middle
    /// of its top to switch it on.
    pub station: (f32, f32, f32),
    pub station_size: (f32, f32, f32),
    /// The electrical panel: its center, ship space, and its size. It hangs
    /// on a wall (not solid).
    pub panel: (f32, f32, f32),
    pub panel_size: (f32, f32, f32),
    /// Seconds of holding interact to switch it on.
    pub start_seconds: f32,
    /// Seconds from switching on to the first picture.
    pub boot_seconds: f32,
    /// A full battery lasts this many seconds of viewing.
    pub battery_seconds: f32,
    /// From empty to full while switched off, with the boiler running
    /// normally, seconds.
    pub recharge_seconds: f32,
    /// After running flat, it won't boot again until the battery is back to
    /// this share (0 to 1).
    pub reboot_charge: f32,
    /// Below this share of charge, static grows until the battery is empty.
    pub low_charge: f32,
    /// Each flip (and the first picture) starts in heavy static that clears
    /// over this many seconds.
    pub flip_static_seconds: f32,
    /// How fast the battery charges, as a share of the normal rate, while
    /// the boiler has a problem, and while its steam is vented.
    pub boiler_fault_charge: f32,
    pub boiler_vented_charge: f32,
    /// Movement input this strong (0 to 1) while watching steps away from
    /// the feed, powering the system down.
    pub step_away: f32,
    /// Seconds of "NO SIGNAL" when the electrics are damaged mid-watch.
    pub no_signal_seconds: f32,
    /// Seconds of holding interact at the panel to repair the electrics.
    pub repair_seconds: f32,
    /// The boiler venting (an ignored problem) trips the electrics.
    pub vent_trips_electrics: bool,
    /// The nav point (`ship.ron`) skeletons stand at to smash the panel.
    pub panel_nav_point: String,
    /// The panel's warning lamp blinks this many times a second while the
    /// electrics are damaged (presentation only).
    pub panel_lamp_blink_hz: f32,
    /// Presentation only (the sim ignores them): how many times a second
    /// the feed's picture changes (it holds in between, like cheap video),
    /// and how far in front of its lens the feed is seen from, meters (so
    /// the camera's own box stays out of the picture).
    pub feed_fps: f32,
    pub feed_lens_offset: f32,
    /// The cameras, in the order the feed flips through them.
    pub cameras: Vec<CameraConfig>,
}

impl Default for CamerasConfig {
    fn default() -> Self {
        Self {
            station: (-4.3, 2.0, 13.0),
            station_size: (0.6, 1.0, 1.2),
            panel: (4.55, 3.4, 13.0),
            panel_size: (0.1, 0.9, 0.7),
            start_seconds: 0.5,
            boot_seconds: 3.0,
            battery_seconds: 120.0,
            recharge_seconds: 160.0,
            reboot_charge: 0.3,
            low_charge: 0.2,
            flip_static_seconds: 1.0,
            boiler_fault_charge: 0.5,
            boiler_vented_charge: 0.0,
            step_away: 0.5,
            no_signal_seconds: 1.0,
            repair_seconds: 4.0,
            vent_trips_electrics: true,
            panel_nav_point: "cabin_panel".into(),
            panel_lamp_blink_hz: 2.0,
            feed_fps: 12.0,
            feed_lens_offset: 0.25,
            cameras: Vec::new(),
        }
    }
}

/// One camera on the ship.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CameraConfig {
    /// Shown on the feed ("DECK", "HOLD").
    pub name: String,
    /// The lens, ship space (x, y, z).
    pub position: (f32, f32, f32),
    /// Where it looks at the middle of its sweep, degrees: yaw turns left
    /// from the bow (as players look), pitch looks up.
    pub yaw_degrees: f32,
    pub pitch_degrees: f32,
    /// The whole sweep, side to side, degrees. 0 holds still.
    pub pan_degrees: f32,
    /// Seconds to sweep from one side to the other.
    pub sweep_seconds: f32,
    /// Seconds it rests at each side.
    pub dwell_seconds: f32,
    /// Where in its sweep it is at time 0, seconds (so the cameras don't
    /// all turn together).
    pub offset_seconds: f32,
    /// Vertical field of view, degrees (presentation only: the sim ignores
    /// it).
    pub fov_degrees: f32,
    /// Stands on a post rising from a floor at this height, ship space
    /// (presentation only); none hangs on a wall or the mast.
    pub post_from: Option<f32>,
}

impl Default for CameraConfig {
    fn default() -> Self {
        Self {
            name: String::new(),
            position: (0.0, 0.0, 0.0),
            yaw_degrees: 0.0,
            pitch_degrees: 0.0,
            pan_degrees: 0.0,
            sweep_seconds: 3.0,
            dwell_seconds: 1.75,
            offset_seconds: 0.0,
            fov_degrees: 60.0,
            post_from: None,
        }
    }
}

impl CamerasConfig {
    /// Where players reach for to switch it on: the middle of the console's
    /// top, ship space.
    pub fn console_top(&self) -> Vec3 {
        Vec3::from(self.station) + Vec3::Y * self.station_size.1
    }
}

impl CameraConfig {
    /// How far the camera has turned from the middle of its sweep at sim
    /// time `t`, radians (positive turns left). It rests at one side, sweeps
    /// across (easing in and out, like a fan), rests, and sweeps back.
    pub fn pan(&self, t: f64) -> f32 {
        let sweep = f64::from(self.sweep_seconds.max(0.0));
        let dwell = f64::from(self.dwell_seconds.max(0.0));
        let period = 2.0 * (sweep + dwell);
        if self.pan_degrees <= 0.0 || period <= 0.0 {
            return 0.0;
        }
        let half = self.pan_degrees.to_radians() * 0.5;
        let p = (t + f64::from(self.offset_seconds)).rem_euclid(period);
        let across = |s: f64| {
            let s = if sweep > 0.0 { (s / sweep) as f32 } else { 1.0 };
            let s = s.clamp(0.0, 1.0);
            s * s * (3.0 - 2.0 * s)
        };
        if p < dwell {
            -half
        } else if p < dwell + sweep {
            -half + 2.0 * half * across(p - dwell)
        } else if p < 2.0 * dwell + sweep {
            half
        } else {
            half - 2.0 * half * across(p - 2.0 * dwell - sweep)
        }
    }

    /// Where it looks at sim time `t`: (yaw, pitch), radians, ship space.
    pub fn look(&self, t: f64) -> (f32, f32) {
        (
            self.yaw_degrees.to_radians() + self.pan(t),
            self.pitch_degrees.to_radians(),
        )
    }

    pub fn position(&self) -> Vec3 {
        Vec3::from(self.position)
    }
}

/// The electrical panel (on its own entity, in the cabin): skeletons smash
/// it, and players repair the electrics at it (D-088). The damage itself is
/// [`CameraSystem::damaged`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct ElectricalPanel;

/// Whether the system is off, booting, or showing a feed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Reflect)]
pub enum Power {
    #[default]
    Off,
    Booting,
    On,
    /// The electrics were damaged while someone watched: "NO SIGNAL" for a
    /// moment, then off.
    NoSignal,
}

/// The camera system's state (sim state, on the station's entity).
#[derive(Debug, Clone, Copy, PartialEq, Reflect)]
pub struct CameraSystem {
    pub power: Power,
    /// The player at the station while it boots or shows a feed.
    pub viewer: Option<Entity>,
    /// The battery, 0 (empty) to 1 (full).
    pub charge: f32,
    /// It ran flat and hasn't charged back to the reboot share yet.
    pub flat: bool,
    /// Seconds left booting.
    pub boot_left: f32,
    /// The camera on the feed (index into the config's cameras).
    pub selected: u8,
    /// Seconds left of the heavy static after a flip.
    pub flip_static: f32,
    /// The viewer's flip input last tick (flips happen on presses).
    pub flip_was: i8,
    /// The electrics are damaged: no cameras and no charging until
    /// repaired at the panel.
    pub damaged: bool,
    /// Seconds left of "NO SIGNAL".
    pub no_signal_left: f32,
}

impl Default for CameraSystem {
    fn default() -> Self {
        Self {
            power: Power::Off,
            viewer: None,
            charge: 1.0,
            flat: false,
            boot_left: 0.0,
            selected: 0,
            flip_static: 0.0,
            flip_was: 0,
            damaged: false,
            no_signal_left: 0.0,
        }
    }
}

/// What the viewer at the station is doing this tick.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ViewerInput {
    /// Held flip input: -1 back, +1 on, 0 neither.
    pub flip: i8,
    /// They stepped away (or were knocked away) from the station.
    pub leave: bool,
}

impl CameraSystem {
    /// Whether a player can switch it on now.
    pub fn can_start(&self) -> bool {
        self.power == Power::Off && !self.flat && !self.damaged
    }

    /// Switched on by `viewer`: it boots, then shows the camera it showed
    /// last.
    pub fn start(&mut self, viewer: Entity, config: &CamerasConfig) {
        self.power = Power::Booting;
        self.viewer = Some(viewer);
        self.boot_left = config.boot_seconds.max(0.0);
        self.flip_static = 0.0;
        self.flip_was = 0;
    }

    /// Off: the viewer is free to go. It boots again from the start next
    /// time.
    pub fn power_down(&mut self) {
        self.power = Power::Off;
        self.viewer = None;
        self.boot_left = 0.0;
        self.flip_static = 0.0;
        self.no_signal_left = 0.0;
    }

    /// One tick. `charge_rate` is the share of the normal charging rate the
    /// boiler gives right now; `viewer` is the viewer's input (ignored while
    /// off). Returns true if the battery just ran flat.
    pub fn step(
        &mut self,
        config: &CamerasConfig,
        viewer: ViewerInput,
        charge_rate: f32,
        cameras: usize,
        dt: f32,
    ) -> bool {
        if self.power != Power::Off && viewer.leave {
            self.power_down();
        }
        match self.power {
            Power::Off => {
                // Damaged electrics don't charge.
                let charge_rate = if self.damaged { 0.0 } else { charge_rate };
                let rate = charge_rate.max(0.0) / config.recharge_seconds.max(0.1);
                self.charge = (self.charge + rate * dt).min(1.0);
                if self.flat && self.charge >= config.reboot_charge {
                    self.flat = false;
                }
                false
            }
            Power::Booting => {
                self.flip_was = viewer.flip;
                self.boot_left -= dt;
                if self.boot_left <= 0.0 {
                    self.boot_left = 0.0;
                    self.power = Power::On;
                    // The first picture comes up through static too.
                    self.flip_static = config.flip_static_seconds.max(0.0);
                }
                false
            }
            Power::On => {
                let pressed = viewer.flip != 0 && viewer.flip != self.flip_was;
                self.flip_was = viewer.flip;
                if pressed && cameras > 0 {
                    let n = cameras as i32;
                    self.selected =
                        (i32::from(self.selected) + i32::from(viewer.flip)).rem_euclid(n) as u8;
                    self.flip_static = config.flip_static_seconds.max(0.0);
                } else {
                    self.flip_static = (self.flip_static - dt).max(0.0);
                }
                self.charge -= dt / config.battery_seconds.max(0.1);
                if self.charge <= 0.0 {
                    self.charge = 0.0;
                    self.flat = true;
                    self.power_down();
                    return true;
                }
                false
            }
            Power::NoSignal => {
                self.no_signal_left -= dt;
                if self.no_signal_left <= 0.0 {
                    self.power_down();
                }
                false
            }
        }
    }

    /// The electrics are damaged (a skeleton, the boiler venting). Anyone
    /// watching gets "NO SIGNAL" for `no_signal_seconds`, then it is off; it
    /// won't boot or charge until repaired.
    pub fn damage(&mut self, config: &CamerasConfig) {
        self.damaged = true;
        match self.power {
            Power::Booting | Power::On => {
                self.power = Power::NoSignal;
                self.no_signal_left = config.no_signal_seconds.max(0.0);
                self.flip_static = 0.0;
            }
            Power::Off | Power::NoSignal => {}
        }
    }

    /// Repaired at the panel.
    pub fn repair(&mut self) {
        self.damaged = false;
    }

    /// How far booting has got, 0 to 1 (1 once on).
    pub fn boot_fraction(&self, config: &CamerasConfig) -> f32 {
        match self.power {
            Power::Off | Power::NoSignal => 0.0,
            Power::On => 1.0,
            Power::Booting => {
                1.0 - (self.boot_left / config.boot_seconds.max(0.01)).clamp(0.0, 1.0)
            }
        }
    }

    /// The heavy static after a flip, 1 just after it fading to 0.
    pub fn flip_noise(&self, config: &CamerasConfig) -> f32 {
        if config.flip_static_seconds <= 0.0 {
            return 0.0;
        }
        (self.flip_static / config.flip_static_seconds).clamp(0.0, 1.0)
    }

    /// The static of a low battery: 0 above `low_charge`, rising to 1 as
    /// the battery empties.
    pub fn battery_noise(&self, config: &CamerasConfig) -> f32 {
        if config.low_charge <= 0.0 || self.charge >= config.low_charge {
            return 0.0;
        }
        1.0 - (self.charge / config.low_charge).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> CamerasConfig {
        CamerasConfig {
            cameras: vec![
                CameraConfig {
                    name: "A".into(),
                    pan_degrees: 60.0,
                    ..CameraConfig::default()
                },
                CameraConfig {
                    name: "B".into(),
                    ..CameraConfig::default()
                },
                CameraConfig {
                    name: "C".into(),
                    ..CameraConfig::default()
                },
            ],
            ..CamerasConfig::default()
        }
    }

    fn viewer() -> Entity {
        Entity::from_raw(4, 0)
    }

    /// Steps for `seconds` at `hz` with the same input every tick. Returns
    /// the time it ran flat, if it did.
    fn run(
        s: &mut CameraSystem,
        c: &CamerasConfig,
        input: ViewerInput,
        rate: f32,
        seconds: f32,
        hz: f32,
    ) -> Option<f32> {
        let mut flat_at = None;
        for i in 1..=(seconds * hz).round() as usize {
            if s.step(c, input, rate, c.cameras.len(), 1.0 / hz) && flat_at.is_none() {
                flat_at = Some(i as f32 / hz);
            }
        }
        flat_at
    }

    #[test]
    fn boots_then_lasts_the_battery_at_30_and_60_hz() {
        let c = config();
        for hz in [30.0f32, 60.0] {
            let mut s = CameraSystem::default();
            assert!(s.can_start());
            s.start(viewer(), &c);
            run(
                &mut s,
                &c,
                ViewerInput::default(),
                1.0,
                c.boot_seconds - 0.1,
                hz,
            );
            assert_eq!(s.power, Power::Booting, "{hz} Hz");
            run(&mut s, &c, ViewerInput::default(), 1.0, 0.2, hz);
            assert_eq!(s.power, Power::On, "{hz} Hz");
            assert!((s.charge - 1.0).abs() < 1e-3, "no drain while booting");
            let flat_at = run(&mut s, &c, ViewerInput::default(), 1.0, 200.0, hz).unwrap();
            let expected = c.battery_seconds - 0.1;
            assert!(
                (flat_at - expected).abs() <= 1.5 / hz + 0.05,
                "flat after {flat_at} s at {hz} Hz"
            );
            assert_eq!(s.power, Power::Off);
            assert_eq!(s.viewer, None);
        }
    }

    #[test]
    fn a_flat_battery_wont_boot_until_it_recharges_to_the_reboot_share() {
        let c = config();
        let mut s = CameraSystem {
            charge: 0.01,
            ..CameraSystem::default()
        };
        s.start(viewer(), &c);
        run(
            &mut s,
            &c,
            ViewerInput::default(),
            1.0,
            c.boot_seconds + 5.0,
            60.0,
        );
        assert!(s.flat);
        assert!(!s.can_start());
        // (It has been charging since it ran flat; start the count from empty.)
        s.charge = 0.0;
        // Charging takes recharge_seconds from empty to full: the reboot
        // share comes after that share of it.
        let needed = c.reboot_charge * c.recharge_seconds;
        run(&mut s, &c, ViewerInput::default(), 1.0, needed - 1.0, 60.0);
        assert!(!s.can_start(), "at {}", s.charge);
        run(&mut s, &c, ViewerInput::default(), 1.0, 1.5, 60.0);
        assert!(s.can_start(), "at {}", s.charge);
    }

    #[test]
    fn switching_off_early_can_boot_again_at_any_charge() {
        let c = config();
        let mut s = CameraSystem {
            charge: 0.1,
            ..CameraSystem::default()
        };
        s.start(viewer(), &c);
        let leave = ViewerInput {
            leave: true,
            ..ViewerInput::default()
        };
        run(&mut s, &c, leave, 1.0, 0.1, 60.0);
        assert_eq!(s.power, Power::Off);
        assert!(s.can_start(), "only a flat battery has to recharge first");
    }

    #[test]
    fn the_boiler_sets_how_fast_it_charges() {
        let c = config();
        let charged = |rate: f32| {
            let mut s = CameraSystem {
                charge: 0.0,
                ..CameraSystem::default()
            };
            run(&mut s, &c, ViewerInput::default(), rate, 60.0, 60.0);
            s.charge
        };
        let normal = charged(1.0);
        assert!((normal - 60.0 / c.recharge_seconds).abs() < 1e-3);
        assert!((charged(c.boiler_fault_charge) - normal * c.boiler_fault_charge).abs() < 1e-3);
        assert_eq!(charged(0.0), 0.0);
    }

    #[test]
    fn flips_on_presses_with_static_that_clears() {
        let c = config();
        let mut s = CameraSystem::default();
        s.start(viewer(), &c);
        run(
            &mut s,
            &c,
            ViewerInput::default(),
            1.0,
            c.boot_seconds + 3.0,
            60.0,
        );
        assert_eq!(s.flip_noise(&c), 0.0, "cleared after the first picture");
        let next = ViewerInput {
            flip: 1,
            ..ViewerInput::default()
        };
        // Holding the button flips once.
        run(&mut s, &c, next, 1.0, 0.5, 60.0);
        assert_eq!(s.selected, 1);
        run(&mut s, &c, ViewerInput::default(), 1.0, 0.1, 60.0);
        let back = ViewerInput {
            flip: -1,
            ..ViewerInput::default()
        };
        run(&mut s, &c, back, 1.0, 0.1, 60.0);
        run(&mut s, &c, ViewerInput::default(), 1.0, 0.1, 60.0);
        // (One tick of the press, so the fade is measured from its start.)
        run(&mut s, &c, back, 1.0, 1.0 / 60.0, 60.0);
        assert_eq!(s.selected, 2, "wraps around");
        assert!(s.flip_noise(&c) > 0.95);
        run(
            &mut s,
            &c,
            ViewerInput::default(),
            1.0,
            c.flip_static_seconds * 0.5,
            60.0,
        );
        assert!((s.flip_noise(&c) - 0.5).abs() < 0.08);
        run(
            &mut s,
            &c,
            ViewerInput::default(),
            1.0,
            c.flip_static_seconds,
            60.0,
        );
        assert_eq!(s.flip_noise(&c), 0.0);
    }

    #[test]
    fn damage_mid_watch_shows_no_signal_for_its_time_at_30_and_60_hz() {
        let c = config();
        for hz in [30.0f32, 60.0] {
            let mut s = CameraSystem::default();
            s.start(viewer(), &c);
            run(
                &mut s,
                &c,
                ViewerInput::default(),
                1.0,
                c.boot_seconds + 1.0,
                hz,
            );
            s.damage(&c);
            assert_eq!(s.power, Power::NoSignal);
            assert_eq!(s.viewer, Some(viewer()), "still at the console");
            run(
                &mut s,
                &c,
                ViewerInput::default(),
                1.0,
                c.no_signal_seconds - 0.1,
                hz,
            );
            assert_eq!(s.power, Power::NoSignal, "{hz} Hz");
            run(&mut s, &c, ViewerInput::default(), 1.0, 0.2, hz);
            assert_eq!(s.power, Power::Off, "{hz} Hz");
            assert!(!s.can_start(), "damaged");
            let charge = s.charge;
            run(&mut s, &c, ViewerInput::default(), 1.0, 30.0, hz);
            assert_eq!(s.charge, charge, "no charging while damaged");
            s.repair();
            assert!(s.can_start());
        }
        // Damage while off: nothing to cut, but it still won't start.
        let mut s = CameraSystem::default();
        s.damage(&c);
        assert_eq!(s.power, Power::Off);
        assert!(!s.can_start());
    }

    #[test]
    fn static_grows_as_the_battery_runs_low() {
        let c = config();
        let at = |charge: f32| {
            CameraSystem {
                charge,
                ..CameraSystem::default()
            }
            .battery_noise(&c)
        };
        assert_eq!(at(1.0), 0.0);
        assert_eq!(at(c.low_charge), 0.0);
        assert!((at(c.low_charge * 0.5) - 0.5).abs() < 1e-5);
        assert_eq!(at(0.0), 1.0);
    }

    #[test]
    fn cameras_rest_at_each_side_and_sweep_between() {
        let cam = CameraConfig {
            pan_degrees: 60.0,
            sweep_seconds: 3.0,
            dwell_seconds: 2.0,
            ..CameraConfig::default()
        };
        let half = 30f32.to_radians();
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(near(cam.pan(0.5), -half), "resting at one side");
        assert!(near(cam.pan(1.9), -half));
        assert!(near(cam.pan(3.5), 0.0), "middle of the sweep");
        assert!(near(cam.pan(5.5), half), "resting at the other side");
        assert!(near(cam.pan(8.5), 0.0), "sweeping back");
        assert!(near(cam.pan(10.5), -half), "a full cycle is 10 s");
        let fixed = CameraConfig::default();
        assert_eq!(fixed.pan(4.0), 0.0);
    }
}
