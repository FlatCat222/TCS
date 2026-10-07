//! Per-pixel shading through the look's CPU reference (render-api `look`),
//! with the GPU's handling of out-of-range ramps.

use engine_render_api::{Look, RampId};

/// `ramp`, clamped to the last ramp like the GPU's ramp table lookup.
/// `None` when the look has no ramps at all.
pub(crate) fn clamp_ramp(look: &Look, ramp: RampId) -> Option<RampId> {
    let count = look.ramps().len();
    (count > 0).then(|| ramp.min((count - 1) as RampId))
}

/// The ordered-dither density of the fog band for an unbanded factor `fog`.
pub(crate) fn fog_density(look: &Look, fog: f32) -> f32 {
    let bands = look.fog_bands() as f32;
    (fog.clamp(0.0, 1.0) * bands + 0.5).floor() / bands
}

/// `Look::shade`, for any ramp id. Without ramps the surface shows palette
/// index 0 (as the GPU's empty ramp table does).
pub(crate) fn shade(
    look: &Look,
    ramp: RampId,
    light: f32,
    fog: f32,
    fog_color: u8,
    x: u32,
    y: u32,
) -> u8 {
    match clamp_ramp(look, ramp) {
        Some(ramp) => look.shade(ramp, light, fog, fog_color, x, y),
        None if look.bayer(x, y) < fog_density(look, fog) => fog_color,
        None => 0,
    }
}
