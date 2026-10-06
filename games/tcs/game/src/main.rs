//! The Cursed Sea executable.

use engine_app::{AppContext, AppInfo, Game};
use engine_platform::InputState;
use engine_render_api::RenderSnapshot;
use tcs_sim::Sim;

struct Tcs {
    sim: Sim,
    /// Palette index of the night sky color, until there is a real scene.
    night: u8,
}

impl Tcs {
    fn new(ctx: &AppContext) -> anyhow::Result<Self> {
        let look = ctx.look();
        // The darkest color of the sky ramp (or of the first ramp, with the
        // fallback look).
        let ramp = look.ramp_id("sky").unwrap_or(0);
        let night = *look.ramps()[ramp as usize].colors.last().unwrap_or(&0);
        Ok(Self {
            sim: Sim::new(),
            night,
        })
    }
}

impl Game for Tcs {
    fn tick(&mut self, dt: f64, _input: &InputState) {
        self.sim.tick(dt);
    }

    fn extract(&mut self, _alpha: f32, snapshot: &mut RenderSnapshot) {
        snapshot.clear_color = self.night;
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
