//! Logging setup via `tracing`.
//!
//! Logs go to stderr and, if a log folder is given, to `<folder>/<name>.log`
//! (overwritten each run). The `RUST_LOG` environment variable overrides the
//! configured filter. With the `tracy` feature, spans are also streamed to the
//! Tracy profiler (see [`crate::profiling`]).

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

/// Logging settings. Loaded from config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LogConfig {
    /// `tracing` filter directive, e.g. `"info"` or `"info,engine_platform=debug"`.
    pub filter: String,
    /// Also write logs to a file in the log folder.
    pub write_file: bool,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            filter: "info".to_owned(),
            write_file: true,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LogError {
    #[error("could not create log file {path}")]
    File {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid log filter {filter:?}: {message}")]
    Filter { filter: String, message: String },
    #[error("a global logger is already installed")]
    AlreadyInitialized,
}

/// Installs the global `tracing` subscriber. Call once, early in `main`.
///
/// `log_dir` is where `<app_name>.log` is written (created if missing). Pass
/// `None` to log to stderr only.
pub fn init(config: &LogConfig, app_name: &str, log_dir: Option<&Path>) -> Result<(), LogError> {
    let filter = match std::env::var("RUST_LOG") {
        Ok(env) if !env.is_empty() => env,
        _ => config.filter.clone(),
    };
    let env_filter = EnvFilter::try_new(&filter).map_err(|e| LogError::Filter {
        filter: filter.clone(),
        message: e.to_string(),
    })?;

    let file_layer = match (config.write_file, log_dir) {
        (true, Some(dir)) => {
            let path = dir.join(format!("{app_name}.log"));
            let file = std::fs::create_dir_all(dir)
                .and_then(|()| File::create(&path))
                .map_err(|source| LogError::File {
                    path: path.clone(),
                    source,
                })?;
            Some(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(Mutex::new(file)),
            )
        }
        _ => None,
    };

    // The filter applies to the log outputs only. Profiling zones are
    // `trace`-level spans, and Tracy must see all of them regardless of how
    // quiet the logs are. Without Tracy, filtered-out spans stay near-free.
    let log_layers = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .and_then(file_layer)
        .with_filter(env_filter);
    let registry = tracing_subscriber::registry().with(log_layers);

    #[cfg(feature = "tracy")]
    let registry = registry.with(tracing_tracy::TracyLayer::default());

    registry
        .try_init()
        .map_err(|_| LogError::AlreadyInitialized)
}
