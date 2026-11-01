//! The retro render path: sky, stars, flat-shaded ramp meshes, and water into
//! a palette-indexed frame at the internal resolution, with banded lighting
//! and fog and ordered dithering (D-034). With a cheap-video look in the
//! snapshot, the scene renders into the VHS pass's texture and that pass
//! writes the frame (D-087); the UI goes on last.

use engine_assets::{Assets, Mesh};
use engine_core::math::{Mat4, Vec3};
use engine_presentation::{Gpu, INDEX_FORMAT};
use engine_render_api::look::{Look, MAX_RAMP_LEN};
use engine_render_api::{RenderSnapshot, WaterGrid};
use wgpu::util::DeviceExt;

use crate::common::{
    DEPTH_FORMAT, DepthTarget, DrawUniforms, Writer, mesh_pipeline, shader, uniform_entry,
};
use crate::mesh_cache::MeshCache;
use crate::sky::SkyPass;
use crate::ui::UiPass;
use crate::vhs::VhsPass;
use crate::water::WaterPass;

const FRAME_UNIFORM_SIZE: u64 = 64 + 16 * 3 + 16 * 16 + 16 * 2 + 16 * 4;
const RAMP_TABLE_WIDTH: u32 = 2 + MAX_RAMP_LEN as u32;

pub(crate) struct RetroPath {
    pipeline: wgpu::RenderPipeline,
    frame_layout: wgpu::BindGroupLayout,
    frame_uniform: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    draws: DrawUniforms,
    /// Look values the frame uniform needs.
    bayer: [f32; 64],
    matrix_size: u32,
    dither_strength: f32,
    fog_bands: u32,
    /// Ramp rows per material (`Look::tint_count`).
    tint_count: u32,
    /// The palette-indexed output at the internal resolution.
    frame: wgpu::Texture,
    frame_view: wgpu::TextureView,
    size: (u32, u32),
    depth: DepthTarget,
    water: WaterPass,
    sky: SkyPass,
    ui: UiPass,
    vhs: VhsPass,
}

impl RetroPath {
    pub fn new(gpu: &Gpu, look: &Look, water: &WaterGrid, size: (u32, u32)) -> Self {
        let device = &gpu.device;
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("retro frame"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT, false),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, // stars read it in the vertex stage
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let draws = DrawUniforms::new(gpu);
        let mesh_shader = shader(
            gpu,
            "retro mesh",
            &[include_str!("look.wgsl"), include_str!("mesh.wgsl")],
        );
        let pipeline = mesh_pipeline(
            gpu,
            "retro mesh",
            &mesh_shader,
            &[Some(&frame_layout), Some(draws.layout())],
            INDEX_FORMAT,
        );
        let water_shader = shader(
            gpu,
            "retro water",
            &[
                include_str!("look.wgsl"),
                include_str!("waves.wgsl"),
                include_str!("water.wgsl"),
            ],
        );

        let frame_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("retro frame"),
            size: FRAME_UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ramp_view = upload_ramps(gpu, look);
        let frame_bind_group = frame_bind_group(gpu, &frame_layout, &frame_uniform, &ramp_view);
        let (frame, frame_view) = create_index_frame(gpu, size);

        let mut path = Self {
            pipeline,
            water: WaterPass::new(gpu, &water_shader, &frame_layout, INDEX_FORMAT, water),
            sky: SkyPass::new(gpu, &frame_layout, DEPTH_FORMAT),
            ui: UiPass::new(gpu),
            vhs: VhsPass::new(gpu),
            frame_layout,
            frame_uniform,
            frame_bind_group,
            draws,
            bayer: [0.0; 64],
            matrix_size: 4,
            dither_strength: 1.0,
            fog_bands: 1,
            tint_count: 1,
            frame,
            frame_view,
            size,
            depth: DepthTarget::default(),
        };
        path.copy_look_params(look);
        path
    }

    pub fn set_water_grid(&mut self, grid: &WaterGrid) {
        self.water.set_grid(grid);
    }

    pub fn set_size(&mut self, gpu: &Gpu, size: (u32, u32)) {
        if size != self.size {
            (self.frame, self.frame_view) = create_index_frame(gpu, size);
            self.size = size;
        }
    }

    pub fn frame(&self) -> (&wgpu::TextureView, (u32, u32)) {
        (&self.frame_view, self.size)
    }

    pub fn frame_texture(&self) -> &wgpu::Texture {
        &self.frame
    }

    pub fn depth_texture(&self) -> Option<&wgpu::Texture> {
        self.depth.texture()
    }

    /// Re-uploads ramps and dither settings after the look changes.
    pub fn set_look(&mut self, gpu: &Gpu, look: &Look) {
        let ramp_view = upload_ramps(gpu, look);
        self.frame_bind_group =
            frame_bind_group(gpu, &self.frame_layout, &self.frame_uniform, &ramp_view);
        self.copy_look_params(look);
    }

    fn copy_look_params(&mut self, look: &Look) {
        self.bayer = [0.0; 64];
        for (dst, src) in self.bayer.iter_mut().zip(look.bayer_table()) {
            *dst = *src;
        }
        self.matrix_size = look.matrix_size();
        self.dither_strength = look.dither_strength();
        self.fog_bands = look.fog_bands();
        self.tint_count = look.tint_count() as u32;
    }

    pub fn render(
        &mut self,
        gpu: &Gpu,
        snapshot: &RenderSnapshot,
        meshes: &Assets<Mesh>,
        cache: &mut MeshCache,
    ) {
        cache.evict_unloaded(meshes);
        for draw in &snapshot.draws {
            cache.prepare(gpu, draw.mesh, meshes);
        }
        let view_proj = self.write_frame_uniform(gpu, snapshot);
        let has_sky = self.sky.prepare(gpu, snapshot, view_proj);
        self.draws.write(gpu, snapshot, cache);
        let has_water = self.water.prepare(gpu, snapshot);
        let depth = self.depth.view(gpu, self.size);

        // With the cheap-video look, the scene goes to its own texture first.
        let scene_view = match snapshot.vhs {
            Some(_) => self.vhs.scene_view(gpu, self.size),
            None => &self.frame_view,
        };
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("retro"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: scene_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        // Clearing an integer target: red holds the index.
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(snapshot.clear_color),
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.frame_bind_group, &[]);
            if has_sky {
                let stars = snapshot.sky.is_some_and(|s| s.stars.is_some());
                self.sky.draw(&mut pass, stars);
            }
            pass.set_pipeline(&self.pipeline);
            self.draws.draw_meshes(&mut pass, snapshot, cache);
            if has_water {
                self.water.draw(&mut pass);
            }
        }
        if let Some(vhs) = &snapshot.vhs {
            self.vhs
                .draw(gpu, &mut encoder, &self.frame_view, self.size, vhs);
        }
        // In-game UI over the scene (D-077).
        self.ui
            .draw(gpu, &mut encoder, &self.frame_view, self.size, &snapshot.ui);
        gpu.queue.submit([encoder.finish()]);
    }

    /// The horizon glow's two vec4s (D-102, render-api `GlowFrame`): toward
    /// it (x, z), the cosine of its width and the sine of its height; its
    /// strength (0 for none), its ramp row, and the sine of its center's
    /// elevation (D-103).
    fn glow_params(&self, snapshot: &RenderSnapshot) -> [f32; 8] {
        let Some(glow) = snapshot.glow else {
            return [0.0; 8];
        };
        let g = glow.prepare();
        let row = u32::from(g.ramp) * self.tint_count;
        [
            g.toward_x,
            g.toward_z,
            g.cos_width,
            g.sin_height,
            g.strength,
            row as f32,
            g.sin_elevation,
            0.0,
        ]
    }

    /// Writes the per-frame uniform and returns the view-projection matrix.
    fn write_frame_uniform(&self, gpu: &Gpu, snapshot: &RenderSnapshot) -> Mat4 {
        let camera = &snapshot.camera;
        let aspect = self.size.0 as f32 / self.size.1.max(1) as f32;
        let view_proj = camera.projection_matrix(aspect) * camera.view_matrix();
        let (direction, intensity) = snapshot
            .lighting
            .directional
            .map_or((Vec3::NEG_Y, 0.0), |d| {
                (d.direction.normalize_or_zero(), d.intensity)
            });
        let mut bytes = [0u8; FRAME_UNIFORM_SIZE as usize];
        let mut w = Writer(&mut bytes, 0);
        w.f32s(&view_proj.to_cols_array());
        w.f32s(&[direction.x, direction.y, direction.z, intensity]);
        w.f32s(&[
            snapshot.lighting.ambient,
            snapshot.fog.start,
            snapshot.fog.end,
            self.dither_strength,
        ]);
        w.u32s(&[
            u32::from(snapshot.fog.color),
            self.fog_bands,
            self.matrix_size,
            self.tint_count | (u32::from(snapshot.lighting.tint) << 16),
        ]);
        w.f32s(&self.bayer);
        w.f32s(&self.glow_params(snapshot));
        // The baked light's channels (D-109): eight scales, then eight tints.
        let channels = &snapshot.lighting.channels;
        w.f32s(&channels.map(|c| c.scale));
        w.u32s(&channels.map(|c| u32::from(c.tint)));
        gpu.queue.write_buffer(&self.frame_uniform, 0, &bytes);
        view_proj
    }
}

fn create_index_frame(
    gpu: &Gpu,
    (width, height): (u32, u32),
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("retro frame"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: INDEX_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    (texture, view)
}

/// Uploads the ramp table: one row per ramp; column 0 length, column 1
/// emissive, then palette indices.
fn upload_ramps(gpu: &Gpu, look: &Look) -> wgpu::TextureView {
    let rows = look.ramps().len().max(1) as u32;
    let mut data = vec![0u8; (RAMP_TABLE_WIDTH * rows) as usize];
    for (r, ramp) in look.ramps().iter().enumerate() {
        let row = &mut data[r * RAMP_TABLE_WIDTH as usize..(r + 1) * RAMP_TABLE_WIDTH as usize];
        row[0] = ramp.colors.len() as u8;
        row[1] = u8::from(ramp.emissive);
        row[2..2 + ramp.colors.len()].copy_from_slice(&ramp.colors);
    }
    if look.ramps().is_empty() {
        data[0] = 1;
    }
    let texture = gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some("ramps"),
            size: wgpu::Extent3d {
                width: RAMP_TABLE_WIDTH,
                height: rows,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &data,
    );
    texture.create_view(&Default::default())
}

fn frame_bind_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    uniform: &wgpu::Buffer,
    ramps: &wgpu::TextureView,
) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("retro frame"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(ramps),
            },
        ],
    })
}
