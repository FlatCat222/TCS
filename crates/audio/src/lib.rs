//! Audio, the engine side (D-074): what a game hands the audio output each
//! frame, with no OS audio here (that is `engine-audio-kira`).
//!
//! It mirrors rendering: the game fills an [`AudioSnapshot`] (plain data:
//! which sounds start this frame, how loud, how fast) and an
//! [`AudioOutput`] plays it. The simulation never knows about sound; games
//! derive audio from sim state on the presentation side.
//!
//! [`Sound`] is a decoded, CPU-side sound: mono 16-bit samples (handoff
//! section 13: short sounds decoded in mono). Ogg Vorbis, FLAC, and PCM WAV files load
//! through pure-Rust decoders.

mod output;
mod snapshot;
mod sound;

pub use output::{AudioOutput, SilentOutput};
pub use snapshot::{AudioSnapshot, SoundEvent};
pub use sound::{Sound, SoundError};
