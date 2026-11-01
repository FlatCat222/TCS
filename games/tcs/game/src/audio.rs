//! The ship's sounds (D-074): waves against the hull, creaking timbers, and
//! footsteps, all placeholders. Presentation only: they are derived from sim
//! state after each tick, and the sim never knows about sound. Randomness
//! here (which recording, small pitch changes) is the client's own, not the
//! sim's seeded RNG.
//!
//! Every number is in `config/audio.ron` (CLAUDE.md rule 7).

use std::path::Path;

use engine_assets::Assets;
use engine_audio::{AudioSnapshot, Sound, SoundEvent};
use engine_core::Handle;
use engine_core::math::Vec3;
use serde::{Deserialize, Serialize};
use tcs_sim::cameras::Power;
use tcs_sim::health::Health;
use tcs_sim::interact::{Job, PlayerWork};
use tcs_sim::jerry::{JerryMood, JerryPhase};
use tcs_sim::ship::ShipMotion;
use tcs_sim::weapons::{Arms, WeaponKind};
use tcs_sim::{CameraFeed, VoyageStatus};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AudioConfig {
    pub waves: WavesConfig,
    pub creaks: CreaksConfig,
    pub footsteps: FootstepsConfig,
    pub voyage: VoyageSoundsConfig,
    pub weapons: WeaponSoundsConfig,
    pub cameras: CameraSoundsConfig,
    pub jerry: JerrySoundsConfig,
}

/// Jerry (D-097): a roar when his glow shows and again when he roars at the
/// ship, a louder one as he comes in, wingbeats while he is about, and his
/// fire breath. All but the breath are quieter the farther off he is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct JerrySoundsConfig {
    pub roar: Cue,
    /// Coming in to breathe fire (heard at full volume).
    pub attack_roar: Cue,
    /// One wingbeat every `wings_every_seconds` while he is about.
    pub wings: Cue,
    pub wings_every_seconds: f32,
    pub breath: Cue,
    /// Distance falloff: full volume at `near_distance` meters or closer,
    /// `far_share` of it at `far_distance` or farther, in between a blend.
    pub near_distance: f32,
    pub far_distance: f32,
    pub far_share: f32,
}

impl Default for JerrySoundsConfig {
    fn default() -> Self {
        Self {
            roar: Cue::default(),
            attack_roar: Cue::default(),
            wings: Cue::default(),
            wings_every_seconds: 2.5,
            breath: Cue::default(),
            near_distance: 40.0,
            far_distance: 1000.0,
            far_share: 0.15,
        }
    }
}

impl JerrySoundsConfig {
    /// How loud he is at `distance` meters, 0 to 1.
    pub fn loudness(&self, distance: f32) -> f32 {
        let span = (self.far_distance - self.near_distance).max(1.0);
        let near = ((self.far_distance - distance) / span).clamp(0.0, 1.0);
        self.far_share + (1.0 - self.far_share) * near
    }
}

/// What the sounds need to know about Jerry after a tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JerryHeard {
    pub phase: JerryPhase,
    pub mood: JerryMood,
    pub distance: f32,
    pub visits: u32,
    pub breaths: u32,
}

/// The cameras (D-089): the system booting, static on each new picture, a
/// hiss while watching (louder as the battery dies), NO SIGNAL, powering
/// down, and a buzz while the electrics are damaged until repaired.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CameraSoundsConfig {
    pub boot: Cue,
    pub flip: Cue,
    pub hiss: Cue,
    /// The hiss's volume with the battery empty (it is `hiss.volume` above
    /// the low share), and how often it repeats.
    pub hiss_loudest: f32,
    pub hiss_every_seconds: f32,
    pub no_signal: Cue,
    pub power_down: Cue,
    pub buzz: Cue,
    pub buzz_every_seconds: f32,
    pub repaired: Cue,
}

/// The player's weapons (D-079): shots, a skeleton hit, the reload done,
/// and switching weapons.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WeaponSoundsConfig {
    pub flintlock_shot: Cue,
    pub musket_shot: Cue,
    pub hit: Cue,
    pub reloaded: Cue,
    pub switch: Cue,
}

/// Waves breaking against the hull, more often and louder in rough seas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WavesConfig {
    /// Sound files in the assets folder; one is picked at random each time.
    pub files: Vec<String>,
    /// How often and how loud, per sea state (by name). A sea state not
    /// listed has no wave sounds.
    pub sea_states: Vec<WaveRate>,
    /// Playback speed picked between these (pitch variety).
    pub rate: (f32, f32),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaveRate {
    pub sea_state: String,
    /// Seconds between waves, picked between these.
    pub interval: (f32, f32),
    /// Amplitude factor, 0 to 1.
    pub volume: f32,
}

/// Timbers creaking when the ship turns at the end of a roll or pitch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CreaksConfig {
    pub files: Vec<String>,
    /// No creak for turns at smaller tilts than this, in degrees.
    pub min_tilt_degrees: f32,
    /// Turns at this tilt or more creak at full volume.
    pub full_tilt_degrees: f32,
    /// Volume at the smallest and the full tilt.
    pub volume: (f32, f32),
    pub rate: (f32, f32),
    /// At least this many seconds between creaks.
    pub min_gap_seconds: f32,
}

/// Footsteps on the deck (one per step length walked) and on ladders.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FootstepsConfig {
    pub files: Vec<String>,
    /// Meters walked per footstep at walking speed and at running speed;
    /// in between, it blends. Longer steps are a slower rhythm.
    pub walk_step: f32,
    pub run_step: f32,
    /// Volume at walking and at running speed (blended in between).
    pub walk_volume: f32,
    pub run_volume: f32,
    /// Meters climbed per ladder step sound.
    pub ladder_rung: f32,
    pub ladder_volume: f32,
    pub rate: (f32, f32),
}

impl Default for WavesConfig {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            sea_states: Vec::new(),
            rate: (0.9, 1.1),
        }
    }
}

impl Default for CreaksConfig {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            min_tilt_degrees: 1.5,
            full_tilt_degrees: 8.0,
            volume: (0.15, 0.6),
            rate: (0.85, 1.1),
            min_gap_seconds: 1.5,
        }
    }
}

impl Default for FootstepsConfig {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            walk_step: 0.83,
            run_step: 0.94,
            walk_volume: 0.2,
            run_volume: 0.3,
            ladder_rung: 0.4,
            ladder_volume: 0.18,
            rate: (0.92, 1.08),
        }
    }
}

/// One sound for one moment: a file, its volume, and a playback-speed range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub file: String,
    pub volume: f32,
    pub rate: (f32, f32),
}

impl Default for Cue {
    fn default() -> Self {
        Self {
            file: String::new(),
            volume: 0.5,
            rate: (1.0, 1.0),
        }
    }
}

/// The voyage's sounds (D-076): the hourly bell, the boiler, and the jobs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct VoyageSoundsConfig {
    /// The ship's bell, once every in-game hour (GDD 5.3).
    pub bell: Cue,
    /// A hiss that repeats while the boiler has a problem, so the player
    /// hears it anywhere on the ship. Its `volume` is at the start of the
    /// problem; it grows to `warning_loudest` at the red line.
    pub boiler_warning: Cue,
    pub warning_loudest: f32,
    pub warning_every_seconds: f32,
    /// The safety valve venting at the red line.
    pub vent: Cue,
    /// Jobs done.
    pub calibrate: Cue,
    pub fix: Cue,
    pub tighten: Cue,
    /// A loose crate breaking.
    pub crate_break: Cue,
    /// While holding interact on a job: one of these repeats every
    /// `working_every_seconds` (a click, a ratchet, a creak).
    pub working_calibrate: Cue,
    pub working_valve: Cue,
    pub working_tighten: Cue,
    pub working_every_seconds: f32,
    /// Skeletons (D-079): a splash as one comes up out of the sea, drips
    /// every `drip_every_seconds` while any is climbing the hull, and a
    /// knock every `knock_every_seconds` while any is hitting a crate.
    pub skeleton_splash: Cue,
    pub skeleton_drip: Cue,
    pub drip_every_seconds: f32,
    pub skeleton_knock: Cue,
    pub knock_every_seconds: f32,
    /// A skeleton winding up a swing (warning: step back), and a hit
    /// landing on the player.
    pub skeleton_swing: Cue,
    pub player_hit: Cue,
    /// The light switch flipped either way.
    pub light_switch: Cue,
}

/// The loaded sound for each voyage cue.
#[derive(Default)]
struct VoyageCues {
    bell: Option<Handle<Sound>>,
    warning: Option<Handle<Sound>>,
    vent: Option<Handle<Sound>>,
    calibrate: Option<Handle<Sound>>,
    fix: Option<Handle<Sound>>,
    tighten: Option<Handle<Sound>>,
    crate_break: Option<Handle<Sound>>,
    working_calibrate: Option<Handle<Sound>>,
    working_valve: Option<Handle<Sound>>,
    working_tighten: Option<Handle<Sound>>,
    skeleton_splash: Option<Handle<Sound>>,
    skeleton_drip: Option<Handle<Sound>>,
    skeleton_knock: Option<Handle<Sound>>,
    skeleton_swing: Option<Handle<Sound>>,
    player_hit: Option<Handle<Sound>>,
    flintlock_shot: Option<Handle<Sound>>,
    musket_shot: Option<Handle<Sound>>,
    hit: Option<Handle<Sound>>,
    reloaded: Option<Handle<Sound>>,
    switch: Option<Handle<Sound>>,
    camera_boot: Option<Handle<Sound>>,
    camera_flip: Option<Handle<Sound>>,
    camera_hiss: Option<Handle<Sound>>,
    no_signal: Option<Handle<Sound>>,
    power_down: Option<Handle<Sound>>,
    buzz: Option<Handle<Sound>>,
    repaired: Option<Handle<Sound>>,
    light_switch: Option<Handle<Sound>>,
    roar: Option<Handle<Sound>>,
    attack_roar: Option<Handle<Sound>>,
    wings: Option<Handle<Sound>>,
    breath: Option<Handle<Sound>>,
}

/// What the ship sounds react to after one sim tick.
pub struct ShipSounds<'a> {
    pub sea_state: &'a str,
    pub motion: ShipMotion,
    /// Ship-space velocity of the player, m/s.
    pub velocity: Vec3,
    pub on_ladder: bool,
    /// Standing on something (not falling).
    pub grounded: bool,
    /// The player's walking and running speeds (m/s), from the sim.
    pub walk_speed: f32,
    pub run_speed: f32,
    /// The voyage after this tick, and the boiler's normal pressure.
    pub voyage: VoyageStatus,
    pub normal_pressure: f32,
    /// The job the player faces, if any (working sounds while held).
    pub work: Option<PlayerWork>,
    /// The player's weapons after this tick.
    pub arms: Option<Arms>,
    /// The player's health after this tick.
    pub health: Option<Health>,
    /// The camera feed the player is watching, if any.
    pub feed: Option<CameraFeed>,
    /// Jerry after this tick (none if the sim has no Jerry).
    pub jerry: Option<JerryHeard>,
}

pub struct ShipAudio {
    config: AudioConfig,
    sounds: Assets<Sound>,
    waves: Vec<Handle<Sound>>,
    creaks: Vec<Handle<Sound>>,
    steps: Vec<Handle<Sound>>,
    rng: ClientRng,
    /// Seconds until the next wave sound.
    next_wave: f32,
    since_creak: f32,
    previous_rates: Option<(f32, f32)>,
    /// Meters walked since the last footstep on deck.
    walked: f32,
    /// Meters climbed since the last ladder step.
    climbed: f32,
    last_step: usize,
    cues: VoyageCues,
    /// The voyage last tick (bell, jobs done, breaks are changes).
    previous: Option<VoyageStatus>,
    /// The player's weapons last tick (shots, hits, reloads are changes).
    previous_arms: Option<Arms>,
    /// Hits the player had taken as of last tick.
    previous_hits: Option<u32>,
    /// Seconds until the next boiler warning hiss.
    warning_in: f32,
    /// Seconds until the next working sound.
    working_in: f32,
    /// Seconds until the next skeleton drip and knock.
    drip_in: f32,
    knock_in: f32,
    /// The feed last tick (booting, flips, NO SIGNAL are changes), and
    /// seconds until the next hiss and buzz.
    previous_feed: Option<CameraFeed>,
    hiss_in: f32,
    buzz_in: f32,
    /// Jerry last tick, and seconds until his next wingbeat.
    previous_jerry: Option<JerryHeard>,
    wings_in: f32,
    /// Sounds started so far, for the inspector.
    played: u64,
    /// Sounds started since the last frame.
    pending: Vec<SoundEvent>,
}

impl ShipAudio {
    /// Loads the sounds named in `config` from `assets_dir`. A missing or
    /// broken file is logged and left out; the game still runs.
    pub fn new(config: AudioConfig, assets_dir: Option<&Path>, seed: u64) -> Self {
        let mut sounds = Assets::new();
        let mut load = |files: &[String]| -> Vec<Handle<Sound>> {
            let Some(dir) = assets_dir else {
                return Vec::new();
            };
            files
                .iter()
                .filter_map(|f| match Sound::load(&dir.join(f)) {
                    Ok(sound) => Some(sounds.insert(sound)),
                    Err(e) => {
                        tracing::warn!("sound {f}: {e}");
                        None
                    }
                })
                .collect()
        };
        let waves = load(&config.waves.files);
        let creaks = load(&config.creaks.files);
        let steps = load(&config.footsteps.files);
        let mut one = |cue: &Cue| -> Option<Handle<Sound>> {
            if cue.file.is_empty() {
                return None;
            }
            load(std::slice::from_ref(&cue.file)).into_iter().next()
        };
        let v = &config.voyage;
        let cues = VoyageCues {
            bell: one(&v.bell),
            warning: one(&v.boiler_warning),
            vent: one(&v.vent),
            calibrate: one(&v.calibrate),
            fix: one(&v.fix),
            tighten: one(&v.tighten),
            crate_break: one(&v.crate_break),
            working_calibrate: one(&v.working_calibrate),
            working_valve: one(&v.working_valve),
            working_tighten: one(&v.working_tighten),
            skeleton_splash: one(&v.skeleton_splash),
            skeleton_drip: one(&v.skeleton_drip),
            skeleton_knock: one(&v.skeleton_knock),
            skeleton_swing: one(&v.skeleton_swing),
            player_hit: one(&v.player_hit),
            flintlock_shot: one(&config.weapons.flintlock_shot),
            musket_shot: one(&config.weapons.musket_shot),
            hit: one(&config.weapons.hit),
            reloaded: one(&config.weapons.reloaded),
            switch: one(&config.weapons.switch),
            camera_boot: one(&config.cameras.boot),
            camera_flip: one(&config.cameras.flip),
            camera_hiss: one(&config.cameras.hiss),
            no_signal: one(&config.cameras.no_signal),
            power_down: one(&config.cameras.power_down),
            buzz: one(&config.cameras.buzz),
            repaired: one(&config.cameras.repaired),
            light_switch: one(&v.light_switch),
            roar: one(&config.jerry.roar),
            attack_roar: one(&config.jerry.attack_roar),
            wings: one(&config.jerry.wings),
            breath: one(&config.jerry.breath),
        };
        if assets_dir.is_none() {
            tracing::warn!("no assets folder found: the ship is silent");
        }
        let bytes: usize = sounds.iter().map(|(_, s)| s.byte_size()).sum();
        tracing::info!(
            sounds = sounds.len(),
            kib = bytes / 1024,
            "ship sounds loaded"
        );
        Self {
            config,
            sounds,
            waves,
            creaks,
            steps,
            rng: ClientRng::new(seed),
            next_wave: 0.5,
            since_creak: 0.0,
            previous_rates: None,
            climbed: 0.0,
            walked: 0.0,
            last_step: 0,
            played: 0,
            cues,
            previous: None,
            previous_arms: None,
            previous_hits: None,
            warning_in: 0.0,
            working_in: 0.0,
            drip_in: 0.0,
            knock_in: 0.0,
            previous_feed: None,
            hiss_in: 0.0,
            buzz_in: 0.0,
            previous_jerry: None,
            wings_in: 0.0,
            pending: Vec::new(),
        }
    }

    /// How many sounds have started since the game began.
    pub fn played(&self) -> u64 {
        self.played
    }

    pub fn sounds(&self) -> &Assets<Sound> {
        &self.sounds
    }

    /// Reacts to one sim tick of `dt` seconds.
    pub fn tick(&mut self, now: &ShipSounds<'_>, dt: f32) {
        self.waves(now.sea_state, dt);
        self.creaks(&now.motion, dt);
        self.footsteps(now, dt);
        self.voyage(now, dt);
        self.working(now.work, dt);
        self.weapons(now.arms);
        self.cameras(now, dt);
        self.jerry(now.jerry, now.voyage.arrived, dt);
        let hits = now.health.map(|h| h.hits_taken);
        if let (Some(now), Some(before)) = (hits, std::mem::replace(&mut self.previous_hits, hits))
            && now > before
        {
            let c = self.config.voyage.player_hit.clone();
            self.cue(self.cues.player_hit, &c, c.volume);
        }
    }

    /// The weapons' sounds, from what changed since last tick.
    fn weapons(&mut self, arms: Option<Arms>) {
        let (Some(now), Some(before)) = (arms, std::mem::replace(&mut self.previous_arms, arms))
        else {
            return;
        };
        let c = self.config.weapons.clone();
        if now.shots > before.shots {
            let (sound, cue) = match now.held {
                WeaponKind::Flintlock => (self.cues.flintlock_shot, &c.flintlock_shot),
                WeaponKind::Musket => (self.cues.musket_shot, &c.musket_shot),
            };
            self.cue(sound, cue, cue.volume);
        }
        if now.hits > before.hits {
            self.cue(self.cues.hit, &c.hit, c.hit.volume);
        }
        if now.loaded() && !before.loaded() && now.held == before.held {
            self.cue(self.cues.reloaded, &c.reloaded, c.reloaded.volume);
        }
        // Switching weapons, drawing one, or putting it away.
        if now.held != before.held || now.drawn != before.drawn {
            self.cue(self.cues.switch, &c.switch, c.switch.volume);
        }
    }

    /// The cameras' sounds (D-089), from what changed since last tick: the
    /// system booting, static on each new picture, NO SIGNAL, powering down,
    /// a hiss while watching, and the buzz of damaged electrics.
    fn cameras(&mut self, now: &ShipSounds<'_>, dt: f32) {
        let c = self.config.cameras.clone();
        let feed = now.feed;
        let before = std::mem::replace(&mut self.previous_feed, feed);
        let power = |f: Option<CameraFeed>| f.map(|f| f.power);
        match (power(before), power(feed)) {
            (None, Some(Power::Booting)) => self.cue(self.cues.camera_boot, &c.boot, c.boot.volume),
            // The first picture, and every flip after.
            (Some(Power::Booting), Some(Power::On)) => {
                self.cue(self.cues.camera_flip, &c.flip, c.flip.volume);
            }
            (Some(Power::On), Some(Power::On))
                if before.map(|f| f.camera) != feed.map(|f| f.camera) =>
            {
                self.cue(self.cues.camera_flip, &c.flip, c.flip.volume);
            }
            (Some(Power::Booting | Power::On), Some(Power::NoSignal)) => {
                self.cue(self.cues.no_signal, &c.no_signal, c.no_signal.volume);
            }
            // Stepping away, a hit, or a flat battery (NO SIGNAL has made its
            // noise already).
            (Some(Power::Booting | Power::On), None) => {
                self.cue(self.cues.power_down, &c.power_down, c.power_down.volume);
            }
            _ => {}
        }
        // The feed's hiss, louder as the battery dies.
        let on = feed.is_some_and(|f| f.power == Power::On);
        if repeating(&mut self.hiss_in, on, c.hiss_every_seconds, dt) {
            let low = feed.map_or(0.0, |f| f.battery_noise.clamp(0.0, 1.0));
            let volume = c.hiss.volume + (c.hiss_loudest - c.hiss.volume) * low;
            self.cue(self.cues.camera_hiss, &c.hiss, volume);
        }
        // The damaged electrics buzz until repaired (not in port).
        let v = now.voyage;
        let buzzing = v.electrics_damaged && !v.arrived;
        if repeating(&mut self.buzz_in, buzzing, c.buzz_every_seconds, dt) {
            self.cue(self.cues.buzz, &c.buzz, c.buzz.volume);
        }
    }

    /// Jerry's sounds (D-097), from what changed since last tick: a roar when
    /// his glow shows and when he roars at the ship, a full roar as he comes
    /// in, the breath, and wingbeats while he is about; all but the breath
    /// fall off with distance. Nothing in port.
    fn jerry(&mut self, jerry: Option<JerryHeard>, arrived: bool, dt: f32) {
        let before = std::mem::replace(&mut self.previous_jerry, jerry);
        let c = self.config.jerry.clone();
        let Some(j) = jerry else {
            return;
        };
        let about = j.phase != JerryPhase::Gone && !arrived;
        let near = c.loudness(j.distance);
        if repeating(&mut self.wings_in, about, c.wings_every_seconds, dt) {
            self.cue(self.cues.wings, &c.wings, c.wings.volume * near);
        }
        let Some(b) = before else {
            return;
        };
        if j.visits > b.visits {
            self.cue(self.cues.roar, &c.roar, c.roar.volume * near);
        }
        if j.mood == JerryMood::Roaring
            && b.mood != JerryMood::Roaring
            && j.phase != JerryPhase::Leaving
        {
            self.cue(self.cues.roar, &c.roar, c.roar.volume * near);
        }
        if j.phase == JerryPhase::Attacking && b.phase != JerryPhase::Attacking {
            self.cue(self.cues.attack_roar, &c.attack_roar, c.attack_roar.volume);
        }
        if j.breaths > b.breaths {
            self.cue(self.cues.breath, &c.breath, c.breath.volume);
        }
    }

    /// The voyage's sounds, from what changed since last tick: the bell on
    /// the hour, the boiler (a warning while in trouble, the vent, the fix),
    /// and jobs done (D-076).
    fn voyage(&mut self, now: &ShipSounds<'_>, dt: f32) {
        let v = now.voyage;
        let Some(before) = self.previous.replace(v) else {
            return;
        };
        if v.progress < before.progress {
            // Sailing again from dusk: everything was reset, nothing was
            // fixed, tightened, or calibrated (D-078).
            return;
        }
        let c = self.config.voyage.clone();
        if v.hours_since_dusk.floor() > before.hours_since_dusk.floor() {
            self.cue(self.cues.bell, &c.bell, c.bell.volume);
        }
        // In port the boiler is no longer the player's problem.
        if v.boiler_fault && !v.arrived {
            self.warning_in -= dt;
            if self.warning_in <= 0.0 {
                self.warning_in = c.warning_every_seconds.max(0.5);
                // Louder as the pressure climbs toward the red line.
                let normal = now.normal_pressure;
                let t = ((v.boiler_pressure - normal) / (1.0 - normal).max(0.01)).clamp(0.0, 1.0);
                let volume =
                    c.boiler_warning.volume + (c.warning_loudest - c.boiler_warning.volume) * t;
                self.cue(self.cues.warning, &c.boiler_warning, volume);
            }
        } else {
            // The first hiss comes as soon as a problem starts.
            self.warning_in = 0.0;
        }
        if v.switches_on != before.switches_on {
            self.cue(
                self.cues.light_switch,
                &c.light_switch,
                c.light_switch.volume,
            );
        }
        if before.electrics_damaged && !v.electrics_damaged {
            let r = self.config.cameras.repaired.clone();
            self.cue(self.cues.repaired, &r, r.volume);
        }
        if v.boiler_vents > before.boiler_vents {
            self.cue(self.cues.vent, &c.vent, c.vent.volume);
        } else if before.boiler_fault && !v.boiler_fault {
            self.cue(self.cues.fix, &c.fix, c.fix.volume);
        }
        // Calibrating resets the error at once (drift only creeps).
        if v.compass_error_degrees.abs() + 0.05 < before.compass_error_degrees.abs() {
            self.cue(self.cues.calibrate, &c.calibrate, c.calibrate.volume);
        }
        if v.lashing_total > before.lashing_total + 0.01 {
            self.cue(self.cues.tighten, &c.tighten, c.tighten.volume);
        }
        if v.crates_intact < before.crates_intact {
            self.cue(self.cues.crate_break, &c.crate_break, c.crate_break.volume);
        }
        // Skeletons: up out of the sea, dripping up the hull, hitting crates.
        if v.skeletons_swinging > before.skeletons_swinging {
            self.cue(
                self.cues.skeleton_swing,
                &c.skeleton_swing,
                c.skeleton_swing.volume,
            );
        }
        if v.skeletons_spawned > before.skeletons_spawned {
            self.cue(
                self.cues.skeleton_splash,
                &c.skeleton_splash,
                c.skeleton_splash.volume,
            );
        }
        if repeating(
            &mut self.drip_in,
            v.skeletons_climbing > 0 && !v.arrived,
            c.drip_every_seconds,
            dt,
        ) {
            self.cue(
                self.cues.skeleton_drip,
                &c.skeleton_drip,
                c.skeleton_drip.volume,
            );
        }
        if repeating(
            &mut self.knock_in,
            v.skeletons_smashing > 0 && !v.arrived,
            c.knock_every_seconds,
            dt,
        ) {
            self.cue(
                self.cues.skeleton_knock,
                &c.skeleton_knock,
                c.skeleton_knock.volume,
            );
        }
    }

    /// While the player holds interact on a job, its working sound repeats
    /// (the first one right away).
    fn working(&mut self, work: Option<PlayerWork>, dt: f32) {
        let Some(work) = work.filter(|w| w.holding) else {
            self.working_in = 0.0;
            return;
        };
        self.working_in -= dt;
        if self.working_in > 0.0 {
            return;
        }
        let c = &self.config.voyage;
        self.working_in = c.working_every_seconds.max(0.05);
        let (sound, cue) = match work.job {
            Job::Calibrate => (self.cues.working_calibrate, c.working_calibrate.clone()),
            // (The electrics reuse the valve's ratchet for now.)
            Job::TurnValve | Job::RepairElectrics => {
                (self.cues.working_valve, c.working_valve.clone())
            }
            Job::Tighten => (self.cues.working_tighten, c.working_tighten.clone()),
            // (The locker and the camera console reuse the COMPASS click for
            // now.)
            Job::TakeShot | Job::StartCameras => {
                (self.cues.working_calibrate, c.working_calibrate.clone())
            }
            // A switch is pressed, never held.
            Job::LightsOff { .. } | Job::LightsOn { .. } => return,
        };
        self.cue(sound, &cue, cue.volume);
    }

    fn cue(&mut self, sound: Option<Handle<Sound>>, cue: &Cue, volume: f32) {
        if let Some(sound) = sound {
            let rate = self.rng.range(cue.rate);
            self.play(sound, volume, rate);
        }
    }

    /// Moves this frame's sounds into `snapshot`.
    pub fn drain_into(&mut self, snapshot: &mut AudioSnapshot) {
        snapshot.events.append(&mut self.pending);
    }

    fn waves(&mut self, sea_state: &str, dt: f32) {
        let config = &self.config.waves;
        let Some(rate) = config.sea_states.iter().find(|s| s.sea_state == sea_state) else {
            return;
        };
        self.next_wave -= dt;
        if self.next_wave > 0.0 {
            return;
        }
        self.next_wave = self.rng.range(rate.interval);
        let (volume, speed) = (rate.volume, self.rng.range(config.rate));
        if let Some(sound) = self.rng.pick(&self.waves) {
            self.play(sound, volume, speed);
        }
    }

    /// A creak when roll or pitch turns around far enough from level.
    fn creaks(&mut self, motion: &ShipMotion, dt: f32) {
        self.since_creak += dt;
        let rates = (motion.roll_rate, motion.pitch_rate);
        let Some(previous) = self.previous_rates.replace(rates) else {
            return;
        };
        let turned = |before: f32, now: f32| before * now < 0.0;
        let mut tilt: f32 = 0.0;
        if turned(previous.0, rates.0) {
            tilt = tilt.max(motion.roll.abs());
        }
        if turned(previous.1, rates.1) {
            tilt = tilt.max(motion.pitch.abs());
        }
        let c = &self.config.creaks;
        let tilt = tilt.to_degrees();
        if tilt < c.min_tilt_degrees || self.since_creak < c.min_gap_seconds {
            return;
        }
        let span = (c.full_tilt_degrees - c.min_tilt_degrees).max(0.01);
        let t = ((tilt - c.min_tilt_degrees) / span).clamp(0.0, 1.0);
        let volume = c.volume.0 + (c.volume.1 - c.volume.0) * t;
        let speed = self.rng.range(c.rate);
        if let Some(sound) = self.rng.pick(&self.creaks) {
            self.since_creak = 0.0;
            self.play(sound, volume, speed);
        }
    }

    fn footsteps(&mut self, now: &ShipSounds<'_>, dt: f32) {
        let c = &self.config.footsteps;
        let volume = if now.on_ladder {
            self.climbed += now.velocity.y.abs() * dt;
            let rung = c.ladder_rung.max(0.05);
            if self.climbed < rung {
                return;
            }
            // Keep the overshoot, so steps follow distance, not ticks.
            self.climbed -= rung;
            c.ladder_volume
        } else {
            self.climbed = 0.0;
            let speed = (now.velocity.x * now.velocity.x + now.velocity.z * now.velocity.z).sqrt();
            if !now.grounded || speed < 0.1 {
                // Standing or falling: the next step comes half a step after
                // moving again.
                self.walked = c.walk_step * 0.5;
                return;
            }
            // 0 at walking speed, 1 at running speed.
            let run = ((speed - now.walk_speed) / (now.run_speed - now.walk_speed).max(0.01))
                .clamp(0.0, 1.0);
            let step = (c.walk_step + (c.run_step - c.walk_step) * run).max(0.05);
            self.walked += speed * dt;
            if self.walked < step {
                return;
            }
            // Keep the overshoot, so steps follow distance, not ticks.
            self.walked -= step;
            c.walk_volume + (c.run_volume - c.walk_volume) * run
        };
        let speed = self.rng.range(c.rate);
        if self.steps.is_empty() {
            return;
        }
        // Never the same recording twice in a row.
        let mut i = self.rng.index(self.steps.len());
        if self.steps.len() > 1 && i == self.last_step {
            i = (i + 1) % self.steps.len();
        }
        self.last_step = i;
        self.play(self.steps[i], volume, speed);
    }

    fn play(&mut self, sound: Handle<Sound>, volume: f32, rate: f32) {
        self.played += 1;
        self.pending.push(SoundEvent {
            sound,
            volume,
            rate,
        });
    }
}

/// A tiny xorshift generator for presentation-only randomness.
struct ClientRng(u64);

impl ClientRng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    /// Uniform in 0..1.
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 40) as f32 / (1u64 << 24) as f32
    }

    fn range(&mut self, (lo, hi): (f32, f32)) -> f32 {
        lo + (hi - lo) * self.next()
    }

    fn index(&mut self, len: usize) -> usize {
        ((self.next() * len as f32) as usize).min(len.saturating_sub(1))
    }

    fn pick(&mut self, from: &[Handle<Sound>]) -> Option<Handle<Sound>> {
        (!from.is_empty()).then(|| from[self.index(from.len())])
    }
}

/// A sound repeating every `every` seconds while `on` (the first one right
/// away): true when it is due this tick.
fn repeating(left: &mut f32, on: bool, every: f32, dt: f32) -> bool {
    if !on {
        *left = 0.0;
        return false;
    }
    *left -= dt;
    if *left <= 0.0 {
        *left = every.max(0.1);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcs_sim::weapons::WeaponsConfig;

    fn audio() -> ShipAudio {
        let config: AudioConfig = engine_core::config::load_ron(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config/audio.ron"),
        )
        .unwrap();
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets");
        ShipAudio::new(config, Some(&assets), 7)
    }

    fn calm_deck<'a>() -> ShipSounds<'a> {
        ShipSounds {
            sea_state: "Calm",
            motion: ShipMotion::default(),
            velocity: Vec3::ZERO,
            on_ladder: false,
            grounded: true,
            walk_speed: 3.0,
            run_speed: 5.5,
            voyage: VoyageStatus::default(),
            normal_pressure: 0.5,
            work: None,
            arms: None,
            health: None,
            feed: None,
            jerry: None,
        }
    }

    fn count(audio: &mut ShipAudio) -> usize {
        let mut snapshot = AudioSnapshot::default();
        audio.drain_into(&mut snapshot);
        snapshot.events.len()
    }

    /// The volumes of `sound` played since the last drain (others dropped).
    fn volumes(audio: &mut ShipAudio, sound: Option<Handle<Sound>>) -> Vec<f32> {
        let mut snapshot = AudioSnapshot::default();
        audio.drain_into(&mut snapshot);
        snapshot
            .events
            .iter()
            .filter(|e| Some(e.sound) == sound)
            .map(|e| e.volume)
            .collect()
    }

    #[test]
    fn the_cameras_boot_flip_hiss_cut_out_power_down_and_buzz() {
        use tcs_sim::cameras::Power;
        let feed = |power, camera, battery_noise| {
            Some(CameraFeed {
                power,
                boot_fraction: 0.0,
                camera,
                position: Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
                charge: 1.0,
                flip_noise: 0.0,
                battery_noise,
            })
        };
        let mut a = audio();
        let cues = (
            a.cues.camera_boot,
            a.cues.camera_flip,
            a.cues.camera_hiss,
            a.cues.no_signal,
            a.cues.power_down,
            a.cues.buzz,
            a.cues.repaired,
        );
        let (boot, flip, hiss, no_signal, power_down, buzz, repaired) = cues;
        assert!(cues_loaded(&[
            boot, flip, hiss, no_signal, power_down, buzz, repaired
        ]));
        let dt = 1.0 / 60.0;
        let mut now = calm_deck();
        a.tick(&now, dt);
        now.feed = feed(Power::Booting, 0, 0.0);
        a.tick(&now, dt);
        assert_eq!(volumes(&mut a, boot).len(), 1, "boot");
        // The first picture: static, and the hiss starts.
        now.feed = feed(Power::On, 0, 0.0);
        a.tick(&now, dt);
        assert_eq!(volumes(&mut a, flip).len(), 1, "first picture");
        // A flip, then ten seconds of watching.
        now.feed = feed(Power::On, 1, 0.0);
        a.tick(&now, dt);
        assert_eq!(volumes(&mut a, flip).len(), 1, "flip");
        for _ in 0..600 {
            a.tick(&now, dt);
        }
        let quiet = volumes(&mut a, hiss);
        let c = a.config.cameras.clone();
        let expected = (10.0 / c.hiss_every_seconds) as usize;
        assert!(
            quiet.len().abs_diff(expected) <= 1,
            "{} hisses",
            quiet.len()
        );
        assert!(quiet.iter().all(|&v| (v - c.hiss.volume).abs() < 1e-6));
        // The battery dying: louder.
        now.feed = feed(Power::On, 1, 1.0);
        for _ in 0..60 {
            a.tick(&now, dt);
        }
        let loud = volumes(&mut a, hiss);
        assert!(
            loud.iter().all(|&v| (v - c.hiss_loudest).abs() < 1e-6),
            "{loud:?}"
        );
        // The electrics go: NO SIGNAL, then off without a second sound.
        now.feed = feed(Power::NoSignal, 1, 0.0);
        a.tick(&now, dt);
        assert_eq!(volumes(&mut a, no_signal).len(), 1);
        now.feed = None;
        a.tick(&now, dt);
        assert!(volumes(&mut a, power_down).is_empty());
        // Stepping away from a working feed: a click.
        now.feed = feed(Power::On, 1, 0.0);
        a.tick(&now, dt);
        now.feed = None;
        a.tick(&now, dt);
        assert_eq!(volumes(&mut a, power_down).len(), 1);
        // Damaged electrics buzz until repaired, then a clunk.
        now.voyage.electrics_damaged = true;
        for _ in 0..(5.0 / dt) as usize {
            a.tick(&now, dt);
        }
        let buzzes = volumes(&mut a, buzz).len();
        assert_eq!(buzzes, (5.0 / c.buzz_every_seconds).ceil() as usize);
        now.voyage.electrics_damaged = false;
        a.tick(&now, dt);
        assert_eq!(volumes(&mut a, repaired).len(), 1);
        for _ in 0..300 {
            a.tick(&now, dt);
        }
        assert!(volumes(&mut a, buzz).is_empty(), "quiet once repaired");
    }

    fn cues_loaded(cues: &[Option<Handle<Sound>>]) -> bool {
        cues.iter().all(Option::is_some)
    }

    #[test]
    fn shipped_sounds_and_config_load() {
        let a = audio();
        assert_eq!(a.waves.len(), 4);
        assert_eq!(a.creaks.len(), 1);
        assert_eq!(a.steps.len(), 5);
    }

    /// Jerry's visit, heard (D-097): a distant roar as his glow shows,
    /// wingbeats growing as he comes closer, a roar when he roars at the
    /// ship, the full roar coming in, the breath; and the light switch.
    #[test]
    fn jerry_is_heard_coming_closer_and_the_switch_clicks() {
        let mut a = audio();
        let c = a.config.jerry.clone();
        let cues = &a.cues;
        assert!(cues_loaded(&[
            cues.roar,
            cues.attack_roar,
            cues.wings,
            cues.breath,
            cues.light_switch
        ]));
        let (roar, attack, wings, breath, click) = (
            cues.roar,
            cues.attack_roar,
            cues.wings,
            cues.breath,
            cues.light_switch,
        );
        let mut now = calm_deck();
        let heard = |phase, mood, distance, visits, breaths| {
            Some(JerryHeard {
                phase,
                mood,
                distance,
                visits,
                breaths,
            })
        };
        now.jerry = heard(JerryPhase::Gone, JerryMood::Unaware, 0.0, 0, 0);
        a.tick(&now, 1.0 / 60.0);
        assert_eq!(count(&mut a), 0, "nothing while he's away");

        // The glow shows, far off: a quiet roar and the first wingbeat.
        now.jerry = heard(JerryPhase::Passing, JerryMood::Unaware, 1000.0, 1, 0);
        a.tick(&now, 1.0 / 60.0);
        let mut snapshot = AudioSnapshot::default();
        a.drain_into(&mut snapshot);
        let far = |s: Option<Handle<Sound>>| {
            snapshot
                .events
                .iter()
                .find(|e| Some(e.sound) == s)
                .map(|e| e.volume)
        };
        let far_roar = far(roar).expect("a roar");
        assert!((far_roar - c.roar.volume * c.far_share).abs() < 1e-4);
        let far_wings = far(wings).expect("a wingbeat");

        // Closer: the next wingbeat comes after its interval, louder.
        now.jerry = heard(JerryPhase::Passing, JerryMood::Turning, 100.0, 1, 0);
        for _ in 0..(c.wings_every_seconds * 60.0) as usize + 1 {
            a.tick(&now, 1.0 / 60.0);
        }
        let near = volumes(&mut a, wings);
        assert_eq!(near.len(), 1);
        assert!(near[0] > far_wings * 3.0, "{near:?} vs {far_wings}");

        // He roars at the ship, comes in, and breathes fire.
        now.jerry = heard(JerryPhase::Passing, JerryMood::Roaring, 100.0, 1, 0);
        a.tick(&now, 1.0 / 60.0);
        assert_eq!(volumes(&mut a, roar).len(), 1);
        now.jerry = heard(JerryPhase::Attacking, JerryMood::Attacking, 90.0, 1, 0);
        a.tick(&now, 1.0 / 60.0);
        assert_eq!(volumes(&mut a, attack), [c.attack_roar.volume]);
        now.jerry = heard(JerryPhase::Leaving, JerryMood::Roaring, 15.0, 1, 1);
        a.tick(&now, 1.0 / 60.0);
        let mut snapshot = AudioSnapshot::default();
        a.drain_into(&mut snapshot);
        let played = |s| {
            snapshot
                .events
                .iter()
                .filter(|e| Some(e.sound) == s)
                .count()
        };
        assert_eq!(played(breath), 1);
        assert_eq!(played(roar), 0, "no roar leaving");

        // The lights go out: a click. And for the switch below deck alone.
        now.voyage.switches_on = 0b11;
        a.tick(&now, 1.0 / 60.0);
        count(&mut a);
        now.voyage.switches_on = 0b01;
        a.tick(&now, 1.0 / 60.0);
        assert_eq!(volumes(&mut a, click).len(), 1);
        now.voyage.switches_on = 0b00;
        a.tick(&now, 1.0 / 60.0);
        assert_eq!(volumes(&mut a, click).len(), 1);
    }

    #[test]
    fn storms_bring_more_waves_than_calm() {
        let waves_in = |state: &str| {
            let mut a = audio();
            let mut now = calm_deck();
            now.sea_state = state;
            let mut n = 0;
            for _ in 0..60 * 60 {
                a.tick(&now, 1.0 / 60.0);
                n += count(&mut a);
            }
            n
        };
        assert!(waves_in("Storm") > waves_in("Calm") * 2);
    }

    /// Footsteps per second when moving at `speed` for 10 seconds at `hz`.
    fn steps_per_second(speed: f32, hz: f32) -> f32 {
        let mut a = audio();
        let mut now = calm_deck();
        now.sea_state = "none"; // no wave sounds in this test
        now.velocity = Vec3::new(speed, 0.0, 0.0);
        let mut steps = 0;
        for _ in 0..(10.0 * hz) as usize {
            a.tick(&now, 1.0 / hz);
            steps += count(&mut a);
        }
        steps as f32 / 10.0
    }

    #[test]
    fn walking_and_running_step_at_their_own_rhythm() {
        // 3 m/s over 0.83 m steps: about 3.6 per second (was 4, a trot);
        // 5.5 m/s over 0.94 m: about 5.9 (was 7.3).
        for hz in [30.0, 60.0] {
            let walk = steps_per_second(3.0, hz);
            let run = steps_per_second(5.5, hz);
            assert!((3.5..=3.7).contains(&walk), "walk {walk}/s at {hz} Hz");
            assert!((5.7..=5.95).contains(&run), "run {run}/s at {hz} Hz");
        }
        assert_eq!(steps_per_second(0.0, 60.0), 0.0, "standing is silent");
    }

    #[test]
    fn the_bell_rings_once_per_hour() {
        let mut a = audio();
        let mut now = calm_deck();
        now.sea_state = "none";
        let mut bells = 0;
        // Ten in-game hours, in steps of a tenth of an hour.
        for step in 0..=100 {
            now.voyage.hours_since_dusk = f64::from(step) * 0.1;
            a.tick(&now, 0.1);
            bells += count(&mut a);
        }
        assert_eq!(bells, 10);
    }

    #[test]
    fn a_boiler_problem_hisses_until_fixed() {
        let mut a = audio();
        let mut now = calm_deck();
        now.sea_state = "none";
        a.tick(&now, 0.1);
        now.voyage.boiler_fault = true;
        now.voyage.boiler_pressure = 0.6;
        let mut hisses = 0;
        for _ in 0..200 {
            a.tick(&now, 0.1); // 20 s with a problem
            hisses += count(&mut a);
        }
        // Every 6 s: at 0, 6, 12, and 18 s.
        assert_eq!(hisses, 4);
        now.voyage.boiler_fault = false;
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 1, "the fix");
        for _ in 0..100 {
            a.tick(&now, 0.1);
        }
        assert_eq!(count(&mut a), 0, "quiet once fixed");
    }

    #[test]
    fn port_is_quiet_and_sailing_again_plays_no_job_sounds() {
        let mut a = audio();
        let mut now = calm_deck();
        now.sea_state = "none";
        // Arrived with a boiler problem, a drifted COMPASS, and broken and
        // loose crates.
        now.voyage.arrived = true;
        now.voyage.progress = 1.0;
        now.voyage.hours_since_dusk = 10.0;
        now.voyage.boiler_fault = true;
        now.voyage.boiler_pressure = 0.9;
        now.voyage.compass_error_degrees = 20.0;
        now.voyage.crates_intact = 5;
        now.voyage.lashing_total = 2.0;
        a.tick(&now, 0.1);
        for _ in 0..100 {
            a.tick(&now, 0.1);
        }
        assert_eq!(count(&mut a), 0, "no boiler warning in port");
        // Sailing again resets it all at dusk: no fix, calibrate, or
        // tighten sounds.
        now.voyage = VoyageStatus {
            crates_intact: 8,
            lashing_total: 8.0,
            ..VoyageStatus::default()
        };
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 0);
    }

    #[test]
    fn skeletons_splash_drip_and_knock() {
        let mut a = audio();
        let mut now = calm_deck();
        now.sea_state = "none";
        a.tick(&now, 0.1);
        // One comes up out of the sea and climbs for 8 s (in this test): a splash, then
        // drips every 1.3 s (the first right away).
        now.voyage.skeletons_spawned = 1;
        now.voyage.skeletons_climbing = 1;
        let mut sounds = 0;
        for _ in 0..80 {
            a.tick(&now, 0.1);
            sounds += count(&mut a);
        }
        assert_eq!(sounds, 1 + 7, "a splash and seven drips");
        // Aboard and hitting a crate: a knock every 1.1 s.
        now.voyage.skeletons_climbing = 0;
        now.voyage.skeletons_aboard = 1;
        now.voyage.skeletons_smashing = 1;
        let mut knocks = 0;
        for _ in 0..50 {
            a.tick(&now, 0.1);
            knocks += count(&mut a);
        }
        assert_eq!(knocks, 5);
        // In port, silence.
        now.voyage.arrived = true;
        for _ in 0..50 {
            a.tick(&now, 0.1);
        }
        assert_eq!(count(&mut a), 0);
    }

    #[test]
    fn shots_hits_reloads_and_switches_are_heard() {
        let config = WeaponsConfig::default();
        let mut a = audio();
        let mut now = calm_deck();
        now.sea_state = "none";
        let mut arms = Arms::at_dusk(&config);
        now.arms = Some(arms);
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 0);
        arms.flintlock_loaded = false;
        arms.shots = 1;
        arms.hits = 1;
        now.arms = Some(arms);
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 2, "the shot and the hit");
        arms.flintlock_loaded = true;
        now.arms = Some(arms);
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 1, "reloaded");
        arms.held = WeaponKind::Musket;
        now.arms = Some(arms);
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 1, "switched (the musket was already loaded)");
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 0);
    }

    #[test]
    fn a_wind_up_rattles_and_a_hit_thuds() {
        let mut a = audio();
        let mut now = calm_deck();
        now.sea_state = "none";
        let mut health = Health::default();
        now.health = Some(health);
        a.tick(&now, 0.1);
        now.voyage.skeletons_aboard = 1;
        now.voyage.skeletons_swinging = 1;
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 1, "the wind-up");
        now.voyage.skeletons_swinging = 0;
        health.hits_taken = 1;
        now.health = Some(health);
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 1, "the hit");
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 0);
    }

    #[test]
    fn holding_a_job_repeats_its_working_sound() {
        let mut a = audio();
        let mut now = calm_deck();
        now.sea_state = "none";
        let work = PlayerWork {
            job: Job::TurnValve,
            target: engine_ecs::Entity::from_raw(1, 0),
            holding: true,
            fraction: 0.5,
            hands_free: true,
        };
        now.work = Some(PlayerWork {
            holding: false,
            ..work
        });
        a.tick(&now, 0.05);
        assert_eq!(count(&mut a), 0, "facing but not holding");
        now.work = Some(work);
        let mut sounds = 0;
        for _ in 0..20 {
            a.tick(&now, 0.05); // one second of holding
            sounds += count(&mut a);
        }
        // At 0, 0.35, and 0.7 s.
        assert_eq!(sounds, 3);
    }

    #[test]
    fn jobs_done_and_breaks_are_heard() {
        let mut a = audio();
        let mut now = calm_deck();
        now.sea_state = "none";
        now.voyage.compass_error_degrees = 8.0;
        now.voyage.lashing_total = 6.0;
        now.voyage.crates_intact = 8;
        a.tick(&now, 0.1);
        count(&mut a);
        now.voyage.compass_error_degrees = 0.001;
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 1, "calibrated");
        now.voyage.lashing_total = 6.5;
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 1, "tightened");
        now.voyage.crates_intact = 7;
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 1, "a crate broke");
        now.voyage.boiler_vents = 1;
        a.tick(&now, 0.1);
        assert_eq!(count(&mut a), 1, "vented");
    }

    #[test]
    fn rungs_on_a_ladder_make_footsteps() {
        let mut a = audio();
        // Two meters up a ladder: five rungs at 0.4 m.
        let mut climb = calm_deck();
        climb.sea_state = "none";
        climb.on_ladder = true;
        climb.velocity = Vec3::new(0.0, 2.0, 0.0);
        let mut steps = 0;
        for _ in 0..60 {
            a.tick(&climb, 1.0 / 60.0);
            steps += count(&mut a);
        }
        assert_eq!(steps, 5);
    }

    #[test]
    fn creaks_come_when_a_big_roll_turns_around() {
        let mut a = audio();
        let mut now = calm_deck();
        now.motion.roll = 6f32.to_radians();
        now.motion.roll_rate = 0.1;
        for _ in 0..120 {
            a.tick(&now, 1.0 / 60.0);
        }
        count(&mut a);
        now.motion.roll_rate = -0.1; // turns at 6 degrees
        a.tick(&now, 1.0 / 60.0);
        assert_eq!(count(&mut a), 1);
        // A tiny roll turning around is silent.
        now.motion.roll = 0.5f32.to_radians();
        now.motion.roll_rate = 0.1;
        for _ in 0..240 {
            a.tick(&now, 1.0 / 60.0);
        }
        assert_eq!(count(&mut a), 0);
    }

    #[test]
    fn behaves_the_same_at_30_and_60_ticks() {
        // Ladder steps depend on distance, not ticks (CLAUDE.md rule 11).
        let steps_at = |hz: f32| {
            let mut a = audio();
            let mut climb = calm_deck();
            climb.sea_state = "none";
            climb.on_ladder = true;
            climb.velocity = Vec3::new(0.0, 2.2, 0.0);
            let mut n = 0;
            for _ in 0..(hz * 3.0) as usize {
                a.tick(&climb, 1.0 / hz);
                n += count(&mut a);
            }
            n
        };
        assert_eq!(steps_at(30.0), steps_at(60.0));
    }
}
