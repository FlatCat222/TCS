//! The water pass: the water grid displaced by the shared wave function.

use engine_assets::Vertex;
use engine_assets::mesh::water_grid;
use engine_core::waves::MAX_WAVES;
use engine_presentation::{Gpu, INDEX_FORMAT};
use engine_render_api::{RenderSnapshot, WaterGrid};

use crate::mesh_cache::{GpuMesh, upload};

const WATER_UNIFORM_SIZE: u64 = 16 * 3 + 16 * MAX_WAVES as u64 + 16 * 3;

pub(crate) struct WaterPass {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    settings: WaterGrid,
    /// The grid mesh, rebuilt when the settings change.
    grid: Option<GpuMesh>,
    /// Grid mesh bounds, for dequantizing positions in the shader.
    bounds: ([f32; 3], [f32; 3]),
}

impl WaterPass {
    pub fn new(
        gpu: &Gpu,
        frame_layout: &wgpu::BindGroupLayout,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        let device = &gpu.device;
        let source = format!(
            "{}\n{}",
            include_str!("look.wgsl"),
            include_str!("water.wgsl")
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("water"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("water"),
            bind_group_layouts: &[Some(frame_layout), Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("water"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Unorm16x4],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(INDEX_FORMAT.into())],
                compilation_options: Default::default(),
            }),
            // Both sides: the camera may dip below a wave crest.
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water"),
            size: WATER_UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Self {
            pipeline,
            uniform,
            bind_group,
            settings: WaterGrid::default(),
            grid: None,
            bounds: ([0.0; 3], [0.0; 3]),
        }
    }

    pub fn set_grid(&mut self, settings: &WaterGrid) {
        if *settings != self.settings {
            self.settings = settings.clone();
            self.grid = None;
        }
    }

    /// Builds the grid if needed and uploads this frame's water uniform.
    /// Returns whether there is water to draw.
    pub fn prepare(&mut self, gpu: &Gpu, snapshot: &RenderSnapshot) -> bool {
        let Some(water) = &snapshot.water else {
            return false;
        };
        if self.grid.is_none() {
            let s = &self.settings;
            match water_grid(s.inner_half_cells, s.cell_size, s.outer_steps, s.growth, 0) {
                Ok(mesh) => {
                    self.bounds = (mesh.bounds.min.to_array(), mesh.bounds.extent().to_array());
                    self.grid = Some(upload(gpu, &mesh));
                }
                Err(e) => {
                    tracing::error!("water grid settings are invalid: {e}");
                    return false;
                }
            }
        }

        // Snap the grid to its fine cell size so it doesn't swim, and fold
        // the large world/time terms into per-wave phases in f64.
        let cell = f64::from(self.settings.cell_size.max(0.01));
        let ox = (water.center.x / cell).round() * cell;
        let oz = (water.center.z / cell).round() * cell;
        let cam = snapshot.camera.world_position;
        let (params, phases) = water.waves.gpu_params(ox, oz, water.time);

        let mut data = [0f32; (WATER_UNIFORM_SIZE / 4) as usize];
        let mut at = 0;
        let mut put = |values: &[f32]| {
            data[at..at + values.len()].copy_from_slice(values);
            at += values.len();
        };
        put(&[
            (ox - cam.x) as f32,
            (0.0 - cam.y) as f32,
            (oz - cam.z) as f32,
            0.0,
        ]);
        let (min, extent) = self.bounds;
        put(&[min[0], min[1], min[2], 0.0]);
        put(&[extent[0], extent[1], extent[2], 0.0]);
        for p in &params {
            put(p);
        }
        put(&phases);
        put(&[self.settings.fade_start, self.settings.fade_end, 0.0, 0.0]);
        // The shader reads this vec4 as `vec4<u32>`: store the ramp id's bits.
        put(&[f32::from_bits(u32::from(water.ramp)), 0.0, 0.0, 0.0]);
        gpu.queue
            .write_buffer(&self.uniform, 0, bytemuck::cast_slice(&data));
        true
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let Some(grid) = &self.grid else { return };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(1, &self.bind_group, &[]);
        pass.set_vertex_buffer(0, grid.vertices.slice(..));
        pass.set_index_buffer(grid.indices.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..grid.index_count, 0, 0..1);
    }
}
