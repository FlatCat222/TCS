//! Triangle setup and rasterization: clip-space clipping, back-face culling,
//! and filling pixel centers with the top-left rule into horizontal bands.
//!
//! Every triangle carries what its pixels need to be shaded: its ramp and
//! its light level (flat shading: one normal per triangle), and whether it
//! is water (water pixels inside the dry box are skipped). Per pixel the
//! rasterizer interpolates NDC depth and `1 / w` (both linear in screen
//! space); the fog distance is rebuilt from them, exactly like the GPU's
//! perspective-correct position. A baked triangle (D-109) also carries its
//! corners' baked levels (every channel), interpolated as `level / w` and
//! divided by the interpolated `1 / w` per pixel: perspective-correct, like
//! the GPU's. The channels are mixed per pixel (`look::baked_light`).

use engine_core::math::{Vec2, Vec3, Vec4, Vec4Swizzles};
use engine_render_api::ChannelLight;
use engine_render_api::look::{baked_light, draw_light};

/// A corner's (or pixel's) baked levels, 0 to 1, one per channel.
pub(crate) type Levels = [f32; engine_assets::LIGHT_CHANNELS];

/// A clip-space vertex after the projection (`x, y, z, w`, wgpu conventions:
/// `-w <= x, y <= w`, `0 <= z <= w`).
pub(crate) type ClipVert = Vec4;

/// One triangle ready to fill: screen positions (pixels, y down) with NDC
/// depth and `1 / w`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ScreenTri {
    /// `(screen x, screen y, depth, 1 / w)` for each corner.
    pub v: [Vec4; 3],
    /// Each corner's baked levels times its `1 / w` (zero when not baked).
    pub lw: [Levels; 3],
    pub shade: TriShade,
    /// Rows the triangle can touch, for skipping bands quickly.
    pub y_min: u32,
    pub y_max: u32,
}

/// How a triangle's pixels are shaded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TriShade {
    pub ramp: u8,
    /// The light's tint: with `ramp` (the material), picks the ramp row.
    /// Unused for a baked triangle (its pixels mix their own).
    pub tint: u8,
    /// The light level; for a baked triangle, the draw's own light, added
    /// to the baked level per pixel (`look::draw_light`).
    pub light: f32,
    /// Scales the fog factor (1 as usual, 0 none; `DrawItem::fog`).
    pub fog: f32,
    pub water: bool,
    /// Baked (D-109): the light is per pixel from `ScreenTri::lw`.
    pub baked: bool,
    /// For a baked triangle, the draw's own light's tint.
    pub draw_tint: u8,
}

impl TriShade {
    /// Lit by one level and tint across the whole triangle.
    pub fn flat(ramp: u8, tint: u8, light: f32, fog: f32, water: bool) -> Self {
        Self {
            ramp,
            tint,
            light,
            fog,
            water,
            baked: false,
            draw_tint: 0,
        }
    }

    /// The light level and tint at a pixel whose interpolated `levels / w`
    /// and `1 / w` are `lw` and `inv_w`, with the frame's `channels`.
    pub fn light_at(&self, lw: &Levels, inv_w: f32, channels: &[ChannelLight]) -> (f32, u8) {
        if self.baked {
            let levels = lw.map(|v| v / inv_w);
            let (level, tint) = baked_light(&levels, channels);
            draw_light(level, tint, self.light, self.draw_tint)
        } else {
            (self.light, self.tint)
        }
    }
}

/// Clips a triangle against the view volume and appends the visible part (a
/// fan of up to 7 triangles) to `out`. `cull_back` drops triangles facing
/// away (counter-clockwise is the front, as on the GPU). `levels` are the
/// corners' baked levels (ignored unless `shade.baked`).
pub(crate) fn setup_triangle(
    clip: [ClipVert; 3],
    levels: [Levels; 3],
    size: (u32, u32),
    cull_back: bool,
    shade: TriShade,
    out: &mut Vec<ScreenTri>,
) {
    if trivially_outside(&clip) {
        return;
    }
    // Clip only when needed (most triangles are fully inside).
    let mut poly = Poly::from(clip, levels);
    if clip.iter().any(|&c| PLANES.iter().any(|p| p(c) < 0.0)) {
        for plane in PLANES {
            poly = poly.clip(plane);
            if poly.len < 3 {
                return;
            }
        }
    }

    let (w, h) = (size.0 as f32, size.1 as f32);
    let mut screen = [Vec4::ZERO; Poly::CAP];
    let mut lw = [[0.0f32; engine_assets::LIGHT_CHANNELS]; Poly::CAP];
    for (i, (s, c)) in screen.iter_mut().zip(&poly.verts[..poly.len]).enumerate() {
        let inv_w = 1.0 / c.w;
        if shade.baked {
            lw[i] = poly.levels[i].map(|l| l * inv_w);
        }
        let ndc = c.xyz() * inv_w;
        *s = Vec4::new(
            (ndc.x * 0.5 + 0.5) * w,
            (0.5 - ndc.y * 0.5) * h,
            ndc.z,
            inv_w,
        );
    }
    // Facing, from the whole polygon (screen y points down, so the GPU's
    // counter-clockwise front is clockwise here: negative area).
    if cull_back && signed_area(screen[0], screen[1], screen[2]) >= 0.0 {
        return;
    }
    for i in 1..poly.len - 1 {
        let v = [screen[0], screen[i], screen[i + 1]];
        let corner_lw = [lw[0], lw[i], lw[i + 1]];
        if signed_area(v[0], v[1], v[2]) == 0.0 {
            continue;
        }
        let y_lo = v.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
        let y_hi = v.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        // Rows whose pixel centers (y + 0.5) can fall inside.
        let y_min = (y_lo - 0.5).ceil().max(0.0) as u32;
        let y_max = ((y_hi - 0.5).floor().min(h - 1.0)).max(-1.0) as i64;
        if y_max < i64::from(y_min) {
            continue;
        }
        out.push(ScreenTri {
            v,
            lw: corner_lw,
            shade,
            y_min,
            y_max: y_max as u32,
        });
    }
}

/// Whether all three corners are outside the same view-volume plane (the
/// triangle cannot be visible).
pub(crate) fn trivially_outside(clip: &[ClipVert; 3]) -> bool {
    PLANES
        .iter()
        .any(|plane| clip.iter().all(|&c| plane(c) < 0.0))
}

/// Twice the signed area of a screen triangle, in y-down pixel coordinates:
/// positive when the corners run clockwise as seen on screen.
fn signed_area(a: Vec4, b: Vec4, c: Vec4) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// The view volume's planes as signed distances (inside is `>= 0`).
const PLANES: [fn(Vec4) -> f32; 6] = [
    |c| c.w + c.x,
    |c| c.w - c.x,
    |c| c.w + c.y,
    |c| c.w - c.y,
    |c| c.z,
    |c| c.w - c.z,
];

/// A small convex polygon on the stack (clipping a triangle by six planes
/// gives at most nine corners), with baked levels at each corner.
struct Poly {
    verts: [Vec4; Poly::CAP],
    levels: [Levels; Poly::CAP],
    len: usize,
}

impl Poly {
    const CAP: usize = 9;

    fn from(tri: [Vec4; 3], tri_levels: [Levels; 3]) -> Self {
        let mut verts = [Vec4::ZERO; Self::CAP];
        verts[..3].copy_from_slice(&tri);
        let mut levels = [[0.0; engine_assets::LIGHT_CHANNELS]; Self::CAP];
        levels[..3].copy_from_slice(&tri_levels);
        Self {
            verts,
            levels,
            len: 3,
        }
    }

    /// Sutherland-Hodgman against one plane.
    fn clip(&self, plane: fn(Vec4) -> f32) -> Self {
        let mut out = Self {
            verts: [Vec4::ZERO; Self::CAP],
            levels: [[0.0; engine_assets::LIGHT_CHANNELS]; Self::CAP],
            len: 0,
        };
        for i in 0..self.len {
            let j = (i + 1) % self.len;
            let (a, b) = (self.verts[i], self.verts[j]);
            let (la, lb) = (self.levels[i], self.levels[j]);
            let (da, db) = (plane(a), plane(b));
            if da >= 0.0 {
                out.push(a, la);
            }
            if (da >= 0.0) != (db >= 0.0) {
                // Clip-space attributes interpolate linearly along the edge.
                let t = da / (da - db);
                let mut l = la;
                for (k, v) in l.iter_mut().enumerate() {
                    *v += (lb[k] - la[k]) * t;
                }
                out.push(a + (b - a) * t, l);
            }
        }
        out
    }

    fn push(&mut self, v: Vec4, level: Levels) {
        if self.len < Self::CAP {
            self.verts[self.len] = v;
            self.levels[self.len] = level;
            self.len += 1;
        }
    }
}

/// Calls `pixel(x, y, depth, inv_w, lw)` for every pixel center of rows
/// (`lw` only interpolated for a baked triangle)
/// `rows.0..rows.1` inside `tri`. Shared edges are filled exactly once (the
/// top-left rule).
pub(crate) fn fill(
    tri: &ScreenTri,
    width: u32,
    rows: (u32, u32),
    mut pixel: impl FnMut(u32, u32, f32, f32, &Levels),
) {
    let [a, mut b, mut c] = tri.v;
    let [la, mut lb, mut lc] = tri.lw;
    // Wind the corners so the area is positive (edge functions are then
    // positive inside).
    if signed_area(a, b, c) < 0.0 {
        std::mem::swap(&mut b, &mut c);
        std::mem::swap(&mut lb, &mut lc);
    }
    let area = signed_area(a, b, c);
    if area <= 0.0 {
        return;
    }
    let inv_area = 1.0 / area;
    // Edge i is opposite corner i.
    let edges = [Edge::new(b, c), Edge::new(c, a), Edge::new(a, b)];
    let x_lo = a.x.min(b.x).min(c.x);
    let x_hi = a.x.max(b.x).max(c.x);
    let x0 = (x_lo - 0.5).ceil().max(0.0) as u32;
    let x1 = (x_hi - 0.5).floor().min(width as f32 - 1.0);
    if x1 < x0 as f32 {
        return;
    }
    let x1 = x1 as u32;
    let y0 = tri.y_min.max(rows.0);
    let y1 = (tri.y_max + 1).min(rows.1);
    'rows: for y in y0..y1 {
        let py = y as f32 + 0.5;
        // Narrow the row to where each edge function can be positive (one
        // pixel of slack for rounding; the exact test below decides).
        let (mut lo, mut hi) = (x0 as f32, x1 as f32);
        for edge in &edges {
            let e_at_x0 = edge.at(Vec2::new(x0 as f32 + 0.5, py));
            if edge.step_x == 0.0 {
                if !edge.covers(e_at_x0) {
                    continue 'rows;
                }
                continue;
            }
            let root = x0 as f32 - e_at_x0 / edge.step_x;
            if edge.step_x > 0.0 {
                lo = lo.max(root.floor() - 1.0);
            } else {
                hi = hi.min(root.ceil() + 1.0);
            }
        }
        if hi < lo {
            continue;
        }
        let (lo, hi) = (lo as u32, hi as u32);
        let p0 = Vec2::new(lo as f32 + 0.5, py);
        let mut e = edges.map(|edge| edge.at(p0));
        for x in lo..=hi {
            if edges[0].covers(e[0]) && edges[1].covers(e[1]) && edges[2].covers(e[2]) {
                let l = Vec3::new(e[0], e[1], e[2]) * inv_area;
                let depth = l.x * a.z + l.y * b.z + l.z * c.z;
                let inv_w = l.x * a.w + l.y * b.w + l.z * c.w;
                let mut lw = [0.0; engine_assets::LIGHT_CHANNELS];
                if tri.shade.baked {
                    for (k, v) in lw.iter_mut().enumerate() {
                        *v = l.x * la[k] + l.y * lb[k] + l.z * lc[k];
                    }
                }
                pixel(x, y, depth, inv_w, &lw);
            }
            for (v, edge) in e.iter_mut().zip(&edges) {
                *v += edge.step_x;
            }
        }
    }
}

/// An edge function `E(p) = (b - a) x (p - a)` with the top-left rule.
#[derive(Clone, Copy)]
struct Edge {
    a: Vec2,
    d: Vec2,
    step_x: f32,
    top_left: bool,
}

impl Edge {
    fn new(a: Vec4, b: Vec4) -> Self {
        let d = Vec2::new(b.x - a.x, b.y - a.y);
        Self {
            a: a.xy(),
            d,
            step_x: -d.y,
            // Clockwise on a y-down screen: a top edge runs right (d.y == 0,
            // d.x > 0), a left edge runs up (d.y < 0).
            top_left: (d.y == 0.0 && d.x > 0.0) || d.y < 0.0,
        }
    }

    fn at(&self, p: Vec2) -> f32 {
        self.d.x * (p.y - self.a.y) - self.d.y * (p.x - self.a.x)
    }

    fn covers(&self, e: f32) -> bool {
        e > 0.0 || (e == 0.0 && self.top_left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tris(clip: [ClipVert; 3], cull: bool) -> Vec<ScreenTri> {
        let mut out = Vec::new();
        let shade = TriShade::flat(0, 0, 1.0, 1.0, false);
        setup_triangle(clip, [[0.0; 8]; 3], (8, 8), cull, shade, &mut out);
        out
    }

    fn covered(tris: &[ScreenTri]) -> Vec<(u32, u32)> {
        let mut px = Vec::new();
        for t in tris {
            fill(t, 8, (0, 8), |x, y, _, _, _| px.push((x, y)));
        }
        px.sort();
        px
    }

    #[test]
    fn two_triangles_of_a_quad_cover_each_pixel_once() {
        // A full-screen quad split along its diagonal, front-facing (CCW in NDC).
        let (a, b, c, d) = (
            Vec4::new(-1.0, -1.0, 0.5, 1.0),
            Vec4::new(1.0, -1.0, 0.5, 1.0),
            Vec4::new(1.0, 1.0, 0.5, 1.0),
            Vec4::new(-1.0, 1.0, 0.5, 1.0),
        );
        let mut all = tris([a, b, c], true);
        all.extend(tris([a, c, d], true));
        let px = covered(&all);
        assert_eq!(px.len(), 64, "every pixel exactly once");
        let mut unique = px.clone();
        unique.dedup();
        assert_eq!(unique.len(), 64);
    }

    #[test]
    fn back_faces_are_culled_only_when_asked() {
        let (a, b, c) = (
            Vec4::new(-1.0, -1.0, 0.5, 1.0),
            Vec4::new(1.0, -1.0, 0.5, 1.0),
            Vec4::new(1.0, 1.0, 0.5, 1.0),
        );
        assert_eq!(tris([a, b, c], true).len(), 1, "counter-clockwise: front");
        assert!(tris([a, c, b], true).is_empty(), "clockwise: back");
        assert_eq!(tris([a, c, b], false).len(), 1);
    }

    #[test]
    fn a_triangle_through_the_near_plane_is_clipped_not_dropped() {
        // A floor-like triangle in front of the camera with one corner
        // behind it, through a real projection.
        let projection = engine_core::math::Mat4::perspective_rh(1.5, 1.0, 0.1, 100.0);
        let t = tris(
            [
                Vec3::new(-1.0, -1.0, -2.0),
                Vec3::new(1.0, -1.0, -2.0),
                Vec3::new(0.0, -1.0, 1.0),
            ]
            .map(|p| projection * p.extend(1.0)),
            false,
        );
        assert!(!t.is_empty());
        for tri in &t {
            for v in tri.v {
                assert!(v.w > 0.0 && (0.0..=1.0).contains(&v.z));
            }
        }
    }

    #[test]
    fn fully_outside_is_rejected() {
        let t = tris(
            [
                Vec4::new(2.0, 0.0, 0.5, 1.0),
                Vec4::new(3.0, 0.0, 0.5, 1.0),
                Vec4::new(2.0, 1.0, 0.5, 1.0),
            ],
            false,
        );
        assert!(t.is_empty());
    }

    /// Baked light interpolates with perspective correction (D-109): along
    /// a floor going into the distance, the level halfway in screen space is
    /// not halfway between the corners; in the world it is.
    #[test]
    fn baked_light_is_perspective_correct() {
        let projection = engine_core::math::Mat4::perspective_rh(1.5, 1.0, 0.1, 100.0);
        // A wall-like quad strip: near corner level 0, far corner level 1.
        let near = Vec3::new(0.0, 0.0, -1.0);
        let far = Vec3::new(0.0, 0.0, -9.0);
        let tri = [
            near + Vec3::new(-1.0, -1.0, 0.0),
            far + Vec3::new(1.0, -1.0, 0.0),
            far + Vec3::new(0.0, 1.0, 0.0),
        ];
        let clip = tri.map(|p| projection * p.extend(1.0));
        let shade = TriShade {
            baked: true,
            ..TriShade::flat(0, 0, 0.0, 1.0, false)
        };
        let mut out = Vec::new();
        let channels = [ChannelLight {
            scale: 1.0,
            tint: 0,
        }; 8];
        let level = |v: f32| [v, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        setup_triangle(
            clip,
            [level(0.0), level(1.0), level(1.0)],
            (64, 64),
            false,
            shade,
            &mut out,
        );
        assert!(!out.is_empty());
        // At each pixel, the level matches the world position's share of the
        // way from near to far (w is the view depth).
        let mut checked = 0;
        for t in &out {
            fill(t, 64, (0, 64), |_, _, _, inv_w, lw| {
                let level = t.shade.light_at(lw, inv_w, &channels).0;
                let depth = 1.0 / inv_w;
                let share = (depth - 1.0) / 8.0;
                assert!(
                    (level - share).abs() < 0.02,
                    "level {level} at depth {depth}"
                );
                checked += 1;
            });
        }
        assert!(checked > 20);
    }

    #[test]
    fn depth_interpolates_linearly_in_screen_space() {
        let t = tris(
            [
                Vec4::new(-1.0, -1.0, 0.0, 1.0),
                Vec4::new(1.0, -1.0, 1.0, 1.0),
                Vec4::new(-1.0, 1.0, 0.0, 1.0),
            ],
            false,
        );
        let mut depths = Vec::new();
        for tri in &t {
            fill(tri, 8, (0, 8), |x, y, d, _, _| {
                if y == 7 {
                    depths.push((x, d));
                }
            });
        }
        let (_, d0) = depths.iter().find(|(x, _)| *x == 0).unwrap();
        assert!((d0 - 0.5 / 8.0).abs() < 1e-5, "pixel center 0.5 of 8: {d0}");
    }
}
