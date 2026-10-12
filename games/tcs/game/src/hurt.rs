//! Showing the player's health without a number (D-079): a red border that
//! flashes on each hit, a thin one that stays while one more hit would
//! black the player out, and while blacked out, a dark card ("YOU BLACKED
//! OUT", over a countdown) until they come to where they fell.
//!
//! Wording, colors, and sizes are in `config/ui.ron`.

use engine_render_api::{Anchor, Look, RenderSnapshot, UiLayer};
use tcs_sim::health::Health;
use tcs_sim::player::PlayerConfig;

use crate::look_test::palette_index;
use crate::prompt::UiConfig;

/// Big enough to cover any internal resolution (the UI clips to the frame).
const WHOLE: u32 = 4096;

pub struct Hurt {
    config: UiConfig,
    red: u8,
    text: u8,
    shadow: u8,
    back: u8,
    /// Hits taken as of last tick, and seconds since the last one.
    hits_taken: Option<u32>,
    since_hit: f32,
}

impl Hurt {
    pub fn new(config: UiConfig, look: &Look) -> Self {
        Self {
            red: palette_index(look, &config.hurt_color),
            text: palette_index(look, &config.text_color),
            shadow: palette_index(look, &config.shadow_color),
            back: palette_index(look, &config.report_back_color),
            config,
            hits_taken: None,
            since_hit: 10.0,
        }
    }

    /// Follows the sim after a tick of `dt` seconds.
    pub fn tick(&mut self, health: Option<Health>, dt: f32) {
        let now = health.map(|h| h.hits_taken);
        if let (Some(now), Some(before)) = (now, self.hits_taken)
            && now > before
        {
            self.since_hit = 0.0;
        } else {
            self.since_hit += dt;
        }
        self.hits_taken = now;
    }

    /// Draws the border or the blackout card. True if the card is up
    /// (nothing else should be drawn over the scene then).
    pub fn draw(
        &self,
        health: Option<Health>,
        player: &PlayerConfig,
        snapshot: &mut RenderSnapshot,
    ) -> bool {
        let Some(health) = health else {
            return false;
        };
        let c = &self.config;
        let ui = &mut snapshot.ui;
        if health.blacked_out() {
            ui.rect(Anchor::TopLeft, (0, 0), (WHOLE, WHOLE), self.back);
            ui.text(
                Anchor::Center,
                (0, 0),
                self.text,
                Some(self.shadow),
                format_args!("{}", c.blackout_text),
            );
            // Counting down to coming to: "30 S", "29 S", ...
            ui.text(
                Anchor::Center,
                (0, c.report_line_spacing as i32),
                self.text,
                Some(self.shadow),
                format_args!("{} {}", health.blackout.ceil() as u32, c.blackout_seconds),
            );
            return true;
        }
        let width = if self.since_hit < c.hit_flash_seconds {
            c.hit_border
        } else if health.on_the_edge(player) {
            c.edge_border
        } else {
            0
        };
        border(ui, width, self.red);
        false
    }
}

/// A frame `width` pixels thick around the screen.
fn border(ui: &mut UiLayer, width: u32, color: u8) {
    if width == 0 {
        return;
    }
    ui.rect(Anchor::TopLeft, (0, 0), (WHOLE, width), color);
    ui.rect(Anchor::BottomLeft, (0, 0), (WHOLE, width), color);
    ui.rect(Anchor::TopLeft, (0, 0), (width, WHOLE), color);
    ui.rect(Anchor::TopRight, (0, 0), (width, WHOLE), color);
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
    fn hits_flash_the_edge_warns_and_blacking_out_covers_the_screen() {
        let look = Look::new(&LookConfig::fallback()).unwrap();
        let ui: UiConfig = load("ui.ron");
        assert!(
            ui.blackout_text
                .chars()
                .all(engine_render_api::font::has_glyph)
        );
        let player: PlayerConfig = load("player.ron");
        let mut hurt = Hurt::new(ui.clone(), &look);
        let mut snapshot = RenderSnapshot::default();
        let mut health = Health::default();
        hurt.tick(Some(health), 0.1);
        assert!(!hurt.draw(Some(health), &player, &mut snapshot));
        assert!(snapshot.ui.is_empty(), "unhurt: nothing");

        health.hit(&player);
        hurt.tick(Some(health), 0.1);
        hurt.draw(Some(health), &player, &mut snapshot);
        assert_eq!(snapshot.ui.items().len(), 4, "the flash");
        hurt.tick(Some(health), ui.hit_flash_seconds + 0.1);
        snapshot.ui.clear();
        hurt.draw(Some(health), &player, &mut snapshot);
        assert!(snapshot.ui.is_empty(), "flash over, not on the edge yet");

        while !health.on_the_edge(&player) {
            health.hit(&player);
        }
        hurt.tick(Some(health), ui.hit_flash_seconds + 0.1);
        hurt.tick(Some(health), 0.1);
        snapshot.ui.clear();
        hurt.draw(Some(health), &player, &mut snapshot);
        assert_eq!(snapshot.ui.items().len(), 4, "the warning border");

        health.hit(&player);
        snapshot.ui.clear();
        assert!(hurt.draw(Some(health), &player, &mut snapshot));
        let ui_layer = &snapshot.ui;
        assert_eq!(ui_layer.text_of(&ui_layer.items()[1]), ui.blackout_text);
        assert_eq!(
            ui_layer.text_of(&ui_layer.items()[2]),
            format!("{} {}", player.blackout_seconds.ceil(), ui.blackout_seconds)
        );
    }
}
