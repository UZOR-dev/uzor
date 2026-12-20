//! `uzor-export` — headless render-to-file for the uzor render stack.
//!
//! Renders arbitrary uzor draw code into a PNG at a chosen pixel resolution
//! with **no window and no GPU dependency**: the CPU backend
//! (`uzor-render-urx`) rasterizes into an in-memory pixmap, which is
//! then PNG-encoded and returned as bytes or written to disk.
//!
//! This is the first brick of the uzor data-viz / document engine space:
//! headless export is
//! how uzor content becomes a report/document delivery artifact, and how a
//! CI job can verify rendering output pixel-for-pixel without a display or
//! GPU (Tier-2 verification tool).
//!
//! [`render_to_svg`]/[`render_to_svg_file`] are the SVG sibling of
//! [`render_to_png`]/[`render_to_png_file`] — same `ExportSpec` contract
//! (background rect painted first, `dpr` surfaced via `ctx.dpr()`), but
//! serializing through `uzor-render-svg::SvgRenderContext` into a
//! standalone, portable SVG document string instead of rasterizing into a
//! URX pixmap. The SVG backend's design choices: outlined text,
//! transform-baked coordinates, base64-embedded raster images.
//!
//! # Example
//!
//! ```
//! use uzor_export::{render_to_png, ExportSpec};
//!
//! let spec = ExportSpec {
//!     width_px: 200,
//!     height_px: 100,
//!     dpr: 1.0,
//!     background: Some([255, 255, 255, 255]),
//! };
//! let png_bytes = render_to_png(&spec, |ctx| {
//!     ctx.set_fill_color("#ff0000");
//!     ctx.fill_rect(10.0, 10.0, 50.0, 50.0);
//! })
//! .expect("render");
//! assert!(png_bytes.starts_with(&[0x89, b'P', b'N', b'G']));
//! ```

use std::path::Path;

use uzor::render::RenderContext;
use uzor_render_svg::SvgRenderContext;
use uzor_render_urx::offscreen;

pub mod html;
pub mod pdf;

pub use pdf::{
    FontId, OutputIntent, PdfBuilder, PdfContentStream, PdfDate, PdfFont, PdfFontCache, PdfLink, PdfMeta, PdfOutlineEntry, PdfPageSpec,
    PdfRenderContext, PdfTagRole, PdfTextRun, PdfX, StructElemId,
};

/// Parameters for a single headless render pass.
#[derive(Debug, Clone, Copy)]
pub struct ExportSpec {
    /// Physical pixmap width, in pixels.
    pub width_px: u32,
    /// Physical pixmap height, in pixels.
    pub height_px: u32,
    /// Device pixel ratio the draw code sees via [`RenderContext::dpr`].
    ///
    /// The physical pixmap size stays `width_px x height_px` regardless of
    /// this value — `dpr` only changes what draw code reads back from
    /// `ctx.dpr()`, exactly as it would on a real HiDPI display. Draw code
    /// that scales itself by `ctx.dpr()` gets a sharper result at the same
    /// physical pixel count; draw code that ignores `dpr()` is unaffected.
    pub dpr: f64,
    /// Background fill (straight, non-premultiplied RGBA — 0-255 per
    /// channel). `None` leaves the pixmap fully transparent.
    pub background: Option<[u8; 4]>,
}

/// Failure modes for a headless export.
#[derive(Debug)]
pub enum ExportError {
    /// `width_px` and/or `height_px` were zero — nothing to render.
    ZeroSize,
    /// The CPU render backend could not allocate or produce a pixmap for
    /// the requested size.
    Backend(String),
    /// PNG encoding of the finished pixmap failed.
    Encode(String),
    /// Writing the encoded PNG to disk failed.
    Io(std::io::Error),
    /// (P5, `pdf` module) A [`PdfPageSpec::raster`]'s encoded PNG bytes
    /// could not be decoded.
    RasterDecode(String),
    /// (P5, `pdf` module) A [`PdfPageSpec::raster_px`] didn't match the
    /// decoded PNG's own header dimensions — never silently trusting one
    /// over the other.
    RasterDimensionMismatch {
        expected: (u32, u32),
        actual: (u32, u32),
    },
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::ZeroSize => {
                write!(f, "export size must be non-zero (width_px and height_px > 0)")
            }
            ExportError::Backend(msg) => write!(f, "render backend error: {msg}"),
            ExportError::Encode(msg) => write!(f, "PNG encode error: {msg}"),
            ExportError::Io(e) => write!(f, "I/O error writing export: {e}"),
            ExportError::RasterDecode(msg) => write!(f, "PDF raster background decode error: {msg}"),
            ExportError::RasterDimensionMismatch { expected, actual } => write!(
                f,
                "PDF raster background dimension mismatch: spec declared {}x{}, decoded PNG is {}x{}",
                expected.0, expected.1, actual.0, actual.1
            ),
        }
    }
}

impl std::error::Error for ExportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ExportError::Io(e) => Some(e),
            ExportError::ZeroSize
            | ExportError::Backend(_)
            | ExportError::Encode(_)
            | ExportError::RasterDecode(_)
            | ExportError::RasterDimensionMismatch { .. } => None,
        }
    }
}

impl From<std::io::Error> for ExportError {
    fn from(e: std::io::Error) -> Self {
        ExportError::Io(e)
    }
}

/// Render `draw` headlessly and return encoded PNG bytes.
///
/// Constructs a CPU (URX) render context of `spec.width_px` x
/// `spec.height_px` pixels, fills the background (or leaves it fully
/// transparent), invokes `draw` exactly once against it, then PNG-encodes
/// the finished pixmap.
pub fn render_to_png(
    spec: &ExportSpec,
    draw: impl FnOnce(&mut dyn RenderContext),
) -> Result<Vec<u8>, ExportError> {
    offscreen::encode_png(render_to_pixmap(spec, draw)?).map_err(ExportError::Encode)
}

/// A rendered sheet as pixels, not a file of them: straight-alpha RGBA, 4
/// bytes per pixel, rows from the top.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// [`render_to_png`] without the PNG: the same pixels, for a caller that
/// reads them back and changes them — a mask multiplied into text, a shadow
/// blurred — and draws the result again. [`RgbaImage::rgba`] is straight
/// alpha, the same bytes the PNG would hold.
pub fn render_to_rgba(
    spec: &ExportSpec,
    draw: impl FnOnce(&mut dyn RenderContext),
) -> Result<RgbaImage, ExportError> {
    let ctx = render_to_pixmap(spec, draw)?;
    let (width, height) = (ctx.width(), ctx.height());
    // The pixmap keeps its pixels premultiplied; an RGBA image is straight.
    let rgba = offscreen::straight_rgba(&ctx);
    Ok(RgbaImage { width, height, rgba })
}

/// [`render_to_png`] as a JPEG: the same drawing, flattened onto `paper`, as
/// a baseline JPEG of the whole sheet. Nothing transparent survives it,
/// which is what a proof on a screen wants and never what goes to print.
pub fn render_to_jpeg(
    spec: &ExportSpec,
    paper: [u8; 3],
    draw: impl FnOnce(&mut dyn RenderContext),
) -> Result<Vec<u8>, ExportError> {
    let ctx = render_to_pixmap(spec, draw)?;
    let (width, height) = (ctx.width(), ctx.height());
    // The pixmap is premultiplied: over the paper, each channel is its own part and the paper's.
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for px in ctx.pixels().chunks_exact(4) {
        let alpha = u32::from(px[3]);
        for channel in 0..3 {
            rgb.push((u32::from(px[channel]) + u32::from(paper[channel]) * (255 - alpha) / 255) as u8);
        }
    }
    crate::pdf::encode_jpeg_rgb(&rgb, width, height)

        .ok_or_else(|| ExportError::Encode("the image is too large for a JPEG, which stops at 65535 pixels a side".into()))
}

fn render_to_pixmap(
    spec: &ExportSpec,
    draw: impl FnOnce(&mut dyn RenderContext),
) -> Result<offscreen::Pixmap, ExportError> {
    if spec.width_px == 0 || spec.height_px == 0 {
        return Err(ExportError::ZeroSize);
    }

    offscreen::render(spec.width_px, spec.height_px, spec.dpr, spec.background.unwrap_or([0; 4]), draw)
        .map_err(ExportError::Backend)
}

/// Same as [`render_to_png`], but writes the encoded PNG straight to `path`.
pub fn render_to_png_file(
    path: &Path,
    spec: &ExportSpec,
    draw: impl FnOnce(&mut dyn RenderContext),
) -> Result<(), ExportError> {
    let bytes = render_to_png(spec, draw)?;
    std::fs::write(path, bytes)?;
    Ok(())
}

/// Render `draw` headlessly and return a complete, standalone SVG document
/// string.
///
/// Same contract shape as [`render_to_png`]: constructs an
/// `SvgRenderContext` of `spec.width_px` x `spec.height_px` SVG user units,
/// paints the background rect FIRST when `spec.background` is `Some` (so
/// subsequent draw calls composite over it — SVG itself has no implicit
/// backdrop, unlike a PNG's opaque/transparent pixmap clear), invokes `draw`
/// exactly once against it, then serializes the accumulated draw calls into
/// the finished document via `SvgRenderContext::finish`. `spec.dpr` reaches
/// draw code via `ctx.dpr()` exactly as it would on a real HiDPI display —
/// it is not otherwise baked into the document's own coordinate space.
pub fn render_to_svg(
    spec: &ExportSpec,
    draw: impl FnOnce(&mut dyn RenderContext),
) -> Result<String, ExportError> {
    if spec.width_px == 0 || spec.height_px == 0 {
        return Err(ExportError::ZeroSize);
    }

    let mut ctx = SvgRenderContext::new(spec.width_px, spec.height_px, spec.dpr);

    if let Some([r, g, b, a]) = spec.background {
        let ctx_dyn: &mut dyn RenderContext = &mut ctx;
        ctx_dyn.set_fill_color(&format!("#{r:02x}{g:02x}{b:02x}{a:02x}"));
        ctx_dyn.fill_rect(0.0, 0.0, spec.width_px as f64, spec.height_px as f64);
    }

    draw(&mut ctx);

    Ok(ctx.finish())
}

/// Same as [`render_to_svg`], but writes the SVG document straight to `path`.
pub fn render_to_svg_file(
    path: &Path,
    spec: &ExportSpec,
    draw: impl FnOnce(&mut dyn RenderContext),
) -> Result<(), ExportError> {
    let svg = render_to_svg(spec, draw)?;
    std::fs::write(path, svg)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 200x100 spec, red 50x50 fill_rect at (10,10) on a white background —
    /// PNG magic bytes present, decoded dimensions match the spec exactly.
    #[test]
    fn renders_red_rect_on_white_background() {
        let spec = ExportSpec {
            width_px: 200,
            height_px: 100,
            dpr: 1.0,
            background: Some([255, 255, 255, 255]),
        };
        let bytes = render_to_png(&spec, |ctx| {
            ctx.set_fill_color("#ff0000");
            ctx.fill_rect(10.0, 10.0, 50.0, 50.0);
        })
        .expect("render_to_png should succeed");

        assert!(
            bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]),
            "output should start with the PNG magic bytes"
        );

        let decoder = png::Decoder::new(bytes.as_slice());
        let reader = decoder.read_info().expect("valid PNG header");
        let info = reader.info();
        assert_eq!(info.width, spec.width_px);
        assert_eq!(info.height, spec.height_px);
    }

    /// Zero-size requests are rejected with `ExportError::ZeroSize`, never
    /// silently clamped to a 1x1 image.
    #[test]
    fn zero_size_is_rejected() {
        let spec = ExportSpec {
            width_px: 0,
            height_px: 0,
            dpr: 1.0,
            background: None,
        };
        let err = render_to_png(&spec, |_ctx| {}).expect_err("zero size must error");
        assert!(matches!(err, ExportError::ZeroSize));
    }

    /// `background: None` leaves the pixmap fully transparent — decoded
    /// pixel (0,0) alpha channel must be 0.
    #[test]
    fn transparent_background_has_zero_alpha_pixel() {
        let spec = ExportSpec {
            width_px: 20,
            height_px: 20,
            dpr: 1.0,
            background: None,
        };
        let bytes = render_to_png(&spec, |_ctx| {
            // No draw calls — the whole pixmap should stay transparent.
        })
        .expect("render_to_png should succeed");

        let decoder = png::Decoder::new(bytes.as_slice());
        let mut reader = decoder.read_info().expect("valid PNG header");
        let mut buf = vec![0u8; reader.output_buffer_size()];
        reader.next_frame(&mut buf).expect("decode frame");

        // RGBA8, row-major — pixel (0,0) alpha is byte offset 3.
        assert_eq!(
            buf[3], 0,
            "pixel (0,0) alpha should be 0 for a transparent background"
        );
    }

    /// SVG sibling of `renders_red_rect_on_white_background` — same fixture,
    /// `render_to_svg` instead of `render_to_png`.
    #[test]
    fn renders_red_rect_on_white_background_svg() {
        let spec = ExportSpec {
            width_px: 200,
            height_px: 100,
            dpr: 1.0,
            background: Some([255, 255, 255, 255]),
        };
        let svg = render_to_svg(&spec, |ctx| {
            ctx.set_fill_color("#ff0000");
            ctx.fill_rect(10.0, 10.0, 50.0, 50.0);
        })
        .expect("render_to_svg should succeed");

        assert!(svg.starts_with("<svg"), "output should start with the <svg root element");
        assert!(svg.contains("width=\"200\""));
        assert!(svg.contains("height=\"100\""));
        assert!(svg.contains("fill=\"#ff0000\""));
    }

    /// Zero-size requests are rejected the same way for the SVG path.
    #[test]
    fn svg_zero_size_is_rejected() {
        let spec = ExportSpec {
            width_px: 0,
            height_px: 0,
            dpr: 1.0,
            background: None,
        };
        let err = render_to_svg(&spec, |_ctx| {}).expect_err("zero size must error");
        assert!(matches!(err, ExportError::ZeroSize));
    }

    /// `background: Some(..)` paints a full-canvas background rect BEFORE
    /// `draw` runs — same "background first" contract `render_to_png` has.
    #[test]
    fn svg_background_paints_a_rect_before_the_draw_closure() {
        let spec = ExportSpec {
            width_px: 20,
            height_px: 20,
            dpr: 1.0,
            background: Some([10, 20, 30, 255]),
        };
        let svg = render_to_svg(&spec, |_ctx| {}).expect("render_to_svg should succeed");
        assert!(
            svg.contains("fill=\"#0a141e\""),
            "expected the background color as a fill, got: {svg}"
        );
    }

    #[test]
    fn png_preserves_scaled_text_and_straight_alpha() {
        for scale in [1, 2] {
            let dpr = f64::from(scale);
            let spec = ExportSpec { width_px: 100 * scale, height_px: 32 * scale, dpr, background: Some([0, 0, 255, 128]) };
            let draw = |ctx: &mut dyn RenderContext| {
                assert_eq!(ctx.dpr(), dpr);
                ctx.scale(dpr, dpr);
                ctx.set_font("16px sans-serif");
                ctx.set_fill_color("#ffffff");
                ctx.fill_text("Uzor", 4.0, 22.0);
            };
            let image = render_to_rgba(&spec, draw).unwrap();
            assert_eq!(&image.rgba[..4], &[0, 0, 255, 128]);
            let ink = image.rgba.chunks_exact(4).enumerate()
                .filter(|(_, p)| p[0] > 200 && p[3] > 200)
                .map(|(i, _)| i / spec.width_px as usize);
            let (top, bottom) = ink.fold((usize::MAX, 0), |(lo, hi), y| (lo.min(y), hi.max(y)));
            let middle = (22 * scale) as usize;
            assert!(top < middle && bottom > middle && bottom < spec.height_px as usize,
                "text at {scale}x spans rows {top}..{bottom}");
            let png = render_to_png(&spec, draw).unwrap();
            let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
            let mut pixels = vec![0; reader.output_buffer_size()];
            reader.next_frame(&mut pixels).unwrap();
            assert_eq!(pixels, image.rgba);
        }
    }

    /// `render_to_rgba` gives straight alpha: what is half there keeps its
    /// own colour instead of the darkened one of a premultiplied pixmap.
    #[test]
    fn rgba_is_straight_alpha() {
        let spec = ExportSpec { width_px: 8, height_px: 8, dpr: 1.0, background: None };
        let image = render_to_rgba(&spec, |ctx| {
            ctx.set_fill_color("#ff0000");
            ctx.fill_rect(2.0, 2.0, 4.0, 4.0);
        })
        .unwrap();
        assert_eq!((image.width, image.height, image.rgba.len()), (8, 8, 8 * 8 * 4));
        let pixel = |image: &RgbaImage, x: usize, y: usize| -> [u8; 4] { image.rgba[(y * 8 + x) * 4..][..4].try_into().unwrap() };
        assert_eq!(pixel(&image, 3, 3), [255, 0, 0, 255]);
        assert_eq!(pixel(&image, 0, 0), [0, 0, 0, 0]);
        let half = render_to_rgba(&spec, |ctx| {
            ctx.set_fill_color("#ff000080");
            ctx.fill_rect(0.0, 0.0, 8.0, 8.0);
        })
        .unwrap();
        assert_eq!(pixel(&half, 4, 4), [255, 0, 0, 128]);
    }

    /// A JPEG is the drawing flattened onto its paper: a baseline one, of
    /// the size and the channels asked.
    #[test]
    fn jpeg_is_the_drawing_on_its_paper() {
        let spec = ExportSpec { width_px: 40, height_px: 30, dpr: 1.0, background: None };
        let bytes = render_to_jpeg(&spec, [255, 255, 255], |ctx| {
            ctx.set_fill_color("#ff0000");
            ctx.fill_rect(0.0, 0.0, 20.0, 30.0);
        })
        .unwrap();
        assert!(bytes.starts_with(&[0xff, 0xd8, 0xff]) && bytes.ends_with(&[0xff, 0xd9]));
        let at = bytes.windows(2).position(|pair| pair == [0xff, 0xc0]).unwrap();
        assert_eq!(u16::from_be_bytes([bytes[at + 5], bytes[at + 6]]), 30);
        assert_eq!(u16::from_be_bytes([bytes[at + 7], bytes[at + 8]]), 40);
        assert_eq!(bytes[at + 9], 3);
    }
}
