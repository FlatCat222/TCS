//! Everything that exists only once a window does: how frames reach the
//! window (the [`Display`]), the active renderer, and switching between
//! render modes live (D-054, D-072).
//!
//! A **render mode** is a renderer plus one of its paths. With a GPU every
//! mode is available and F2 cycles them; the software renderer's frame then
//! goes through the GPU blit. Without one (no working backend, or the
//! config or safe mode asks for software), frames are shown through the CPU
//! and the software renderer is the only mode.

use engine_assets::{Assets, Mesh};
use engine_core::memory::{self, Category};
use engine_platform::{Platform, WindowTarget};
use engine_presentation::{Frame, Gpu, Overlay, Presenter, SoftPresenter};
use engine_render_api::{Look, RenderError, RenderSnapshot, Renderer, WaterGrid};
use engine_render_soft::SoftRenderer;
use engine_render_wgpu::WgpuRenderer;
use serde::{Deserialize, Serialize};

/// Which renderer the app starts with (`render.renderer` in `app.ron`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RendererChoice {
    /// The GPU when one works, otherwise the software renderer (D-042).
    #[default]
    Auto,
    /// The software renderer only; no GPU is touched (also what safe mode
    /// uses).
    Soft,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RendererKind {
    Wgpu,
    Soft,
}

/// A renderer and one of its paths, named for F2 and the inspector.
struct RenderMode {
    label: &'static str,
    renderer: RendererKind,
    path: &'static str,
}

const MODES: &[RenderMode] = &[
    RenderMode {
        label: "retro",
        renderer: RendererKind::Wgpu,
        path: "retro",
    },
    RenderMode {
        label: "forward",
        renderer: RendererKind::Wgpu,
        path: "forward",
    },
    RenderMode {
        label: "soft",
        renderer: RendererKind::Soft,
        path: "retro",
    },
];

/// Mode labels for the inspector, with and without a GPU.
const GPU_LABELS: &[&str] = &["retro", "forward", "soft"];
const SOFT_LABELS: &[&str] = &["soft"];

/// How finished frames reach the window.
enum Display {
    Gpu {
        gpu: Gpu,
        /// `gpu.describe()`, kept for the inspector.
        description: String,
        presenter: Presenter,
    },
    Soft(SoftPresenter<WindowTarget>),
}

/// Boxed: renderers are large, and only one exists at a time.
enum ActiveRenderer {
    Wgpu(Box<WgpuRenderer>),
    Soft(Box<SoftRenderer>),
}

impl ActiveRenderer {
    fn as_dyn(&mut self) -> &mut dyn Renderer {
        match self {
            Self::Wgpu(r) => r.as_mut(),
            Self::Soft(r) => r.as_mut(),
        }
    }

    fn kind(&self) -> RendererKind {
        match self {
            Self::Wgpu(_) => RendererKind::Wgpu,
            Self::Soft(_) => RendererKind::Soft,
        }
    }

    fn active_path(&self) -> &'static str {
        match self {
            Self::Wgpu(r) => r.active_path(),
            Self::Soft(r) => r.active_path(),
        }
    }
}

/// What a renderer is built from (CPU-side data only, so a switch loses
/// nothing).
pub(crate) struct RenderSetup<'a> {
    pub look: &'a Look,
    pub internal_resolution: (u32, u32),
    pub water: &'a WaterGrid,
    pub output_size: (u32, u32),
}

pub(crate) struct Graphics {
    display: Display,
    renderer: ActiveRenderer,
}

impl Graphics {
    /// Opens the best display that works and a renderer for `path` on it.
    /// `None` only if not even the CPU display works: the sim then runs
    /// unrendered.
    pub fn new(
        platform: &Platform,
        choice: RendererChoice,
        gpu_settings: &engine_presentation::GpuSettings,
        data_dir: &std::path::Path,
        path: &str,
        setup: &RenderSetup<'_>,
    ) -> Option<Self> {
        let _memory = memory::scope(Category::Render);
        if choice == RendererChoice::Auto {
            match Gpu::with_surface(platform.window_target(), gpu_settings, Some(data_dir)) {
                Ok((gpu, surface)) => {
                    let description = gpu.describe();
                    tracing::info!(gpu = %description, "graphics ready");
                    let presenter =
                        Presenter::new(&gpu, surface, platform.window_size(), gpu_settings);
                    presenter.set_palette(&gpu, setup.look.palette());
                    let mut graphics = Self {
                        renderer: ActiveRenderer::Wgpu(Box::new(new_wgpu(&gpu, setup))),
                        display: Display::Gpu {
                            gpu,
                            description,
                            presenter,
                        },
                    };
                    if path != "retro" {
                        graphics.set_mode(path, setup);
                    }
                    return Some(graphics);
                }
                // Never crash for lack of a GPU (handoff section 15).
                Err(e) => tracing::error!("{e}; falling back to the software renderer"),
            }
        }
        match SoftPresenter::new(platform.window_target(), platform.window_size()) {
            Ok(mut presenter) => {
                presenter.set_palette(setup.look.palette());
                if !SOFT_LABELS.contains(&path) && path != "retro" {
                    tracing::warn!(mode = path, "needs a GPU; using the software renderer");
                }
                Some(Self {
                    display: Display::Soft(presenter),
                    renderer: ActiveRenderer::Soft(Box::new(new_soft(setup))),
                })
            }
            Err(e) => {
                tracing::error!("{e}; running without graphics");
                None
            }
        }
    }

    /// The GPU, when frames go through one (the inspector needs it).
    #[cfg_attr(not(feature = "inspector"), allow(dead_code))]
    pub fn gpu_description(&self) -> Option<&str> {
        match &self.display {
            Display::Gpu { description, .. } => Some(description),
            Display::Soft(_) => None,
        }
    }

    /// The render modes available on this display, by label.
    pub fn modes(&self) -> &'static [&'static str] {
        match self.display {
            Display::Gpu { .. } => GPU_LABELS,
            Display::Soft(_) => SOFT_LABELS,
        }
    }

    /// The active mode's label.
    pub fn active_mode(&self) -> &'static str {
        let (kind, path) = (self.renderer.kind(), self.renderer.active_path());
        MODES
            .iter()
            .find(|m| m.renderer == kind && m.path == path)
            .map_or("?", |m| m.label)
    }

    /// The mode after the active one (F2).
    pub fn next_mode(&self) -> &'static str {
        let modes = self.modes();
        let current = modes
            .iter()
            .position(|m| *m == self.active_mode())
            .unwrap_or(0);
        modes[(current + 1) % modes.len()]
    }

    /// Switches to the mode `label` live, building the renderer from
    /// CPU-side data if it changes.
    pub fn set_mode(&mut self, label: &str, setup: &RenderSetup<'_>) {
        let Some(mode) = MODES.iter().find(|m| m.label == label) else {
            tracing::error!("unknown render mode {label:?}");
            return;
        };
        if !self.modes().contains(&mode.label) {
            tracing::warn!(mode = label, "not available without a GPU");
            return;
        }
        let _memory = memory::scope(Category::Render);
        if mode.renderer != self.renderer.kind() {
            // Build the new renderer, then drop the old one (its memory is
            // freed). Only GPU displays get here with a wgpu mode.
            self.renderer = match (&self.display, mode.renderer) {
                (Display::Gpu { gpu, .. }, RendererKind::Wgpu) => {
                    ActiveRenderer::Wgpu(Box::new(new_wgpu(gpu, setup)))
                }
                _ => ActiveRenderer::Soft(Box::new(new_soft(setup))),
            };
        }
        if let Err(e) = self.renderer.as_dyn().set_path(mode.path) {
            tracing::error!("render path switch failed: {e}");
        }
        tracing::info!(mode = mode.label, "render mode switched");
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        match &mut self.display {
            Display::Gpu { gpu, presenter, .. } => presenter.resize(gpu, width, height),
            Display::Soft(presenter) => presenter.resize(width, height),
        }
        self.renderer.as_dyn().set_output_size(width, height);
    }

    pub fn render(
        &mut self,
        snapshot: &RenderSnapshot,
        meshes: &Assets<Mesh>,
    ) -> Result<(), RenderError> {
        self.renderer.as_dyn().render(snapshot, meshes)
    }

    /// Shows the rendered frame, with `overlay` on top where a GPU draws it.
    pub fn present(&mut self, overlay: Option<&mut dyn Overlay>) {
        let result = match (&mut self.display, &self.renderer) {
            (Display::Gpu { gpu, presenter, .. }, ActiveRenderer::Wgpu(r)) => presenter
                .present(gpu, r.frame(), overlay)
                .map_err(|e| e.to_string()),
            (Display::Gpu { gpu, presenter, .. }, ActiveRenderer::Soft(r)) => {
                let (pixels, size) = r.frame();
                presenter
                    .present(gpu, Frame::Pixels { pixels, size }, overlay)
                    .map_err(|e| e.to_string())
            }
            (Display::Soft(presenter), ActiveRenderer::Soft(r)) => {
                let (pixels, size) = r.frame();
                presenter.present(pixels, size).map_err(|e| e.to_string())
            }
            (Display::Soft(_), ActiveRenderer::Wgpu(_)) => {
                unreachable!("a wgpu renderer needs a GPU display")
            }
        };
        if let Err(e) = result {
            tracing::error!("present failed: {e}");
        }
    }
}

fn new_wgpu(gpu: &Gpu, setup: &RenderSetup<'_>) -> WgpuRenderer {
    let mut renderer = WgpuRenderer::new(gpu, setup.look, setup.internal_resolution);
    renderer.set_water_grid(setup.water);
    renderer.set_output_size(setup.output_size.0, setup.output_size.1);
    renderer
}

fn new_soft(setup: &RenderSetup<'_>) -> SoftRenderer {
    let mut renderer = SoftRenderer::new(setup.look, setup.internal_resolution);
    renderer.set_water_grid(setup.water);
    renderer
}
