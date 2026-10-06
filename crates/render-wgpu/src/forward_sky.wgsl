// Forward-path sky: a smooth gradient, smoothly hazed. Appended to forward.wgsl.

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> SkyOut {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    let ndc = uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    var out: SkyOut;
    out.clip = vec4<f32>(ndc, 1.0, 1.0);
    out.ndc = ndc;
    return out;
}

@fragment
fn fs_main(in: SkyOut) -> @location(0) vec4<f32> {
    let p = frame.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let dir = normalize(p.xyz / p.w);
    let t = clamp(asin(clamp(dir.y, -1.0, 1.0)) / max(frame.sky.x, 0.0001), 0.0, 1.0);
    let sky = mix(frame.sky_horizon.rgb, frame.sky_zenith.rgb, t);
    return vec4<f32>(mix(sky, frame.fog_color.rgb, clamp(frame.sky.y, 0.0, 1.0)), 1.0);
}
