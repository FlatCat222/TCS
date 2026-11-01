//! The ship's baked light (D-105, D-108): the lamps in `ship.ron` and the
//! open sky, baked at the corners of the ship's surfaces by
//! `engine-light-bake`.
//!
//! Channel 0 is the sky; each light switch in `voyage.ron` has channel
//! `1 + its index`, holding the light of every lamp it works. The bake is
//! shipped in `assets/light/ship.bake` with a key: a hash of everything it
//! depends on (the layout's solids, ladders, and lamps, the switches, the cell size,
//! the bake settings, and [`BAKE_VERSION`]). When the key no longer matches
//! (or the file is missing), the game bakes at startup instead, and says so
//! in the log. `UPDATE_BAKE=1 cargo test -p tcs-game shipped_light_bake`
//! rewrites the file.
//!
//! The bake also holds a grid of light through the ship (D-110), points
//! `grid_spacing` apart, for lighting what isn't baked: figures, crates,
//! instruments, and the weapon in hand.

use std::path::Path;

use engine_assets::{LIGHT_CHANNELS, LightBake, LightGrid, format};
use engine_core::math::{Mat4, Vec3};
use engine_light_bake::{BakeSettings, PointLight, Surface};
use serde::{Deserialize, Serialize};
use tcs_sim::layout::ShipLayout;
use tcs_sim::systems::LightsConfig;

use crate::look_test::LookTest;

/// Where the bake is kept, under the assets folder.
pub const BAKE_FILE: &str = "light/ship.bake";

/// Bumped whenever the way light is baked changes, so older bakes go stale.
pub const BAKE_VERSION: u32 = 2;

/// How the ship's light is baked (`look_test.ron`, `bake`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BakeConfig {
    /// Rays per corner for the sky's share (more is smoother, slower).
    pub sky_rays: u32,
    /// A sky ray this far without hitting the ship has reached the sky, m.
    pub sky_distance: f32,
    /// Rays start this far off a surface so it doesn't shade itself, m.
    pub offset: f32,
    /// Meters between the points of the grid of light that lights what
    /// isn't baked: figures, crates, instruments, the weapon in hand (D-110).
    pub grid_spacing: f32,
}

impl Default for BakeConfig {
    fn default() -> Self {
        Self {
            sky_rays: 64,
            sky_distance: 200.0,
            offset: 0.01,
            grid_spacing: 1.0,
        }
    }
}

/// Where a bake came from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BakeSource {
    /// Read from the shipped file.
    Loaded,
    /// Baked at startup (the file was missing or stale), taking this long.
    Baked { seconds: f32 },
}

/// The bake's key for these inputs.
pub fn key(layout: &ShipLayout, switches: &LightsConfig, cell: f32, config: &BakeConfig) -> u64 {
    let names: Vec<&str> = switches.switches.iter().map(|s| s.name.as_str()).collect();
    let inputs = format!(
        "{BAKE_VERSION} {:?} {:?} {:?} {names:?} {cell:?} {config:?}",
        layout.solids, layout.ladders, layout.lamps
    );
    engine_assets::light::stable_hash(inputs.as_bytes())
}

/// Bakes the ship's light now.
pub fn bake(
    scene: &LookTest,
    layout: &ShipLayout,
    switches: &LightsConfig,
    config: &BakeConfig,
    key: u64,
) -> LightBake {
    let surfaces: Vec<Surface<'_>> = scene
        .baked_surfaces()
        .map(|(mesh, center)| Surface {
            mesh,
            to_bake: Mat4::from_translation(center),
        })
        .collect();
    let lights: Vec<PointLight> = layout
        .lamps
        .iter()
        .filter_map(|lamp| {
            let channel = 1 + switches.switch_index(&lamp.switch)?;
            if channel >= LIGHT_CHANNELS {
                tracing::warn!(lamp = %lamp.name, "too many switches to bake this lamp's light");
                return None;
            }
            Some(PointLight {
                position: lamp.position.into(),
                strength: lamp.strength,
                reach: lamp.reach,
                channel,
            })
        })
        .collect();
    let settings = BakeSettings {
        sky: true,
        sky_rays: config.sky_rays,
        sky_distance: config.sky_distance,
        offset: config.offset,
    };
    let mut bake = engine_light_bake::bake(&surfaces, &lights, &settings, key);
    let mut grid = light_grid(layout, config.grid_spacing);
    engine_light_bake::bake_grid(&mut grid, &surfaces, &lights, &settings);
    bake.grid = Some(grid);
    bake
}

/// Grid points this close to a solid count as inside it, meters: rays from
/// right on a surface could miss it or hit it.
const GRID_CLEARANCE: f32 = 0.05;

/// A dark grid over the whole ship, in ship space (D-110), with the points
/// inside (or right on) a solid closed.
fn light_grid(layout: &ShipLayout, spacing: f32) -> LightGrid {
    let boxes: Vec<(Vec3, Vec3)> = layout
        .solids
        .iter()
        .map(|s| (Vec3::from(s.min), Vec3::from(s.max)))
        .collect();
    let (min, max) = boxes.iter().fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(lo, hi), &(a, b)| (lo.min(a), hi.max(b)),
    );
    if min.x > max.x {
        return LightGrid::covering(Vec3::ZERO, Vec3::ZERO, spacing);
    }
    let mut grid = LightGrid::covering(min - spacing, max + spacing, spacing);
    for i in 0..grid.len() {
        let p = grid.point(i);
        grid.open[i] = !boxes.iter().any(|&(a, b)| {
            let (a, b) = (a - GRID_CLEARANCE, b + GRID_CLEARANCE);
            p.cmpgt(a).all() && p.cmplt(b).all()
        });
    }
    grid
}

/// The shipped bake if it matches these inputs, or a fresh one (logged).
pub fn load_or_bake(
    assets_dir: Option<&Path>,
    scene: &LookTest,
    layout: &ShipLayout,
    switches: &LightsConfig,
    cell: f32,
    config: &BakeConfig,
) -> (LightBake, BakeSource) {
    let key = key(layout, switches, cell, config);
    if let Some(bake) = assets_dir.and_then(|dir| read(&dir.join(BAKE_FILE))) {
        if bake.key == key && bake.meshes.len() == scene.baked_surfaces().count() {
            return (bake, BakeSource::Loaded);
        }
        tracing::warn!("the shipped light bake is stale; baking at startup");
    } else {
        tracing::warn!("no shipped light bake; baking at startup");
    }
    let start = std::time::Instant::now();
    let bake = bake(scene, layout, switches, config, key);
    let seconds = start.elapsed().as_secs_f32();
    tracing::info!(
        seconds,
        "light baked (run `UPDATE_BAKE=1 cargo test -p tcs-game shipped_light_bake` to ship it)"
    );
    (bake, BakeSource::Baked { seconds })
}

fn read(path: &Path) -> Option<LightBake> {
    let bytes = std::fs::read(path).ok()?;
    match format::read_light_bake(&bytes) {
        Ok(bake) => Some(bake),
        Err(e) => {
            tracing::warn!(error = %e, path = %path.display(), "unreadable light bake");
            None
        }
    }
}

/// Writes `bake` to `path` (making its folder). Only the test that ships the
/// bake writes it.
#[cfg(test)]
pub fn write(path: &Path, bake: &LightBake) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let bytes = format::write_light_bake(bake).map_err(std::io::Error::other)?;
    std::fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render_api::{Look, LookConfig};
    use tcs_sim::ship::ShipConfig;
    use tcs_sim::voyage::VoyageConfig;

    use crate::look_test::LookTestConfig;

    fn root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
    }

    fn load<T: serde::de::DeserializeOwned>(file: &str) -> T {
        engine_core::config::load_ron(&root().join("config").join(file)).unwrap()
    }

    /// The shipped bake matches the config (like a golden image): when it
    /// doesn't, rewrite it with `UPDATE_BAKE=1 cargo test -p tcs-game
    /// shipped_light_bake` (and look at the game before committing).
    #[test]
    fn shipped_light_bake_is_current() {
        let look = Look::new(&load::<LookConfig>("look.ron")).unwrap();
        let ship: ShipConfig = load("ship.ron");
        let voyage: VoyageConfig = load("voyage.ron");
        let config: LookTestConfig = load("look_test.ron");
        let (cell, bake_config) = (config.light_cell, config.bake.clone());
        let scene = LookTest::new(config, &look, &ship.layout);
        let key = key(&ship.layout, &voyage.lights, cell, &bake_config);
        let path = root().join("assets").join(BAKE_FILE);
        if std::env::var_os("UPDATE_BAKE").is_some() {
            let start = std::time::Instant::now();
            let fresh = bake(&scene, &ship.layout, &voyage.lights, &bake_config, key);
            eprintln!(
                "baked in {:.2} s: {} surfaces, {} corners, {} KB",
                start.elapsed().as_secs_f32(),
                fresh.meshes.len(),
                fresh.meshes.iter().map(Vec::len).sum::<usize>(),
                fresh.bytes() / 1024
            );
            write(&path, &fresh).unwrap();
        }
        let shipped = read(&path).expect("a shipped bake (UPDATE_BAKE=1 to make one)");
        assert_eq!(
            shipped.key, key,
            "the shipped light bake is stale: UPDATE_BAKE=1 cargo test -p tcs-game shipped_light_bake"
        );
        assert_eq!(shipped.meshes.len(), scene.baked_surfaces().count());
        for ((mesh, _), lit) in scene.baked_surfaces().zip(&shipped.meshes) {
            assert_eq!(mesh.vertices.len(), lit.len());
        }
    }

    /// The bake reads as the ship should: the open deck sees the sky, the
    /// hold doesn't, and the lamps below light the hold's floor.
    #[test]
    fn the_hold_is_dark_to_the_sky_and_lit_by_its_lamp() {
        let look = Look::new(&load::<LookConfig>("look.ron")).unwrap();
        let ship: ShipConfig = load("ship.ron");
        let voyage: VoyageConfig = load("voyage.ron");
        let config: LookTestConfig = load("look_test.ron");
        let scene = LookTest::new(config, &look, &ship.layout);
        let bake = read(&root().join("assets").join(BAKE_FILE)).expect("a shipped bake");
        let below = 1 + voyage.lights.switch_index("below deck").unwrap();
        // Corners on top of a solid, by solid name: their levels in a channel.
        let on_top = |name: &str, channel: usize| {
            let index = ship
                .layout
                .solids
                .iter()
                .filter(|s| s.material != "lantern")
                .position(|s| s.name == name)
                .unwrap();
            let (mesh, _) = scene.baked_surfaces().nth(index).unwrap();
            let up: Vec<f32> = mesh
                .vertices
                .iter()
                .zip(&bake.meshes[index])
                .filter(|(v, _)| v.normal[1] > 100)
                .map(|(_, lit)| f32::from(lit[channel]) / 255.0)
                .collect();
            up
        };
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let share_dark = |v: &[f32]| v.iter().filter(|l| **l < 0.1).count() as f32 / v.len() as f32;
        let deck_sky = mean(&on_top("deck_mid", 0));
        let floor_sky = on_top("hull_bottom", 0);
        let (hold_sky, hold_dark) = (mean(&floor_sky), share_dark(&floor_sky));
        let hold_lamp = on_top("hull_bottom", below).into_iter().fold(0.0, f32::max);
        let deck_lamp = mean(&on_top("deck_mid", below));
        eprintln!(
            "sky: deck {deck_sky:.2}, lower deck floor {hold_sky:.2} ({:.0}% of it under 0.1); lights below: lower deck floor up to {hold_lamp:.2}, main deck {deck_lamp:.2}",
            hold_dark * 100.0
        );
        // The open deck sees most of the sky (the rails and rigging take some).
        assert!(deck_sky > 0.7, "{deck_sky}");
        // Below deck sees the sky only under and near the hatches.
        assert!(hold_sky < 0.15, "{hold_sky}");
        assert!(hold_dark > 0.8, "{hold_dark}");
        assert!(hold_lamp > 0.2, "{hold_lamp}");
        assert_eq!(deck_lamp, 0.0, "the deck isn't lit from below it");
    }

    /// The grid of light (D-110) reads as the ship should: lit beside the
    /// hold's lamp by the switch below, the main deck by the bridge switch
    /// and not from below, and nothing from the lamps out at sea.
    #[test]
    fn the_grid_lights_figures_by_where_they_stand() {
        let ship: ShipConfig = load("ship.ron");
        let voyage: VoyageConfig = load("voyage.ron");
        let bake = read(&root().join("assets").join(BAKE_FILE)).expect("a shipped bake");
        let grid = bake.grid.as_ref().expect("a grid of light");
        let bridge = 1 + voyage.lights.switch_index("bridge").unwrap();
        let below = 1 + voyage.lights.switch_index("below deck").unwrap();
        let lamp = |name: &str| {
            let l = ship.layout.lamps.iter().find(|l| l.name == name).unwrap();
            Vec3::from(l.position)
        };
        let closed = grid.open.iter().filter(|o| !**o).count();
        eprintln!(
            "grid: {:?} points, {} closed, {} KB",
            grid.size,
            closed,
            grid.bytes() / 1024
        );
        assert!(closed > 0 && closed < grid.len() / 2, "{closed}");

        // A skeleton's middle a meter from the hold lamp, below it.
        let hold = grid.sample(lamp("hold_lamp") + Vec3::new(1.0, -0.6, 0.0));
        assert!(hold[below] > 0.3, "{hold:?}");
        assert_eq!(hold[bridge], 0.0, "the deck lights don't reach the hold");
        // On the main deck by an aft rail lantern.
        let deck = grid.sample(lamp("rail_lantern_port_aft") + Vec3::new(1.5, -0.8, 0.0));
        assert!(deck[bridge] > 0.3, "{deck:?}");
        assert_eq!(deck[below], 0.0, "the lights below don't reach the deck");
        assert!(deck[0] > 0.5, "the open deck sees the sky: {deck:?}");
        // Well off the ship: nothing.
        assert_eq!(
            grid.sample(Vec3::new(40.0, 2.0, 0.0)),
            [0.0; LIGHT_CHANNELS]
        );
    }
}
