// Retro-path sky and stars. Appended to look.wgsl.
//
// Sky: a fullscreen pass; each pixel's elevation picks a step along the sky
// ramp through the shared look algorithm (light = 1 - elevation / gradient,
// fog = haze). Matches the CPU `Look::shade(sky, sky_light(..), haze, ..)`.
//
// Stars: single-pixel points at infinity. Each twinkles by stepping one
// color dimmer along the star ramp and back; no smooth fades.

struct Sky {
    // Inverse of (projection * view rotation): NDC to view direction.
    inv_view_proj: mat4x4<f32>,
    // x: gradient (radians); y: haze 0..1; z: star visibility 0..1;
    // w: twinkle clock (cycles).
    params: vec4<f32>,
    // x: sky ramp; y: star ramp.
    iparams: vec4<u32>,
};

@group(1) @binding(0) var<uniform> sky: Sky;

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    let ndc = uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    var out: SkyOut;
    out.clip = vec4<f32>(ndc, 1.0, 1.0);
    out.ndc = ndc;
    return out;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) u32 {
    let p = sky.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let dir = normalize(p.xyz / p.w);
    let elevation = asin(clamp(dir.y, -1.0, 1.0));
    let light = 1.0 - clamp(elevation / max(sky.params.x, 0.0001), 0.0, 1.0);
    let color = shade_lit(ramp_row(sky.iparams.x, 0u), light, sky.params.y, frame.iparams.x, in.clip);
    return glow_over(color, dir, in.clip);
}

struct StarOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) color: u32,
};

@vertex
fn vs_star(@location(0) dir_rank: vec4<f32>, @location(1) star: vec4<f32>) -> StarOut {
    var out: StarOut;
    out.color = 0u;
    if (dir_rank.w >= sky.params.z) {
        out.clip = vec4<f32>(2.0, 2.0, 2.0, 1.0); // hidden: outside the view
        return out;
    }
    // A direction (w = 0) projects to infinity; pull depth just inside the far plane.
    let c = frame.view_proj * vec4<f32>(dir_rank.xyz, 0.0);
    out.clip = vec4<f32>(c.xy, c.w * 0.9999, c.w);

    let ramp = min(ramp_row(sky.iparams.y, 0u), u32(textureDimensions(ramps).y) - 1u);
    let last = ramp_entry(ramp, 0u) - 1u;
    let base = u32(floor(star.x * f32(last)));
    // Triangle wave 0..1..0; the dimmer half of each cycle is one step darker.
    let tw = abs(fract(sky.params.w * star.z + star.y) * 2.0 - 1.0);
    let step = min(base + select(0u, 1u, tw > 0.5), last);
    out.color = ramp_entry(ramp, 2u + step);
    return out;
}

@fragment
fn fs_star(in: StarOut) -> @location(0) u32 {
    // Haze hides stars with the same banded dither as fog.
    let bands = f32(frame.iparams.y);
    let density = floor(clamp(sky.params.y, 0.0, 1.0) * bands + 0.5) / bands;
    if (bayer(vec2<u32>(floor(in.clip.xy))) < density) {
        discard;
    }
    return in.color;
}
