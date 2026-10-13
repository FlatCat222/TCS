//! Synthesizes TCS's placeholder camera sounds (D-089) as mono 16-bit
//! 44.1 kHz WAV files, deterministically (a fixed-seed noise generator), so
//! they can be remade or tweaked here rather than edited by hand:
//!
//! - `static.wav`: half a second of crackling static (flips, the hiss of a
//!   feed, NO SIGNAL).
//! - `cam_boot.wav`: a relay clunk, then a mains hum and a rising tube whine
//!   as the camera system starts.
//! - `buzz.wav`: an electrical buzz with pops (damaged electrics).
//!
//! Run: `cargo run -p tcs-game --example synth_sounds -- assets/sounds`
//! (CC0, credited as our own in `assets/sounds/CREDITS.md`).

use std::f32::consts::TAU;
use std::path::Path;

const RATE: u32 = 44_100;

fn main() -> std::io::Result<()> {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "assets/sounds".into());
    let dir = Path::new(&dir);
    write(&dir.join("static.wav"), &noise_static())?;
    write(&dir.join("cam_boot.wav"), &boot())?;
    write(&dir.join("buzz.wav"), &buzz())?;
    println!(
        "wrote static.wav, cam_boot.wav, buzz.wav to {}",
        dir.display()
    );
    Ok(())
}

/// A small xorshift noise source (fixed seed: the same file every time).
struct Noise(u64);

impl Noise {
    /// White noise, -1 to 1.
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 40) as f32 / (1u64 << 23) as f32 - 1.0
    }
}

fn seconds(s: f32) -> usize {
    (s * RATE as f32) as usize
}

/// A linear fade in over `attack` and out over `release` (seconds) for a
/// sound `len` samples long.
fn envelope(i: usize, len: usize, attack: f32, release: f32) -> f32 {
    let t = i as f32 / RATE as f32;
    let left = (len - i) as f32 / RATE as f32;
    (t / attack.max(1e-4)).min(1.0) * (left / release.max(1e-4)).min(1.0)
}

/// Static: white noise, slightly darkened, with crackling bursts.
fn noise_static() -> Vec<f32> {
    let mut n = Noise(0x5eed_0001);
    let len = seconds(0.5);
    let mut low = 0.0;
    let mut crackle = 0.0f32;
    (0..len)
        .map(|i| {
            let white = n.next();
            low += (white - low) * 0.35; // a gentle low-pass
            // Now and then a crackle: a short loud burst.
            if n.next() > 0.9985 {
                crackle = 1.0;
            }
            crackle *= 0.995;
            let s = low * (0.55 + 0.45 * crackle) + white * 0.15 * crackle;
            s * envelope(i, len, 0.005, 0.05) * 0.7
        })
        .collect()
}

/// Booting: a relay clunk, then hum and a whine rising as it warms up.
fn boot() -> Vec<f32> {
    let mut n = Noise(0x5eed_0002);
    let len = seconds(1.6);
    (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            // The relay: a click of noise and a short metal ring.
            let click = if t < 0.03 {
                (n.next() * 0.8 + (TAU * 1900.0 * t).sin() * 0.5) * (1.0 - t / 0.03)
            } else {
                0.0
            };
            // Mains hum, swelling in.
            let swell = ((t - 0.05) / 0.9).clamp(0.0, 1.0);
            let hum = (TAU * 60.0 * t).sin() * 0.5
                + (TAU * 120.0 * t).sin() * 0.3
                + (TAU * 180.0 * t).sin() * 0.15;
            // The tube whine, sweeping up as it warms (phase of a rising
            // tone: the integral of 400 + 1800 t Hz).
            let phase = TAU * (400.0 * t + 900.0 * t * t);
            let whine = phase.sin() * 0.12 * swell;
            let s = click + hum * 0.35 * swell + whine;
            s * envelope(i, len, 0.001, 0.25) * 0.8
        })
        .collect()
}

/// A buzz: a harsh 100 Hz tone, clipped, with pops of noise.
fn buzz() -> Vec<f32> {
    let mut n = Noise(0x5eed_0003);
    let len = seconds(0.6);
    let mut pop = 0.0f32;
    (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let tone: f32 = (1..=7)
                .map(|k| (TAU * 100.0 * k as f32 * t).sin() / k as f32)
                .sum();
            let tone = (tone * 1.8).clamp(-0.8, 0.8);
            if n.next() > 0.998 {
                pop = 1.0;
            }
            pop *= 0.99;
            let s = tone * 0.6 + n.next() * pop * 0.5;
            s * envelope(i, len, 0.01, 0.08) * 0.7
        })
        .collect()
}

/// Writes `samples` (-1 to 1) as a mono 16-bit PCM WAV file.
fn write(path: &Path, samples: &[f32]) -> std::io::Result<()> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    std::fs::write(path, out)
}
