//! Config loading from RON files.
//!
//! Every tunable is a plain `serde` struct with `#[serde(default)]` and a
//! `Default` impl holding sensible values. A config file only needs the fields
//! it changes; missing fields fall back to the defaults, and unknown fields are
//! an error so typos are caught.
//!
//! The caller decides where config files live (usually the `config/` folder
//! next to the game); this module only reads paths it is given.

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

/// Errors from loading a config file.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("could not read config file {path}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid config file {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: Box<ron::error::SpannedError>,
    },
}

/// Parses `T` from RON text. `origin` is used only in error messages.
pub fn parse_ron<T: DeserializeOwned>(text: &str, origin: &Path) -> Result<T, ConfigError> {
    // Windows editors (Notepad, PowerShell) may save a UTF-8 byte-order mark.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    ron::from_str(text).map_err(|source| ConfigError::Parse {
        path: origin.to_path_buf(),
        source: Box::new(source),
    })
}

/// Loads `T` from a RON file. Fails if the file is missing or invalid.
pub fn load_ron<T: DeserializeOwned>(path: &Path) -> Result<T, ConfigError> {
    let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    parse_ron(&text, path)
}

/// Loads `T` from a RON file, or returns `T::default()` with a warning if the
/// file does not exist. An existing but invalid file is still an error: a typo
/// in a tuning file should never silently fall back to defaults.
pub fn load_ron_or_default<T: DeserializeOwned + Default>(path: &Path) -> Result<T, ConfigError> {
    match load_ron(path) {
        Err(ConfigError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
            tracing::warn!(path = %path.display(), "config file not found, using defaults");
            Ok(T::default())
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, PartialEq, Deserialize)]
    #[serde(default, deny_unknown_fields)]
    struct Movement {
        walk_speed: f32,
        run_speed: f32,
    }

    impl Default for Movement {
        fn default() -> Self {
            Self {
                walk_speed: 3.0,
                run_speed: 6.0,
            }
        }
    }

    fn origin() -> &'static Path {
        Path::new("test.ron")
    }

    #[test]
    fn full_file_parses() {
        let m: Movement = parse_ron("(walk_speed: 2.5, run_speed: 5.0)", origin()).unwrap();
        assert_eq!(
            m,
            Movement {
                walk_speed: 2.5,
                run_speed: 5.0
            }
        );
    }

    #[test]
    fn byte_order_mark_is_ignored() {
        let m: Movement = parse_ron("\u{feff}(run_speed: 9.0)", origin()).unwrap();
        assert_eq!(m.run_speed, 9.0);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let m: Movement = parse_ron("(run_speed: 9.0)", origin()).unwrap();
        assert_eq!(m.walk_speed, 3.0);
        assert_eq!(m.run_speed, 9.0);
    }

    #[test]
    fn unknown_field_is_an_error() {
        let err = parse_ron::<Movement>("(walk_sped: 1.0)", origin()).unwrap_err();
        assert!(matches!(err, ConfigError::Parse { .. }));
        assert!(err.to_string().contains("test.ron"));
    }

    #[test]
    fn missing_file_falls_back_to_default() {
        let path = Path::new("definitely/not/here.ron");
        let m: Movement = load_ron_or_default(path).unwrap();
        assert_eq!(m, Movement::default());
    }

    #[test]
    fn missing_file_is_an_error_for_load_ron() {
        let err = load_ron::<Movement>(Path::new("definitely/not/here.ron")).unwrap_err();
        assert!(matches!(err, ConfigError::Io { .. }));
    }
}
