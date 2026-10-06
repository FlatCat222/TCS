// Palette lookup and integer nearest-neighbor upscale (render-api `upscale`).
// Downlevel-safe: uniforms and textureLoad only.

struct Params {
    // x, y: top-left of the scaled frame in target pixels; z: integer scale.
    offset_scale: vec4<f32>,
    // x, y: frame size in low-res pixels.
    frame_size: vec4<u32>,
    palette: array<vec4<f32>, 256>,
};

@group(0) @binding(0) var frame: texture_2d<u32>;
@group(0) @binding(1) var<uniform> params: Params;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the whole target.
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = floor((pos.xy - params.offset_scale.xy) / params.offset_scale.z);
    let size = vec2<f32>(params.frame_size.xy);
    if (p.x < 0.0 || p.y < 0.0 || p.x >= size.x || p.y >= size.y) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0); // letterbox
    }
    let index = textureLoad(frame, vec2<i32>(p), 0).r;
    return params.palette[index];
}

