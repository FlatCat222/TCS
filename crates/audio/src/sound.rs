//! `Sound`: a decoded, mono, 16-bit sound in CPU memory, loaded from Ogg
//! Vorbis (`lewton`) or FLAC (`claxon`), both pure Rust and permissively
//! licensed (D-074).

use std::io::Cursor;
use std::path::Path;

use bevy_reflect::TypePath;

#[derive(Debug, thiserror::Error)]
pub enum SoundError {
    #[error("could not read {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{0:?} is not a supported sound file (use .ogg or .flac)")]
    UnknownFormat(String),
    #[error("bad Ogg Vorbis data: {0}")]
    Vorbis(String),
    #[error("bad FLAC data: {0}")]
    Flac(String),
    #[error("the sound has no samples")]
    Empty,
}

/// A decoded sound: mono samples at `sample_rate`. Stereo files are mixed
/// down to mono when loaded (handoff section 13).
#[derive(Debug, Clone, PartialEq, TypePath)]
pub struct Sound {
    pub sample_rate: u32,
    pub samples: Vec<i16>,
}

impl Sound {
    /// Loads and decodes `path` (`.ogg` or `.flac`).
    pub fn load(path: &Path) -> Result<Self, SoundError> {
        let bytes = std::fs::read(path).map_err(|source| SoundError::Io {
            path: path.display().to_string(),
            source,
        })?;
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "ogg" => Self::from_vorbis(&bytes),
            "flac" => Self::from_flac(&bytes),
            _ => Err(SoundError::UnknownFormat(path.display().to_string())),
        }
    }

    /// Decodes Ogg Vorbis data.
    pub fn from_vorbis(bytes: &[u8]) -> Result<Self, SoundError> {
        let err = |e: lewton::VorbisError| SoundError::Vorbis(e.to_string());
        let mut reader =
            lewton::inside_ogg::OggStreamReader::new(Cursor::new(bytes)).map_err(err)?;
        let channels = usize::from(reader.ident_hdr.audio_channels.max(1));
        let sample_rate = reader.ident_hdr.audio_sample_rate;
        let mut interleaved = Vec::new();
        while let Some(packet) = reader.read_dec_packet_itl().map_err(err)? {
            interleaved.extend_from_slice(&packet);
        }
        Self::mono(
            sample_rate,
            channels,
            interleaved.iter().map(|&s| i32::from(s)),
        )
    }

    /// Decodes FLAC data (any bit depth; scaled to 16 bits).
    pub fn from_flac(bytes: &[u8]) -> Result<Self, SoundError> {
        let err = |e: claxon::Error| SoundError::Flac(e.to_string());
        let mut reader = claxon::FlacReader::new(Cursor::new(bytes)).map_err(err)?;
        let info = reader.streaminfo();
        let channels = info.channels.max(1) as usize;
        let bits = info.bits_per_sample as i32;
        let interleaved = reader
            .samples()
            .map(|s| {
                s.map(|v| {
                    if bits > 16 {
                        v >> (bits - 16)
                    } else {
                        v << (16 - bits)
                    }
                })
            })
            .collect::<Result<Vec<i32>, _>>()
            .map_err(err)?;
        Self::mono(info.sample_rate, channels, interleaved.into_iter())
    }

    /// Mixes interleaved 16-bit-range samples down to mono.
    fn mono(
        sample_rate: u32,
        channels: usize,
        interleaved: impl Iterator<Item = i32>,
    ) -> Result<Self, SoundError> {
        let all: Vec<i32> = interleaved.collect();
        let samples: Vec<i16> = all
            .chunks_exact(channels)
            .map(|frame| {
                let sum: i32 = frame.iter().sum();
                (sum / channels as i32).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
            })
            .collect();
        if samples.is_empty() || sample_rate == 0 {
            return Err(SoundError::Empty);
        }
        Ok(Self {
            sample_rate,
            samples,
        })
    }

    /// Length in seconds.
    pub fn duration(&self) -> f32 {
        self.samples.len() as f32 / self.sample_rate as f32
    }

    /// CPU memory used by the samples, for the memory budget.
    pub fn byte_size(&self) -> usize {
        std::mem::size_of_val(self.samples.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_mixes_down_to_mono() {
        let s = Sound::mono(8000, 2, [100, 300, -50, -150, 32767, 32767].into_iter()).unwrap();
        assert_eq!(s.samples, [200, -100, 32767]);
        assert_eq!(s.sample_rate, 8000);
    }

    #[test]
    fn empty_and_unknown_files_are_errors() {
        assert!(matches!(
            Sound::mono(8000, 1, std::iter::empty()),
            Err(SoundError::Empty)
        ));
        assert!(Sound::from_vorbis(b"not audio").is_err());
        assert!(Sound::from_flac(b"not audio").is_err());
        assert!(matches!(
            Sound::load(Path::new("x.mp3")),
            Err(SoundError::Io { .. })
        ));
    }

    /// The shipped TCS placeholder sounds decode (one per format).
    #[test]
    fn shipped_sounds_decode() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/sounds");
        let creak = Sound::load(&dir.join("creak.ogg")).unwrap();
        assert!(creak.duration() > 0.2, "creak is {} s", creak.duration());
        let wave = Sound::load(&dir.join("wave_01.flac")).unwrap();
        assert_eq!(wave.sample_rate, 44_100);
        assert!(wave.duration() > 1.0);
    }
}
