//! `Sound`: a decoded, mono, 16-bit sound in CPU memory, loaded from Ogg
//! Vorbis (`lewton`), FLAC (`claxon`), or PCM WAV (read here), all pure Rust
//! and permissively licensed (D-074).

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
    #[error("{0:?} is not a supported sound file (use .ogg, .flac, or .wav)")]
    UnknownFormat(String),
    #[error("bad Ogg Vorbis data: {0}")]
    Vorbis(String),
    #[error("bad WAV data: {0}")]
    Wav(String),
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
    /// Loads and decodes `path` (`.ogg`, `.flac`, or `.wav`).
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
            "wav" => Self::from_wav(&bytes),
            _ => Err(SoundError::UnknownFormat(path.display().to_string())),
        }
    }

    /// Decodes uncompressed PCM WAV data (8, 16, or 24 bits).
    pub fn from_wav(bytes: &[u8]) -> Result<Self, SoundError> {
        let bad = |why: &str| SoundError::Wav(why.to_owned());
        if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err(bad("not a RIFF WAVE file"));
        }
        let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        let u32_at =
            |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        let (mut format, mut data) = (None, None);
        let mut at = 12;
        while at + 8 <= bytes.len() {
            let id = &bytes[at..at + 4];
            let len = u32_at(at + 4) as usize;
            let body = at + 8;
            let end = body.saturating_add(len).min(bytes.len());
            match id {
                b"fmt " if len >= 16 => {
                    // (format tag, channels, sample rate, bits per sample)
                    format = Some((
                        u16_at(body),
                        u16_at(body + 2),
                        u32_at(body + 4),
                        u16_at(body + 14),
                    ));
                }
                b"data" => data = Some(&bytes[body..end]),
                _ => {}
            }
            at = body.saturating_add(len + (len & 1)); // chunks are word-aligned
        }
        let (tag, channels, sample_rate, bits) = format.ok_or_else(|| bad("no fmt chunk"))?;
        let data = data.ok_or_else(|| bad("no data chunk"))?;
        if tag != 1 {
            return Err(bad("only uncompressed PCM is supported"));
        }
        let width = match bits {
            8 => 1,
            16 => 2,
            24 => 3,
            _ => return Err(bad("only 8, 16, and 24-bit samples are supported")),
        };
        let samples = data.chunks_exact(width).map(|s| match width {
            1 => (i32::from(s[0]) - 128) << 8, // 8-bit WAV is unsigned
            2 => i32::from(i16::from_le_bytes([s[0], s[1]])),
            _ => i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 16,
        });
        Self::mono(sample_rate, usize::from(channels.max(1)), samples)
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

    /// A minimal PCM WAV file in memory.
    fn wav(channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&channels.to_le_bytes());
        w.extend_from_slice(&8000u32.to_le_bytes());
        let block = channels * bits / 8;
        w.extend_from_slice(&(8000 * u32::from(block)).to_le_bytes());
        w.extend_from_slice(&block.to_le_bytes());
        w.extend_from_slice(&bits.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(data.len() as u32).to_le_bytes());
        w.extend_from_slice(data);
        w
    }

    #[test]
    fn wav_files_decode_at_any_supported_depth() {
        // 16-bit stereo: (100, 300) and (-50, -150).
        let pcm16: Vec<u8> = [100i16, 300, -50, -150]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let s = Sound::from_wav(&wav(2, 16, &pcm16)).unwrap();
        assert_eq!(
            (s.sample_rate, s.samples.as_slice()),
            (8000, &[200, -100][..])
        );
        // 8-bit is unsigned around 128.
        let s = Sound::from_wav(&wav(1, 8, &[128, 255, 0])).unwrap();
        assert_eq!(s.samples, [0, 127 << 8, -128 << 8]);
        // 24-bit keeps the top 16 bits.
        let s = Sound::from_wav(&wav(1, 24, &[0x00, 0x34, 0x12])).unwrap();
        assert_eq!(s.samples, [0x1234]);
        assert!(Sound::from_wav(b"RIFF....WAVE").is_err());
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
        let steam = Sound::load(&dir.join("steam.wav")).unwrap();
        assert!(steam.duration() > 1.0);
    }
}
