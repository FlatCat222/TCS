//! The Cursed Sea executable.

mod look_test;

use engine_app::{AppContext, AppInfo, Game};
use engine_assets::{Assets, Mesh};
use engine_core::memory::{self, Category};
use engine_ecs::World;
use engine_platform::{InputEvent, InputState, KeyCode};
use engine_render_api::RenderSnapshot;
use engine_scene::GlobalTransform;
use tcs_sim::sea::{SeaStates, SeaStatesConfig};
use tcs_sim::ship::ShipConfig;
use tcs_sim::{Command, Sim, SimConfig};

use crate::look_test::{LookTest, LookTestConfig};

/// Developer keys that switch the sea state: the first, second, and third
/// state in `config/sea_states.ron` (Calm, Moderate, Storm).
const SEA_STATE_KEYS: [KeyCode; 3] = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3];

struct Tcs {
    sim: Sim,
    /// Length of the last sim tick, for interpolating time between ticks.
    last_dt: f64,
    scene: LookTest,
}

impl Tcs {
    fn new(ctx: &AppContext) -> anyhow::Result<Self> {
        let _memory = memory::scope(Category::Sim);
        let seas: SeaStatesConfig = ctx.load_config("sea_states.ron")?;
        let seas = SeaStates::new(&seas)?;
        tracing::info!(sea_state = %seas.initial().name, "sea");
        let ship: ShipConfig = ctx.load_config("ship.ron")?;
        let scene: LookTestConfig = ctx.load_config("look_test.ron")?;
        let mut scene = LookTest::new(scene, ctx.look(), &ship.layout);
        let sim = Sim::new(SimConfig { seas, ship })?;
        scene.tick(&ship_pose(&sim));
        Ok(Self {
            sim,
            last_dt: 0.0,
            scene,
        })
    }
}

/// The sim ship's world transform.
fn ship_pose(sim: &Sim) -> GlobalTransform {
    sim.world()
        .get::<GlobalTransform>(sim.ship())
        .map(|g| *g)
        .unwrap_or_default()
}

impl Game for Tcs {
    fn tick(&mut self, dt: f64, _input: &InputState) {
        self.sim.tick(dt);
        self.scene.tick(&ship_pose(&self.sim));
        self.last_dt = dt;
    }

    fn input_event(&mut self, event: &InputEvent) {
        if let InputEvent::Key {
            code,
            pressed: true,
            repeat: false,
        } = *event
            && let Some(i) = SEA_STATE_KEYS.iter().position(|&k| k == code)
            && let Some(state) = self.sim.sea_states().all().get(i)
        {
            self.sim
                .push_command(Command::SetSeaState(state.name.clone()));
        }
    }

    fn extract(&mut self, alpha: f32, snapshot: &mut RenderSnapshot) {
        // Entities are drawn `alpha` of the way from the previous tick to the
        // latest one, so the sea and sky use that same moment.
        let t = self.sim.elapsed_seconds() - f64::from(1.0 - alpha) * self.last_dt;
        self.scene.extract(alpha, t, self.sim.sea(), snapshot);
    }

    fn meshes(&self) -> &Assets<Mesh> {
        self.scene.meshes()
    }

    fn worlds(&mut self) -> Vec<(&'static str, &mut World)> {
        vec![
            ("sim", self.sim.world_mut()),
            ("scene", self.scene.world_mut()),
        ]
    }
}

/// Counts game-owned memory by category for the inspector (developer builds
/// only, D-059).
#[cfg(feature = "dev-tools")]
#[global_allocator]
static ALLOC: memory::CountingAllocator = memory::CountingAllocator;

fn main() -> anyhow::Result<()> {
    let info = AppInfo {
        name: "TCS",
        title: "The Cursed Sea",
        version: env!("CARGO_PKG_VERSION"),
    };
    engine_app::run(info, Tcs::new)?;
    Ok(())
}
