// The cheap-video look for the retro path (D-087): the same arithmetic as
// render-api `vhs::pixel`, reading the scene (rendered into its own index
// texture) and writing the frame. Integers only, so it matches the CPU
// reference exactly. Downlevel-safe: one uniform buffer, one integer
// texture, textureLoad.

struct Params {
    // seed, snow, band_snow, jitter (thresholds out of 65536)
    a: vec4<u32>,
    // the four snow colors
    colors: vec4<u32>,
    // bleed, band_top (an i32, bitcast), band_rows, band_shift
    c: vec4<u32>,
    // frame width, height
    d: vec4<u32>,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var scene: texture_2d<u32>;

@vertex
fn vs_main(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the whole frame.
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

fn hash(x: u32, y: u32, seed: u32) -> u32 {
    var h = (x * 0x8da6b343u) ^ (y * 0xd8163841u) ^ (seed * 0xcb1ab31fu);
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    h = h * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return h;
}

@fragment
fn fs_main(@builtin(position) pos: vec4<f32>) -> @location(0) u32 {
    let x = u32(floor(pos.x));
    let y = u32(floor(pos.y));
    let seed = p.a.x;
    let width = p.d.x;
    let band_top = bitcast<i32>(p.c.y);
    let band_rows = p.c.z;
    let band_shift = p.c.w;

    let row = hash(0x5bd1e995u, y, seed);
    let in_band = i32(y) >= band_top && i32(y) < band_top + i32(band_rows);
    var shift = 0u;
    if (in_band) {
        shift = row % (band_shift + 1u);
    } else if ((row & 0xffffu) < p.a.w) {
        shift = 1u;
    }
    var bleed = 0u;
    if (((x + y) & 1u) == 0u) {
        bleed = p.c.x;
    }
    let back = shift + bleed;
    var src = select(0u, x - back, x >= back);
    src = min(src, width - 1u);

    let n = hash(x, y, seed);
    var snow = p.a.y;
    if (in_band) {
        snow = p.a.z;
    }
    if ((n & 0xffffu) < snow) {
        return p.colors[(n >> 16u) & 3u];
    }
    return textureLoad(scene, vec2<i32>(i32(src), i32(y)), 0).r;
}
