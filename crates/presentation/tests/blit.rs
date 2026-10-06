//! GPU tests for the palette-and-upscale pass. They skip (with a message) on
//! machines with no GPU and no software fallback adapter.

use engine_presentation::{Blitter, Gpu, INDEX_FORMAT, readback};

const PALETTE: [[u8; 3]; 4] = [[0, 0, 0], [255, 0, 0], [0, 255, 0], [10, 20, 30]];

fn gpu() -> Option<Gpu> {
    let gpu = Gpu::headless();
    match &gpu {
        Some(g) => eprintln!("GPU tests on {}", g.describe()),
        None => eprintln!("SKIPPED: no GPU or fallback adapter available"),
    }
    gpu
}

fn index_frame(gpu: &Gpu, w: u32, h: u32, indices: &[u8]) -> wgpu::Texture {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test frame"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: INDEX_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        texture.as_image_copy(),
        indices,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w),
            rows_per_image: Some(h),
        },
        texture.size(),
    );
    texture
}

fn blit_to_rgba(gpu: &Gpu, frame: &wgpu::Texture, target_size: (u32, u32)) -> Vec<u8> {
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test target"),
        size: wgpu::Extent3d {
            width: target_size.0,
            height: target_size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let blitter = Blitter::new(gpu, format);
    blitter.set_palette(gpu, &PALETTE);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    blitter.blit(
        gpu,
        &mut encoder,
        &frame.create_view(&Default::default()),
        (frame.width(), frame.height()),
        &target.create_view(&Default::default()),
        target_size,
    );
    gpu.queue.submit([encoder.finish()]);
    readback::read_texture(gpu, &target, 4)
}

fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * width + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

#[test]
fn exact_double_scale_maps_each_index_to_a_2x2_palette_block() {
    let Some(gpu) = gpu() else { return };
    // 4x2 frame of palette indices.
    let indices = [0, 1, 2, 3, 3, 2, 1, 0];
    let frame = index_frame(&gpu, 4, 2, &indices);
    let out = blit_to_rgba(&gpu, &frame, (8, 4));
    for y in 0..4 {
        for x in 0..8 {
            let expected = PALETTE[indices[((y / 2) * 4 + x / 2) as usize] as usize];
            assert_eq!(pixel(&out, 8, x, y), expected, "pixel ({x}, {y})");
        }
    }
}

#[test]
fn non_multiple_target_letterboxes_with_black() {
    let Some(gpu) = gpu() else { return };
    let frame = index_frame(&gpu, 2, 2, &[1, 1, 1, 1]);
    // 2x2 into 7x5: scale 2 (4x4) centered at (1, 0), 3 black columns, 1 black row.
    let out = blit_to_rgba(&gpu, &frame, (7, 5));
    for y in 0..5 {
        for x in 0..7 {
            let inside = (1..5).contains(&x) && (0..4).contains(&y);
            let expected = if inside { PALETTE[1] } else { [0, 0, 0] };
            assert_eq!(pixel(&out, 7, x, y), expected, "pixel ({x}, {y})");
        }
    }
}
