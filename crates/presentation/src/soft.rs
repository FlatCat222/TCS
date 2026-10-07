//! Showing frames without a GPU (D-072): the CPU twin of the palette blit,
//! written to the window through `softbuffer`.
//!
//! Used when no GPU backend works (the software renderer's fallback chain
//! step, D-042) and in safe mode. The output follows the same rules as the
//! GPU blit (render-api `upscale`): palette lookup, integer nearest-neighbor
//! scale, centered, black letterbox.

use std::num::NonZeroU32;

use engine_render_api::integer_viewport;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

/// A palette as `0x00RRGGBB` words (what `softbuffer` takes), 256 entries so
/// any index is valid; indices past the palette show black.
pub type PackedPalette = [u32; 256];

/// Packs `palette` for [`upscale_indexed`].
pub fn pack_palette(palette: &[[u8; 3]]) -> PackedPalette {
    let mut packed = [0; 256];
    for (dst, [r, g, b]) in packed.iter_mut().zip(palette) {
        *dst = u32::from(*r) << 16 | u32::from(*g) << 8 | u32::from(*b);
    }
    packed
}

/// Draws a palette-indexed `frame` of `size` into `out`, a `window`-sized
/// buffer of `0x00RRGGBB` pixels, row-major: integer nearest-neighbor scale,
/// centered, everything else black. Matches the GPU blit pixel for pixel.
pub fn upscale_indexed(
    frame: &[u8],
    size: (u32, u32),
    palette: &PackedPalette,
    window: (u32, u32),
    out: &mut [u32],
) {
    let (ww, wh) = (window.0 as usize, window.1 as usize);
    let (fw, fh) = (size.0 as usize, size.1 as usize);
    debug_assert_eq!(out.len(), ww * wh);
    debug_assert_eq!(frame.len(), fw * fh);
    out.fill(0);
    if fw == 0 || fh == 0 {
        return;
    }
    let v = integer_viewport(size, window);
    let scale = v.scale as usize;
    // Window columns covered by the frame, and the frame column each starts at.
    let x0 = v.x.max(0) as usize;
    let x1 = (v.x + v.width as i32).clamp(0, ww as i32) as usize;
    for wy in 0..wh {
        let fy = wy as i32 - v.y;
        if fy < 0 || fy >= v.height as i32 {
            continue;
        }
        let row = &frame[(fy as usize / scale) * fw..][..fw];
        let dst = &mut out[wy * ww..][..ww];
        // A row repeats the one above it inside a scaled pixel: copy it.
        if !(fy as usize).is_multiple_of(scale) && wy > 0 {
            let (above, here) = out.split_at_mut(wy * ww);
            here[x0..x1].copy_from_slice(&above[(wy - 1) * ww + x0..(wy - 1) * ww + x1]);
            continue;
        }
        for (wx, px) in dst.iter_mut().enumerate().take(x1).skip(x0) {
            let fx = (wx as i32 - v.x) as usize / scale;
            *px = palette[usize::from(row[fx])];
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("software presentation failed: {0}")]
pub struct SoftPresentError(String);

/// Shows palette-indexed frames in a window with no GPU involved.
pub struct SoftPresenter<W: HasDisplayHandle + HasWindowHandle> {
    surface: softbuffer::Surface<W, W>,
    size: (u32, u32),
    palette: PackedPalette,
}

impl<W: HasDisplayHandle + HasWindowHandle + Clone> SoftPresenter<W> {
    pub fn new(window: W, size: (u32, u32)) -> Result<Self, SoftPresentError> {
        let err = |e: softbuffer::SoftBufferError| SoftPresentError(e.to_string());
        let context = softbuffer::Context::new(window.clone()).map_err(err)?;
        let surface = softbuffer::Surface::new(&context, window).map_err(err)?;
        let mut presenter = Self {
            surface,
            size: (0, 0),
            palette: [0; 256],
        };
        presenter.resize(size.0, size.1);
        tracing::info!("software presentation ready (no GPU)");
        Ok(presenter)
    }

    pub fn set_palette(&mut self, palette: &[[u8; 3]]) {
        self.palette = pack_palette(palette);
    }

    /// Call when the window's client area changes size. Zero sizes (a
    /// minimized window) are ignored.
    pub fn resize(&mut self, width: u32, height: u32) {
        let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return;
        };
        match self.surface.resize(w, h) {
            Ok(()) => self.size = (width, height),
            Err(e) => tracing::warn!("software surface resize failed: {e}"),
        }
    }

    /// Shows a palette-indexed `frame` of `size` in the window.
    pub fn present(&mut self, frame: &[u8], size: (u32, u32)) -> Result<(), SoftPresentError> {
        engine_core::profile_scope!("present_soft");
        if self.size.0 == 0 || self.size.1 == 0 {
            return Ok(()); // minimized
        }
        let err = |e: softbuffer::SoftBufferError| SoftPresentError(e.to_string());
        let mut buffer = self.surface.buffer_mut().map_err(err)?;
        upscale_indexed(frame, size, &self.palette, self.size, &mut buffer);
        buffer.present().map_err(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_scale_fills_the_window() {
        let palette = pack_palette(&[[0, 0, 0], [255, 0, 0], [0, 0, 255]]);
        // 2x1 frame: red, blue; 4x2 window: scale 2.
        let mut out = vec![7; 8];
        upscale_indexed(&[1, 2], (2, 1), &palette, (4, 2), &mut out);
        let (r, b) = (0xff0000, 0x0000ff);
        assert_eq!(out, [r, r, b, b, r, r, b, b]);
    }

    #[test]
    fn letterbox_is_black_and_centered() {
        let palette = pack_palette(&[[0, 0, 0], [255, 255, 255]]);
        // 1x1 white frame in a 5x3 window: scale 3, centered at x = 1.
        let mut out = vec![9; 15];
        upscale_indexed(&[1], (1, 1), &palette, (5, 3), &mut out);
        let w = 0xffffff;
        assert_eq!(out, [0, w, w, w, 0, 0, w, w, w, 0, 0, w, w, w, 0]);
    }

    #[test]
    fn small_window_crops_around_the_center() {
        let palette = pack_palette(&[[0, 0, 0], [0, 0, 1], [0, 0, 2], [0, 0, 3]]);
        // 4x1 frame [0 1 2 3] in a 2x1 window: scale 1, shows the middle two.
        let mut out = vec![9; 2];
        upscale_indexed(&[0, 1, 2, 3], (4, 1), &palette, (2, 1), &mut out);
        assert_eq!(out, [1, 2]);
    }

    #[test]
    fn indices_past_the_palette_are_black() {
        let palette = pack_palette(&[[255, 255, 255]]);
        let mut out = vec![9; 1];
        upscale_indexed(&[200], (1, 1), &palette, (1, 1), &mut out);
        assert_eq!(out, [0]);
    }
}
