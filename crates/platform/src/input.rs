//! Input events and the current input state.

use std::collections::HashSet;

use engine_core::math::Vec2;

use crate::labels::{GamepadStyle, InputDevice};

/// Physical key positions (layout-independent: `KeyW` is the key where W sits
/// on a US layout, so WASD works on AZERTY too).
pub use winit::keyboard::KeyCode;

pub use gilrs::{Axis as GamepadAxis, Button as GamepadButton};

/// Mouse buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
    Other(u16),
}

/// Identifies a connected gamepad for as long as it stays connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GamepadId(pub usize);

/// One discrete input event, already translated from the OS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputEvent {
    Key {
        code: KeyCode,
        pressed: bool,
        repeat: bool,
    },
    MouseButton {
        button: MouseButton,
        pressed: bool,
    },
    /// Raw mouse movement in device units, unaffected by cursor position or
    /// acceleration. Used for mouse look.
    MouseMotion {
        delta: Vec2,
    },
    /// Wheel movement in lines (positive is away from the user).
    MouseWheel {
        delta: Vec2,
    },
    /// A gamepad connected; `style` says which labels its buttons carry.
    GamepadConnected {
        id: GamepadId,
        style: GamepadStyle,
    },
    GamepadDisconnected {
        id: GamepadId,
    },
    GamepadButton {
        id: GamepadId,
        button: GamepadButton,
        pressed: bool,
    },
    GamepadAxis {
        id: GamepadId,
        axis: GamepadAxis,
        value: f32,
    },
    /// The window gained or lost keyboard focus.
    Focus {
        focused: bool,
    },
}

/// What is held down right now, plus per-frame accumulated motion.
///
/// The platform updates this from every [`InputEvent`]. Call
/// [`InputState::end_frame`] once per frame after the game has read it.
#[derive(Debug, Default)]
pub struct InputState {
    keys: HashSet<KeyCode>,
    mouse_buttons: HashSet<MouseButton>,
    gamepad_buttons: HashSet<(GamepadId, GamepadButton)>,
    gamepad_axes: Vec<(GamepadId, GamepadAxis, f32)>,
    mouse_delta: Vec2,
    wheel_delta: Vec2,
    /// Each connected gamepad'"'"'s button labels.
    gamepad_styles: Vec<(GamepadId, GamepadStyle)>,
    last_device: InputDevice,
}

impl InputState {
    pub fn apply(&mut self, event: &InputEvent) {
        self.note_device(event);
        match *event {
            InputEvent::Key { code, pressed, .. } => set(&mut self.keys, code, pressed),
            InputEvent::MouseButton { button, pressed } => {
                set(&mut self.mouse_buttons, button, pressed);
            }
            InputEvent::MouseMotion { delta } => self.mouse_delta += delta,
            InputEvent::MouseWheel { delta } => self.wheel_delta += delta,
            InputEvent::GamepadButton {
                id,
                button,
                pressed,
            } => {
                set(&mut self.gamepad_buttons, (id, button), pressed);
            }
            InputEvent::GamepadAxis { id, axis, value } => {
                match self
                    .gamepad_axes
                    .iter_mut()
                    .find(|(i, a, _)| *i == id && *a == axis)
                {
                    Some(entry) => entry.2 = value,
                    None => self.gamepad_axes.push((id, axis, value)),
                }
            }
            InputEvent::GamepadConnected { id, style } => {
                self.gamepad_styles.retain(|(i, _)| *i != id);
                self.gamepad_styles.push((id, style));
            }
            InputEvent::GamepadDisconnected { id } => {
                self.gamepad_buttons.retain(|(i, _)| *i != id);
                self.gamepad_axes.retain(|(i, _, _)| *i != id);
                self.gamepad_styles.retain(|(i, _)| *i != id);
            }
            // Losing focus means we will miss key-up events; release everything
            // so no key stays stuck down.
            InputEvent::Focus { focused: false } => {
                self.keys.clear();
                self.mouse_buttons.clear();
            }
            InputEvent::Focus { focused: true } => {}
        }
    }

    /// The device the player used last: prompts name its keys or buttons.
    pub fn last_device(&self) -> InputDevice {
        self.last_device
    }

    /// Switches the last device on deliberate input: a key, a click, mouse
    /// movement, a gamepad button, or a stick pushed well past its resting
    /// wobble.
    fn note_device(&mut self, event: &InputEvent) {
        const STICK_PUSHED: f32 = 0.5;
        let pad = |id: GamepadId| {
            let style = self
                .gamepad_styles
                .iter()
                .find(|(i, _)| *i == id)
                .map_or(GamepadStyle::default(), |(_, s)| *s);
            InputDevice::Gamepad(style)
        };
        match *event {
            InputEvent::Key { pressed: true, .. }
            | InputEvent::MouseButton { pressed: true, .. }
            | InputEvent::MouseMotion { .. } => self.last_device = InputDevice::KeyboardMouse,
            InputEvent::GamepadButton {
                id, pressed: true, ..
            } => self.last_device = pad(id),
            InputEvent::GamepadAxis { id, value, .. } if value.abs() > STICK_PUSHED => {
                self.last_device = pad(id);
            }
            _ => {}
        }
    }

    pub fn key_down(&self, code: KeyCode) -> bool {
        self.keys.contains(&code)
    }

    pub fn mouse_down(&self, button: MouseButton) -> bool {
        self.mouse_buttons.contains(&button)
    }

    /// Whether `button` is held on any connected gamepad.
    pub fn gamepad_down(&self, button: GamepadButton) -> bool {
        self.gamepad_buttons.iter().any(|(_, b)| *b == button)
    }

    /// The axis value with the largest magnitude across connected gamepads.
    pub fn gamepad_axis(&self, axis: GamepadAxis) -> f32 {
        self.gamepad_axes
            .iter()
            .filter(|(_, a, _)| *a == axis)
            .map(|(_, _, v)| *v)
            .fold(0.0, |best, v| if v.abs() > best.abs() { v } else { best })
    }

    /// Mouse motion accumulated since the last [`InputState::end_frame`].
    pub fn mouse_delta(&self) -> Vec2 {
        self.mouse_delta
    }

    /// Wheel motion accumulated since the last [`InputState::end_frame`].
    pub fn wheel_delta(&self) -> Vec2 {
        self.wheel_delta
    }

    /// Clears per-frame accumulators. Held keys and buttons persist.
    pub fn end_frame(&mut self) {
        self.mouse_delta = Vec2::ZERO;
        self.wheel_delta = Vec2::ZERO;
    }
}

fn set<T: Eq + std::hash::Hash>(held: &mut HashSet<T>, item: T, pressed: bool) {
    if pressed {
        held.insert(item);
    } else {
        held.remove(&item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, pressed: bool) -> InputEvent {
        InputEvent::Key {
            code,
            pressed,
            repeat: false,
        }
    }

    #[test]
    fn the_last_device_follows_deliberate_input() {
        use crate::labels::{GamepadStyle, InputDevice};
        let mut s = InputState::default();
        let pad = GamepadId(3);
        s.apply(&InputEvent::GamepadConnected {
            id: pad,
            style: GamepadStyle::PlayStation,
        });
        assert_eq!(s.last_device(), InputDevice::KeyboardMouse);
        s.apply(&InputEvent::GamepadAxis {
            id: pad,
            axis: GamepadAxis::LeftStickX,
            value: 0.1,
        });
        assert_eq!(s.last_device(), InputDevice::KeyboardMouse, "stick wobble");
        s.apply(&InputEvent::GamepadButton {
            id: pad,
            button: GamepadButton::West,
            pressed: true,
        });
        assert_eq!(
            s.last_device(),
            InputDevice::Gamepad(GamepadStyle::PlayStation)
        );
        s.apply(&key(KeyCode::KeyE, true));
        assert_eq!(s.last_device(), InputDevice::KeyboardMouse);
    }

    #[test]
    fn keys_track_press_and_release() {
        let mut s = InputState::default();
        s.apply(&key(KeyCode::KeyW, true));
        assert!(s.key_down(KeyCode::KeyW));
        s.apply(&key(KeyCode::KeyW, false));
        assert!(!s.key_down(KeyCode::KeyW));
    }

    #[test]
    fn mouse_delta_accumulates_until_end_frame() {
        let mut s = InputState::default();
        s.apply(&InputEvent::MouseMotion {
            delta: Vec2::new(2.0, 1.0),
        });
        s.apply(&InputEvent::MouseMotion {
            delta: Vec2::new(3.0, -1.0),
        });
        assert_eq!(s.mouse_delta(), Vec2::new(5.0, 0.0));
        s.end_frame();
        assert_eq!(s.mouse_delta(), Vec2::ZERO);
    }

    #[test]
    fn focus_loss_releases_held_keys() {
        let mut s = InputState::default();
        s.apply(&key(KeyCode::ShiftLeft, true));
        s.apply(&InputEvent::Focus { focused: false });
        assert!(!s.key_down(KeyCode::ShiftLeft));
    }

    #[test]
    fn gamepad_axis_picks_largest_magnitude_and_clears_on_disconnect() {
        let mut s = InputState::default();
        let (a, b) = (GamepadId(0), GamepadId(1));
        let axis = GamepadAxis::LeftStickX;
        s.apply(&InputEvent::GamepadAxis {
            id: a,
            axis,
            value: 0.2,
        });
        s.apply(&InputEvent::GamepadAxis {
            id: b,
            axis,
            value: -0.7,
        });
        assert_eq!(s.gamepad_axis(axis), -0.7);
        s.apply(&InputEvent::GamepadDisconnected { id: b });
        assert_eq!(s.gamepad_axis(axis), 0.2);
    }

    #[test]
    fn gamepad_buttons_track_state() {
        let mut s = InputState::default();
        let id = GamepadId(0);
        let button = GamepadButton::South;
        s.apply(&InputEvent::GamepadButton {
            id,
            button,
            pressed: true,
        });
        assert!(s.gamepad_down(button));
        s.apply(&InputEvent::GamepadButton {
            id,
            button,
            pressed: false,
        });
        assert!(!s.gamepad_down(button));
    }
}
