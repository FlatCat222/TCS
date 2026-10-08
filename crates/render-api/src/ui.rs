//! In-game UI: text and boxes drawn into the low-resolution frame, in the
//! palette, after the 3D scene (handoff section 7: one pixel density for art
//! and UI; D-077).
//!
//! The game fills the snapshot's [`UiLayer`] each frame. Items are placed
//! relative to an [`Anchor`] on the frame, so the same layout works at any
//! internal resolution (320x180, or 160x90 in safe mode). [`draw`] is the one
//! rasterizer: the software renderer calls it on its frame, and the wgpu
//! retro path calls it on a transparent buffer it lays over the frame, so
//! both draw identical pixels.
//!
//! Palette index [`TRANSPARENT`] (255) is reserved: UI never draws it.

use std::fmt::Write as _;

use crate::font::{self, ADVANCE, GLYPH_HEIGHT, GLYPH_WIDTH};

/// The palette index that means "no UI here" in UI buffers.
pub const TRANSPARENT: u8 = 255;

/// Where on the frame an item's offset is measured from. The item's own
/// matching point sits there: `BottomCenter` puts the item's bottom center
/// at the frame's bottom center, plus the offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Anchor {
    #[default]
    TopLeft,
    TopCenter,
    TopRight,
    Center,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Anchor {
    /// Top-left pixel of an item of `size` at `offset` from this anchor on
    /// a frame of `frame` size.
    fn place(self, offset: (i32, i32), size: (u32, u32), frame: (u32, u32)) -> (i32, i32) {
        let (fw, fh) = (frame.0 as i32, frame.1 as i32);
        let (w, h) = (size.0 as i32, size.1 as i32);
        let (ax, ay) = match self {
            Self::TopLeft => (0, 0),
            Self::TopCenter => ((fw - w) / 2, 0),
            Self::TopRight => (fw - w, 0),
            Self::Center => ((fw - w) / 2, (fh - h) / 2),
            Self::BottomLeft => (0, fh - h),
            Self::BottomCenter => ((fw - w) / 2, fh - h),
            Self::BottomRight => (fw - w, fh - h),
        };
        (ax + offset.0, ay + offset.1)
    }
}

/// One thing to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UiItem {
    /// A filled box.
    Rect {
        anchor: Anchor,
        offset: (i32, i32),
        size: (u32, u32),
        color: u8,
    },
    /// A line of text in the built-in font. `shadow` draws the text again
    /// one pixel down and right, underneath, so it reads over the scene.
    Text {
        anchor: Anchor,
        offset: (i32, i32),
        color: u8,
        shadow: Option<u8>,
        /// Byte range in the layer's text buffer.
        start: u32,
        end: u32,
    },
}

/// A frame's UI, in drawing order. Keep one (it lives in the render
/// snapshot) and [`clear`](Self::clear) it each frame: items and text keep
/// their capacity, so frames don't allocate after warm-up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UiLayer {
    items: Vec<UiItem>,
    text: String,
}

impl UiLayer {
    pub fn clear(&mut self) {
        self.items.clear();
        self.text.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn items(&self) -> &[UiItem] {
        &self.items
    }

    /// The text of a `Text` item (empty for other items).
    pub fn text_of(&self, item: &UiItem) -> &str {
        match *item {
            UiItem::Text { start, end, .. } => &self.text[start as usize..end as usize],
            UiItem::Rect { .. } => "",
        }
    }

    /// A filled box of `size` pixels.
    pub fn rect(&mut self, anchor: Anchor, offset: (i32, i32), size: (u32, u32), color: u8) {
        self.items.push(UiItem::Rect {
            anchor,
            offset,
            size,
            color,
        });
    }

    /// A line of text (formatted straight into the layer's buffer, so
    /// `format_args!` costs no allocation).
    pub fn text(
        &mut self,
        anchor: Anchor,
        offset: (i32, i32),
        color: u8,
        shadow: Option<u8>,
        text: std::fmt::Arguments<'_>,
    ) {
        let start = self.text.len() as u32;
        let _ = self.text.write_fmt(text);
        let end = self.text.len() as u32;
        self.items.push(UiItem::Text {
            anchor,
            offset,
            color,
            shadow,
            start,
            end,
        });
    }
}

/// Draws `layer` into `frame` (palette indices, row-major, `size`).
/// Anything outside the frame is clipped.
pub fn draw(layer: &UiLayer, frame: &mut [u8], size: (u32, u32)) {
    for item in &layer.items {
        match *item {
            UiItem::Rect {
                anchor,
                offset,
                size: s,
                color,
            } => {
                let (x, y) = anchor.place(offset, s, size);
                fill(frame, size, x, y, s, color);
            }
            UiItem::Text {
                anchor,
                offset,
                color,
                shadow,
                ..
            } => {
                let text = layer.text_of(item);
                let s = (font::text_width(text), GLYPH_HEIGHT);
                let (x, y) = anchor.place(offset, s, size);
                if let Some(shadow) = shadow {
                    print(frame, size, x + 1, y + 1, text, shadow);
                }
                print(frame, size, x, y, text, color);
            }
        }
    }
}

/// Which pixels of a `size` frame `layer` draws on (row-major), for tests
/// and tools.
pub fn draw_mask(layer: &UiLayer, size: (u32, u32)) -> Vec<bool> {
    let mut frame = vec![TRANSPARENT; (size.0 * size.1) as usize];
    draw(layer, &mut frame, size);
    frame.iter().map(|&p| p != TRANSPARENT).collect()
}

fn fill(frame: &mut [u8], size: (u32, u32), x: i32, y: i32, s: (u32, u32), color: u8) {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + s.0 as i32).min(size.0 as i32);
    let y1 = (y + s.1 as i32).min(size.1 as i32);
    for row in y0..y1 {
        let line = &mut frame[(row as u32 * size.0) as usize..][..size.0 as usize];
        line[x0 as usize..x1.max(x0) as usize].fill(color);
    }
}

fn print(frame: &mut [u8], size: (u32, u32), x: i32, y: i32, text: &str, color: u8) {
    for (i, c) in text.chars().enumerate() {
        let gx = x + (i as u32 * ADVANCE) as i32;
        let g = font::glyph(c);
        for (r, bits) in g.iter().enumerate() {
            let py = y + r as i32;
            if py < 0 || py >= size.1 as i32 {
                continue;
            }
            for col in 0..GLYPH_WIDTH {
                if bits & (1 << (GLYPH_WIDTH - 1 - col)) == 0 {
                    continue;
                }
                let px = gx + col as i32;
                if px >= 0 && px < size.0 as i32 {
                    frame[(py as u32 * size.0 + px as u32) as usize] = color;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(layer: &UiLayer, size: (u32, u32)) -> Vec<u8> {
        let mut frame = vec![TRANSPARENT; (size.0 * size.1) as usize];
        draw(layer, &mut frame, size);
        frame
    }

    #[test]
    fn anchors_place_items_on_any_frame_size() {
        for size in [(320, 180), (160, 90)] {
            let mut ui = UiLayer::default();
            ui.rect(Anchor::BottomCenter, (0, -2), (10, 4), 7);
            let frame = render(&ui, size);
            let (w, h) = size;
            let x0 = (w - 10) / 2;
            let y0 = h - 4 - 2;
            for y in 0..h {
                for x in 0..w {
                    let inside = (x0..x0 + 10).contains(&x) && (y0..y0 + 4).contains(&y);
                    assert_eq!(
                        frame[(y * w + x) as usize] == 7,
                        inside,
                        "({x}, {y}) at {size:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn text_draws_its_glyphs_with_a_shadow_underneath() {
        let mut ui = UiLayer::default();
        ui.text(Anchor::TopLeft, (1, 1), 9, Some(3), format_args!("I"));
        let frame = render(&ui, (10, 10));
        let at = |x: u32, y: u32| frame[(y * 10 + x) as usize];
        // 'I' top row is .###. : ink at x 2..4 (offset 1).
        assert_eq!((at(1, 1), at(2, 1), at(4, 1)), (TRANSPARENT, 9, 9));
        // The shadow is the same glyph one pixel down and right.
        assert_eq!(at(5, 2), 3);
        assert_eq!(at(3, 8), 3, "shadow below the bottom row");
    }

    #[test]
    fn everything_is_clipped_to_the_frame() {
        let mut ui = UiLayer::default();
        ui.rect(Anchor::TopLeft, (-5, -5), (100, 100), 1);
        ui.text(
            Anchor::BottomRight,
            (8, 8),
            2,
            Some(0),
            format_args!("CLIPPED TEXT"),
        );
        let frame = render(&ui, (16, 8));
        assert!(frame.iter().all(|&p| p != TRANSPARENT));
    }

    #[test]
    fn clearing_keeps_capacity() {
        let mut ui = UiLayer::default();
        for i in 0..10 {
            ui.text(Anchor::Center, (0, i), 1, None, format_args!("LINE {i}"));
        }
        let (items, text) = (ui.items.capacity(), ui.text.capacity());
        ui.clear();
        assert!(ui.is_empty());
        assert_eq!((ui.items.capacity(), ui.text.capacity()), (items, text));
        ui.text(
            Anchor::Center,
            (0, 0),
            1,
            None,
            format_args!("HOLD {} TO {}", "E", "FIX"),
        );
        assert_eq!(ui.text_of(&ui.items()[0]), "HOLD E TO FIX");
    }
}
