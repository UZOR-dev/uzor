//! GPU framebuffer readback + PNG encode (moved/trimmed from `uzor-desktop`).
//!
//! Keeps `capture_screenshot`, `capture_screenshot_texture`, `encode_png`.
//! File-system save paths (`screenshot_save_dir`, timestamps) are deleted
//! (L-D2): the host answers `WindowCommand::Screenshot` with PNG bytes only.

use std::time::{Duration, Instant};
use uzor_render_hub::{wgpu, RenderSurface};

/// Recreate `surface.target_texture` with `COPY_SRC` and `RENDER_ATTACHMENT`.
pub fn add_copy_src_to_target_texture(surface: &mut RenderSurface<'_>, device: &wgpu::Device) {
    let old = &surface.target_texture;
    if old.usage().contains(wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::RENDER_ATTACHMENT) {
        return;
    }
    let size = old.size();

    let new_texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("target_texture_with_copy_src"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });

    let new_view = new_texture.create_view(&wgpu::TextureViewDescriptor::default());
    surface.target_texture = new_texture;
    surface.target_view = new_view;
}

/// Synchronous GPU readback of a hub render surface.
///
/// Returns raw RGBA pixels (after optional crop) and `(width, height)`, or
/// `None` on failure. `crop` is `Some((x, y, w, h))` in texture pixels.
pub fn capture_screenshot(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    surface: &RenderSurface<'_>,
    crop: Option<(u32, u32, u32, u32)>,
) -> Option<(Vec<u8>, u32, u32)> {
    capture_screenshot_texture(device, queue, &surface.target_texture, crop)
}

/// Synchronous GPU readback of an arbitrary texture.
pub fn capture_screenshot_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    crop: Option<(u32, u32, u32, u32)>,
) -> Option<(Vec<u8>, u32, u32)> {
    capture_until(device, queue, texture, crop, Instant::now() + Duration::from_secs(10))
}

pub(super) fn capture_until(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    crop: Option<(u32, u32, u32, u32)>,
    deadline: Instant,
) -> Option<(Vec<u8>, u32, u32)> {
    deadline.checked_duration_since(Instant::now())?;
    let size = texture.size();
    let full_width = size.width;
    let full_height = size.height;

    if full_width == 0 || full_height == 0 {
        log::warn!("screenshot: texture has zero dimension ({full_width}x{full_height})");
        return None;
    }

    let bytes_per_pixel = 4u32;
    let unpadded_bytes_per_row = full_width * bytes_per_pixel;
    const ALIGNMENT: u32 = 256;
    let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(ALIGNMENT) * ALIGNMENT;
    let buffer_size = u64::from(padded_bytes_per_row * full_height);

    let staging_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("screenshot_staging_buffer"),
        size: buffer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("screenshot_copy_encoder"),
    });

    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &staging_buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(full_height),
            },
        },
        wgpu::Extent3d {
            width: full_width,
            height: full_height,
            depth_or_array_layers: 1,
        },
    );

    let copy = queue.submit(std::iter::once(encoder.finish()));

    let buffer_slice = staging_buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), wgpu::BufferAsyncError>>();
    buffer_slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });

    // Wait for this copy on the presentation queue, including its preceding render
    // and blit. A bounded wait avoids spinning forever on device loss.
    let timeout = deadline.checked_duration_since(Instant::now())?;
    if let Err(e) = device.poll(wgpu::PollType::Wait {
        submission_index: Some(copy), timeout: Some(timeout),
    }) {
        log::warn!("screenshot: GPU copy unavailable: {e:?}");
        return None;
    }
    if !matches!(rx.recv_timeout(deadline.saturating_duration_since(Instant::now())), Ok(Ok(()))) {
        log::warn!("screenshot: map failed or timed out");
        return None;
    }

    let data = buffer_slice.get_mapped_range();
    let mut full_pixels: Vec<u8> =
        Vec::with_capacity((full_width * full_height * bytes_per_pixel) as usize);

    for row in 0..full_height {
        let start = (row * padded_bytes_per_row) as usize;
        let end = start + unpadded_bytes_per_row as usize;
        full_pixels.extend_from_slice(&data[start..end]);
    }

    drop(data);
    staging_buffer.unmap();

    let (pixels, out_width, out_height) = if let Some((cx, cy, cw, ch)) = crop {
        let cx = cx.min(full_width);
        let cy = cy.min(full_height);
        let cw = cw.min(full_width - cx);
        let ch = ch.min(full_height - cy);
        if cw == 0 || ch == 0 {
            (full_pixels, full_width, full_height)
        } else {
            let mut cropped = Vec::with_capacity((cw * ch * bytes_per_pixel) as usize);
            for row in cy..(cy + ch) {
                let start = ((row * full_width + cx) * bytes_per_pixel) as usize;
                let end = start + (cw * bytes_per_pixel) as usize;
                cropped.extend_from_slice(&full_pixels[start..end]);
            }
            (cropped, cw, ch)
        }
    } else {
        (full_pixels, full_width, full_height)
    };

    Some((pixels, out_width, out_height))
}

/// Both the GPU target and the CPU presenter hold premultiplied pixels.
pub(super) fn encode_window_png(mut pixels: Vec<u8>, width: u32, height: u32) -> Option<Vec<u8>> {
    uzor_render_urx::offscreen::unpremultiply(&mut pixels);
    encode_png(&pixels, width, height)
}

/// Encode straight RGBA8 pixels to PNG bytes.
pub fn encode_png(pixels: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    uzor_render_urx::offscreen::encode_rgba_png(pixels, width, height)
        .map_err(|e| log::warn!("screenshot: PNG encoding failed: {e}")).ok()
}

/// A command asking for visible window contents cannot succeed on a transparent
/// clear or a stale target with the previous physical size. Raw RGBA APIs keep
/// their ability to capture fully transparent layers.
pub(super) fn visible_frame(
    rgba: &[u8], width: u32, height: u32, expected: (u32, u32),
) -> bool {
    (width, height) == expected
        && (width as usize).checked_mul(height as usize).and_then(|n| n.checked_mul(4)) == Some(rgba.len())
        && rgba.chunks_exact(4).any(|p| p[3] != 0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_complete_nonempty_target_can_answer_a_window_ticket() {
        let valid = [0, 0, 0, 255, 0, 0, 0, 0];
        assert!(super::visible_frame(&valid, 2, 1, (2, 1)));
        assert!(!super::visible_frame(&valid, 2, 1, (1, 2)));
        assert!(!super::visible_frame(&valid[..4], 2, 1, (2, 1)));
        assert!(!super::visible_frame(&[99, 0, 0, 0], 1, 1, (1, 1)));
        assert!(!super::visible_frame(&[], 0, 0, (0, 0)));
    }

    use super::*;

    #[test]
    #[ignore = "needs a headless GPU adapter"]
    fn cropped_window_png_preserves_alpha_across_padded_rows() {
        let ready = uzor_render_hub::prewarm_device().expect("headless wgpu device");
        let gpu = &ready.gpu_pool.devices[ready.dev_id];
        let size = wgpu::Extent3d { width: 3, height: 2, depth_or_array_layers: 1 };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("window-readback-test"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let data = [
            0, 0, 0, 255, 128, 0, 0, 128, 0, 0, 0, 0,
            0, 0, 0, 255, 0, 64, 0, 64, 0, 0, 255, 255,
        ];
        gpu.queue.write_texture(
            texture.as_image_copy(), &data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(12), rows_per_image: Some(2) },
            size,
        );
        let (pixels, w, h) = capture_screenshot_texture(
            &gpu.device, &gpu.queue, &texture, Some((1, 0, 2, 2)),
        ).expect("read cropped rows");
        assert_eq!((w, h), (2, 2));
        let png = encode_window_png(pixels, w, h).expect("encode window frame");
        let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
        let mut rgba = [0; 16];
        reader.next_frame(&mut rgba).unwrap();
        assert_eq!(rgba, [255, 0, 0, 128, 0, 0, 0, 0, 0, 255, 0, 64, 0, 0, 255, 255]);
    }

    #[test]
    fn encode_png_roundtrips_tiny() {
        let pixels = [255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 0, 0, 0, 255];
        let png = encode_png(&pixels, 2, 2).expect("encode");
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    }
}
