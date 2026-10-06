//! The retro render path: flat-shaded ramp meshes and the water surface into the palette-indexed
//! frame, with banded lighting and fog and ordered dithering (D-034).

use engine_assets::{Assets, Mesh, Vertex};
use engine_core::math::{Mat4, Vec3};
use engine_presentation::{Gpu, INDEX_FORMAT};
use engine_render_api::look::{Look, MAX_RAMP_LEN};
use engine_render_api::{RenderSnapshot, WaterGrid};

use crate::mesh_cache::MeshCache;
use crate::sky::SkyPass;
use crate::water::WaterPass;

const FRAME_UNIFORM_SIZE: u64 = 64 + 16 * 3 + 16 * 16;
const DRAW_UNIFORM_SIZE: u64 = 128;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const RAMP_TABLE_WIDTH: u32 = 2 + MAX_RAMP_LEN as u32;

pub(crate) struct RetroPath {
    pipeline: wgpu::RenderPipeline,
    frame_layout: wgpu::BindGroupLayout,
    draw_layout: wgpu::BindGroupLayout,
    frame_uniform: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    /// One slot per draw at `draw_stride` bytes; grows, never shrinks.
    draw_uniform: wgpu::Buffer,
    draw_bind_group: wgpu::BindGroup,
    draw_stride: u64,
    draw_capacity: u64,
    /// Reused staging bytes for draw uniforms (no per-frame allocation).
    draw_staging: Vec<u8>,
    /// Look values the frame uniform needs.
    bayer: [f32; 64],
    matrix_size: u32,
    dither_strength: f32,
    fog_bands: u32,
    depth: Option<(wgpu::Texture, wgpu::TextureView, (u32, u32))>,
    water: WaterPass,
    sky: SkyPass,
}

impl RetroPath {
    pub fn new(gpu: &Gpu, look: &Look) -> Self {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("retro"),
            source: wgpu::ShaderSource::Wgsl(
                format!(
                    "{}\n{}",
                    include_str!("look.wgsl"),
                    include_str!("mesh.wgsl")
                )
                .into(),
            ),
        });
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
        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("retro draw"),
            entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX, true)],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("retro"),
            bind_group_layouts: &[Some(&frame_layout), Some(&draw_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("retro"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Unorm16x4,
                        1 => Snorm8x4,
                        2 => Uint8x4,
                    ],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(INDEX_FORMAT.into())],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let frame_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("retro frame"),
            size: FRAME_UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ramp_view = upload_ramps(gpu, look);
        let frame_bind_group = frame_bind_group(gpu, &frame_layout, &frame_uniform, &ramp_view);

        let alignment = u64::from(device.limits().min_uniform_buffer_offset_alignment);
        let draw_stride = DRAW_UNIFORM_SIZE.div_ceil(alignment) * alignment;
        let draw_capacity = 64;
        let draw_uniform = create_draw_buffer(gpu, draw_stride * draw_capacity);
        let draw_bind_group = draw_bind_group(gpu, &draw_layout, &draw_uniform);

        let water = WaterPass::new(gpu, &frame_layout, DEPTH_FORMAT);
        let sky = SkyPass::new(gpu, &frame_layout, DEPTH_FORMAT);
        let mut path = Self {
            pipeline,
            frame_layout,
            draw_layout,
            frame_uniform,
            frame_bind_group,
            draw_uniform,
            draw_bind_group,
            draw_stride,
            draw_capacity,
            draw_staging: Vec::new(),
            bayer: [0.0; 64],
            matrix_size: 4,
            dither_strength: 1.0,
            fog_bands: 1,
            depth: None,
            water,
            sky,
        };
        path.copy_look_params(look);
        path
    }

    pub fn set_water_grid(&mut self, grid: &WaterGrid) {
        self.water.set_grid(grid);
    }

    /// The depth buffer of the last frame (for tests that check geometry).
    pub fn depth_texture(&self) -> Option<&wgpu::Texture> {
        self.depth.as_ref().map(|(t, _, _)| t)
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
    }

    pub fn render(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::TextureView,
        size: (u32, u32),
        snapshot: &RenderSnapshot,
        meshes: &Assets<Mesh>,
        cache: &mut MeshCache,
    ) {
        cache.evict_unloaded(meshes);
        for draw in &snapshot.draws {
            cache.prepare(gpu, draw.mesh, meshes);
        }
        let view_proj = self.write_frame_uniform(gpu, snapshot, size);
        let has_sky = self.sky.prepare(gpu, snapshot, view_proj);
        self.write_draw_uniforms(gpu, snapshot, cache);
        let has_water = self.water.prepare(gpu, snapshot);
        let depth = self.depth_view(gpu, size).clone();

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("retro"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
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
            for (i, draw) in snapshot.draws.iter().enumerate() {
                let Some(mesh) = cache.get(draw.mesh) else {
                    continue;
                };
                let offset = (i as u64 * self.draw_stride) as u32;
                pass.set_bind_group(1, &self.draw_bind_group, &[offset]);
                pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw_indexed(0..mesh.index_count, 0, 0..1);
            }
            if has_water {
                self.water.draw(&mut pass);
            }
        }
        gpu.queue.submit([encoder.finish()]);
    }

    /// Writes the per-frame uniform and returns the view-projection matrix.
    fn write_frame_uniform(&self, gpu: &Gpu, snapshot: &RenderSnapshot, size: (u32, u32)) -> Mat4 {
        let camera = &snapshot.camera;
        let aspect = size.0 as f32 / size.1.max(1) as f32;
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
            0,
        ]);
        w.f32s(&self.bayer);
        gpu.queue.write_buffer(&self.frame_uniform, 0, &bytes);
        view_proj
    }

    fn write_draw_uniforms(&mut self, gpu: &Gpu, snapshot: &RenderSnapshot, cache: &MeshCache) {
        let count = snapshot.draws.len() as u64;
        if count == 0 {
            return;
        }
        if count > self.draw_capacity {
            self.draw_capacity = count.next_power_of_two();
            self.draw_uniform = create_draw_buffer(gpu, self.draw_stride * self.draw_capacity);
            self.draw_bind_group = draw_bind_group(gpu, &self.draw_layout, &self.draw_uniform);
        }
        let stride = self.draw_stride as usize;
        self.draw_staging.clear();
        self.draw_staging.resize(stride * count as usize, 0);
        for (i, draw) in snapshot.draws.iter().enumerate() {
            let Some(mesh) = cache.get(draw.mesh) else {
                continue;
            };
            let model = draw.model * mesh.dequantize;
            let mut w = Writer(&mut self.draw_staging[i * stride..(i + 1) * stride], 0);
            w.f32s(&model.to_cols_array());
            w.f32s(&draw.model.to_cols_array());
        }
        gpu.queue
            .write_buffer(&self.draw_uniform, 0, &self.draw_staging);
    }

    fn depth_view(&mut self, gpu: &Gpu, size: (u32, u32)) -> &wgpu::TextureView {
        if self.depth.as_ref().is_none_or(|(_, _, s)| *s != size) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("retro depth"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.depth = Some((texture, view, size));
        }
        &self.depth.as_ref().expect("just created").1
    }
}

/// Writes little-endian `f32`/`u32` values into a uniform byte buffer.
struct Writer<'a>(&'a mut [u8], usize);

impl Writer<'_> {
    fn f32s(&mut self, values: &[f32]) {
        for v in values {
            self.0[self.1..self.1 + 4].copy_from_slice(&v.to_le_bytes());
            self.1 += 4;
        }
    }

    fn u32s(&mut self, values: &[u32]) {
        for v in values {
            self.0[self.1..self.1 + 4].copy_from_slice(&v.to_le_bytes());
            self.1 += 4;
        }
    }
}

fn uniform_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    dynamic: bool,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: None,
        },
        count: None,
    }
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

use wgpu::util::DeviceExt;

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

fn create_draw_buffer(gpu: &Gpu, size: u64) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("retro draws"),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn draw_bind_group(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("retro draw"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer,
                offset: 0,
                size: wgpu::BufferSize::new(DRAW_UNIFORM_SIZE),
            }),
        }],
    })
}
