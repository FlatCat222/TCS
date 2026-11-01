//! Bakes light at mesh corners ahead of time (D-105, D-108). No GPU types.
//!
//! The game hands over its surfaces (meshes placed in one space, the bake
//! space), its point lights, and whether to bake the open sky. For every
//! vertex of every surface the bake works out, per channel, how much light
//! arrives there, with the surfaces themselves blocking it:
//! - **A point light** adds `strength * (1 - distance / reach) * cos(angle)`
//!   to its channel, where `angle` is between the surface's normal and the
//!   way to the light, if nothing is in between. Lights sharing a channel add
//!   up (a channel holds at most 1).
//! - **The sky** (channel 0, when asked for) is the share of the sky the
//!   vertex sees: of `sky_rays` rays spread over the half of the world in
//!   front of the surface (more of them near its normal, as light falls),
//!   the share that point upward and reach `sky_distance` without hitting
//!   anything. An open deck sees about all of it, a wall half, a hold none.
//!
//! [`bake_grid`] does the same at points spaced through a box (a
//! [`engine_assets::LightGrid`], D-110), for things that aren't baked.
//!
//! Levels are stored as `0..=255` per channel ([`engine_assets::LightBake`]).
//! The result is the same on every run and every machine: the ray pattern is
//! fixed and the work is split per vertex.

mod bvh;

use engine_assets::{LIGHT_CHANNELS, LightBake, LightGrid, Mesh, VertexLight};
use engine_core::math::{Mat3, Mat4, Vec3};

pub use bvh::Bvh;

/// The sky's channel.
pub const SKY_CHANNEL: usize = 0;

/// A mesh to bake (and to block light), placed in the bake space.
#[derive(Debug, Clone, Copy)]
pub struct Surface<'a> {
    pub mesh: &'a Mesh,
    /// Mesh space to bake space.
    pub to_bake: Mat4,
}

/// A point of light in the bake space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointLight {
    pub position: Vec3,
    /// Light right beside it (0 to 1, like light levels) and how far it
    /// reaches before it is gone.
    pub strength: f32,
    pub reach: f32,
    /// Its channel (1 to `LIGHT_CHANNELS - 1`; 0 is the sky's).
    pub channel: usize,
}

/// How the bake runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BakeSettings {
    /// Bake the open sky into channel 0.
    pub sky: bool,
    /// Rays per vertex for the sky (more is smoother and slower).
    pub sky_rays: u32,
    /// A sky ray that travels this far without hitting anything has reached
    /// the sky, meters.
    pub sky_distance: f32,
    /// Rays start this far off the surface, along its normal, so it doesn't
    /// block its own light, meters.
    pub offset: f32,
}

impl Default for BakeSettings {
    fn default() -> Self {
        Self {
            sky: true,
            sky_rays: 64,
            sky_distance: 200.0,
            offset: 0.01,
        }
    }
}

/// One vertex in the bake space.
#[derive(Debug, Clone, Copy)]
struct Corner {
    position: Vec3,
    normal: Vec3,
}

/// Bakes every surface. The result's meshes are in the order of `surfaces`,
/// each with one entry per vertex. `key` is stored as given.
pub fn bake(
    surfaces: &[Surface<'_>],
    lights: &[PointLight],
    settings: &BakeSettings,
    key: u64,
) -> LightBake {
    let mut triangles = Vec::new();
    let mut corners: Vec<Vec<Corner>> = Vec::with_capacity(surfaces.len());
    for s in surfaces {
        let points = positions(s.mesh, s.to_bake);
        let to_normal = Mat3::from_mat4(s.to_bake).inverse().transpose();
        corners.push(
            s.mesh
                .vertices
                .iter()
                .zip(&points)
                .map(|(v, &position)| {
                    let n = Vec3::new(snorm(v.normal[0]), snorm(v.normal[1]), snorm(v.normal[2]));
                    Corner {
                        position,
                        normal: (to_normal * n).normalize_or_zero(),
                    }
                })
                .collect(),
        );
        for t in s.mesh.indices.as_chunks::<3>().0 {
            triangles.push([0, 1, 2].map(|i| points[usize::from(t[i])]));
        }
    }
    let bvh = Bvh::new(triangles);
    let sky_dirs = sky_rays(settings);

    // One job per vertex, over every surface's vertices at once.
    let flat: Vec<Corner> = corners.iter().flatten().copied().collect();
    let mut lit: Vec<VertexLight> = vec![[0; LIGHT_CHANNELS]; flat.len()];
    engine_core::jobs::for_each_chunk_mut(&mut lit, 256, |chunk_index, chunk| {
        let start = chunk_index * 256;
        for (k, out) in chunk.iter_mut().enumerate() {
            *out = light_at(&flat[start + k], &bvh, lights, &sky_dirs, settings);
        }
    });

    let mut meshes = Vec::with_capacity(corners.len());
    let mut next = 0;
    for c in &corners {
        meshes.push(lit[next..next + c.len()].to_vec());
        next += c.len();
    }
    LightBake {
        key,
        meshes,
        grid: None,
    }
}

/// Bakes the light at every open point of `grid` (D-110), with `surfaces`
/// blocking it, into its levels; closed points are left dark. A point has
/// no surface, so a light adds `strength * (1 - distance / reach)` with no
/// facing, and the sky's share is taken over the half of the world above
/// it. A grid point is a stand-in for something small placed there (a
/// figure, a crate), lit from every side.
pub fn bake_grid(
    grid: &mut LightGrid,
    surfaces: &[Surface<'_>],
    lights: &[PointLight],
    settings: &BakeSettings,
) {
    let mut triangles = Vec::new();
    for s in surfaces {
        let points = positions(s.mesh, s.to_bake);
        for t in s.mesh.indices.as_chunks::<3>().0 {
            triangles.push([0, 1, 2].map(|i| points[usize::from(t[i])]));
        }
    }
    let bvh = Bvh::new(triangles);
    let sky_dirs = sky_rays(settings);
    let points: Vec<Option<Vec3>> = (0..grid.len())
        .map(|i| grid.open[i].then(|| grid.point(i)))
        .collect();
    engine_core::jobs::for_each_chunk_mut(&mut grid.levels, 256, |chunk_index, chunk| {
        let start = chunk_index * 256;
        for (k, out) in chunk.iter_mut().enumerate() {
            *out = match points[start + k] {
                Some(p) => light_at_point(p, &bvh, lights, &sky_dirs, settings),
                None => [0; LIGHT_CHANNELS],
            };
        }
    });
}

/// The light at a grid point, per channel.
fn light_at_point(
    p: Vec3,
    bvh: &Bvh,
    lights: &[PointLight],
    sky_dirs: &[Vec3],
    settings: &BakeSettings,
) -> VertexLight {
    let mut levels = [0.0f32; LIGHT_CHANNELS];
    for light in lights {
        if light.channel == SKY_CHANNEL || light.channel >= LIGHT_CHANNELS {
            continue;
        }
        let to = light.position - p;
        let d = to.length();
        if d >= light.reach || d < 1e-6 || bvh.hits(p, to / d, d) {
            continue;
        }
        levels[light.channel] += light.strength * (1.0 - d / light.reach);
    }
    if !sky_dirs.is_empty() {
        let open = sky_dirs
            .iter()
            .filter(|d| d.y > 0.0 && !bvh.hits(p, **d, settings.sky_distance))
            .count();
        levels[SKY_CHANNEL] = open as f32 / sky_dirs.len() as f32;
    }
    levels.map(|l| (l.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// The sky's rays around +Y, if the sky is baked.
fn sky_rays(settings: &BakeSettings) -> Vec<Vec3> {
    if settings.sky {
        hemisphere(settings.sky_rays)
    } else {
        Vec::new()
    }
}

/// The light at one corner, per channel.
fn light_at(
    corner: &Corner,
    bvh: &Bvh,
    lights: &[PointLight],
    sky_dirs: &[Vec3],
    settings: &BakeSettings,
) -> VertexLight {
    let mut levels = [0.0f32; LIGHT_CHANNELS];
    let n = corner.normal;
    let from = corner.position + n * settings.offset;
    for light in lights {
        if light.channel == SKY_CHANNEL || light.channel >= LIGHT_CHANNELS {
            continue;
        }
        let to = light.position - from;
        let d = to.length();
        if d >= light.reach || d < 1e-6 {
            continue;
        }
        let dir = to / d;
        let facing = n.dot(dir);
        if facing <= 0.0 || bvh.hits(from, dir, d) {
            continue;
        }
        levels[light.channel] += light.strength * (1.0 - d / light.reach) * facing;
    }
    if !sky_dirs.is_empty() && n != Vec3::ZERO {
        let basis = Mat3::from_cols(tangent(n), n, n.cross(tangent(n)));
        let open = sky_dirs
            .iter()
            .map(|&local| basis * local)
            .filter(|d| d.y > 0.0 && !bvh.hits(from, *d, settings.sky_distance))
            .count();
        levels[SKY_CHANNEL] = open as f32 / sky_dirs.len() as f32;
    }
    levels.map(|l| (l.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// A fixed spread of `count` unit directions over the half-space around +Y,
/// more of them near +Y (cosine-weighted, from a Fibonacci spiral).
fn hemisphere(count: u32) -> Vec<Vec3> {
    let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    (0..count.max(1))
        .map(|i| {
            let u = (i as f32 + 0.5) / count.max(1) as f32;
            let r = u.sqrt();
            let a = i as f32 * golden;
            Vec3::new(r * a.cos(), (1.0 - u).max(0.0).sqrt(), r * a.sin())
        })
        .collect()
}

/// A unit vector at right angles to `n`.
fn tangent(n: Vec3) -> Vec3 {
    let other = if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
    n.cross(other).normalize()
}

/// A mesh's vertex positions in the bake space.
fn positions(mesh: &Mesh, to_bake: Mat4) -> Vec<Vec3> {
    let extent = mesh.bounds.extent() / 65535.0;
    mesh.vertices
        .iter()
        .map(|v| {
            let q = Vec3::new(
                f32::from(v.position[0]),
                f32::from(v.position[1]),
                f32::from(v.position[2]),
            );
            to_bake.transform_point3(mesh.bounds.min + q * extent)
        })
        .collect()
}

/// Decodes an `i8` normal component (like the GPU's `Snorm8`).
fn snorm(v: i8) -> f32 {
    (f32::from(v) / 127.0).max(-1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_assets::MeshBuilder;

    fn slab(size: Vec3) -> Mesh {
        let mut b = MeshBuilder::new();
        b.add_box_cells(Vec3::ZERO, size, 0, 0.5);
        b.build().unwrap()
    }

    fn at(p: Vec3) -> Mat4 {
        Mat4::from_translation(p)
    }

    /// The level (0 to 1) in `channel` at the vertex of `mesh` (placed by
    /// `to_bake`) nearest `p` among those facing `normal`.
    fn level_near(
        bake: &LightBake,
        index: usize,
        mesh: &Mesh,
        to_bake: Mat4,
        p: Vec3,
        normal: Vec3,
        channel: usize,
    ) -> f32 {
        let points = positions(mesh, to_bake);
        let (k, _) = points
            .iter()
            .enumerate()
            .filter(|(k, _)| {
                let v = mesh.vertices[*k];
                Vec3::new(snorm(v.normal[0]), snorm(v.normal[1]), snorm(v.normal[2])).dot(normal)
                    > 0.9
            })
            .map(|(k, q)| (k, q.distance(p)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        f32::from(bake.meshes[index][k][channel]) / 255.0
    }

    #[test]
    fn a_lamp_lights_what_faces_it_and_fades_with_distance() {
        let floor = slab(Vec3::new(10.0, 0.2, 10.0));
        let place = at(Vec3::ZERO);
        let lamp = PointLight {
            position: Vec3::new(0.0, 2.0, 0.0),
            strength: 1.0,
            reach: 5.0,
            channel: 1,
        };
        let settings = BakeSettings {
            sky: false,
            ..BakeSettings::default()
        };
        let bake = bake(
            &[Surface {
                mesh: &floor,
                to_bake: place,
            }],
            &[lamp],
            &settings,
            7,
        );
        assert_eq!(bake.key, 7);
        let under = level_near(
            &bake,
            0,
            &floor,
            place,
            Vec3::new(0.0, 0.1, 0.0),
            Vec3::Y,
            1,
        );
        // 1.9 m below it, facing it: (1 - 1.9 / 5) * 1.
        assert!((under - 0.62).abs() < 0.02, "{under}");
        let aside = level_near(
            &bake,
            0,
            &floor,
            place,
            Vec3::new(3.0, 0.1, 0.0),
            Vec3::Y,
            1,
        );
        assert!(aside > 0.0 && aside < under * 0.5, "{aside}");
        let far = level_near(
            &bake,
            0,
            &floor,
            place,
            Vec3::new(5.0, 0.1, 5.0),
            Vec3::Y,
            1,
        );
        assert_eq!(far, 0.0, "out of reach");
        let below = level_near(
            &bake,
            0,
            &floor,
            place,
            Vec3::new(0.0, -0.1, 0.0),
            -Vec3::Y,
            1,
        );
        assert_eq!(below, 0.0, "the underside faces away");
        assert!(
            bake.meshes[0].iter().all(|v| v[0] == 0 && v[2] == 0),
            "other channels dark"
        );
    }

    #[test]
    fn a_deck_between_shadows_the_floor_below() {
        let floor = slab(Vec3::new(10.0, 0.2, 10.0));
        let deck = slab(Vec3::new(4.0, 0.2, 4.0));
        let (f, d) = (at(Vec3::ZERO), at(Vec3::new(0.0, 2.0, 0.0)));
        let lamp = PointLight {
            position: Vec3::new(0.0, 4.0, 0.0),
            strength: 1.0,
            reach: 10.0,
            channel: 2,
        };
        let settings = BakeSettings {
            sky: false,
            ..BakeSettings::default()
        };
        let surfaces = [
            Surface {
                mesh: &floor,
                to_bake: f,
            },
            Surface {
                mesh: &deck,
                to_bake: d,
            },
        ];
        let bake = bake(&surfaces, &[lamp], &settings, 0);
        let on_deck = level_near(&bake, 1, &deck, d, Vec3::new(0.0, 2.1, 0.0), Vec3::Y, 2);
        let under_deck = level_near(&bake, 0, &floor, f, Vec3::new(0.0, 0.1, 0.0), Vec3::Y, 2);
        let past_deck = level_near(&bake, 0, &floor, f, Vec3::new(4.5, 0.1, 0.0), Vec3::Y, 2);
        assert!(on_deck > 0.5, "{on_deck}");
        assert_eq!(under_deck, 0.0, "in its shadow");
        assert!(past_deck > 0.0, "beyond its edge: {past_deck}");
    }

    #[test]
    fn the_sky_reaches_an_open_floor_but_not_a_covered_one() {
        let floor = slab(Vec3::new(30.0, 0.2, 30.0));
        let roof = slab(Vec3::new(8.0, 0.2, 8.0));
        let (f, r) = (at(Vec3::ZERO), at(Vec3::new(-8.0, 1.0, 0.0)));
        let bake = bake(
            &[
                Surface {
                    mesh: &floor,
                    to_bake: f,
                },
                Surface {
                    mesh: &roof,
                    to_bake: r,
                },
            ],
            &[],
            &BakeSettings::default(),
            0,
        );
        let open = level_near(
            &bake,
            0,
            &floor,
            f,
            Vec3::new(10.0, 0.1, 0.0),
            Vec3::Y,
            SKY_CHANNEL,
        );
        let covered = level_near(
            &bake,
            0,
            &floor,
            f,
            Vec3::new(-8.0, 0.1, 0.0),
            Vec3::Y,
            SKY_CHANNEL,
        );
        let edge = level_near(
            &bake,
            0,
            &floor,
            f,
            Vec3::new(-3.5, 0.1, 0.0),
            Vec3::Y,
            SKY_CHANNEL,
        );
        assert!(open > 0.95, "open: {open}");
        assert!(covered < 0.05, "covered: {covered}");
        assert!(edge > covered && edge < open, "by the edge: {edge}");
        let underside = level_near(
            &bake,
            0,
            &floor,
            f,
            Vec3::new(10.0, -0.1, 0.0),
            -Vec3::Y,
            SKY_CHANNEL,
        );
        assert_eq!(underside, 0.0, "facing down sees no sky");
    }

    #[test]
    fn a_bake_is_the_same_every_time() {
        let floor = slab(Vec3::new(6.0, 0.2, 6.0));
        let roof = slab(Vec3::new(3.0, 0.2, 3.0));
        let surfaces = [
            Surface {
                mesh: &floor,
                to_bake: at(Vec3::ZERO),
            },
            Surface {
                mesh: &roof,
                to_bake: at(Vec3::new(1.0, 1.5, 0.0)),
            },
        ];
        let lamp = PointLight {
            position: Vec3::new(-1.0, 1.0, 0.5),
            strength: 0.8,
            reach: 6.0,
            channel: 1,
        };
        let a = bake(&surfaces, &[lamp], &BakeSettings::default(), 1);
        let b = bake(&surfaces, &[lamp], &BakeSettings::default(), 1);
        assert_eq!(a, b);
        assert_eq!(a.meshes.len(), 2);
        assert_eq!(a.meshes[0].len(), floor.vertices.len());
    }

    #[test]
    fn a_grid_is_lit_where_light_reaches_and_dark_past_a_wall() {
        let floor = slab(Vec3::new(10.0, 0.2, 10.0));
        let roof = slab(Vec3::new(8.0, 0.2, 20.0));
        let wall = slab(Vec3::new(0.2, 4.0, 10.0));
        let (f, r, w) = (
            at(Vec3::ZERO),
            at(Vec3::new(-5.0, 2.0, 0.0)),
            at(Vec3::new(1.0, 2.0, 0.0)),
        );
        let surfaces = [
            Surface {
                mesh: &floor,
                to_bake: f,
            },
            Surface {
                mesh: &roof,
                to_bake: r,
            },
            Surface {
                mesh: &wall,
                to_bake: w,
            },
        ];
        let lamp = PointLight {
            position: Vec3::new(-2.0, 1.5, 0.0),
            strength: 1.0,
            reach: 5.0,
            channel: 3,
        };
        let mut grid =
            LightGrid::covering(Vec3::new(-4.0, 0.5, -1.0), Vec3::new(4.0, 1.5, 1.0), 1.0);
        // A point inside the wall, closed.
        let inside = (0..grid.len())
            .find(|&i| grid.point(i).abs_diff_eq(Vec3::new(1.0, 1.5, 0.0), 1e-4))
            .unwrap();
        grid.open[inside] = false;
        bake_grid(&mut grid, &surfaces, &[lamp], &BakeSettings::default());
        let at_point = |p: Vec3| {
            let i = (0..grid.len())
                .find(|&i| grid.point(i).abs_diff_eq(p, 1e-4))
                .unwrap();
            grid.levels[i].map(|l| f32::from(l) / 255.0)
        };
        // 1 m from the lamp, no facing: (1 - 1/5) * 1.
        let near = at_point(Vec3::new(-2.0, 0.5, 0.0));
        assert!((near[3] - 0.8).abs() < 0.01, "{near:?}");
        // Under the roof: no sky. Out in the open, past the wall: sky, and
        // no lamp.
        assert!(near[SKY_CHANNEL] < 0.1, "{near:?}");
        let past = at_point(Vec3::new(3.0, 0.5, 0.0));
        assert_eq!(past[3], 0.0, "behind the wall");
        assert!(past[SKY_CHANNEL] > 0.5, "{past:?}");
        assert_eq!(grid.levels[inside], [0; LIGHT_CHANNELS], "closed");
    }

    #[test]
    fn sky_rays_lean_toward_the_normal() {
        let dirs = hemisphere(256);
        assert!(
            dirs.iter()
                .all(|d| (d.length() - 1.0).abs() < 1e-4 && d.y >= 0.0)
        );
        let mean_up = dirs.iter().map(|d| d.y).sum::<f32>() / dirs.len() as f32;
        // Cosine-weighted: the mean of cos is 2/3.
        assert!((mean_up - 2.0 / 3.0).abs() < 0.01, "{mean_up}");
    }
}
