// The forward path's shared frame data and lighting: smooth light, smooth
// fog, full color, no palette. A deliberately plain second look, so live
// switching is visibly proven (handoff section 9, item 6).

struct Frame {
    view_proj: mat4x4<f32>,
    // Inverse of view_proj (camera-relative), for the sky.
    inv_view_proj: mat4x4<f32>,
    // xyz: direction the light travels; w: intensity.
    light: vec4<f32>,
    // x: ambient; y: fog start; z: fog end.
    params: vec4<f32>,
    fog_color: vec4<f32>,
    sky_horizon: vec4<f32>,
    sky_zenith: vec4<f32>,
    // x: gradient (radians); y: haze.
    sky: vec4<f32>,
    // Per ramp: rgb = the ramp's brightest color; a = 1 if emissive.
    albedo: array<vec4<f32>, 256>,
};

@group(0) @binding(0) var<uniform> frame: Frame;

// `draw.x` is light added to the scene's, `draw.y` scales the fog.
fn lit_color(ramp: u32, normal: vec3<f32>, world: vec3<f32>, draw: vec2<f32>) -> vec4<f32> {
    let a = frame.albedo[min(ramp, 255u)];
    var light = clamp(clamp(frame.params.x + frame.light.w * max(dot(normal, -frame.light.xyz), 0.0), 0.0, 1.0) + draw.x, 0.0, 1.0);
    if (a.a > 0.5) {
        light = 1.0;
    }
    let range = frame.params.z - frame.params.y;
    let dist = length(world);
    var fog = 0.0;
    if (range <= 0.0) {
        fog = select(0.0, 1.0, dist >= frame.params.z);
    } else {
        fog = clamp((dist - frame.params.y) / range, 0.0, 1.0);
    }
    fog = fog * draw.y;
    return vec4<f32>(mix(a.rgb * light, frame.fog_color.rgb, fog), 1.0);
}
