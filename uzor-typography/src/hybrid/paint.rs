//! One painter for the whole document. It takes any [`RenderContext`], so a
//! PNG proof and the PDF page are drawn by the same code and cannot part
//! ways: a mask is baked into the pixels before they are drawn, a shadow is
//! a sharp copy of the object in another colour, and nothing is left to a
//! backend's own effects.

use uzor::render::RenderContext;
use uzor_text::{
    BreakStrategy, CosmicShaper, FontSpec, Hyphenation, Paragraph, ParagraphAlign, ParagraphLayout, StyledRun,
    draw_paragraph, layout_paragraph,
};

use super::asset::{Bitmap, Bitmaps};
use super::colour;
use super::error::Error;
use super::model::{
    Align, Content, Fit, Hyphen, Object, Page, Picture, Project, ShapeContent, Sheet, TextContent, TextStyle,
};
use super::path::{self, Segment};

/// What a sheet is drawn with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PaintOptions {
    /// Draw the reference images: the art direction a composition is made
    /// against. They are left out of the PDF unless this is on.
    pub show_reference: bool,
}

/// What painting a sheet found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaintReport {
    /// The text frames whose text does not fit them. The text is cut at the
    /// frame's edge.
    pub text_overflow: Vec<String>,
    /// The objects that name an asset the project does not have. They are
    /// drawn as nothing.
    pub missing_assets: Vec<String>,
}

/// Everything the painter reads while it draws one sheet.
struct Env<'a> {
    bitmaps: &'a Bitmaps,
    options: PaintOptions,
    shaper: CosmicShaper<'static>,
}

/// Draws a sheet with its bleed margin. The origin is the sheet's top-left
/// corner.
pub fn paint_sheet(
    ctx: &mut dyn RenderContext,
    project: &Project,
    bitmaps: &Bitmaps,
    sheet: &Sheet,
    options: &PaintOptions,
) -> Result<PaintReport, Error> {
    let env = Env { bitmaps, options: *options, shaper: CosmicShaper::headless() };
    let mut report = PaintReport::default();
    for at in &sheet.pages {
        let Some(page) = project.page(&at.page) else { continue };
        let bleed = page.bleed.max(0.0);
        ctx.save();
        ctx.translate(at.x, at.y);
        // A page's objects may run into its bleed, and no further.
        ctx.clip_rect(-bleed, -bleed, page.width + 2.0 * bleed, page.height + 2.0 * bleed);
        if let Some(color) = &page.background {
            ctx.set_global_alpha(1.0);
            ctx.set_fill_color(color);
            ctx.fill_rect(-bleed, -bleed, page.width + 2.0 * bleed, page.height + 2.0 * bleed);
        }
        for object in &page.objects {
            paint_object(ctx, &env, object, 1.0, &mut report)?;
        }
        ctx.restore();
    }
    if let Some(spread) = project.spread(&sheet.id) {
        ctx.save();
        ctx.translate(sheet.bleed, sheet.bleed);
        ctx.clip_rect(-sheet.bleed, -sheet.bleed, sheet.width, sheet.height);
        for object in &spread.objects {
            paint_object(ctx, &env, object, 1.0, &mut report)?;
        }
        ctx.restore();
    }
    Ok(report)
}

/// Draws one page at the origin, with its bleed margin.
pub fn paint_page(
    ctx: &mut dyn RenderContext,
    project: &Project,
    bitmaps: &Bitmaps,
    page: &Page,
    options: &PaintOptions,
) -> Result<PaintReport, Error> {
    let sheet = Sheet {
        id: page.id.clone(),
        width: page.width + 2.0 * page.bleed.max(0.0),
        height: page.height + 2.0 * page.bleed.max(0.0),
        bleed: page.bleed.max(0.0),
        pages: vec![super::model::SheetPage { x: page.bleed.max(0.0), y: page.bleed.max(0.0), page: page.id.clone() }],
    };
    paint_sheet(ctx, project, bitmaps, &sheet, options)
}

fn paint_object(ctx: &mut dyn RenderContext, env: &Env<'_>, object: &Object, above: f64, report: &mut PaintReport) -> Result<(), Error> {
    let alpha = above * object.opacity;
    if !object.visible || alpha <= 0.0 {
        return Ok(());
    }
    let t = object.transform;
    let (ox, oy) = (t.origin_x * object.width, t.origin_y * object.height);
    ctx.save();
    ctx.translate(object.x, object.y);
    ctx.translate(ox, oy);
    if t.rotation != 0.0 {
        ctx.rotate(t.rotation.to_radians());
    }
    if t.scale_x != 1.0 || t.scale_y != 1.0 {
        ctx.scale(t.scale_x, t.scale_y);
    }
    ctx.translate(-ox, -oy);
    ctx.set_global_alpha(alpha.clamp(0.0, 1.0));

    let is_shape = matches!(object.content, Content::Shape(_));
    let shadow_problem = |why: String| Error::Project(format!("object {}: the shadow colour {why}", object.id));
    match &object.content {
        Content::Image(picture) => paint_picture(ctx, env, object, picture, &shadow_problem, report),
        Content::Reference(picture) => {
            if env.options.show_reference {
                paint_picture(ctx, env, object, picture, &shadow_problem, report)
            } else {
                Ok(())
            }
        }
        Content::Text(text) => paint_text(ctx, env, object, text, report),
        Content::Shape(shape) => paint_shape(ctx, object, shape),
        Content::Group(group) => group.children.iter().try_for_each(|child| paint_object(ctx, env, child, alpha, report)),
    }?;
    if let (Some(stroke), false) = (&object.stroke, is_shape) {
        ctx.set_stroke_color(&stroke.color);
        ctx.set_stroke_width(stroke.width);
        ctx.stroke_rect(0.0, 0.0, object.width, object.height);
    }
    ctx.restore();
    Ok(())
}

/// Where an image meets a frame of another shape: the rectangle it is drawn
/// into, in the frame's coordinates.
pub(crate) fn placed(fit: Fit, bitmap: &Bitmap, width: f64, height: f64) -> (f64, f64, f64, f64) {
    let (bw, bh) = (bitmap.width as f64, bitmap.height as f64);
    if bw <= 0.0 || bh <= 0.0 {
        return (0.0, 0.0, width, height);
    }
    let scale = match fit {
        Fit::Stretch => return (0.0, 0.0, width, height),
        Fit::Fill => (width / bw).max(height / bh),
        Fit::Fit => (width / bw).min(height / bh),
    };
    let (dw, dh) = (bw * scale, bh * scale);
    ((width - dw) / 2.0, (height - dh) / 2.0, dw, dh)
}

/// The object as one flat colour: its shadow.
fn silhouette(bitmap: &Bitmap, color: &str) -> Result<Vec<u8>, String> {
    let [r, g, b, a] = colour::rgba(color)?;
    let mut out = bitmap.rgba.clone();
    for px in out.chunks_exact_mut(4) {
        px[0] = r;
        px[1] = g;
        px[2] = b;
        px[3] = (u32::from(px[3]) * u32::from(a) / 255) as u8;
    }
    Ok(out)
}

fn draw_image(ctx: &mut dyn RenderContext, rgba: &[u8], bitmap: &Bitmap, at: (f64, f64, f64, f64)) {
    if let Some(painter) = ctx.image_painter() {
        painter.draw_image_rgba(rgba, bitmap.width, bitmap.height, at.0, at.1, at.2, at.3);
    }
}

fn paint_picture(
    ctx: &mut dyn RenderContext,
    env: &Env<'_>,
    object: &Object,
    picture: &Picture,
    shadow_problem: &dyn Fn(String) -> Error,
    report: &mut PaintReport,
) -> Result<(), Error> {
    let (w, h) = (object.width, object.height);
    if w <= 0.0 || h <= 0.0 {
        return Ok(());
    }
    let Some(image) = env.bitmaps.get(&picture.asset) else {
        report.missing_assets.push(object.id.clone());
        return Ok(());
    };
    // The mask is multiplied into the pixels here, so every backend draws the
    // same cut-out, the PDF included.
    let baked;
    let bitmap: &Bitmap = match &object.mask {
        Some(mask) => {
            let Some(mask) = env.bitmaps.get(mask) else {
                report.missing_assets.push(object.id.clone());
                return Ok(());
            };
            baked = image.cut_out(mask);
            &baked
        }
        None => image,
    };
    let (dx, dy, dw, dh) = placed(picture.fit, bitmap, w, h);
    let cropped = picture.fit == Fit::Fill && (dx < 0.0 || dy < 0.0 || dx + dw > w || dy + dh > h);
    ctx.save();
    if cropped {
        ctx.clip_rect(0.0, 0.0, w, h);
    }
    if let Some(shadow) = &object.shadow {
        let flat = silhouette(bitmap, &shadow.color).map_err(shadow_problem)?;
        draw_image(ctx, &flat, bitmap, (dx + shadow.x, dy + shadow.y, dw, dh));
    }
    draw_image(ctx, &bitmap.rgba, bitmap, (dx, dy, dw, dh));
    ctx.restore();
    Ok(())
}

struct LaidText {
    /// Each paragraph's top and its layout.
    paragraphs: Vec<(f64, ParagraphLayout)>,
    height: f64,
}

fn lay_out_text(shaper: &CosmicShaper<'_>, text: &str, style: &TextStyle, width: f64) -> LaidText {
    let mut font = FontSpec::new(style.family.uzor(), style.size);
    if style.bold {
        font = font.bold();
    }
    if style.italic {
        font = font.italic();
    }
    let align = match style.align {
        Align::Left => ParagraphAlign::Left,
        Align::Center => ParagraphAlign::Center,
        Align::Right => ParagraphAlign::Right,
        Align::Justify => ParagraphAlign::Justify,
    };
    let mut paragraphs = Vec::new();
    let (mut top, mut blank_before) = (0.0, false);
    for line in text.split('\n') {
        if line.trim().is_empty() {
            blank_before = true;
            continue;
        }
        if blank_before && !paragraphs.is_empty() {
            top += style.paragraph_gap.max(0.0);
        }
        blank_before = false;
        let runs = [StyledRun::new(line, font).with_letter_spacing(style.letter_spacing)];
        let mut paragraph = Paragraph::new(&runs, width).with_align(align);
        if let Some(height) = style.line_height {
            paragraph = paragraph.with_line_height(height);
        }
        // The breaker that can hyphenate is the one that reads the language.
        paragraph = match style.hyphen {
            Hyphen::None => paragraph,
            Hyphen::English => paragraph.with_break_strategy(BreakStrategy::KnuthPlass).with_hyphenation(Hyphenation::English),
            Hyphen::Russian => paragraph.with_break_strategy(BreakStrategy::KnuthPlass).with_hyphenation(Hyphenation::Russian),
        };
        let layout = layout_paragraph(&paragraph, shaper);
        let height = layout.height;
        paragraphs.push((top, layout));
        top += height;
    }
    LaidText { paragraphs, height: top }
}

/// The box the text of a frame is set in.
fn text_box(object: &Object, style: &TextStyle) -> (f64, f64) {
    (object.width - 2.0 * style.inset, object.height - 2.0 * style.inset)
}

/// Whether the text of `object` is taller than its frame, or has no width to
/// be set in.
pub(crate) fn text_overflows(shaper: &CosmicShaper<'_>, object: &Object, text: &TextContent) -> bool {
    let (width, height) = text_box(object, &text.style);
    width <= 0.0 || lay_out_text(shaper, &text.text, &text.style, width).height > height + 0.01
}

fn paint_text(ctx: &mut dyn RenderContext, env: &Env<'_>, object: &Object, text: &TextContent, report: &mut PaintReport) -> Result<(), Error> {
    if object.width <= 0.0 || object.height <= 0.0 {
        return Ok(());
    }
    let (width, height) = text_box(object, &text.style);
    let laid = lay_out_text(&env.shaper, &text.text, &text.style, width);
    if width <= 0.0 || laid.height > height + 0.01 {
        report.text_overflow.push(object.id.clone());
    }
    let inset = text.style.inset;
    ctx.save();
    ctx.clip_rect(0.0, 0.0, object.width, object.height);
    for (top, layout) in &laid.paragraphs {
        if let Some(shadow) = &object.shadow {
            draw_paragraph(ctx, (inset + shadow.x, inset + top + shadow.y), layout, &shadow.color, false);
        }
        draw_paragraph(ctx, (inset, inset + top), layout, &text.style.color, false);
    }
    ctx.restore();
    Ok(())
}

/// Puts a shape's path on the context, scaled from its viewbox onto the frame
/// and moved by the offset of a shadow.
fn trace(ctx: &mut dyn RenderContext, segments: &[Segment], kx: f64, ky: f64, dx: f64, dy: f64) {
    ctx.begin_path();
    for segment in segments {
        match *segment {
            Segment::Move(x, y) => ctx.move_to(x * kx + dx, y * ky + dy),
            Segment::Line(x, y) => ctx.line_to(x * kx + dx, y * ky + dy),
            Segment::Quad { cx, cy, x, y } => ctx.quadratic_curve_to(cx * kx + dx, cy * ky + dy, x * kx + dx, y * ky + dy),
            Segment::Cubic { c1x, c1y, c2x, c2y, x, y } => ctx.bezier_curve_to(
                c1x * kx + dx, c1y * ky + dy, c2x * kx + dx, c2y * ky + dy, x * kx + dx, y * ky + dy,
            ),
            Segment::Close => ctx.close_path(),
        }
    }
}

fn paint_shape(ctx: &mut dyn RenderContext, object: &Object, shape: &ShapeContent) -> Result<(), Error> {
    let (w, h) = (object.width, object.height);
    if w <= 0.0 || h <= 0.0 {
        return Ok(());
    }
    let segments = path::parse(&shape.path).map_err(|e| Error::Project(format!("object {}: {e}", object.id)))?;
    let (vw, vh) = shape.viewbox.unwrap_or((w, h));
    let (kx, ky) = (w / vw, h / vh);
    if let Some(shadow) = &object.shadow {
        trace(ctx, &segments, kx, ky, shadow.x, shadow.y);
        ctx.set_fill_color(&shadow.color);
        ctx.fill();
    }
    trace(ctx, &segments, kx, ky, 0.0, 0.0);
    if let Some(fill) = &shape.fill {
        ctx.set_fill_color(fill);
        ctx.fill();
    }
    if let Some(stroke) = &object.stroke {
        ctx.set_stroke_color(&stroke.color);
        ctx.set_stroke_width(stroke.width);
        ctx.stroke();
    }
    Ok(())
}
