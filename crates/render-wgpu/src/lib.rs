//! wgpu implementation of the `Renderer` trait, and its render paths.
//!
//! Every path renders a **palette-indexed** frame (`R8Uint`, one palette
//! index per pixel) at the internal resolution; `engine-presentation` turns
//! it into window pixels. This keeps every renderer's output directly
//! comparable to the CPU reference in `engine-render-api::look`.
//!
//! Current state: the "retro" path clears to the snapshot's clear color.
//! Meshes, fog, dither, water, and sky arrive in the next PRs.

use engine_assets::{Assets, Mesh};
use engine_presentation::{Gpu, INDEX_FORMAT};
use engine_render_api::{Look, RenderError, RenderSnapshot, Renderer, clamp_internal_resolution};

const PATHS: &[&str] = &["retro"];

pub struct WgpuRenderer {
    gpu: Gpu,
    size: (u32, u32),
    frame: wgpu::Texture,
    frame_view: wgpu::TextureView,
    path: &'static str,
}

impl WgpuRenderer {
    /// `internal_resolution` is clamped to the 640x360 cap.
    pub fn new(gpu: &Gpu, internal_resolution: (u32, u32)) -> Self {
        let size = clamp_internal_resolution(internal_resolution);
        let (frame, frame_view) = create_frame(gpu, size);
        Self {
            gpu: gpu.clone(),
            size,
            frame,
            frame_view,
            path: PATHS[0],
        }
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

    fn set_look(&mut self, _look: &Look) -> Result<(), RenderError> {
        // Ramps and dither tables are uploaded here once meshes are drawn.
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
        _meshes: &Assets<Mesh>,
    ) -> Result<(), RenderError> {
        engine_core::profile_scope!("render_retro");
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        {
            // Clearing an integer target: the color's red channel is the index.
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("retro"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.frame_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(snapshot.clear_color),
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }
        self.gpu.queue.submit([encoder.finish()]);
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
