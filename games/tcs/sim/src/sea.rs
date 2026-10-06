//! Sea states: named wave sets plus visibility (`config/sea_states.ron`).

use engine_core::waves::{Wave, WaveError, WaveSet};
use serde::{Deserialize, Serialize};

/// `config/sea_states.ron` as written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeaStatesConfig {
    /// Name of the state a voyage starts in.
    pub initial: String,
    pub states: Vec<SeaStateConfig>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeaStateConfig {
    pub name: String,
    pub waves: Vec<Wave>,
    /// Visibility: fog starts at this distance in meters...
    pub fog_start: f32,
    /// ...and is complete at this one.
    pub fog_end: f32,
    /// How veiled the sky is, 0 (clear) to 1 (all fog color).
    #[serde(default)]
    pub sky_haze: f32,
    /// Fraction of stars visible, 0 to 1.
    #[serde(default = "full")]
    pub star_visibility: f32,
}

fn full() -> f32 {
    1.0
}

impl Default for SeaStatesConfig {
    /// A single gentle state, used when the config file is missing.
    fn default() -> Self {
        Self {
            initial: "Calm".into(),
            states: vec![SeaStateConfig {
                name: "Calm".into(),
                waves: vec![Wave {
                    amplitude: 0.25,
                    wavelength: 30.0,
                    direction_degrees: 20.0,
                    speed: 6.8,
                    phase: 0.0,
                }],
                fog_start: 150.0,
                fog_end: 900.0,
                sky_haze: 0.0,
                star_visibility: 1.0,
            }],
        }
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SeaError {
    #[error("no sea states defined")]
    Empty,
    #[error("initial sea state {0:?} is not defined")]
    UnknownInitial(String),
    #[error("sea state {name:?}: {source}")]
    Waves {
        name: String,
        #[source]
        source: WaveError,
    },
}

/// One validated sea state.
#[derive(Debug, Clone, PartialEq)]
pub struct SeaState {
    pub name: String,
    pub waves: WaveSet,
    pub fog_start: f32,
    pub fog_end: f32,
    pub sky_haze: f32,
    pub star_visibility: f32,
}

/// All sea states, validated.
#[derive(Debug, Clone, PartialEq)]
pub struct SeaStates {
    states: Vec<SeaState>,
    initial: usize,
}

impl SeaStates {
    pub fn new(config: &SeaStatesConfig) -> Result<Self, SeaError> {
        if config.states.is_empty() {
            return Err(SeaError::Empty);
        }
        let states = config
            .states
            .iter()
            .map(|s| {
                Ok(SeaState {
                    name: s.name.clone(),
                    waves: WaveSet::new(&s.waves).map_err(|source| SeaError::Waves {
                        name: s.name.clone(),
                        source,
                    })?,
                    fog_start: s.fog_start,
                    fog_end: s.fog_end,
                    sky_haze: s.sky_haze.clamp(0.0, 1.0),
                    star_visibility: s.star_visibility.clamp(0.0, 1.0),
                })
            })
            .collect::<Result<Vec<_>, SeaError>>()?;
        let initial = states
            .iter()
            .position(|s| s.name == config.initial)
            .ok_or_else(|| SeaError::UnknownInitial(config.initial.clone()))?;
        Ok(Self { states, initial })
    }

    pub fn initial(&self) -> &SeaState {
        &self.states[self.initial]
    }

    pub fn get(&self, name: &str) -> Option<&SeaState> {
        self.states.iter().find(|s| s.name == name)
    }

    pub fn all(&self) -> &[SeaState] {
        &self.states
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_sea_states_are_valid() {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/sea_states.ron");
        let config: SeaStatesConfig = engine_core::config::load_ron(&path).unwrap();
        let states = SeaStates::new(&config).unwrap();
        for name in ["Calm", "Moderate", "Storm"] {
            assert!(states.get(name).is_some(), "missing {name}");
        }
        // Storms are rougher and close in visibility.
        let calm = states.get("Calm").unwrap();
        let storm = states.get("Storm").unwrap();
        assert!(storm.waves.max_height() > 3.0 * calm.waves.max_height());
        assert!(storm.fog_end < calm.fog_end);
    }

    #[test]
    fn default_config_is_valid() {
        SeaStates::new(&SeaStatesConfig::default()).unwrap();
    }

    #[test]
    fn unknown_initial_is_an_error() {
        let c = SeaStatesConfig {
            initial: "Glassy".into(),
            ..Default::default()
        };
        assert_eq!(
            SeaStates::new(&c),
            Err(SeaError::UnknownInitial("Glassy".into()))
        );
    }
}
