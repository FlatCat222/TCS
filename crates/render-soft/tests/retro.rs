//! Tests for the software renderer. No GPU needed: these run everywhere.
//! They hold it to the same standards as the wgpu retro path: the CPU look
//! reference, the wgpu path's golden image, and the sim's sea surface.

use std::path::Path;

use engine_assets::{Assets, Mesh, MeshBuilder, mesh::cuboid};
use engine_core::math::{DVec3, Mat4, Quat, Vec3, Vec4};
use engine_core::waves::{Wave, WaveSet};
use engine_render_api::look::fog_factor;
use engine_render_api::{
    Camera, DirectionalLight, DrawItem, DryBox, Fog, Lighting, Look, LookConfig, RenderSnapshot,
    Renderer, Water,
};
use engine_render_soft::SoftRenderer;

const SIZE: (u32, u32) = (320, 180);

fn fallback_look() -> Look {
    Look::new(&LookConfig::fallback()).unwrap()
}

/// The real TCS look from `config/look.ron`.
fn tcs_look() -> Look {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/look.ron");
    let config: LookConfig = engine_core::config::load_ron(&path).unwrap();
    Look::new(&config).unwrap()
}

fn render(look: &Look, snapshot: &RenderSnapshot, meshes: &Assets<Mesh>) -> Vec<u8> {
    let mut renderer = SoftRenderer::new(look, SIZE);
    renderer.render(snapshot, meshes).unwrap();
    renderer.frame().0.to_vec()
}

#[test]
fn empty_scene_is_entirely_the_clear_color() {
    let snapshot = RenderSnapshot {
        clear_color: 3,
        ..Default::default()
    };
    let pixels = render(&fallback_look(), &snapshot, &Assets::new());
    assert_eq!(pixels.len(), (SIZE.0 * SIZE.1) as usize);
    assert!(pixels.iter().all(|&p| p == 3));
}

#[test]
fn internal_resolution_is_capped() {
    let mut renderer = SoftRenderer::new(&fallback_look(), (1920, 1080));
    assert_eq!(renderer.frame().1, (640, 360));
    renderer.set_internal_resolution(160, 90);
    assert_eq!(
        renderer.frame().1,
        (160, 90),
        "the low-detail fallback size"
    );
    renderer
        .render(&RenderSnapshot::default(), &Assets::new())
        .unwrap();
    assert_eq!(renderer.frame().0.len(), 160 * 90);
}

#[test]
fn only_the_retro_path_exists() {
    let mut renderer = SoftRenderer::new(&fallback_look(), SIZE);
    assert!(renderer.set_path("retro").is_ok());
    assert!(renderer.set_path("forward").is_err());
}

/// Same scene as the wgpu path's test of the same name: every pixel of a
/// camera-facing plane must equal the CPU reference `Look::shade`.
#[test]
fn matches_cpu_reference_on_a_facing_plane() {
    let look = tcs_look();
    let wood = look.ramp_id("wood").unwrap();
    let fog_color = 3;
    let distance = 10.0;

    let mut b = MeshBuilder::new();
    let h = 500.0;
    b.flat_quad(
        Vec3::new(-h, -h, 0.0),
        Vec3::new(h, -h, 0.0),
        Vec3::new(h, h, 0.0),
        Vec3::new(-h, h, 0.0),
        wood,
    );
    let mut meshes = Assets::new();
    let plane = meshes.insert(b.build().unwrap());
    let lighting = Lighting {
        ambient: 0.3,
        directional: Some(DirectionalLight {
            direction: Vec3::NEG_Z,
            intensity: 0.4,
        }),
        tint: 0,
        channels: Default::default(),
    };
    let fog = Fog {
        start: 10.0,
        end: 15.0,
        color: fog_color,
    };
    let camera = Camera::default();
    let snapshot = RenderSnapshot {
        camera,
        draws: vec![DrawItem::new(
            plane,
            Mat4::from_translation(Vec3::new(0.0, 0.0, -distance)),
        )],
        lighting,
        fog,
        ..Default::default()
    };
    let pixels = render(&look, &snapshot, &meshes);

    let light = engine_render_api::look::light_level(Vec3::Z, &lighting);
    let tan = (camera.fov_y / 2.0).tan();
    let aspect = SIZE.0 as f32 / SIZE.1 as f32;
    let mut mismatches = 0;
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            let ndc_x = 2.0 * (x as f32 + 0.5) / SIZE.0 as f32 - 1.0;
            let ndc_y = 1.0 - 2.0 * (y as f32 + 0.5) / SIZE.1 as f32;
            let ray = Vec3::new(ndc_x * tan * aspect, ndc_y * tan, -1.0);
            let dist = distance * ray.length();
            let expected = look.shade(wood, 0, light, fog_factor(dist, &fog), fog_color, x, y);
            if pixels[(y * SIZE.0 + x) as usize] != expected {
                mismatches += 1;
            }
        }
    }
    let total = SIZE.0 * SIZE.1;
    eprintln!("CPU reference mismatches: {mismatches} of {total} pixels");
    assert!(
        mismatches * 1000 <= total,
        "{mismatches} of {total} pixels differ from the CPU reference (allowed 0.1%)"
    );
}

/// The wgpu path's golden cube scene, rendered on the CPU, must match the
/// stored GPU frame (handoff section 6: a second renderer matches the
/// first).
#[test]
fn matches_the_wgpu_golden_cube_scene() {
    let look = tcs_look();
    let mut meshes = Assets::new();
    let wood = meshes.insert(cuboid(
        Vec3::new(2.0, 2.0, 2.0),
        look.ramp_id("wood").unwrap(),
    ));
    let lantern = meshes.insert(cuboid(Vec3::splat(0.4), look.ramp_id("lantern").unwrap()));
    let snapshot = RenderSnapshot {
        camera: Camera::default(),
        draws: vec![
            DrawItem {
                light: 0.0,
                fog: 1.0,
                tint: 0,
                mesh: wood,
                model: Mat4::from_rotation_translation(
                    Quat::from_euler(engine_core::math::EulerRot::YXZ, 0.6, 0.4, 0.1),
                    Vec3::new(-0.6, 0.0, -5.0),
                ),
            },
            DrawItem::new(lantern, Mat4::from_translation(Vec3::new(1.5, 0.3, -4.0))),
        ],
        lighting: Lighting::default(),
        fog: Fog {
            start: 4.0,
            end: 9.0,
            color: 2,
        },
        clear_color: 1,
        water: None,
        sky: None,
        ui: Default::default(),
        glow: None,
        vhs: None,
    };
    let pixels = render(&look, &snapshot, &meshes);
    let golden_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../render-wgpu/tests/golden/cube_scene.bin");
    let golden = std::fs::read(&golden_path).unwrap();
    assert_eq!(golden.len(), pixels.len());
    let differing = golden.iter().zip(&pixels).filter(|(a, b)| a != b).count();
    eprintln!(
        "wgpu golden cube_scene: {differing} of {} pixels differ",
        pixels.len()
    );
    assert!(
        differing * 100 <= pixels.len(),
        "{differing} of {} pixels differ from the GPU golden (allowed 1%)",
        pixels.len()
    );
}

fn test_waves() -> WaveSet {
    WaveSet::new(&[
        Wave {
            amplitude: 0.6,
            wavelength: 40.0,
            direction_degrees: 25.0,
            speed: 7.9,
            phase: 0.3,
        },
        Wave {
            amplitude: 0.4,
            wavelength: 60.0,
            direction_degrees: -70.0,
            speed: 9.7,
            phase: 2.0,
        },
    ])
    .unwrap()
}

/// The drawn sea sits on the sim's surface: every sampled pixel's depth is
/// turned back into a world point and compared with `WaveSet::height`.
#[test]
fn rendered_water_matches_the_sim_surface() {
    let waves = test_waves();
    let time = 3.7;
    let eye = DVec3::new(5.0, 25.0, -3.0);
    let camera = Camera {
        world_position: eye,
        rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
        fov_y: 40f32.to_radians(),
        near: 0.5,
        far: 200.0,
    };
    let snapshot = RenderSnapshot {
        camera,
        water: Some(Water {
            center: eye,
            waves,
            time,
            ramp: 0,
            dry: None,
        }),
        ..Default::default()
    };
    let mut renderer = SoftRenderer::new(&fallback_look(), SIZE);
    renderer.render(&snapshot, &Assets::new()).unwrap();
    let depth = renderer.read_depth();

    let aspect = SIZE.0 as f32 / SIZE.1 as f32;
    let inv_proj = camera.projection_matrix(aspect).inverse();
    let (mut worst, mut lowest, mut highest) = (0.0f64, f64::MAX, f64::MIN);
    for y in (0..SIZE.1).step_by(3) {
        for x in (0..SIZE.0).step_by(3) {
            let d = depth[(y * SIZE.0 + x) as usize];
            assert!(d < 1.0, "pixel ({x}, {y}) shows no water");
            let ndc = Vec4::new(
                2.0 * (x as f32 + 0.5) / SIZE.0 as f32 - 1.0,
                1.0 - 2.0 * (y as f32 + 0.5) / SIZE.1 as f32,
                d,
                1.0,
            );
            let view = inv_proj * ndc;
            let rel = camera.rotation * (view.truncate() / view.w);
            let world = eye + rel.as_dvec3();
            let expected = waves.height(world.x, world.z, time);
            worst = worst.max((world.y - expected).abs());
            lowest = lowest.min(world.y);
            highest = highest.max(world.y);
        }
    }
    eprintln!("water surface: worst error {worst:.4} m, heights {lowest:.2} to {highest:.2} m");
    assert!(highest - lowest > 0.3, "the waves should be visible");
    assert!(
        worst < 0.03,
        "drawn water is {worst:.3} m off the sim surface"
    );
}

#[test]
fn no_water_is_drawn_inside_the_dry_box() {
    let eye = DVec3::new(0.0, 30.0, 0.0);
    let snapshot = RenderSnapshot {
        camera: Camera {
            world_position: eye,
            rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            fov_y: 60f32.to_radians(),
            near: 0.5,
            far: 200.0,
        },
        water: Some(Water {
            center: eye,
            waves: test_waves(),
            time: 1.0,
            ramp: 0,
            dry: Some(DryBox {
                center: DVec3::ZERO,
                rotation: Quat::from_rotation_y(0.3),
                half_extents: Vec3::new(5.0, 10.0, 5.0),
            }),
        }),
        ..Default::default()
    };
    let mut renderer = SoftRenderer::new(&fallback_look(), SIZE);
    renderer.render(&snapshot, &Assets::new()).unwrap();
    let depth = renderer.read_depth();
    let at = |x: u32, y: u32| depth[(y * SIZE.0 + x) as usize];
    assert_eq!(at(SIZE.0 / 2, SIZE.1 / 2), 1.0, "water inside the dry box");
    assert!(at(2, 2) < 1.0, "no water outside the dry box");
}

#[test]
fn rendering_is_deterministic() {
    let look = tcs_look();
    let mut meshes = Assets::new();
    let cube = meshes.insert(cuboid(Vec3::ONE, look.ramp_id("wood").unwrap()));
    let snapshot = RenderSnapshot {
        draws: vec![DrawItem::new(
            cube,
            Mat4::from_rotation_translation(Quat::from_rotation_y(0.7), Vec3::NEG_Z * 3.0),
        )],
        water: Some(Water {
            center: DVec3::ZERO,
            waves: test_waves(),
            time: 2.0,
            ramp: 0,
            dry: None,
        }),
        camera: Camera {
            world_position: DVec3::new(0.0, 3.0, 0.0),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut renderer = SoftRenderer::new(&look, SIZE);
    renderer.render(&snapshot, &meshes).unwrap();
    let first = renderer.frame().0.to_vec();
    renderer.render(&snapshot, &meshes).unwrap();
    assert_eq!(first, renderer.frame().0);
}
