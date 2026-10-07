//! The audio output on kira (D-074): plays each frame's
//! [`AudioSnapshot`](engine_audio::AudioSnapshot) through the default audio
//! device (cpal: WASAPI, Core Audio, ALSA).
//!
//! Sounds are turned into kira's sample format once, the first time they
//! play, and shared by every later play. If no audio device works,
//! [`KiraOutput::new`] fails and the app falls back to silence.

use std::collections::HashMap;
use std::sync::Arc;

use engine_assets::Assets;
use engine_audio::{AudioOutput, AudioSnapshot, Sound};
use engine_core::Handle;
use engine_core::memory::{self, Category};
use kira::sound::static_sound::{StaticSoundData, StaticSoundSettings};
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Frame, Tween};

pub struct KiraOutput {
    manager: AudioManager<DefaultBackend>,
    /// kira copies of sounds played so far (frames shared by every play).
    cache: HashMap<Handle<Sound>, StaticSoundData>,
}

impl KiraOutput {
    /// Opens the default audio device.
    pub fn new() -> Result<Self, String> {
        let manager = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
            .map_err(|e| e.to_string())?;
        tracing::info!("audio ready");
        Ok(Self {
            manager,
            cache: HashMap::new(),
        })
    }

    fn data(&mut self, handle: Handle<Sound>, sounds: &Assets<Sound>) -> Option<StaticSoundData> {
        if let Some(data) = self.cache.get(&handle) {
            return Some(data.clone());
        }
        let sound = sounds.get(handle)?;
        let _memory = memory::scope(Category::Audio);
        let frames: Arc<[Frame]> = sound
            .samples
            .iter()
            .map(|&s| Frame::from_mono(f32::from(s) / 32768.0))
            .collect();
        let data = StaticSoundData {
            sample_rate: sound.sample_rate,
            frames,
            settings: StaticSoundSettings::default(),
            slice: None,
        };
        self.cache.insert(handle, data.clone());
        Some(data)
    }
}

/// An amplitude factor in decibels, as kira wants volumes.
fn decibels(amplitude: f32) -> Decibels {
    if amplitude <= 0.0 {
        Decibels::SILENCE
    } else {
        Decibels(20.0 * amplitude.log10())
    }
}

impl AudioOutput for KiraOutput {
    fn name(&self) -> &'static str {
        "kira"
    }

    fn set_volume(&mut self, volume: f32) {
        self.manager
            .main_track()
            .set_volume(decibels(volume), Tween::default());
    }

    fn play(&mut self, snapshot: &AudioSnapshot, sounds: &Assets<Sound>) {
        // Forget sounds that were unloaded.
        self.cache.retain(|h, _| sounds.get(*h).is_some());
        for event in &snapshot.events {
            let Some(data) = self.data(event.sound, sounds) else {
                continue;
            };
            let data = data
                .volume(decibels(event.volume))
                .playback_rate(f64::from(event.rate.max(0.01)));
            if let Err(e) = self.manager.play(data) {
                tracing::warn!("sound not played: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amplitudes_become_decibels() {
        assert_eq!(decibels(1.0).0, 0.0);
        assert!((decibels(0.5).0 + 6.0206).abs() < 1e-3);
        assert_eq!(decibels(0.0), Decibels::SILENCE);
    }
}
