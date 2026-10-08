//! What to call keys and buttons on screen, and which device the player is
//! using (D-077): prompts say "HOLD E" on a keyboard, "HOLD X" on an Xbox
//! pad, and "HOLD □" on a PlayStation pad. Bindings in config files name keys
//! and buttons with the same words.

use crate::input::{GamepadButton, KeyCode};

/// Which labels a gamepad's face buttons carry, from its USB vendor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GamepadStyle {
    /// Xbox and most PC pads: A B X Y.
    #[default]
    Xbox,
    /// Sony: ✕ ○ □ △.
    PlayStation,
    /// Nintendo: B A Y X (positions swapped against Xbox).
    Nintendo,
}

impl GamepadStyle {
    /// From a USB vendor id (Sony 0x054C, Nintendo 0x057E; anything else,
    /// or unknown, gets Xbox labels).
    pub fn from_vendor(vendor: Option<u16>) -> Self {
        match vendor {
            Some(0x054C) => Self::PlayStation,
            Some(0x057E) => Self::Nintendo,
            _ => Self::Xbox,
        }
    }
}

/// The device the player used last (prompts follow it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputDevice {
    #[default]
    KeyboardMouse,
    Gamepad(GamepadStyle),
}

/// Keys by the name config files and prompts use.
const KEYS: &[(&str, KeyCode)] = &[
    ("A", KeyCode::KeyA),
    ("B", KeyCode::KeyB),
    ("C", KeyCode::KeyC),
    ("D", KeyCode::KeyD),
    ("E", KeyCode::KeyE),
    ("F", KeyCode::KeyF),
    ("G", KeyCode::KeyG),
    ("H", KeyCode::KeyH),
    ("I", KeyCode::KeyI),
    ("J", KeyCode::KeyJ),
    ("K", KeyCode::KeyK),
    ("L", KeyCode::KeyL),
    ("M", KeyCode::KeyM),
    ("N", KeyCode::KeyN),
    ("O", KeyCode::KeyO),
    ("P", KeyCode::KeyP),
    ("Q", KeyCode::KeyQ),
    ("R", KeyCode::KeyR),
    ("S", KeyCode::KeyS),
    ("T", KeyCode::KeyT),
    ("U", KeyCode::KeyU),
    ("V", KeyCode::KeyV),
    ("W", KeyCode::KeyW),
    ("X", KeyCode::KeyX),
    ("Y", KeyCode::KeyY),
    ("Z", KeyCode::KeyZ),
    ("0", KeyCode::Digit0),
    ("1", KeyCode::Digit1),
    ("2", KeyCode::Digit2),
    ("3", KeyCode::Digit3),
    ("4", KeyCode::Digit4),
    ("5", KeyCode::Digit5),
    ("6", KeyCode::Digit6),
    ("7", KeyCode::Digit7),
    ("8", KeyCode::Digit8),
    ("9", KeyCode::Digit9),
    ("SPACE", KeyCode::Space),
    ("ENTER", KeyCode::Enter),
    ("TAB", KeyCode::Tab),
    ("SHIFT", KeyCode::ShiftLeft),
    ("RIGHT SHIFT", KeyCode::ShiftRight),
    ("CTRL", KeyCode::ControlLeft),
    ("RIGHT CTRL", KeyCode::ControlRight),
    ("ALT", KeyCode::AltLeft),
    ("BACKSPACE", KeyCode::Backspace),
    ("UP", KeyCode::ArrowUp),
    ("DOWN", KeyCode::ArrowDown),
    ("LEFT", KeyCode::ArrowLeft),
    ("RIGHT", KeyCode::ArrowRight),
];

/// Buttons by the name config files use (the position on the pad).
const BUTTONS: &[(&str, GamepadButton)] = &[
    ("South", GamepadButton::South),
    ("East", GamepadButton::East),
    ("West", GamepadButton::West),
    ("North", GamepadButton::North),
    ("LeftBumper", GamepadButton::LeftTrigger),
    ("RightBumper", GamepadButton::RightTrigger),
    ("LeftTrigger", GamepadButton::LeftTrigger2),
    ("RightTrigger", GamepadButton::RightTrigger2),
    ("LeftStick", GamepadButton::LeftThumb),
    ("RightStick", GamepadButton::RightThumb),
    ("Start", GamepadButton::Start),
    ("Select", GamepadButton::Select),
];

/// The key named `name` (as in `KEYS`, case-insensitive).
pub fn key_from_name(name: &str) -> Option<KeyCode> {
    KEYS.iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, k)| *k)
}

/// What to print for `key` ("E", "SPACE"); `?` for keys without a name.
pub fn key_label(key: KeyCode) -> &'static str {
    KEYS.iter().find(|(_, k)| *k == key).map_or("?", |(n, _)| n)
}

/// The button named `name` (a pad position such as "West").
pub fn button_from_name(name: &str) -> Option<GamepadButton> {
    BUTTONS
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, b)| *b)
}

/// What to print for `button` on a pad of `style` ("X" on Xbox, "□" on
/// PlayStation for the left face button).
pub fn button_label(button: GamepadButton, style: GamepadStyle) -> &'static str {
    use GamepadButton as B;
    use GamepadStyle as S;
    match (button, style) {
        (B::South, S::Xbox) => "A",
        (B::East, S::Xbox) => "B",
        (B::West, S::Xbox) => "X",
        (B::North, S::Xbox) => "Y",
        (B::South, S::PlayStation) => "X",
        (B::East, S::PlayStation) => "○",
        (B::West, S::PlayStation) => "□",
        (B::North, S::PlayStation) => "△",
        (B::South, S::Nintendo) => "B",
        (B::East, S::Nintendo) => "A",
        (B::West, S::Nintendo) => "Y",
        (B::North, S::Nintendo) => "X",
        (B::LeftTrigger, S::PlayStation) => "L1",
        (B::RightTrigger, S::PlayStation) => "R1",
        (B::LeftTrigger2, S::PlayStation) => "L2",
        (B::RightTrigger2, S::PlayStation) => "R2",
        (B::LeftThumb, S::PlayStation) => "L3",
        (B::RightThumb, S::PlayStation) => "R3",
        (B::LeftTrigger, _) => "LB",
        (B::RightTrigger, _) => "RB",
        (B::LeftTrigger2, _) => "LT",
        (B::RightTrigger2, _) => "RT",
        (B::LeftThumb, _) => "LS",
        (B::RightThumb, _) => "RS",
        (B::Start, _) => "START",
        (B::Select, _) => "SELECT",
        _ => "?",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for (name, key) in KEYS {
            assert_eq!(key_from_name(name), Some(*key));
            assert_eq!(key_label(*key), *name);
        }
        assert_eq!(key_from_name("e"), Some(KeyCode::KeyE));
        for (name, button) in BUTTONS {
            assert_eq!(button_from_name(name), Some(*button));
        }
        assert_eq!(button_from_name("nope"), None);
    }

    #[test]
    fn the_interact_button_reads_right_on_every_pad() {
        let west = GamepadButton::West;
        assert_eq!(button_label(west, GamepadStyle::Xbox), "X");
        assert_eq!(button_label(west, GamepadStyle::PlayStation), "□");
        assert_eq!(
            GamepadStyle::from_vendor(Some(0x054C)),
            GamepadStyle::PlayStation
        );
        assert_eq!(GamepadStyle::from_vendor(Some(0x045E)), GamepadStyle::Xbox);
        assert_eq!(GamepadStyle::from_vendor(None), GamepadStyle::Xbox);
    }
}
