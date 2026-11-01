// The retro look, shared by every retro-path shader (meshes, water). It is
// the algorithm specified in engine-render-api `look.rs` (D-034) step for
// step, so output matches the CPU reference `Look::shade`. Change both
// together. Each pipeline's shader is this file followed by its own file.
//
// Downlevel-safe (OpenGL ES 3.0): uniforms, an integer texture, flat
// interpolation; no storage buffers, no compute.

struct Frame {
    view_proj: mat4x4<f32>,
    // xyz: direction the light travels (normalized); w: intensity.
    light: vec4<f32>,
    // x: ambient; y: fog start; z: fog end; w: dither strength.
    params: vec4<f32>,
    // x: fog color index; y: fog bands; z: Bayer matrix size; w: tint count
    // (low 16 bits) and the scene's tint (high 16 bits).
    iparams: vec4<u32>,
    // Bayer thresholds, row-major, four per vec4.
    bayer: array<vec4<f32>, 16>,
    // The horizon glow (render-api `glow`, D-102). xy: toward it (world x,
    // z, unit); z: the cosine of its width; w: the sine of its height.
    glow: vec4<f32>,
    // x: strength 0..1 (0: no glow); y: the glow ramp's row; z: the sine of
    // its center's elevation.
    glow_s: vec4<f32>,
    // The baked light's channels (D-109): their scales, then their tints.
    channel_scale: array<vec4<f32>, 2>,
    channel_tint: array<vec4<u32>, 2>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
// Row r = ramp r. Column 0: length; column 1: emissive (0/1); columns 2..: palette indices.
@group(0) @binding(1) var ramps: texture_2d<u32>;

fn bayer(xy: vec2<u32>) -> f32 {
    let m = frame.iparams.z;
    let i = (xy.y % m) * m + (xy.x % m);
    return frame.bayer[i / 4u][i % 4u];
}

// The ramp row for `material` lit with `tint` (`Look::ramp`; clamped to the
// table in `shade_lit`).
fn ramp_row(material: u32, tint: u32) -> u32 {
    return material * (frame.iparams.w & 0xffffu) + tint;
}

fn ramp_entry(ramp: u32, column: u32) -> u32 {
    return textureLoad(ramps, vec2<i32>(i32(column), i32(ramp)), 0).r;
}

// Palette index for `ramp_in` at light level `light_in`, dithered with
// `threshold`: steps 1 and 2 of `Look::lit_color`.
fn lit_index(ramp_in: u32, light_in: f32, threshold: f32) -> u32 {
    let ramp = min(ramp_in, u32(textureDimensions(ramps).y) - 1u);
    var light = clamp(light_in, 0.0, 1.0);
    if (ramp_entry(ramp, 1u) != 0u) {
        light = 1.0; // emissive
    }

    // 2. Ramp step, rounded with ordered dithering.
    let last = ramp_entry(ramp, 0u) - 1u;
    let s = (1.0 - light) * f32(last);
    let base = floor(s);
    let t = 0.5 + (threshold - 0.5) * frame.params.w;
    var step = u32(base);
    if (s - base > t) {
        step = step + 1u;
    }
    return ramp_entry(ramp, 2u + min(step, last));
}

// The glow's unbanded strength along the unit world direction `dir`
// (`GlowFrame::factor`).
fn glow_factor(dir: vec3<f32>) -> f32 {
    let flat_len = sqrt(dir.x * dir.x + dir.z * dir.z);
    if (frame.glow_s.x <= 0.0 || flat_len < 1e-6) {
        return 0.0;
    }
    let cos_angle = (dir.x * frame.glow.x + dir.z * frame.glow.y) / flat_len;
    let across = max((cos_angle - frame.glow.z) / max(1.0 - frame.glow.z, 1e-6), 0.0);
    let up = max(1.0 - abs(dir.y - frame.glow_s.z) / max(frame.glow.w, 1e-6), 0.0);
    return frame.glow_s.x * min(across, 1.0) * up;
}

// `base` with the glow drawn over it, along the unit world direction `dir`
// at framebuffer position `frag` (render-api `glow::over`).
fn glow_over(base: u32, dir: vec3<f32>, frag: vec4<f32>) -> u32 {
    let g = glow_factor(dir);
    if (g <= 0.0) {
        return base;
    }
    let threshold = bayer(vec2<u32>(floor(frag.xy)));
    let bands = f32(frame.iparams.y);
    if (threshold < floor(g * bands + 0.5) / bands) {
        return lit_index(u32(frame.glow_s.y), g, threshold);
    }
    return base;
}

// Palette index for `ramp_in` at light level `light_in` with unbanded fog
// factor `fog` in `fog_color`, at framebuffer position `frag`. Mirrors the
// CPU `Look::shade(ramp, light, fog, fog_color, x, y)` exactly.
fn shade_lit(ramp_in: u32, light_in: f32, fog: f32, fog_color: u32, frag: vec4<f32>) -> u32 {
    let threshold = bayer(vec2<u32>(floor(frag.xy)));
    let lit = lit_index(ramp_in, light_in, threshold);

    // 3. Banded fog as an ordered-dither density.
    let bands = f32(frame.iparams.y);
    let density = floor(clamp(fog, 0.0, 1.0) * bands + 0.5) / bands;
    if (threshold < density) {
        return fog_color;
    }
    return lit;
}

// Baked light at a pixel (`look::baked_light`, D-109): from its eight
// interpolated levels (0..1), the sum of each channel's scale times its level, clamped,
// and the tint of the channel giving the most (channel 0's when none does).
struct Baked {
    level: f32,
    tint: u32,
};

fn baked_light(l0: vec4<f32>, l1: vec4<f32>) -> Baked {
    var sum = 0.0;
    var most = 0.0;
    var tint = frame.channel_tint[0].x;
    for (var c = 0u; c < 8u; c = c + 1u) {
        var level = l0[c % 4u];
        if (c >= 4u) {
            level = l1[c % 4u];
        }
        let light = frame.channel_scale[c / 4u][c % 4u] * level;
        sum = sum + light;
        if (light > most) {
            most = light;
            tint = frame.channel_tint[c / 4u][c % 4u];
        }
    }
    return Baked(clamp(sum, 0.0, 1.0), tint);
}

// Palette index for a surface of `material` with world-space unit `normal`,
// at camera-relative position `world`, drawn at framebuffer position `frag`.
// `draw.x` is light added to the scene's (`DrawItem::light`), `draw.y` scales
// the fog (`DrawItem::fog`), `draw.z` is that light's tint (`DrawItem::tint`).
fn shade(material: u32, normal: vec3<f32>, world: vec3<f32>, frag: vec4<f32>, draw: vec3<f32>) -> u32 {
    // 1. Light level: ambient + intensity * max(0, dot(n, -dir)), clamped
    // like `look::light_level`.
    let scene = clamp(frame.params.x + frame.light.w * max(dot(normal, -frame.light.xyz), 0.0), 0.0, 1.0);
    return shade_scene(material, scene, frame.iparams.w >> 16u, world, frag, draw);
}

// `shade` from the scene's light level `scene` in tint `scene_tint` (a baked
// surface's interpolated baked level and its tint, D-109): the draw's own
// light is added, and its tint wins where it is the stronger
// (`look::draw_light`).
fn shade_scene(material: u32, scene: f32, scene_tint: u32, world: vec3<f32>, frag: vec4<f32>, draw: vec3<f32>) -> u32 {
    let light = scene + draw.x;
    let tint = select(scene_tint, u32(draw.z), draw.x > scene);
    let ramp = ramp_row(material, tint);
    // Fog factor from distance (linear between start and end).
    let range = frame.params.z - frame.params.y;
    let dist = length(world);
    var fog = 0.0;
    if (range <= 0.0) {
        fog = select(0.0, 1.0, dist >= frame.params.z);
    } else {
        fog = clamp((dist - frame.params.y) / range, 0.0, 1.0);
    }
    // The fog takes the glow's colors where there is one (D-102).
    var fog_color = frame.iparams.x;
    if (fog > 0.0 && dist > 0.0) {
        fog_color = glow_over(fog_color, world / dist, frag);
    }
    return shade_lit(ramp, light, fog * draw.y, fog_color, frag);
}
