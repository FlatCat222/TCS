//! wgpu implementation of the `Renderer` trait, and its render paths.
//!
//! Every path renders a **palette-indexed** frame (`R8Uint`, one palette
//! index per pixel) at the internal resolution; `engine-presentation` turns
//! it into window pixels. This keeps every renderer's output directly
//! comparable to the CPU reference in `engine-render-api::look`.
//!
//! Current state: the "retro" path draws flat-shaded ramp meshes with banded
//! lighting, banded fog, and ordered dithering, matching the CPU reference.
//! Water and sky arrive next.

mod mesh_cache;
mod retro;
mod sky;
mod water;

use engine_assets::{Assets, Mesh};
use engine_presentation::{Gpu, INDEX_FORMAT};
use engine_render_api::{
    Look, RenderError, RenderSnapshot, Renderer, WaterGrid, clamp_internal_resolution,
};

use crate::mesh_cache::MeshCache;
use crate::retro::RetroPath;

const PATHS: &[&str] = &["retro"];

pub struct WgpuRenderer {
    gpu: Gpu,
    size: (u32, u32),
    frame: wgpu::Texture,
    frame_view: wgpu::TextureView,
    path: &'static str,
    retro: RetroPath,
    meshes: MeshCache,
}

impl WgpuRenderer {
    /// `internal_resolution` is clamped to the 640x360 cap.
    pub fn new(gpu: &Gpu, look: &Look, internal_resolution: (u32, u32)) -> Self {
        let size = clamp_internal_resolution(internal_resolution);
        let (frame, frame_view) = create_frame(gpu, size);
        Self {
            gpu: gpu.clone(),
            size,
            frame,
            frame_view,
            path: PATHS[0],
            retro: RetroPath::new(gpu, look),
            meshes: MeshCache::default(),
        }
    }

    /// Sets how the water grid is built (a graphics-quality setting).
    pub fn set_water_grid(&mut self, grid: &WaterGrid) {
        self.retro.set_water_grid(grid);
    }

    /// Reads back the last frame's depth buffer (`Depth32Float`, row-major),
    /// for tests that check geometry. `None` where the backend cannot copy
    /// depth textures (some OpenGL ES drivers). Stalls the GPU.
    pub fn read_depth(&self) -> Option<Vec<f32>> {
        let caps = self.gpu.adapter.get_downlevel_capabilities();
        if !caps
            .flags
            .contains(wgpu::DownlevelFlags::DEPTH_TEXTURE_AND_BUFFER_COPIES)
        {
            return None;
        }
        let texture = self.retro.depth_texture()?;
        let bytes = engine_presentation::readback::read_texture(&self.gpu, texture, 4);
        Some(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect(),
        )
    }

    /// Number of meshes currently uploaded to the GPU.
    pub fn gpu_mesh_count(&self) -> usize {
        self.meshes.len()
    }

    /// The finished palette-indexed frame and its size, for presentation.
    pub fn frame(&self) -> (&wgpu::TextureView, (u32, u32)) {
        (&self.frame_view, self.size)
    }

    /// The frame texture itself (for readback in tests).
    pub fn frame_texture(&self) -> &wgpu::Texture {
        &self.frame
    }
}

impl Renderer for WgpuRenderer {
    fn name(&self) -> &'static str {
        "wgpu"
    }

    fn paths(&self) -> &[&'static str] {
        PATHS
    }

    fn active_path(&self) -> &'static str {
        self.path
    }

    fn set_path(&mut self, path: &str) -> Result<(), RenderError> {
        self.path = PATHS
            .iter()
            .find(|p| **p == path)
            .ok_or_else(|| RenderError::UnknownPath(path.to_owned()))?;
        Ok(())
    }

    fn set_look(&mut self, look: &Look) -> Result<(), RenderError> {
        self.retro.set_look(&self.gpu, look);
        Ok(())
    }

    fn set_internal_resolution(&mut self, width: u32, height: u32) {
        let size = clamp_internal_resolution((width, height));
        if size != self.size {
            (self.frame, self.frame_view) = create_frame(&self.gpu, size);
            self.size = size;
        }
    }

    fn render(
        &mut self,
        snapshot: &RenderSnapshot,
        meshes: &Assets<Mesh>,
    ) -> Result<(), RenderError> {
        engine_core::profile_scope!("render_retro");
        self.retro.render(
            &self.gpu,
            &self.frame_view,
            self.size,
            snapshot,
            meshes,
            &mut self.meshes,
        );
        Ok(())
    }
}

fn create_frame(gpu: &Gpu, (width, height): (u32, u32)) -> (wgpu::Texture, wgpu::TextureView) {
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
