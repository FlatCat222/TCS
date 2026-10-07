//! A GPU texture holding a CPU-rendered frame, so the software renderer's
//! output goes through the same palette blit as the GPU renderer's (D-072).

use crate::{Gpu, INDEX_FORMAT};

/// An `R8Uint` texture refilled from a CPU buffer each frame. It is
/// recreated only when the frame size changes.
#[derive(Default)]
pub(crate) struct FrameUpload {
    target: Option<(wgpu::Texture, wgpu::TextureView, (u32, u32))>,
}

impl FrameUpload {
    /// Copies `pixels` (row-major palette indices of `size`) to the GPU and
    /// returns the texture view holding them.
    pub fn upload(&mut self, gpu: &Gpu, pixels: &[u8], size: (u32, u32)) -> &wgpu::TextureView {
        if self.target.as_ref().is_none_or(|(_, _, s)| *s != size) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("cpu frame"),
                size: extent(size),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: INDEX_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.target = Some((texture, view, size));
        }
        let (texture, view, _) = self.target.as_ref().expect("just created");
        gpu.queue.write_texture(
            texture.as_image_copy(),
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.0),
                rows_per_image: Some(size.1),
            },
            extent(size),
        );
        view
    }
}

fn extent((width, height): (u32, u32)) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}
