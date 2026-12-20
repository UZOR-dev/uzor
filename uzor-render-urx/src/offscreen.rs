//! Windowless URX CPU frames. Dimensions are physical pixels. DPR is
//! metadata for the painter. Apply the logical-to-physical scale once in
//! the drawing closure when working in logical units.

use crate::UrxRenderContext;
use uzor::render::RenderContext;
use uzor_urx_cpu::CpuBackend;
pub use uzor_urx_cpu::Pixmap;

/// Paint into a premultiplied RGBA8 frame over a straight RGBA8 background.
pub fn render(
    width: u32,
    height: u32,
    dpr: f64,
    background: [u8; 4],
    draw: impl FnOnce(&mut dyn RenderContext),
) -> Result<Pixmap, String> {
    let mut frame = allocate(width, height)?;
    let mut ctx = UrxRenderContext::new(dpr);
    ctx.begin_frame(width, height);
    draw(&mut ctx);
    paint(&ctx, &mut frame, background)?;
    Ok(frame)
}

/// Rasterize the current scene without consuming it. Use this after a
/// measurement pass that can skip rasterization entirely.
pub fn rasterize(ctx: &UrxRenderContext, background: [u8; 4]) -> Result<Pixmap, String> {
    let (width, height) = ctx.size();
    let mut frame = allocate(width, height)?;
    paint(ctx, &mut frame, background)?;
    Ok(frame)
}

fn allocate(width: u32, height: u32) -> Result<Pixmap, String> {
    // Raster bounds use signed coordinates. Reject invalid strides before allocation.
    if width == 0 || height == 0 || width > i32::MAX as u32 / 4 || height > i32::MAX as u32 {
        return Err(format!("invalid URX frame size {width}x{height}"));
    }
    Pixmap::try_new(width, height).ok_or_else(|| format!("cannot allocate URX frame {width}x{height}"))
}

fn paint(ctx: &UrxRenderContext, frame: &mut Pixmap, [r, g, b, a]: [u8; 4]) -> Result<(), String> {
    if a != 0 {
        let premul = |v: u8| ((u16::from(v) * u16::from(a) + 127) / 255) as u8;
        frame.fill([premul(r), premul(g), premul(b), a]);
    }
    CpuBackend::new().render(ctx.scene(), frame).map_err(|e| format!("URX CPU render: {e:?}"))
}

/// Convert premultiplied surface bytes to straight RGBA for icons and PNG.
pub fn unpremultiply(pixels: &mut [u8]) {
    for px in pixels.chunks_exact_mut(4) {
        let a = u32::from(px[3]);
        if a == 0 {
            px[..3].fill(0);
        } else if a < 255 {
            for c in &mut px[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

/// Return owned, straight-alpha RGBA8 pixels.
pub fn straight_rgba(frame: &Pixmap) -> Vec<u8> {
    let mut pixels = frame.pixels().to_vec();
    unpremultiply(&mut pixels);
    pixels
}

/// Use the owned frame as scratch space for PNG alpha conversion.
pub fn encode_png(mut frame: Pixmap) -> Result<Vec<u8>, String> {
    unpremultiply(frame.pixels_mut());
    encode_rgba_png(frame.pixels(), frame.width(), frame.height())
}

/// Encode tightly packed straight RGBA8. An extra tail permits a top-row crop.
pub fn encode_rgba_png(pixels: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let data = (width as usize).checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .and_then(|n| pixels.get(..n))
        .filter(|data| !data.is_empty())
        .ok_or_else(|| format!("invalid RGBA buffer for {width}x{height}"))?;
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(data).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}
