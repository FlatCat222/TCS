//! The thin trait every audio output implements (handoff section 3: kira
//! behind a thin trait), and the silent fallback.

use engine_assets::Assets;
use engine_core::Handle;

use crate::{AudioSnapshot, Sound};

/// Plays what each frame's [`AudioSnapshot`] asks for.
pub trait AudioOutput {
    /// Short name for logs, e.g. `"kira"`.
    fn name(&self) -> &'static str;

    /// Sets the overall volume (an amplitude factor, 1 = unchanged).
    fn set_volume(&mut self, volume: f32);

    /// Starts this frame's sounds. Events whose sound is missing are
    /// skipped.
    fn play(&mut self, snapshot: &AudioSnapshot, sounds: &Assets<Sound>);
}

/// Plays nothing: used when audio is off or no audio device works (the
/// fallback chain's "no audio", D-042). It counts what it was asked to
/// play, for tests.
#[derive(Debug, Default)]
pub struct SilentOutput {
    pub events_seen: usize,
    pub last_sound: Option<Handle<Sound>>,
}

impl AudioOutput for SilentOutput {
    fn name(&self) -> &'static str {
        "silent"
    }

    fn set_volume(&mut self, _volume: f32) {}

    fn play(&mut self, snapshot: &AudioSnapshot, _sounds: &Assets<Sound>) {
        self.events_seen += snapshot.events.len();
        if let Some(e) = snapshot.events.last() {
            self.last_sound = Some(e.sound);
        }
    }
}
