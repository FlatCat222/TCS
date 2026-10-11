//! The player's weapons (GDD 7, D-079): a flintlock (short range, quick to
//! raise and reload) and a musket (long range, slow). Each holds one loaded
//! shot; reloading takes a shot from the pouch the player carries, which is
//! refilled at the ammunition locker on the bridge from a limited stock for
//! the night.
//!
//! Aim drifts with the deck (GDD 6.7) and a slow wobble of the hands, scaled
//! by the player's comfort setting (rule 10): the client draws the gun and
//! the crosshair with the same drift, so what you see is where it goes
//! ([`aim_drift`]). A shot is a ray from the eyes that stops at the first
//! box of the ship or skeleton it meets ([`shoot`]).
//!
//! Tunables are in `config/weapons.ron`.

use bevy_reflect::Reflect;
use engine_core::math::Vec3;
use engine_ecs::Entity;
use serde::{Deserialize, Serialize};

use crate::layout::Box3;
use crate::rng::SimRng;

/// `config/weapons.ron`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WeaponsConfig {
    pub flintlock: WeaponConfig,
    pub musket: WeaponConfig,
    /// Shots the pouch holds, and how many it has at dusk.
    pub pouch_size: u32,
    pub pouch_at_dusk: u32,
    pub locker: LockerConfig,
    /// What a skeleton is to a bullet: an upright capsule from its feet,
    /// this tall and this wide (radius).
    pub skeleton_height: f32,
    pub skeleton_radius: f32,
    /// A shot skeleton falls apart for this long before its bones are gone.
    pub felled_seconds: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WeaponConfig {
    /// How far a shot can hit, meters.
    pub range: f32,
    /// Shots land at random within this many degrees of the aim.
    pub spread_degrees: f32,
    pub reload_seconds: f32,
    /// Bringing it up after switching weapons.
    pub raise_seconds: f32,
    /// Aim drift per unit of deck tilt (1: the aim tilts as far as the
    /// deck does).
    pub deck_sway: f32,
    /// The slow wobble of the hands: how far (degrees) and how fast (Hz).
    pub hand_sway_degrees: f32,
    pub hand_sway_hz: f32,
}

/// The ammunition locker on the bridge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LockerConfig {
    /// Floor center (ship space) and size, meters; it is solid.
    pub position: (f32, f32, f32),
    pub size: (f32, f32, f32),
    /// Shots in it at dusk.
    pub stock: u32,
    /// Holding interact this long fills the pouch.
    pub take_seconds: f32,
}

impl Default for WeaponsConfig {
    fn default() -> Self {
        Self {
            flintlock: WeaponConfig::default(),
            musket: WeaponConfig {
                range: 60.0,
                spread_degrees: 0.4,
                reload_seconds: 6.0,
                raise_seconds: 0.9,
                deck_sway: 0.6,
                hand_sway_degrees: 0.8,
                hand_sway_hz: 0.3,
            },
            pouch_size: 6,
            pouch_at_dusk: 6,
            locker: LockerConfig::default(),
            skeleton_height: 1.85,
            skeleton_radius: 0.3,
            felled_seconds: 2.0,
        }
    }
}

impl Default for WeaponConfig {
    fn default() -> Self {
        Self {
            range: 25.0,
            spread_degrees: 1.2,
            reload_seconds: 3.0,
            raise_seconds: 0.4,
            deck_sway: 0.4,
            hand_sway_degrees: 0.5,
            hand_sway_hz: 0.45,
        }
    }
}

impl Default for LockerConfig {
    fn default() -> Self {
        Self {
            position: (2.45, 5.0, 15.7),
            size: (0.6, 1.2, 1.2),
            stock: 18,
            take_seconds: 1.5,
        }
    }
}

/// Which weapon is in hand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Reflect)]
pub enum WeaponKind {
    #[default]
    Flintlock,
    Musket,
}

impl WeaponKind {
    pub fn other(self) -> Self {
        match self {
            Self::Flintlock => Self::Musket,
            Self::Musket => Self::Flintlock,
        }
    }
}

impl WeaponsConfig {
    pub fn weapon(&self, kind: WeaponKind) -> &WeaponConfig {
        match kind {
            WeaponKind::Flintlock => &self.flintlock,
            WeaponKind::Musket => &self.musket,
        }
    }
}

/// A player's weapons and ammunition (sim state, on the player).
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct Arms {
    /// The weapon is out (false: hands free, for work; the night starts
    /// that way).
    pub drawn: bool,
    pub held: WeaponKind,
    pub flintlock_loaded: bool,
    pub musket_loaded: bool,
    /// Shots carried (not counting the loaded ones).
    pub pouch: u32,
    /// Seconds until the weapon in hand is ready (reloading or raising).
    pub busy: f32,
    pub reloading: bool,
    /// Last tick's buttons (presses are changes).
    pub fire_was: bool,
    pub reload_was: bool,
    pub switch_was: bool,
    pub holster_was: bool,
    /// Shots fired, and of those, hits (the client reacts to changes).
    pub shots: u32,
    pub hits: u32,
}

/// What the player did with their weapons this tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ArmsInput {
    pub fire: bool,
    pub reload: bool,
    pub switch: bool,
    /// Put the weapon away, or draw it.
    pub holster: bool,
}

impl Arms {
    /// At dusk: both weapons loaded, a full pouch.
    pub fn at_dusk(config: &WeaponsConfig) -> Self {
        Self {
            flintlock_loaded: true,
            musket_loaded: true,
            pouch: config.pouch_at_dusk.min(config.pouch_size),
            ..Self::default()
        }
    }

    pub fn loaded(&self) -> bool {
        match self.held {
            WeaponKind::Flintlock => self.flintlock_loaded,
            WeaponKind::Musket => self.musket_loaded,
        }
    }

    fn set_loaded(&mut self, loaded: bool) {
        match self.held {
            WeaponKind::Flintlock => self.flintlock_loaded = loaded,
            WeaponKind::Musket => self.musket_loaded = loaded,
        }
    }

    /// Ready to fire: in hand, raised, and loaded.
    pub fn ready(&self) -> bool {
        self.drawn && self.busy <= 0.0 && self.loaded()
    }

    /// Hands free for work (no weapon out).
    pub fn hands_free(&self) -> bool {
        !self.drawn
    }

    /// Brings `kind` out (it takes a moment to raise).
    fn draw(&mut self, kind: WeaponKind, config: &WeaponsConfig) {
        self.drawn = true;
        self.held = kind;
        self.reloading = false;
        self.busy = config.weapon(kind).raise_seconds;
    }

    fn start_reload(&mut self, config: &WeaponsConfig) {
        if !self.loaded() && self.pouch > 0 && self.busy <= 0.0 {
            self.reloading = true;
            self.busy = config.weapon(self.held).reload_seconds;
        }
    }

    /// One tick of the player's buttons. True if the weapon fires now (it
    /// is then no longer loaded; the caller works out what it hit).
    pub fn step(&mut self, input: ArmsInput, config: &WeaponsConfig, dt: f32) -> bool {
        let pressed = |now: bool, was: bool| now && !was;
        let fire = pressed(input.fire, self.fire_was);
        let reload = pressed(input.reload, self.reload_was);
        let switch = pressed(input.switch, self.switch_was);
        let holster = pressed(input.holster, self.holster_was);
        self.fire_was = input.fire;
        self.reload_was = input.reload;
        self.switch_was = input.switch;
        self.holster_was = input.holster;

        if self.busy > 0.0 {
            self.busy -= dt;
            if self.busy <= 0.0 {
                self.busy = 0.0;
                if self.reloading {
                    // The shot comes out of the pouch once it is rammed home.
                    self.reloading = false;
                    self.pouch = self.pouch.saturating_sub(1);
                    self.set_loaded(true);
                }
            }
        }
        if holster {
            if self.drawn {
                // Putting it away drops a reload half done (the shot stays in
                // the pouch).
                self.drawn = false;
                self.reloading = false;
                self.busy = 0.0;
            } else {
                self.draw(self.held, config);
            }
            return false;
        }
        if switch {
            // The other weapon, out (from hands free too). Switching drops a
            // reload half done (the shot stays in the pouch).
            self.draw(self.held.other(), config);
            return false;
        }
        if !self.drawn {
            // Hands free: the trigger brings the weapon out.
            if fire {
                self.draw(self.held, config);
            }
            return false;
        }
        if reload {
            self.start_reload(config);
        }
        if fire {
            if self.ready() {
                self.set_loaded(false);
                self.shots += 1;
                return true;
            }
            // Pulling the trigger on an empty gun starts reloading.
            self.start_reload(config);
        }
        false
    }

    /// Fills the pouch from the locker's `stock`.
    pub fn refill(&mut self, stock: &mut u32, config: &WeaponsConfig) {
        let take = config.pouch_size.saturating_sub(self.pouch).min(*stock);
        self.pouch += take;
        *stock -= take;
    }
}

/// The ammunition locker (sim state).
#[derive(Debug, Clone, Copy, Default, PartialEq, Reflect)]
pub struct AmmoLocker {
    pub stock: u32,
}

/// How far the aim drifts from where the player looks, radians (yaw,
/// pitch): with the deck's roll and pitch (radians), and a slow wobble of the
/// hands at `time` seconds, all scaled by `comfort` (0 to 1).
pub fn aim_drift(
    config: &WeaponConfig,
    roll: f32,
    pitch: f32,
    time: f64,
    comfort: f32,
) -> (f32, f32) {
    let tau = std::f64::consts::TAU;
    let hands = config.hand_sway_degrees.to_radians();
    let phase = time * f64::from(config.hand_sway_hz) * tau;
    let wobble_yaw = phase.sin() as f32 * hands;
    let wobble_pitch = (phase * 0.7 + 1.3).sin() as f32 * hands * 0.6;
    let c = comfort.clamp(0.0, 1.0);
    (
        (roll * config.deck_sway + wobble_yaw) * c,
        (pitch * config.deck_sway + wobble_pitch) * c,
    )
}

/// The ship-space direction for a yaw (turning left from the bow) and pitch
/// (looking up).
pub fn direction(yaw: f32, pitch: f32) -> Vec3 {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    Vec3::new(-sy * cp, sp, -cy * cp)
}

/// Where along the ray (`from`, unit `dir`) it first enters `b`, if it does.
pub fn ray_box(from: Vec3, dir: Vec3, b: &Box3) -> Option<f32> {
    let mut near = 0.0f32;
    let mut far = f32::INFINITY;
    for axis in 0..3 {
        let (o, d, lo, hi) = (from[axis], dir[axis], b.min[axis], b.max[axis]);
        if d.abs() < 1e-8 {
            if o < lo || o > hi {
                return None;
            }
            continue;
        }
        let (mut t0, mut t1) = ((lo - o) / d, (hi - o) / d);
        if t0 > t1 {
            std::mem::swap(&mut t0, &mut t1);
        }
        near = near.max(t0);
        far = far.min(t1);
        if near > far {
            return None;
        }
    }
    Some(near)
}

/// Where along the ray it first meets an upright capsule standing at
/// `feet`, `height` tall with `radius`, if it does.
pub fn ray_capsule(from: Vec3, dir: Vec3, feet: Vec3, height: f32, radius: f32) -> Option<f32> {
    // Sample the capsule's axis as a stack of spheres: plenty for a
    // skeleton-sized target, and simple to get right.
    let steps = ((height - 2.0 * radius).max(0.0) / (radius * 0.5))
        .ceil()
        .max(1.0) as usize;
    let mut best: Option<f32> = None;
    for i in 0..=steps {
        let y = radius + (height - 2.0 * radius).max(0.0) * i as f32 / steps as f32;
        let center = feet + Vec3::Y * y;
        let oc = from - center;
        let b = oc.dot(dir);
        let c = oc.length_squared() - radius * radius;
        let disc = b * b - c;
        if disc < 0.0 {
            continue;
        }
        let t = -b - disc.sqrt();
        let t = if t < 0.0 { -b + disc.sqrt() } else { t };
        if t >= 0.0 && best.is_none_or(|bt| t < bt) {
            best = Some(t);
        }
    }
    best
}

/// A skeleton as a target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub entity: Entity,
    pub feet: Vec3,
}

/// Fires from `eye` toward `aim` (yaw, pitch) plus a random spread: the first
/// target the shot meets before any of the ship's `solids` and within range.
pub fn shoot(
    weapon: &WeaponConfig,
    config: &WeaponsConfig,
    eye: Vec3,
    (yaw, pitch): (f32, f32),
    solids: &[Box3],
    targets: &[Target],
    rng: &mut SimRng,
) -> Option<Entity> {
    let spread = weapon.spread_degrees.to_radians();
    let dir = direction(
        yaw + rng.range(-1.0, 1.0) * spread,
        pitch + rng.range(-1.0, 1.0) * spread,
    );
    let wall = solids
        .iter()
        .filter_map(|b| ray_box(eye, dir, b))
        .fold(weapon.range, f32::min);
    targets
        .iter()
        .filter_map(|t| {
            ray_capsule(
                eye,
                dir,
                t.feet,
                config.skeleton_height,
                config.skeleton_radius,
            )
            .map(|d| (d, t.entity))
        })
        .filter(|&(d, _)| d <= wall)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, e)| e)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(arms: &mut Arms, config: &WeaponsConfig, input: ArmsInput) -> bool {
        let fired = arms.step(input, config, 1.0 / 60.0);
        arms.step(ArmsInput::default(), config, 1.0 / 60.0);
        fired
    }

    fn wait(arms: &mut Arms, config: &WeaponsConfig, seconds: f32) {
        for _ in 0..(seconds * 60.0).ceil() as usize {
            arms.step(ArmsInput::default(), config, 1.0 / 60.0);
        }
    }

    const FIRE: ArmsInput = ArmsInput {
        fire: true,
        reload: false,
        switch: false,
        holster: false,
    };

    #[test]
    fn fire_reload_and_switch() {
        let config = WeaponsConfig::default();
        let mut arms = Arms::at_dusk(&config);
        // Hands free at dusk: the trigger brings the flintlock out.
        assert!(arms.hands_free());
        assert!(!press(&mut arms, &config, FIRE));
        assert!(arms.drawn);
        wait(&mut arms, &config, config.flintlock.raise_seconds);
        assert!(press(&mut arms, &config, FIRE), "loaded at dusk");
        // Holding the trigger fires once.
        assert!(!arms.step(FIRE, &config, 0.1) && !arms.step(FIRE, &config, 0.1));
        arms.step(ArmsInput::default(), &config, 0.1);
        // The trigger on an empty gun starts the reload; a shot leaves the
        // pouch when it is done.
        assert!(!press(&mut arms, &config, FIRE));
        assert!(arms.reloading);
        wait(&mut arms, &config, config.flintlock.reload_seconds);
        assert!(arms.ready());
        assert_eq!(arms.pouch, config.pouch_at_dusk - 1);
        // Switching: the musket is still loaded, once it is up.
        let switch = ArmsInput {
            switch: true,
            ..ArmsInput::default()
        };
        press(&mut arms, &config, switch);
        assert_eq!(arms.held, WeaponKind::Musket);
        assert!(!press(&mut arms, &config, FIRE), "still raising it");
        wait(&mut arms, &config, config.musket.raise_seconds);
        assert!(press(&mut arms, &config, FIRE));
        assert_eq!(arms.shots, 2);
        // Switching away mid-reload keeps the shot in the pouch.
        let reload = ArmsInput {
            reload: true,
            ..ArmsInput::default()
        };
        press(&mut arms, &config, reload);
        assert!(arms.reloading);
        press(&mut arms, &config, switch);
        assert!(!arms.reloading && !arms.musket_loaded);
        assert_eq!(arms.pouch, config.pouch_at_dusk - 1);
        // Putting it away frees the hands; drawing brings back the same one.
        let holster = ArmsInput {
            holster: true,
            ..ArmsInput::default()
        };
        press(&mut arms, &config, holster);
        assert!(arms.hands_free());
        assert!(!press(&mut arms, &config, FIRE) || arms.drawn);
        press(&mut arms, &config, holster);
        press(&mut arms, &config, holster);
        assert!(arms.drawn);
        assert_eq!(arms.held, WeaponKind::Flintlock);
    }

    #[test]
    fn the_locker_fills_the_pouch_until_it_runs_out() {
        let config = WeaponsConfig::default();
        let mut arms = Arms {
            pouch: 1,
            ..Arms::at_dusk(&config)
        };
        let mut stock = 7;
        arms.refill(&mut stock, &config);
        assert_eq!((arms.pouch, stock), (6, 2));
        arms.pouch = 0;
        arms.refill(&mut stock, &config);
        assert_eq!((arms.pouch, stock), (2, 0));
    }

    #[test]
    fn rays_hit_boxes_and_capsules() {
        let b = Box3::new(Vec3::new(1.0, -1.0, -1.0), Vec3::new(2.0, 1.0, 1.0));
        assert_eq!(ray_box(Vec3::ZERO, Vec3::X, &b), Some(1.0));
        assert_eq!(ray_box(Vec3::ZERO, -Vec3::X, &b), None);
        assert_eq!(ray_box(Vec3::new(0.0, 5.0, 0.0), Vec3::X, &b), None);
        let t = ray_capsule(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::X,
            Vec3::new(5.0, 0.0, 0.0),
            1.8,
            0.3,
        )
        .unwrap();
        assert!((t - 4.7).abs() < 0.01, "{t}");
        assert!(
            ray_capsule(
                Vec3::new(0.0, 2.5, 0.0),
                Vec3::X,
                Vec3::new(5.0, 0.0, 0.0),
                1.8,
                0.3
            )
            .is_none()
        );
        // Yaw 0 faces the bow (-Z); a quarter turn left faces port (-X).
        assert!((direction(0.0, 0.0) - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-6);
        assert!(
            (direction(std::f32::consts::FRAC_PI_2, 0.0) - Vec3::new(-1.0, 0.0, 0.0)).length()
                < 1e-6
        );
    }

    #[test]
    fn walls_stop_shots_and_range_is_limited() {
        let config = WeaponsConfig::default();
        let mut weapon = config.flintlock.clone();
        weapon.spread_degrees = 0.0;
        let target = Target {
            entity: Entity::from_raw(7, 0),
            feet: Vec3::new(0.0, 0.0, -8.0),
        };
        let eye = Vec3::new(0.0, 1.5, 0.0);
        let mut rng = SimRng::new(1);
        let hit = shoot(&weapon, &config, eye, (0.0, 0.0), &[], &[target], &mut rng);
        assert_eq!(hit, Some(target.entity));
        let wall = Box3::new(Vec3::new(-1.0, 0.0, -5.0), Vec3::new(1.0, 3.0, -4.8));
        assert_eq!(
            shoot(
                &weapon,
                &config,
                eye,
                (0.0, 0.0),
                &[wall],
                &[target],
                &mut rng
            ),
            None
        );
        weapon.range = 5.0;
        assert_eq!(
            shoot(&weapon, &config, eye, (0.0, 0.0), &[], &[target], &mut rng),
            None
        );
    }

    #[test]
    fn aim_drifts_with_the_deck_unless_comfort_is_off() {
        let config = WeaponConfig::default();
        let roll = 5f32.to_radians();
        let (yaw, _) = aim_drift(&config, roll, 0.0, 0.0, 1.0);
        assert!((yaw - roll * config.deck_sway).abs() < 1e-6);
        assert_eq!(aim_drift(&config, roll, 0.1, 3.0, 0.0), (0.0, 0.0));
    }
}
