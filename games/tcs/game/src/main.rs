//! The Cursed Sea executable.

mod look_test;

use engine_app::{AppContext, AppInfo, Game};
use engine_assets::{Assets, Mesh};
use engine_platform::InputState;
use engine_render_api::RenderSnapshot;
use tcs_sim::Sim;

use crate::look_test::{LookTest, LookTestConfig};

struct Tcs {
    sim: Sim,
    /// Length of the last sim tick, for interpolating time between ticks.
    last_dt: f64,
    scene: LookTest,
}

impl Tcs {
    fn new(ctx: &AppContext) -> anyhow::Result<Self> {
        let config: LookTestConfig = ctx.load_config("look_test.ron")?;
        Ok(Self {
            sim: Sim::new(),
            last_dt: 0.0,
            scene: LookTest::new(config, ctx.look()),
        })
    }
}

impl Game for Tcs {
    fn tick(&mut self, dt: f64, _input: &InputState) {
        self.sim.tick(dt);
        self.last_dt = dt;
    }

    fn extract(&mut self, alpha: f32, snapshot: &mut RenderSnapshot) {
        let t = self.sim.elapsed_seconds() + f64::from(alpha) * self.last_dt;
        self.scene.extract(t, snapshot);
    }

    fn meshes(&self) -> &Assets<Mesh> {
        self.scene.meshes()
    }
}

fn main() -> anyhow::Result<()> {
    let info = AppInfo {
        name: "TCS",
        title: "The Cursed Sea",
        version: env!("CARGO_PKG_VERSION"),
    };
    engine_app::run(info, Tcs::new)?;
    Ok(())
}
