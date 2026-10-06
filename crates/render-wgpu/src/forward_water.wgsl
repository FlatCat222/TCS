// Forward-path water. Appended to forward.wgsl + waves.wgsl.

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
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return lit_color(water.ramp.x, facet_normal(in.world), in.world);
}
