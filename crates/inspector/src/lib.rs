//! The in-game explorer: scene tree, component inspector, performance panel,
//! and live render-path control. Developer tooling: compiled only into
//! dev-tools builds (D-056), drawn at native resolution over the frame (it is
//! exempt from the retro look rules, handoff section 7).
//!
//! The app owns one [`Inspector`] and each frame:
//! 1. forwards raw window events ([`Inspector::on_window_event`]); events the
//!    inspector uses don't reach the game,
//! 2. calls [`Inspector::run`] with what to show, and applies the returned
//!    [`Requests`],
//! 3. passes [`Inspector::overlay`] to presentation, which draws it on top.
//!
//! Edits write straight into the game's `World` (a developer-only exception
//! to the sim being the only writer, D-056). Hierarchy and derived
//! components (`Parent`, `Children`, `GlobalTransform`,
//! `PreviousGlobalTransform`) are shown read-only.

mod edit;
mod panels;

use std::sync::Arc;

use egui::epaint::{ClippedPrimitive, textures::TexturesDelta};
use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use engine_core::memory::{self, Category, MemorySnapshot};
use engine_ecs::{Entity, World};
use engine_platform::memory::ProcessMemory;
use engine_platform::winit::event::WindowEvent;
use engine_platform::winit::window::Window;
use engine_presentation::{Gpu, Overlay, OverlayTarget};

/// ProggyClean (MIT, Tristan Grimmer): `fonts/ProggyClean-LICENSE.txt`. egui's
/// own fonts are not under a license on our list (D-058).
const FONT: &[u8] = include_bytes!("../fonts/ProggyClean.ttf");
/// ProggyClean is a pixel font drawn for exactly this size.
const FONT_SIZE: f32 = 13.0;

/// Frame times kept for the performance graph (4 s at 60 fps).
const HISTORY: usize = 240;

/// Numbers for the performance panel, filled in by the app.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PerfInfo {
    pub fps: f64,
    pub frame_ms_avg: f64,
    pub frame_ms_max: f64,
    pub ticks_per_s: f64,
    pub tick_ms_avg: f64,
    pub tick_ms_max: f64,
    /// Current sim rate (60, or 30 during the fallback).
    pub tick_rate_hz: f64,
    pub dropped_ms_total: f64,
}

/// What the inspector shows (and may change) this frame.
pub struct InspectorInput<'a> {
    pub perf: PerfInfo,
    /// GPU and backend description.
    pub gpu: &'a str,
    pub render_paths: &'a [&'static str],
    pub active_path: &'static str,
    pub internal_resolution: (u32, u32),
    /// Game-owned memory by category; `None` without the counting allocator.
    pub memory: Option<MemorySnapshot>,
    /// What the OS reports for the whole process (sampled once a second).
    pub process_memory: Option<ProcessMemory>,
    /// The game's worlds, named (for example "sim" and "scene").
    pub worlds: Vec<(&'static str, &'a mut World)>,
    /// The game's own readouts, as (label, value) lines.
    pub game_lines: &'a [(&'static str, String)],
}

/// What the user asked for this frame. The app applies these.
#[derive(Debug, Default, PartialEq)]
pub struct Requests {
    pub render_path: Option<&'static str>,
}

/// UI state that lives between frames.
#[derive(Default)]
struct UiState {
    /// Which world the Scene window shows, and the entity selected in it.
    world_tab: usize,
    selected: Option<Entity>,
    frame_ms: Vec<f32>,
    next_frame: usize,
    /// Allocations per second by category, from the last full second.
    alloc_rates: [f64; Category::COUNT],
    /// When the current one-second window started, and the counters then.
    rate_window: Option<(std::time::Instant, MemorySnapshot)>,
}

/// One frame's tessellated UI, waiting to be drawn.
struct Output {
    primitives: Vec<ClippedPrimitive>,
    textures: TexturesDelta,
    pixels_per_point: f32,
}

pub struct Inspector {
    ctx: egui::Context,
    winit: egui_winit::State,
    /// Created on first draw, when the surface format is known.
    renderer: Option<Renderer>,
    open: bool,
    ui: UiState,
    output: Option<Output>,
}

impl Inspector {
    pub fn new(window: &Window) -> Self {
        let _memory = memory::scope(Category::Tools);
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::empty();
        fonts.font_data.insert(
            "proggy".to_owned(),
            Arc::new(egui::FontData::from_static(FONT)),
        );
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.insert(family, vec!["proggy".to_owned()]);
        }
        ctx.set_fonts(fonts);
        ctx.all_styles_mut(|style| {
            for font in style.text_styles.values_mut() {
                font.size = FONT_SIZE;
            }
        });
        let winit = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        Self {
            ctx,
            winit,
            renderer: None,
            open: false,
            ui: UiState {
                frame_ms: vec![0.0; HISTORY],
                ..UiState::default()
            },
            output: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        tracing::info!(open = self.open, "inspector");
    }

    /// Feeds a raw window event. Returns `true` if the inspector used it (the
    /// pointer is over a panel, or a field has keyboard focus), so the game
    /// should not. Closed, it uses nothing.
    pub fn on_window_event(&mut self, window: &Window, event: &WindowEvent) -> bool {
        if !self.open {
            return false;
        }
        let _memory = memory::scope(Category::Tools);
        self.winit.on_window_event(window, event).consumed
    }

    /// Records one frame's length for the graph. Cheap; call every frame.
    pub fn record_frame_time(&mut self, ms: f32) {
        let ui = &mut self.ui;
        ui.frame_ms[ui.next_frame] = ms;
        ui.next_frame = (ui.next_frame + 1) % HISTORY;
    }

    /// Builds this frame's UI. Does nothing while closed.
    pub fn run(&mut self, window: &Window, mut input: InspectorInput<'_>) -> Requests {
        let mut requests = Requests::default();
        if !self.open {
            return requests;
        }
        let _memory = memory::scope(Category::Tools);
        let raw = self.winit.take_egui_input(window);
        let ui_state = &mut self.ui;
        let full = self.ctx.run_ui(raw, |ui| {
            panels::show(ui.ctx(), ui_state, &mut input, &mut requests);
        });
        self.winit
            .handle_platform_output(window, full.platform_output);
        let primitives = self.ctx.tessellate(full.shapes, full.pixels_per_point);
        // Texture changes accumulate if a frame was never drawn (for
        // example the surface was occluded), so none are lost.
        let textures = match self.output.take() {
            Some(mut pending) => {
                pending.textures.append(full.textures_delta);
                pending.textures
            }
            None => full.textures_delta,
        };
        self.output = Some(Output {
            primitives,
            textures,
            pixels_per_point: full.pixels_per_point,
        });
        requests
    }

    /// The overlay to draw this frame, if the inspector is open.
    pub fn overlay(&mut self) -> Option<&mut dyn Overlay> {
        if self.open && self.output.is_some() {
            Some(self)
        } else {
            None
        }
    }
}

impl Overlay for Inspector {
    fn draw(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &OverlayTarget<'_>,
    ) -> Vec<wgpu::CommandBuffer> {
        let _memory = memory::scope(Category::Tools);
        let Some(mut output) = self.output.take() else {
            return Vec::new();
        };
        let renderer = self.renderer.get_or_insert_with(|| {
            Renderer::new(&gpu.device, target.format, RendererOptions::default())
        });
        let screen = ScreenDescriptor {
            size_in_pixels: [target.size.0, target.size.1],
            pixels_per_point: output.pixels_per_point,
        };
        for (id, deltas) in &output.textures.set {
            for delta in deltas {
                renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
            }
        }
        let uploads = renderer.update_buffers(
            &gpu.device,
            &gpu.queue,
            encoder,
            &output.primitives,
            &screen,
        );
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("inspector"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target.view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                })
                .forget_lifetime();
            renderer.render(&mut pass, &output.primitives, &screen);
        }
        for id in &output.textures.free {
            renderer.free_texture(id);
        }
        // Applied; epaint checks that no delta is silently dropped.
        output.textures.clear();
        uploads
    }
}

impl Drop for Inspector {
    fn drop(&mut self) {
        // Texture changes still waiting to be drawn are moot at shutdown.
        if let Some(output) = &mut self.output {
            output.textures.clear();
        }
    }
}
