//! A player's health (D-079): skeleton hits wear it down; at the last one
//! the player blacks out for a while (the skeletons have the ship to
//! themselves), lying still where they fell, then comes to. Hits heal one
//! at a time after a while without being hit. There is no number on
//! screen: the client
//! flashes the screen on a hit and keeps a warning up when one more would
//! black the player out.
//!
//! Tunables are in `config/player.ron`.

use bevy_reflect::Reflect;

use crate::player::PlayerConfig;

/// A player's health (sim state, on the player).
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct Health {
    /// Hits taken and not yet healed.
    pub hits: u32,
    /// Seconds since the last hit (or the last one healed).
    pub since_hit: f32,
    /// Seconds left blacked out (0 when awake).
    pub blackout: f32,
    /// Seconds left of the grace after coming to, when skeletons leave the
    /// player alone.
    pub grace: f32,
    /// Hits taken in all, and times blacked out (the client reacts to
    /// changes).
    pub hits_taken: u32,
    pub blackouts: u32,
}

impl Health {
    pub fn blacked_out(&self) -> bool {
        self.blackout > 0.0
    }

    /// Skeletons can hit the player now (awake, and past the grace after
    /// coming to).
    pub fn can_be_hit(&self) -> bool {
        !self.blacked_out() && self.grace <= 0.0
    }

    /// One more hit would black the player out.
    pub fn on_the_edge(&self, config: &PlayerConfig) -> bool {
        !self.blacked_out() && self.hits + 1 >= config.hits_to_black_out.max(1)
    }

    /// A skeleton's hit. True if it blacks the player out.
    pub fn hit(&mut self, config: &PlayerConfig) -> bool {
        if !self.can_be_hit() {
            return false;
        }
        self.hits += 1;
        self.hits_taken += 1;
        self.since_hit = 0.0;
        if self.hits >= config.hits_to_black_out.max(1) {
            self.blackout = config.blackout_seconds.max(0.01);
            self.blackouts += 1;
            return true;
        }
        false
    }

    /// Knocked out for `seconds` whatever their hits (Jerry's breath,
    /// D-093). True if it blacks them out (not if they already are).
    pub fn knock_out(&mut self, seconds: f32) -> bool {
        if self.blacked_out() {
            return false;
        }
        self.blackout = seconds.max(0.01);
        self.blackouts += 1;
        true
    }

    /// Advances `dt` seconds. True on the tick the player comes to.
    pub fn step(&mut self, config: &PlayerConfig, dt: f32) -> bool {
        if self.blacked_out() {
            self.blackout -= dt;
            if self.blackout <= 0.0 {
                self.blackout = 0.0;
                self.hits = 0;
                self.since_hit = 0.0;
                self.grace = config.grace_seconds;
                return true;
            }
            return false;
        }
        self.grace = (self.grace - dt).max(0.0);
        self.since_hit += dt;
        if self.hits > 0 && self.since_hit >= config.heal_seconds {
            self.hits -= 1;
            self.since_hit = 0.0;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_heal_and_the_last_one_blacks_out() {
        let config = PlayerConfig::default();
        let mut h = Health::default();
        assert!(!h.hit(&config));
        // One hit heals after a while without another.
        for _ in 0..((config.heal_seconds + 0.1) * 30.0) as usize {
            h.step(&config, 1.0 / 30.0);
        }
        assert_eq!(h.hits, 0);
        for _ in 1..config.hits_to_black_out {
            assert!(!h.hit(&config));
        }
        assert!(h.on_the_edge(&config));
        assert!(h.hit(&config), "the last hit");
        assert!(h.blacked_out());
        assert!(!h.hit(&config), "no more hits while out");
        let mut woke = false;
        for _ in 0..((config.blackout_seconds + 0.1) * 30.0) as usize {
            woke |= h.step(&config, 1.0 / 30.0);
        }
        assert!(woke && !h.blacked_out());
        assert_eq!((h.hits, h.blackouts), (0, 1));
        // A moment's grace after coming to.
        assert!(!h.can_be_hit() && !h.hit(&config));
        for _ in 0..((config.grace_seconds + 0.1) * 30.0) as usize {
            h.step(&config, 1.0 / 30.0);
        }
        assert!(h.can_be_hit());
    }
}
