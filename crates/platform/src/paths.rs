//! Filesystem locations: where config is read from and where logs go.
//!
//! Resolved from standard environment variables with no extra dependencies
//! (DECISIONS.md D-020).

use std::path::PathBuf;

/// The per-user data folder for an app, where logs and crash logs go:
/// - Windows: `%LOCALAPPDATA%\<app>`
/// - macOS: `~/Library/Application Support/<app>`
/// - Linux: `$XDG_DATA_HOME/<app>`, else `~/.local/share/<app>`
///
/// Falls back to `./<app>-data` if none of those can be determined.
pub fn user_data_dir(app_name: &str) -> PathBuf {
    let env = |key: &str| {
        std::env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let base = if cfg!(target_os = "windows") {
        env("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))
    };
    match base {
        Some(base) => base.join(app_name),
        None => PathBuf::from(format!("{app_name}-data")),
    }
}

/// Finds a game's config folder: `dev_path` under the working directory (so
/// `cargo run` from the repo root works; for example `config` or
/// `games/testbed/config`), else `config` next to the executable (shipped
/// builds). Returns `None` if neither exists; callers then use built-in
/// defaults.
pub fn find_config_dir(dev_path: &str) -> Option<PathBuf> {
    find_data_dir(dev_path, "config")
}

/// Finds a game's data folder (config, assets): `dev_path` under the
/// working directory, else `shipped_name` next to the executable.
pub fn find_data_dir(dev_path: &str, shipped_name: &str) -> Option<PathBuf> {
    let from_cwd = std::env::current_dir().ok().map(|d| d.join(dev_path));
    let from_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join(shipped_name)));
    [from_cwd, from_exe]
        .into_iter()
        .flatten()
        .find(|p| p.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_data_dir_ends_with_app_name() {
        let dir = user_data_dir("engine-test-app");
        assert!(dir.to_string_lossy().contains("engine-test-app"));
    }
}
