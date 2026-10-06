//! The Cursed Sea executable.

mod look_test;

use engine_app::{AppContext, AppInfo, Game};
use engine_assets::{Assets, Mesh};
use engine_core::memory::{self, Category};
use engine_ecs::World;
use engine_platform::InputState;
use engine_render_api::RenderSnapshot;
use tcs_sim::Sim;
use tcs_sim::sea::{SeaStates, SeaStatesConfig};

use crate::look_test::{LookTest, LookTestConfig};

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
        let scene: LookTestConfig = ctx.load_config("look_test.ron")?;
        Ok(Self {
            sim: Sim::new(seas.initial().clone()),
            last_dt: 0.0,
            scene: LookTest::new(scene, ctx.look()),
        })
    }
}

impl Game for Tcs {
    fn tick(&mut self, dt: f64, _input: &InputState) {
        self.sim.tick(dt);
        self.scene.tick(self.sim.elapsed_seconds());
        self.last_dt = dt;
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

    fn world(&mut self) -> Option<&mut World> {
        Some(self.scene.world_mut())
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
