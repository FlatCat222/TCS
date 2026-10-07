//! `AudioSnapshot`: the sounds a frame starts, as plain data.

use engine_core::Handle;

use crate::Sound;

/// One sound to start now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundEvent {
    pub sound: Handle<Sound>,
    /// Loudness as an amplitude factor: 1 is the sound as recorded, 0 silent.
    pub volume: f32,
    /// Playback speed (and pitch): 1 is as recorded.
    pub rate: f32,
}

/// Everything the audio output does this frame. Keep one and call
/// [`AudioSnapshot::clear`] each frame: the list keeps its capacity, so
/// frames don't allocate after warm-up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AudioSnapshot {
    pub events: Vec<SoundEvent>,
}

impl AudioSnapshot {
    pub fn clear(&mut self) {
        self.events.clear();
    }

    /// Starts `sound` at `volume` and `rate`.
    pub fn play(&mut self, sound: Handle<Sound>, volume: f32, rate: f32) {
        self.events.push(SoundEvent {
            sound,
            volume,
            rate,
        });
    }
}
