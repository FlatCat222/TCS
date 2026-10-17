//! Renders one full retro scene (sky, stars, sea with a dry box, meshes) on
//! the software renderer and on the wgpu retro path and compares them pixel
//! by pixel (handoff section 6). Skips when no GPU or fallback adapter
//! exists. Set ENGINE_GPU_BACKEND=gl to compare against OpenGL.

use std::path::Path;

use engine_assets::{Assets, mesh::cuboid};
use engine_core::math::{DVec3, EulerRot, Mat4, Quat, Vec3};
use engine_core::waves::{Wave, WaveSet};
use engine_presentation::{Gpu, readback};
use engine_render_api::{
    Camera, DrawItem, DryBox, Fog, Lighting, Look, LookConfig, RenderSnapshot, Renderer, Sky,
    Stars, Water,
};
use engine_render_soft::SoftRenderer;
use engine_render_wgpu::WgpuRenderer;

const SIZE: (u32, u32) = (320, 180);

fn tcs_look() -> Look {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/look.ron");
    let config: LookConfig = engine_core::config::load_ron(&path).unwrap();
    Look::new(&config).unwrap()
}

#[test]
fn software_and_wgpu_retro_frames_match() {
    let Some(gpu) = Gpu::headless() else {
        eprintln!("SKIPPED: no GPU or fallback adapter available");
        return;
    };
    eprintln!("comparing against {}", gpu.describe());
    let look = tcs_look();
    let ramp = |name| look.ramp_id(name).unwrap();
    let mut meshes = Assets::new();
    let hull = meshes.insert(cuboid(Vec3::new(6.0, 3.0, 16.0), ramp("wood")));
    let lamp = meshes.insert(cuboid(Vec3::splat(0.5), ramp("lantern")));

    let eye = DVec3::new(3.0, 4.5, 14.0);
    let ship = DVec3::new(0.0, 0.5, 0.0);
    let ship_rotation = Quat::from_euler(EulerRot::YXZ, 0.2, 0.03, -0.05);
    let rel = |p: DVec3| (p - eye).as_vec3();
    let waves = WaveSet::new(&[
        Wave {
            amplitude: 0.7,
            wavelength: 35.0,
            direction_degrees: 20.0,
            speed: 7.4,
            phase: 0.0,
        },
        Wave {
            amplitude: 0.3,
            wavelength: 14.0,
            direction_degrees: 75.0,
            speed: 4.7,
            phase: 1.3,
        },
    ])
    .unwrap();
    let snapshot = RenderSnapshot {
        camera: Camera {
            world_position: eye,
            rotation: Quat::from_euler(EulerRot::YXZ, 0.15, -0.12, 0.0),
            fov_y: 70f32.to_radians(),
            near: 0.05,
            far: 800.0,
        },
        draws: vec![
            // Lit by its own lights too (D-095).
            DrawItem {
                light: 0.25,
                ..DrawItem::new(
                    hull,
                    Mat4::from_rotation_translation(ship_rotation, rel(ship)),
                )
            },
            DrawItem::new(lamp, Mat4::from_translation(rel(DVec3::new(1.0, 2.6, 5.0)))),
        ],
        lighting: Lighting::default(),
        fog: Fog {
            start: 30.0,
            end: 250.0,
            color: look.ramps()[ramp("sea") as usize]
                .colors
                .last()
                .copied()
                .unwrap(),
        },
        clear_color: 0,
        water: Some(Water {
            center: eye,
            waves,
            time: 12.3,
            ramp: ramp("sea"),
            dry: Some(DryBox {
                center: ship,
                rotation: ship_rotation,
                half_extents: Vec3::new(2.9, 3.0, 7.9),
            }),
        }),
        sky: Some(Sky {
            ramp: look.ramp_id("sky").unwrap_or(0),
            gradient_degrees: 35.0,
            haze: 0.2,
            stars: Some(Stars {
                ramp: look.ramp_id("stars").unwrap_or(0),
                count: 600,
                seed: 11,
                min_elevation_degrees: 4.0,
                visibility: 0.8,
                twinkle_hz: 0.7,
                time: 12.3,
            }),
        }),
        ui: Default::default(),
        vhs: None,
    };
    // A prompt and a progress bar, like the game draws (D-077).
    let mut snapshot = snapshot;
    let white = look.ramps()[ramp("bone") as usize].colors[0];
    snapshot.ui.text(
        engine_render_api::Anchor::BottomCenter,
        (0, -14),
        white,
        Some(0),
        format_args!("HOLD E TO CALIBRATE THE COMPASS™"),
    );
    snapshot.ui.rect(
        engine_render_api::Anchor::BottomCenter,
        (0, -6),
        (60, 4),
        white,
    );

    let mut soft = SoftRenderer::new(&look, SIZE);
    soft.render(&snapshot, &meshes).unwrap();
    let mut wgpu = WgpuRenderer::new(&gpu, &look, SIZE);
    wgpu.render(&snapshot, &meshes).unwrap();
    let gpu_pixels = readback::read_texture(&gpu, wgpu.frame_texture(), 1);

    let cpu_pixels = soft.frame().0;
    // Guard against a vacuous match: sky, stars, sea, hull, and lamp all show.
    let mut seen = [false; 256];
    for &p in cpu_pixels {
        seen[usize::from(p)] = true;
    }
    let colors = seen.iter().filter(|s| **s).count();
    assert!(
        colors >= 8,
        "only {colors} colors: the scene is missing parts"
    );
    let star_color = look.ramps()[ramp("stars") as usize].colors[0];
    assert!(seen[usize::from(star_color)], "no bright stars drawn");
    // The UI is drawn by the same CPU code on both: every UI pixel matches
    // exactly (the bottom 24 rows hold the prompt and bar).
    let ui_rows = (SIZE.1 - 24) as usize * SIZE.0 as usize..;
    let ui_differing = gpu_pixels[ui_rows.clone()]
        .iter()
        .zip(&cpu_pixels[ui_rows.clone()])
        .zip(engine_render_api::ui::draw_mask(&snapshot.ui, SIZE)[ui_rows].iter())
        .filter(|((a, b), ui)| **ui && a != b)
        .count();
    assert_eq!(ui_differing, 0, "UI pixels differ between renderers");
    assert!(seen[usize::from(white)], "the UI was drawn");
    let differing = gpu_pixels
        .iter()
        .zip(cpu_pixels)
        .filter(|(a, b)| a != b)
        .count();
    let total = cpu_pixels.len();
    eprintln!("software vs wgpu: {differing} of {total} pixels differ");
    // Triangle edges, sky band edges, and transcendental functions round a
    // little differently on each GPU; the look itself must not.
    assert!(
        differing * 100 <= total,
        "{differing} of {total} pixels differ (allowed 1%)"
    );
}
