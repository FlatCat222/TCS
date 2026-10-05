//! The Cursed Sea executable.

use engine_app::{AppContext, AppInfo, Game};
use engine_platform::InputState;
use tcs_sim::Sim;

struct Tcs {
    sim: Sim,
}

impl Tcs {
    fn new(_ctx: &AppContext) -> anyhow::Result<Self> {
        Ok(Self { sim: Sim::new() })
    }
}

impl Game for Tcs {
    fn tick(&mut self, dt: f64, _input: &InputState) {
        self.sim.tick(dt);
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
