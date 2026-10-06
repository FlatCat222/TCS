// Full-color frames from non-retro render paths: shown 1:1, no palette, no
// upscale (those paths render at window resolution).

@group(0) @binding(0) var frame: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

fn load(pos: vec4<f32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(frame));
    let p = min(vec2<i32>(floor(pos.xy)), size - vec2<i32>(1, 1));
    return textureLoad(frame, p, 0);
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return load(pos);
}

// For sRGB surfaces: the frame holds display (sRGB-encoded) values; convert
// to linear so the surface's encoding gives back the same bytes.
fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let low = c / 12.92;
    let high = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(high, low, c <= vec3<f32>(0.04045));
}

@fragment
fn fs_main_srgb(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let c = load(pos);
    return vec4<f32>(srgb_to_linear(c.rgb), c.a);
}
