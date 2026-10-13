//! The client side of the player: devices become look angles and plain-data
//! `PlayerCommand`s for the sim (handoff section 16). The sim never reads a
//! device.
//!
//! Mouse look is applied per rendered frame, as motion arrives (D-023), so
//! the view responds at once; the angles ride along in each tick's command.
//! Gamepad look and movement are read per tick.

use bevy_reflect::Reflect;
use engine_core::math::Vec2;
use engine_platform::{GamepadAxis, GamepadButton, InputState, KeyCode, MouseButton};
use serde::{Deserialize, Serialize};
use tcs_sim::player::PlayerCommand;

/// `config/view.ron`: how the player looks around and sees. Also a component
/// in the scene world ("view"), so the inspector can tune it live.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Reflect)]
#[serde(default, deny_unknown_fields)]
pub struct ViewConfig {
    /// Degrees turned per pixel of mouse motion.
    pub mouse_degrees_per_pixel: f32,
    pub invert_mouse_y: bool,
    /// Degrees per second at full right-stick tilt.
    pub gamepad_look_degrees_per_sec: f32,
    /// Stick tilt below this (0 to 1) counts as centered.
    pub stick_deadzone: f32,
    /// Eye height above the feet, meters.
    pub eye_height: f32,
    pub fov_degrees: f32,
    /// How far the camera can see at all, meters (beyond the fog).
    pub view_distance: f32,
    /// How much of the ship's pitch and roll the view follows, 0 (stays
    /// level with the horizon) to 1 (locked to the deck), before comfort.
    pub camera_tilt: f32,
    /// Motion comfort, 0 (no ship motion effects) to 1 (full), GDD 19: scales
    /// the camera's tilt with the ship, head bob, and stumbles.
    pub comfort: f32,
    /// Head bob while walking: up-and-down travel in meters, and meters
    /// walked per full bob (two steps). Scaled by comfort.
    pub bob_height: f32,
    pub bob_stride: f32,
}

impl Default for ViewConfig {
    fn default() -> Self {
        Self {
            mouse_degrees_per_pixel: 0.12,
            invert_mouse_y: false,
            gamepad_look_degrees_per_sec: 150.0,
            stick_deadzone: 0.15,
            eye_height: 1.6,
            fov_degrees: 75.0,
            view_distance: 3000.0,
            camera_tilt: 0.5,
            comfort: 1.0,
            bob_height: 0.04,
            bob_stride: 1.5,
        }
    }
}

/// Head bob (client presentation, never sim state): a phase that advances
/// with distance walked on the deck.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Bob {
    /// Radians; one full turn per stride.
    phase: f32,
    previous_phase: f32,
    /// How strongly to bob, 0 to 1: full when walking on the deck, none when
    /// standing, climbing, or falling.
    amount: f32,
    previous_amount: f32,
}

impl Bob {
    /// Advances by one tick in which the player moved `speed` m/s along the
    /// deck. `walking` is false on ladders and in the air.
    pub fn tick(
        &mut self,
        speed: f32,
        walking: bool,
        walk_speed: f32,
        config: &ViewConfig,
        dt: f32,
    ) {
        self.previous_phase = self.phase;
        self.previous_amount = self.amount;
        let stride = config.bob_stride.max(0.1);
        self.phase += speed * dt / stride * std::f32::consts::TAU;
        // Keep the phase small; the previous phase moves with it.
        if self.phase > std::f32::consts::TAU {
            self.phase -= std::f32::consts::TAU;
            self.previous_phase -= std::f32::consts::TAU;
        }
        self.amount = if walking {
            (speed / walk_speed.max(0.1)).min(1.0)
        } else {
            0.0
        };
    }

    /// Height offset in meters, `alpha` of the way from the previous tick,
    /// scaled by comfort. Two bumps per stride, one per step, always up from
    /// the resting eye height.
    pub fn offset(&self, alpha: f32, config: &ViewConfig) -> f32 {
        let phase = self.previous_phase + (self.phase - self.previous_phase) * alpha;
        let amount = self.previous_amount + (self.amount - self.previous_amount) * alpha;
        let step = phase.sin().abs();
        step * amount * config.bob_height * config.comfort.clamp(0.0, 1.0)
    }
}

/// Where the player looks, in ship space (radians): yaw turns left from the
/// bow, pitch looks up. Client state, sent to the sim in every command.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Look {
    pub yaw: f32,
    pub pitch: f32,
}

/// Furthest up or down the player can look, radians (just under 90°).
const PITCH_LIMIT: f32 = 1.55;

impl Look {
    pub fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw = (self.yaw + yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + pitch).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Mouse motion of `delta` pixels.
    pub fn mouse(&mut self, delta: Vec2, config: &ViewConfig) {
        let k = config.mouse_degrees_per_pixel.to_radians();
        let y = if config.invert_mouse_y {
            delta.y
        } else {
            -delta.y
        };
        self.turn(-delta.x * k, y * k);
    }

    /// One tick of right-stick look.
    pub fn gamepad(&mut self, input: &InputState, config: &ViewConfig, dt: f32) {
        let stick = deadzone(
            Vec2::new(
                input.gamepad_axis(GamepadAxis::RightStickX),
                input.gamepad_axis(GamepadAxis::RightStickY),
            ),
            config.stick_deadzone,
        );
        let k = config.gamepad_look_degrees_per_sec.to_radians() * dt;
        self.turn(-stick.x * k, stick.y * k);
    }
}

/// Removes small stick tilt and rescales the rest to 0..1.
fn deadzone(stick: Vec2, zone: f32) -> Vec2 {
    let length = stick.length();
    if length <= zone {
        return Vec2::ZERO;
    }
    stick / length * ((length - zone) / (1.0 - zone).max(1e-3)).min(1.0)
}

/// The command for the next tick: WASD or the left stick, Shift or the left
/// stick click to run, the interact binding (`config/controls.ron`) held to work
/// on what the player faces, the current look, and the weapon buttons (the
/// left mouse button fires only while the mouse is `captured`, so the click
/// that captures it doesn't shoot). At the camera console, the left and
/// right mouse buttons (or the pad buttons in `cameras`) flip to the next and
/// previous camera.
pub fn player_command(
    input: &InputState,
    look: Look,
    config: &ViewConfig,
    tick: u64,
    bindings: crate::prompt::Bindings<'_>,
    captured: bool,
) -> PlayerCommand {
    let crate::prompt::Bindings {
        interact,
        weapons,
        cameras,
    } = bindings;
    let key = |k: KeyCode| if input.key_down(k) { 1.0 } else { 0.0 };
    let keys = Vec2::new(
        key(KeyCode::KeyD) - key(KeyCode::KeyA),
        key(KeyCode::KeyW) - key(KeyCode::KeyS),
    );
    let stick = deadzone(
        Vec2::new(
            input.gamepad_axis(GamepadAxis::LeftStickX),
            input.gamepad_axis(GamepadAxis::LeftStickY),
        ),
        config.stick_deadzone,
    );
    PlayerCommand {
        player: 0,
        tick,
        movement: (keys + stick).clamp_length_max(1.0),
        run: input.key_down(KeyCode::ShiftLeft)
            || input.key_down(KeyCode::ShiftRight)
            || input.gamepad_down(GamepadButton::LeftThumb),
        yaw: look.yaw,
        pitch: look.pitch,
        interact: input.key_down(interact.key) || input.gamepad_down(interact.button),
        fire: (captured && input.mouse_down(MouseButton::Left))
            || input.gamepad_down(weapons.fire_button),
        reload: input.key_down(weapons.reload_key) || input.gamepad_down(weapons.reload_button),
        switch: input.key_down(weapons.switch_key) || input.gamepad_down(weapons.switch_button),
        holster: input.key_down(weapons.holster_key) || input.gamepad_down(weapons.holster_button),
        camera_flip: {
            let next = (captured && input.mouse_down(MouseButton::Left))
                || input.gamepad_down(cameras.next_button);
            let prev = (captured && input.mouse_down(MouseButton::Right))
                || input.gamepad_down(cameras.prev_button);
            i8::from(next) - i8::from(prev)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_right_turns_right_and_up_looks_up() {
        let config = ViewConfig::default();
        let mut look = Look::default();
        look.mouse(Vec2::new(10.0, -10.0), &config);
        let step = (10.0 * config.mouse_degrees_per_pixel).to_radians();
        // Turning right lowers yaw (yaw turns left), wrapped into 0..2pi.
        assert!(
            (look.yaw - (std::f32::consts::TAU - step)).abs() < 1e-5,
            "{look:?}"
        );
        assert!((look.pitch - step).abs() < 1e-5, "{look:?}");
    }

    #[test]
    fn pitch_stops_short_of_straight_up_and_down() {
        let mut look = Look::default();
        look.turn(0.0, 10.0);
        assert_eq!(look.pitch, PITCH_LIMIT);
        look.turn(0.0, -20.0);
        assert_eq!(look.pitch, -PITCH_LIMIT);
    }

    #[test]
    fn deadzone_hides_drift_and_keeps_full_tilt() {
        assert_eq!(deadzone(Vec2::new(0.1, 0.0), 0.15), Vec2::ZERO);
        let full = deadzone(Vec2::new(1.0, 0.0), 0.15);
        assert!((full.x - 1.0).abs() < 1e-6);
        let half = deadzone(Vec2::new(0.575, 0.0), 0.15);
        assert!((half.x - 0.5).abs() < 1e-3, "{half}");
    }

    #[test]
    fn bob_follows_walking_and_comfort() {
        let config = ViewConfig::default();
        let walk_speed = config.bob_stride; // one stride per second
        let mut bob = Bob::default();
        // A quarter second at full walking speed: a quarter stride, the
        // first step at its peak.
        bob.tick(walk_speed, true, walk_speed, &config, 0.25);
        let peak = bob.offset(1.0, &config);
        assert!((peak - config.bob_height).abs() < 1e-5, "{peak}");
        // Between the ticks, on the way up.
        let between = bob.offset(0.5, &config);
        assert!(between > 0.0 && between < peak, "{between}");
        // No comfort, no bob.
        let still = ViewConfig {
            comfort: 0.0,
            ..config
        };
        assert_eq!(bob.offset(1.0, &still), 0.0);
        // On a ladder (or in the air) the bob stops.
        bob.tick(walk_speed, false, walk_speed, &config, 0.25);
        assert_eq!(bob.offset(1.0, &config), 0.0);
    }

    #[test]
    fn shipped_view_config_is_valid() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/view.ron");
        let config: ViewConfig = engine_core::config::load_ron(&path).unwrap();
        assert_eq!(
            config,
            ViewConfig::default(),
            "defaults match the shipped file"
        );
    }
}
