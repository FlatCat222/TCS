//! GPU copies of CPU meshes, uploaded on first use and dropped when the asset
//! is unloaded. GPU resources are always rebuildable from the CPU assets
//! (handoff section 6), which is what makes live renderer switching possible.

use std::collections::HashMap;

use engine_assets::{Assets, Mesh};
use engine_core::Handle;
use engine_core::math::Mat4;
use engine_presentation::Gpu;
use wgpu::util::DeviceExt;

pub(crate) struct GpuMesh {
    pub vertices: wgpu::Buffer,
    /// Each vertex's baked light, zeros if the mesh isn't baked (D-109).
    pub light: wgpu::Buffer,
    pub baked: bool,
    pub indices: wgpu::Buffer,
    pub index_count: u32,
    /// Maps quantized positions (0..1 per axis) back to mesh space.
    pub dequantize: Mat4,
}

#[derive(Default)]
pub(crate) struct MeshCache {
    meshes: HashMap<Handle<Mesh>, GpuMesh>,
}

impl MeshCache {
    /// Uploads `handle` if it is loaded and not cached yet. Returns whether
    /// it is now available.
    pub fn prepare(&mut self, gpu: &Gpu, handle: Handle<Mesh>, assets: &Assets<Mesh>) -> bool {
        if self.meshes.contains_key(&handle) {
            return true;
        }
        let Some(mesh) = assets.get(handle) else {
            return false;
        };
        if mesh.indices.is_empty() {
            return false;
        }
        self.meshes.insert(handle, upload(gpu, mesh));
        true
    }

    pub fn get(&self, handle: Handle<Mesh>) -> Option<&GpuMesh> {
        self.meshes.get(&handle)
    }

    /// Drops GPU copies of meshes that are no longer loaded.
    pub fn evict_unloaded(&mut self, assets: &Assets<Mesh>) {
        self.meshes.retain(|&h, _| assets.get(h).is_some());
    }

    pub fn len(&self) -> usize {
        self.meshes.len()
    }
}

pub(crate) fn upload(gpu: &Gpu, mesh: &Mesh) -> GpuMesh {
    let vertices = gpu
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh vertices"),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
    // Baked light, or zeros so every mesh binds the same layout (D-109).
    let light_bytes: Vec<u8> = if mesh.is_baked() {
        mesh.light.iter().flatten().copied().collect()
    } else {
        vec![0; mesh.vertices.len() * engine_assets::LIGHT_CHANNELS]
    };
    let light = gpu
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh light"),
            contents: &light_bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
    // Index data must be a multiple of 4 bytes; pad an odd u16 count.
    let mut indices = mesh.indices.clone();
    if indices.len() % 2 == 1 {
        indices.push(0);
    }
    let index_bytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
    let index_buffer = gpu
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh indices"),
            contents: &index_bytes,
            usage: wgpu::BufferUsages::INDEX,
        });
    let extent = mesh.bounds.extent();
    GpuMesh {
        vertices,
        light,
        baked: mesh.is_baked(),
        indices: index_buffer,
        index_count: mesh.indices.len() as u32,
        dequantize: Mat4::from_translation(mesh.bounds.min) * Mat4::from_scale(extent),
    }
}
