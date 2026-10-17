// Forward-path meshes. Appended to forward.wgsl.

struct Draw {
    model: mat4x4<f32>,
    normal: mat4x4<f32>,
    // x: light added to the scene's; y: fog scale; z: that light's tint
    // (`DrawItem`).
    extra: vec4<f32>,
};

@group(1) @binding(0) var<uniform> draw: Draw;

struct VertexIn {
    @location(0) position: vec4<f32>,
    @location(1) normal: vec4<f32>,
    @location(2) ramp: vec4<u32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) @interpolate(flat) normal: vec3<f32>,
    @location(2) @interpolate(flat) ramp: u32,
    @location(3) @interpolate(flat) extra: vec3<f32>,
};

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    let world = draw.model * vec4<f32>(v.position.xyz, 1.0);
    var out: VertexOut;
    out.clip = frame.view_proj * world;
    out.world = world.xyz;
    out.normal = normalize((draw.normal * vec4<f32>(v.normal.xyz, 0.0)).xyz);
    out.ramp = v.ramp.x;
    out.extra = draw.extra.xyz;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return lit_color(in.ramp, in.normal, in.world, in.extra.xy);
}
