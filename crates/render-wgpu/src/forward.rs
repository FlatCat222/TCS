//! The forward render path: a plain, full-resolution look with smooth
//! lighting, smooth fog, and a smooth sky (no palette, banding, or dither).
//! It exists to prove live render-path switching (handoff section 9, item
//! 6) and as a neutral reference view. It draws the same snapshot as the
//! retro path: meshes (each ramp's brightest color as albedo), the same
//! waves, and the sky gradient. Stars are retro-only.

use engine_assets::{Assets, Mesh};
use engine_core::math::Vec3;
use engine_presentation::Gpu;
use engine_render_api::{Look, RenderSnapshot, WaterGrid};

use crate::common::{
    DEPTH_FORMAT, DepthTarget, DrawUniforms, Writer, mesh_pipeline, shader, uniform_entry,
};
use crate::mesh_cache::MeshCache;
use crate::water::WaterPass;

/// The forward path's output format: display (sRGB-encoded) values.
pub(crate) const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const FRAME_UNIFORM_SIZE: u64 = 64 * 2 + 16 * 6 + 16 * 256;

pub(crate) struct ForwardPath {
    mesh_pipeline: wgpu::RenderPipeline,
    sky_pipeline: wgpu::RenderPipeline,
    frame_uniform: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    draws: DrawUniforms,
    water: WaterPass,
    look: Look,
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    size: (u32, u32),
    depth: DepthTarget,
    /// Reused bytes for the frame uniform (no per-frame allocation).
    staging: Vec<u8>,
}

impl ForwardPath {
    pub fn new(gpu: &Gpu, look: &Look, water: &WaterGrid, size: (u32, u32)) -> Self {
        let device = &gpu.device;
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("forward frame"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT, false)],
        });
        let draws = DrawUniforms::new(gpu);
        let common = include_str!("forward.wgsl");
        let mesh_shader = shader(
            gpu,
            "forward mesh",
            &[common, include_str!("forward_mesh.wgsl")],
        );
        let mesh_pipeline = mesh_pipeline(
            gpu,
            "forward mesh",
            &mesh_shader,
            &[Some(&frame_layout), Some(draws.layout())],
            COLOR_FORMAT,
        );
        let water_shader = shader(
            gpu,
            "forward water",
            &[
                common,
                include_str!("waves.wgsl"),
                include_str!("forward_water.wgsl"),
            ],
        );
        let sky_shader = shader(
            gpu,
            "forward sky",
            &[common, include_str!("forward_sky.wgsl")],
        );
        let sky_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("forward sky"),
            bind_group_layouts: &[Some(&frame_layout)],
            immediate_size: 0,
        });
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("forward sky"),
            layout: Some(&sky_layout),
            vertex: wgpu::VertexState {
                module: &sky_shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(COLOR_FORMAT.into())],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            // Behind everything: ignore and don't write depth.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let frame_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("forward frame"),
            size: FRAME_UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("forward frame"),
            layout: &frame_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_uniform.as_entire_binding(),
            }],
        });
        let (color, color_view) = create_color_target(gpu, size);
        Self {
            mesh_pipeline,
            sky_pipeline,
            water: WaterPass::new(gpu, &water_shader, &frame_layout, COLOR_FORMAT, water),
            frame_uniform,
            frame_bind_group,
            draws,
            look: look.clone(),
            color,
            color_view,
            size,
            depth: DepthTarget::default(),
            staging: vec![0; FRAME_UNIFORM_SIZE as usize],
        }
    }

    pub fn set_look(&mut self, look: &Look) {
        self.look = look.clone();
    }

    pub fn set_water_grid(&mut self, grid: &WaterGrid) {
        self.water.set_grid(grid);
    }

    pub fn set_size(&mut self, gpu: &Gpu, size: (u32, u32)) {
        let size = (size.0.max(1), size.1.max(1));
        if size != self.size {
            (self.color, self.color_view) = create_color_target(gpu, size);
            self.size = size;
        }
    }

    pub fn frame_view(&self) -> &wgpu::TextureView {
        &self.color_view
    }

    pub fn frame_texture(&self) -> &wgpu::Texture {
        &self.color
    }

    pub fn depth_texture(&self) -> Option<&wgpu::Texture> {
        self.depth.texture()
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
        self.write_frame_uniform(gpu, snapshot);
        self.draws.write(gpu, snapshot, cache);
        let has_water = self.water.prepare(gpu, snapshot);
        let depth = self.depth.view(gpu, self.size);
        let clear = self.rgb(snapshot.clear_color);

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("forward"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(clear.x),
                            g: f64::from(clear.y),
                            b: f64::from(clear.z),
                            a: 1.0,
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
            if snapshot.sky.is_some() {
                pass.set_pipeline(&self.sky_pipeline);
                pass.draw(0..3, 0..1);
            }
            pass.set_pipeline(&self.mesh_pipeline);
            self.draws.draw_meshes(&mut pass, snapshot, cache);
            if has_water {
                self.water.draw(&mut pass);
            }
        }
        gpu.queue.submit([encoder.finish()]);
    }

    /// A palette color as 0..1 floats (display values).
    fn rgb(&self, index: u8) -> Vec3 {
        let [r, g, b] = self
            .look
            .palette()
            .get(usize::from(index))
            .copied()
            .unwrap_or([0, 0, 0]);
        Vec3::new(f32::from(r), f32::from(g), f32::from(b)) / 255.0
    }

    fn write_frame_uniform(&mut self, gpu: &Gpu, snapshot: &RenderSnapshot) {
        let camera = &snapshot.camera;
        let aspect = self.size.0 as f32 / self.size.1.max(1) as f32;
        let view_proj = camera.projection_matrix(aspect) * camera.view_matrix();
        let (direction, intensity) = snapshot
            .lighting
            .directional
            .map_or((Vec3::NEG_Y, 0.0), |d| {
                (d.direction.normalize_or_zero(), d.intensity)
            });
        let fog = self.rgb(snapshot.fog.color);
        let ramps = self.look.ramps();
        let tints = self.look.tint_count();
        // Each material's white-light ramp (row `material * tints`).
        let ramp_end = |ramp: u8, last: bool| {
            ramps
                .get(usize::from(ramp) * tints)
                .map_or(Vec3::ZERO, |r| {
                    let i = if last { r.colors.len() - 1 } else { 0 };
                    self.rgb(r.colors[i])
                })
        };
        let (horizon, zenith, gradient, haze) =
            snapshot
                .sky
                .map_or((Vec3::ZERO, Vec3::ZERO, 1.0, 0.0), |s| {
                    (
                        ramp_end(s.ramp, false),
                        ramp_end(s.ramp, true),
                        s.gradient_degrees.to_radians(),
                        s.haze,
                    )
                });

        let mut staging = std::mem::take(&mut self.staging);
        staging.fill(0);
        let mut w = Writer(&mut staging, 0);
        w.f32s(&view_proj.to_cols_array());
        w.f32s(&view_proj.inverse().to_cols_array());
        w.f32s(&[direction.x, direction.y, direction.z, intensity]);
        w.f32s(&[
            snapshot.lighting.ambient,
            snapshot.fog.start,
            snapshot.fog.end,
            0.0,
        ]);
        w.f32s(&[fog.x, fog.y, fog.z, 1.0]);
        w.f32s(&[horizon.x, horizon.y, horizon.z, 1.0]);
        w.f32s(&[zenith.x, zenith.y, zenith.z, 1.0]);
        w.f32s(&[gradient, haze, 0.0, 0.0]);
        for ramp in ramps.iter().step_by(tints.max(1)).take(256) {
            let c = self.rgb(ramp.colors[0]);
            w.f32s(&[c.x, c.y, c.z, if ramp.emissive { 1.0 } else { 0.0 }]);
        }
        gpu.queue.write_buffer(&self.frame_uniform, 0, &staging);
        self.staging = staging;
    }
}

fn create_color_target(
    gpu: &Gpu,
    (width, height): (u32, u32),
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("forward color"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    (texture, view)
}
