//! The interaction prompt (D-077): when the player faces something they can
//! work on, "HOLD E TO CALIBRATE" at the bottom of the screen, naming the
//! interact binding on the device they used last (E on a keyboard, X on an
//! Xbox pad, □ on a PlayStation pad). While they hold it, a progress bar
//! fills underneath. Drawn into the low-res frame in the palette.
//!
//! Wording, colors, and sizes are in `config/ui.ron`; the binding is in
//! `config/controls.ron`.

use engine_platform::labels::{
    InputDevice, button_from_name, button_label, key_from_name, key_label,
};
use engine_platform::{GamepadButton, KeyCode};
use engine_render_api::{Anchor, Look, RenderSnapshot};
use serde::{Deserialize, Serialize};
use tcs_sim::interact::{Job, PlayerWork};

use crate::look_test::palette_index;

/// `config/ui.ron`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UiConfig {
    /// What each job is called in the prompt.
    pub calibrate: String,
    pub turn_valve: String,
    pub tighten: String,
    pub take_shot: String,
    pub start_cameras: String,
    /// Facing a job with a weapon out: "PRESS F TO FREE YOUR HANDS".
    pub free_hands: String,
    /// Colors as palette hex: text, its shadow, and the bar's back and fill.
    pub text_color: String,
    pub shadow_color: String,
    pub bar_back_color: String,
    pub bar_color: String,
    /// The bar's size in low-res pixels, and how far above the bottom edge
    /// it sits; the prompt sits `prompt_gap` pixels above the bar.
    pub bar_size: (u32, u32),
    pub bar_from_bottom: i32,
    pub prompt_gap: i32,
    /// The delivery report on arrival (`report.rs`): its wording ("DELIVERY
    /// 2", "CRATES INTACT: 7 OF 8", "NEEDED: 6", the verdict, and "PRESS E
    /// TO SAIL AGAIN"), the card's color, the line spacing in low-res
    /// pixels, and how long it shows before the player can sail again.
    pub report_title: String,
    pub report_intact: String,
    pub report_needed: String,
    pub report_passed: String,
    pub report_failed: String,
    pub report_sail: String,
    pub report_back_color: String,
    pub report_line_spacing: u32,
    pub report_min_seconds: f32,
    /// The weapon readout, bottom left (`held.rs`): the weapon's name and
    /// state ("FLINTLOCK - LOADED"), then "SHOT 5" (shots in the pouch);
    /// offset in low-res pixels from the bottom-left corner.
    pub flintlock: String,
    pub musket: String,
    pub loaded: String,
    pub empty: String,
    pub reloading: String,
    pub raising: String,
    pub shot: String,
    pub readout_offset: (i32, i32),
    /// Health (`hurt.rs`): the red of the border, how thick it flashes on a
    /// hit and for how long, how thick it stays while one more hit would
    /// black the player out, and the blackout card's words.
    pub hurt_color: String,
    pub hit_border: u32,
    pub hit_flash_seconds: f32,
    pub edge_border: u32,
    pub blackout_text: String,
    /// Under it, the seconds until the player comes to ("30 S").
    pub blackout_seconds: String,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            calibrate: "CALIBRATE THE COMPASS".into(),
            turn_valve: "TURN THE VALVE".into(),
            tighten: "TIGHTEN THE LASHINGS".into(),
            take_shot: "TAKE SHOT".into(),
            start_cameras: "START THE CAMERAS".into(),
            free_hands: "FREE YOUR HANDS".into(),
            text_color: "e8e0cc".into(),
            shadow_color: "0b0c10".into(),
            bar_back_color: "0b0c10".into(),
            bar_color: "e8e0cc".into(),
            bar_size: (80, 4),
            bar_from_bottom: 30,
            prompt_gap: 4,
            report_title: "DELIVERY".into(),
            report_intact: "CRATES INTACT".into(),
            report_needed: "NEEDED".into(),
            report_passed: "DELIVERED".into(),
            report_failed: "NOT ENOUGH: TRY AGAIN".into(),
            report_sail: "SAIL AGAIN".into(),
            report_back_color: "0b0c10".into(),
            report_line_spacing: 12,
            report_min_seconds: 2.0,
            flintlock: "FLINTLOCK".into(),
            musket: "MUSKET".into(),
            loaded: "LOADED".into(),
            empty: "EMPTY".into(),
            reloading: "RELOADING".into(),
            raising: "RAISING".into(),
            shot: "SHOT".into(),
            readout_offset: (4, -4),
            hurt_color: "b3262e".into(),
            hit_border: 6,
            hit_flash_seconds: 0.35,
            edge_border: 2,
            blackout_text: "YOU BLACKED OUT".into(),
            blackout_seconds: "S".into(),
        }
    }
}

/// The interact binding (`config/controls.ron`), by key and button name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ControlsConfig {
    /// A key name such as "E" (see `engine_platform::labels`).
    pub interact_key: String,
    /// A gamepad position: "South", "East", "West", or "North" (the left
    /// face button, "West", is X on Xbox and □ on PlayStation).
    pub interact_button: String,
    /// Weapons: fire is the left mouse button or this pad button; reload
    /// and switch weapons by key or pad button.
    pub fire_button: String,
    pub reload_key: String,
    pub reload_button: String,
    pub switch_key: String,
    pub switch_button: String,
    /// Put the weapon away (hands free for work) or draw it again.
    pub holster_key: String,
    pub holster_button: String,
}

impl Default for ControlsConfig {
    fn default() -> Self {
        Self {
            interact_key: "E".into(),
            interact_button: "West".into(),
            fire_button: "RightTrigger".into(),
            reload_key: "R".into(),
            reload_button: "East".into(),
            switch_key: "Q".into(),
            switch_button: "North".into(),
            holster_key: "F".into(),
            holster_button: "LeftBumper".into(),
        }
    }
}

/// The resolved interact binding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InteractBinding {
    pub key: KeyCode,
    pub button: GamepadButton,
}

impl Default for InteractBinding {
    fn default() -> Self {
        Self::new(&ControlsConfig::default())
    }
}

impl InteractBinding {
    /// From the config; unknown names fall back to E and the left face
    /// button, with a warning.
    pub fn new(config: &ControlsConfig) -> Self {
        let key = key_from_name(&config.interact_key).unwrap_or_else(|| {
            tracing::warn!(key = %config.interact_key, "unknown interact key; using E");
            KeyCode::KeyE
        });
        let button = button_from_name(&config.interact_button).unwrap_or_else(|| {
            tracing::warn!(button = %config.interact_button, "unknown interact button; using West");
            GamepadButton::West
        });
        Self { key, button }
    }

    /// What to print for this binding on `device`.
    pub fn label(&self, device: InputDevice) -> &'static str {
        match device {
            InputDevice::KeyboardMouse => key_label(self.key),
            InputDevice::Gamepad(style) => button_label(self.button, style),
        }
    }
}

/// The weapon bindings (`config/controls.ron`), resolved. Fire is also the
/// left mouse button.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeaponBindings {
    pub fire_button: GamepadButton,
    pub reload_key: KeyCode,
    pub reload_button: GamepadButton,
    pub switch_key: KeyCode,
    pub switch_button: GamepadButton,
    pub holster_key: KeyCode,
    pub holster_button: GamepadButton,
}

impl Default for WeaponBindings {
    fn default() -> Self {
        Self::new(&ControlsConfig::default())
    }
}

impl WeaponBindings {
    /// What to print for the holster binding on `device`.
    pub fn holster_label(&self, device: InputDevice) -> &'static str {
        match device {
            InputDevice::KeyboardMouse => key_label(self.holster_key),
            InputDevice::Gamepad(style) => button_label(self.holster_button, style),
        }
    }

    /// From the config; unknown names fall back to the defaults, with a
    /// warning.
    pub fn new(config: &ControlsConfig) -> Self {
        let key = |name: &str, fallback| {
            key_from_name(name).unwrap_or_else(|| {
                tracing::warn!(key = %name, "unknown key in controls.ron");
                fallback
            })
        };
        let button = |name: &str, fallback| {
            button_from_name(name).unwrap_or_else(|| {
                tracing::warn!(button = %name, "unknown pad button in controls.ron");
                fallback
            })
        };
        Self {
            fire_button: button(&config.fire_button, GamepadButton::RightTrigger2),
            reload_key: key(&config.reload_key, KeyCode::KeyR),
            reload_button: button(&config.reload_button, GamepadButton::East),
            switch_key: key(&config.switch_key, KeyCode::KeyQ),
            switch_button: button(&config.switch_button, GamepadButton::North),
            holster_key: key(&config.holster_key, KeyCode::KeyF),
            holster_button: button(&config.holster_button, GamepadButton::LeftTrigger),
        }
    }
}

pub struct Prompt {
    config: UiConfig,
    text: u8,
    shadow: u8,
    bar_back: u8,
    bar: u8,
}

impl Prompt {
    pub fn new(config: UiConfig, look: &Look) -> Self {
        Self {
            text: palette_index(look, &config.text_color),
            shadow: palette_index(look, &config.shadow_color),
            bar_back: palette_index(look, &config.bar_back_color),
            bar: palette_index(look, &config.bar_color),
            config,
        }
    }

    /// Adds the prompt (and the bar while holding) for `work` to the
    /// snapshot's UI. Nothing when the player faces nothing.
    /// `button` names the interact binding; `holster` the binding that puts
    /// the weapon away (asked for when facing a job with a weapon out).
    pub fn draw(
        &self,
        work: Option<PlayerWork>,
        button: &str,
        holster: &str,
        snapshot: &mut RenderSnapshot,
    ) {
        let Some(work) = work else {
            return;
        };
        let c = &self.config;
        if !work.hands_free {
            let (h, gap) = (c.bar_size.1 as i32, c.prompt_gap);
            snapshot.ui.text(
                Anchor::BottomCenter,
                (0, -c.bar_from_bottom - h - gap),
                self.text,
                Some(self.shadow),
                format_args!("PRESS {holster} TO {}", c.free_hands),
            );
            return;
        }
        let action = match work.job {
            Job::Calibrate => &c.calibrate,
            Job::TurnValve => &c.turn_valve,
            Job::Tighten => &c.tighten,
            Job::TakeShot => &c.take_shot,
            Job::StartCameras => &c.start_cameras,
        };
        let ui = &mut snapshot.ui;
        let (w, h) = c.bar_size;
        let bar_y = -c.bar_from_bottom;
        let text_y = bar_y - h as i32 - c.prompt_gap;
        ui.text(
            Anchor::BottomCenter,
            (0, text_y),
            self.text,
            Some(self.shadow),
            format_args!("HOLD {button} TO {action}"),
        );
        if work.holding {
            // A dark back one pixel larger all round, filled from the left.
            ui.rect(
                Anchor::BottomCenter,
                (0, bar_y + 1),
                (w + 2, h + 2),
                self.bar_back,
            );
            let filled = ((w as f32 * work.fraction.clamp(0.0, 1.0)).round() as u32).min(w);
            if filled > 0 {
                // Centered placement, shifted so the fill starts at the left.
                let left = -((w - filled) as i32) / 2;
                ui.rect(Anchor::BottomCenter, (left, bar_y), (filled, h), self.bar);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use engine_platform::labels::GamepadStyle;

    use super::*;

    fn load<T: serde::de::DeserializeOwned>(file: &str) -> T {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../config")
            .join(file);
        engine_core::config::load_ron(&path).unwrap()
    }

    #[test]
    fn weapon_bindings_come_from_controls_ron() {
        let b = WeaponBindings::new(&load("controls.ron"));
        assert_eq!(b.reload_key, KeyCode::KeyR);
        assert_eq!(b.switch_key, KeyCode::KeyQ);
        assert_eq!(b.fire_button, GamepadButton::RightTrigger2);
        assert_eq!(b.reload_button, GamepadButton::East);
        assert_eq!(b.switch_button, GamepadButton::North);
    }

    #[test]
    fn the_prompt_names_the_binding_on_the_device_in_use() {
        let binding = InteractBinding::new(&load("controls.ron"));
        assert_eq!(binding.label(InputDevice::KeyboardMouse), "E");
        assert_eq!(binding.label(InputDevice::Gamepad(GamepadStyle::Xbox)), "X");
        assert_eq!(
            binding.label(InputDevice::Gamepad(GamepadStyle::PlayStation)),
            "□"
        );
    }

    #[test]
    fn prompt_and_bar_appear_only_when_they_should() {
        let look = Look::new(&engine_render_api::LookConfig::fallback()).unwrap();
        let config: UiConfig = load("ui.ron");
        for words in [
            &config.calibrate,
            &config.turn_valve,
            &config.tighten,
            &config.take_shot,
            &config.start_cameras,
        ] {
            assert!(
                words.chars().all(engine_render_api::font::has_glyph),
                "{words}"
            );
        }
        let prompt = Prompt::new(config, &look);
        let mut snapshot = RenderSnapshot::default();
        prompt.draw(None, "E", "F", &mut snapshot);
        assert!(snapshot.ui.is_empty());
        let mut work = PlayerWork {
            job: Job::TurnValve,
            target: engine_ecs::Entity::from_raw(1, 0),
            holding: false,
            fraction: 0.0,
            hands_free: true,
        };
        prompt.draw(Some(work), "E", "F", &mut snapshot);
        assert_eq!(snapshot.ui.items().len(), 1, "just the prompt");
        assert_eq!(
            snapshot.ui.text_of(&snapshot.ui.items()[0]),
            "HOLD E TO TURN THE VALVE"
        );
        snapshot.ui.clear();
        work.holding = true;
        work.fraction = 0.5;
        prompt.draw(Some(work), "□", "L1", &mut snapshot);
        assert_eq!(snapshot.ui.items().len(), 3, "prompt, bar back, bar");
        // With a weapon out: put it away first (no bar, even holding).
        snapshot.ui.clear();
        work.hands_free = false;
        prompt.draw(Some(work), "E", "F", &mut snapshot);
        assert_eq!(snapshot.ui.items().len(), 1);
        assert_eq!(
            snapshot.ui.text_of(&snapshot.ui.items()[0]),
            "PRESS F TO FREE YOUR HANDS"
        );
    }
}
