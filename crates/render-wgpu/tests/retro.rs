//! GPU tests for the wgpu renderer. They skip on machines with no GPU and no
//! software fallback adapter. Set ENGINE_GPU_BACKEND=gl to test the OpenGL path.

use engine_assets::Assets;
use engine_presentation::{Gpu, readback};
use engine_render_api::{RenderSnapshot, Renderer};
use engine_render_wgpu::WgpuRenderer;

fn gpu() -> Option<Gpu> {
    let gpu = Gpu::headless();
    match &gpu {
        Some(g) => eprintln!("GPU tests on {}", g.describe()),
        None => eprintln!("SKIPPED: no GPU or fallback adapter available"),
    }
    gpu
}

#[test]
fn empty_scene_is_entirely_the_clear_color() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = WgpuRenderer::new(&gpu, (320, 180));
    let snapshot = RenderSnapshot {
        clear_color: 7,
        ..Default::default()
    };
    renderer.render(&snapshot, &Assets::new()).unwrap();
    let pixels = readback::read_texture(&gpu, renderer.frame_texture(), 1);
    assert_eq!(pixels.len(), 320 * 180);
    assert!(pixels.iter().all(|&p| p == 7));
}

#[test]
fn internal_resolution_is_capped() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = WgpuRenderer::new(&gpu, (1920, 1080));
    assert_eq!(renderer.frame().1, (640, 360));
    renderer.set_internal_resolution(160, 90);
    assert_eq!(
        renderer.frame().1,
        (160, 90),
        "the low-detail fallback size"
    );
}

#[test]
fn unknown_path_is_rejected() {
    let Some(gpu) = gpu() else { return };
    let mut renderer = WgpuRenderer::new(&gpu, (320, 180));
    assert!(renderer.set_path("retro").is_ok());
    assert!(renderer.set_path("raytraced").is_err());
}
