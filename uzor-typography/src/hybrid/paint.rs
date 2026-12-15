//! One painter for the whole document. It takes any [`RenderContext`], so a
//! PNG proof and the PDF page are drawn by the same code and cannot part
//! ways: nothing is left to a backend's own effects. An image's mask is
//! multiplied into its pixels before they are drawn; an outline, a shadow
//! that is soft or inside the edge, a texture or a mask on anything else is
//! computed from the object's own silhouette as pixels; a vector path clips
//! as a path. A sharp shadow is the object itself drawn again in another
//! colour.

use std::fmt;

use uzor::render::{RenderContext, TextAlign, TextBaseline};
use uzor_export::{ExportSpec, render_to_rgba};
use uzor_text::{
    BreakStrategy, CosmicShaper, Hyphenation, Paragraph, ParagraphAlign, ParagraphLayout, StyledRun, TextDecoration, draw_decorations,
    layout_paragraph,
};

use super::adjust;
use super::asset::{Bitmap, Bitmaps};
use super::colour;
use super::error::Error;
use super::model::{
    Align, Adjustment, ClipPath, Content, Fit, Frame, GradientMask, Grid, Hyphen, Mask, Object, Outline, Page, Picture, Project, Shadow,
    ShapeContent, Sheet, SheetPage, Stroke, TextContent, spine_of, text_chain,
};
use super::path::{self, Segment};
use super::raster;
use super::text::{self, flow, markup};
use super::texture;

/// The longest side, in pixels, of anything drawn from its own pixels: what
/// is larger is taken at a lower resolution.
const RASTER_LIMIT: f64 = 8192.0;

/// What a sheet is drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaintOptions {
    /// Draw the reference images: the art direction a composition is made
    /// against. They are left out of the PDF unless this is on.
    pub show_reference: bool,
    /// The resolution of what has to be pixels to be the same on every
    /// backend: a soft shadow, an outline, text or a group under a mask.
    pub raster_ppi: f64,
    /// Draw where the trim box ends, the safe area, the spine and the grid:
    /// for a proof, never for a PDF meant for print.
    pub guides: bool,
}

impl Default for PaintOptions {
    fn default() -> Self {
        Self { show_reference: false, raster_ppi: 300.0, guides: false }
    }
}

/// What painting a sheet found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaintReport {
    /// The text frames whose text does not fit them, and the frames their
    /// text goes on into. The text is cut at the frame's edge.
    pub text_overflow: Vec<String>,
    /// The objects that name an asset, or a mask, the project does not have.
    /// They are drawn as nothing.
    pub missing_assets: Vec<String>,
}

impl fmt::Display for PaintReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for id in &self.text_overflow {
            writeln!(f, "{id}: its text does not fit it, nor the frames it goes on into")?;
        }
        for id in &self.missing_assets {
            writeln!(f, "{id}: names an asset the project does not have")?;
        }
        Ok(())
    }
}

/// Where a group is shown. A spread's own objects are distinct from those
/// of either page on that same sheet, including objects supplied by masters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FrameOwner<'a> {
    Page(&'a str),
    Spread(&'a str),
}

/// A group as seen on one sheet. IDs need only be unique among siblings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameId<'a> {
    pub sheet: &'a str,
    pub owner: FrameOwner<'a>,
    /// Group IDs from the outermost group through this group, inclusive.
    pub path: &'a [&'a str],
}

/// Supplies live content at a group's position in the normal paint order.
pub trait FrameResolver {
    /// Draw in local points, clipped to `size`, with (0, 0) at the top left.
    /// Keep the inherited alpha and balance any saves. For a sharp shadow,
    /// paint the same silhouette in `ink`. Effects can request multiple passes
    /// (including on a temporary context), so use a consistent snapshot.
    ///
    /// Return `Ok(true)` to replace the children for this pass, or `Ok(false)`
    /// without drawing to visit them normally, including any nested bindings.
    /// An error stops the sheet. Already painted pixels cannot be undone.
    fn paint_frame(
        &self,
        ctx: &mut dyn RenderContext,
        id: FrameId<'_>,
        size: (f64, f64),
        ink: Option<&str>,
    ) -> Result<bool, Error>;
}

/// One borrowed path per page or spread. Static painting never pushes IDs.
struct FrameStack<'a> {
    sheet: &'a str,
    owner: FrameOwner<'a>,
    path: Vec<&'a str>,
    resolver: Option<&'a dyn FrameResolver>,
}

impl FrameStack<'_> {
    fn paint(&self, ctx: &mut dyn RenderContext, size: (f64, f64), ink: Option<&str>) -> Result<bool, Error> {
        let Some(resolver) = self.resolver else { return Ok(false) };
        if !(size.0 > 0.0 && size.1 > 0.0) {
            return Ok(false);
        }
        let id = FrameId { sheet: self.sheet, owner: self.owner, path: &self.path };
        saved(ctx, |ctx| {
            ctx.clip_rect(0.0, 0.0, size.0, size.1);
            resolver.paint_frame(ctx, id, size, ink)
        })
    }
}

/// Restore the caller's state on both success and a returned paint error.
fn saved<T>(ctx: &mut dyn RenderContext, paint: impl FnOnce(&mut dyn RenderContext) -> Result<T, Error>) -> Result<T, Error> {
    ctx.save();
    let result = paint(ctx);
    ctx.restore();
    result
}

/// Everything the painter reads while it draws one sheet.
struct Env<'a> {
    project: &'a Project,
    bitmaps: &'a Bitmaps,
    options: PaintOptions,
    shaper: CosmicShaper<'static>,
}

type Rect = (f64, f64, f64, f64);

impl<'a> Env<'a> {
    fn new(project: &'a Project, bitmaps: &'a Bitmaps, options: PaintOptions) -> Self {
        Self { project, bitmaps, options, shaper: CosmicShaper::headless() }
    }

    /// `text` with `{{page}}` and `{{pages}}` replaced: the page's place
    /// among the project's pages, and how many there are.
    fn numbered(&self, text: &str, page: &str) -> String {
        if !text.contains("{{") {
            return text.to_owned();
        }
        let number = self.project.pages.iter().position(|known| known.id == page).map_or(0, |at| at + 1);
        text.replace("{{page}}", &number.to_string()).replace("{{pages}}", &self.project.pages.len().to_string())
    }
}

/// Draws a sheet with its bleed margin. The origin is the sheet's top-left
/// corner. What a page's master puts under its objects is drawn under them.
pub fn paint_sheet(
    ctx: &mut dyn RenderContext,
    project: &Project,
    bitmaps: &Bitmaps,
    sheet: &Sheet,
    options: &PaintOptions,
) -> Result<PaintReport, Error> {
    paint_sheet_impl(ctx, project, bitmaps, sheet, options, None)
}

/// Like [`paint_sheet`], offering each visible, nonempty group to `resolver`
/// in place, inside its transforms, clipping, opacity and effect passes.
pub fn paint_sheet_with(
    ctx: &mut dyn RenderContext,
    project: &Project,
    bitmaps: &Bitmaps,
    sheet: &Sheet,
    options: &PaintOptions,
    resolver: &dyn FrameResolver,
) -> Result<PaintReport, Error> {
    paint_sheet_impl(ctx, project, bitmaps, sheet, options, Some(resolver))
}

fn paint_sheet_impl(
    ctx: &mut dyn RenderContext,
    project: &Project,
    bitmaps: &Bitmaps,
    sheet: &Sheet,
    options: &PaintOptions,
    resolver: Option<&dyn FrameResolver>,
) -> Result<PaintReport, Error> {
    let env = Env::new(project, bitmaps, *options);
    let mut report = PaintReport::default();
    let nothing = Pass { around: &[], grid: None, size: (0.0, 0.0), adjustments: Vec::new(), page: "", above: 1.0, ink: None, chain: Vec::new() };
    for at in &sheet.pages {
        let Some(page) = project.page(&at.page) else { continue };
        let bleed = page.bleed.max(0.0);
        saved(ctx, |ctx| {
            ctx.translate(at.x, at.y);
            // A page's objects may run into its bleed, and no further.
            ctx.clip_rect(-bleed, -bleed, page.width + 2.0 * bleed, page.height + 2.0 * bleed);
            if let Some(color) = &page.background {
                ctx.set_global_alpha(1.0);
                ctx.set_fill_color(color);
                ctx.fill_rect(-bleed, -bleed, page.width + 2.0 * bleed, page.height + 2.0 * bleed);
            }
            let (grid, size) = project.grid_of(&page.id);
            let pass = Pass { grid, size, page: &page.id, ..nothing.clone() };
            let shown = project.shown(&page.id);
            let mut frames = FrameStack { sheet: &sheet.id, owner: FrameOwner::Page(&page.id), path: Vec::new(), resolver };
            paint_list(ctx, &env, &shown, &pass, &mut report, &mut frames)?;
            // The grain of the paper, over everything on the page.
            if let Some(texture) = &page.texture {
                let (width, height) = (page.width + 2.0 * bleed, page.height + 2.0 * bleed);
                if let Some(paper) = texture::paper(texture, width, height, env.options.raster_ppi / 72.0) {
                    draw(ctx, &paper, (-bleed, -bleed, width, height));
                }
            }
            Ok(())
        })?;
    }
    if let Some(spread) = project.spread(&sheet.id) {
        saved(ctx, |ctx| {
            ctx.translate(sheet.bleed, sheet.bleed);
            ctx.clip_rect(-sheet.bleed, -sheet.bleed, sheet.width, sheet.height);
            let (grid, size) = project.grid_of(&spread.id);
            let page = sheet.pages.first().map(|at| at.page.as_str()).unwrap_or("");
            let pass = Pass { grid, size, page, ..nothing.clone() };
            let shown = project.shown(&spread.id);
            let mut frames = FrameStack { sheet: &sheet.id, owner: FrameOwner::Spread(&spread.id), path: Vec::new(), resolver };
            paint_list(ctx, &env, &shown, &pass, &mut report, &mut frames)
        })?;
    }
    if env.options.guides {
        guides(ctx, project, sheet);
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
    let bleed = page.bleed.max(0.0);
    let sheet = Sheet {
        id: page.id.clone(),
        width: page.width + 2.0 * bleed,
        height: page.height + 2.0 * bleed,
        bleed,
        pages: vec![SheetPage { x: bleed, y: bleed, page: page.id.clone() }],
    };
    paint_sheet(ctx, project, bitmaps, &sheet, options)
}

/// What an object is drawn with, beyond what it says of itself.
#[derive(Clone)]
struct Pass<'a> {
    /// What holds it: where a text's `wrap` and `next` are looked up.
    around: &'a [Object],
    grid: Option<&'a Grid>,
    /// The size of what holds it.
    size: (f64, f64),
    /// The adjustments above it in what holds it, after those the group that
    /// holds it had.
    adjustments: Vec<&'a Adjustment>,
    page: &'a str,
    /// Opacity accumulated through the current level of the tree.
    above: f64,
    /// A colour every part of it is drawn in: a shadow of it.
    ink: Option<&'a str>,
    /// For text: its chain, as indexes into `around`, itself first.
    chain: Vec<usize>,
}

/// Whether the text of another object in `objects` goes on into `id`.
fn gone_on_to(objects: &[Object], id: &str) -> bool {
    objects.iter().any(|other| matches!(&other.content, Content::Text(text) if text.next.as_deref() == Some(id)))
}

/// Draws `objects`, bottom first. An adjustment draws nothing: the images
/// under it take it. A frame another text object's text goes on into is set
/// with that object.
fn paint_list<'a>(
    ctx: &mut dyn RenderContext,
    env: &Env<'_>,
    objects: &'a [Object],
    pass: &Pass<'_>,
    report: &mut PaintReport,
    frames: &mut FrameStack<'a>,
) -> Result<(), Error> {
    for (under, object) in objects.iter().enumerate() {
        if matches!(object.content, Content::Adjustment(_)) || gone_on_to(objects, &object.id) {
            continue;
        }
        let mut adjustments = pass.adjustments.clone();
        adjustments.extend(objects[under + 1..].iter().filter(|other| other.visible && other.opacity > 0.0).filter_map(|other| match &other.content {
            Content::Adjustment(adjustment) => Some(adjustment),
            _ => None,
        }));
        let frame = object.frame_on(pass.grid, pass.size);
        let chain = match &object.content {
            Content::Text(text) if text.next.is_some() => text_chain(objects, &object.id)?,
            _ => Vec::new(),
        };
        let above = pass.above * object.opacity;
        if !object.visible || above <= 0.0 {
            continue;
        }
        let below = Pass { around: objects, adjustments, chain, above, ..pass.clone() };
        let track = frames.resolver.is_some() && matches!(object.content, Content::Group(_));
        if track {
            frames.path.push(&object.id);
        }
        let result = saved(ctx, |ctx| paint_object(ctx, env, object, frame, &below, report, frames));
        if track {
            frames.path.pop();
        }
        result?;
    }
    Ok(())
}

fn paint_object<'a>(
    ctx: &mut dyn RenderContext,
    env: &Env<'_>,
    object: &'a Object,
    frame: Frame,
    pass: &Pass<'_>,
    report: &mut PaintReport,
    frames: &mut FrameStack<'a>,
) -> Result<(), Error> {
    let (w, h) = (frame.width, frame.height);
    let t = object.transform;
    let (ox, oy) = (t.origin_x * w, t.origin_y * h);
    ctx.translate(frame.x, frame.y);
    ctx.translate(ox, oy);
    if t.rotation != 0.0 {
        ctx.rotate(t.rotation.to_radians());
    }
    if t.scale_x != 1.0 || t.scale_y != 1.0 {
        ctx.scale(t.scale_x, t.scale_y);
    }
    ctx.translate(-ox, -oy);
    ctx.set_global_alpha(pass.above.min(1.0));

    let is_shape = matches!(object.content, Content::Shape(_));
    // Both paths intersect the current clip, including any ancestor clips.
    if let Some(clip) = &object.clip {
        clip_path(ctx, clip, (w, h)).map_err(|why| problem(object, &why.to_string()))?;
    }
    if let Some(Mask::Path(clip)) = &object.mask {
        clip_path(ctx, clip, (w, h)).map_err(|why| problem(object, &why.to_string()))?;
    }
    // A mask that is pixels or a gradient is multiplied into the object's own pixels.
    let mask = match &object.mask {
        Some(Mask::Asset(id)) => match env.bitmaps.get(id) {
            Some(bitmap) => Some(RasterMask::Bitmap(bitmap)),
            None => {
                report.missing_assets.push(object.id.clone());
                None
            }
        },
        Some(Mask::Gradient(gradient)) => Some(RasterMask::Gradient(gradient)),
        _ => None,
    };
    if !matches!(&object.mask, Some(Mask::Asset(_))) || mask.is_some() {
        match &object.content {
            Content::Image(picture) => paint_image(ctx, env, object, (w, h), picture, &pass.adjustments, pass.ink, report)?,
            Content::Reference(picture) => {
                if env.options.show_reference {
                    paint_image(ctx, env, object, (w, h), picture, &[], pass.ink, report)?;
                }
            }
            Content::Text(content) => paint_text(ctx, env, object, frame, (w, h), content, pass, mask, report)?,
            Content::Shape(_) | Content::Group(_) => {
                let (shape, group) = match &object.content {
                    Content::Shape(shape) => (Some(shape), None),
                    Content::Group(group) => (None, Some(group)),
                    _ => (None, None),
                };
                let stroke = object.stroke.as_ref();
                let mut draws = |ctx: &mut dyn RenderContext, ink: Option<&str>, target: LayerTarget| {
                    if let Some(group) = group {
                        if frames.paint(ctx, (w, h), ink)? {
                            return Ok(());
                        }
                        let inner = Pass {
                            around: &group.children,
                            grid: group.grid.as_ref(),
                            size: (w, h),
                            adjustments: pass.adjustments.clone(),
                            page: pass.page,
                            // A temporary bitmap gets the group's alpha when composited.
                            above: match target {
                                LayerTarget::Direct => pass.above,
                                LayerTarget::Raster => 1.0,
                            },
                            ink,
                            chain: Vec::new(),
                        };
                        paint_list(ctx, env, &group.children, &inner, report, frames)
                    } else if let Some(shape) = shape {
                        paint_shape(ctx, (w, h), shape, stroke, ink).map_err(|why| problem(object, &why.to_string()))
                    } else {
                        Ok(())
                    }
                };
                match (pass.ink, mask) {
                    // A descendant still contributes its mask to a sharp
                    // ancestor shadow, without casting further shadows.
                    (Some(ink), Some(mask)) if w > 0.0 && h > 0.0 => {
                        let rect = (0.0, 0.0, w, h);
                        let (pixels, scale) = rasterize(env, rect, &mut |inner| draws(inner, Some(ink), LayerTarget::Raster))?;
                        draw(ctx, &masked(pixels, mask, rect, (w, h), scale), rect);
                    }
                    (Some(_), Some(_)) => {}
                    (Some(ink), None) => draws(ctx, Some(ink), LayerTarget::Direct)?,
                    (None, mask) => paint_layers(ctx, env, object, (w, h), reaches(object, (w, h)), mask, &mut draws)?,
                }
            }
            Content::Adjustment(_) => {}
        }
    }
    if let (Some(stroke), false) = (&object.stroke, is_shape) {
        ctx.set_stroke_color(&stroke.color);
        ctx.set_stroke_width(stroke.width);
        ctx.set_line_dash(&[]);
        ctx.stroke_rect(0.0, 0.0, w, h);
    }
    Ok(())
}

/// A mask that is not a vector path.
enum RasterMask<'a> {
    Bitmap(&'a Bitmap),
    Gradient(&'a GradientMask),
}

fn problem(object: &Object, why: &str) -> Error {
    Error::Project(format!("object {}: {why}", object.id))
}

/// Clips to a vector path, stretched from its viewbox onto a box of `size`.
fn clip_path(ctx: &mut dyn RenderContext, clip: &ClipPath, size: (f64, f64)) -> Result<(), Error> {
    let segments = path::parse(&clip.path)?;
    let (vw, vh) = clip.viewbox.unwrap_or(size);
    if vw <= 0.0 || vh <= 0.0 {
        return Err(Error::Path("the viewbox of a clip path is empty".into()));
    }
    trace(ctx, &segments, size.0 / vw, size.1 / vh);
    ctx.clip();
    Ok(())
}

/// What an object can touch, in its own coordinates: its frame, and for a
/// group what each of its children can touch once turned.
fn reaches(object: &Object, size: (f64, f64)) -> Rect {
    let mut rect = (0.0, 0.0, size.0, size.1);
    let Content::Group(group) = &object.content else { return rect };
    for child in &group.children {
        if !child.visible || !(child.opacity > 0.0) || matches!(child.content, Content::Adjustment(_)) {
            continue;
        }
        let frame = child.frame_on(group.grid.as_ref(), size);
        let own = reaches(child, (frame.width, frame.height));
        let t = child.transform;
        let (ox, oy) = (t.origin_x * frame.width, t.origin_y * frame.height);
        let (cos, sin) = (t.rotation.to_radians().cos(), t.rotation.to_radians().sin());
        for (x, y) in [(own.0, own.1), (own.0 + own.2, own.1), (own.0, own.1 + own.3), (own.0 + own.2, own.1 + own.3)] {
            let (across, down) = ((x - ox) * t.scale_x, (y - oy) * t.scale_y);
            let (x, y) = (frame.x + ox + across * cos - down * sin, frame.y + oy + across * sin + down * cos);
            // A child extending to the left or top must not crop the frame itself.
            let (left, top) = (rect.0.min(x), rect.1.min(y));
            rect = (left, top, (rect.0 + rect.2).max(x) - left, (rect.1 + rect.3).max(y) - top);
        }
    }
    rect
}

/// How far, in points, anything drawn around an object reaches from what it
/// touches: the spread of its softest shadow and the reach of its widest
/// outline.
fn spread_of(object: &Object, light: &[Shadow]) -> f64 {
    object
        .shadows(light)
        .map(|shadow| 1.5 * shadow.blur.max(0.0))
        .chain(object.outlines.iter().map(|outline| outline.width.max(0.0) + outline.roughness.max(0.0)))
        .fold(0.0, f64::max)
}

/// Draws what `draws` draws, from `rect` of the object's own coordinates,
/// into pixels. The outcome is its pixels and how many of them a point takes.
fn rasterize(env: &Env<'_>, rect: Rect, draws: &mut dyn FnMut(&mut dyn RenderContext) -> Result<(), Error>) -> Result<(Bitmap, f64), Error> {
    let wanted = if env.options.raster_ppi.is_finite() { env.options.raster_ppi / 72.0 } else { 0.0 };
    let longest = wanted * rect.2.max(rect.3);
    if !(wanted > 0.0) || !(rect.2 > 0.0) || !(rect.3 > 0.0) {
        return Err(Error::Export("there is nothing to take pixels of".into()));
    }
    let per_point = if longest > RASTER_LIMIT { wanted * RASTER_LIMIT / longest } else { wanted };
    let pixels = |points: f64| ((points * per_point).ceil() as i64).clamp(1, RASTER_LIMIT as i64) as u32;
    let spec = ExportSpec { width_px: pixels(rect.2), height_px: pixels(rect.3), dpr: per_point, background: None };
    let mut problem = None;
    let image = render_to_rgba(&spec, |inner| {
        inner.scale(per_point, per_point);
        inner.translate(-rect.0, -rect.1);
        if let Err(why) = draws(inner) {
            problem = Some(why);
        }
    })
    .map_err(|why| Error::Export(why.to_string()))?;
    match problem {
        Some(why) => Err(why),
        None => Ok((Bitmap { width: image.width, height: image.height, rgba: image.rgba }, per_point)),
    }
}

/// `content`, of which only what `mask` lets through shows. `rect` is where
/// the content sits in the object; `size` is the object's frame.
fn masked(mut content: Bitmap, mask: RasterMask<'_>, rect: Rect, size: (f64, f64), per_point: f64) -> Bitmap {
    // How many pixels the object's frame takes at the content's own scale.
    let frame_pixels = |points: f64| ((points.max(0.0) * per_point).ceil() as usize).max(1);
    let (across, down) = (frame_pixels(size.0), frame_pixels(size.1));
    // An asset's mask is stretched onto the frame once, and read from there.
    let stretched = match &mask {
        RasterMask::Bitmap(bitmap) if bitmap.width > 0 && bitmap.height > 0 => {
            raster::resample(&raster::coverage(bitmap), bitmap.width as usize, bitmap.height as usize, across, down)
        }
        _ => Vec::new(),
    };
    let stops = match &mask {
        RasterMask::Gradient(gradient) => sorted(&gradient.stops),
        _ => Vec::new(),
    };
    for row in 0..content.height {
        let y = rect.1 + (f64::from(row) + 0.5) / per_point;
        for column in 0..content.width {
            let x = rect.0 + (f64::from(column) + 0.5) / per_point;
            let coverage = if x < 0.0 || y < 0.0 || x >= size.0 || y >= size.1 {
                0.0
            } else {
                match &mask {
                    RasterMask::Bitmap(_) => {
                        let at = (y * per_point) as usize * across + (x * per_point) as usize;
                        stretched.get(at).copied().unwrap_or(0.0)
                    }
                    RasterMask::Gradient(gradient) => along(&stops, gradient.from, gradient.to, x, y),
                }
            };
            // Keep holes and partial opacity in the source silhouette.
            let alpha = &mut content.rgba[((row * content.width + column) * 4 + 3) as usize];
            *alpha = (f32::from(*alpha) * coverage + 0.5) as u8;
        }
    }
    content
}


fn sorted(stops: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut stops = stops.to_vec();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    stops
}

/// How much a gradient mask lets through at the point (`x`, `y`) of the
/// object: along the line from `from` to `to`, between its stops.
fn along(stops: &[(f64, f64)], from: (f64, f64), to: (f64, f64), x: f64, y: f64) -> f32 {
    let Some(first) = stops.first() else { return 1.0 };
    let Some(last) = stops.last() else { return 1.0 };
    let (across, down) = (to.0 - from.0, to.1 - from.1);
    let length = across * across + down * down;
    let at = if length <= 0.0 { 0.0 } else { (((x - from.0) * across + (y - from.1) * down) / length).clamp(0.0, 1.0) };
    let shows = if at <= first.0 {
        first.1
    } else if at >= last.0 {
        last.1
    } else {
        let pair = stops.windows(2).find(|pair| at <= pair[1].0).unwrap_or(&stops[stops.len() - 2..]);
        let span = pair[1].0 - pair[0].0;
        let part = if span <= 0.0 { 1.0 } else { (at - pair[0].0) / span };
        pair[0].1 + (pair[1].1 - pair[0].1) * part
    };
    shows.clamp(0.0, 1.0) as f32
}

/// The object as one flat colour.
fn silhouette(bitmap: &Bitmap, color: &str) -> Result<Bitmap, String> {
    let [r, g, b, a] = colour::rgba(color)?;
    let mut out = bitmap.clone();
    for px in out.rgba.chunks_exact_mut(4) {
        px[0] = r;
        px[1] = g;
        px[2] = b;
        px[3] = (u32::from(px[3]) * u32::from(a) / 255) as u8;
    }
    Ok(out)
}

fn draw(ctx: &mut dyn RenderContext, bitmap: &Bitmap, at: (f64, f64, f64, f64)) {
    if let Some(painter) = ctx.image_painter() {
        painter.draw_image_rgba(&bitmap.rgba, bitmap.width, bitmap.height, at.0, at.1, at.2, at.3);
    }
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

/// An image and everything drawn with it.
#[allow(clippy::too_many_arguments)]
fn paint_image(
    ctx: &mut dyn RenderContext,
    env: &Env<'_>,
    object: &Object,
    size: (f64, f64),
    picture: &Picture,
    adjustments: &[&Adjustment],
    ink: Option<&str>,
    report: &mut PaintReport,
) -> Result<(), Error> {
    let (w, h) = size;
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
    let cut: &Bitmap = match &object.mask {
        Some(Mask::Asset(id)) => {
            let Some(mask) = env.bitmaps.get(id) else {
                report.missing_assets.push(object.id.clone());
                return Ok(());
            };
            baked = image.cut_out(mask);
            &baked
        }
        _ => image,
    };
    let (dx, dy, dw, dh) = placed(picture.fit, cut, w, h);
    // What the adjustments above it change: those that name every image, and those that name this one.
    let changed: Vec<&Adjustment> = adjustments
        .iter()
        .copied()
        .filter(|adjustment| adjustment.targets.as_ref().map_or(true, |ids| ids.contains(&object.id)))
        .collect();
    let adjusted;
    let mut now: &Bitmap = cut;
    if !changed.is_empty() && ink.is_none() {
        adjusted = adjust::adjust(cut, &changed);
        now = &adjusted;
    }
    let faded;
    if let Some(Mask::Gradient(gradient)) = &object.mask {
        faded = faded_by(now, gradient, (dx, dy, dw, dh));
        now = &faded;
    }
    let textured;
    if let Some(texture) = &object.texture {
        let per_point = if dw > 0.0 { now.width as f64 / dw } else { 1.0 };
        textured = texture::lay(texture, now, env.bitmaps, per_point, (dx, dy)).map_err(|why| problem(object, &why.to_string()))?;
        now = &textured;
    }
    if dw <= 0.0 || dh <= 0.0 {
        return Ok(());
    }
    let cropped = picture.fit == Fit::Fill && (dx < 0.0 || dy < 0.0 || dx + dw > w || dy + dh > h);
    let at = (dx, dy, dw, dh);
    if let Some(ink) = ink {
        let flat = silhouette(now, ink).map_err(|why| problem(object, &why))?;
        draw(ctx, &flat, at);
    } else if object.needs_raster(&env.project.light) {
        let per_point = now.width as f64 / dw;
        let spread = spread_of(object, &env.project.light);
        let (pad, under, over) = layers(env, object, now, per_point, spread)?;
        let origin = (dx - pad as f64 / per_point, dy - pad as f64 / per_point);
        for layer in &under {
            draw(ctx, &layer.bitmap, layer.at(origin, per_point));
        }
        // Only the image is cut at the frame's edge; its shadow and its outline are not.
        ctx.save();
        if cropped {
            ctx.clip_rect(0.0, 0.0, w, h);
        }
        draw(ctx, now, at);
        ctx.restore();
        for layer in &over {
            draw(ctx, &layer.bitmap, layer.at(origin, per_point));
        }
    } else {
        // A sharp shadow is the image's own silhouette in another colour.
        for shadow in object.shadows(&env.project.light).filter(|shadow| !shadow.inner) {
            let flat = silhouette(now, &shadow.color).map_err(|why| problem(object, &format!("the shadow colour {why}")))?;
            draw(ctx, &flat, (dx + shadow.x, dy + shadow.y, dw, dh));
        }
        ctx.save();
        if cropped {
            ctx.clip_rect(0.0, 0.0, w, h);
        }
        draw(ctx, now, at);
        ctx.restore();
    }
    Ok(())
}

/// An image of which a gradient mask shows more along a line. `at` is where
/// the image sits in the object.
fn faded_by(bitmap: &Bitmap, mask: &GradientMask, at: (f64, f64, f64, f64)) -> Bitmap {
    let stops = sorted(&mask.stops);
    let mut kept = Vec::with_capacity((bitmap.width * bitmap.height) as usize);
    for row in 0..bitmap.height {
        let y = at.1 + (f64::from(row) + 0.5) * at.3 / f64::from(bitmap.height.max(1));
        for column in 0..bitmap.width {
            let x = at.0 + (f64::from(column) + 0.5) * at.2 / f64::from(bitmap.width.max(1));
            kept.push(along(&stops, mask.from, mask.to, x, y));
        }
    }
    raster::with_alpha(bitmap, &kept)
}

/// One thing drawn with an object: its pixels, and where they sit.
struct Layer {
    bitmap: Bitmap,
    /// From the object's own corner, in points.
    x: f64,
    y: f64,
}

impl Layer {
    /// Where the layer is drawn when the first of them sits at `origin`.
    fn at(&self, origin: (f64, f64), per_point: f64) -> (f64, f64, f64, f64) {
        (origin.0 + self.x, origin.1 + self.y, self.bitmap.width as f64 / per_point, self.bitmap.height as f64 / per_point)
    }
}

/// The shadows and outlines drawn with an object from its own pixels:
/// `content` is the object as it will be shown. The outcome is the rows and
/// columns of margin around it, what goes under it, bottom first, and what
/// goes over it.
fn layers(env: &Env<'_>, object: &Object, content: &Bitmap, per_point: f64, spread: f64) -> Result<(usize, Vec<Layer>, Vec<Layer>), Error> {
    let (w, h) = (content.width as usize, content.height as usize);
    let pad = (spread * per_point).ceil() as usize;
    let (wide, tall) = (w + 2 * pad, h + 2 * pad);
    let full = raster::padded(&raster::alpha(content), w, h, pad, 0.0).0;
    let reach = |points: f64| (points * per_point) as f32;
    let shape = matches!(object.content, Content::Shape(_));
    let shadow_color = |shadow: &Shadow| colour::rgba(&shadow.color).map_err(|why| problem(object, &format!("the shadow colour {why}")));
    let mut under = Vec::new();
    let mut over = Vec::new();

    // Shadows behind: the silhouette blurred, moved by where the light is.
    for shadow in object.shadows(&env.project.light).filter(|shadow| !shadow.inner) {
        let mut soft = full.clone();
        if shadow.blur > 0.0 {
            raster::blur(&mut soft, wide, tall, reach(shadow.blur / 2.0));
        }
        under.push(Layer { bitmap: raster::flat(wide, tall, shadow_color(shadow)?, &soft), x: shadow.x, y: shadow.y });
    }
    // Outlines outside the edge, widest first.
    let mut outlines: Vec<&Outline> = object.outlines.iter().filter(|outline| !shape || outline.roughness > 0.0).collect();
    outlines.sort_by(|a, b| b.width.total_cmp(&a.width));
    for outline in outlines.iter().filter(|outline| !outline.inside) {
        let color = colour::rgba(&outline.color).map_err(|why| problem(object, &format!("the outline colour {why}")))?;
        let band = raster::outline(&full, wide, tall, reach(outline.width), reach(outline.roughness), false);
        under.push(Layer { bitmap: raster::flat(wide, tall, color, &band), x: 0.0, y: 0.0 });
    }
    // Shadows inside the edge: the darkness outside, blurred and moved in
    // by where the light is, held inside the silhouette.
    for shadow in object.shadows(&env.project.light).filter(|shadow| shadow.inner) {
        let mut outside: Vec<f32> = full.iter().map(|kept| 1.0 - kept).collect();
        if shadow.blur > 0.0 {
            raster::blur(&mut outside, wide, tall, reach(shadow.blur / 2.0));
        }
        let (across, down) = ((shadow.x * per_point).round() as isize, (shadow.y * per_point).round() as isize);
        let mut dark = vec![0.0_f32; wide * tall];
        for row in 0..tall {
            let from_row = row as isize - down;
            for column in 0..wide {
                let from_column = column as isize - across;
                let shade = if from_row >= 0 && from_column >= 0 && (from_row as usize) < tall && (from_column as usize) < wide {
                    outside[from_row as usize * wide + from_column as usize]
                } else {
                    1.0
                };
                dark[row * wide + column] = full[row * wide + column] * shade;
            }
        }

        over.push(Layer { bitmap: raster::flat(wide, tall, shadow_color(shadow)?, &dark), x: 0.0, y: 0.0 });
    }
    // Outlines inside the edge, widest first.
    for outline in outlines.iter().filter(|outline| outline.inside) {
        let color = colour::rgba(&outline.color).map_err(|why| problem(object, &format!("the outline colour {why}")))?;
        let band = raster::outline(&full, wide, tall, reach(outline.width), reach(outline.roughness), true);
        over.push(Layer { bitmap: raster::flat(wide, tall, color, &band), x: 0.0, y: 0.0 });
    }
    Ok((pad, under, over))
}

/// A fresh raster context starts at full alpha. The destination already
/// carries the accumulated opacity of the object being composited.
#[derive(Clone, Copy)]
enum LayerTarget {
    Direct,
    Raster,
}

/// Draws an object that is not an image, with what goes under and over it.
/// `draws` draws the object itself, in one flat colour when it is given one.
fn paint_layers(
    ctx: &mut dyn RenderContext,
    env: &Env<'_>,
    object: &Object,
    size: (f64, f64),
    bounds: Rect,
    mask: Option<RasterMask<'_>>,
    draws: &mut dyn FnMut(&mut dyn RenderContext, Option<&str>, LayerTarget) -> Result<(), Error>,
) -> Result<(), Error> {
    let light = &env.project.light;
    let shadows: Vec<&Shadow> = object.shadows(light).collect();
    let shape = matches!(object.content, Content::Shape(_));
    // A shape's outline is its path stroked, unless its edge is to be rough; an outline of anything else is pixels.
    let mut vector: Vec<&Outline> = object.outlines.iter().filter(|outline| shape && outline.roughness <= 0.0).collect();
    vector.sort_by(|a, b| b.width.total_cmp(&a.width));
    let as_pixels = shadows.iter().any(|shadow| shadow.blur > 0.0 || shadow.inner)
        || mask.is_some()
        || object.texture.is_some()
        || object.outlines.iter().any(|outline| !shape || outline.roughness > 0.0);
    if !as_pixels {
        for shadow in shadows.iter().filter(|shadow| !shadow.inner) {
            saved(ctx, |ctx| {
                ctx.translate(shadow.x, shadow.y);
                draws(ctx, Some(&shadow.color), LayerTarget::Direct)
            })?;
        }
        stroke_outlines(ctx, object, size, &vector, false)?;
        draws(ctx, None, LayerTarget::Direct)?;
        stroke_outlines(ctx, object, size, &vector, true)?;
        return Ok(());
    }
    let spread = spread_of(object, light);
    let rect = (bounds.0 - spread - 1.0, bounds.1 - spread - 1.0, bounds.2 + 2.0 * (spread + 1.0), bounds.3 + 2.0 * (spread + 1.0));
    let (mut content, per_point) = rasterize(env, rect, &mut |inner| draws(inner, None, LayerTarget::Raster))?;
    let has_mask = mask.is_some();
    if let Some(mask) = mask {
        content = masked(content, mask, rect, size, per_point);
    }
    let shown = if let Some(texture) = &object.texture {
        Some(texture::lay(texture, &content, env.bitmaps, per_point, (rect.0, rect.1)).map_err(|why| problem(object, &why.to_string()))?)
    } else {
        None
    };
    let content = shown.as_ref().unwrap_or(&content);
    let (pad, under, over) = layers(env, object, content, per_point, spread)?;
    let origin = (rect.0 - pad as f64 / per_point, rect.1 - pad as f64 / per_point);
    for layer in &under {
        draw(ctx, &layer.bitmap, layer.at(origin, per_point));
    }
    match &shown {
        // Under a mask or a texture the object is its pixels.
        Some(shown) => draw(ctx, shown, (rect.0, rect.1, rect.2, rect.3)),
        None => {
            stroke_outlines(ctx, object, size, &vector, false)?;
            // Replaying the original commands here would bypass the raster mask.
            if has_mask {
                draw(ctx, content, rect);
            } else {
                draws(ctx, None, LayerTarget::Direct)?;
            }
        }
    }
    for layer in &over {
        draw(ctx, &layer.bitmap, layer.at(origin, per_point));
    }
    if shown.is_none() {
        stroke_outlines(ctx, object, size, &vector, true)?;
    }
    Ok(())
}

/// A shape's outlines outside its edge, or the ones inside it.
fn stroke_outlines(ctx: &mut dyn RenderContext, object: &Object, size: (f64, f64), outlines: &[&Outline], inside: bool) -> Result<(), Error> {
    for outline in outlines.iter().filter(|outline| outline.inside == inside) {
        stroke_shape(ctx, object, size, outline.width, &outline.color, inside)?;
    }
    Ok(())
}

/// A shape's path stroked `width` points out from its edge: half of a line
/// twice as wide, of which the fill covers the other half. Inside the edge,
/// the stroke is clipped to the path.
fn stroke_shape(ctx: &mut dyn RenderContext, object: &Object, size: (f64, f64), width: f64, color: &str, inside: bool) -> Result<(), Error> {
    let Content::Shape(shape) = &object.content else { return Ok(()) };
    let segments = path::parse(&shape.path).map_err(|why| problem(object, &why.to_string()))?;
    let (vw, vh) = shape.viewbox.unwrap_or(size);
    if vw <= 0.0 || vh <= 0.0 || width <= 0.0 {
        return Ok(());
    }
    let (kx, ky) = (size.0 / vw, size.1 / vh);
    if inside {
        trace(ctx, &segments, kx, ky);
        ctx.save();
        ctx.clip();
    }
    trace(ctx, &segments, kx, ky);
    ctx.set_line_join("round");
    ctx.set_line_cap("round");
    ctx.set_line_dash(&[]);
    ctx.set_stroke_color(color);
    ctx.set_stroke_width(2.0 * width);
    ctx.stroke();
    if inside {
        ctx.restore();
    }
    Ok(())
}

/// The text of one frame, set.
enum Laid {
    /// Each paragraph's top in the frame and its layout, in a frame that
    /// needs nothing flowed around: the first is the frame's inset.
    Plain(Vec<(f64, ParagraphLayout)>, f64),
    /// Lines that flowed around things, and the text box of each frame of
    /// the chain, in the coordinates of the frame the text starts in.
    Flowed(Box<flow::Flow>, Vec<Frame>),
}

#[allow(clippy::too_many_arguments)]
fn paint_text(
    ctx: &mut dyn RenderContext,
    env: &Env<'_>,
    object: &Object,
    frame: Frame,
    size: (f64, f64),
    text: &TextContent,
    pass: &Pass<'_>,
    mask: Option<RasterMask<'_>>,
    report: &mut PaintReport,
) -> Result<(), Error> {
    let (w, h) = size;
    if w <= 0.0 || h <= 0.0 {
        return Ok(());
    }
    let (laid, overflow) = lay_out(env, object, frame, text, pass)?;
    if overflow {
        report.text_overflow.push(object.id.clone());
    }
    // Where the text is set, from the corner of the frame it starts in: that frame, and the ones it goes on into.
    let bounds = match &laid {
        Laid::Plain(..) => (0.0, 0.0, w, h),
        Laid::Flowed(_, own) => {
            let whole: Rect = (0.0, 0.0, w, h);
            own.iter().fold(whole, |all, frame| {
            let (left, top) = (all.0.min(frame.x), all.1.min(frame.y));
                (left, top, (all.0 + all.2).max(frame.x + frame.width) - left, (all.1 + all.3).max(frame.y + frame.height) - top)
            })
        }
    };
    let color = &text.style.color;
    let mut draws = |ctx: &mut dyn RenderContext, ink: Option<&str>, _: LayerTarget| {
        ctx.save();
        ctx.clip_rect(bounds.0, bounds.1, bounds.2, bounds.3);
        draw_laid(ctx, &laid, ink, color);
        ctx.restore();
        Ok(())
    };
    if let Some(ink) = pass.ink {
        draws(ctx, Some(ink), LayerTarget::Direct)?;
    } else {
        paint_layers(ctx, env, object, size, bounds, mask, &mut draws)?;
    }
    Ok(())
}

/// The box the text of a frame is set in.
fn text_box(frame: Frame, inset: f64) -> Frame {
    Frame::new(frame.x + inset, frame.y + inset, (frame.width - 2.0 * inset).max(0.0), (frame.height - 2.0 * inset).max(0.0))
}

/// Sets the text of `object`: the way [`uzor_text::layout_paragraph`] sets
/// a paragraph when nothing is to be flowed around, else by [`flow::flow`],
/// in the text boxes of the frames of its chain. The outcome also says
/// whether text is left over.
fn lay_out(env: &Env<'_>, object: &Object, frame: Frame, text: &TextContent, pass: &Pass<'_>) -> Result<(Laid, bool), Error> {
    let style = &text.style;
    let inset = style.inset.max(0.0);
    let source = env.numbered(&text.text, pass.page);
    if text.next.is_some() || !text.wrap.is_empty() || !text.exclude.is_empty() {
        // The text boxes of the chain, in the coordinates of what holds it.
        let mut boxes = vec![text_box(frame, inset)];
        boxes.extend(pass.chain.iter().skip(1).map(|&at| {
            let next = &pass.around[at];
            let inset = match &next.content {
                Content::Text(next) => next.style.inset.max(0.0),
                _ => 0.0,
            };
            text_box(next.frame_on(pass.grid, pass.size), inset)
        }));
        let obstacles = text::silhouette::Obstacles::new(object, pass.around, env.bitmaps, pass.grid, pass.size);
        let (laid, overflow) = {
            let laid = flow::flow(&env.shaper, &source, style, &env.project.styles, &obstacles, &boxes)?;
            let overflow = laid.overflow;
            let own = boxes.iter().map(|b| Frame::new(b.x - frame.x, b.y - frame.y, b.width, b.height)).collect();
            (Laid::Flowed(Box::new(laid), own), overflow)
        };
        return Ok((laid, overflow));
    }

    let width = (frame.width - 2.0 * inset).max(0.0);
    let mut paragraphs = Vec::new();
    let (mut top, mut blank_before) = (0.0, false);
    for line in source.split('\n') {
        if line.trim().is_empty() {
            blank_before = true;
            continue;
        }
        if blank_before && !paragraphs.is_empty() {
            top += style.paragraph_gap.max(0.0);
        }
        blank_before = false;
        let pieces = markup::pieces(line, style, &env.project.styles)?;
        let runs: Vec<StyledRun<'_>> = pieces
            .iter()
            .map(|piece| {
                let mut run = StyledRun::new(&piece.text, flow::font(&piece.style)).with_letter_spacing(piece.style.letter_spacing);
                if piece.style.color != style.color {
                    run = run.with_color(flow::packed(&piece.style.color));
                }
                if piece.style.underline {
                    run = run.with_decoration(TextDecoration::underline());
                }
                run
            })
            .collect();
        let mut paragraph = Paragraph::new(&runs, width).with_align(align(style.align));
        if let Some(height) = style.line_height {
            paragraph = paragraph.with_line_height(height);
        }
        // The breaker that can hyphenate is the one that reads the language.
        paragraph = match style.hyphen {
            Hyphen::None => paragraph,
            Hyphen::English => paragraph.with_break_strategy(BreakStrategy::KnuthPlass).with_hyphenation(Hyphenation::English),
            Hyphen::Russian => paragraph.with_break_strategy(BreakStrategy::KnuthPlass).with_hyphenation(Hyphenation::Russian),
        };
        let layout = layout_paragraph(&paragraph, &env.shaper);
        let height = layout.height;
        paragraphs.push((top, layout));
        top += height;
    }
    let over = width <= 0.0 || top > frame.height - 2.0 * inset + 0.01;
    Ok((Laid::Plain(paragraphs, inset), over))
}

fn align(align: Align) -> ParagraphAlign {
    match align {
        Align::Left => ParagraphAlign::Left,
        Align::Center => ParagraphAlign::Center,
        Align::Right => ParagraphAlign::Right,
        Align::Justify => ParagraphAlign::Justify,
    }
}

/// Draws text that is set: every cluster where its layout put it.
fn draw_laid(ctx: &mut dyn RenderContext, laid: &Laid, ink: Option<&str>, color: &str) {
    ctx.set_text_align(TextAlign::Left);
    ctx.set_text_baseline(TextBaseline::Alphabetic);
    match laid {
        Laid::Plain(paragraphs, inset) => {
            for (top, layout) in paragraphs {
                for glyph in &layout.glyphs {
                    if glyph.cluster.is_empty() {
                        continue;
                    }
                    ctx.set_font(&glyph.font.to_css_font());
                    let own = glyph.color.map(|color| format!("#{color:08x}"));
                    ctx.set_fill_color(ink.or(own.as_deref()).unwrap_or(color));
                    ctx.fill_text(&glyph.cluster, inset + glyph.x, inset + top + glyph.y);
                }
                if ink.is_none() {
                    draw_decorations(ctx, (*inset, inset + top), layout, color);
                }
            }
        }
        Laid::Flowed(set, boxes) => {
            for (lines, frame) in set.frames.iter().zip(boxes) {
                // What is set in a frame is cut at its edges.
                ctx.save();
                ctx.clip_rect(frame.x, frame.y, frame.width, frame.height);
                for line in lines {
                    for run in &line.runs {
                        let layout = &set.layouts[run.layout];
                        let rise = layout.lines.first().map_or(0.0, |first| first.baseline_y);
                        let (left, base) = (frame.x + run.x, frame.y + line.top + line.baseline);
                        let own = format!("#{:08x}", run.color);
                        for (index, glyph) in layout.glyphs.iter().enumerate() {
                            if glyph.cluster.is_empty() {
                                continue;
                            }
                            ctx.set_font(&glyph.font.to_css_font());
                            ctx.set_fill_color(ink.unwrap_or(&own));
                            ctx.fill_text(&glyph.cluster, left + glyph.x + index as f64 * run.letter_spacing, base + glyph.y - rise);
                        }
                        if ink.is_none() && run.underline {
                            ctx.set_fill_color(&own);
                            ctx.fill_rect(left, base + run.size * 0.12, run.width, (run.size / 14.0).max(0.5));
                        }
                    }
                }
                ctx.restore();
            }
        }
    }
}

/// The text frames in `objects`, at any depth of their groups, whose text
/// does not fit them and the frames it goes on into.
pub(crate) fn overflowing(
    project: &Project,
    bitmaps: &Bitmaps,
    objects: &[Object],
    grid: Option<&Grid>,
    size: (f64, f64),
    page: &str,
) -> Result<Vec<String>, Error> {
    let env = Env::new(project, bitmaps, PaintOptions::default());
    let pass = Pass { around: objects, grid, size, adjustments: Vec::new(), page, above: 1.0, ink: None, chain: Vec::new() };
    let mut out = Vec::new();
    overflowing_in(&env, objects, &pass, &mut out)?;
    Ok(out)
}

fn overflowing_in(env: &Env<'_>, objects: &[Object], pass: &Pass<'_>, out: &mut Vec<String>) -> Result<(), Error> {
    for object in objects {
        if !object.visible {
            continue;
        }
        let frame = object.frame_on(pass.grid, pass.size);
        match &object.content {
            Content::Text(text) => {
                if gone_on_to(objects, &object.id) {
                    continue;
                }
                let chain = if text.next.is_some() { text_chain(objects, &object.id)? } else { Vec::new() };
                let pass = Pass { around: objects, adjustments: Vec::new(), chain, ..pass.clone() };
                if lay_out(env, object, frame, text, &pass)?.1 {
                    out.push(object.id.clone());
                }
            }
            Content::Group(group) => {
                let inner = Pass { around: &group.children, grid: group.grid.as_ref(), size: (frame.width, frame.height), adjustments: Vec::new(), chain: Vec::new(), ..pass.clone() };
                overflowing_in(env, &group.children, &inner, out)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Puts a shape's path on the context, scaled from its viewbox onto the frame.
fn trace(ctx: &mut dyn RenderContext, segments: &[Segment], kx: f64, ky: f64) {
    ctx.begin_path();
    for segment in segments {
        match *segment {
            Segment::Move(x, y) => ctx.move_to(x * kx, y * ky),
            Segment::Line(x, y) => ctx.line_to(x * kx, y * ky),
            Segment::Quad { cx, cy, x, y } => ctx.quadratic_curve_to(cx * kx, cy * ky, x * kx, y * ky),
            Segment::Cubic { c1x, c1y, c2x, c2y, x, y } => ctx.bezier_curve_to(c1x * kx, c1y * ky, c2x * kx, c2y * ky, x * kx, y * ky),
            Segment::Close => ctx.close_path(),
        }
    }
}

fn paint_shape(ctx: &mut dyn RenderContext, size: (f64, f64), shape: &ShapeContent, stroke: Option<&Stroke>, ink: Option<&str>) -> Result<(), Error> {
    let (w, h) = size;
    if w <= 0.0 || h <= 0.0 {
        return Ok(());
    }
    let segments = path::parse(&shape.path)?;
    let (vw, vh) = shape.viewbox.unwrap_or(size);
    if vw <= 0.0 || vh <= 0.0 {
        return Ok(());
    }
    // A shadow of a shape is its silhouette, filled, whatever the shape fills.
    if let Some(ink) = ink {
        trace(ctx, &segments, w / vw, h / vh);
        ctx.set_fill_color(ink);
        ctx.fill();
        return Ok(());
    }
    trace(ctx, &segments, w / vw, h / vh);
    if let Some(fill) = &shape.fill {
        ctx.set_fill_color(fill);
        ctx.fill();
    }
    if let Some(stroke) = stroke {
        ctx.set_stroke_color(&stroke.color);
        ctx.set_stroke_width(stroke.width);
        ctx.stroke();
    }
    Ok(())
}

/// Draws where the trim box ends, the safe area, the grid and the spine: for
/// a proof, never for a PDF meant for print.
fn guides(ctx: &mut dyn RenderContext, project: &Project, sheet: &Sheet) {
    let rule = |ctx: &mut dyn RenderContext, color: &str, from: (f64, f64), to: (f64, f64)| {
        ctx.set_stroke_color(color);
        ctx.begin_path();
        ctx.move_to(from.0, from.1);
        ctx.line_to(to.0, to.1);
        ctx.stroke();
    };
    ctx.save();
    ctx.set_global_alpha(1.0);
    ctx.set_line_dash(&[4.0, 3.0]);
    ctx.set_line_cap("butt");
    ctx.set_stroke_width(0.5);
    for at in &sheet.pages {
        let Some(page) = project.page(&at.page) else { continue };
        // The trim box.
        ctx.set_stroke_color("#00a8ffff");
        ctx.stroke_rect(at.x, at.y, page.width, page.height);
        // What a guillotine may shave.
        if page.safe > 0.0 {
            ctx.set_stroke_color("#ff9500ff");
            ctx.stroke_rect(at.x + page.safe, at.y + page.safe, (page.width - 2.0 * page.safe).max(0.0), (page.height - 2.0 * page.safe).max(0.0));
        }
        if let Some(grid) = &page.grid {
            let (across, down) = ((page.width - 2.0 * grid.margin + grid.column_gap) / grid.columns.max(1) as f64, (page.height - 2.0 * grid.margin + grid.row_gap) / grid.rows.max(1) as f64);
            for column in 1..grid.columns {
                let x = at.x + grid.margin + f64::from(column) * across;
                rule(ctx, "#ff00ffff", (x, at.y), (x, at.y + page.height));
            }
            for row in 1..grid.rows {
                let y = at.y + grid.margin + f64::from(row) * down;
                rule(ctx, "#ff00ffff", (at.x, y), (at.x + page.width, y));
            }
        }
    }
    if let Some(spine) = spine_of(sheet, project) {
        if spine.half > 0.0 {
            ctx.set_fill_color("#ff3b3014");
            ctx.fill_rect(spine.at - spine.half, 0.0, 2.0 * spine.half, sheet.height);
        }
        rule(ctx, "#ff3b30ff", (spine.at, 0.0), (spine.at, sheet.height));
    }
    ctx.set_line_dash(&[]);
    ctx.restore();
}

#[cfg(test)]
#[path = "layers_tests.rs"]
mod layers_tests;
