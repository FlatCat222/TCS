//! The window surface: configuration, resizing, and showing frames.

use crate::{Blitter, Gpu, GpuSettings};

#[derive(Debug, thiserror::Error)]
pub enum PresentError {
    #[error("the window surface failed validation")]
    Validation,
}

/// Owns the window surface and shows palette-indexed frames on it.
pub struct Presenter {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    blitter: Blitter,
}

impl Presenter {
    pub fn new(
        gpu: &Gpu,
        surface: wgpu::Surface<'static>,
        size: (u32, u32),
        settings: &GpuSettings,
    ) -> Self {
        let caps = surface.get_capabilities(&gpu.adapter);
        // Prefer a non-sRGB format so palette bytes reach the screen
        // unchanged; the blitter compensates if only sRGB is available.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let present_mode = if settings.vsync {
            wgpu::PresentMode::Fifo
        } else if caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
            wgpu::PresentMode::Immediate
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.0.max(1),
            height: size.1.max(1),
            present_mode,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&gpu.device, &config);
        tracing::info!(?format, ?present_mode, "window surface configured");
        Self {
            surface,
            blitter: Blitter::new(gpu, format),
            config,
        }
    }

    pub fn set_palette(&self, gpu: &Gpu, palette: &[[u8; 3]]) {
        self.blitter.set_palette(gpu, palette);
    }

    /// Call when the window's client area changes size. Zero sizes (a
    /// minimized window) are ignored.
    pub fn resize(&mut self, gpu: &Gpu, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&gpu.device, &self.config);
    }

    /// Shows `frame` (palette-indexed, `frame_size`) in the window. Transient
    /// surface problems (timeout, occluded, lost, outdated) skip the frame and
    /// recover; only a validation failure is an error.
    pub fn present(
        &mut self,
        gpu: &Gpu,
        frame: &wgpu::TextureView,
        frame_size: (u32, u32),
    ) -> Result<(), PresentError> {
        engine_core::profile_scope!("present");
        let (texture, suboptimal) = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => (t, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => (t, true),
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&gpu.device, &self.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Validation => return Err(PresentError::Validation),
        };
        let view = texture.texture.create_view(&Default::default());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        self.blitter.blit(
            gpu,
            &mut encoder,
            frame,
            frame_size,
            &view,
            (self.config.width, self.config.height),
        );
        gpu.queue.submit([encoder.finish()]);
        gpu.queue.present(texture);
        if suboptimal {
            self.surface.configure(&gpu.device, &self.config);
        }
        Ok(())
    }
}
