//! Application layer: startup (config, logging, crash log, look, GPU), the
//! main loop with a fixed-timestep simulation and render interpolation, the
//! live tick-rate fallback, and timing stats.
//!
//! A game implements [`Game`] and calls [`run`] from `main`. Each frame the
//! app asks the game to fill a [`RenderSnapshot`] (plain data), renders it,
//! and presents it. The renderer never sees game state (CLAUDE.md rule 5).
//!
//! With the `inspector` feature, **F1** opens the in-game inspector over the
//! frame (D-056).

mod graphics;
mod stats;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine_assets::{Assets, Mesh};
use engine_audio::{AudioOutput, AudioSnapshot, SilentOutput, Sound};
use engine_core::config::{self, ConfigError};
use engine_core::log::{self, LogConfig, LogError};
use engine_core::memory::{self, Category};
use engine_core::time::{FixedTimestep, TickRateGovernor, TimestepConfig};
use engine_core::{crash, profile_scope, profiling};
use engine_ecs::World;
#[cfg(feature = "inspector")]
use engine_inspector::{Inspector, InspectorInput, PerfInfo};
use engine_platform::memory::ProcessMemory;
use engine_platform::{
    InputEvent, InputState, KeyCode, MouseButton, Platform, PlatformApp, PlatformError,
    WindowConfig,
};
use engine_presentation::GpuSettings;
use engine_render_api::{Look, LookConfig, LookError, RenderSnapshot, WaterGrid};
use graphics::{Graphics, RenderSetup};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub use graphics::RendererChoice;
pub use stats::{TimingReport, TimingStats};

/// The file in the config folder that holds [`AppConfig`].
pub const APP_CONFIG_FILE: &str = "app.ron";

/// Developer key that cycles render paths live (the inspector also has a
/// control for it).
const RENDER_PATH_KEY: KeyCode = KeyCode::F2;

/// Releases a captured mouse (a click in the window captures it again).
const RELEASE_CURSOR_KEY: KeyCode = KeyCode::Escape;

/// Whether the mouse is captured for mouse look, and what decides it.
#[derive(Debug)]
struct CursorCapture {
    /// Captured right now.
    captured: bool,
    focused: bool,
    /// Released with Escape until the next click.
    released: bool,
}

impl Default for CursorCapture {
    fn default() -> Self {
        Self {
            captured: false,
            focused: true,
            released: false,
        }
    }
}

/// Opens and closes the inspector (`inspector` feature).
#[cfg(feature = "inspector")]
const INSPECTOR_KEY: KeyCode = KeyCode::F1;

/// How often frame and tick timing is summarized in the log.
const TIMING_REPORT_INTERVAL: Duration = Duration::from_secs(1);

/// Mesh store for games that have no meshes.
static NO_MESHES: Assets<Mesh> = Assets::new();

/// Sound store for games that have no sounds.
static NO_SOUNDS: Assets<Sound> = Assets::new();

/// Who is running. Used for the window title, log and crash-log names, and the
/// per-user data folder.
#[derive(Debug, Clone, Copy)]
pub struct AppInfo {
    /// Short name, safe for file paths (e.g. `"TCS"`).
    pub name: &'static str,
    /// Window title.
    pub title: &'static str,
    /// The game's config folder during development, relative to the repo
    /// root (for example `"config"`). Shipped builds use `config` next to
    /// the executable.
    pub config_dir: &'static str,
    /// The game's assets folder (sounds) during development, relative to
    /// the repo root (for example `"assets"`). Shipped builds use `assets`
    /// next to the executable.
    pub assets_dir: &'static str,
    pub version: &'static str,
}

/// Engine-level settings, loaded from `config/app.ron`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppConfig {
    pub log: LogConfig,
    pub window: WindowConfig,
    pub timestep: TimestepConfig,
    pub render: RenderSettings,
    pub safe_mode: SafeModeSettings,
    pub audio: AudioSettings,
}

/// Audio settings (`audio` in `config/app.ron`, D-074).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AudioSettings {
    /// Off: no audio device is opened (the fallback chain's "no audio").
    pub enabled: bool,
    /// Overall volume, 0 to 1.
    pub volume: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            volume: 0.8,
        }
    }
}

/// The launch flag that starts at the bottom of the fallback chain
/// (handoff section 15, D-072).
pub const SAFE_MODE_FLAG: &str = "--safe-mode";

/// What `--safe-mode` changes (`safe_mode` in `config/app.ron`): the
/// software renderer (no GPU touched), the fallback tick rate, and these
/// lowest settings. Everything else comes from the normal config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SafeModeSettings {
    /// The last-resort low-detail resolution (D-042).
    pub internal_resolution: (u32, u32),
    /// A coarse sea.
    pub water: WaterGrid,
}

impl Default for SafeModeSettings {
    fn default() -> Self {
        Self {
            internal_resolution: (160, 90),
            water: WaterGrid {
                inner_half_cells: 16,
                cell_size: 4.0,
                outer_steps: 24,
                growth: 1.2,
                ..WaterGrid::default()
            },
        }
    }
}

impl AppConfig {
    /// Applies safe mode on top of the loaded settings.
    fn apply_safe_mode(&mut self) {
        self.render.renderer = RendererChoice::Soft;
        self.render.internal_resolution = self.safe_mode.internal_resolution;
        self.render.water = self.safe_mode.water.clone();
        self.timestep.mode = engine_core::time::TickRateMode::Fallback;
    }
}

/// Rendering settings (`render` in `config/app.ron`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RenderSettings {
    /// `Auto` (the GPU when one works, else software) or `Soft`.
    pub renderer: RendererChoice,
    pub gpu: GpuSettings,
    /// Low-res internal resolution. Clamped to 640x360.
    pub internal_resolution: (u32, u32),
    /// The look definition file in the config folder.
    pub look_file: String,
    /// How the water grid is built (detail out to the horizon).
    pub water: WaterGrid,
    /// The render mode to start with when a GPU is used: "retro",
    /// "forward", or "soft" (the software renderer, shown through the GPU).
    /// F2 switches live.
    pub path: String,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            renderer: RendererChoice::Auto,
            gpu: GpuSettings::default(),
            internal_resolution: (320, 180),
            look_file: "look.ron".to_owned(),
            water: WaterGrid::default(),
            path: "retro".to_owned(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Log(#[from] LogError),
    #[error("invalid look definition: {0}")]
    Look(#[from] LookError),
    #[error(transparent)]
    Platform(#[from] PlatformError),
    #[error("game failed to start")]
    GameInit(#[source] Box<dyn Error + Send + Sync>),
}

/// Startup information handed to the game's constructor.
#[derive(Debug)]
pub struct AppContext {
    config_dir: Option<PathBuf>,
    assets_dir: Option<PathBuf>,
    data_dir: PathBuf,
    look: Look,
}

impl AppContext {
    /// The `config/` folder in use, if one was found.
    pub fn config_dir(&self) -> Option<&Path> {
        self.config_dir.as_deref()
    }

    /// The assets folder in use (sounds), if one was found.
    pub fn assets_dir(&self) -> Option<&Path> {
        self.assets_dir.as_deref()
    }

    /// The per-user folder for logs, crash logs, and (later) saves.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// The look in use: palette and ramps, for resolving ramp names and
    /// palette colors.
    pub fn look(&self) -> &Look {
        &self.look
    }

    /// Loads `file` from the config folder, or returns `T::default()` if the
    /// file (or the whole folder) is missing. An invalid file is an error.
    pub fn load_config<T: DeserializeOwned + Default>(&self, file: &str) -> Result<T, ConfigError> {
        match &self.config_dir {
            Some(dir) => config::load_ron_or_default(&dir.join(file)),
            None => Ok(T::default()),
        }
    }
}

/// A game plugged into the main loop.
pub trait Game {
    /// Advances the simulation by one fixed step of `dt` seconds.
    fn tick(&mut self, dt: f64, input: &InputState);

    /// Fills `snapshot` for this frame. `snapshot` has been cleared (its
    /// lists are empty, capacity kept). `alpha` in `[0, 1)` is how far real
    /// time has moved past the latest sim tick, for interpolating between the
    /// last two sim states.
    fn extract(&mut self, _alpha: f32, _snapshot: &mut RenderSnapshot) {}

    /// The meshes the snapshot's draw items refer to.
    /// Starts this frame's sounds: called once per frame after `extract`.
    /// `snapshot` has been cleared.
    fn audio(&mut self, _snapshot: &mut AudioSnapshot) {}

    /// The sounds the audio snapshot's events refer to.
    fn sounds(&self) -> &Assets<Sound> {
        &NO_SOUNDS
    }

    fn meshes(&self) -> &Assets<Mesh> {
        &NO_MESHES
    }

    /// Sees every input event as it arrives (before the next tick).
    fn input_event(&mut self, _event: &InputEvent) {}

    /// The game's ECS worlds, named, for the inspector to show and edit
    /// (for example the sim's state and a presentation scene). Called only
    /// while the inspector is open.
    fn worlds(&mut self) -> Vec<(&'static str, &mut World)> {
        Vec::new()
    }

    /// Readouts for the inspector's Game window, as (label, value) lines:
    /// whatever helps tune the game (sea state, speeds, timers). Called only
    /// while the inspector is open.
    fn debug_lines(&mut self, _lines: &mut Vec<(&'static str, String)>) {}

    /// Whether the game wants the mouse captured for mouse look. The app
    /// captures it while the window has focus, the inspector is closed, and
    /// the player hasn't released it with Escape (a click captures again).
    fn wants_cursor_capture(&self) -> bool {
        false
    }

    /// Tells the game whether the mouse is captured now, so it applies
    /// mouse look only then.
    fn cursor_captured(&mut self, _captured: bool) {}
}

/// Sets up logging and crash logs, loads config and the look, builds the game
/// with `make_game`, and runs the main loop until the window closes.
pub fn run<G, F, E>(info: AppInfo, make_game: F) -> Result<(), AppError>
where
    G: Game,
    F: FnOnce(&AppContext) -> Result<G, E>,
    E: Into<Box<dyn Error + Send + Sync>>,
{
    let config_dir = engine_platform::paths::find_config_dir(info.config_dir);
    let assets_dir = engine_platform::paths::find_data_dir(info.assets_dir, "assets");
    let data_dir = engine_platform::paths::user_data_dir(info.name);

    // Config comes before logging (it configures logging), so a missing file
    // is noted here and reported once the logger exists.
    let (mut app_config, app_config_missing) = match &config_dir {
        Some(dir) => match config::load_ron::<AppConfig>(&dir.join(APP_CONFIG_FILE)) {
            Ok(c) => (c, false),
            Err(ConfigError::Io { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound =>
            {
                (AppConfig::default(), true)
            }
            Err(e) => return Err(e.into()),
        },
        None => (AppConfig::default(), true),
    };

    let log_dir = data_dir.join("logs");
    log::init(&app_config.log, info.name, Some(&log_dir))?;
    crash::install_panic_hook(data_dir.join("crashes"), info.name, info.version);

    tracing::info!(
        name = info.name,
        version = info.version,
        tracy = profiling::TRACY_ENABLED,
        "starting"
    );
    match &config_dir {
        Some(dir) => tracing::info!(path = %dir.display(), "config folder"),
        None => tracing::warn!("no config folder found, using built-in defaults"),
    }
    if app_config_missing && config_dir.is_some() {
        tracing::warn!("{APP_CONFIG_FILE} not found, using defaults");
    }
    tracing::info!(path = %data_dir.display(), "data folder (logs, crash logs)");
    if std::env::args().any(|a| a == SAFE_MODE_FLAG) {
        app_config.apply_safe_mode();
        tracing::warn!(
            resolution = ?app_config.render.internal_resolution,
            "safe mode: software renderer, fallback tick rate, lowest settings"
        );
    }

    let look = load_look(config_dir.as_deref(), &app_config.render.look_file)?;
    let ctx = AppContext {
        config_dir,
        assets_dir,
        data_dir,
        look,
    };
    let game = make_game(&ctx).map_err(|e| AppError::GameInit(e.into()))?;
    let audio = open_audio(&app_config.audio);
    let main_loop = MainLoop {
        game,
        timestep: FixedTimestep::new(&app_config.timestep),
        governor: TickRateGovernor::new(&app_config.timestep),
        last_frame: Instant::now(),
        stats: TimingStats::new(TIMING_REPORT_INTERVAL),
        render_settings: app_config.render.clone(),
        look: ctx.look,
        data_dir: ctx.data_dir,
        graphics: None,
        window_size: (0, 0),
        snapshot: RenderSnapshot::default(),
        last_report: None,
        process_memory: None,
        #[cfg(feature = "inspector")]
        inspector: None,
        restart_frame_clock: false,
        capture: CursorCapture::default(),
        audio,
        audio_snapshot: AudioSnapshot::default(),
    };
    engine_platform::run(info.title, &app_config.window, main_loop)?;
    tracing::info!("shut down cleanly");
    Ok(())
}

/// Opens the audio output. Never fails: without a working audio device the
/// game runs silent (handoff section 15).
fn open_audio(settings: &AudioSettings) -> Box<dyn AudioOutput> {
    let mut output: Box<dyn AudioOutput> = if !settings.enabled {
        tracing::info!("audio is off");
        Box::new(SilentOutput::default())
    } else {
        let _memory = memory::scope(Category::Audio);
        match engine_audio_kira::KiraOutput::new() {
            Ok(kira) => Box::new(kira),
            Err(e) => {
                tracing::warn!("no audio: {e}");
                Box::new(SilentOutput::default())
            }
        }
    };
    output.set_volume(settings.volume.clamp(0.0, 1.0));
    output
}

/// Loads the look. A missing file falls back to a built-in grey look (the
/// game still runs); an invalid file is an error.
fn load_look(config_dir: Option<&Path>, file: &str) -> Result<Look, AppError> {
    let loaded = match config_dir {
        Some(dir) => match config::load_ron::<LookConfig>(&dir.join(file)) {
            Ok(c) => Some(c),
            Err(ConfigError::Io { source, .. })
                if source.kind() == std::io::ErrorKind::NotFound =>
            {
                None
            }
            Err(e) => return Err(e.into()),
        },
        None => None,
    };
    let config = loaded.unwrap_or_else(|| {
        tracing::warn!(file, "look file not found, using the built-in grey look");
        LookConfig::fallback()
    });
    Ok(Look::new(&config)?)
}

struct MainLoop<G> {
    game: G,
    timestep: FixedTimestep,
    governor: TickRateGovernor,
    last_frame: Instant,
    stats: TimingStats,
    render_settings: RenderSettings,
    look: Look,
    data_dir: PathBuf,
    /// `None` until the window exists, or if nothing could show frames.
    graphics: Option<Graphics>,
    /// The window size, for building renderers on a mode switch.
    window_size: (u32, u32),
    snapshot: RenderSnapshot,
    /// The latest once-per-second timing summary.
    #[cfg_attr(not(feature = "inspector"), allow(dead_code))]
    last_report: Option<TimingReport>,
    /// What the OS reported at the last timing report.
    process_memory: Option<ProcessMemory>,
    /// Created with the window, when frames go through a GPU (it draws with
    /// one).
    #[cfg(feature = "inspector")]
    inspector: Option<Inspector>,
    /// Set when this frame does slow work the app caused itself; the frame
    /// clock restarts after it so the stall isn't game time (D-055).
    restart_frame_clock: bool,
    capture: CursorCapture,
    /// Plays the game's sounds (silent if audio is off or no device works).
    audio: Box<dyn AudioOutput>,
    audio_snapshot: AudioSnapshot,
}

impl<G: Game> MainLoop<G> {
    /// What renderers are built from.
    fn render_setup(&self) -> RenderSetup<'_> {
        RenderSetup {
            look: &self.look,
            internal_resolution: self.render_settings.internal_resolution,
            water: &self.render_settings.water,
            output_size: self.window_size,
        }
    }

    /// Switches to the next render mode, live (developer key, D-054).
    fn next_render_mode(&mut self) {
        if let Some(g) = &self.graphics {
            let next = g.next_mode();
            self.set_render_mode(next);
        }
    }

    /// Captures or releases the mouse when what the game wants, focus, the
    /// inspector, or Escape changes it.
    fn update_cursor_capture(&mut self, platform: &Platform) {
        #[cfg(feature = "inspector")]
        let inspector_open = self.inspector.as_ref().is_some_and(Inspector::is_open);
        #[cfg(not(feature = "inspector"))]
        let inspector_open = false;
        let capture = &mut self.capture;
        let want = self.game.wants_cursor_capture()
            && capture.focused
            && !capture.released
            && !inspector_open;
        if want != capture.captured {
            if !platform.set_cursor_captured(want) {
                tracing::warn!(captured = want, "the platform refused to hold the cursor");
            }
            capture.captured = want;
            self.game.cursor_captured(want);
        }
    }

    fn set_render_mode(&mut self, mode: &str) {
        let setup = RenderSetup {
            look: &self.look,
            internal_resolution: self.render_settings.internal_resolution,
            water: &self.render_settings.water,
            output_size: self.window_size,
        };
        let Some(g) = &mut self.graphics else { return };
        g.set_mode(mode, &setup);
        // Building the new renderer or path takes a moment; don't count it
        // as game time (no catch-up ticks, no tick-rate fallback).
        self.last_frame = Instant::now();
    }

    /// Builds the inspector's UI for this frame and applies what it asks for.
    #[cfg(feature = "inspector")]
    fn run_inspector(&mut self, platform: &Platform, frame_time: Duration) {
        // Everything the inspector builds (world lists, readouts) is tools
        // memory, not the game's.
        let _memory = memory::scope(Category::Tools);
        let (Some(inspector), Some(g)) = (&mut self.inspector, &self.graphics) else {
            return;
        };
        inspector.record_frame_time(ms(frame_time) as f32);
        if !inspector.is_open() {
            return;
        }
        let perf = match &self.last_report {
            Some(r) => PerfInfo {
                fps: r.fps(),
                frame_ms_avg: ms(r.frame_time_avg),
                frame_ms_max: ms(r.frame_time_max),
                ticks_per_s: r.ticks_per_second(),
                tick_ms_avg: ms(r.tick_time_avg),
                tick_ms_max: ms(r.tick_time_max),
                tick_rate_hz: self.timestep.tick_rate_hz(),
                dropped_ms_total: ms(self.timestep.dropped_time()),
            },
            None => PerfInfo::default(),
        };
        let mut game_lines = Vec::new();
        self.game.debug_lines(&mut game_lines);
        let requests = inspector.run(
            platform.raw_window(),
            InspectorInput {
                perf,
                gpu: g.gpu_description().unwrap_or("none (software)"),
                render_paths: g.modes(),
                active_path: g.active_mode(),
                internal_resolution: self.render_settings.internal_resolution,
                memory: memory::snapshot(),
                process_memory: self.process_memory,
                worlds: self.game.worlds(),
                game_lines: &game_lines,
            },
        );
        if let Some(mode) = requests.render_path {
            self.set_render_mode(mode);
        }
    }
}

impl<G: Game> PlatformApp for MainLoop<G> {
    fn started(&mut self, platform: &Platform) {
        self.window_size = platform.window_size();
        let settings = &self.render_settings;
        self.graphics = Graphics::new(
            platform,
            settings.renderer,
            &settings.gpu,
            &self.data_dir,
            &settings.path,
            &self.render_setup(),
        );
        #[cfg(feature = "inspector")]
        if self
            .graphics
            .as_ref()
            .is_some_and(|g| g.gpu_description().is_some())
        {
            self.inspector = Some(Inspector::new(platform.raw_window()));
            tracing::info!("inspector available (F1)");
        } else {
            tracing::info!("no inspector: it needs a GPU");
        }
        self.last_frame = Instant::now();
    }

    #[cfg(feature = "inspector")]
    fn raw_window_event(
        &mut self,
        platform: &Platform,
        event: &engine_platform::winit::event::WindowEvent,
    ) -> bool {
        match &mut self.inspector {
            Some(inspector) => inspector.on_window_event(platform.raw_window(), event),
            None => false,
        }
    }

    fn input_event(&mut self, _platform: &Platform, event: &InputEvent) {
        let key_press = match *event {
            InputEvent::Key {
                code,
                pressed: true,
                repeat: false,
            } => Some(code),
            _ => None,
        };
        if key_press == Some(RENDER_PATH_KEY) {
            self.next_render_mode();
        }
        match *event {
            InputEvent::Key {
                code: RELEASE_CURSOR_KEY,
                pressed: true,
                ..
            } => self.capture.released = true,
            InputEvent::MouseButton {
                button: MouseButton::Left,
                pressed: true,
            } => self.capture.released = false,
            InputEvent::Focus { focused } => self.capture.focused = focused,
            _ => {}
        }
        #[cfg(feature = "inspector")]
        if key_press == Some(INSPECTOR_KEY)
            && let Some(inspector) = &mut self.inspector
        {
            inspector.toggle();
            // The first frames of an opened inspector are slow (GPU setup,
            // font upload); like a render-path switch, that isn't game time.
            self.restart_frame_clock = inspector.is_open();
        }
        match event {
            InputEvent::MouseMotion { .. } => tracing::trace!(target: "input", ?event),
            _ => tracing::debug!(target: "input", ?event),
        }
        self.game.input_event(event);
    }

    fn resized(&mut self, _platform: &Platform, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.window_size = (width, height);
        }
        if let Some(g) = &mut self.graphics {
            g.resize(width, height);
        }
        // Reconfiguring the surface, and the first frames at a new size
        // (a fullscreen switch stalls about 0.2 s), aren't game time (D-055,
        // D-092).
        self.last_frame = Instant::now();
        self.restart_frame_clock = true;
    }

    fn frame(&mut self, platform: &Platform) {
        profile_scope!("frame");
        let now = Instant::now();
        let frame_time = now - self.last_frame;
        self.last_frame = now;

        let dropped_before = self.timestep.dropped_time();
        let ticks = self.timestep.advance(frame_time);
        let dt = self.timestep.step().as_secs_f64();
        let mut tick_cost = Duration::ZERO;
        for _ in 0..ticks {
            profile_scope!("sim_tick");
            let start = Instant::now();
            let _memory = memory::scope(Category::Sim);
            self.game.tick(dt, platform.input());
            let cost = start.elapsed();
            tick_cost += cost;
            self.stats.record_tick(cost);
        }
        let dropped = self.timestep.dropped_time() > dropped_before;
        if let Some(rate) = self.governor.observe(frame_time, tick_cost, dropped) {
            tracing::info!(
                from_hz = format_args!("{:.0}", self.timestep.tick_rate_hz()),
                to_hz = format_args!("{rate:.0}"),
                "tick rate changed"
            );
            self.timestep.set_tick_rate(rate);
        }

        #[cfg(feature = "inspector")]
        self.run_inspector(platform, frame_time);
        self.update_cursor_capture(platform);

        if let Some(g) = &mut self.graphics {
            profile_scope!("render");
            let _memory = memory::scope(Category::Render);
            self.snapshot.clear();
            self.game.extract(self.timestep.alpha(), &mut self.snapshot);
            if let Err(e) = g.render(&self.snapshot, self.game.meshes()) {
                tracing::error!("render failed: {e}");
            }
            #[cfg(feature = "inspector")]
            let overlay = self.inspector.as_mut().and_then(Inspector::overlay);
            #[cfg(not(feature = "inspector"))]
            let overlay = None;
            g.present(overlay);
        }
        {
            profile_scope!("audio");
            let _memory = memory::scope(Category::Audio);
            self.audio_snapshot.clear();
            self.game.audio(&mut self.audio_snapshot);
            self.audio.play(&self.audio_snapshot, self.game.sounds());
        }
        profiling::frame_mark();
        if self.restart_frame_clock {
            self.restart_frame_clock = false;
            self.last_frame = Instant::now();
        }

        if let Some(r) = self.stats.record_frame(frame_time) {
            self.last_report = Some(r);
            self.process_memory = engine_platform::memory::process_memory();
            let game_owned = memory::snapshot().map(|s| s.game_owned());
            tracing::info!(
                target: "timing",
                fps = format_args!("{:.1}", r.fps()),
                frame_ms_avg = format_args!("{:.2}", ms(r.frame_time_avg)),
                frame_ms_max = format_args!("{:.2}", ms(r.frame_time_max)),
                ticks_per_s = format_args!("{:.1}", r.ticks_per_second()),
                tick_ms_avg = format_args!("{:.3}", ms(r.tick_time_avg)),
                tick_ms_max = format_args!("{:.3}", ms(r.tick_time_max)),
                dropped_ms_total = format_args!("{:.1}", ms(self.timestep.dropped_time())),
                working_set_mb = %mib(self.process_memory.map(|m| m.working_set)),
                game_owned_mb = %mib(game_owned),
            );
        }
    }

    fn exiting(&mut self) {
        tracing::info!(sim_ticks = self.timestep.tick_count(), "main loop finished");
    }
}

/// Bytes as mebibytes with one decimal, or `-` when unknown (for example
/// game-owned memory in a build without the counting allocator).
fn mib(bytes: Option<u64>) -> String {
    match bytes {
        Some(b) => format!("{:.1}", b as f64 / (1024.0 * 1024.0)),
        None => "-".to_owned(),
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_app_config_is_valid() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../config")
            .join(APP_CONFIG_FILE);
        let config: AppConfig = config::load_ron(&path).unwrap();
        assert_eq!(
            config.log.filter, "info",
            "normal play keeps logging quiet (D-041)"
        );
        FixedTimestep::new(&config.timestep);
    }

    #[test]
    fn safe_mode_starts_at_the_bottom_of_the_chain() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../config")
            .join(APP_CONFIG_FILE);
        let mut config: AppConfig = config::load_ron(&path).unwrap();
        assert_eq!(config.render.renderer, RendererChoice::Auto);
        config.apply_safe_mode();
        assert_eq!(config.render.renderer, RendererChoice::Soft);
        assert_eq!(config.render.internal_resolution, (160, 90));
        assert_eq!(
            config.timestep.mode,
            engine_core::time::TickRateMode::Fallback
        );
        assert!(config.render.water.inner_half_cells < WaterGrid::default().inner_half_cells);
    }

    #[test]
    fn missing_look_falls_back_to_grey() {
        let look = load_look(Some(Path::new("definitely/not/here")), "look.ron").unwrap();
        assert!(look.ramp_id("grey").is_some());
    }
}
