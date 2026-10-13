//! The cheap-video pass for the retro path (D-087). When a snapshot has a
//! [`Vhs`], the scene renders into this pass's own index texture instead of
//! the frame; the pass then writes every frame pixel from it, in `vhs.wgsl`
//! (matching render-api's CPU reference exactly). No texture copies, so it
//! stays on the downlevel and OpenGL path.

use engine_presentation::{Gpu, INDEX_FORMAT};
use engine_render_api::Vhs;

pub(crate) struct VhsPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    /// The scene's index texture, its view, and the bind group, for the
    /// current frame size (made the first time the effect is used).
    target: Option<(
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::BindGroup,
        (u32, u32),
    )>,
}

/// Four `vec4<u32>`s (see `vhs.wgsl`).
const UNIFORM_SIZE: u64 = 64;

impl VhsPass {
    pub fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("vhs"),
            source: wgpu::ShaderSource::Wgsl(include_str!("vhs.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("vhs"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(UNIFORM_SIZE),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("vhs"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vhs"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(INDEX_FORMAT.into())],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vhs"),
            size: UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            uniform,
            target: None,
        }
    }

    /// The texture the scene should render into this frame, sized `size`
    /// (made or remade as needed).
    pub fn scene_view(&mut self, gpu: &Gpu, size: (u32, u32)) -> &wgpu::TextureView {
        if self.target.as_ref().is_none_or(|t| t.3 != size) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("vhs scene"),
                size: wgpu::Extent3d {
                    width: size.0,
                    height: size.1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: INDEX_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("vhs"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                ],
            });
            self.target = Some((texture, view, bind_group, size));
        }
        &self.target.as_ref().expect("just made").1
    }

    /// Writes every pixel of `frame` from the scene texture with the effect,
    /// recording into `encoder`. Call after the scene has rendered into
    /// [`scene_view`](Self::scene_view) of the same size.
    pub fn draw(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::TextureView,
        size: (u32, u32),
        vhs: &Vhs,
    ) {
        let Some((_, _, bind_group, _)) = self.target.as_ref() else {
            return;
        };
        let p = vhs.params(size.1);
        let words: [u32; 16] = [
            p.seed,
            p.snow,
            p.band_snow,
            p.jitter,
            p.snow_colors[0],
            p.snow_colors[1],
            p.snow_colors[2],
            p.snow_colors[3],
            p.bleed,
            p.band_top as u32,
            p.band_rows,
            p.band_shift,
            size.0,
            size.1,
            0,
            0,
        ];
        let mut bytes = [0u8; UNIFORM_SIZE as usize];
        for (chunk, w) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            chunk.copy_from_slice(&w.to_le_bytes());
        }
        gpu.queue.write_buffer(&self.uniform, 0, &bytes);

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vhs"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: frame,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    // Every pixel is written.
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
