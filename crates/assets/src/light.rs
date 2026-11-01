//! Baked light (D-105, D-108): light stored at mesh corners, one level per
//! channel, worked out ahead of time by `engine-light-bake` and mixed while
//! playing by which lights are on.
//!
//! Each vertex has [`LIGHT_CHANNELS`] levels, 0 (none) to 255 (full). What a
//! channel means is up to the game (for TCS: channel 0 is the open sky, and
//! each light switch has one of its own).

use serde::{Deserialize, Serialize};

/// Light levels stored per vertex.
pub const LIGHT_CHANNELS: usize = 8;

/// One vertex's baked light: a level per channel.
pub type VertexLight = [u8; LIGHT_CHANNELS];

/// A bake: per mesh (in the order they were baked), per vertex (in the
/// mesh's order), the light in each channel.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LightBake {
    /// What was baked, as a hash of everything the bake depends on: when
    /// the inputs change, the key no longer matches and the bake is stale.
    pub key: u64,
    pub meshes: Vec<Vec<VertexLight>>,
}

impl LightBake {
    /// The bake's size in memory, bytes (for the budget).
    pub fn bytes(&self) -> usize {
        self.meshes.iter().map(|m| m.len() * LIGHT_CHANNELS).sum()
    }
}

/// FNV-1a, 64 bits: a small hash that stays the same across Rust versions
/// and machines (the standard library's does not promise that), for a
/// bake's key.
pub fn stable_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_fnv1a() {
        // Known FNV-1a 64 values.
        assert_eq!(stable_hash(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(stable_hash(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_ne!(stable_hash(b"ab"), stable_hash(b"ba"));
    }
}
