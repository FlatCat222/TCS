//! wgpu implementation of the `Renderer` trait, and its render paths.
//!
//! - **"retro"** (`retro.rs`, the default): the TCS look. Renders a
//!   palette-indexed frame at the internal resolution, matching the CPU
//!   reference in `engine-render-api::look`; presentation upscales it.
//! - **"forward"** (`forward.rs`): a plain full-resolution path with smooth
//!   lighting and fog, which proves live switching (D-054). It draws no
//!   in-game UI (it is for developer comparison).
//!
//! The retro path lays the snapshot's UI over its frame (`ui.rs`, D-077).
//!
//! Only the active path exists. Switching builds the new path from CPU-side
//! data (look, water settings, sizes) and drops the old one; GPU copies of
//! meshes are shared and survive the switch. The game never notices.

mod common;
mod forward;
mod mesh_cache;
mod retro;
mod sky;
mod ui;
mod vhs;
mod water;

use engine_assets::{Assets, Mesh};
use engine_presentation::{Frame, Gpu};
use engine_render_api::{
    Look, RenderError, RenderSnapshot, Renderer, WaterGrid, clamp_internal_resolution,
};

use crate::forward::ForwardPath;
use crate::mesh_cache::MeshCache;
use crate::retro::RetroPath;

const PATHS: &[&str] = &["retro", "forward"];

/// The active path. Boxed: paths are large, and only built on a switch.
enum Active {
    Retro(Box<RetroPath>),
    Forward(Box<ForwardPath>),
}

pub struct WgpuRenderer {
    gpu: Gpu,
    look: Look,
    water: WaterGrid,
    internal_size: (u32, u32),
    output_size: (u32, u32),
    active: Active,
    meshes: MeshCache,
}

impl WgpuRenderer {
    /// Starts on the "retro" path. `internal_resolution` is clamped to the
    /// 640x360 cap.
    pub fn new(gpu: &Gpu, look: &Look, internal_resolution: (u32, u32)) -> Self {
        let internal_size = clamp_internal_resolution(internal_resolution);
        let water = WaterGrid::default();
        Self {
            active: Active::Retro(Box::new(RetroPath::new(gpu, look, &water, internal_size))),
            gpu: gpu.clone(),
            look: look.clone(),
            water,
            internal_size,
            output_size: (1280, 720),
            meshes: MeshCache::default(),
        }
    }

    /// The finished frame, for presentation.
    pub fn frame(&self) -> Frame<'_> {
        match &self.active {
            Active::Retro(p) => {
                let (view, size) = p.frame();
                Frame::Indexed { view, size }
            }
            Active::Forward(p) => Frame::Color {
                view: p.frame_view(),
            },
        }
    }

    /// The active path's output texture (for readback in tests):
    /// `R8Uint` palette indices for "retro", `Rgba8Unorm` for "forward".
    pub fn frame_texture(&self) -> &wgpu::Texture {
        match &self.active {
            Active::Retro(p) => p.frame_texture(),
            Active::Forward(p) => p.frame_texture(),
        }
    }

    /// Sets how the water grid is built (a graphics-quality setting).
    pub fn set_water_grid(&mut self, grid: &WaterGrid) {
        self.water = grid.clone();
        match &mut self.active {
            Active::Retro(p) => p.set_water_grid(grid),
            Active::Forward(p) => p.set_water_grid(grid),
        }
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
        let texture = match &self.active {
            Active::Retro(p) => p.depth_texture(),
            Active::Forward(p) => p.depth_texture(),
        }?;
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
}

impl Renderer for WgpuRenderer {
    fn name(&self) -> &'static str {
        "wgpu"
    }

    fn paths(&self) -> &[&'static str] {
        PATHS
    }

    fn active_path(&self) -> &'static str {
        match self.active {
            Active::Retro(_) => "retro",
            Active::Forward(_) => "forward",
        }
    }

    fn set_path(&mut self, path: &str) -> Result<(), RenderError> {
        if path == self.active_path() {
            return Ok(());
        }
        // Build the new path from CPU-side data, then drop the old one (its
        // GPU memory is freed). Mesh uploads are shared and kept.
        self.active = match path {
            "retro" => Active::Retro(Box::new(RetroPath::new(
                &self.gpu,
                &self.look,
                &self.water,
                self.internal_size,
            ))),
            "forward" => Active::Forward(Box::new(ForwardPath::new(
                &self.gpu,
                &self.look,
                &self.water,
                self.output_size,
            ))),
            _ => return Err(RenderError::UnknownPath(path.to_owned())),
        };
        tracing::info!(path, "render path switched");
        Ok(())
    }

    fn set_look(&mut self, look: &Look) -> Result<(), RenderError> {
        self.look = look.clone();
        match &mut self.active {
            Active::Retro(p) => p.set_look(&self.gpu, look),
            Active::Forward(p) => p.set_look(look),
        }
        Ok(())
    }

    fn set_internal_resolution(&mut self, width: u32, height: u32) {
        self.internal_size = clamp_internal_resolution((width, height));
        if let Active::Retro(p) = &mut self.active {
            p.set_size(&self.gpu, self.internal_size);
        }
    }

    fn set_output_size(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return; // minimized
        }
        self.output_size = (width, height);
        if let Active::Forward(p) = &mut self.active {
            p.set_size(&self.gpu, self.output_size);
        }
    }

    fn render(
        &mut self,
        snapshot: &RenderSnapshot,
        meshes: &Assets<Mesh>,
    ) -> Result<(), RenderError> {
        engine_core::profile_scope!("render");
        match &mut self.active {
            Active::Retro(p) => p.render(&self.gpu, snapshot, meshes, &mut self.meshes),
            Active::Forward(p) => p.render(&self.gpu, snapshot, meshes, &mut self.meshes),
        }
        Ok(())
    }
}
