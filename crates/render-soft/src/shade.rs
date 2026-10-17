//! Per-pixel shading through the look's CPU reference (render-api `look`),
//! with the GPU's handling of out-of-range ramps.

use engine_render_api::look::TintId;
use engine_render_api::{Look, RampId};

/// The ordered-dither density of the fog band for an unbanded factor `fog`.
pub(crate) fn fog_density(look: &Look, fog: f32) -> f32 {
    let bands = look.fog_bands() as f32;
    (fog.clamp(0.0, 1.0) * bands + 0.5).floor() / bands
}

/// `Look::shade`, for any material and tint (an out-of-range ramp row is
/// clamped to the last, as the GPU's ramp table lookup does). Without
/// materials the surface shows palette index 0 (as the GPU's empty ramp
/// table does).
#[allow(clippy::too_many_arguments)]
pub(crate) fn shade(
    look: &Look,
    material: RampId,
    tint: TintId,
    light: f32,
    fog: f32,
    fog_color: u8,
    x: u32,
    y: u32,
) -> u8 {
    if !look.ramps().is_empty() {
        look.shade(material, tint, light, fog, fog_color, x, y)
    } else if look.bayer(x, y) < fog_density(look, fog) {
        fog_color
    } else {
        0
    }
}
