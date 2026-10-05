//! Integer upscaling rules (handoff section 7, rule 1).
//!
//! The low-res frame is shown at the largest whole-number scale that fits
//! the window, with nearest-neighbor sampling, centered, and letterboxed
//! with black bars. Never a fractional scale, so every low-res pixel is the
//! same size on screen. If the window is smaller than the frame, the scale is
//! 1 and the frame is cropped evenly around its center.

/// The internal resolution cap. Higher settings may raise resolution up to
/// this, never beyond, so the look is never lost.
pub const MAX_INTERNAL_RESOLUTION: (u32, u32) = (640, 360);

/// Where the scaled frame lands in the window, in window pixels. `x` and `y`
/// can be negative when the frame is cropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: u32,
}

/// Computes the integer-scaled, centered viewport for a `frame` of the given
/// size inside a `window`.
pub fn integer_viewport(frame: (u32, u32), window: (u32, u32)) -> Viewport {
    let (fw, fh) = (frame.0.max(1), frame.1.max(1));
    let scale = (window.0 / fw).min(window.1 / fh).max(1);
    let (width, height) = (fw * scale, fh * scale);
    Viewport {
        x: (window.0 as i32 - width as i32) / 2,
        y: (window.1 as i32 - height as i32) / 2,
        width,
        height,
        scale,
    }
}

/// Clamps a requested internal resolution to [`MAX_INTERNAL_RESOLUTION`],
/// keeping it at least 1x1.
pub fn clamp_internal_resolution(requested: (u32, u32)) -> (u32, u32) {
    (
        requested.0.clamp(1, MAX_INTERNAL_RESOLUTION.0),
        requested.1.clamp(1, MAX_INTERNAL_RESOLUTION.1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_multiple_fills_window() {
        let v = integer_viewport((320, 180), (1920, 1080));
        assert_eq!(
            v,
            Viewport {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
                scale: 6
            }
        );
    }

    #[test]
    fn non_multiple_letterboxes_centered() {
        // 1280x720 / 320x180 = 4 exactly; 1366x768 fits 4x (1280x720) with bars.
        let v = integer_viewport((320, 180), (1366, 768));
        assert_eq!(v.scale, 4);
        assert_eq!((v.width, v.height), (1280, 720));
        assert_eq!((v.x, v.y), (43, 24));
    }

    #[test]
    fn ultrawide_pillarboxes() {
        let v = integer_viewport((320, 180), (3440, 1440));
        assert_eq!(v.scale, 8);
        assert_eq!((v.x, v.y), (440, 0));
    }

    #[test]
    fn tiny_window_crops_at_scale_one() {
        let v = integer_viewport((320, 180), (200, 100));
        assert_eq!(
            v,
            Viewport {
                x: -60,
                y: -40,
                width: 320,
                height: 180,
                scale: 1
            }
        );
    }

    #[test]
    fn internal_resolution_is_capped() {
        assert_eq!(clamp_internal_resolution((1920, 1080)), (640, 360));
        assert_eq!(clamp_internal_resolution((320, 180)), (320, 180));
        assert_eq!(clamp_internal_resolution((0, 0)), (1, 1));
    }
}
