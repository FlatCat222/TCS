//! Whole voyages, headless (D-076): a perfect crew arrives at dawn, a crew
//! that neglects everything arrives late but within bounds, players work on
//! things through commands, and results agree at 30 and 60 Hz.

use std::path::Path;

use engine_core::math::{DVec3, Vec2};
use engine_scene::Transform;
use tcs_sim::player::PlayerCommand;
use tcs_sim::sea::{SeaStates, SeaStatesConfig};
use tcs_sim::systems::{Boiler, Compass, Crate};
use tcs_sim::voyage::VoyageConfig;
use tcs_sim::{Command, Sim, SimConfig};

fn config_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../config")
}

fn voyage_config() -> VoyageConfig {
    engine_core::config::load_ron(&config_dir().join("voyage.ron")).unwrap()
}

fn sim(seed: u64) -> Sim {
    let dir = config_dir();
    let seas: SeaStatesConfig = engine_core::config::load_ron(&dir.join("sea_states.ron")).unwrap();
    Sim::new(SimConfig {
        seas: SeaStates::new(&seas).unwrap(),
        ship: engine_core::config::load_ron(&dir.join("ship.ron")).unwrap(),
        player: engine_core::config::load_ron(&dir.join("player.ron")).unwrap(),
        voyage: voyage_config(),
        seed,
    })
    .unwrap()
}

/// A crew that does every job the moment it comes up (written straight into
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
    // Let it drift for a minute.
    for _ in 0..60 * 60 {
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
