// The water surface: the grid displaced by the shared wave function
// (engine-core `waves.rs`). Shared by every render path's water shader so
// all paths draw exactly the same sea. Uses group 1.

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
    // Camera-relative position -> dry-box space (inside is -1..1 on every
    // axis); x of `dry_on` is 1 when there is a dry box.
    dry: mat4x4<f32>,
    dry_on: vec4<f32>,
};

@group(1) @binding(0) var<uniform> water: Water;

fn wave_height(local: vec2<f32>) -> f32 {
    var h = 0.0;
    for (var i = 0u; i < 4u; i = i + 1u) {
        let w = water.waves[i];
        h = h + w.w * sin(w.z * (w.x * local.x + w.y * local.y) + water.phases[i]);
    }
    return h;
}

// Camera-relative world position of a water grid vertex (quantized position).
fn water_world(position: vec4<f32>) -> vec3<f32> {
    let local = water.dequant_min.xz + position.xz * water.dequant_extent.xz;
    let rel = water.origin.xyz + vec3<f32>(local.x, 0.0, local.y);
    let dist = length(rel.xz);
    let span = max(water.fade.y - water.fade.x, 0.001);
    let fade = clamp((water.fade.y - dist) / span, 0.0, 1.0);
    return vec3<f32>(rel.x, rel.y + wave_height(local) * fade, rel.z);
}

// One normal per facet: the plane through this pixel's neighbours.
fn facet_normal(world: vec3<f32>) -> vec3<f32> {
    let c = cross(dpdx(world), dpdy(world));
    var n = vec3<f32>(0.0, 1.0, 0.0);
    if (dot(c, c) > 1e-12) {
        n = normalize(c);
    }
    if (n.y < 0.0) {
        n = -n;
    }
    return n;
}

// Whether a camera-relative point is inside the dry box (no sea there: the
// inside of a hull).
fn is_dry(world: vec3<f32>) -> bool {
    if (water.dry_on.x < 0.5) {
        return false;
    }
    let q = water.dry * vec4<f32>(world, 1.0);
    return all(abs(q.xyz) < vec3<f32>(1.0));
}
