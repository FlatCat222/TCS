//! Rays against triangles: a bounding volume hierarchy built once, then
//! asked whether a segment hits anything (the baker only needs yes or no).

use engine_core::math::Vec3;

/// Triangles per leaf, at most.
const LEAF_SIZE: usize = 4;

#[derive(Debug, Clone, Copy)]
struct Node {
    min: Vec3,
    max: Vec3,
    /// A leaf: `count` triangles from `first` in the sorted list. Otherwise
    /// (`count` 0) its children are `first` and `first + 1`.
    first: u32,
    count: u32,
}

/// The triangles to test rays against.
pub struct Bvh {
    triangles: Vec<[Vec3; 3]>,
    nodes: Vec<Node>,
}

impl Bvh {
    pub fn new(mut triangles: Vec<[Vec3; 3]>) -> Self {
        let mut nodes = Vec::with_capacity(triangles.len() * 2 / LEAF_SIZE + 1);
        if !triangles.is_empty() {
            let len = triangles.len();
            nodes.push(Node {
                min: Vec3::ZERO,
                max: Vec3::ZERO,
                first: 0,
                count: 0,
            });
            build(&mut triangles, &mut nodes, 0, 0, len);
        }
        Self { triangles, nodes }
    }

    pub fn len(&self) -> usize {
        self.triangles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Whether the segment from `origin` along `dir` (unit) hits a triangle
    /// closer than `max_t`. Both sides of a triangle block.
    pub fn hits(&self, origin: Vec3, dir: Vec3, max_t: f32) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv = Vec3::ONE / dir;
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let node = self.nodes[stack[top] as usize];
            if !slab(origin, inv, node.min, node.max, max_t) {
                continue;
            }
            if node.count > 0 {
                let range = node.first as usize..(node.first + node.count) as usize;
                if self.triangles[range]
                    .iter()
                    .any(|t| triangle_hit(origin, dir, t, max_t))
                {
                    return true;
                }
            } else if top + 2 <= stack.len() {
                stack[top] = node.first;
                stack[top + 1] = node.first + 1;
                top += 2;
            }
        }
        false
    }
}

/// Fills node `index` with the triangles `start..end`, splitting at the
/// middle of the longest axis of their centers until leaves are small.
fn build(
    triangles: &mut [[Vec3; 3]],
    nodes: &mut Vec<Node>,
    index: usize,
    start: usize,
    end: usize,
) {
    let slice = &mut triangles[start..end];
    let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    let (mut cmin, mut cmax) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for t in slice.iter() {
        for p in t {
            min = min.min(*p);
            max = max.max(*p);
        }
        let c = centroid(t);
        cmin = cmin.min(c);
        cmax = cmax.max(c);
    }
    nodes[index].min = min;
    nodes[index].max = max;
    if slice.len() <= LEAF_SIZE {
        nodes[index].first = start as u32;
        nodes[index].count = slice.len() as u32;
        return;
    }
    let extent = cmax - cmin;
    let axis = if extent.x >= extent.y && extent.x >= extent.z {
        0
    } else if extent.y >= extent.z {
        1
    } else {
        2
    };
    let mid = slice.len() / 2;
    slice.select_nth_unstable_by(mid, |a, b| centroid(a)[axis].total_cmp(&centroid(b)[axis]));
    let left = nodes.len();
    let blank = Node {
        min: Vec3::ZERO,
        max: Vec3::ZERO,
        first: 0,
        count: 0,
    };
    nodes.push(blank);
    nodes.push(blank);
    nodes[index].first = left as u32;
    nodes[index].count = 0;
    build(triangles, nodes, left, start, start + mid);
    build(triangles, nodes, left + 1, start + mid, end);
}

fn centroid(t: &[Vec3; 3]) -> Vec3 {
    (t[0] + t[1] + t[2]) / 3.0
}

/// Whether the ray enters the box before `max_t`.
fn slab(origin: Vec3, inv: Vec3, min: Vec3, max: Vec3, max_t: f32) -> bool {
    let t1 = (min - origin) * inv;
    let t2 = (max - origin) * inv;
    let near = t1.min(t2).max_element().max(0.0);
    let far = t1.max(t2).min_element().min(max_t);
    near <= far
}

/// Möller-Trumbore: whether the ray hits the triangle at 0 < t < `max_t`.
fn triangle_hit(origin: Vec3, dir: Vec3, t: &[Vec3; 3], max_t: f32) -> bool {
    let e1 = t[1] - t[0];
    let e2 = t[2] - t[0];
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return false;
    }
    let inv = 1.0 / det;
    let s = origin - t[0];
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let hit = e2.dot(q) * inv;
    hit > 1e-5 && hit < max_t
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit square in the plane z = `z`, as two triangles.
    fn wall(z: f32, x: f32) -> [[Vec3; 3]; 2] {
        let p = |a: f32, b: f32| Vec3::new(x + a, b, z);
        [
            [p(-0.5, -0.5), p(0.5, -0.5), p(0.5, 0.5)],
            [p(-0.5, -0.5), p(0.5, 0.5), p(-0.5, 0.5)],
        ]
    }

    #[test]
    fn a_wall_blocks_only_what_crosses_it_before_the_end() {
        let bvh = Bvh::new(wall(5.0, 0.0).to_vec());
        assert!(bvh.hits(Vec3::ZERO, Vec3::Z, 10.0));
        assert!(!bvh.hits(Vec3::ZERO, Vec3::Z, 4.0), "ends before it");
        assert!(!bvh.hits(Vec3::ZERO, -Vec3::Z, 10.0), "away from it");
        assert!(
            !bvh.hits(Vec3::new(2.0, 0.0, 0.0), Vec3::Z, 10.0),
            "beside it"
        );
    }

    /// Many walls: the tree finds the one in the way like testing every
    /// triangle does.
    #[test]
    fn the_tree_agrees_with_testing_every_triangle() {
        let mut tris = Vec::new();
        for i in 0..200 {
            tris.extend(wall(1.0 + (i % 7) as f32, (i as f32) * 1.3 - 120.0));
        }
        let bvh = Bvh::new(tris.clone());
        assert_eq!(bvh.len(), 400);
        for k in 0..300 {
            let x = (k as f32) * 0.97 - 140.0;
            let origin = Vec3::new(x, 0.1, -1.0);
            let dir = Vec3::new(0.05, 0.02, 1.0).normalize();
            let brute = tris.iter().any(|t| triangle_hit(origin, dir, t, 20.0));
            assert_eq!(bvh.hits(origin, dir, 20.0), brute, "ray {k}");
        }
    }
}
