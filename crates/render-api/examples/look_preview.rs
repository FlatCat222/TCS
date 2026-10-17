//! Renders a preview of `config/look.ron` with the CPU reference algorithm,
//! at the default 320x180 internal resolution, upscaled 4x. Writes a BMP.
//!
//! ```sh
//! cargo run -p engine-render-api --example look_preview -- look_preview.bmp
//! ```
//!
//! Layout, top to bottom:
//! - the palette, one swatch per color;
//! - one row per material: its white-light ramp as swatches, then a light
//!   gradient per tint from fully lit (left) to dark (right), banded and
//!   dithered exactly as the game will draw it;
//! - a fog strip: lit wood fading into fog from left to right.

use std::path::{Path, PathBuf};

use engine_render_api::look::{Look, LookConfig};
use engine_render_api::snapshot::Fog;
use engine_render_api::{look, upscale};

const W: u32 = 320;
const H: u32 = 180;
const SCALE: u32 = 4;

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| "look_preview.bmp".into());
    let config_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/look.ron");
    let config: LookConfig = engine_core::config::load_ron(&config_path).expect("load look.ron");
    let look = Look::new(&config).expect("valid look");

    let background = 0u8;
    let mut frame = vec![background; (W * H) as usize];
    let mut put = |x: u32, y: u32, index: u8| {
        if x < W && y < H {
            frame[(y * W + x) as usize] = index;
        }
    };

    // Palette swatches.
    let swatch = W / look.palette().len() as u32;
    for (i, _) in look.palette().iter().enumerate() {
        for y in 1..10 {
            for x in 0..swatch.saturating_sub(1) {
                put(i as u32 * swatch + x, y, i as u8);
            }
        }
    }

    // Ramps: swatches, then a dithered light gradient.
    let gradient_x = 70;
    let row_h = 11;
    let tints = look.tint_count() as u32;
    let span = (W - gradient_x) / tints;
    for m in 0..look.material_count() {
        let ramp = look.ramp(m as u8, 0);
        let top = 14 + m as u32 * row_h;
        for (i, &color) in ramp.colors.iter().enumerate() {
            for y in top..top + row_h - 2 {
                for x in 0..7 {
                    put(2 + i as u32 * 8 + x, y, color);
                }
            }
        }
        // One gradient per light tint, side by side.
        for x in gradient_x..gradient_x + span * tints {
            let (tint, along) = ((x - gradient_x) / span, (x - gradient_x) % span);
            let light = 1.0 - along as f32 / (span - 1) as f32;
            for y in top..top + row_h - 2 {
                put(x, y, look.lit_color(m as u8, tint as u8, light, x, y));
            }
        }
    }

    // Fog strip: wood at good light, fog density rising left to right.
    let wood = look.ramp_id("wood").expect("wood ramp");
    let fog_color = look.nearest([0x27, 0x40, 0x5a]);
    let fog = Fog {
        start: 0.0,
        end: (W - 1) as f32,
        color: fog_color,
    };
    for x in 0..W {
        let f = look::fog_factor(x as f32, &fog);
        for y in 160..H {
            put(x, y, look.shade(wood, 0, 0.8, f, fog_color, x, y));
        }
    }

    let viewport = upscale::integer_viewport((W, H), (W * SCALE, H * SCALE));
    assert_eq!(viewport.scale, SCALE);
    write_bmp(&out, &frame, &look, SCALE).expect("write preview");
    println!("wrote {}", out.display());
}

/// Writes the palette-indexed frame as a 24-bit BMP, nearest-neighbor scaled.
fn write_bmp(path: &Path, frame: &[u8], look: &Look, scale: u32) -> std::io::Result<()> {
    let (w, h) = (W * scale, H * scale);
    let row_bytes = (w * 3).div_ceil(4) * 4;
    let pixel_bytes = row_bytes * h;
    let mut out = Vec::with_capacity(54 + pixel_bytes as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(54 + pixel_bytes).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 24]);
    for y in (0..h).rev() {
        let start = out.len();
        for x in 0..w {
            let [r, g, b] = look.palette()[frame[((y / scale) * W + x / scale) as usize] as usize];
            out.extend_from_slice(&[b, g, r]);
        }
        out.resize(start + row_bytes as usize, 0);
    }
    std::fs::write(path, out)
}
