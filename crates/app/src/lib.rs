//! Application layer: startup (config, logging, crash log), the main loop
//! with a fixed-timestep simulation and render interpolation, and timing
//! stats. Module registration and live renderer switching arrive in Phase 1.
//!
//! A game implements [`Game`] and calls [`run`] from `main`.

mod stats;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use engine_core::config::{self, ConfigError};
use engine_core::log::{self, LogConfig, LogError};
use engine_core::time::{FixedTimestep, TickRateGovernor, TimestepConfig};
use engine_core::{crash, profile_scope, profiling};
use engine_platform::{InputEvent, InputState, Platform, PlatformApp, PlatformError, WindowConfig};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub use stats::{TimingReport, TimingStats};

/// The file in the config folder that holds [`AppConfig`].
pub const APP_CONFIG_FILE: &str = "app.ron";

/// How often frame and tick timing is summarized in the log.
const TIMING_REPORT_INTERVAL: Duration = Duration::from_secs(1);

/// Who is running. Used for the window title, log and crash-log names, and the
/// per-user data folder.
#[derive(Debug, Clone, Copy)]
pub struct AppInfo {
    /// Short name, safe for file paths (e.g. `"TCS"`).
    pub name: &'static str,
    /// Window title.
    pub title: &'static str,
    pub version: &'static str,
}

/// Engine-level settings, loaded from `config/app.ron`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppConfig {
    pub log: LogConfig,
    pub window: WindowConfig,
    pub timestep: TimestepConfig,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Log(#[from] LogError),
    #[error(transparent)]
    Platform(#[from] PlatformError),
    #[error("game failed to start")]
    GameInit(#[source] Box<dyn Error + Send + Sync>),
}

/// Startup information handed to the game's constructor.
#[derive(Debug)]
pub struct AppContext {
    config_dir: Option<PathBuf>,
    data_dir: PathBuf,
}

impl AppContext {
    /// The `config/` folder in use, if one was found.
    pub fn config_dir(&self) -> Option<&Path> {
        self.config_dir.as_deref()
    }

    /// The per-user folder for logs, crash logs, and (later) saves.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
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

    /// Draws a frame. `alpha` in `[0, 1)` is how far real time has moved past
    /// the latest sim tick, for interpolating between the last two sim states.
    fn render(&mut self, _alpha: f32) {}

    /// Sees every input event as it arrives (before the next tick).
    fn input_event(&mut self, _event: &InputEvent) {}
}

/// Sets up logging and crash logs, loads config, builds the game with
/// `make_game`, and runs the main loop until the window closes.
pub fn run<G, F, E>(info: AppInfo, make_game: F) -> Result<(), AppError>
where
    G: Game,
    F: FnOnce(&AppContext) -> Result<G, E>,
    E: Into<Box<dyn Error + Send + Sync>>,
{
    let ctx = AppContext {
        config_dir: engine_platform::paths::find_config_dir(),
        data_dir: engine_platform::paths::user_data_dir(info.name),
    };

    // Config comes before logging (it configures logging), so a missing file
    // is noted here and reported once the logger exists.
    let (app_config, app_config_missing) = match &ctx.config_dir {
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

    let log_dir = ctx.data_dir.join("logs");
    log::init(&app_config.log, info.name, Some(&log_dir))?;
    crash::install_panic_hook(ctx.data_dir.join("crashes"), info.name, info.version);

    tracing::info!(
        name = info.name,
        version = info.version,
        tracy = profiling::TRACY_ENABLED,
        "starting"
    );
    match &ctx.config_dir {
        Some(dir) => tracing::info!(path = %dir.display(), "config folder"),
        None => tracing::warn!("no config folder found, using built-in defaults"),
    }
    if app_config_missing && ctx.config_dir.is_some() {
        tracing::warn!("{APP_CONFIG_FILE} not found, using defaults");
    }
    tracing::info!(path = %ctx.data_dir.display(), "data folder (logs, crash logs)");

    let game = make_game(&ctx).map_err(|e| AppError::GameInit(e.into()))?;
    let main_loop = MainLoop {
        game,
        timestep: FixedTimestep::new(&app_config.timestep),
        governor: TickRateGovernor::new(&app_config.timestep),
        last_frame: Instant::now(),
        stats: TimingStats::new(TIMING_REPORT_INTERVAL),
    };
    engine_platform::run(info.title, &app_config.window, main_loop)?;
    tracing::info!("shut down cleanly");
    Ok(())
}

struct MainLoop<G> {
    game: G,
    timestep: FixedTimestep,
    governor: TickRateGovernor,
    last_frame: Instant,
    stats: TimingStats,
}

impl<G: Game> PlatformApp for MainLoop<G> {
    fn started(&mut self, _platform: &Platform) {
        self.last_frame = Instant::now();
    }

    fn input_event(&mut self, _platform: &Platform, event: &InputEvent) {
        match event {
            InputEvent::MouseMotion { .. } => tracing::trace!(target: "input", ?event),
            _ => tracing::debug!(target: "input", ?event),
        }
        self.game.input_event(event);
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

        {
            profile_scope!("render");
            self.game.render(self.timestep.alpha());
        }
        profiling::frame_mark();

        if let Some(r) = self.stats.record_frame(frame_time) {
            tracing::info!(
                target: "timing",
                fps = format_args!("{:.1}", r.fps()),
                frame_ms_avg = format_args!("{:.2}", ms(r.frame_time_avg)),
                frame_ms_max = format_args!("{:.2}", ms(r.frame_time_max)),
                ticks_per_s = format_args!("{:.1}", r.ticks_per_second()),
                tick_ms_avg = format_args!("{:.3}", ms(r.tick_time_avg)),
                tick_ms_max = format_args!("{:.3}", ms(r.tick_time_max)),
                dropped_ms_total = format_args!("{:.1}", ms(self.timestep.dropped_time())),
            );
        }
    }

    fn exiting(&mut self) {
        tracing::info!(sim_ticks = self.timestep.tick_count(), "main loop finished");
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
}
