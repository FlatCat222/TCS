//! Times the software renderer on a TCS-like night scene: a ship of 150
//! boxes, the full-size sea, sky, and stars, at 320x180.
//!
//! `cargo run -p engine-render-soft --release --example soft_bench`
//! Set `RAYON_NUM_THREADS=2` to approximate the reference dual-core CPU.
//! `NO_SKY=1`, `NO_WATER=1`, or `NO_MESH=1` leave a part out, to see what
//! each costs.

use std::time::Instant;

use engine_assets::{Assets, MeshBuilder};
use engine_core::math::{DVec3, EulerRot, Mat4, Quat, Vec3};
use engine_core::waves::{Wave, WaveSet};
use engine_render_api::{
    Camera, DrawItem, DryBox, Fog, Glow, Lighting, Look, LookConfig, RenderSnapshot, Renderer, Sky,
    Stars, Water,
};
use engine_render_soft::SoftRenderer;

const FRAMES: u32 = 300;

fn main() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/look.ron");
    let look = Look::new(&engine_core::config::load_ron::<LookConfig>(&path).unwrap()).unwrap();
    let ramp = |name| look.ramp_id(name).unwrap();

    // A boxy ship: hull walls, decks, and clutter.
    let mut b = MeshBuilder::new();
    for i in 0..150 {
        let f = i as f32;
        let at = Vec3::new(
            (f * 0.37).sin() * 2.5,
            (i % 3) as f32 * 2.4,
            (f * 0.11) % 14.0 - 7.0,
        );
        b.add_box(
            at,
            Vec3::new(1.2, 0.3 + (f * 0.7).cos().abs(), 1.0),
            ramp("wood"),
        );
    }
    let mut meshes = Assets::new();
    let ship_mesh = meshes.insert(b.build().unwrap());

    let waves = WaveSet::new(&[
        Wave {
            amplitude: 1.2,
            wavelength: 50.0,
            direction_degrees: 20.0,
            speed: 8.8,
            phase: 0.0,
        },
        Wave {
            amplitude: 0.6,
            wavelength: 23.0,
            direction_degrees: 70.0,
            speed: 6.0,
            phase: 1.0,
        },
        Wave {
            amplitude: 0.3,
            wavelength: 11.0,
            direction_degrees: -30.0,
            speed: 4.1,
            phase: 2.0,
        },
    ])
    .unwrap();
    let mut renderer = SoftRenderer::new(&look, (320, 180));
    let mut snapshot = RenderSnapshot::default();
    let start = Instant::now();
    let mut worst = 0.0f64;
    for frame in 0..FRAMES {
        let t = f64::from(frame) / 60.0;
        let eye = DVec3::new(1.0, 4.0, 6.0);
        let ship = Quat::from_euler(
            EulerRot::YXZ,
            0.0,
            (t * 0.7).sin() as f32 * 0.05,
            (t * 0.5).sin() as f32 * 0.08,
        );
        snapshot = RenderSnapshot {
            camera: Camera {
                world_position: eye,
                rotation: Quat::from_euler(EulerRot::YXZ, (t * 0.3) as f32, -0.1, 0.0),
                fov_y: 75f32.to_radians(),
                near: 0.05,
                far: 900.0,
            },
            draws: std::mem::take(&mut snapshot.draws),
            lighting: Lighting::default(),
            fog: Fog {
                start: 40.0,
                end: 400.0,
                color: look.ramp(ramp("sea"), 0).colors[3],
            },
            clear_color: 0,
            water: Some(Water {
                center: eye,
                waves,
                time: t,
                ramp: ramp("sea"),
                dry: Some(DryBox {
                    center: DVec3::ZERO,
                    rotation: ship,
                    half_extents: Vec3::new(4.0, 6.0, 8.0),
                }),
            }),
            sky: Some(Sky {
                ramp: ramp("sky"),
                gradient_degrees: 35.0,
                haze: 0.1,
                stars: Some(Stars {
                    ramp: ramp("stars"),
                    count: 900,
                    seed: 3,
                    min_elevation_degrees: 3.0,
                    visibility: 1.0,
                    twinkle_hz: 0.5,
                    time: t,
                }),
            }),
            // Jerry's glow at full strength (D-102): the costliest night, as
            // the camera turns past it.
            glow: Some(Glow {
                toward: Vec3::new(0.0, 0.0, -1.0),
                strength: 1.0,
                width_degrees: 70.0,
                height_degrees: 14.0,
                ramp: look.ramp_id("glow").unwrap_or(0),
            }),
            ui: Default::default(),
            vhs: None,
        };
        snapshot.draws.clear();
        snapshot.draws.push(DrawItem::new(
            ship_mesh,
            Mat4::from_rotation_translation(ship, (DVec3::ZERO - eye).as_vec3()),
        ));
        if std::env::var_os("NO_SKY").is_some() {
            snapshot.sky = None;
        }
        if std::env::var_os("NO_WATER").is_some() {
            snapshot.water = None;
        }
        if std::env::var_os("NO_MESH").is_some() {
            snapshot.draws.clear();
        }
        let f0 = Instant::now();
        renderer.render(&snapshot, &meshes).unwrap();
        worst = worst.max(f0.elapsed().as_secs_f64());
    }
    let avg = start.elapsed().as_secs_f64() / f64::from(FRAMES);
    println!(
        "{} threads: {:.2} ms average, {:.2} ms worst over {FRAMES} frames (budget 10 ms)",
        engine_core::jobs::thread_count(),
        avg * 1000.0,
        worst * 1000.0
    );
}
