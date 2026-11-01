//! `render-soft`: a CPU software renderer for the retro path (handoff
//! section 6, D-072). No GPU types anywhere.
//!
//! It draws the same frame as the wgpu retro path (sky, stars, flat-shaded
//! ramp meshes, the sea) into a palette-indexed buffer at the internal
//! resolution, through the look's CPU reference functions in
//! `engine-render-api`. Presentation shows it: through the GPU blit when a
//! GPU exists, or through `softbuffer` when none does.
//!
//! # How a frame is drawn
//! 1. **Setup** (one thread): every mesh and water triangle is transformed,
//!    clipped against the view volume, culled, and given its flat light
//!    level. Water vertices are displaced in parallel jobs first.
//! 2. **Bands** (parallel jobs): the frame is split into horizontal bands of
//!    a few rows, each with its own color and depth rows. A band draws the
//!    sky, the stars, then every triangle that reaches its rows, with a
//!    depth test like the GPU's (`Less`, cleared to 1).
//! 3. The bands are copied into one frame for presentation.

mod raster;
mod rays;
mod shade;
mod sky;
mod water;

use engine_assets::{Assets, Mesh};
use engine_core::jobs;
use engine_core::math::{Mat3, Mat4, Quat, Vec3, Vec4};
use engine_render_api::look::{draw_light, fog_factor, light_level};
use engine_render_api::{
    Fog, GlowFrame, Look, RenderError, RenderSnapshot, Renderer, WaterGrid,
    clamp_internal_resolution,
};

use crate::raster::{ClipVert, ScreenTri, TriShade, fill, setup_triangle};
use crate::rays::Rays;
use crate::sky::{SkyFrame, StarField, StarPixel};
use crate::water::WaterMesh;

const PATHS: &[&str] = &["retro"];

/// Rows per band: small enough to spread over every thread, large enough
/// that skipping triangles outside a band stays cheap.
const BAND_ROWS: u32 = 8;

/// One horizontal strip of the frame with its own color and depth.
struct Band {
    y0: u32,
    rows: u32,
    color: Vec<u8>,
    depth: Vec<f32>,
}

pub struct SoftRenderer {
    look: Look,
    size: (u32, u32),
    bands: Vec<Band>,
    /// The finished frame, row-major palette indices.
    frame: Vec<u8>,
    water: WaterMesh,
    stars: StarField,
    /// Reused every frame (no allocation after warm-up).
    tris: Vec<ScreenTri>,
    star_pixels: Vec<StarPixel>,
    clip_scratch: Vec<ClipVert>,
    rays: Rays,
    /// The untouched frame while the cheap-video look reads it (D-087).
    vhs_scratch: Vec<u8>,
}

impl SoftRenderer {
    /// `internal_resolution` is clamped to the 640x360 cap.
    pub fn new(look: &Look, internal_resolution: (u32, u32)) -> Self {
        let mut renderer = Self {
            look: look.clone(),
            size: (0, 0),
            bands: Vec::new(),
            frame: Vec::new(),
            water: WaterMesh::new(&WaterGrid::default()),
            stars: StarField::default(),
            tris: Vec::new(),
            star_pixels: Vec::new(),
            clip_scratch: Vec::new(),
            rays: Rays::default(),
            vhs_scratch: Vec::new(),
        };
        renderer.resize(clamp_internal_resolution(internal_resolution));
        tracing::info!(threads = jobs::thread_count(), "software renderer ready");
        renderer
    }

    /// The finished frame: row-major palette indices and its size.
    pub fn frame(&self) -> (&[u8], (u32, u32)) {
        (&self.frame, self.size)
    }

    /// The last frame's depth buffer (NDC depth, 1 where nothing was drawn,
    /// row-major), for tests that check geometry. Matches the GPU path's
    /// `read_depth`.
    pub fn read_depth(&self) -> Vec<f32> {
        self.bands
            .iter()
            .flat_map(|b| b.depth.iter().copied())
            .collect()
    }

    /// Sets how the water grid is built (a graphics-quality setting).
    pub fn set_water_grid(&mut self, grid: &WaterGrid) {
        self.water.set_grid(grid);
    }

    fn resize(&mut self, size: (u32, u32)) {
        if size == self.size {
            return;
        }
        self.size = size;
        self.frame = vec![0; (size.0 * size.1) as usize];
        self.bands = (0..size.1.div_ceil(BAND_ROWS))
            .map(|i| {
                let y0 = i * BAND_ROWS;
                let rows = BAND_ROWS.min(size.1 - y0);
                let pixels = (rows * size.0) as usize;
                Band {
                    y0,
                    rows,
                    color: vec![0; pixels],
                    depth: vec![1.0; pixels],
                }
            })
            .collect();
    }

    /// Step 1: every visible triangle of every mesh, in draw order.
    fn setup_meshes(&mut self, snapshot: &RenderSnapshot, meshes: &Assets<Mesh>, view_proj: Mat4) {
        for draw in &snapshot.draws {
            let Some(mesh) = meshes.get(draw.mesh) else {
                continue;
            };
            let extent = mesh.bounds.extent() / 65535.0;
            let to_clip = view_proj
                * draw.model
                * Mat4::from_translation(mesh.bounds.min)
                * Mat4::from_scale(extent);
            let to_world_normal = Mat3::from_mat4(draw.model);
            self.clip_scratch.clear();
            self.clip_scratch.extend(mesh.vertices.iter().map(|v| {
                let q = Vec3::new(
                    f32::from(v.position[0]),
                    f32::from(v.position[1]),
                    f32::from(v.position[2]),
                );
                to_clip * q.extend(1.0)
            }));
            let baked = mesh.is_baked();
            for tri in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = [0, 1, 2].map(|i| usize::from(tri[i]));
                let first = &mesh.vertices[a];
                let clip = [
                    self.clip_scratch[a],
                    self.clip_scratch[b],
                    self.clip_scratch[c],
                ];
                if baked {
                    // Baked light (D-109): each corner's levels, mixed per
                    // pixel by the frame's channels.
                    let levels = [a, b, c].map(|i| mesh.light[i].map(|l| f32::from(l) / 255.0));
                    let shade = TriShade {
                        baked: true,
                        draw_tint: draw.tint,
                        ..TriShade::flat(first.ramp, 0, draw.light, draw.fog, false)
                    };
                    setup_triangle(clip, levels, self.size, true, shade, &mut self.tris);
                    continue;
                }
                // Flat shading: the first corner's normal (the GPU's
                // provoking vertex), snorm-decoded.
                let n = Vec3::new(
                    snorm(first.normal[0]),
                    snorm(first.normal[1]),
                    snorm(first.normal[2]),
                );
                let normal = (to_world_normal * n).normalize_or_zero();
                let (light, tint) = draw_light(
                    light_level(normal, &snapshot.lighting),
                    snapshot.lighting.tint,
                    draw.light,
                    draw.tint,
                );
                let shade = TriShade::flat(first.ramp, tint, light, draw.fog, false);
                setup_triangle(clip, [[0.0; 8]; 3], self.size, true, shade, &mut self.tris);
            }
        }
    }
}

/// Decodes an `i8` snorm component like the GPU's `Snorm8x4`.
fn snorm(v: i8) -> f32 {
    (f32::from(v) / 127.0).max(-1.0)
}

/// Everything the bands read for one frame (shared, read-only).
struct FrameInput<'a> {
    look: &'a Look,
    size: (u32, u32),
    fog: Fog,
    clear_color: u8,
    sky: Option<SkyFrame>,
    stars: &'a [StarPixel],
    /// Mesh triangles, then the water's batches, in draw order.
    tris: &'a [ScreenTri],
    water: &'a [Vec<ScreenTri>],
    /// The view ray through each pixel.
    rays: &'a Rays,
    /// View space to the dry box's space (inside is -1..1), if any.
    view_to_dry: Option<Mat4>,
    /// A glow on the horizon over the sky and fog (D-102), and the camera's
    /// rotation, which turns a view ray into a world direction for it.
    glow: Option<GlowFrame>,
    view_to_world: Quat,
    /// The baked light's channels as they are this frame (D-109).
    channels: [engine_render_api::ChannelLight; engine_assets::LIGHT_CHANNELS],
}

impl FrameInput<'_> {
    /// `base` with the glow drawn over it, for the view ray `ray` at `(x, y)`.
    fn glow_over(&self, ray: Vec3, base: u8, x: u32, y: u32) -> u8 {
        match &self.glow {
            Some(glow) => {
                let dir = (self.view_to_world * ray).normalize_or_zero();
                engine_render_api::glow::over(self.look, glow, dir, base, x, y)
            }
            None => base,
        }
    }
}

/// Step 2 for one band.
fn draw_band(band: &mut Band, input: &FrameInput<'_>) {
    let width = input.size.0;
    let look = input.look;
    // Sky (or the clear color), then stars, all behind everything.
    for row in 0..band.rows {
        let y = band.y0 + row;
        let line = &mut band.color[(row * width) as usize..][..width as usize];
        match &input.sky {
            Some(sky) => {
                for (x, px) in line.iter_mut().enumerate() {
                    let ray = input.rays.at(x as u32, y);
                    let color = sky.color(look, input.fog.color, ray, x as u32, y);
                    *px = input.glow_over(ray, color, x as u32, y);
                }
            }
            None => line.fill(input.clear_color),
        }
    }
    band.depth.fill(1.0);
    let rows = (band.y0, band.y0 + band.rows);
    for s in input.stars {
        if (rows.0..rows.1).contains(&s.y) {
            band.color[((s.y - band.y0) * width + s.x) as usize] = s.color;
        }
    }

    let all = input.tris.iter().chain(input.water.iter().flatten());
    for tri in all {
        if tri.y_max < rows.0 || tri.y_min >= rows.1 {
            continue;
        }
        let shade = &tri.shade;
        fill(tri, width, rows, |x, y, depth, inv_w, lw| {
            let i = ((y - band.y0) * width + x) as usize;
            if depth >= band.depth[i] {
                return;
            }
            // The view-space position under this pixel center, from w.
            let view = input.rays.at(x, y) / inv_w;
            if shade.water
                && let Some(to_dry) = &input.view_to_dry
            {
                let q = *to_dry * Vec4::new(view.x, view.y, view.z, 1.0);
                if q.x.abs() < 1.0 && q.y.abs() < 1.0 && q.z.abs() < 1.0 {
                    return; // inside the hull: no sea here
                }
            }
            let fog = fog_factor(view.length(), &input.fog) * shade.fog;
            // The fog takes the glow's colors where there is one (D-102).
            let fog_color = if fog > 0.0 {
                input.glow_over(view, input.fog.color, x, y)
            } else {
                input.fog.color
            };
            let (light, tint) = shade.light_at(lw, inv_w, &input.channels);
            band.color[i] = shade::shade(look, shade.ramp, tint, light, fog, fog_color, x, y);
            band.depth[i] = depth;
        });
    }
}

impl Renderer for SoftRenderer {
    fn name(&self) -> &'static str {
        "soft"
    }

    fn paths(&self) -> &[&'static str] {
        PATHS
    }

    fn active_path(&self) -> &'static str {
        PATHS[0]
    }

    fn set_path(&mut self, path: &str) -> Result<(), RenderError> {
        if PATHS.contains(&path) {
            Ok(())
        } else {
            Err(RenderError::UnknownPath(path.to_owned()))
        }
    }

    fn set_look(&mut self, look: &Look) -> Result<(), RenderError> {
        self.look = look.clone();
        Ok(())
    }

    fn set_internal_resolution(&mut self, width: u32, height: u32) {
        self.resize(clamp_internal_resolution((width, height)));
    }

    /// The retro path renders at the internal resolution only.
    fn set_output_size(&mut self, _width: u32, _height: u32) {}

    fn render(
        &mut self,
        snapshot: &RenderSnapshot,
        meshes: &Assets<Mesh>,
    ) -> Result<(), RenderError> {
        engine_core::profile_scope!("render_soft");
        let camera = &snapshot.camera;
        let aspect = self.size.0 as f32 / self.size.1.max(1) as f32;
        let projection = camera.projection_matrix(aspect);
        let view_proj = projection * camera.view_matrix();

        self.tris.clear();
        {
            engine_core::profile_scope!("soft_setup");
            self.setup_meshes(snapshot, meshes, view_proj);
            if let Some(water) = &snapshot.water {
                self.water.prepare(
                    water,
                    camera.world_position,
                    view_proj,
                    &snapshot.lighting,
                    self.size,
                );
            } else {
                self.water.clear();
            }
        }
        self.rays
            .update(self.size, projection.x_axis.x, projection.y_axis.y);
        let sky = snapshot
            .sky
            .as_ref()
            .map(|s| SkyFrame::new(s, camera.rotation));
        self.star_pixels.clear();
        if let Some(sky) = &snapshot.sky
            && let Some(stars) = &sky.stars
        {
            self.stars.project(
                &self.look,
                stars,
                sky.haze,
                view_proj,
                self.size,
                &mut self.star_pixels,
            );
        }
        // View space -> camera-relative world (the camera's rotation) -> the
        // dry box's own space.
        let view_to_dry = snapshot.water.and_then(|w| w.dry).map(|dry| {
            let box_to_rel = Mat4::from_scale_rotation_translation(
                dry.half_extents.max(Vec3::splat(1e-3)),
                dry.rotation,
                (dry.center - camera.world_position).as_vec3(),
            );
            box_to_rel.inverse() * Mat4::from_quat(camera.rotation)
        });

        let input = FrameInput {
            look: &self.look,
            size: self.size,
            fog: snapshot.fog,
            clear_color: snapshot.clear_color,
            sky,
            stars: &self.star_pixels,
            tris: &self.tris,
            water: self.water.batches(),
            rays: &self.rays,
            view_to_dry,
            glow: snapshot.glow.map(|g| g.prepare()),
            view_to_world: camera.rotation,
            channels: snapshot.lighting.channels,
        };
        {
            engine_core::profile_scope!("soft_bands");
            jobs::for_each_mut(&mut self.bands, |_, band| draw_band(band, &input));
        }
        for band in &self.bands {
            let start = (band.y0 * self.size.0) as usize;
            self.frame[start..start + band.color.len()].copy_from_slice(&band.color);
        }
        // The cheap-video look over the scene, under the UI (D-087).
        if let Some(vhs) = &snapshot.vhs {
            engine_core::profile_scope!("soft_vhs");
            engine_render_api::vhs::apply(vhs, &mut self.frame, self.size, &mut self.vhs_scratch);
        }
        // In-game UI over the scene (D-077).
        engine_render_api::ui::draw(&snapshot.ui, &mut self.frame, self.size);
        Ok(())
    }
}
