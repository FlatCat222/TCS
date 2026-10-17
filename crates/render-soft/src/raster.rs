//! Triangle setup and rasterization: clip-space clipping, back-face culling,
//! and filling pixel centers with the top-left rule into horizontal bands.
//!
//! Every triangle carries what its pixels need to be shaded: its ramp and
//! its light level (flat shading: one normal per triangle), and whether it
//! is water (water pixels inside the dry box are skipped). Per pixel the
//! rasterizer interpolates only NDC depth and `1 / w` (both linear in screen
//! space); the fog distance is rebuilt from them, exactly like the GPU's
//! perspective-correct position.

use engine_core::math::{Vec2, Vec3, Vec4, Vec4Swizzles};

/// A clip-space vertex after the projection (`x, y, z, w`, wgpu conventions:
/// `-w <= x, y <= w`, `0 <= z <= w`).
pub(crate) type ClipVert = Vec4;

/// One triangle ready to fill: screen positions (pixels, y down) with NDC
/// depth and `1 / w`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ScreenTri {
    /// `(screen x, screen y, depth, 1 / w)` for each corner.
    pub v: [Vec4; 3],
    pub ramp: u8,
    /// The light's tint: with `ramp` (the material), picks the ramp row.
    pub tint: u8,
    pub light: f32,
    /// Scales the fog factor (1 as usual, 0 none; `DrawItem::fog`).
    pub fog: f32,
    pub water: bool,
    /// Rows the triangle can touch, for skipping bands quickly.
    pub y_min: u32,
    pub y_max: u32,
}

/// Clips a triangle against the view volume and appends the visible part (a
/// fan of up to 7 triangles) to `out`. `cull_back` drops triangles facing
/// away (counter-clockwise is the front, as on the GPU).
#[allow(clippy::too_many_arguments)]
pub(crate) fn setup_triangle(
    clip: [ClipVert; 3],
    size: (u32, u32),
    cull_back: bool,
    ramp: u8,
    tint: u8,
    light: f32,
    fog: f32,
    water: bool,
    out: &mut Vec<ScreenTri>,
) {
    if trivially_outside(&clip) {
        return;
    }
    // Clip only when needed (most triangles are fully inside).
    let mut poly = Poly::from(clip);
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
    for (s, c) in screen.iter_mut().zip(&poly.verts[..poly.len]) {
        let inv_w = 1.0 / c.w;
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
            ramp,
            tint,
            light,
            fog,
            water,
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
/// gives at most nine corners).
struct Poly {
    verts: [Vec4; Poly::CAP],
    len: usize,
}

impl Poly {
    const CAP: usize = 9;

    fn from(tri: [Vec4; 3]) -> Self {
        let mut verts = [Vec4::ZERO; Self::CAP];
        verts[..3].copy_from_slice(&tri);
        Self { verts, len: 3 }
    }

    /// Sutherland-Hodgman against one plane.
    fn clip(&self, plane: fn(Vec4) -> f32) -> Self {
        let mut out = Self {
            verts: [Vec4::ZERO; Self::CAP],
            len: 0,
        };
        for i in 0..self.len {
            let a = self.verts[i];
            let b = self.verts[(i + 1) % self.len];
            let (da, db) = (plane(a), plane(b));
            if da >= 0.0 {
                out.push(a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                out.push(a + (b - a) * (da / (da - db)));
            }
        }
        out
    }

    fn push(&mut self, v: Vec4) {
        if self.len < Self::CAP {
            self.verts[self.len] = v;
            self.len += 1;
        }
    }
}

/// Calls `pixel(x, y, depth, inv_w)` for every pixel center of rows
/// `rows.0..rows.1` inside `tri`. Shared edges are filled exactly once (the
/// top-left rule).
pub(crate) fn fill(
    tri: &ScreenTri,
    width: u32,
    rows: (u32, u32),
    mut pixel: impl FnMut(u32, u32, f32, f32),
) {
    let [a, mut b, mut c] = tri.v;
    // Wind the corners so the area is positive (edge functions are then
    // positive inside).
    if signed_area(a, b, c) < 0.0 {
        std::mem::swap(&mut b, &mut c);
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
                pixel(x, y, depth, inv_w);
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
        setup_triangle(clip, (8, 8), cull, 0, 0, 1.0, 1.0, false, &mut out);
        out
    }

    fn covered(tris: &[ScreenTri]) -> Vec<(u32, u32)> {
        let mut px = Vec::new();
        for t in tris {
            fill(t, 8, (0, 8), |x, y, _, _| px.push((x, y)));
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
            fill(tri, 8, (0, 8), |x, y, d, _| {
                if y == 7 {
                    depths.push((x, d));
                }
            });
        }
        let (_, d0) = depths.iter().find(|(x, _)| *x == 0).unwrap();
        assert!((d0 - 0.5 / 8.0).abs() < 1e-5, "pixel center 0.5 of 8: {d0}");
    }
}
