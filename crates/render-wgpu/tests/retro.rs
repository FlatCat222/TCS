//! GPU tests for the wgpu renderer. They skip on machines with no GPU and no
//! software fallback adapter. Set ENGINE_GPU_BACKEND=gl to test the OpenGL
//! path. Set UPDATE_GOLDEN=1 to rewrite golden images after an intended change.

use std::path::{Path, PathBuf};

use engine_assets::{Assets, Mesh, MeshBuilder, mesh::cuboid};
use engine_core::math::{Mat4, Quat, Vec3};
use engine_presentation::{Gpu, readback};
use engine_render_api::look::fog_factor;
use engine_render_api::{
    Camera, DirectionalLight, DrawItem, Fog, Lighting, Look, LookConfig, RenderSnapshot, Renderer,
};
use engine_render_wgpu::WgpuRenderer;

const SIZE: (u32, u32) = (320, 180);

fn gpu() -> Option<Gpu> {
    let gpu = Gpu::headless();
    match &gpu {
        Some(g) => eprintln!("GPU tests on {}", g.describe()),
        None => eprintln!("SKIPPED: no GPU or fallback adapter available"),
    }
    gpu
}

fn fallback_look() -> Look {
    Look::new(&LookConfig::fallback()).unwrap()
}

/// The real TCS look from `config/look.ron`.
fn tcs_look() -> Look {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/look.ron");
    let config: LookConfig = engine_core::config::load_ron(&path).unwrap();
    Look::new(&config).unwrap()
}

fn render(gpu: &Gpu, look: &Look, snapshot: &RenderSnapshot, meshes: &Assets<Mesh>) -> Vec<u8> {
    let mut renderer = WgpuRenderer::new(gpu, look, SIZE);
    renderer.render(snapshot, meshes).unwrap();
    readback::read_texture(gpu, renderer.frame_texture(), 1)
}

#[test]
fn empty_scene_is_entirely_the_clear_color() {
    let Some(gpu) = gpu() else { return };
    let snapshot = RenderSnapshot {
        clear_color: 3,
        ..Default::default()
    };
    let pixels = render(&gpu, &fallback_look(), &snapshot, &Assets::new());
    assert_eq!(pixels.len(), (SIZE.0 * SIZE.1) as usize);
    assert!(pixels.iter().all(|&p| p == 3));
}

#[test]
fn internal_resolution_is_capped() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = WgpuRenderer::new(&gpu, &fallback_look(), (1920, 1080));
    let size = |r: &WgpuRenderer| (r.frame_texture().width(), r.frame_texture().height());
    assert_eq!(size(&renderer), (640, 360));
    renderer.set_internal_resolution(160, 90);
    assert_eq!(size(&renderer), (160, 90), "the low-detail fallback size");
}

#[test]
fn unknown_path_is_rejected() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = WgpuRenderer::new(&gpu, &fallback_look(), SIZE);
    assert!(renderer.set_path("retro").is_ok());
    assert!(renderer.set_path("raytraced").is_err());
}

/// The GPU retro path must produce the same palette index as the CPU
/// reference (`Look::shade`) for every pixel of a camera-facing plane,
/// across dithered ramp steps and all fog bands.
#[test]
fn matches_cpu_reference_on_a_facing_plane() {
    let Some(gpu) = gpu() else { return };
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
        // Light travels away from the camera, straight onto the plane:
        // light = 0.3 + 0.4 = 0.7, so s = 0.3 * 5 = 1.5 (a dithered half step).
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
        clear_color: 0,
        water: None,
        sky: None,
        ui: Default::default(),
        glow: None,
        vhs: None,
    };
    let gpu_pixels = render(&gpu, &look, &snapshot, &meshes);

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
            if gpu_pixels[(y * SIZE.0 + x) as usize] != expected {
                mismatches += 1;
            }
        }
    }
    let total = SIZE.0 * SIZE.1;
    eprintln!("CPU/GPU mismatches: {mismatches} of {total} pixels");
    assert!(
        mismatches * 200 <= total,
        "{mismatches} of {total} pixels differ from the CPU reference (allowed 0.5%)"
    );
}

/// A draw's own light and fog scale (D-095): added to the scene's light, and
/// multiplying the fog factor, exactly as the CPU reference does.
#[test]
fn per_draw_light_and_fog_match_the_cpu_reference() {
    let Some(gpu) = gpu() else { return };
    let look = tcs_look();
    let wood = look.ramp_id("wood").unwrap();
    let fog_color = 3;
    let distance = 12.0;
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
        ambient: 0.06,
        directional: Some(DirectionalLight {
            direction: Vec3::NEG_Z,
            intensity: 0.12,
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
    let (extra, fog_scale) = (0.37, 0.5);
    // The scene in starlight, the draw's own light in lamplight (D-100).
    let starlight = look.tint_id("starlight").unwrap();
    let lamplight = look.tint_id("lamplight").unwrap();
    let lighting = Lighting {
        tint: starlight,
        ..lighting
    };
    let snapshot = RenderSnapshot {
        camera,
        draws: vec![DrawItem {
            light: extra,
            fog: fog_scale,
            tint: lamplight,
            ..DrawItem::new(
                plane,
                Mat4::from_translation(Vec3::new(0.0, 0.0, -distance)),
            )
        }],
        lighting,
        fog,
        ..Default::default()
    };
    let gpu_pixels = render(&gpu, &look, &snapshot, &meshes);

    let scene = engine_render_api::look::light_level(Vec3::Z, &lighting);
    let (light, tint) = engine_render_api::look::draw_light(scene, starlight, extra, lamplight);
    assert_eq!(tint, lamplight, "the draw's light is the stronger");
    let tan = (camera.fov_y / 2.0).tan();
    let aspect = SIZE.0 as f32 / SIZE.1 as f32;
    let mut mismatches = 0;
    let mut plain = 0;
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            let ndc_x = 2.0 * (x as f32 + 0.5) / SIZE.0 as f32 - 1.0;
            let ndc_y = 1.0 - 2.0 * (y as f32 + 0.5) / SIZE.1 as f32;
            let ray = Vec3::new(ndc_x * tan * aspect, ndc_y * tan, -1.0);
            let f = fog_factor(distance * ray.length(), &fog);
            let expected = look.shade(wood, tint, light, f * fog_scale, fog_color, x, y);
            let pixel = gpu_pixels[(y * SIZE.0 + x) as usize];
            mismatches += u32::from(pixel != expected);
            // Not a vacuous match: without the draw's light and fog scale,
            // the picture would differ.
            let without = look.shade(wood, starlight, scene, f, fog_color, x, y);
            plain += u32::from(pixel != without);
        }
    }
    let total = SIZE.0 * SIZE.1;
    eprintln!("CPU/GPU mismatches: {mismatches} of {total} pixels");
    assert!(
        mismatches * 200 <= total,
        "{mismatches} of {total} pixels differ from the CPU reference (allowed 0.5%)"
    );
    assert!(plain * 2 > total, "the draw's light and fog changed little");
}

/// A small scene compared against a stored golden frame.
#[test]
fn golden_cube_scene() {
    let Some(gpu) = gpu() else { return };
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
    let pixels = render(&gpu, &look, &snapshot, &meshes);
    compare_golden("cube_scene", &pixels);
}

#[test]
fn missing_meshes_are_skipped_and_unloaded_meshes_freed() {
    let Some(gpu) = gpu() else { return };
    let look = fallback_look();
    let mut meshes = Assets::new();
    let a = meshes.insert(cuboid(Vec3::ONE, 0));
    let b = meshes.insert(cuboid(Vec3::ONE, 0));
    let draw = |mesh| DrawItem {
        light: 0.0,
        fog: 1.0,
        tint: 0,
        mesh,
        model: Mat4::from_translation(Vec3::new(0.0, 0.0, -5.0)),
    };
    let mut snapshot = RenderSnapshot {
        draws: vec![draw(a), draw(b)],
        ..Default::default()
    };
    let mut renderer = WgpuRenderer::new(&gpu, &look, SIZE);
    renderer.render(&snapshot, &meshes).unwrap();
    assert_eq!(renderer.gpu_mesh_count(), 2);

    meshes.remove(b);
    snapshot.draws = vec![draw(a), draw(b)];
    renderer.render(&snapshot, &meshes).unwrap();
    assert_eq!(
        renderer.gpu_mesh_count(),
        1,
        "the unloaded mesh's GPU copy is freed"
    );
}

// ---- Golden images -----------------------------------------------------------

fn golden_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.bin"))
}

/// Compares a palette-indexed frame with `tests/golden/<name>.bin`. Different
/// GPUs rasterize triangle edges slightly differently, so up to 1% of pixels
/// may differ. With `UPDATE_GOLDEN=1` the file is rewritten instead.
fn compare_golden(name: &str, pixels: &[u8]) {
    let path = golden_path(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, pixels).unwrap();
        eprintln!("updated golden {}", path.display());
        return;
    }
    let golden = std::fs::read(&path).unwrap_or_else(|_| {
        panic!(
            "golden image {} is missing; run with UPDATE_GOLDEN=1 to create it",
            path.display()
        )
    });
    assert_eq!(golden.len(), pixels.len(), "golden image size changed");
    let differing = golden.iter().zip(pixels).filter(|(a, b)| a != b).count();
    eprintln!(
        "golden {name}: {differing} of {} pixels differ",
        pixels.len()
    );
    assert!(
        differing * 100 <= pixels.len(),
        "{differing} of {} pixels differ from golden {name} (allowed 1%)",
        pixels.len()
    );
}

/// The visible water must sit exactly on the simulation's sea surface (handoff
/// section 10): every pixel the GPU draws is turned back into a world point
/// from the depth buffer and compared with `WaveSet::height` at that point.
#[test]
fn rendered_water_matches_the_sim_surface() {
    use engine_core::math::{DVec3, Vec4};
    use engine_core::waves::{Wave, WaveSet};
    use engine_render_api::Water;

    let Some(gpu) = gpu() else { return };
    let waves = WaveSet::new(&[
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
    .unwrap();
    let time = 3.7;
    let eye = DVec3::new(5.0, 25.0, -3.0);
    let camera = Camera {
        world_position: eye,
        rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2), // straight down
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
    let mut renderer = WgpuRenderer::new(&gpu, &fallback_look(), SIZE);
    renderer.render(&snapshot, &Assets::new()).unwrap();
    let Some(depth) = renderer.read_depth() else {
        eprintln!("SKIPPED: this backend cannot read back depth");
        return;
    };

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
    assert!(
        highest - lowest > 0.3,
        "the waves should be visible, not flat"
    );
    assert!(
        worst < 0.03,
        "rendered water is {worst:.3} m off the sim surface"
    );
}

/// A dry box (the inside of a hull) keeps the sea out: looking straight down,
/// the middle shows no water while the edges still do, on both paths.
#[test]
fn no_water_is_drawn_inside_the_dry_box() {
    use engine_core::math::DVec3;
    use engine_core::waves::{Wave, WaveSet};
    use engine_render_api::{DryBox, Water};
    let Some(gpu) = gpu() else { return };
    let waves = WaveSet::new(&[Wave {
        amplitude: 0.5,
        wavelength: 30.0,
        direction_degrees: 10.0,
        speed: 6.8,
        phase: 0.0,
    }])
    .unwrap();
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
            waves,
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
    let mut renderer = WgpuRenderer::new(&gpu, &fallback_look(), SIZE);
    for path in ["retro", "forward"] {
        renderer.set_path(path).unwrap();
        renderer.set_output_size(SIZE.0, SIZE.1);
        renderer.render(&snapshot, &Assets::new()).unwrap();
        let Some(depth) = renderer.read_depth() else {
            eprintln!("SKIPPED: this backend cannot read back depth");
            return;
        };
        let (w, h) = SIZE; // both paths render at SIZE here
        let at = |x: u32, y: u32| depth[(y * w + x) as usize];
        assert_eq!(
            at(w / 2, h / 2),
            1.0,
            "{path}: water drawn inside the dry box"
        );
        assert!(at(2, 2) < 1.0, "{path}: no water outside the dry box");
    }
}

/// A camera at the origin looking toward the horizon, pitched up.
fn sky_camera(pitch_degrees: f32) -> Camera {
    Camera {
        rotation: Quat::from_rotation_x(pitch_degrees.to_radians()),
        ..Camera::default()
    }
}

/// Every sky pixel must match the CPU reference: elevation picks the light
/// level along the sky ramp, haze is banded fog.
#[test]
fn sky_matches_cpu_reference() {
    use engine_render_api::Sky;
    use engine_render_api::sky::sky_light;

    let Some(gpu) = gpu() else { return };
    let look = tcs_look();
    let sky_ramp = look.ramp_id("sky").unwrap();
    let fog_color = 2;
    let haze = 0.3;
    let gradient = 30.0;
    let camera = sky_camera(20.0);
    let snapshot = RenderSnapshot {
        camera,
        fog: Fog {
            start: 10.0,
            end: 100.0,
            color: fog_color,
        },
        sky: Some(Sky {
            ramp: sky_ramp,
            gradient_degrees: gradient,
            haze,
            stars: None,
        }),
        ..Default::default()
    };
    let gpu_pixels = render(&gpu, &look, &snapshot, &Assets::new());

    let tan = (camera.fov_y / 2.0).tan();
    let aspect = SIZE.0 as f32 / SIZE.1 as f32;
    let mut mismatches = 0;
    for y in 0..SIZE.1 {
        for x in 0..SIZE.0 {
            let ndc_x = 2.0 * (x as f32 + 0.5) / SIZE.0 as f32 - 1.0;
            let ndc_y = 1.0 - 2.0 * (y as f32 + 0.5) / SIZE.1 as f32;
            let dir =
                (camera.rotation * Vec3::new(ndc_x * tan * aspect, ndc_y * tan, -1.0)).normalize();
            let elevation = dir.y.clamp(-1.0, 1.0).asin().to_degrees();
            let expected = look.shade(
                sky_ramp,
                0,
                sky_light(elevation, gradient),
                haze,
                fog_color,
                x,
                y,
            );
            if gpu_pixels[(y * SIZE.0 + x) as usize] != expected {
                mismatches += 1;
            }
        }
    }
    let total = SIZE.0 * SIZE.1;
    eprintln!("sky CPU/GPU mismatches: {mismatches} of {total} pixels");
    assert!(
        mismatches * 200 <= total,
        "{mismatches} sky pixels differ from the CPU reference"
    );
}

#[test]
fn stars_show_when_visible_and_vanish_when_not() {
    use engine_render_api::{Sky, Stars};

    let Some(gpu) = gpu() else { return };
    let look = tcs_look();
    let star_ramp = look.ramp_id("stars").unwrap();
    let star_colors = &look.ramp(star_ramp, 0).colors;
    let count_star_pixels = |visibility: f32| {
        let snapshot = RenderSnapshot {
            camera: sky_camera(60.0),
            sky: Some(Sky {
                ramp: look.ramp_id("sky").unwrap(),
                gradient_degrees: 30.0,
                haze: 0.0,
                stars: Some(Stars {
                    ramp: star_ramp,
                    count: 600,
                    seed: 11,
                    min_elevation_degrees: 3.0,
                    visibility,
                    twinkle_hz: 1.0,
                    time: 12.3,
                }),
            }),
            ..Default::default()
        };
        render(&gpu, &look, &snapshot, &Assets::new())
            .iter()
            .filter(|p| star_colors.contains(p))
            .count()
    };
    let all = count_star_pixels(1.0);
    let some = count_star_pixels(0.3);
    let none = count_star_pixels(0.0);
    eprintln!("star pixels: visibility 1.0 -> {all}, 0.3 -> {some}, 0.0 -> {none}");
    assert!(all > 50, "expected many stars, got {all}");
    assert!(some < all && some > 0);
    assert_eq!(none, 0);
}

/// Item 6: switching render paths live. The game's snapshot is untouched,
/// the forward path really renders something different, and switching back
/// gives the identical retro frame (no state lost, meshes still cached).
#[test]
fn render_path_switches_live_and_back() {
    let Some(gpu) = gpu() else { return };
    let look = tcs_look();
    let mut meshes = Assets::new();
    let cube = meshes.insert(cuboid(
        Vec3::new(2.0, 2.0, 2.0),
        look.ramp_id("wood").unwrap(),
    ));
    let snapshot = RenderSnapshot {
        draws: vec![DrawItem {
            light: 0.0,
            fog: 1.0,
            tint: 0,
            mesh: cube,
            model: Mat4::from_rotation_translation(
                Quat::from_rotation_y(0.7),
                Vec3::new(0.0, 0.0, -5.0),
            ),
        }],
        clear_color: 1,
        ..Default::default()
    };
    let before_snapshot = snapshot.clone();

    let mut renderer = WgpuRenderer::new(&gpu, &look, SIZE);
    renderer.set_output_size(640, 360);
    assert_eq!(renderer.active_path(), "retro");
    renderer.render(&snapshot, &meshes).unwrap();
    let retro_before = readback::read_texture(&gpu, renderer.frame_texture(), 1);

    renderer.set_path("forward").unwrap();
    assert_eq!(renderer.active_path(), "forward");
    renderer.render(&snapshot, &meshes).unwrap();
    let forward = renderer.frame_texture();
    assert_eq!(
        (forward.width(), forward.height()),
        (640, 360),
        "forward renders at output size"
    );
    assert_eq!(
        renderer.gpu_mesh_count(),
        1,
        "mesh uploads survive the switch"
    );

    renderer.set_path("retro").unwrap();
    renderer.render(&snapshot, &meshes).unwrap();
    let retro_after = readback::read_texture(&gpu, renderer.frame_texture(), 1);
    assert_eq!(
        retro_before, retro_after,
        "switching back gives the identical frame"
    );
    assert_eq!(
        snapshot, before_snapshot,
        "the renderer never changes game data"
    );
}

/// The forward path is smooth: far more distinct colors than any palette.
#[test]
fn forward_path_is_smooth_full_color() {
    let Some(gpu) = gpu() else { return };
    let look = tcs_look();
    let mut meshes = Assets::new();
    let mut b = MeshBuilder::new();
    let h = 500.0;
    b.flat_quad(
        Vec3::new(-h, -h, 0.0),
        Vec3::new(h, -h, 0.0),
        Vec3::new(h, h, 0.0),
        Vec3::new(-h, h, 0.0),
        look.ramp_id("wood").unwrap(),
    );
    let plane = meshes.insert(b.build().unwrap());
    let snapshot = RenderSnapshot {
        draws: vec![DrawItem::new(
            plane,
            Mat4::from_translation(Vec3::new(0.0, 0.0, -10.0)),
        )],
        fog: Fog {
            start: 10.0,
            end: 18.0,
            color: 3,
        },
        ..Default::default()
    };
    let mut renderer = WgpuRenderer::new(&gpu, &look, SIZE);
    renderer.set_output_size(320, 180);
    renderer.set_path("forward").unwrap();
    renderer.render(&snapshot, &meshes).unwrap();
    let rgba = readback::read_texture(&gpu, renderer.frame_texture(), 4);
    let mut colors: Vec<[u8; 3]> = rgba.chunks(4).map(|p| [p[0], p[1], p[2]]).collect();
    colors.sort_unstable();
    colors.dedup();
    eprintln!("forward path distinct colors: {}", colors.len());
    // Smooth: many shades, most of them outside the palette.
    let outside = colors
        .iter()
        .filter(|c| !look.palette().contains(c))
        .count();
    assert!(
        colors.len() > 32 && outside * 2 > colors.len(),
        "{} colors, {outside} outside the palette: the forward path should be smooth",
        colors.len()
    );
}

/// The cheap-video look on the GPU (D-087) matches render-api's CPU
/// reference exactly: the same scene rendered clean, then run through
/// `vhs::apply` on the CPU, equals the GPU's own pass, with the UI on top.
#[test]
fn vhs_matches_the_cpu_reference_exactly() {
    let Some(gpu) = gpu() else { return };
    let look = tcs_look();
    let mut meshes = Assets::new();
    let wood = meshes.insert(cuboid(
        Vec3::new(2.0, 2.0, 2.0),
        look.ramp_id("wood").unwrap(),
    ));
    let lantern = meshes.insert(cuboid(Vec3::splat(0.4), look.ramp_id("lantern").unwrap()));
    let clean = RenderSnapshot {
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
        fog: Fog {
            start: 4.0,
            end: 9.0,
            color: 2,
        },
        clear_color: 1,
        ..Default::default()
    };
    let vhs = engine_render_api::Vhs {
        seed: 77,
        snow: 0.08,
        snow_colors: [3, 4, 5, 6],
        bleed: 1,
        jitter: 0.1,
        band_top: 0.3,
        band_height: 0.2,
        band_shift: 3,
        band_snow: 0.2,
    };
    let mut expected = render(&gpu, &look, &clean, &meshes);
    engine_render_api::vhs::apply(&vhs, &mut expected, SIZE, &mut Vec::new());
    let mut with_vhs = clean.clone();
    with_vhs.vhs = Some(vhs);
    with_vhs
        .ui
        .rect(engine_render_api::Anchor::TopLeft, (10, 10), (20, 8), 9);
    engine_render_api::ui::draw(&with_vhs.ui, &mut expected, SIZE);
    let pixels = render(&gpu, &look, &with_vhs, &meshes);
    let differing = pixels.iter().zip(&expected).filter(|(a, b)| a != b).count();
    assert_eq!(
        differing, 0,
        "{differing} pixels differ from the CPU reference"
    );
    // Not vacuous: the effect changed plenty.
    let clean_pixels = render(&gpu, &look, &clean, &meshes);
    let changed = pixels
        .iter()
        .zip(&clean_pixels)
        .filter(|(a, b)| a != b)
        .count();
    assert!(changed > 3000, "only {changed} pixels changed");
}
