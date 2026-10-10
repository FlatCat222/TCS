//! The delivery report (GDD 5, D-078): on arrival the screen goes to a dark
//! card, standing in for the arrival video, with the crates that arrived
//! intact against those needed, and whether the delivery passed. After a
//! moment, pressing interact sails again: the next delivery, or the same
//! one after a failure (the sim decides which).
//!
//! Wording, colors, spacing, and the delay are in `config/ui.ron`.

use engine_render_api::{Anchor, Look, RenderSnapshot};
use tcs_sim::voyage::DeliveryReport;

use crate::look_test::palette_index;
use crate::prompt::UiConfig;

/// Big enough to cover any internal resolution (the UI clips to the frame).
const WHOLE_SCREEN: (u32, u32) = (4096, 4096);

pub struct Report {
    config: UiConfig,
    text: u8,
    shadow: u8,
    back: u8,
    /// How long the current report has been on screen.
    shown_seconds: f32,
    /// Interact was down last tick (sailing again takes a fresh press, so
    /// holding it through arrival doesn't skip the report).
    was_down: bool,
}

impl Report {
    pub fn new(config: UiConfig, look: &Look) -> Self {
        Self {
            text: palette_index(look, &config.text_color),
            shadow: palette_index(look, &config.shadow_color),
            back: palette_index(look, &config.report_back_color),
            config,
            shown_seconds: 0.0,
            was_down: false,
        }
    }

    /// The player can sail again (the report has been up long enough).
    fn ready(&self) -> bool {
        self.shown_seconds >= self.config.report_min_seconds
    }

    /// Advances by `dt` seconds with the sim's report (if arrived) and
    /// whether interact is down. True when the player asks to sail again.
    pub fn tick(&mut self, report: Option<DeliveryReport>, down: bool, dt: f32) -> bool {
        let pressed = down && !self.was_down;
        self.was_down = down;
        if report.is_none() {
            self.shown_seconds = 0.0;
            return false;
        }
        self.shown_seconds += dt;
        pressed && self.ready()
    }

    /// Adds the card to the snapshot's UI. Nothing before arrival.
    pub fn draw(
        &self,
        report: Option<DeliveryReport>,
        button: &str,
        snapshot: &mut RenderSnapshot,
    ) {
        let Some(r) = report else {
            return;
        };
        let c = &self.config;
        let ui = &mut snapshot.ui;
        ui.rect(Anchor::TopLeft, (0, 0), WHOLE_SCREEN, self.back);
        let line = |row: f32| (row * c.report_line_spacing as f32).round() as i32;
        let (text, shadow) = (self.text, Some(self.shadow));
        let at = |row| (0, line(row));
        ui.text(
            Anchor::Center,
            at(-2.5),
            text,
            shadow,
            format_args!("{} {}", c.report_title, r.delivery),
        );
        ui.text(
            Anchor::Center,
            at(-1.0),
            text,
            shadow,
            format_args!(
                "{}: {} OF {}",
                c.report_intact, r.crates_intact, r.crates_total
            ),
        );
        ui.text(
            Anchor::Center,
            at(0.0),
            text,
            shadow,
            format_args!("{}: {}", c.report_needed, r.crates_required),
        );
        let verdict = if r.passed() {
            &c.report_passed
        } else {
            &c.report_failed
        };
        ui.text(
            Anchor::Center,
            at(1.5),
            text,
            shadow,
            format_args!("{verdict}"),
        );
        if self.ready() {
            ui.text(
                Anchor::Center,
                at(3.5),
                text,
                shadow,
                format_args!("PRESS {button} TO {}", c.report_sail),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> UiConfig {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/ui.ron");
        engine_core::config::load_ron(&path).unwrap()
    }

    fn report(intact: u32) -> DeliveryReport {
        DeliveryReport {
            delivery: 3,
            crates_intact: intact,
            crates_total: 8,
            crates_required: 6,
        }
    }

    fn lines(snapshot: &RenderSnapshot) -> Vec<&str> {
        let ui = &snapshot.ui;
        ui.items()
            .iter()
            .map(|i| ui.text_of(i))
            .filter(|t| !t.is_empty())
            .collect()
    }

    #[test]
    fn the_card_shows_what_arrived_and_the_way_on() {
        let config = config();
        for words in [
            &config.report_title,
            &config.report_intact,
            &config.report_needed,
            &config.report_passed,
            &config.report_failed,
            &config.report_sail,
        ] {
            assert!(
                words.chars().all(engine_render_api::font::has_glyph),
                "{words}"
            );
        }
        let look = Look::new(&engine_render_api::LookConfig::fallback()).unwrap();
        let mut card = Report::new(config.clone(), &look);
        let mut snapshot = RenderSnapshot::default();
        card.draw(None, "E", &mut snapshot);
        assert!(snapshot.ui.is_empty(), "nothing at sea");

        card.tick(Some(report(7)), false, 0.1);
        card.draw(Some(report(7)), "E", &mut snapshot);
        assert_eq!(
            lines(&snapshot),
            [
                "DELIVERY 3",
                "CRATES INTACT: 7 OF 8",
                "NEEDED: 6",
                &config.report_passed,
            ],
            "no way on yet"
        );
        snapshot.ui.clear();
        card.tick(Some(report(5)), false, config.report_min_seconds);
        card.draw(Some(report(5)), "□", &mut snapshot);
        let shown = lines(&snapshot);
        assert_eq!(shown[3], config.report_failed);
        assert_eq!(shown[4], format!("PRESS □ TO {}", config.report_sail));
    }

    #[test]
    fn sailing_again_takes_a_fresh_press_after_a_moment() {
        let config = config();
        let wait = config.report_min_seconds;
        let mut card = Report::new(
            config,
            &Look::new(&engine_render_api::LookConfig::fallback()).unwrap(),
        );
        // Holding interact at sea and through arrival does nothing.
        assert!(!card.tick(None, true, 0.1));
        assert!(!card.tick(Some(report(8)), true, wait + 1.0));
        assert!(!card.tick(Some(report(8)), false, 0.1));
        assert!(card.tick(Some(report(8)), true, 0.1), "a fresh press");

        // Too soon: a press right after arrival is ignored.
        let mut card = Report::new(
            self::config(),
            &Look::new(&engine_render_api::LookConfig::fallback()).unwrap(),
        );
        card.tick(None, false, 0.1);
        assert!(!card.tick(Some(report(8)), true, 0.1));
    }
}
