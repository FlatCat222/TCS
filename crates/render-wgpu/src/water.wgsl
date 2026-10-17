// Retro-path water, flat-shaded per facet. Appended to look.wgsl + waves.wgsl.

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn vs_main(@location(0) position: vec4<f32>) -> VertexOut {
    let world = water_world(position);
    var out: VertexOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) u32 {
    // Derivatives first (they need every pixel), then skip the dry box.
    let n = facet_normal(in.world);
    if (is_dry(in.world)) {
        discard;
    }
    return shade(water.ramp.x, n, in.world, in.clip, vec3<f32>(0.0, 1.0, 0.0));
}
