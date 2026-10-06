// The retro path. Outputs one palette index per pixel.
//
// The fragment stage implements the look algorithm specified in
// engine-render-api `look.rs` (D-034) step for step, so its output matches
// the CPU reference `Look::shade`. Change both together.
//
// Downlevel-safe (OpenGL ES 3.0): uniforms, an integer texture, flat
// interpolation; no storage buffers, no compute.

struct Frame {
    view_proj: mat4x4<f32>,
    // xyz: direction the light travels (normalized); w: intensity.
    light: vec4<f32>,
    // x: ambient; y: fog start; z: fog end; w: dither strength.
    params: vec4<f32>,
    // x: fog color index; y: fog bands; z: Bayer matrix size.
    iparams: vec4<u32>,
    // Bayer thresholds, row-major, four per vec4.
    bayer: array<vec4<f32>, 16>,
};

struct Draw {
    // Mesh space (quantized 0..1) to camera-relative world.
    model: mat4x4<f32>,
    // Rotates normals to world (upper 3x3 used).
    normal: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
// Row r = ramp r. Column 0: length; column 1: emissive (0/1); columns 2..: palette indices.
@group(0) @binding(1) var ramps: texture_2d<u32>;
@group(1) @binding(0) var<uniform> draw: Draw;

struct VertexIn {
    @location(0) position: vec4<f32>, // Unorm16x4: quantized position in 0..1
    @location(1) normal: vec4<f32>,   // Snorm8x4
    @location(2) ramp: vec4<u32>,     // Uint8x4: x = ramp id
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) @interpolate(flat) normal: vec3<f32>,
    @location(2) @interpolate(flat) ramp: u32,
};

@vertex
fn vs_main(v: VertexIn) -> VertexOut {
    let world = draw.model * vec4<f32>(v.position.xyz, 1.0);
    var out: VertexOut;
    out.clip = frame.view_proj * world;
    out.world = world.xyz;
    out.normal = normalize((draw.normal * vec4<f32>(v.normal.xyz, 0.0)).xyz);
    out.ramp = v.ramp.x;
    return out;
}

fn bayer(xy: vec2<u32>) -> f32 {
    let m = frame.iparams.z;
    let i = (xy.y % m) * m + (xy.x % m);
    return frame.bayer[i / 4u][i % 4u];
}

fn ramp_entry(ramp: u32, column: u32) -> u32 {
    return textureLoad(ramps, vec2<i32>(i32(column), i32(ramp)), 0).r;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) u32 {
    let xy = vec2<u32>(floor(in.clip.xy));
    let threshold = bayer(xy);
    let ramp = min(in.ramp, u32(textureDimensions(ramps).y) - 1u);

    // 1. Light level: ambient + intensity * max(0, dot(n, -dir)), clamped.
    var light = clamp(frame.params.x + frame.light.w * max(dot(in.normal, -frame.light.xyz), 0.0), 0.0, 1.0);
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
    let lit = ramp_entry(ramp, 2u + min(step, last));

    // 3. Banded fog as an ordered-dither density.
    let range = frame.params.z - frame.params.y;
    let dist = length(in.world);
    var fog = 0.0;
    if (range <= 0.0) {
        fog = select(0.0, 1.0, dist >= frame.params.z);
    } else {
        fog = clamp((dist - frame.params.y) / range, 0.0, 1.0);
    }
    let bands = f32(frame.iparams.y);
    let density = floor(fog * bands + 0.5) / bands;
    if (threshold < density) {
        return frame.iparams.x;
    }
    return lit;
}
