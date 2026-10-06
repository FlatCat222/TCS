//! The sky pass: banded gradient, haze, and twinkling stars (`sky.wgsl`).

use engine_core::math::Mat4;
use engine_presentation::{Gpu, INDEX_FORMAT};
use engine_render_api::RenderSnapshot;
use engine_render_api::sky::generate_stars;
use wgpu::util::DeviceExt;

const SKY_UNIFORM_SIZE: u64 = 64 + 16 + 16;
/// Twinkle clock wraps after this many cycles to stay precise in `f32`.
const TWINKLE_WRAP: f64 = 1000.0;

pub(crate) struct SkyPass {
    sky_pipeline: wgpu::RenderPipeline,
    star_pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    /// Star vertices and the (count, seed, min elevation) they were built for.
    stars: Option<(wgpu::Buffer, u32, (u32, u32, u32))>,
}

impl SkyPass {
    pub fn new(
        gpu: &Gpu,
        frame_layout: &wgpu::BindGroupLayout,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        let device = &gpu.device;
        let source = format!(
            "{}\n{}",
            include_str!("look.wgsl"),
            include_str!("sky.wgsl")
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky"),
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
            label: Some("sky"),
            bind_group_layouts: &[Some(frame_layout), Some(&layout)],
            immediate_size: 0,
        });
        // The sky and stars sit behind everything: they ignore depth and
        // don't write it, so the scene drawn afterwards covers them.
        let behind = wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        };
        let pipeline =
            |label, vs, fs, buffers: &[Option<wgpu::VertexBufferLayout<'_>>], topology| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vs),
                        buffers,
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fs),
                        targets: &[Some(INDEX_FORMAT.into())],
                        compilation_options: Default::default(),
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology,
                        ..Default::default()
                    },
                    depth_stencil: Some(behind.clone()),
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
        let sky_pipeline = pipeline(
            "sky",
            "vs_sky",
            "fs_sky",
            &[],
            wgpu::PrimitiveTopology::TriangleList,
        );
        let star_pipeline = pipeline(
            "stars",
            "vs_star",
            "fs_star",
            &[Some(wgpu::VertexBufferLayout {
                array_stride: 32,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
            })],
            wgpu::PrimitiveTopology::PointList,
        );
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky"),
            size: SKY_UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Self {
            sky_pipeline,
            star_pipeline,
            uniform,
            bind_group,
            stars: None,
        }
    }

    /// Uploads this frame's sky uniform (and the star field if it changed).
    /// Returns whether there is a sky to draw.
    pub fn prepare(&mut self, gpu: &Gpu, snapshot: &RenderSnapshot, view_proj: Mat4) -> bool {
        let Some(sky) = &snapshot.sky else {
            return false;
        };
        if let Some(stars) = &sky.stars {
            let key = (
                stars.count,
                stars.seed,
                stars.min_elevation_degrees.to_bits(),
            );
            if self.stars.as_ref().is_none_or(|(_, _, k)| *k != key) {
                let data: Vec<f32> =
                    generate_stars(stars.count, stars.seed, stars.min_elevation_degrees)
                        .iter()
                        .flat_map(|s| {
                            let d = s.direction;
                            [d.x, d.y, d.z, s.rank, s.brightness, s.phase, s.rate, 0.0]
                        })
                        .collect();
                let buffer = gpu
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("stars"),
                        contents: bytemuck::cast_slice(&data),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                self.stars = Some((buffer, stars.count, key));
            }
        }
        let (visibility, clock) = sky.stars.map_or((0.0, 0.0), |s| {
            let clock = (s.time * f64::from(s.twinkle_hz)).rem_euclid(TWINKLE_WRAP);
            (s.visibility, clock as f32)
        });
        let mut data = [0f32; (SKY_UNIFORM_SIZE / 4) as usize];
        data[..16].copy_from_slice(&view_proj.inverse().to_cols_array());
        data[16..20].copy_from_slice(&[
            sky.gradient_degrees.to_radians(),
            sky.haze,
            visibility,
            clock,
        ]);
        // The shader reads the last vec4 as `vec4<u32>`: store the ramp ids' bits.
        let star_ramp = sky.stars.map_or(0, |s| s.ramp);
        data[20] = f32::from_bits(u32::from(sky.ramp));
        data[21] = f32::from_bits(u32::from(star_ramp));
        gpu.queue
            .write_buffer(&self.uniform, 0, bytemuck::cast_slice(&data));
        true
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, with_stars: bool) {
        pass.set_bind_group(1, &self.bind_group, &[]);
        pass.set_pipeline(&self.sky_pipeline);
        pass.draw(0..3, 0..1);
        if let (true, Some((buffer, count, _))) = (with_stars, &self.stars) {
            pass.set_pipeline(&self.star_pipeline);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..*count, 0..1);
        }
    }
}
