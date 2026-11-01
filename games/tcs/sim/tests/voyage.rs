//! Whole voyages, headless (D-076): a perfect crew arrives at dawn, a crew
//! that neglects everything arrives late but within bounds, players work on
//! things through commands, and results agree at 30 and 60 Hz.

use std::path::Path;

use engine_core::math::{DVec3, Vec2, Vec3};
use engine_scene::Transform;
use tcs_sim::jerry::{JerryConfig, JerryPhase};
use tcs_sim::player::PlayerCommand;
use tcs_sim::sea::{SeaStates, SeaStatesConfig};
use tcs_sim::skeleton::Skeleton;
use tcs_sim::systems::{Boiler, Compass, Crate};
use tcs_sim::voyage::{Delivery, Voyage, VoyageConfig};
use tcs_sim::{Command, Sim, SimConfig};

fn config_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config")
}

fn voyage_config() -> VoyageConfig {
    engine_core::config::load_ron(&config_dir().join("voyage.ron")).unwrap()
}

fn sim(seed: u64) -> Sim {
    Sim::new(sim_config(seed)).unwrap()
}

/// The shipped configuration, to change before building a sim.
fn sim_config(seed: u64) -> SimConfig {
    let dir = config_dir();
    let seas: SeaStatesConfig = engine_core::config::load_ron(&dir.join("sea_states.ron")).unwrap();
    SimConfig {
        seas: SeaStates::new(&seas).unwrap(),
        ship: engine_core::config::load_ron(&dir.join("ship.ron")).unwrap(),
        player: engine_core::config::load_ron(&dir.join("player.ron")).unwrap(),
        voyage: voyage_config(),
        skeletons: engine_core::config::load_ron(&dir.join("skeletons.ron")).unwrap(),
        weapons: engine_core::config::load_ron(&dir.join("weapons.ron")).unwrap(),
        cameras: engine_core::config::load_ron(&dir.join("cameras.ron")).unwrap(),
        jerry: engine_core::config::load_ron(&dir.join("jerry.ron")).unwrap(),
        seed,
    }
}

/// A crew that does every job the moment it comes up and sees off every
/// skeleton (written straight into
/// the sim state, as a test stand-in for players).
fn perfect_crew(sim: &mut Sim) {
    let world = sim.world_mut();
    for (_, c) in world.query::<&mut Compass>().iter() {
        c.error_degrees = 0.0;
    }
    for (_, b) in world.query::<&mut Boiler>().iter() {
        b.fault = false;
    }
    for (_, c) in world.query::<&mut Crate>().iter() {
        c.lashing = 1.0;
    }
    // And sees off every skeleton the moment it climbs aboard.
    let skeletons: Vec<_> = world.query::<&Skeleton>().iter().map(|(e, _)| e).collect();
    for e in skeletons {
        engine_scene::despawn_recursive(world, e);
    }
}

/// Runs until arrival (or a safety limit); returns the sim.
fn sail(seed: u64, hz: f64, crew: fn(&mut Sim)) -> Sim {
    let mut sim = sim(seed);
    let dt = 1.0 / hz;
    let limit = (voyage_config().length_seconds * 2.0 * hz) as u64;
    for _ in 0..limit {
        crew(&mut sim);
        sim.tick(dt);
        if sim.voyage_status().arrived {
            break;
        }
    }
    sim
}

#[test]
fn a_perfect_crew_arrives_at_dawn() {
    let sim = sail(1, 60.0, perfect_crew);
    let s = sim.voyage_status();
    assert!(s.arrived);
    assert!(s.late_seconds < 0.1, "late by {} s", s.late_seconds);
    assert!(
        (s.clock_hour - 6.0).abs() < 0.01,
        "arrived at {}",
        s.clock_hour
    );
    assert_eq!(s.boiler_vents, 0);
    assert_eq!(s.crates_intact, s.crates_total);
}

#[test]
fn neglect_makes_the_voyage_late_but_bounded() {
    let config = voyage_config();
    let mut lates = Vec::new();
    for seed in 1..=5 {
        let sim = sail(seed, 60.0, |_| {});
        let s = sim.voyage_status();
        assert!(s.arrived);
        // Every boiler problem was ignored, so each one vented.
        assert!(
            (2..=3).contains(&s.boiler_vents),
            "{} vents",
            s.boiler_vents
        );
        let bound = config.length_seconds * (1.0 / f64::from(config.min_progress_rate) - 1.0);
        assert!(s.late_seconds > 30.0 && s.late_seconds < bound);
        // The clock ran slow with the ship: dawn comes on arrival.
        assert!(
            (s.clock_hour - 6.0).abs() < 1e-6,
            "arrived at {}",
            s.clock_hour
        );
        lates.push(s.late_seconds);
    }
    eprintln!("late by (s), neglecting everything: {lates:.0?}");
}

#[test]
fn the_same_voyage_at_30_and_60_hz() {
    let a = sail(4, 30.0, |_| {}).voyage_status();
    let b = sail(4, 60.0, |_| {}).voyage_status();
    assert_eq!(a.boiler_vents, b.boiler_vents);
    assert!(
        (a.late_seconds - b.late_seconds).abs() < 0.5,
        "{} vs {}",
        a.late_seconds,
        b.late_seconds
    );
}

#[test]
fn a_player_calibrates_the_compass_by_holding_interact() {
    let mut sim = sim(2);
    let config = voyage_config();
    // Let it drift for two minutes (it holds true at first).
    for _ in 0..60 * 120 {
        sim.tick(1.0 / 60.0);
    }
    assert!(sim.voyage_status().compass_error_degrees.abs() > 1.0);

    // Stand a meter aft of the COMPASS(TM) on the bridge floor, facing it
    // (yaw 0 faces the bow, -Z), looking slightly down.
    let (x, _, z) = config.compass.position;
    let player = sim.player(0).unwrap();
    sim.world_mut()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation = DVec3::new(f64::from(x), 5.0, f64::from(z) + 1.0);
    let hold = |sim: &mut Sim, interact: bool, seconds: f64| {
        for _ in 0..(seconds * 60.0) as usize {
            sim.push_command(Command::Player(PlayerCommand {
                player: 0,
                tick: sim.ticks() + 1,
                movement: Vec2::ZERO,
                run: false,
                yaw: 0.0,
                pitch: -0.4,
                interact,
                ..Default::default()
            }));
            sim.tick(1.0 / 60.0);
        }
    };
    hold(
        &mut sim,
        true,
        f64::from(config.compass.calibrate_seconds) * 0.5,
    );
    let work = sim.player_work(0).expect("facing the COMPASS");
    assert_eq!(work.job, tcs_sim::interact::Job::Calibrate);
    assert!(
        work.holding && work.fraction > 0.4,
        "working on it: {work:?}"
    );
    hold(&mut sim, false, 0.1);
    let work = sim.player_work(0).expect("still facing it");
    assert!(!work.holding && work.fraction == 0.0, "let go: starts over");
    hold(
        &mut sim,
        true,
        f64::from(config.compass.calibrate_seconds) + 0.1,
    );
    assert!(
        sim.voyage_status().compass_error_degrees.abs() < 0.1,
        "calibrated"
    );
}

#[test]
fn a_snapshot_mid_voyage_continues_exactly() {
    let mut a = sim(6);
    for _ in 0..60 * 200 {
        a.tick(1.0 / 60.0);
    }
    let saved = a.snapshot().unwrap();
    let mut b = sim(99);
    b.restore(&saved).unwrap();
    for _ in 0..60 * 200 {
        a.tick(1.0 / 60.0);
        b.tick(1.0 / 60.0);
    }
    assert_eq!(a.voyage_status(), b.voyage_status());
}

/// Skips to just short of arrival and sails in (with `crew` each tick).
fn arrive(sim: &mut Sim, crew: fn(&mut Sim)) {
    for (_, v) in sim.world_mut().query::<&mut Voyage>().iter() {
        v.progress = 0.9999;
    }
    for _ in 0..60 * 10 {
        crew(sim);
        sim.tick(1.0 / 60.0);
        if sim.voyage_status().arrived {
            return;
        }
    }
    panic!("never arrived");
}

/// The voyage's seeded night: the delivery, its seed, the boiler schedule,
/// and which way the COMPASS(TM) drifts.
fn night(sim: &Sim) -> (Delivery, Vec<f64>, f32) {
    let world = sim.world();
    let (_, (voyage, delivery)) = world
        .query::<(&Voyage, &Delivery)>()
        .iter()
        .next()
        .map(|(e, (v, d))| (e, (v.clone(), *d)))
        .unwrap();
    let (_, drift) = world
        .query::<&Compass>()
        .iter()
        .next()
        .map(|(e, c)| (e, c.drift_sign))
        .unwrap();
    (delivery, voyage.boiler_faults, drift)
}

/// Breaks the first three crates (a crew that loses cargo).
fn lose_three_crates(sim: &mut Sim) {
    perfect_crew(sim);
    let world = sim.world_mut();
    let mut crates = world.query::<&mut Crate>();
    for (_, c) in crates.iter().take(3) {
        c.intact = false;
    }
}

#[test]
fn the_delivery_report_comes_on_arrival() {
    let mut sim = sim(3);
    assert_eq!(sim.delivery_report(), None, "not before arrival");
    sim.push_command(Command::SailAgain);
    sim.tick(1.0 / 60.0);
    assert_eq!(night(&sim).0.number, 1, "sailing again needs arrival");

    arrive(&mut sim, perfect_crew);
    let config = voyage_config();
    let report = sim.delivery_report().expect("arrived");
    assert_eq!(report.delivery, 1);
    assert_eq!(report.crates_intact, config.cargo.crates.len() as u32);
    assert_eq!(report.crates_total, config.cargo.crates.len() as u32);
    assert_eq!(report.crates_required, config.cargo.required);
    assert!(report.passed());

    // In port nothing breaks, and the report keeps what arrived.
    lose_three_crates(&mut sim);
    sim.tick(1.0 / 60.0);
    assert_eq!(sim.delivery_report(), Some(report));
}

#[test]
fn players_stay_put_in_port() {
    let mut sim = sim(3);
    arrive(&mut sim, |_| {});
    // A copy that sends no input at all: the sea moves both the same way.
    let mut still = self::sim(3);
    still.restore(&sim.snapshot().unwrap()).unwrap();
    let player = sim.player(0).unwrap();
    let feet = |sim: &Sim| sim.world().get::<Transform>(player).unwrap().translation;
    for _ in 0..60 {
        sim.push_command(Command::Player(PlayerCommand {
            player: 0,
            tick: sim.ticks() + 1,
            movement: Vec2::new(0.0, 1.0),
            run: true,
            yaw: 0.0,
            pitch: 0.0,
            interact: true,
            ..Default::default()
        }));
        sim.tick(1.0 / 60.0);
        still.tick(1.0 / 60.0);
    }
    let moved = (feet(&sim) - feet(&still)).length();
    assert!(moved < 0.01, "walked {moved} m in port");
    assert!(sim.player_work(0).is_none_or(|w| !w.holding));
}

#[test]
fn a_passed_delivery_moves_on_and_a_failed_one_sails_the_same_night_again() {
    let mut sim = sim(5);
    let first = night(&sim);
    arrive(&mut sim, perfect_crew);

    // Passed: the next delivery, a new night, everything starts over.
    sim.push_command(Command::SailAgain);
    sim.tick(1.0 / 60.0);
    assert_eq!(sim.delivery_report(), None);
    let second = night(&sim);
    assert_eq!(second.0.number, 2);
    assert_ne!(second.0.seed, first.0.seed);
    let s = sim.voyage_status();
    assert!(!s.arrived && s.progress < 0.001);
    assert_eq!(s.crates_intact, s.crates_total);
    assert_eq!(s.boiler_vents, 0);
    assert!(!s.boiler_fault);
    assert!(s.compass_error_degrees.abs() < 0.01);

    // Failed: the same delivery again, with the same night.
    arrive(&mut sim, lose_three_crates);
    let report = sim.delivery_report().unwrap();
    assert_eq!(report.crates_intact, report.crates_total - 3);
    assert!(!report.passed());
    // Wander off before sailing again: players start back at the spawn.
    let player = sim.player(0).unwrap();
    let spawn = sim.world().get::<Transform>(player).unwrap().translation;
    sim.world_mut()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation += DVec3::new(0.0, 0.0, -3.0);
    sim.push_command(Command::SailAgain);
    sim.tick(1.0 / 60.0);
    let retry = night(&sim);
    assert_eq!(retry, second, "same delivery, seed, schedule, and drift");
    assert_eq!(sim.voyage_status().crates_intact, report.crates_total);
    let feet = sim.world().get::<Transform>(player).unwrap().translation;
    assert!((feet - spawn).length() < 0.5, "back at the spawn point");
}

/// Ticks `sim` at `hz` until `done` or `seconds` pass; returns the seconds
/// taken (None if never).
fn until(sim: &mut Sim, hz: f64, seconds: f64, done: impl Fn(&Sim) -> bool) -> Option<f64> {
    for i in 0..(seconds * hz) as usize {
        sim.tick(1.0 / hz);
        if done(sim) {
            return Some((i + 1) as f64 / hz);
        }
    }
    None
}

#[test]
fn a_skeleton_climbs_aboard_goes_below_and_smashes_a_crate() {
    let mut times = Vec::new();
    for hz in [30.0, 60.0] {
        let mut sim = sim(8);
        sim.push_command(Command::SpawnSkeleton);
        sim.tick(1.0 / hz);
        let s = sim.voyage_status();
        assert_eq!((s.skeletons_climbing, s.skeletons_spawned), (1, 1));
        let config: tcs_sim::skeleton::SkeletonConfig =
            engine_core::config::load_ron(&config_dir().join("skeletons.ron")).unwrap();
        let aboard = until(&mut sim, hz, 30.0, |s| {
            s.voyage_status().skeletons_aboard == 1
        })
        .expect("over the rail");
        assert!(
            (aboard - f64::from(config.climb_seconds)).abs() < 0.1,
            "{aboard}"
        );
        // It dawdles, then heads below and breaks a crate.
        let smash = until(&mut sim, hz, 240.0, |s| {
            s.voyage_status().crates_intact < s.voyage_status().crates_total
        })
        .expect("a crate broke");
        let mut view = Vec::new();
        sim.skeletons(&mut view);
        assert!(
            view[0].position.y < 0.0,
            "below decks: {:?}",
            view[0].position
        );
        times.push(aboard + smash);
    }
    eprintln!("first crate broken after {times:.1?} s (30, 60 Hz)");
    assert!((times[0] - times[1]).abs() < 0.5, "{times:?}");
}

#[test]
fn the_director_sends_skeletons_through_the_night_three_at_most() {
    let mut sim = sim(9);
    let mut most = 0;
    for _ in 0..(voyage_config().length_seconds * 30.0) as usize {
        sim.tick(1.0 / 30.0);
        let s = sim.voyage_status();
        most = most.max(s.skeletons_climbing + s.skeletons_aboard);
        if s.arrived {
            break;
        }
    }
    let s = sim.voyage_status();
    eprintln!(
        "{} skeletons came; {} of {} crates left undefended",
        s.skeletons_spawned, s.crates_intact, s.crates_total
    );
    // Until they can be stopped (the weapons), the first ones stay aboard,
    // so no more than the most allowed come.
    assert!(s.skeletons_spawned >= 3, "{} came", s.skeletons_spawned);
    assert!(most <= 3, "{most} at once");
    assert!(
        s.crates_intact < s.crates_required,
        "nobody defended the cargo"
    );
}

#[test]
fn skeletons_stay_behind_when_sailing_again() {
    let mut sim = sim(10);
    sim.push_command(Command::SpawnSkeleton);
    sim.tick(1.0 / 60.0);
    arrive(&mut sim, |_| {});
    let mut before = Vec::new();
    sim.skeletons(&mut before);
    assert!(!before.is_empty());
    for _ in 0..60 {
        sim.tick(1.0 / 60.0);
    }
    let mut view = Vec::new();
    sim.skeletons(&mut view);
    assert_eq!(view, before, "frozen in port");
    sim.push_command(Command::SailAgain);
    sim.tick(1.0 / 60.0);
    sim.skeletons(&mut view);
    assert!(view.is_empty());
    assert_eq!(sim.voyage_status().skeletons_spawned, 0);
}

/// Puts player 0 at `feet` (ship space).
fn stand(sim: &mut Sim, feet: (f64, f64, f64)) {
    let player = sim.player(0).unwrap();
    sim.world_mut()
        .get_mut::<Transform>(player)
        .unwrap()
        .translation = DVec3::new(feet.0, feet.1, feet.2);
}

/// One tick of player 0 looking at (yaw, pitch) with buttons.
fn act(sim: &mut Sim, yaw: f32, pitch: f32, fire: bool, interact: bool) {
    sim.push_command(Command::Player(PlayerCommand {
        player: 0,
        tick: sim.ticks() + 1,
        yaw,
        pitch,
        fire,
        interact,
        ..Default::default()
    }));
    sim.tick(1.0 / 60.0);
}

/// A skeleton standing about at `feet` for a long while.
fn idle_skeleton(sim: &mut Sim, feet: (f64, f64, f64)) {
    sim.push_command(Command::SpawnSkeleton);
    sim.tick(1.0 / 60.0);
    let world = sim.world_mut();
    for (_, (sk, t)) in world.query::<(&mut Skeleton, &mut Transform)>().iter() {
        sk.phase = tcs_sim::skeleton::SkeletonPhase::Pausing;
        sk.timer = 1000.0;
        t.translation = DVec3::new(feet.0, feet.1, feet.2);
    }
}

#[test]
fn a_shot_fells_a_skeleton_on_deck() {
    let mut sim = sim(11);
    idle_skeleton(&mut sim, (2.0, 2.0, -3.0));
    stand(&mut sim, (2.0, 2.0, 2.0));
    // Facing the bow, looking slightly down at its chest 5 m away.
    let pitch = ((3.0f32 - 3.6) / 5.0).atan();
    for _ in 0..30 {
        act(&mut sim, 0.0, pitch, false, false); // settle on the deck
    }
    // The first press brings the flintlock out; the second fires.
    act(&mut sim, 0.0, pitch, true, false);
    for _ in 0..30 {
        act(&mut sim, 0.0, pitch, false, false);
    }
    act(&mut sim, 0.0, pitch, true, false);
    let arms = sim.arms(0).unwrap();
    assert_eq!((arms.shots, arms.hits), (1, 1));
    assert!(!arms.flintlock_loaded);
    let s = sim.voyage_status();
    assert_eq!(s.skeletons_aboard, 0, "felled");
    let felled = voyage_config_weapons().felled_seconds;
    for _ in 0..((felled + 0.1) * 60.0) as usize {
        act(&mut sim, 0.0, pitch, false, false);
    }
    let mut view = Vec::new();
    sim.skeletons(&mut view);
    assert!(view.is_empty(), "its bones are gone");
}

fn voyage_config_weapons() -> tcs_sim::weapons::WeaponsConfig {
    engine_core::config::load_ron(&config_dir().join("weapons.ron")).unwrap()
}

#[test]
fn the_bulkhead_stops_a_shot() {
    let mut sim = sim(12);
    // In the boiler room, starboard; the player in the hold behind the
    // bulkhead, facing aft (+Z).
    idle_skeleton(&mut sim, (2.5, -1.8, 3.0));
    stand(&mut sim, (2.5, -1.8, -5.0));
    for _ in 0..30 {
        act(&mut sim, std::f32::consts::PI, 0.0, false, false);
    }
    act(&mut sim, std::f32::consts::PI, 0.0, true, false);
    for _ in 0..30 {
        act(&mut sim, std::f32::consts::PI, 0.0, false, false);
    }
    act(&mut sim, std::f32::consts::PI, 0.0, true, false);
    let arms = sim.arms(0).unwrap();
    assert_eq!((arms.shots, arms.hits), (1, 0));
    assert_eq!(sim.voyage_status().skeletons_aboard, 1);
}

#[test]
fn the_locker_refills_the_pouch_and_sailing_again_restocks_it() {
    let mut sim = sim(13);
    let weapons = voyage_config_weapons();
    for (_, arms) in sim
        .world_mut()
        .query::<&mut tcs_sim::weapons::Arms>()
        .iter()
    {
        arms.pouch = 1;
    }
    // Beside the locker, facing it (starboard, +X), looking down a little.
    stand(&mut sim, (1.4, 5.0, 15.7));
    let yaw = -std::f32::consts::FRAC_PI_2;
    act(&mut sim, yaw, -0.6, false, false);
    let work = sim.player_work(0).expect("facing the locker");
    assert_eq!(work.job, tcs_sim::interact::Job::TakeShot);
    for _ in 0..((weapons.locker.take_seconds + 0.1) * 60.0) as usize {
        stand(&mut sim, (1.4, 5.0, 15.7)); // (the rolling deck drifts players)
        act(&mut sim, yaw, -0.6, false, true);
    }
    assert_eq!(sim.arms(0).unwrap().pouch, weapons.pouch_size);
    let left = weapons.locker.stock - (weapons.pouch_size - 1);
    assert_eq!(sim.locker_stock(), left);
    // A full pouch has no use for the locker.
    act(&mut sim, yaw, -0.6, false, false);
    assert!(sim.player_work(0).is_none());

    arrive(&mut sim, |_| {});
    sim.push_command(Command::SailAgain);
    sim.tick(1.0 / 60.0);
    assert_eq!(sim.locker_stock(), weapons.locker.stock);
    assert_eq!(
        sim.arms(0).unwrap(),
        tcs_sim::weapons::Arms::at_dusk(&weapons)
    );
}

fn skeleton_feet(sim: &Sim) -> DVec3 {
    let mut view = Vec::new();
    sim.skeletons(&mut view);
    view[0].position.as_dvec3()
}

#[test]
fn stepping_back_during_the_wind_up_dodges_the_swing() {
    let mut sim = sim(14);
    idle_skeleton(&mut sim, (2.0, 2.0, -3.0));
    stand(&mut sim, (2.0, 2.0, -2.0));
    until(&mut sim, 60.0, 2.0, |s| {
        s.voyage_status().skeletons_swinging == 1
    })
    .expect("a swing");
    stand(&mut sim, (2.0, 2.0, 1.0)); // 4 m away
    for _ in 0..90 {
        sim.tick(1.0 / 60.0);
    }
    assert_eq!(sim.health(0).unwrap().hits_taken, 0);
}

#[test]
fn three_hits_black_the_player_out_where_they_fell() {
    let mut sim = sim(15);
    let player_config: tcs_sim::player::PlayerConfig =
        engine_core::config::load_ron(&config_dir().join("player.ron")).unwrap();
    idle_skeleton(&mut sim, (2.0, 2.0, -3.0));
    // Standing a meter in front of it, wherever it goes.
    let mut first_hit = None;
    for i in 0..60 * 30 {
        let feet = skeleton_feet(&sim);
        stand(&mut sim, (feet.x, feet.y, feet.z + 1.0));
        sim.tick(1.0 / 60.0);
        let h = sim.health(0).unwrap();
        if h.hits_taken == 1 && first_hit.is_none() {
            first_hit = Some(i);
        }
        if h.blacked_out() {
            break;
        }
    }
    let h = sim.health(0).unwrap();
    assert!(h.blacked_out(), "{h:?}");
    assert_eq!(h.hits_taken, player_config.hits_to_black_out);
    let first = first_hit.unwrap() as f64 / 60.0;
    // The wind-up is random, 0.4 to 0.7 s.
    assert!(
        (0.38..=0.72).contains(&first),
        "first hit after {first:.2} s"
    );
    // Out cold: no more hits, and no moving (not even sliding).
    let p = sim.player(0).unwrap();
    let before = sim.world().get::<Transform>(p).unwrap().translation;
    for _ in 0..60 * 5 {
        sim.push_command(Command::Player(PlayerCommand {
            player: 0,
            tick: sim.ticks() + 1,
            movement: Vec2::new(0.0, 1.0),
            run: true,
            ..Default::default()
        }));
        sim.tick(1.0 / 60.0);
    }
    let h = sim.health(0).unwrap();
    assert_eq!(h.hits_taken, player_config.hits_to_black_out);
    let moved = (sim.world().get::<Transform>(p).unwrap().translation - before).length();
    assert!(moved < 1e-6, "moved {moved} m while out cold");
    // Then awake where they fell, healed.
    let woke = until(
        &mut sim,
        60.0,
        f64::from(player_config.blackout_seconds),
        |s| !s.health(0).unwrap().blacked_out(),
    )
    .expect("woke up");
    assert!(woke > f64::from(player_config.blackout_seconds) - 6.0);
    let feet = sim.world().get::<Transform>(p).unwrap().translation;
    assert!((feet - before).length() < 1e-6, "where they fell: {feet}");
    assert_eq!(sim.health(0).unwrap().hits, 0);
    // A moment's grace: standing right in front of the skeleton is safe at
    // first, then it isn't.
    let mut hit_after = None;
    for i in 0..60 * 10 {
        let feet = skeleton_feet(&sim);
        stand(&mut sim, (feet.x, feet.y, feet.z + 1.0));
        sim.tick(1.0 / 60.0);
        if sim.health(0).unwrap().hits > 0 {
            hit_after = Some(f64::from(i + 1) / 60.0);
            break;
        }
    }
    let hit_after = hit_after.expect("hit once the grace ran out");
    assert!(
        hit_after > f64::from(player_config.grace_seconds),
        "hit {hit_after} s after coming to"
    );
}

fn cameras_config() -> tcs_sim::cameras::CamerasConfig {
    engine_core::config::load_ron(&config_dir().join("cameras.ron")).unwrap()
}

/// Player 0 at the camera console, facing it (yaw, pitch).
fn at_the_console(sim: &mut Sim) -> (f32, f32) {
    let top = cameras_config().console_top();
    let away = 1.0;
    let feet = (f64::from(top.x + away), 2.0, f64::from(top.z));
    stand(sim, feet);
    // Facing port (yaw 90 degrees turns left from the bow), down a little
    // from eye height to the console's top.
    let eye = 2.0 + voyage_config().interact.eye_height;
    let pitch = ((top.y - eye) / away).atan();
    (std::f32::consts::FRAC_PI_2, pitch)
}

/// One tick of player 0 at the console with a flip input and movement.
fn watch(sim: &mut Sim, look: (f32, f32), flip: i8, forward: f32) {
    sim.push_command(Command::Player(PlayerCommand {
        player: 0,
        tick: sim.ticks() + 1,
        yaw: look.0,
        pitch: look.1,
        camera_flip: flip,
        movement: Vec2::new(0.0, forward),
        ..Default::default()
    }));
    sim.tick(1.0 / 60.0);
}

/// Switches the cameras on at the console and waits out the boot.
fn boot_cameras(sim: &mut Sim) -> (f32, f32) {
    let config = cameras_config();
    let look = at_the_console(sim);
    for _ in 0..30 {
        act(sim, look.0, look.1, false, false); // settle on the floor
    }
    let work = sim.player_work(0).expect("facing the console");
    assert_eq!(work.job, tcs_sim::interact::Job::StartCameras);
    for _ in 0..((config.start_seconds + 0.1) * 60.0) as usize {
        act(sim, look.0, look.1, false, true);
    }
    let feed = sim.camera_feed(0).expect("at the station");
    assert_eq!(feed.power, tcs_sim::cameras::Power::Booting);
    for _ in 0..((config.boot_seconds + 0.1) * 60.0) as usize {
        watch(sim, look, 0, 0.0);
    }
    assert_eq!(
        sim.camera_feed(0).unwrap().power,
        tcs_sim::cameras::Power::On
    );
    look
}

#[test]
fn the_cameras_boot_flip_and_power_down_when_the_player_steps_away() {
    let config = cameras_config();
    let mut sim = sim(21);
    let look = boot_cameras(&mut sim);
    let p = sim.player(0).unwrap();
    let feet = sim.world().get::<Transform>(p).unwrap().translation;
    let feed = sim.camera_feed(0).unwrap();
    assert_eq!(feed.camera, 0);
    assert!(
        feed.flip_noise > 0.5,
        "the first picture comes up in static"
    );
    assert_eq!(feed.position, config.cameras[0].position());
    // One press flips once, however long it is held.
    for _ in 0..30 {
        watch(&mut sim, look, 1, 0.0);
    }
    let feed = sim.camera_feed(0).unwrap();
    assert_eq!(feed.camera, 1);
    assert_eq!(feed.position, config.cameras[1].position());
    // Back past the first wraps to the last.
    for flip in [0, -1, 0, -1] {
        watch(&mut sim, look, flip, 0.0);
    }
    assert_eq!(
        usize::from(sim.camera_feed(0).unwrap().camera),
        config.cameras.len() - 1
    );
    // Watching, the trigger draws no weapon and nobody else's job is on
    // offer.
    for _ in 0..10 {
        act(&mut sim, look.0, look.1, true, false);
    }
    let arms = sim.arms(0).unwrap();
    assert!(arms.hands_free() && arms.shots == 0, "{arms:?}");
    assert!(sim.player_work(0).is_none());
    let moved = (sim.world().get::<Transform>(p).unwrap().translation - feet).length();
    assert!(moved < 1e-6, "stands at the console: moved {moved} m");
    // Stepping away powers it down; the battery has run a little.
    watch(&mut sim, look, 0, 1.0);
    assert!(sim.camera_feed(0).is_none());
    let cameras = sim.camera_system().unwrap();
    assert_eq!(cameras.power, tcs_sim::cameras::Power::Off);
    assert!(cameras.charge < 1.0 && cameras.charge > 0.95, "{cameras:?}");
    // It can be switched on again straight away (it isn't flat).
    for _ in 0..30 {
        act(&mut sim, look.0, look.1, false, false);
    }
    let look = at_the_console(&mut sim);
    for _ in 0..30 {
        act(&mut sim, look.0, look.1, false, false);
    }
    assert_eq!(
        sim.player_work(0).map(|w| w.job),
        Some(tcs_sim::interact::Job::StartCameras)
    );
}

#[test]
fn a_hit_knocks_the_player_off_the_cameras() {
    let mut sim = sim(22);
    let look = boot_cameras(&mut sim);
    let p = sim.player(0).unwrap();
    let feet = sim.world().get::<Transform>(p).unwrap().translation;
    // A skeleton right behind them, in the cabin.
    idle_skeleton(&mut sim, (feet.x + 1.0, feet.y, feet.z));
    let hit = (0..60 * 10).find(|_| {
        watch(&mut sim, look, 0, 0.0);
        sim.health(0).unwrap().hits_taken > 0
    });
    assert!(hit.is_some(), "the skeleton swung");
    assert!(sim.camera_feed(0).is_none());
    assert_eq!(
        sim.camera_system().unwrap().power,
        tcs_sim::cameras::Power::Off
    );
}

#[test]
fn the_boiler_charges_the_camera_battery() {
    let config = cameras_config();
    let charged = |fault: bool, vented: bool| {
        let mut sim = sim(23);
        let world = sim.world_mut();
        for (_, c) in world.query::<&mut tcs_sim::cameras::CameraSystem>().iter() {
            c.charge = 0.0;
        }
        for (_, b) in world.query::<&mut Boiler>().iter() {
            b.fault = fault;
            b.vent_left = if vented { 1000.0 } else { 0.0 };
        }
        for _ in 0..60 * 30 {
            sim.tick(1.0 / 60.0);
        }
        sim.camera_system().unwrap().charge
    };
    let normal = charged(false, false);
    assert!(
        (normal - 30.0 / config.recharge_seconds).abs() < 1e-3,
        "{normal}"
    );
    let fault = charged(true, false);
    assert!(
        (fault - normal * config.boiler_fault_charge).abs() < 1e-3,
        "{fault}"
    );
    let vented = charged(false, true);
    assert!(
        (vented - normal * config.boiler_vented_charge).abs() < 1e-3,
        "{vented}"
    );
}

fn electrics_damaged(sim: &Sim) -> bool {
    sim.camera_system().unwrap().damaged
}

#[test]
fn damaging_the_electrics_mid_watch_shows_no_signal_then_powers_down() {
    use tcs_sim::cameras::Power;
    let config = cameras_config();
    let mut sim = sim(31);
    let look = boot_cameras(&mut sim);
    sim.push_command(Command::DamageElectrics);
    watch(&mut sim, look, 0, 0.0);
    assert_eq!(sim.camera_feed(0).unwrap().power, Power::NoSignal);
    let off = until(&mut sim, 60.0, 3.0, |s| s.camera_feed(0).is_none()).expect("powers down");
    let expected = f64::from(config.no_signal_seconds);
    assert!((off - expected).abs() < 0.05, "NO SIGNAL for {off} s");
    let cameras = sim.camera_system().unwrap();
    assert_eq!(cameras.power, Power::Off);
    assert!(cameras.damaged && !cameras.can_start());
    // No charging while damaged.
    let charge = cameras.charge;
    until(&mut sim, 60.0, 10.0, |_| false);
    assert_eq!(sim.camera_system().unwrap().charge, charge);
    // The console offers nothing; damaged electrics count as busy.
    for _ in 0..30 {
        act(&mut sim, look.0, look.1, false, false);
    }
    assert!(sim.player_work(0).is_none());
}

#[test]
fn the_electrics_are_repaired_at_the_panel() {
    let config = cameras_config();
    let mut sim = sim(32);
    sim.push_command(Command::DamageElectrics);
    sim.tick(1.0 / 60.0);
    assert!(electrics_damaged(&sim));
    // A meter in front of the panel, facing it (starboard: yaw -90).
    let panel = Vec3::from(config.panel);
    stand(
        &mut sim,
        (f64::from(panel.x) - 1.0, 2.0, f64::from(panel.z)),
    );
    let eye = 2.0 + voyage_config().interact.eye_height;
    let look = (-std::f32::consts::FRAC_PI_2, (panel.y - eye).atan());
    for _ in 0..30 {
        act(&mut sim, look.0, look.1, false, false);
    }
    assert_eq!(
        sim.player_work(0).map(|w| w.job),
        Some(tcs_sim::interact::Job::RepairElectrics)
    );
    for _ in 0..((config.repair_seconds + 0.1) * 60.0) as usize {
        act(&mut sim, look.0, look.1, false, true);
    }
    assert!(!electrics_damaged(&sim), "repaired");
    assert!(sim.camera_system().unwrap().can_start());
    assert!(sim.player_work(0).is_none(), "nothing left to repair");
}

#[test]
fn an_ignored_boiler_venting_trips_the_electrics() {
    let mut sim = sim(33);
    for (_, b) in sim.world_mut().query::<&mut Boiler>().iter() {
        b.fault = true;
        b.pressure = 0.99;
    }
    until(&mut sim, 60.0, 10.0, |s| s.voyage_status().boiler_venting).expect("vents");
    assert!(electrics_damaged(&sim));
    assert!(sim.voyage_status().electrics_damaged);
}

#[test]
fn a_skeleton_can_go_for_the_panel_and_cut_the_feed() {
    use tcs_sim::cameras::Power;
    let mut config = sim_config(34);
    config.skeletons.panel_chance = 1.0;
    let mut sim = Sim::new(config).unwrap();
    sim.push_command(Command::SetSeaState("Calm".into()));
    let look = boot_cameras(&mut sim);
    sim.push_command(Command::SpawnSkeleton);
    // Watching all the while (the battery lasts two minutes; the panel
    // goes long before).
    let at = until(&mut sim, 60.0, 170.0, electrics_damaged).expect("the panel smashed");
    assert_eq!(
        sim.voyage_status().boiler_vents,
        0,
        "a skeleton did it, not the boiler"
    );
    eprintln!("the panel was smashed {at:.0} s after the skeleton came");
    assert_eq!(
        sim.camera_feed(0).unwrap().power,
        Power::NoSignal,
        "after {at:.0} s"
    );
    // Its job done, it goes for the cargo instead.
    until(&mut sim, 60.0, 2.0, |_| false);
    assert!(sim.camera_feed(0).is_none());
    let mut view = Vec::new();
    sim.skeletons(&mut view);
    assert!(
        view.iter()
            .all(|s| s.phase != tcs_sim::skeleton::SkeletonPhase::Smashing)
    );
    let _ = look;
}

/// The light switch on the bridge (D-096): a press flips it, holding
/// doesn't keep flipping it, and it works with a weapon out.
#[test]
fn the_bridge_switch_puts_the_lights_out_and_on() {
    let mut sim = sim(16);
    sim.push_command(Command::SetSeaState("Calm".into()));
    let feet = (2.0, 5.0, 13.4);
    stand(&mut sim, feet);
    let switch = Vec3::from(voyage_config().lights.switches[0].position);
    let eye = Vec3::new(feet.0 as f32, feet.1 as f32 + 1.6, feet.2 as f32);
    let to = switch - eye;
    let yaw = (-to.x).atan2(-to.z);
    let pitch = (to.y / to.length()).asin();
    for _ in 0..30 {
        act(&mut sim, yaw, pitch, false, false);
    }
    let work = sim.player_work(0).expect("facing the switch");
    assert_eq!(work.job, tcs_sim::interact::Job::LightsOff { switch: 0 });
    assert!(work.hands_free);
    // Held for a second: one flip.
    for _ in 0..60 {
        act(&mut sim, yaw, pitch, false, true);
    }
    assert!(!sim.ship_lights().is_on(0), "out");
    assert!(
        sim.ship_lights().is_on(1),
        "the lights below deck are still on"
    );
    assert_eq!(
        sim.player_work(0).unwrap().job,
        tcs_sim::interact::Job::LightsOn { switch: 0 }
    );
    act(&mut sim, yaw, pitch, false, false);
    // With the flintlock out, a press still works.
    act(&mut sim, yaw, pitch, true, false);
    for _ in 0..30 {
        act(&mut sim, yaw, pitch, false, false);
    }
    assert!(!sim.arms(0).unwrap().hands_free());
    act(&mut sim, yaw, pitch, false, true);
    assert!(sim.ship_lights().is_on(0), "on again");
}

/// The switch below deck (D-105), by the aft hatch ladder: a press puts out
/// only the lights below deck.
#[test]
fn the_switch_below_deck_works_only_its_lights() {
    let mut sim = sim(16);
    sim.push_command(Command::SetSeaState("Calm".into()));
    let feet = (-3.6, -1.8, 4.8);
    stand(&mut sim, feet);
    let switch = Vec3::from(voyage_config().lights.switches[1].position);
    let eye = Vec3::new(feet.0 as f32, feet.1 as f32 + 1.6, feet.2 as f32);
    let to = switch - eye;
    let yaw = (-to.x).atan2(-to.z);
    let pitch = (to.y / to.length()).asin();
    for _ in 0..30 {
        act(&mut sim, yaw, pitch, false, false);
    }
    let work = sim.player_work(0).expect("facing the switch below deck");
    assert_eq!(work.job, tcs_sim::interact::Job::LightsOff { switch: 1 });
    act(&mut sim, yaw, pitch, false, true);
    act(&mut sim, yaw, pitch, false, false);
    let lights = sim.ship_lights();
    assert!(lights.is_on(0) && !lights.is_on(1));
    assert!(sim.lights_on(), "the bridge's lights are still on");
    assert_eq!(sim.voyage_status().switches_on, 0b01);
}

fn jerry_phase(sim: &Sim) -> JerryPhase {
    sim.voyage_status().jerry
}

/// Jerry (D-093): with the lights on he sees the ship, comes in, and
/// breathes fire along it. Everything breaks, the player out on deck blacks
/// out (for less time than a skeleton's), the one on the bridge doesn't,
/// and no skeletons come while he is about. The same at 30 and 60 Hz.
#[test]
fn jerry_breathes_fire_on_a_lit_ship() {
    let jerry: JerryConfig =
        engine_core::config::load_ron(&config_dir().join("jerry.ron")).unwrap();
    let mut breaths = Vec::new();
    for hz in [30.0, 60.0] {
        let mut sim = sim(12);
        // Player 1 stays on the bridge, under its roof.
        sim.push_command(Command::AddPlayer { player: 1 });
        sim.push_command(Command::SummonJerry);
        sim.tick(1.0 / hz);
        assert_eq!(jerry_phase(&sim), JerryPhase::Passing);
        stand(&mut sim, (0.0, 2.0, -3.0)); // out on the main deck
        let spawned = sim.voyage_status().skeletons_spawned;
        let at = until(&mut sim, hz, 180.0, |s| {
            s.voyage_status().jerry_breaths == 1
        })
        .expect("he breathed fire");
        assert!(at > 40.0, "time to get to the lights: {at} s");
        let s = sim.voyage_status();
        assert!(s.lights_on);
        assert!(s.electrics_damaged);
        assert!(
            s.crates_loose >= jerry.loosened_crates.0,
            "{} loose",
            s.crates_loose
        );
        assert!(
            (s.compass_error_degrees.abs() - jerry.compass_error_degrees).abs() < 0.5,
            "COMPASS off by {}",
            s.compass_error_degrees
        );
        assert_eq!(
            s.skeletons_spawned, spawned,
            "no skeletons while he's about"
        );
        assert!(sim.health(0).unwrap().blacked_out(), "out on deck");
        assert!(
            !sim.health(1).unwrap().blacked_out(),
            "sheltered on the bridge"
        );
        let out =
            until(&mut sim, hz, 60.0, |s| !s.health(0).unwrap().blacked_out()).expect("came to");
        assert!(
            (out - f64::from(jerry.blackout_seconds)).abs() < 0.2,
            "out for {out} s"
        );
        until(&mut sim, hz, 60.0, |s| jerry_phase(s) == JerryPhase::Gone).expect("he left");
        assert_eq!(
            sim.voyage_status().crates_intact,
            sim.voyage_status().crates_total
        );
        breaths.push(at);
    }
    eprintln!("breath after {breaths:.1?} s (30, 60 Hz)");
    assert!((breaths[0] - breaths[1]).abs() < 0.2, "{breaths:?}");
}

/// A dark ship he never passes close to rides out his visit.
#[test]
fn a_dark_ship_rides_out_jerrys_visit() {
    let mut config = sim_config(13);
    config.jerry.pass_distance = (250.0, 250.0);
    let mut sim = Sim::new(config).unwrap();
    sim.push_command(Command::SetLights(false));
    sim.push_command(Command::SummonJerry);
    let gone = until(&mut sim, 60.0, 300.0, |s| {
        s.ticks() > 1 && jerry_phase(s) == JerryPhase::Gone
    })
    .expect("he left");
    let s = sim.voyage_status();
    assert!(!s.lights_on);
    assert_eq!(s.jerry_breaths, 0);
    assert!(!s.electrics_damaged);
    assert!(gone > 80.0, "a whole pass: {gone} s");
    assert_eq!(sim.jerry().unwrap().suspicion, 0.0);
}

/// A shot fired on the ship reaches him: with the lights off, he sees the
/// ship for a moment.
#[test]
fn a_shot_gives_a_dark_ship_away() {
    let mut config = sim_config(14);
    config.jerry.pass_distance = (250.0, 250.0);
    let mut sim = Sim::new(config).unwrap();
    sim.push_command(Command::SetLights(false));
    sim.push_command(Command::SummonJerry);
    // Within his lit sight, out of his dark sight.
    until(&mut sim, 60.0, 60.0, |s| {
        s.jerry().unwrap().distance < 330.0
    })
    .expect("passing");
    assert!(!sim.jerry().unwrap().sees_ship);
    // Draw, then fire at the floor.
    act(&mut sim, 0.0, -1.2, true, false);
    for _ in 0..30 {
        act(&mut sim, 0.0, -1.2, false, false);
    }
    act(&mut sim, 0.0, -1.2, true, false);
    assert_eq!(sim.arms(0).unwrap().shots, 1);
    act(&mut sim, 0.0, -1.2, false, false);
    let j = sim.jerry().unwrap();
    assert!(j.sees_ship && j.suspicion > 0.0, "{j:?}");
}

/// His visit comes on the nights the schedule says, when it says; sailing
/// again turns the lights back on and sends him away.
#[test]
fn jerry_comes_when_the_night_says_and_not_in_port() {
    let at = (1..50)
        .map(|seed| {
            let s = sim(seed);
            let at = s
                .world()
                .query::<&Voyage>()
                .iter()
                .next()
                .unwrap()
                .1
                .jerry_at;
            (seed, at)
        })
        .collect::<Vec<_>>();
    let nights = at.iter().filter(|(_, a)| a.is_some()).count();
    assert!((25..=45).contains(&nights), "{nights} of 49 nights");
    let (seed, when) = at.iter().find_map(|&(s, a)| a.map(|a| (s, a))).unwrap();
    let mut sim = sim(seed);
    until(&mut sim, 30.0, 1200.0, |s| {
        jerry_phase(s) != JerryPhase::Gone
    })
    .expect("he came");
    let progress = sim.voyage_status().progress;
    assert!(
        (progress - when).abs() < 0.001,
        "at {progress}, scheduled {when}"
    );

    sim.push_command(Command::SetLights(false));
    arrive(&mut sim, |_| {});
    assert_eq!(jerry_phase(&sim), JerryPhase::Gone, "not in port");
    sim.push_command(Command::SailAgain);
    sim.tick(1.0 / 60.0);
    assert!(sim.voyage_status().lights_on, "lights on at dusk");
}

/// A snapshot in the middle of his visit continues exactly.
#[test]
fn a_snapshot_during_jerrys_visit_continues_exactly() {
    let mut a = sim(15);
    a.push_command(Command::SummonJerry);
    for _ in 0..60 * 40 {
        a.tick(1.0 / 60.0);
    }
    let saved = a.snapshot().unwrap();
    let mut b = sim(98);
    b.restore(&saved).unwrap();
    for _ in 0..60 * 40 {
        a.tick(1.0 / 60.0);
        b.tick(1.0 / 60.0);
    }
    assert_eq!(a.jerry(), b.jerry());
    assert_eq!(a.voyage_status(), b.voyage_status());
}

/// Pacing (D-081): how much of the night is quiet with a stand-in crew that
/// deals with things after a human-ish delay. Prints quiet time per phase
/// for a few seeds, with a crew that puts the lights out `lights_off` s after
/// Jerry's glow shows (in time, and too late; D-098) and turns them on again
/// `LIGHTS_ON` s after he is gone. Run with
/// `cargo test -p tcs-sim --test voyage pacing -- --ignored --nocapture`.
#[test]
#[ignore]
fn pacing_report() {
    use std::collections::HashMap;
    let config = voyage_config();
    // Seconds a crew takes to deal with each thing once it needs them.
    const SKELETON: f64 = 25.0; // after it boards: get there and shoot
    const BOILER: f64 = 30.0;
    const COMPASS: f64 = 20.0;
    const CRATES: f64 = 30.0;
    const ELECTRICS: f64 = 40.0; // to the cabin, then four seconds' repair
    const LIGHTS_ON: f64 = 5.0;
    let dt = 1.0 / 30.0;
    for lights_off in [15.0, 60.0] {
        eprintln!("crew puts the lights out {lights_off} s after the glow:");
        for seed in 1..=5 {
            let mut sim = sim(seed);
            let (mut jerry_since, mut gone_since) = (None, None);
            let mut aboard_since: HashMap<(u32, u32), f64> = HashMap::new();
            let (mut boiler_since, mut compass_since, mut crates_since) = (None, None, None);
            let mut electrics_since = None;
            let phases = config.phases.len();
            let (mut busy, mut total) = (vec![0.0; phases], vec![0.0; phases]);
            let mut skeletons = 0;
            let mut t = 0.0;
            while !sim.voyage_status().arrived && t < config.length_seconds * 2.0 {
                sim.tick(dt);
                t += dt;
                let s = sim.voyage_status();
                let compass = s.compass_error_degrees.abs() >= config.compass.attention_degrees;
                let need = compass
                    || s.boiler_fault
                    || s.crates_loose > 0
                    || s.electrics_damaged
                    || s.jerry != JerryPhase::Gone
                    || s.skeletons_climbing + s.skeletons_aboard > 0;
                total[s.phase] += dt;
                if need {
                    busy[s.phase] += dt;
                }
                skeletons = s.skeletons_spawned;
                // The crew, after its delays.
                let since = |flag: bool, since: &mut Option<f64>| -> bool {
                    match (flag, *since) {
                        (false, _) => {
                            *since = None;
                            false
                        }
                        (true, None) => {
                            *since = Some(t);
                            false
                        }
                        (true, Some(t0)) => t - t0 >= 0.0,
                    }
                };
                // The lights: out a while after his glow shows, on again a while
                // after he is gone.
                let about = s.jerry != JerryPhase::Gone;
                if since(about, &mut jerry_since)
                    && t - jerry_since.unwrap() >= lights_off
                    && s.lights_on
                {
                    sim.push_command(Command::SetLights(false));
                }
                if since(!about && !s.lights_on, &mut gone_since)
                    && t - gone_since.unwrap() >= LIGHTS_ON
                {
                    sim.push_command(Command::SetLights(true));
                }
                let world = sim.world_mut();
                if since(s.boiler_fault, &mut boiler_since) && t - boiler_since.unwrap() >= BOILER {
                    for (_, b) in world.query::<&mut Boiler>().iter() {
                        b.fault = false;
                    }
                }
                if since(s.electrics_damaged, &mut electrics_since)
                    && t - electrics_since.unwrap() >= ELECTRICS
                {
                    for (_, c) in world.query::<&mut tcs_sim::cameras::CameraSystem>().iter() {
                        c.repair();
                    }
                }
                if since(compass, &mut compass_since) && t - compass_since.unwrap() >= COMPASS {
                    for (_, c) in world.query::<&mut Compass>().iter() {
                        c.error_degrees = 0.0;
                        c.hold = 25.0;
                    }
                }
                if since(s.crates_loose > 0, &mut crates_since)
                    && t - crates_since.unwrap() >= CRATES
                {
                    for (_, c) in world.query::<&mut Crate>().iter() {
                        if c.intact {
                            c.lashing = 1.0;
                        }
                    }
                }
                let mut gone = Vec::new();
                for (e, sk) in world.query::<&Skeleton>().iter() {
                    if sk.aboard() {
                        let t0 = *aboard_since.entry((e.index(), e.generation())).or_insert(t);
                        if t - t0 >= SKELETON {
                            gone.push(e);
                        }
                    }
                }
                for e in gone {
                    engine_scene::despawn_recursive(world, e);
                }
            }
            let quiet: Vec<String> = config
                .phases
                .iter()
                .zip(busy.iter().zip(&total))
                .map(|(p, (b, t))| format!("{} {:.0}%", p.name, 100.0 * (1.0 - b / t.max(1e-9))))
                .collect();
            let all = 1.0 - busy.iter().sum::<f64>() / total.iter().sum::<f64>();
            let s = sim.voyage_status();
            let jerry = sim.jerry().unwrap();
            eprintln!(
                "  seed {seed}: quiet {:.0}% ({}); {skeletons} skeletons; {} of {} crates; Jerry: {} visit, {} breath",
                all * 100.0,
                quiet.join(", "),
                s.crates_intact,
                s.crates_total,
                jerry.visits,
                jerry.breaths,
            );
        }
    }
}
