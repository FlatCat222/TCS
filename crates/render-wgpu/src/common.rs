//! Pieces shared by every render path: depth target, per-draw uniforms, the
//! mesh vertex layout, and the mesh draw loop.

use engine_assets::Vertex;
use engine_presentation::Gpu;
use engine_render_api::RenderSnapshot;

use crate::mesh_cache::MeshCache;

pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const DRAW_UNIFORM_SIZE: u64 = 144;

/// The mesh vertex layout: quantized position, packed normal, ramp id.
pub(crate) const MESH_ATTRIBUTES: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Unorm16x4, 1 => Snorm8x4, 2 => Uint8x4];

pub(crate) fn mesh_vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &MESH_ATTRIBUTES,
    }
}

/// Each vertex's baked light (D-109), in a second buffer: eight levels as
/// two `Unorm8x4` (zeros for a mesh that isn't baked).
pub(crate) const LIGHT_ATTRIBUTES: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![3 => Unorm8x4, 4 => Unorm8x4];

pub(crate) fn light_vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: engine_assets::LIGHT_CHANNELS as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &LIGHT_ATTRIBUTES,
    }
}

pub(crate) fn uniform_entry(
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

/// Writes little-endian `f32`/`u32` values into a uniform byte buffer.
pub(crate) struct Writer<'a>(pub &'a mut [u8], pub usize);

impl Writer<'_> {
    pub fn f32s(&mut self, values: &[f32]) {
        for v in values {
            self.0[self.1..self.1 + 4].copy_from_slice(&v.to_le_bytes());
            self.1 += 4;
        }
    }

    pub fn u32s(&mut self, values: &[u32]) {
        for v in values {
            self.0[self.1..self.1 + 4].copy_from_slice(&v.to_le_bytes());
            self.1 += 4;
        }
    }
}

/// A depth buffer that follows the target size. Kept readable for tests.
#[derive(Default)]
pub(crate) struct DepthTarget {
    target: Option<(wgpu::Texture, wgpu::TextureView, (u32, u32))>,
}

impl DepthTarget {
    pub fn view(&mut self, gpu: &Gpu, size: (u32, u32)) -> wgpu::TextureView {
        if self.target.as_ref().is_none_or(|(_, _, s)| *s != size) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("depth"),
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
            self.target = Some((texture, view, size));
        }
        self.target.as_ref().expect("just created").1.clone()
    }

    pub fn texture(&self) -> Option<&wgpu::Texture> {
        self.target.as_ref().map(|(t, _, _)| t)
    }
}

/// Per-draw model matrices in one uniform buffer, bound with dynamic offsets.
/// The buffer grows (never shrinks) and its staging bytes are reused, so
/// frames don't allocate after warm-up.
pub(crate) struct DrawUniforms {
    layout: wgpu::BindGroupLayout,
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    stride: u64,
    capacity: u64,
    staging: Vec<u8>,
}

impl DrawUniforms {
    pub fn new(gpu: &Gpu) -> Self {
        let layout = gpu
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("draws"),
                entries: &[uniform_entry(0, wgpu::ShaderStages::VERTEX, true)],
            });
        let alignment = u64::from(gpu.device.limits().min_uniform_buffer_offset_alignment);
        let stride = DRAW_UNIFORM_SIZE.div_ceil(alignment) * alignment;
        let capacity = 64;
        let buffer = create_buffer(gpu, stride * capacity);
        let bind_group = bind_group(gpu, &layout, &buffer);
        Self {
            layout,
            buffer,
            bind_group,
            stride,
            capacity,
            staging: Vec::new(),
        }
    }

    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// Uploads each draw's model matrix (with the mesh's dequantization
    /// folded in), its normal matrix, and its added light and fog scale.
    pub fn write(&mut self, gpu: &Gpu, snapshot: &RenderSnapshot, cache: &MeshCache) {
        let count = snapshot.draws.len() as u64;
        if count == 0 {
            return;
        }
        if count > self.capacity {
            self.capacity = count.next_power_of_two();
            self.buffer = create_buffer(gpu, self.stride * self.capacity);
            self.bind_group = bind_group(gpu, &self.layout, &self.buffer);
        }
        let stride = self.stride as usize;
        self.staging.clear();
        self.staging.resize(stride * count as usize, 0);
        for (i, draw) in snapshot.draws.iter().enumerate() {
            let Some(mesh) = cache.get(draw.mesh) else {
                continue;
            };
            let model = draw.model * mesh.dequantize;
            let mut w = Writer(&mut self.staging[i * stride..(i + 1) * stride], 0);
            w.f32s(&model.to_cols_array());
            w.f32s(&draw.model.to_cols_array());
            // w: 1 for a baked mesh, lit by its baked light (D-109).
            let baked = if mesh.baked { 1.0 } else { 0.0 };
            w.f32s(&[draw.light, draw.fog, f32::from(draw.tint), baked]);
        }
        gpu.queue.write_buffer(&self.buffer, 0, &self.staging);
    }

    /// Draws every snapshot mesh that is uploaded, with the current pipeline.
    pub fn draw_meshes(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        snapshot: &RenderSnapshot,
        cache: &MeshCache,
    ) {
        for (i, draw) in snapshot.draws.iter().enumerate() {
            let Some(mesh) = cache.get(draw.mesh) else {
                continue;
            };
            let offset = (i as u64 * self.stride) as u32;
            pass.set_bind_group(1, &self.bind_group, &[offset]);
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, mesh.light.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        }
    }
}

fn create_buffer(gpu: &Gpu, size: u64) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("draws"),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn bind_group(gpu: &Gpu, layout: &wgpu::BindGroupLayout, buffer: &wgpu::Buffer) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("draws"),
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

/// Creates a mesh pipeline for `shader` writing `target` with depth.
pub(crate) fn mesh_pipeline(
    gpu: &Gpu,
    label: &str,
    shader: &wgpu::ShaderModule,
    layouts: &[Option<&wgpu::BindGroupLayout>],
    target: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let pipeline_layout = gpu
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: layouts,
            immediate_size: 0,
        });
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(mesh_vertex_layout()), Some(light_vertex_layout())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_main"),
                targets: &[Some(target.into())],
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
        })
}

/// A shader module from several WGSL files joined in order.
pub(crate) fn shader(gpu: &Gpu, label: &str, parts: &[&str]) -> wgpu::ShaderModule {
    gpu.device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(parts.join("\n").into()),
        })
}
