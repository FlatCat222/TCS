// Retro-path meshes: flat-shaded ramp meshes. Appended to look.wgsl.

struct Draw {
    // Mesh space (quantized 0..1) to camera-relative world.
    model: mat4x4<f32>,
    // Rotates normals to world (upper 3x3 used).
    normal: mat4x4<f32>,
    // x: light added to the scene's; y: fog scale; z: that light's tint
    // (`DrawItem`); w: 1 for a baked mesh (D-109).
    extra: vec4<f32>,
};

@group(1) @binding(0) var<uniform> draw: Draw;

struct VertexIn {
    @location(0) position: vec4<f32>, // Unorm16x4: quantized position in 0..1
    @location(1) normal: vec4<f32>,   // Snorm8x4
    @location(2) ramp: vec4<u32>,     // Uint8x4: x = ramp id
    // Baked light (D-109): eight levels, 0..1 (zeros when not baked).
    @location(3) light0: vec4<f32>,
    @location(4) light1: vec4<f32>,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) @interpolate(flat) normal: vec3<f32>,
    @location(2) @interpolate(flat) ramp: u32,
    @location(3) @interpolate(flat) extra: vec4<f32>,
    // A baked mesh's levels, every channel, interpolated (perspective-correct)
    // and mixed per pixel (D-109).
    @location(4) light0: vec4<f32>,
    @location(5) light1: vec4<f32>,
};

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    let world = draw.model * vec4<f32>(v.position.xyz, 1.0);
    var out: VertexOut;
    out.clip = frame.view_proj * world;
    out.world = world.xyz;
    out.normal = normalize((draw.normal * vec4<f32>(v.normal.xyz, 0.0)).xyz);
    out.ramp = v.ramp.x;
    out.extra = draw.extra;
    out.light0 = v.light0;
    out.light1 = v.light1;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) u32 {
    if (in.extra.w > 0.5) {
        let baked = baked_light(in.light0, in.light1);
        return shade_scene(in.ramp, baked.level, baked.tint, in.world, in.clip, in.extra.xyz);
    }
    return shade(in.ramp, in.normal, in.world, in.clip, in.extra.xyz);
}
