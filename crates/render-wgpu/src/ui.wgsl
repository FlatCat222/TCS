// The in-game UI overlay for the retro path (D-077): the UI is drawn on the
// CPU by render-api `ui::draw` into a palette-index buffer where 255 means
// "nothing here"; this pass copies the other pixels over the frame.
// Downlevel-safe: one integer texture, textureLoad, discard.

@group(0) @binding(0) var ui: texture_2d<u32>;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the whole frame.
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) u32 {
    let index = textureLoad(ui, vec2<i32>(floor(pos.xy)), 0).r;
    if (index == 255u) {
        discard;
    }
    return index;
}
