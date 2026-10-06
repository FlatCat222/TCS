// Retro-path water: the grid displaced by the shared wave function
// (engine-core `waves.rs`), flat-shaded per facet. Appended to look.wgsl.

struct Water {
    // Camera-relative position of the grid origin (snapped world center at sea level).
    origin: vec4<f32>,
    // Grid mesh dequantization: local = min + q * extent.
    dequant_min: vec4<f32>,
    dequant_extent: vec4<f32>,
    // Per wave: x, y = travel direction (x, z); z = wavenumber k; w = amplitude.
    waves: array<vec4<f32>, 4>,
    // Per wave: phase at the grid origin and current time (folded on the CPU in f64).
    phases: vec4<f32>,
    // x: fade start; y: fade end (wave height fades out with distance).
    fade: vec4<f32>,
    // x: ramp id.
    ramp: vec4<u32>,
};

@group(1) @binding(0) var<uniform> water: Water;

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
};

fn wave_height(local: vec2<f32>) -> f32 {
    var h = 0.0;
    for (var i = 0u; i < 4u; i = i + 1u) {
        let w = water.waves[i];
        h = h + w.w * sin(w.z * (w.x * local.x + w.y * local.y) + water.phases[i]);
    }
    return h;
}

@vertex
fn vs_main(@location(0) position: vec4<f32>) -> VertexOut {
    let local = water.dequant_min.xz + position.xz * water.dequant_extent.xz;
    let rel = water.origin.xyz + vec3<f32>(local.x, 0.0, local.y);
    let dist = length(rel.xz);
    let span = max(water.fade.y - water.fade.x, 0.001);
    let fade = clamp((water.fade.y - dist) / span, 0.0, 1.0);
    let world = vec3<f32>(rel.x, rel.y + wave_height(local) * fade, rel.z);
    var out: VertexOut;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.world = world;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) u32 {
    // One normal per facet: the plane through this pixel's neighbours.
    let c = cross(dpdx(in.world), dpdy(in.world));
    var n = vec3<f32>(0.0, 1.0, 0.0);
    if (dot(c, c) > 1e-12) {
        n = normalize(c);
    }
    if (n.y < 0.0) {
        n = -n;
    }
    return shade(water.ramp.x, n, in.world, in.clip);
}
