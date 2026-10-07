//! The window surface: configuration, resizing, and showing frames.

use crate::upload::FrameUpload;
use crate::{Blitter, Gpu, GpuSettings};

/// A finished frame from a renderer.
pub enum Frame<'a> {
    /// Palette-indexed (`R8Uint`) at the internal resolution: palette lookup,
    /// integer upscale, and letterbox happen here (the retro path).
    Indexed {
        view: &'a wgpu::TextureView,
        size: (u32, u32),
    },
    /// Full color (`Rgba8Unorm`, display values) at the window size, shown 1:1.
    Color { view: &'a wgpu::TextureView },
    /// Palette indices in CPU memory (row-major) at the internal resolution:
    /// the software renderer's frame. Uploaded, then shown like `Indexed`.
    Pixels { pixels: &'a [u8], size: (u32, u32) },
}

/// The window surface an [`Overlay`] draws onto.
pub struct OverlayTarget<'a> {
    /// Already holds the finished frame; load it, don't clear it.
    pub view: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    /// Window size in physical pixels.
    pub size: (u32, u32),
}

/// Something drawn over the finished frame at full window resolution: the
/// developer inspector (exempt from the retro look rules, handoff section 7).
/// Presentation stays independent of any UI library.
pub trait Overlay {
    /// Records drawing into `encoder`. Returns any command buffers that must
    /// be submitted *before* `encoder` (for example buffer uploads).
    fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &OverlayTarget<'_>,
    ) -> Vec<wgpu::CommandBuffer>;
}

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
    /// Holds `Frame::Pixels` frames on the GPU.
    upload: FrameUpload,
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
            upload: FrameUpload::default(),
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

    /// Shows `frame` in the window, with `overlay` (if any) drawn on top at
    /// window resolution. Transient
    /// surface problems (timeout, occluded, lost, outdated) skip the frame and
    /// recover; only a validation failure is an error.
    pub fn present(
        &mut self,
        gpu: &Gpu,
        frame: Frame<'_>,
        overlay: Option<&mut dyn Overlay>,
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
        let target_size = (self.config.width, self.config.height);
        match frame {
            Frame::Indexed { view: frame, size } => {
                self.blitter
                    .blit(gpu, &mut encoder, frame, size, &view, target_size);
            }
            Frame::Pixels { pixels, size } => {
                let frame = self.upload.upload(gpu, pixels, size);
                self.blitter
                    .blit(gpu, &mut encoder, frame, size, &view, target_size);
            }
            Frame::Color { view: frame } => {
                self.blitter.blit_color(gpu, &mut encoder, frame, &view)
            }
        }
        let mut extra = Vec::new();
        if let Some(overlay) = overlay {
            let target = OverlayTarget {
                view: &view,
                format: self.config.format,
                size: (self.config.width, self.config.height),
            };
            extra = overlay.draw(gpu, &mut encoder, &target);
        }
        gpu.queue
            .submit(extra.into_iter().chain([encoder.finish()]));
        gpu.queue.present(texture);
        if suboptimal {
            self.surface.configure(&gpu.device, &self.config);
        }
        Ok(())
    }
}
