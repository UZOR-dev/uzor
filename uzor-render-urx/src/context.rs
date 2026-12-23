//! `UrxRenderContext` — implements the full `uzor::RenderContext` supertrait
//! composition, emits `urx_core::Scene::DrawCommand` events.
//!
//! State management mirrors the Canvas2D semantics used by every other
//! uzor backend (vello-cpu / vello-hybrid / tiny-skia): `save()/restore()`
//! push/pop a frame of {transform, fill_color, stroke_color, stroke_width,
//! line cap/join, global_alpha, font, text align/baseline, blend, clip
//! depth}. `begin_path()` resets the current path; `fill()/stroke()` emit
//! a `FillPath`/`StrokePath` command carrying the buffered path + current
//! style + current transform. Backend reads the `Scene` once and
//! rasterises in painter's order — no statefulness leaks across `Scene`.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};

use kurbo::{
    Affine as KAffine, BezPath, Cap, Join, Point as KPoint, Rect as KRect, Vec2,
};
use peniko::{
    Brush as PenikoBrush, Color, ColorStop, ColorStops, Extend, Gradient,
    LinearGradientPosition, RadialGradientPosition,
};

use uzor_urx_core::scene::{
    Dash as UrxDash, DrawCommand, FillRule, FontId, Glyph, ImageId, ImageLease, LineCap as UrxLineCap,
    LineBatchSegment, LineJoin as UrxLineJoin, Scene, Stroke as UrxStroke,
};

use uzor::fonts::{self, FontFamily};
use uzor::render::{
    BatchPainter, BlendMode as UzorBlendMode, CircleBatch, Effects, GlyphMetric, GradientPainter,
    ImagePainter, LineSegment, Masking, Painter, RenderContext as UzorRenderContext, RenderContextExt,
    ShapeHelpers, TextAlign, TextBaseline, TextBounds, TextMetrics, TextRenderer,
    UiEffectHelpers,
};

// ── Font info (Canvas2D-style font shorthand) ───────────────────────────────

#[derive(Clone, Debug)]
struct FontInfo {
    size:   f32,
    bold:   bool,
    italic: bool,
    family: FontFamily,
}

impl Default for FontInfo {
    fn default() -> Self {
        Self { size: 12.0, bold: false, italic: false, family: FontFamily::Roboto }
    }
}

fn parse_css_font(s: &str) -> FontInfo {
    let p = fonts::parse_css_font(s);
    FontInfo { size: p.size, bold: p.bold, italic: p.italic, family: p.family }
}

// ── Color parsing ───────────────────────────────────────────────────────────

fn parse_color(s: &str) -> Color {
    let (r, g, b, a) = uzor::render::parse_color(s);
    Color::from_rgba8(r, g, b, a)
}

fn apply_alpha(c: Color, alpha: f64) -> Color {
    if alpha >= 1.0 { c } else { c.multiply_alpha(alpha as f32) }
}

// ── Saved state frame ──────────────────────────────────────────────────────

#[derive(Clone)]
struct SavedState {
    transform:     KAffine,
    fill_color:    Color,
    stroke_color:  Color,
    stroke_width:  f64,
    line_cap:      Cap,
    line_join:     Join,
    /// Current dash pattern (Canvas2D's `setLineDash`) — `None` is a
    /// plain solid stroke. Local/user-space lengths, same coordinate
    /// space `stroke_width` and every path coordinate already use — see
    /// `uzor_urx_core::scene::Dash`'s own doc comment for why that
    /// space is the correct one (the emitted `DrawCommand`'s own
    /// `transform` field scales the pattern the same way it scales the
    /// rest of the geometry).
    line_dash:     Option<Vec<f64>>,
    global_alpha:  f64,
    font_info:     FontInfo,
    text_align:    TextAlign,
    text_baseline: TextBaseline,
    blend_mode:    UzorBlendMode,
    /// How many `PushClipRect`/`PushClipRoundedRect` ops were emitted at
    /// this save level. `restore()` emits matching `PopClip`s.
    clip_pushes:   u32,
}

#[derive(Clone)]
struct ShadowState {
    dx:    f64,
    dy:    f64,
    /// Canvas2D `shadowBlur` (CSS blur radius): Gaussian sigma = blur / 2.
    blur:  f64,
    color: Color,
}

/// Layers of a soft shadow: nested rounded rects, outermost first.
const SOFT_SHADOW_LAYERS: usize = 8;

/// `1 - Φ(x)` (upper tail of the standard normal), A&S 7.1.26 erf.
fn normal_tail(x: f64) -> f64 {
    let z = x.abs() / std::f64::consts::SQRT_2;
    let t = 1.0 / (1.0 + 0.327_591_1 * z);
    let poly = t * (0.254_829_592 + t * (-0.284_496_736 + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429))));
    let erf = 1.0 - poly * (-z * z).exp();
    let tail = 0.5 * (1.0 - erf);
    if x >= 0.0 { tail } else { 1.0 - tail }
}

/// The soft shadow of a rounded rect with corner `radius`, blurred by `blur`
/// (Canvas2D `shadowBlur`): `(rect, radius, alpha)` per layer, outermost
/// first. Painted over each other in that order the layers build the
/// Gaussian edge profile `A·(1 − Φ(d/σ))` (d = distance outside the rect
/// edge, σ = blur / 2, A = `alpha`) within ±2σ of the edge. Layers that
/// collapse (a rect inset to nothing) are left out.
fn soft_shadow_layers(rect: KRect, radius: f64, blur: f64, alpha: f64) -> Vec<(KRect, f64, f64)> {
    let sigma = (blur / 2.0).max(0.5);
    let n = SOFT_SHADOW_LAYERS;
    let mut out = Vec::with_capacity(n);
    let mut below = 0.0_f64;
    for i in 0..n {
        let e = 2.0 * sigma * (1.0 - (2 * i + 1) as f64 / n as f64);
        let want = (alpha * normal_tail(e / sigma)).min(0.999);
        let a = 1.0 - (1.0 - want) / (1.0 - below);
        below = want;
        let r = rect.inflate(e, e);
        if r.width() <= 0.0 || r.height() <= 0.0 || a <= 0.0 {
            continue;
        }
        out.push((r, (radius + e).max(0.0), a));
    }
    out
}

/// The rounded rect a path outlines, if it is one: every on-curve point on
/// the bounding box's edges (as `path_round_rect` / the DOM border box
/// paths draw it) and the area of that rounded rect. The radius is read off
/// the first point (`x0 + r, y0`).
fn path_as_round_rect(path: &BezPath) -> Option<(KRect, f64)> {
    use kurbo::{PathEl, Shape};
    let els = path.elements();
    if els.is_empty() || els.len() > 12 {
        return None;
    }
    let b = path.bounding_box();
    const EPS: f64 = 0.01;
    let on_edge = |p: KPoint| (p.x - b.x0).abs() < EPS || (p.x - b.x1).abs() < EPS || (p.y - b.y0).abs() < EPS || (p.y - b.y1).abs() < EPS;
    let mut first = None;
    for el in els {
        let end = match *el {
            PathEl::MoveTo(p) => {
                if first.is_some() {
                    return None;
                }
                first = Some(p);
                p
            }
            PathEl::LineTo(p) | PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => p,
            PathEl::ClosePath => continue,
        };
        if !on_edge(end) {
            return None;
        }
    }
    let p = first?;
    let r = if (p.y - b.y0).abs() < EPS { p.x - b.x0 } else { 0.0 };
    let r = r.clamp(0.0, b.width().min(b.height()) / 2.0);
    // A triangle or a notch can touch all four edges too: the area tells.
    let want = b.area() - (4.0 - std::f64::consts::PI) * r * r;
    ((path.area().abs() - want).abs() <= 0.02 * want.max(1.0)).then_some((b, r))
}

#[derive(Clone, Copy, Debug)]
enum PathHint {
    Empty,
    FullCircle { cx: f64, cy: f64, radius: f64 },
    /// One full axis-aligned ellipse, and nothing else on the path.
    /// `clip()` plus a covering `fillRect` is how the oasis eye slit is
    /// drawn. The rect is larger than the slit; the clip is the slit.
    FullEllipse { cx: f64, cy: f64, rx: f64, ry: f64 },
    Generic,
}

/// Parallel to each `clip()` / `clip_rect()` push. A 3-point path is a
/// real triangle. A lone full ellipse stays an ellipse. Everything else
/// stays an AABB clip.
#[derive(Clone, Copy)]
enum ClipRec {
    Triangle { transform: KAffine, p: [KPoint; 3] },
    Ellipse { transform: KAffine, cx: f64, cy: f64, rx: f64, ry: f64 },
    Other,
}

const IMAGE_INTERN_CAP: usize = 1024;
// Reuse recent uploads only. A window-sized guest image can cost several MiB.
const IMAGE_INTERN_BYTES: usize = 16 * 1024 * 1024;

struct CachedImage {
    lease: ImageLease,
    bytes: usize,
    last_used: u64,
}

fn ellipse_point(cx: f64, cy: f64, rx: f64, ry: f64, rot: f64, ang: f64) -> (f64, f64) {
    let lx = rx * ang.cos();
    let ly = ry * ang.sin();
    let (s, c) = rot.sin_cos();
    (cx + c * lx - s * ly, cy + s * lx + c * ly)
}

fn ellipse_path(cx: f64, cy: f64, rx: f64, ry: f64) -> BezPath {
    let arc = kurbo::Arc::new(
        KPoint::new(cx, cy),
        Vec2::new(rx, ry),
        0.0,
        std::f64::consts::TAU,
        0.0,
    );
    let mut path = BezPath::new();
    path.move_to(KPoint::new(cx + rx, cy));
    for el in arc.append_iter(0.1) {
        path.push(el);
    }
    path.close_path();
    path
}

fn path_triangle(path: &BezPath) -> Option<[KPoint; 3]> {
    let els = path.elements();
    if els.len() != 4 {
        return None;
    }
    match (&els[0], &els[1], &els[2], &els[3]) {
        (
            kurbo::PathEl::MoveTo(a),
            kurbo::PathEl::LineTo(b),
            kurbo::PathEl::LineTo(c),
            kurbo::PathEl::ClosePath,
        ) => Some([*a, *b, *c]),
        _ => None,
    }
}

fn hash_straight(data: &[u8], w: u32, h: u32) -> u64 {
    let mut hasher = DefaultHasher::new();
    data.hash(&mut hasher);
    w.hash(&mut hasher);
    h.hash(&mut hasher);
    hasher.finish()
}

fn stored_matches_straight(stored: &[u8], straight: &[u8]) -> bool {
    if stored.len() != straight.len() {
        return false;
    }
    straight.chunks_exact(4).zip(stored.chunks_exact(4)).all(|(s, p)| {
        let a = u32::from(s[3]);
        let r = ((u32::from(s[0]) * a + 127) / 255) as u8;
        let g = ((u32::from(s[1]) * a + 127) / 255) as u8;
        let b = ((u32::from(s[2]) * a + 127) / 255) as u8;
        p[0] == r && p[1] == g && p[2] == b && p[3] == s[3]
    })
}

// ── UrxRenderContext ────────────────────────────────────────────────────────

/// `uzor::RenderContext` impl that buffers draw events into an
/// `urx_core::Scene`. Backend-agnostic — choose the backend at submit time.
///
/// ## Frame lifecycle
///
/// ```rust,ignore
/// let mut ctx = UrxRenderContext::new(dpr);
/// ctx.begin_frame(width, height);
/// // consumer paints via the standard RenderContext trait surface
/// let scene = ctx.take_scene();
/// // hand to any URX backend
/// ```
pub struct UrxRenderContext {
    scene: Scene,
    stream_id: u64,
    /// Monotonic identity of the currently buffered scene.
    ///
    /// A new revision starts only when the producer begins rebuilding the
    /// frame. Submitting or re-submitting the retained scene does not change
    /// it, so a backend can safely use this value as a coarse cache key.
    revision: u64,
    width:  u32,
    height: u32,
    dpr:    f64,

    // Drawing state
    transform:     KAffine,
    fill_color:    Color,
    stroke_color:  Color,
    stroke_width:  f64,
    line_cap:      Cap,
    line_join:     Join,
    /// See `SavedState::line_dash`'s own doc comment.
    line_dash:     Option<Vec<f64>>,
    global_alpha:  f64,
    font_info:     FontInfo,
    text_align:    TextAlign,
    text_baseline: TextBaseline,
    blend_mode:    UzorBlendMode,

    /// Current Canvas2D-style path buffer.
    path: BezPath,
    /// Exact primitive identity for the subset that can bypass generic path
    /// tessellation without changing the public path API.
    path_hint: PathHint,

    /// Drop shadow (optional). Emitted as a translated pre-pass before the
    /// main draw on `fill_rect` / `fill` / `fill_text` ops.
    shadow: Option<ShadowState>,

    /// Clip stack depth at each save level — `clip()` increments the top,
    /// `restore()` pops matching `PopClip` ops to balance.
    clip_pushes: u32,
    /// One entry per clip pushed since the frame started. `restore`
    /// pops `clip_pushes` of these, matching the `PopClip`s it emits.
    clip_stack: Vec<ClipRec>,

    /// Content reuse for the current and preceding frame. Scene ownership is independent.
    by_hash: HashMap<u64, CachedImage>,
    intern_bytes: usize,

    state_stack: Vec<SavedState>,
}

impl UrxRenderContext {
    pub fn new(dpr: f64) -> Self {
        Self {
            scene:         Scene::new(),
            stream_id: {
                use std::sync::atomic::{AtomicU64, Ordering};
                static NEXT: AtomicU64 = AtomicU64::new(1);
                NEXT.fetch_add(1, Ordering::Relaxed)
            },
            revision:      0,
            width:         0,
            height:        0,
            dpr,
            transform:     KAffine::IDENTITY,
            fill_color:    Color::from_rgba8(0, 0, 0, 255),
            stroke_color:  Color::from_rgba8(0, 0, 0, 255),
            stroke_width:  1.0,
            line_cap:      Cap::Butt,
            line_join:     Join::Miter,
            line_dash:     None,
            global_alpha:  1.0,
            font_info:     FontInfo::default(),
            text_align:    TextAlign::Left,
            text_baseline: TextBaseline::Middle,
            blend_mode:    UzorBlendMode::Normal,
            path:          BezPath::new(),
            path_hint:     PathHint::Empty,
            shadow:        None,
            clip_pushes:   0,
            clip_stack:    Vec::new(),
            intern_bytes:  0,
            by_hash:       HashMap::new(),
            state_stack:   Vec::new(),
        }
    }

    /// Defensive guard for any path-op that kurbo requires be preceded
    /// by a `MoveTo` (line_to, quad_to, curve_to, close_path, arc
    /// segment append). Canvas2D semantics tolerate calling these on
    /// an empty / just-closed path — they implicitly start a fresh
    /// subpath at the given fallback point (or at the op's own
    /// target). kurbo panics with "BezPath must begin with MoveTo",
    /// so we open the subpath ourselves.
    ///
    /// Cheap when the subpath is already open (one `last()` peek +
    /// pattern match) — only walks the elements when the path is
    /// non-empty AND the last element is a `ClosePath`.
    fn ensure_subpath_open(&mut self, fallback: KPoint) {
        let needs_move = match self.path.elements().last() {
            None => true,
            Some(kurbo::PathEl::ClosePath) => true,
            _ => false,
        };
        if needs_move {
            self.path.move_to(fallback);
        }
    }

    /// True when the current path is a closed outline with a non-zero
    /// bounding box — the precondition for classifying it as a rounded
    /// rect (`path_as_round_rect`) and routing it through the rect
    /// commands. Open polylines (chart hairlines stroked with
    /// `move_to`/`line_to`) and degenerate zero-area paths keep their
    /// generic path raster.
    fn path_is_closed_outline(&self) -> bool {
        use kurbo::Shape as _;
        matches!(self.path.elements().last(), Some(kurbo::PathEl::ClosePath))
            && self.path.bounding_box().area() > 0.0
    }

    /// Reset for a new frame. Discards any buffered draws + state.
    pub fn begin_frame(&mut self, width: u32, height: u32) {
        self.begin_frame_at_dpr(width, height, self.dpr);
    }

    /// Begin a physical frame after a display scale or monitor change.
    pub fn begin_frame_at_dpr(&mut self, width: u32, height: u32, dpr: f64) {
        self.dpr = dpr;
        self.revision = self.revision.saturating_add(1);
        self.scene.reset();
        self.width  = width;
        self.height = height;
        self.transform = KAffine::IDENTITY;
        self.path.truncate(0);
        self.path_hint = PathHint::Empty;
        self.shadow = None;
        self.clip_pushes = 0;
        self.clip_stack.clear();
        let previous = self.revision.saturating_sub(1);
        self.by_hash.retain(|_, entry| {
            if entry.last_used >= previous { return true; }
            self.intern_bytes -= entry.bytes;
            false
        });
        self.state_stack.clear();
    }

    /// Take ownership of the buffered `Scene` and reset the inner one. The
    /// returned scene is what the URX backend rasterises this frame.
    pub fn take_scene(&mut self) -> Scene {
        std::mem::replace(&mut self.scene, Scene::new())
    }

    /// Clear submitted commands while retaining the scene's allocation.
    ///
    /// Submitters that only need to borrow [`Self::scene`] should call this
    /// after rendering instead of taking and dropping the whole scene.
    pub fn recycle_scene(&mut self) {
        self.scene.reset();
    }

    /// Read-only access (for tests / inspection).
    pub fn scene(&self) -> &Scene { &self.scene }

    /// Monotonic revision of the buffered scene.
    pub fn revision(&self) -> u64 { self.revision }

    pub fn size(&self) -> (u32, u32) { (self.width, self.height) }

    fn intern_rgba(&mut self, data: &[u8], w: u32, h: u32) -> Option<ImageId> {
        let bytes = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        if bytes == 0 || bytes != data.len() { return None; }

        // A guest may overwrite a staging buffer between two draws in one frame.
        // Neither the address nor the length proves that its pixels are unchanged.
        let hash = hash_straight(data, w, h);
        if let Some(entry) = self.by_hash.get_mut(&hash) {
            let id = entry.lease.id();
            if let Some(existing) = uzor_urx_image::lookup_image(id) {
                if existing.width == w && existing.height == h
                    && stored_matches_straight(&existing.bytes, data)
                {
                    entry.last_used = self.revision;
                    self.scene.retain_image(&entry.lease);
                    return Some(id);
                }
            }
        }

        let image = uzor_urx_image::ImageData::from_raw_straight(w, h, data.to_vec()).ok()?;
        let id = uzor_urx_image::register_image(image);
        let lease = ImageLease::new(id, uzor_urx_image::unregister_image);
        self.scene.retain_image(&lease);
        if bytes <= IMAGE_INTERN_BYTES {
            if self.by_hash.len() >= IMAGE_INTERN_CAP || self.intern_bytes + bytes > IMAGE_INTERN_BYTES {
                self.by_hash.clear();
                self.intern_bytes = 0;
            }
            let entry = CachedImage { lease, bytes, last_used: self.revision };
            if let Some(old) = self.by_hash.insert(hash, entry) { self.intern_bytes -= old.bytes; }
            self.intern_bytes += bytes;
        }
        Some(id)
    }

    fn emit_rgba_image(&mut self, id: ImageId, x: f64, y: f64, width: f64, height: f64) {
        let alpha = self.global_alpha as f32;
        if let Some(cmd) = self.image_tri_command(id, x, y, width, height, alpha) {
            self.scene.push(cmd);
            return;
        }
        self.scene.push(DrawCommand::Image {
            src: id,
            src_rect: None,
            dest: KRect::new(x, y, x + width, y + height),
            transform: self.transform,
            alpha,
        });
    }

    /// Top clip is a triangle: one `ImageTri` in screen space. `None`
    /// means fall through to the quad (not a triangle, singular
    /// transform, or a zero dest).
    fn image_tri_command(
        &self,
        id: ImageId,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        alpha: f32,
    ) -> Option<DrawCommand> {
        let ClipRec::Triangle { transform, p } = *self.clip_stack.last()? else {
            return None;
        };
        if width.abs() < 1.0e-9 || height.abs() < 1.0e-9 {
            return None;
        }
        let inv = self.transform.inverse();
        if !inv.is_finite() {
            return None;
        }
        let mut screen = [KPoint::ZERO; 3];
        let mut uv = [(0.0_f64, 0.0_f64); 3];
        for i in 0..3 {
            let sp = transform * p[i];
            let local = inv * sp;
            if !sp.x.is_finite() || !sp.y.is_finite() || !local.x.is_finite() || !local.y.is_finite() {
                return None;
            }
            let u = (local.x - x) / width;
            let v = (local.y - y) / height;
            if !u.is_finite() || !v.is_finite() {
                return None;
            }
            screen[i] = sp;
            uv[i] = (u, v);
        }
        Some(DrawCommand::ImageTri { src: id, p: screen, uv, alpha })
    }

    // ── Internal helpers ───────────────────────────────────────────────────

    fn effective_fill_brush(&self) -> PenikoBrush {
        PenikoBrush::Solid(apply_alpha(self.fill_color, self.global_alpha))
    }

    fn effective_stroke_brush(&self) -> PenikoBrush {
        PenikoBrush::Solid(apply_alpha(self.stroke_color, self.global_alpha))
    }

    /// Alpha-scale a freshly-built [`Gradient`] by `global_alpha` (a
    /// gradient's stops carry their own per-stop alpha already;
    /// `global_alpha` composes on top, same as `effective_fill_brush`'s
    /// solid-color path applies it via [`apply_alpha`]). Used ONLY by
    /// `GradientPainter`'s two entry points below — unlike the old
    /// `fill_gradient`-stash design, no state survives past the single
    /// call that builds this brush (see `fill_linear_gradient`'s own doc
    /// comment for why the stash was removed entirely).
    fn gradient_brush(&self, g: Gradient) -> PenikoBrush {
        if self.global_alpha < 1.0 {
            let stops_vec: Vec<ColorStop> = g
                .stops
                .iter()
                .map(|s| ColorStop {
                    offset: s.offset,
                    color:  s.color.multiply_alpha(self.global_alpha as f32),
                })
                .collect();
            let mut g2 = g.clone();
            g2.stops = ColorStops::from(stops_vec.as_slice());
            PenikoBrush::Gradient(g2)
        } else {
            PenikoBrush::Gradient(g)
        }
    }

    /// Shared draw core for `fill()` and the two `GradientPainter` entry
    /// points below — emits the shadow pre-pass (if any) then the main
    /// `FillPath` for the CURRENT path buffer, using `brush`. No-op on
    /// an empty path (Canvas2D semantics: filling nothing draws
    /// nothing). Does NOT clear `self.path` — matches `fill()`'s
    /// pre-existing behaviour (only `begin_path()` clears it, so a
    /// caller CAN fill the same path twice, e.g. once solid then once
    /// with a gradient, same as Canvas2D's own `fill()` contract).
    fn emit_fill_path(&mut self, brush: PenikoBrush) {
        if self.path.elements().is_empty() { return; }
        // A rounded-rect path (the DOM painter's cubic `path_round_rect`
        // fill) — or a plain axis-aligned rect path — fills through the
        // SAME `FillRect`(+radii) command the legacy `fill_rounded_rect` /
        // `fill_rect` emit: one draw path, one AA. Before this, kit rounded
        // fills rasterised as a scanline path fill while legacy used the
        // rounded-clip rect fill, and the two anti-aliased differently on
        // URX (the strip tab-close background and colmenu row deltas).
        // Solid brushes only — a gradient keeps the path (its sampler
        // walks the path geometry). `emit_fill_rect` carries the same
        // shadow pre-pass (soft layers for a rounded rect) this function
        // would have emitted below.
        if matches!(brush, PenikoBrush::Solid(_)) && self.path_is_closed_outline() {
            if let Some((rect, r)) = path_as_round_rect(&self.path) {
                self.emit_fill_rect(rect.x0, rect.y0, rect.width(), rect.height(), Some([r as f32; 4]));
                return;
            }
        }
        let soft = self.shadow.as_ref().filter(|sh| sh.blur >= 1.0).and_then(|_| match self.path_hint {
            PathHint::FullCircle { cx, cy, radius } => Some((KRect::new(cx - radius, cy - radius, cx + radius, cy + radius), radius)),
            _ => path_as_round_rect(&self.path),
        });
        if let (Some(sh), Some((rect, radius))) = (self.shadow.clone(), soft) {
            self.emit_soft_shadow(&sh, rect, radius);
        } else if let Some(sh) = self.shadow.clone() {
            self.scene.push(DrawCommand::FillPath {
                path:      self.path.clone(),
                rule:      FillRule::NonZero,
                brush:     PenikoBrush::Solid(apply_alpha(sh.color, self.global_alpha)),
                transform: self.transform.then_translate(Vec2::new(sh.dx, sh.dy)),
            });
        }
        self.scene.push(DrawCommand::FillPath {
            path: self.path.clone(),
            rule: FillRule::NonZero,
            brush,
            transform: self.transform,
        });
    }

    /// A blurred shadow under `rect` (corner `radius`): the layers of
    /// [`soft_shadow_layers`], offset by the shadow's dx/dy.
    fn emit_soft_shadow(&mut self, sh: &ShadowState, rect: KRect, radius: f64) {
        let base = sh.color.with_alpha(1.0);
        let transform = self.transform.then_translate(Vec2::new(sh.dx, sh.dy));
        for (r, rad, a) in soft_shadow_layers(rect, radius, sh.blur, sh.color.components[3] as f64) {
            let rad = rad.min(r.width() / 2.0).min(r.height() / 2.0) as f32;
            self.scene.push(DrawCommand::FillRect {
                rect: r,
                radii: Some([rad; 4]),
                brush: PenikoBrush::Solid(apply_alpha(base.with_alpha(a as f32), self.global_alpha)),
                transform,
            });
        }
    }

    fn current_stroke(&self) -> UrxStroke {
        UrxStroke {
            width:       self.stroke_width as f32,
            miter_limit: 4.0,
            cap:         to_urx_cap(self.line_cap),
            join:        to_urx_join(self.line_join),
            dash:        self.line_dash.as_ref().map(|pattern| UrxDash {
                pattern: pattern.iter().map(|&v| v as f32).collect(),
                // Canvas2D's `lineDashOffset` has no `Painter`-trait
                // setter (only `set_line_dash(pattern)` exists) — every
                // dash always starts at phase 0 until the trait grows
                // one.
                phase: 0.0,
            }),
        }
    }

    /// Emit a fill rect (with optional rounded radii). Honours the
    /// active shadow + current solid `fill_color` — a gradient fill
    /// goes through `GradientPainter::fill_linear_gradient`/
    /// `fill_radial_gradient` instead, which paint the CURRENT PATH
    /// directly (Canvas2D's `rect()` + `fill_linear_gradient()` idiom,
    /// see that method's own doc comment), not this rect-shorthand path.
    fn emit_fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, radii: Option<[f32; 4]>) {
        // A fillRect that covers a lone ellipse clip is the ellipse.
        // The oasis eye does save / ellipse / clip / fillRect / restore.
        // An AABB clip paints the corners of that slit. A rect that does
        // not cover the ellipse stays a rect under the AABB (a partial
        // intersection is not "the ellipse").
        if radii.is_none() && self.emit_covered_ellipse(x, y, w, h) {
            return;
        }
        let rect = KRect::new(x, y, x + w, y + h);
        if let Some(sh) = self.shadow.clone().filter(|sh| sh.blur >= 1.0) {
            let r = radii.map_or(0.0, |r| r.iter().copied().fold(0.0_f32, f32::max) as f64);
            self.emit_soft_shadow(&sh, rect, r);
        } else if let Some(sh) = self.shadow.clone() {
            self.scene.push(DrawCommand::FillRect {
                rect,
                radii,
                brush: PenikoBrush::Solid(apply_alpha(sh.color, self.global_alpha)),
                transform: self.transform.then_translate(Vec2::new(sh.dx, sh.dy)),
            });
        }
        let brush = self.effective_fill_brush();
        self.scene.push(DrawCommand::FillRect {
            rect,
            radii,
            brush,
            transform: self.transform,
        });
    }

    /// `true` when this rect was drawn as the ellipse it covers.
    fn emit_covered_ellipse(&mut self, x: f64, y: f64, w: f64, h: f64) -> bool {
        let Some(&ClipRec::Ellipse { transform, cx, cy, rx, ry }) = self.clip_stack.last() else {
            return false;
        };
        if transform != self.transform {
            return false;
        }
        const EPS: f64 = 1.0e-4;
        if x > cx - rx + EPS || y > cy - ry + EPS || x + w < cx + rx - EPS || y + h < cy + ry - EPS {
            return false;
        }
        let path = ellipse_path(cx, cy, rx, ry);
        if let Some(sh) = self.shadow.clone() {
            self.scene.push(DrawCommand::FillPath {
                path: path.clone(),
                rule: FillRule::NonZero,
                brush: PenikoBrush::Solid(apply_alpha(sh.color, self.global_alpha)),
                transform: self.transform.then_translate(Vec2::new(sh.dx, sh.dy)),
            });
        }
        self.scene.push(DrawCommand::FillPath {
            path,
            rule: FillRule::NonZero,
            brush: self.effective_fill_brush(),
            transform: self.transform,
        });
        true
    }

    fn emit_stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let rect = KRect::new(x, y, x + w, y + h);
        let stroke = self.current_stroke();
        let brush = self.effective_stroke_brush();
        self.scene.push(DrawCommand::StrokeRect {
            rect,
            radii: None,
            stroke,
            brush,
            transform: self.transform,
        });
    }
}

// ── Cap/Join translation ────────────────────────────────────────────────────

fn to_urx_cap(c: Cap) -> UrxLineCap {
    match c {
        Cap::Butt   => UrxLineCap::Butt,
        Cap::Round  => UrxLineCap::Round,
        Cap::Square => UrxLineCap::Square,
    }
}

fn to_urx_join(j: Join) -> UrxLineJoin {
    match j {
        Join::Miter => UrxLineJoin::Miter,
        Join::Round => UrxLineJoin::Round,
        Join::Bevel => UrxLineJoin::Bevel,
    }
}

// ── Painter ─────────────────────────────────────────────────────────────────

impl Painter for UrxRenderContext {
    fn save(&mut self) {
        self.state_stack.push(SavedState {
            transform:     self.transform,
            fill_color:    self.fill_color,
            stroke_color:  self.stroke_color,
            stroke_width:  self.stroke_width,
            line_cap:      self.line_cap,
            line_join:     self.line_join,
            line_dash:     self.line_dash.clone(),
            global_alpha:  self.global_alpha,
            font_info:     self.font_info.clone(),
            text_align:    self.text_align,
            text_baseline: self.text_baseline,
            blend_mode:    self.blend_mode,
            clip_pushes:   self.clip_pushes,
        });
        // Track new pushes at the new level — popped on restore.
        self.clip_pushes = 0;
    }

    fn restore(&mut self) {
        // Pop any clips pushed since the last save.
        for _ in 0..self.clip_pushes {
            self.scene.push(DrawCommand::PopClip);
            self.clip_stack.pop();
        }
        if let Some(s) = self.state_stack.pop() {
            self.transform     = s.transform;
            self.fill_color    = s.fill_color;
            self.stroke_color  = s.stroke_color;
            self.stroke_width  = s.stroke_width;
            self.line_cap      = s.line_cap;
            self.line_join     = s.line_join;
            self.line_dash     = s.line_dash;
            self.global_alpha  = s.global_alpha;
            self.font_info     = s.font_info;
            self.text_align    = s.text_align;
            self.text_baseline = s.text_baseline;
            self.blend_mode    = s.blend_mode;
            self.clip_pushes   = s.clip_pushes;
        }
    }

    // Canvas-style incremental CTM: a later `translate`/`rotate`/`scale`
    // call is expressed in the LOCAL frame the earlier calls already
    // established (`self * Op`, kurbo's `pre_*` family), NOT the outer/
    // world frame (`Op * self`, `then_*`) — see `uzor-render-tiny-skia`'s
    // identically-shaped `Painter::translate`/`rotate`/`scale` (the
    // reference-correct backend) and this crate's own new
    // `translate_then_rotate_matches_local_frame_composition` test below.
    fn translate(&mut self, x: f64, y: f64) {
        self.transform = self.transform.pre_translate(Vec2::new(x, y));
    }
    fn rotate(&mut self, angle: f64) {
        self.transform = self.transform.pre_rotate(angle);
    }
    fn scale(&mut self, x: f64, y: f64) {
        self.transform = self.transform.pre_scale_non_uniform(x, y);
    }
    fn transform(&mut self, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) {
        // Local frame, same order as translate/rotate/scale (`self * op`).
        // The default Painter::transform drops shear; a camel shadow is
        // `transform(1, 0, skew, -down, 0, 0)` and must survive intact.
        self.transform = self.transform * KAffine::new([a, b, c, d, e, f]);
    }

    fn set_fill_color(&mut self, color: &str) { self.fill_color = parse_color(color); }
    fn set_stroke_color(&mut self, color: &str) { self.stroke_color = parse_color(color); }
    fn set_stroke_width(&mut self, width: f64) { self.stroke_width = width; }
    fn set_global_alpha(&mut self, alpha: f64) { self.global_alpha = alpha.clamp(0.0, 1.0); }
    fn set_line_dash(&mut self, pattern: &[f64]) {
        // Canvas2D semantics: an empty pattern clears dashing back to a
        // solid stroke (mirrors `uzor-render-tiny-skia::set_line_dash`'s
        // identical `is_empty()` check — the reference-correct backend
        // this crate's own `current_stroke` doc comments already point
        // to elsewhere in this file).
        self.line_dash = if pattern.is_empty() { None } else { Some(pattern.to_vec()) };
    }
    fn set_line_cap(&mut self, cap: &str) {
        self.line_cap = match cap {
            "round"  => Cap::Round,
            "square" => Cap::Square,
            _        => Cap::Butt,
        };
    }
    fn set_line_join(&mut self, join: &str) {
        self.line_join = match join {
            "round" => Join::Round,
            "bevel" => Join::Bevel,
            _       => Join::Miter,
        };
    }

    fn begin_path(&mut self) {
        self.path.truncate(0);
        self.path_hint = PathHint::Empty;
    }
    fn move_to(&mut self, x: f64, y: f64) {
        self.path_hint = PathHint::Generic;
        self.path.move_to(KPoint::new(x, y));
    }
    fn line_to(&mut self, x: f64, y: f64) {
        // Canvas2D tolerates `lineTo` on an empty path (starts a
        // subpath at that point). kurbo panics — open the subpath.
        self.ensure_subpath_open(KPoint::new(x, y));
        self.path.line_to(KPoint::new(x, y));
        self.path_hint = PathHint::Generic;
    }
    fn close_path(&mut self) {
        // No-op if no subpath is open — Canvas2D semantics.
        if !self.path.elements().is_empty()
            && !matches!(self.path.elements().last(), Some(kurbo::PathEl::ClosePath))
        {
            self.path.close_path();
            self.path_hint = PathHint::Generic;
        }
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.path_hint = PathHint::Generic;
        self.path.move_to(KPoint::new(x, y));
        self.path.line_to(KPoint::new(x + w, y));
        self.path.line_to(KPoint::new(x + w, y + h));
        self.path.line_to(KPoint::new(x, y + h));
        self.path.close_path();
    }
    fn arc(&mut self, cx: f64, cy: f64, radius: f64, start: f64, end: f64) {
        // kurbo::Arc → BezPath path-elements appended to the current path.
        // `append_iter` yields LineTo/CurveTo without a leading MoveTo —
        // valid for "continue current subpath", panics on an empty/just-
        // closed path. Emit MoveTo to the arc's starting point when
        // needed (Canvas2D semantics: arc on a fresh path starts a new
        // subpath at the first arc point).
        let path_was_empty = self.path.elements().is_empty();
        let sweep = end - start;
        let arc = kurbo::Arc::new(
            KPoint::new(cx, cy),
            Vec2::new(radius, radius),
            start,
            sweep,
            0.0,
        );
        self.ensure_subpath_open(KPoint::new(
            cx + radius * start.cos(),
            cy + radius * start.sin(),
        ));
        for el in arc.append_iter(0.1) {
            self.path.push(el);
        }
        self.path_hint = if path_was_empty
            && cx.is_finite()
            && cy.is_finite()
            && radius.is_finite()
            && radius >= 0.0
            && (sweep.abs() - std::f64::consts::TAU).abs() <= 1e-9
        {
            PathHint::FullCircle { cx, cy, radius }
        } else {
            PathHint::Generic
        };
    }
    fn ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, rot: f64, start: f64, end: f64) {
        let path_was_empty = self.path.elements().is_empty();
        let sweep = end - start;
        let arc = kurbo::Arc::new(
            KPoint::new(cx, cy),
            Vec2::new(rx, ry),
            start,
            sweep,
            rot,
        );
        let (sx, sy) = ellipse_point(cx, cy, rx, ry, rot, start);
        self.ensure_subpath_open(KPoint::new(sx, sy));
        for el in arc.append_iter(0.1) {
            self.path.push(el);
        }
        self.path_hint = if path_was_empty
            && cx.is_finite()
            && cy.is_finite()
            && rx.is_finite()
            && ry.is_finite()
            && rx > 0.0
            && ry > 0.0
            && rot.abs() <= 1.0e-6
            && (sweep.abs() - std::f64::consts::TAU).abs() <= 1.0e-6
        {
            PathHint::FullEllipse { cx, cy, rx, ry }
        } else {
            PathHint::Generic
        };
    }
    fn quadratic_curve_to(&mut self, cpx: f64, cpy: f64, x: f64, y: f64) {
        self.path_hint = PathHint::Generic;
        // kurbo `quad_to` requires an open subpath. Canvas2D starts
        // one implicitly at the control point's previous position;
        // we fall back to the curve start (close enough — only fires
        // when the consumer skipped `move_to`).
        self.ensure_subpath_open(KPoint::new(cpx, cpy));
        self.path.quad_to(KPoint::new(cpx, cpy), KPoint::new(x, y));
    }
    fn bezier_curve_to(&mut self, cp1x: f64, cp1y: f64, cp2x: f64, cp2y: f64, x: f64, y: f64) {
        self.path_hint = PathHint::Generic;
        self.ensure_subpath_open(KPoint::new(cp1x, cp1y));
        self.path.curve_to(
            KPoint::new(cp1x, cp1y),
            KPoint::new(cp2x, cp2y),
            KPoint::new(x, y),
        );
    }

    fn stroke(&mut self) {
        if self.path.elements().is_empty() { return; }
        let stroke = self.current_stroke();
        let brush = self.effective_stroke_brush();
        if stroke.dash.is_none() {
            if let PathHint::FullCircle { cx, cy, radius } = self.path_hint {
                self.scene.push(DrawCommand::StrokeRect {
                    rect: KRect::new(cx - radius, cy - radius, cx + radius, cy + radius),
                    radii: Some([radius as f32; 4]),
                    stroke,
                    brush,
                    transform: self.transform,
                });
                return;
            }
            // A rounded-rect path (the DOM painter's cubic `path_round_rect`
            // border box) strokes through the SAME `StrokeRect`+radii command
            // the legacy `stroke_rounded_rect` emits — one draw path, one AA.
            // Before this, kit borders rasterised as a generic path stroke
            // while legacy borders used the rounded-rect stroke, and the two
            // anti-aliased differently on URX (the us/strip ring delta).
            // Closed non-degenerate outlines only — an open polyline (a chart
            // hairline) must keep its generic line-stroke raster.
            if self.path_is_closed_outline() {
                if let Some((rect, r)) = path_as_round_rect(&self.path) {
                    self.scene.push(DrawCommand::StrokeRect {
                        rect,
                        radii: Some([r as f32; 4]),
                        stroke,
                        brush,
                        transform: self.transform,
                    });
                    return;
                }
            }
        }
        self.scene.push(DrawCommand::StrokePath {
            path:      self.path.clone(),
            stroke,
            brush,
            transform: self.transform,
        });
    }

    fn fill(&mut self) {
        let brush = self.effective_fill_brush();
        self.emit_fill_path(brush);
    }
}

// ── ShapeHelpers (only fill_rect + stroke_rect overridden) ─────────────────

impl ShapeHelpers for UrxRenderContext {
    fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.emit_fill_rect(x, y, w, h, None);
    }
    fn stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.emit_stroke_rect(x, y, w, h);
    }
    // fill_rounded_rect / stroke_rounded_rect override — use FillRect/StrokeRect
    // with radii so the backend can do rounded-rect-AA directly instead of
    // tessellating to a generic path.
    fn fill_rounded_rect(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64) {
        let r = radius.clamp(0.0, (w / 2.0).min(h / 2.0)) as f32;
        self.emit_fill_rect(x, y, w, h, Some([r, r, r, r]));
    }
    fn stroke_rounded_rect(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64) {
        let r = radius.clamp(0.0, (w / 2.0).min(h / 2.0)) as f32;
        let rect = KRect::new(x, y, x + w, y + h);
        let stroke = self.current_stroke();
        let brush = self.effective_stroke_brush();
        self.scene.push(DrawCommand::StrokeRect {
            rect,
            radii: Some([r, r, r, r]),
            stroke,
            brush,
            transform: self.transform,
        });
    }
}

// ── Masking ────────────────────────────────────────────────────────────────

impl Masking for UrxRenderContext {
    fn clip(&mut self) {
        // A lone full circle (`begin_path` + `arc` of a whole turn) is
        // clipped as the circle it is: the scene's rounded-rect clip with
        // the circle's radius. What is drawn under it — a round plate, an
        // avatar, a coin — is round on every pixel, not the square around
        // the circle, which is all the AABB clip below could make of it.
        if let PathHint::FullCircle { cx, cy, radius } = self.path_hint {
            if radius > 0.0 && cx.is_finite() && cy.is_finite() {
                let rect = kurbo::RoundedRect::new(cx - radius, cy - radius, cx + radius, cy + radius, radius);
                self.scene.push(DrawCommand::PushClipRoundedRect { rect, transform: self.transform });
                self.clip_stack.push(ClipRec::Other);
                self.clip_pushes = self.clip_pushes.saturating_add(1);
                return;
            }
        }
        // Everything else is clipped to the current path's AABB: urx_core's
        // clip vocabulary is a rect, a rounded rect and a triangle.
        if self.path.elements().is_empty() { return; }
        use kurbo::Shape;
        let bbox = self.path.bounding_box();
        self.scene.push(DrawCommand::PushClipRect {
            rect:      bbox,
            transform: self.transform,
        });
        let rec = if let Some(p) = path_triangle(&self.path) {
            ClipRec::Triangle { transform: self.transform, p }
        } else if let PathHint::FullEllipse { cx, cy, rx, ry } = self.path_hint {
            ClipRec::Ellipse { transform: self.transform, cx, cy, rx, ry }
        } else {
            ClipRec::Other
        };
        self.clip_stack.push(rec);
        self.clip_pushes = self.clip_pushes.saturating_add(1);
    }

    fn clip_rect(&mut self, x: f64, y: f64, width: f64, height: f64) {
        self.scene.push(DrawCommand::PushClipRect {
            rect:      KRect::new(x, y, x + width, y + height),
            transform: self.transform,
        });
        self.clip_stack.push(ClipRec::Other);
        self.clip_pushes = self.clip_pushes.saturating_add(1);
    }
}

// ── Effects ────────────────────────────────────────────────────────────────

impl Effects for UrxRenderContext {
    fn set_shadow(&mut self, dx: f64, dy: f64, blur: f64, color: &str) {
        // A blurred shadow of a rect or rounded rect is soft (layered, see
        // `soft_shadow_layers`); any other shape keeps a translated copy
        // until urx_core gains a blur op.
        self.shadow = Some(ShadowState { dx, dy, blur: blur.max(0.0), color: parse_color(color) });
    }
    fn clear_shadow(&mut self) { self.shadow = None; }
    fn set_blend_mode(&mut self, mode: UzorBlendMode) { self.blend_mode = mode; }
}

// ── Gradient ───────────────────────────────────────────────────────────────

fn build_gradient_stops(stops: &[(f32, &str)]) -> ColorStops {
    let v: Vec<ColorStop> = stops
        .iter()
        .map(|(o, hex)| ColorStop { offset: *o, color: parse_color(hex).into() })
        .collect();
    ColorStops::from(v.as_slice())
}

impl GradientPainter for UrxRenderContext {
    /// Paints the CURRENT path (built via `begin_path()`/`rect()`/etc.,
    /// same as `fill()`) with a linear gradient — immediately, not
    /// stashed for a later `fill()` call. This matches EVERY other uzor
    /// backend's own `GradientPainter` impl (`uzor-render-tiny-skia`,
    /// `uzor-render-vello-{cpu,gpu,hybrid}` all take the path, tessellate/
    /// rasterise it, and consume it right here — see their own
    /// `fill_linear_gradient` bodies) and the documented contract
    /// `uzor::core::render::svg::draw_svg_multicolor` relies on ("vello's
    /// fill()/stroke()/fill_linear_gradient() consume the path").
    ///
    /// A prior version of this method stashed the gradient into a
    /// `self.fill_gradient: Option<Gradient>` field for the NEXT `fill()`
    /// call to consume — which meant a caller that (correctly, per every
    /// other backend's contract) never called a separate `fill()`
    /// afterward painted NOTHING here, and the stashed gradient then
    /// leaked into whatever fill-brush-consuming call came next (a
    /// `fill_rect`/`fill()`/glyph draw with its own, unrelated solid
    /// color got silently painted with this gradient instead). That
    /// field is gone entirely now — there is no pending state left to
    /// leak, structurally, not just by convention.
    fn fill_linear_gradient(
        &mut self,
        stops: &[(f32, &str)],
        x1: f64, y1: f64, x2: f64, y2: f64,
    ) {
        if stops.is_empty() { return; }
        let kind = LinearGradientPosition {
            start: KPoint::new(x1, y1),
            end:   KPoint::new(x2, y2),
        };
        let g = Gradient {
            kind:   kind.into(),
            stops:  build_gradient_stops(stops),
            extend: Extend::Pad,
            ..Gradient::default()
        };
        let brush = self.gradient_brush(g);
        self.emit_fill_path(brush);
    }

    /// Same immediate-consume contract as `fill_linear_gradient` above —
    /// see that method's own doc comment for the full reasoning.
    fn fill_radial_gradient(
        &mut self,
        cx: f64, cy: f64, r: f64,
        stops: &[(f32, &str)],
        _x: f64, _y: f64, _w: f64, _h: f64,
    ) {
        if stops.is_empty() { return; }
        let kind = RadialGradientPosition {
            start_center: KPoint::new(cx, cy),
            start_radius: 0.0,
            end_center:   KPoint::new(cx, cy),
            end_radius:   r as f32,
        };
        let g = Gradient {
            kind:   kind.into(),
            stops:  build_gradient_stops(stops),
            extend: Extend::Pad,
            ..Gradient::default()
        };
        let brush = self.gradient_brush(g);
        self.emit_fill_path(brush);
    }
}

// ── BatchPainter ────────────────────────────────────────────────────────────

impl BatchPainter for UrxRenderContext {
    fn draw_line_batch(&mut self, lines: &[LineSegment], color: &str, width: f64) {
        if lines.is_empty() { return; }
        self.set_stroke_color(color);
        self.set_stroke_width(width);
        let stroke = self.current_stroke();
        let brush = self.effective_stroke_brush();
        let segments = lines.iter().map(|line| LineBatchSegment {
            from: Vec2::new(line.x1, line.y1),
            to:   Vec2::new(line.x2, line.y2),
        }).collect();
        self.scene.push(DrawCommand::LineBatch {
            segments,
            stroke,
            brush,
            transform: self.transform,
        });
    }
    fn draw_circle_batch(&mut self, circles: &[CircleBatch], color: &str) {
        if circles.is_empty() { return; }
        self.set_fill_color(color);
        let brush = self.effective_fill_brush();
        for c in circles {
            self.scene.push(DrawCommand::FillRect {
                rect: KRect::new(c.cx - c.r, c.cy - c.r, c.cx + c.r, c.cy + c.r),
                radii: Some([c.r as f32; 4]),
                brush: brush.clone(),
                transform: self.transform,
            });
        }
    }
}

// ── GlyphRun bridging (URX text-gamma follow-up, 2026-07-24) ───────────────
//
// `fill_text` used to ALWAYS render text as a vector-outline path
// (`DrawCommand::FillPath`) — see the historical note kept on
// `fill_path_segment`'s own doc comment for why that was the original
// choice and why it's no longer a structural blocker. It now emits
// `DrawCommand::GlyphRun` (the SAME hinted-swash atlas path the crate-
// level parity suite already proves byte-tight CPU-vs-native, glyph
// fixture 0.000%) whenever it safely can, falling back to the outline
// path only for the two cases that genuinely cannot map onto a
// glyph-id run — both counted, never silent (see `emit_text_segments`
// and `fill_text`'s own transform check).

/// Process-wide cache: `uzor::shaper::ShaperFontId` (cosmic-text's own
/// per-face identity) -> `uzor_urx_glyph::FontId` (URX's own glyph-atlas
/// registry identity). `uzor_urx_glyph::register_font` mints a NEW,
/// distinct `FontId` on every call (not idempotent by content — see its
/// own doc comment) — without this cache, drawing the same font twice
/// would register it twice, breaking `GlyphKey`-based atlas/LRU cache
/// reuse across draws (every `GlyphKey` embeds the `FontId`, so two
/// registrations of the byte-identical font would never hit each
/// other's cached rasterisations).
fn font_id_cache() -> &'static Mutex<HashMap<uzor::shaper::ShaperFontId, FontId>> {
    static CACHE: OnceLock<Mutex<HashMap<uzor::shaper::ShaperFontId, FontId>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Resolve (registering into `uzor_urx_glyph`'s registry on first use)
/// the `FontId` for a shaped segment's font. `None` only if the
/// process-wide font database somehow no longer has the face, or
/// `register_font` rejects bytes that JUST successfully shaped text via
/// cosmic-text moments earlier (should not happen either way — a
/// defensive `None`, not an expected outcome).
///
/// Holds the cache's lock across the ENTIRE check-then-register-then-
/// insert sequence (never releases it between the miss check and the
/// insert) — a `check, unlock, register, re-lock, insert` version of
/// this function would race two concurrent callers seeing the SAME
/// miss and each registering (and caching) their OWN distinct `FontId`
/// for the byte-identical font, silently defeating the whole point of
/// this cache (confirmed empirically: an earlier check-then-insert
/// version of this function passed in isolation but flaked under
/// `cargo test`'s default parallel-thread execution).
fn resolve_font_id(shaper_font: uzor::shaper::ShaperFontId) -> Option<FontId> {
    let mut cache = font_id_cache().lock().ok()?;
    if let Some(&id) = cache.get(&shaper_font) {
        return Some(id);
    }
    let bytes = uzor::shaper::font_bytes_for(shaper_font)?;
    let id = uzor_urx_glyph::register_font(bytes).ok()?;
    cache.insert(shaper_font, id);
    Some(id)
}

/// Family names in this workspace's EMBEDDED font set whose glyphs a
/// monochrome-coverage rasteriser (`uzor_urx_glyph::draw_glyph_run`,
/// `swash::zeno::Format::Alpha`-only — see its own module doc: "COLR/
/// CBDT/CBLC colour glyphs — deferred") cannot represent. Only
/// `uzor_fonts::NOTO_COLOR_EMOJI` qualifies (the embedded `NOTO_EMOJI`
/// — no "Color" — is a plain monochrome outline font and renders
/// through `GlyphRun` exactly like any other face).
const COLOR_GLYPH_FAMILIES: &[&str] = &["Noto Color Emoji"];

fn is_color_glyph_font(shaper_font: uzor::shaper::ShaperFontId) -> bool {
    uzor::shaper::font_family_for(shaper_font)
        .is_some_and(|family| COLOR_GLYPH_FAMILIES.contains(&family.as_str()))
}

/// `DrawCommand::GlyphRun`'s `transform` is translate-ONLY downstream —
/// both `uzor-urx-cpu::draw_glyph_run` and `uzor-urx-wgpu::encode_glyph_run`
/// extract ONLY the translation component (design's own deliberate
/// CPU/GPU parity choice, Wave 2). A non-identity LINEAR part (scale /
/// rotate / shear) on the CURRENT canvas transform can't be represented
/// that way — `fill_text` checks this before choosing the `GlyphRun`
/// path (falls back to the vector-outline path, counted, when false).
fn is_translation_only(t: KAffine) -> bool {
    let c = t.as_coeffs();
    const EPS: f64 = 1e-6;
    (c[0] - 1.0).abs() < EPS && c[1].abs() < EPS && c[2].abs() < EPS && (c[3] - 1.0).abs() < EPS
}

// ── TextRenderer ───────────────────────────────────────────────────────────

impl TextRenderer for UrxRenderContext {
    fn set_font(&mut self, font: &str) { self.font_info = parse_css_font(font); }
    fn set_text_align(&mut self, align: TextAlign) { self.text_align = align; }
    fn set_text_baseline(&mut self, baseline: TextBaseline) { self.text_baseline = baseline; }

    fn fill_text(&mut self, text: &str, x: f64, y: f64) {
        if text.is_empty() { return; }

        let font_str = font_string(&self.font_info);
        let total_w  = self.measure_text(text);
        let x_off = match self.text_align {
            TextAlign::Center => -total_w / 2.0,
            TextAlign::Right  => -total_w,
            _ => 0.0,
        };
        // Exhaustive match (no `_` wildcard) — `TextBaseline::Alphabetic`
        // used to silently fall into a wildcard arm that applied
        // `Middle`'s offset (an extra `size * 0.35` shift downward).
        // "Alphabetic" means the caller's own `y` IS ALREADY the
        // baseline (standard Canvas2D/CSS definition) — correct offset
        // is `0.0`, same as `Bottom`. `uzor-render-vello-cpu` had the
        // IDENTICAL bug (fixed the same pass, 2026-07-24, while
        // calibrating the typography fixture's line positions against
        // it) — fixing only one side would have introduced a NEW
        // baseline disagreement between the two legs instead of
        // removing one.
        //
        // `Top`/`Middle` use the face's REAL hhea ascent (the same
        // `fontdue::horizontal_line_metrics(px).ascent` the tiny-skia
        // adapter uses), not the old `0.8·size` / `0.35·size`
        // heuristics: at 13 px Roboto the heuristic Middle sat ~1.5 px
        // above tiny-skia's, shifting every legacy-convention text row
        // against the DOM `Alphabetic` pass and breaking the mlc
        // legacy-vs-DOM pixel compares on URX (strip / toolbars /
        // watchlist / bottom bar). `Alphabetic`/`Bottom` stay 0 — the
        // DOM path is untouched, so this is parity-neutral for it.
        let ascent = uzor::shaper::line_ascent(&font_str) as f64;
        let y_off = match self.text_baseline {
            TextBaseline::Top        => ascent,
            TextBaseline::Middle     => ascent / 2.0,
            TextBaseline::Bottom     => 0.0,
            TextBaseline::Alphabetic => 0.0,
        };
        let text_xform = KAffine::translate((x + x_off, y + y_off));
        let combined   = self.transform * text_xform;

        if !is_translation_only(self.transform) {
            metrics::counter!(
                uzor_urx_core::metrics_keys::KEY_RENDER_PRIMITIVES,
                "kind" => "urx_filltext_glyphrun_transform_fallback",
            ).increment(1);
            self.fill_text_as_path(text, &font_str, combined);
            return;
        }

        let segments = uzor::shaper::shape_glyph_runs(text, &font_str);
        if segments.is_empty() {
            // Nothing shaped (e.g. whitespace-only text) — nothing to
            // fall back to either; same silent no-op Canvas2D itself
            // has for invisible content.
            return;
        }

        if let Some(sh) = self.shadow.clone() {
            let shadow_xform = combined.then_translate(Vec2::new(sh.dx, sh.dy));
            let shadow_brush = PenikoBrush::Solid(apply_alpha(sh.color, self.global_alpha));
            self.emit_text_segments(&segments, &font_str, shadow_brush, shadow_xform);
        }
        let brush = self.effective_fill_brush();
        self.emit_text_segments(&segments, &font_str, brush, combined);
    }
}

impl UrxRenderContext {
    /// Emit one `DrawCommand::GlyphRun` per segment (registering/caching
    /// a `FontId` for each distinct font on first use). Color-glyph
    /// segments (`is_color_glyph_font`) and segments whose font bytes
    /// are unexpectedly unavailable both fall back to the vector-outline
    /// path for JUST that segment — shifted to the segment's own
    /// starting pen position — never silently dropped (both counted).
    fn emit_text_segments(
        &mut self,
        segments: &[uzor::shaper::GlyphSegment],
        font_str: &str,
        brush: PenikoBrush,
        transform: KAffine,
    ) {
        for seg in segments {
            let seg_origin_x = seg.glyphs.first().map(|g| g.x as f64).unwrap_or(0.0);

            if is_color_glyph_font(seg.font) {
                metrics::counter!(
                    uzor_urx_core::metrics_keys::KEY_RENDER_PRIMITIVES,
                    "kind" => "urx_filltext_glyphrun_color_font_fallback",
                ).increment(1);
                self.fill_path_segment(&seg.text, font_str, brush.clone(), transform.then_translate(Vec2::new(seg_origin_x, 0.0)));
                continue;
            }

            let Some(font_id) = resolve_font_id(seg.font) else {
                metrics::counter!(
                    uzor_urx_core::metrics_keys::KEY_RENDER_PRIMITIVES,
                    "kind" => "urx_filltext_glyphrun_font_bytes_unavailable",
                ).increment(1);
                self.fill_path_segment(&seg.text, font_str, brush.clone(), transform.then_translate(Vec2::new(seg_origin_x, 0.0)));
                continue;
            };

            let glyphs: Vec<Glyph> =
                seg.glyphs.iter().map(|g| Glyph { glyph_id: g.glyph_id, x: g.x, y: g.y }).collect();
            self.scene.push(DrawCommand::GlyphRun {
                glyphs,
                font: font_id,
                font_size: seg.font_size,
                brush: brush.clone(),
                transform,
                text: Some(seg.text.clone()),
            });
        }
    }

    /// Whole-call vector-outline fallback (non-translation transform
    /// case) — same shadow-then-main sequencing `fill_text` always used
    /// before this change.
    fn fill_text_as_path(&mut self, text: &str, font_str: &str, transform: KAffine) {
        if let Some(sh) = self.shadow.clone() {
            let shadow_xform = transform.then_translate(Vec2::new(sh.dx, sh.dy));
            self.fill_path_segment(text, font_str, PenikoBrush::Solid(apply_alpha(sh.color, self.global_alpha)), shadow_xform);
        }
        let brush = self.effective_fill_brush();
        self.fill_path_segment(text, font_str, brush, transform);
    }

    /// Render `text` as a vector-outline path via `shaper::text_to_path`
    /// (SVG path string) → `kurbo::BezPath` → `DrawCommand::FillPath`.
    /// This was `fill_text`'s ONLY path before this change — `uzor::shaper`
    /// exposed cluster-level metrics only (`GlyphMetric` has
    /// `x_offset/advance`, not a raw `glyph_id`), so there was no glyph
    /// identity to build a `DrawCommand::GlyphRun` from. That gap closed
    /// when `uzor::shaper::shape_glyph_runs` was added (cosmic-text's own
    /// `LayoutGlyph.glyph_id`/`.font_id` were ALWAYS available internally
    /// — `text_to_path_uncached` already threads the same `glyph_id`
    /// into `SwashCache::get_outline_commands` to build ITS OWN outlines
    /// — just never surfaced to a caller before). This function now
    /// serves only the two genuinely-can't-map cases above.
    fn fill_path_segment(&mut self, text: &str, font_str: &str, brush: PenikoBrush, transform: KAffine) {
        let svg = uzor::shaper::text_to_path(text, font_str);
        if svg.is_empty() { return; }
        let Ok(path) = BezPath::from_svg(&svg) else { return; };
        // The outline is relative to the shaper's line box. The caller
        // already positioned the baseline, just like the GlyphRun path.
        // Remove the first line offset in local units before the CTM scales it.
        let lines = uzor::shaper::measure_glyphs_wrapped(text, font_str, f32::MAX as f64);
        let baseline = lines.first().map_or(0.0, |line| line.baseline_y);
        let transform = transform.pre_translate(Vec2::new(0.0, -baseline));
        self.scene.push(DrawCommand::FillPath { path, rule: FillRule::NonZero, brush, transform });
    }
}

fn font_string(info: &FontInfo) -> String {
    let family = match info.family {
        FontFamily::Roboto        => "Roboto",
        FontFamily::PtRootUi      => "PT Root UI",
        FontFamily::JetBrainsMono => "JetBrains Mono",
        FontFamily::Inter => "Roboto",
        FontFamily::SourceSerif4 => "Source Serif 4",
    };
    let mut parts: Vec<String> = Vec::with_capacity(4);
    if info.italic { parts.push("italic".into()); }
    if info.bold   { parts.push("bold".into()); }
    parts.push(format!("{}px", info.size));
    parts.push(family.into());
    parts.join(" ")
}

// ── TextMetrics ────────────────────────────────────────────────────────────

impl TextMetrics for UrxRenderContext {
    fn measure_text(&self, text: &str) -> f64 {
        let m = uzor::shaper::measure_glyphs(text, &font_string(&self.font_info));
        m.last().map(|g| g.x_offset + g.advance).unwrap_or(0.0)
    }

    fn text_bounds(&self, text: &str, font: &str) -> TextBounds {
        let info = parse_css_font(font);
        let m = uzor::shaper::measure_glyphs(text, &font_string(&info));
        let w = m.last().map(|g| g.x_offset + g.advance).unwrap_or(0.0);
        let ascent  = info.size as f64 * 0.9;
        let descent = info.size as f64 * 0.3;
        TextBounds {
            x: 0.0, y: -ascent, w, h: ascent + descent, ascent, descent,
        }
    }

    fn measure_text_glyphs(&self, text: &str, font: &str) -> Vec<GlyphMetric> {
        uzor::shaper::measure_glyphs(text, font)
    }

    /// Real word-wrap via cosmic-text `Wrap::Word` (same delegation as the
    /// other shaper-backed backends; the trait default is a greedy
    /// heuristic).
    fn measure_text_wrapped(&self, text: &str, font: &str, max_width: f64) -> Vec<uzor::render::WrappedLine> {
        uzor::shaper::measure_glyphs_wrapped(text, font, max_width)
    }

    fn text_to_path(&self, text: &str, font: &str) -> String {
        uzor::shaper::text_to_path(text, font)
    }
}

// ── UiEffectHelpers (all methods have default impls — empty block) ─────────

impl UiEffectHelpers for UrxRenderContext {}

// ── RenderContext supertrait ───────────────────────────────────────────────

impl ImagePainter for UrxRenderContext {
    fn draw_image(
        &mut self,
        _image_id: &str,
        _x: f64,
        _y: f64,
        _width: f64,
        _height: f64,
    ) -> bool {
        false
    }

    fn draw_image_rgba(
        &mut self,
        data: &[u8],
        img_width: u32,
        img_height: u32,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    ) {
        let Some(id) = self.intern_rgba(data, img_width, img_height) else {
            return;
        };
        self.emit_rgba_image(id, x, y, width, height);
    }

    fn draw_image_rgba_src(
        &mut self,
        data: &[u8],
        img_width: u32,
        img_height: u32,
        sx: f64,
        sy: f64,
        sw: f64,
        sh: f64,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    ) -> bool {
        // Skin triangles are a full-image draw under a 3-point clip.
        // A crop that does land inside one stays on extract + ImageTri.
        if matches!(self.clip_stack.last(), Some(ClipRec::Triangle { .. })) {
            return false;
        }
        if !(sx.is_finite() && sy.is_finite() && sw.is_finite() && sh.is_finite()
            && x.is_finite() && y.is_finite() && width.is_finite() && height.is_finite())
        {
            return false;
        }
        if sw <= 0.0 || sh <= 0.0 || width <= 0.0 || height <= 0.0 {
            return false;
        }
        let Some(id) = self.intern_rgba(data, img_width, img_height) else {
            return false;
        };
        self.scene.push(DrawCommand::Image {
            src: id,
            src_rect: Some(KRect::new(sx, sy, sx + sw, sy + sh)),
            dest: KRect::new(x, y, x + width, y + height),
            transform: self.transform,
            alpha: self.global_alpha as f32,
        });
        true
    }
}

struct RecordedCommands {
    stream: u64,
    size: (u32, u32),
    dpr: f64,
    transform: KAffine,
    alpha: f64,
    commands: Vec<DrawCommand>,
}

impl uzor::render::CommandStream for UrxRenderContext {
    fn offset(&self) -> usize { self.scene.commands.len() }

    fn capture(&self, start: usize) -> Option<Box<dyn std::any::Any + Send + Sync>> {
        let commands = self.scene.commands.get(start..)?;
        // Image ids may be recycled between frames. Never retain their references.
        if commands.iter().any(|c| matches!(c, DrawCommand::Image { .. } | DrawCommand::ImageTri { .. })) {
            return None;
        }
        Some(Box::new(RecordedCommands {
            stream: self.stream_id, size: self.size(), dpr: self.dpr,
            transform: self.transform, alpha: self.global_alpha,
            commands: commands.to_vec(),
        }))
    }

    fn replay(&mut self, data: &(dyn std::any::Any + Send + Sync)) -> bool {
        let Some(c) = data.downcast_ref::<RecordedCommands>() else { return false };
        if c.stream != self.stream_id || c.size != self.size() || c.dpr != self.dpr
            || c.transform != self.transform || c.alpha != self.global_alpha {
            return false;
        }
        self.scene.commands.extend_from_slice(&c.commands);
        true
    }
}

impl UzorRenderContext for UrxRenderContext {
    fn command_stream(&mut self) -> Option<&mut dyn uzor::render::CommandStream> {
        Some(self)
    }

    fn dpr(&self) -> f64 { self.dpr }

    fn image_painter(&mut self) -> Option<&mut dyn ImagePainter> {
        Some(self)
    }
}

impl RenderContextExt for UrxRenderContext {
    type BlurImage = ();
}

// ── Tests ──────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_line_batch_emits_one_line_batch() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        BatchPainter::draw_line_batch(
            &mut ctx,
            &[
                LineSegment { x1: 1.0, y1: 2.0, x2: 3.0, y2: 4.0 },
                LineSegment { x1: 5.0, y1: 6.0, x2: 7.0, y2: 8.0 },
            ],
            "#ffffff",
            1.5,
        );

        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 1);
        assert!(matches!(
            &scene.commands[0],
            DrawCommand::LineBatch { segments, stroke, .. }
                if segments.len() == 2
                    && segments[0].from == Vec2::new(1.0, 2.0)
                    && segments[0].to == Vec2::new(3.0, 4.0)
                    && segments[1].from == Vec2::new(5.0, 6.0)
                    && segments[1].to == Vec2::new(7.0, 8.0)
                    && stroke.dash.is_none()
        ));
    }

    #[test]
    fn dashed_line_batch_retains_batch_stroke_semantics() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        Painter::set_line_dash(&mut ctx, &[8.0, 5.0]);
        BatchPainter::draw_line_batch(
            &mut ctx,
            &[
                LineSegment { x1: 1.0, y1: 2.0, x2: 3.0, y2: 4.0 },
                LineSegment { x1: 5.0, y1: 6.0, x2: 7.0, y2: 8.0 },
            ],
            "#ffffff",
            1.5,
        );

        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 1);
        assert!(matches!(
            &scene.commands[0],
            DrawCommand::LineBatch { segments, stroke, .. }
                if segments.len() == 2 && stroke.dash.is_some()
        ));
    }

    #[test]
    fn circle_batch_emits_sdf_round_rects_with_original_geometry() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        BatchPainter::draw_circle_batch(
            &mut ctx,
            &[
                CircleBatch { cx: 10.0, cy: 20.0, r: 3.0 },
                CircleBatch { cx: 40.0, cy: 50.0, r: 7.5 },
            ],
            "#ffffff",
        );

        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 2);
        let expected = [
            (KRect::new(7.0, 17.0, 13.0, 23.0), [3.0; 4]),
            (KRect::new(32.5, 42.5, 47.5, 57.5), [7.5; 4]),
        ];
        for (command, (expected_rect, expected_radii)) in scene.commands.iter().zip(expected) {
            match command {
                DrawCommand::FillRect { rect, radii: Some(radii), .. } => {
                    assert_eq!(*rect, expected_rect);
                    assert_eq!(*radii, expected_radii);
                }
                other => panic!("expected SDF FillRect circle, got {:?}", other),
            }
        }
        assert!(!scene.commands.iter().any(|command| matches!(command, DrawCommand::FillPath { .. })));
    }

    #[test]
    fn recycle_scene_keeps_command_capacity() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        for x in 0..32 {
            ShapeHelpers::fill_rect(&mut ctx, x as f64, 0.0, 1.0, 1.0);
        }
        let capacity = ctx.scene.commands.capacity();

        ctx.recycle_scene();

        assert!(ctx.scene.commands.is_empty());
        assert_eq!(ctx.scene.commands.capacity(), capacity);
    }

    #[test]
    fn begin_frame_advances_revision_and_reuses_scene_capacity() {
        let mut ctx = UrxRenderContext::new(1.0);
        assert_eq!(ctx.revision(), 0);

        ctx.begin_frame(100, 100);
        let first_revision = ctx.revision();
        for x in 0..32 {
            ShapeHelpers::fill_rect(&mut ctx, x as f64, 0.0, 1.0, 1.0);
        }
        let capacity = ctx.scene().commands.capacity();

        ctx.begin_frame(200, 150);

        assert_eq!(ctx.revision(), first_revision + 1);
        assert!(ctx.scene().is_empty());
        assert_eq!(ctx.scene().commands.capacity(), capacity);
        assert_eq!(ctx.size(), (200, 150));
    }

    #[test]
    fn retained_scene_and_revision_survive_read_only_access() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        ShapeHelpers::fill_rect(&mut ctx, 1.0, 2.0, 3.0, 4.0);
        let revision = ctx.revision();

        assert_eq!(ctx.scene().len(), 1);
        assert_eq!(ctx.scene().len(), 1);
        assert_eq!(ctx.revision(), revision);
    }

    #[test]
    fn full_circle_stroke_emits_native_rounded_stroke_rect() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        Painter::begin_path(&mut ctx);
        Painter::arc(&mut ctx, 30.0, 40.0, 12.0, 0.0, std::f64::consts::TAU);
        Painter::stroke(&mut ctx);

        assert!(matches!(
            &ctx.scene().commands[..],
            [DrawCommand::StrokeRect {
                rect,
                radii: Some(radii),
                ..
            }] if *rect == KRect::new(18.0, 28.0, 42.0, 52.0)
                && *radii == [12.0; 4]
        ));
    }

    #[test]
    fn partial_or_extended_circle_path_keeps_generic_stroke_semantics() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        Painter::begin_path(&mut ctx);
        Painter::arc(&mut ctx, 30.0, 40.0, 12.0, 0.0, std::f64::consts::PI);
        Painter::line_to(&mut ctx, 30.0, 40.0);
        Painter::stroke(&mut ctx);

        assert!(matches!(
            &ctx.scene().commands[..],
            [DrawCommand::StrokePath { .. }]
        ));
    }

    #[test]
    fn dashed_full_circle_keeps_generic_path_dash_phase() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        Painter::set_line_dash(&mut ctx, &[4.0, 3.0]);
        Painter::begin_path(&mut ctx);
        Painter::arc(&mut ctx, 30.0, 40.0, 12.0, 0.0, std::f64::consts::TAU);
        Painter::stroke(&mut ctx);

        assert!(matches!(
            &ctx.scene().commands[..],
            [DrawCommand::StrokePath { stroke, .. }] if stroke.dash.is_some()
        ));
    }
    use uzor::render::Painter;

    #[test]
    fn fill_rect_emits_one_fillrect() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        ctx.set_fill_color("#ff0000");
        ShapeHelpers::fill_rect(&mut ctx, 10.0, 20.0, 30.0, 40.0);
        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 1);
        match &scene.commands[0] {
            DrawCommand::FillRect { rect, .. } => {
                assert_eq!(rect.x0, 10.0);
                assert_eq!(rect.y0, 20.0);
                assert_eq!(rect.x1, 40.0);
                assert_eq!(rect.y1, 60.0);
            }
            other => panic!("expected FillRect, got {:?}", other),
        }
    }

    #[test]
    fn set_line_dash_carries_the_pattern_onto_the_emitted_stroke_path() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        ctx.set_stroke_color("#ffffff");
        Painter::set_line_dash(&mut ctx, &[5.0, 3.0]);
        ctx.begin_path();
        ctx.move_to(0.0, 0.0);
        ctx.line_to(10.0, 0.0);
        Painter::stroke(&mut ctx);
        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 1);
        match &scene.commands[0] {
            DrawCommand::StrokePath { stroke, .. } => {
                let dash = stroke.dash.as_ref().expect("dashed stroke() must carry a Some(Dash)");
                assert_eq!(dash.pattern, vec![5.0, 3.0]);
            }
            other => panic!("expected StrokePath, got {:?}", other),
        }
    }

    #[test]
    fn set_line_dash_empty_clears_a_previously_set_pattern() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        ctx.set_stroke_color("#ffffff");
        Painter::set_line_dash(&mut ctx, &[5.0, 3.0]);
        Painter::set_line_dash(&mut ctx, &[]);
        ctx.begin_path();
        ctx.move_to(0.0, 0.0);
        ctx.line_to(10.0, 0.0);
        Painter::stroke(&mut ctx);
        let scene = ctx.take_scene();
        match &scene.commands[0] {
            DrawCommand::StrokePath { stroke, .. } => {
                assert!(stroke.dash.is_none(), "an empty pattern must clear dashing back to solid");
            }
            other => panic!("expected StrokePath, got {:?}", other),
        }
    }

    #[test]
    fn save_restore_pops_pushed_clip() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        ctx.save();
        ctx.clip_rect(0.0, 0.0, 50.0, 50.0);
        ctx.restore();
        let scene = ctx.take_scene();
        // Should be exactly 2 ops: PushClipRect + PopClip.
        assert_eq!(scene.commands.len(), 2);
        assert!(matches!(scene.commands[0], DrawCommand::PushClipRect { .. }));
        assert!(matches!(scene.commands[1], DrawCommand::PopClip));
    }

    #[test]
    fn a_full_circle_is_clipped_as_the_circle_it_is() {
        // `begin_path` + `arc` of a whole turn + `clip` is the rounded-rect
        // clip of the circle's own radius. It used to be the rect around
        // the circle, and whatever was drawn under it came out square.
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        let rc: &mut dyn uzor::render::RenderContext = &mut ctx;
        rc.save();
        rc.begin_path();
        rc.arc(50.0, 50.0, 20.0, 0.0, std::f64::consts::TAU);
        rc.clip();
        rc.restore();
        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 2);
        match &scene.commands[0] {
            DrawCommand::PushClipRoundedRect { rect, .. } => {
                assert_eq!(*rect, kurbo::RoundedRect::new(30.0, 30.0, 70.0, 70.0, 20.0));
            }
            other => panic!("expected PushClipRoundedRect, got {other:?}"),
        }
        assert!(matches!(scene.commands[1], DrawCommand::PopClip));
    }

    #[test]
    fn a_part_of_a_circle_is_clipped_as_before() {
        // Only a lone whole circle is known as a circle: an arc of half a
        // turn is still clipped to the box around it.
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        let rc: &mut dyn uzor::render::RenderContext = &mut ctx;
        rc.save();
        rc.begin_path();
        rc.arc(50.0, 50.0, 20.0, 0.0, std::f64::consts::PI);
        rc.clip();
        rc.restore();
        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 2);
        assert!(matches!(scene.commands[0], DrawCommand::PushClipRect { .. }));
        assert!(matches!(scene.commands[1], DrawCommand::PopClip));
    }

    #[test]
    fn path_fill_emits_fillpath() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        ctx.set_fill_color("#0000ff");
        ctx.begin_path();
        ctx.move_to(0.0, 0.0);
        ctx.line_to(10.0, 0.0);
        ctx.line_to(10.0, 10.0);
        ctx.close_path();
        Painter::fill(&mut ctx);
        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 1);
        assert!(matches!(scene.commands[0], DrawCommand::FillPath { .. }));
    }

    // ── GradientPainter (bug fix 2026-07-25: gradient fills were never
    // emitted + leaked into the next fill-brush-consuming call) ─────────

    /// `fill_linear_gradient` must emit exactly one `FillPath` carrying
    /// a `Brush::Gradient` (not a bare no-op that leaves the shape
    /// unpainted, and not a stashed no-command state waiting for a
    /// caller to separately call `fill()`).
    #[test]
    fn fill_linear_gradient_emits_a_gradient_fillpath() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        ctx.begin_path();
        ctx.rect(0.0, 0.0, 20.0, 10.0);
        GradientPainter::fill_linear_gradient(
            &mut ctx,
            &[(0.0, "#ff0000"), (1.0, "#0000ff")],
            0.0, 0.0, 20.0, 0.0,
        );
        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 1, "the gradient fill must emit its own draw command, not silently no-op");
        match &scene.commands[0] {
            DrawCommand::FillPath { brush, .. } => {
                assert!(matches!(brush, PenikoBrush::Gradient(_)), "expected a Gradient brush, got {:?}", brush);
            }
            other => panic!("expected FillPath, got {:?}", other),
        }
    }

    /// Same immediate-emit contract for `fill_radial_gradient`.
    #[test]
    fn fill_radial_gradient_emits_a_gradient_fillpath() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        ctx.begin_path();
        ctx.rect(0.0, 0.0, 20.0, 20.0);
        GradientPainter::fill_radial_gradient(
            &mut ctx,
            10.0, 10.0, 10.0,
            &[(0.0, "#ff0000"), (1.0, "#0000ff")],
            0.0, 0.0, 20.0, 20.0,
        );
        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 1);
        match &scene.commands[0] {
            DrawCommand::FillPath { brush, .. } => {
                assert!(matches!(brush, PenikoBrush::Gradient(_)), "expected a Gradient brush, got {:?}", brush);
            }
            other => panic!("expected FillPath, got {:?}", other),
        }
    }

    /// The defect's own reported shape: a gradient fill followed by an
    /// UNRELATED solid fill must leave the solid fill with its OWN
    /// color — never the gradient (the exact leak the coordinator saw
    /// on `figures_heatmap_backends.png`'s `"36.00"` tick label,
    /// painted in the colorbar gradient's first-stop orange instead of
    /// the theme's white). With the `fill_gradient` stash field removed
    /// entirely, there is no state left to leak — this test pins that.
    #[test]
    fn gradient_fill_does_not_leak_into_the_next_solid_fill() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);

        // First: a gradient-filled rect (mirrors uzor-figures's colorbar:
        // begin_path -> rect -> fill_linear_gradient, no separate fill()).
        ctx.begin_path();
        ctx.rect(0.0, 0.0, 20.0, 10.0);
        GradientPainter::fill_linear_gradient(
            &mut ctx,
            &[(0.0, "#ff8000"), (1.0, "#000000")],
            0.0, 0.0, 20.0, 0.0,
        );

        // Second: an UNRELATED solid-color fill (mirrors the colorbar's
        // own next call — `ctx.set_fill_color(&theme.label_color);
        // ctx.fill_text(...)`, which routes through `effective_fill_brush`
        // exactly like a plain `fill()` would).
        ctx.set_fill_color("#ffffff");
        ctx.begin_path();
        ctx.rect(30.0, 0.0, 10.0, 10.0);
        Painter::fill(&mut ctx);

        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 2);
        assert!(matches!(scene.commands[0], DrawCommand::FillPath { brush: PenikoBrush::Gradient(_), .. }));
        // The solid rect path now fills through the unified FillRect
        // command (same draw path as legacy fill_rect) — the leak check
        // is about the BRUSH, not the command class.
        match &scene.commands[1] {
            DrawCommand::FillRect { brush: PenikoBrush::Solid(c), .. } => {
                assert_eq!(*c, Color::from_rgba8(255, 255, 255, 255), "the second fill must use ITS OWN white, not the gradient's orange leaking through");
            }
            other => panic!("expected a solid-white FillRect, got {:?}", other),
        }
    }

    #[test]
    fn transform_translate_propagates_to_emitted_op() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        ctx.translate(5.0, 7.0);
        ctx.set_fill_color("#00ff00");
        ShapeHelpers::fill_rect(&mut ctx, 0.0, 0.0, 10.0, 10.0);
        let scene = ctx.take_scene();
        match &scene.commands[0] {
            DrawCommand::FillRect { transform, .. } => {
                // The translate ends up as the last column of the Affine.
                let coeffs = transform.as_coeffs();
                assert_eq!(coeffs[4], 5.0);
                assert_eq!(coeffs[5], 7.0);
            }
            _ => panic!("expected FillRect"),
        }
    }

    // ── Defensive subpath-open invariants (2026-06-09 owner-driven) ──
    //
    // kurbo's BezPath panics on any append after an empty or just-
    // closed path. Canvas2D semantics tolerate every path-op as a
    // fresh-subpath starter. UrxRenderContext bridges the two —
    // these tests pin that bridge.

    // Direct-call tests on the inherent impl block (the UzorRenderContext
    // trait impls invoke the same path-op methods). UrxRenderContext
    // exposes them via the trait — UFCS isn't available because the
    // RenderContext supertrait composition causes ambiguity; we exercise
    // via the trait object instead.

    #[test]
    fn arc_on_empty_path_does_not_panic() {
        // Before the fix this panicked with "BezPath must begin with MoveTo".
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        let rc: &mut dyn uzor::render::RenderContext = &mut ctx;
        rc.begin_path();
        rc.arc(50.0, 50.0, 20.0, 0.0, std::f64::consts::PI);
        rc.stroke();
        let scene = ctx.take_scene();
        assert!(scene.commands.iter().any(|c| matches!(c, DrawCommand::StrokePath { .. })));
    }

    #[test]
    fn ellipse_on_empty_path_does_not_panic() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        let rc: &mut dyn uzor::render::RenderContext = &mut ctx;
        rc.begin_path();
        rc.ellipse(50.0, 50.0, 20.0, 30.0, 0.0, 0.0, std::f64::consts::TAU);
        rc.fill();
        let _ = ctx.take_scene();
    }

    #[test]
    fn line_to_on_empty_path_does_not_panic() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        let rc: &mut dyn uzor::render::RenderContext = &mut ctx;
        rc.begin_path();
        rc.line_to(10.0, 20.0);
        rc.line_to(30.0, 40.0);
        rc.stroke();
        let _ = ctx.take_scene();
    }

    #[test]
    fn close_path_on_empty_is_silent_noop() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        let rc: &mut dyn uzor::render::RenderContext = &mut ctx;
        rc.begin_path();
        rc.close_path();
        let _ = ctx.take_scene();
    }

    #[test]
    fn bezier_after_close_does_not_panic() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);
        let rc: &mut dyn uzor::render::RenderContext = &mut ctx;
        rc.begin_path();
        rc.move_to(10.0, 10.0);
        rc.line_to(20.0, 20.0);
        rc.close_path();
        rc.bezier_curve_to(30.0, 30.0, 40.0, 40.0, 50.0, 50.0);
        rc.stroke();
        let _ = ctx.take_scene();
    }

    // ── GlyphRun bridging (2026-07-24 follow-up) ─────────────────────

    /// The whole point of this change: plain text under an identity/
    /// translation-only transform must emit `GlyphRun`, never
    /// `FillPath`, now.
    #[test]
    fn fill_text_emits_glyph_run_not_fillpath() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(200, 100);
        ctx.set_fill_color("#ffffff");
        TextRenderer::set_font(&mut ctx, "16px Roboto");
        TextRenderer::fill_text(&mut ctx, "Hello", 10.0, 20.0);
        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 1, "one segment (one font) -> exactly one GlyphRun");
        match &scene.commands[0] {
            DrawCommand::GlyphRun { glyphs, font_size, text, .. } => {
                assert_eq!(glyphs.len(), 5, "one glyph per character, no ligatures in \"Hello\"");
                assert_eq!(*font_size, 16.0);
                assert_eq!(text.as_deref(), Some("Hello"));
            }
            other => panic!("expected GlyphRun, got {:?}", other),
        }
    }

    /// The `GlyphRun`'s own `transform` must carry the full `(x, y)`
    /// origin translation `fill_text` was called with (plus the
    /// baseline offset) — same contract `FillPath`'s transform used to
    /// carry, since CPU/GPU both read `coeffs[4]/[5]` off this value.
    #[test]
    fn fill_text_glyph_run_transform_carries_the_origin() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(200, 100);
        ctx.set_fill_color("#ffffff");
        TextRenderer::set_font(&mut ctx, "16px Roboto");
        TextRenderer::set_text_baseline(&mut ctx, TextBaseline::Top);
        TextRenderer::fill_text(&mut ctx, "Hi", 30.0, 40.0);
        let scene = ctx.take_scene();
        match &scene.commands[0] {
            DrawCommand::GlyphRun { transform, .. } => {
                let c = transform.as_coeffs();
                assert_eq!(c[4], 30.0);
                // Top = the face's real hhea ascent (tiny-skia's fontdue
                // metric), not the old 0.8·size heuristic.
                let ascent = uzor::shaper::line_ascent("16px Roboto") as f64;
                assert!((c[5] - (40.0 + ascent)).abs() < 1e-6, "Top baseline offset must be the hhea ascent: got {} want {}", c[5], 40.0 + ascent);
            }
            other => panic!("expected GlyphRun, got {:?}", other),
        }
    }

    /// Repeated `fill_text` calls with the SAME font must reuse the
    /// SAME `FontId` — proves the `font_id_cache` actually caches
    /// (never mints a second registration for a font already seen).
    #[test]
    fn fill_text_reuses_the_same_font_id_across_calls() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(200, 100);
        ctx.set_fill_color("#ffffff");
        TextRenderer::set_font(&mut ctx, "16px Roboto");
        TextRenderer::fill_text(&mut ctx, "AB", 0.0, 20.0);
        TextRenderer::fill_text(&mut ctx, "CD", 0.0, 40.0);
        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 2);
        let font_id = |cmd: &DrawCommand| match cmd {
            DrawCommand::GlyphRun { font, .. } => *font,
            other => panic!("expected GlyphRun, got {:?}", other),
        };
        assert_eq!(font_id(&scene.commands[0]), font_id(&scene.commands[1]), "same font across two calls must reuse the SAME FontId");
    }

    /// A non-identity linear transform (scale) can't be represented by
    /// `GlyphRun`'s translate-only downstream contract — must fall back
    /// to `FillPath`, not silently drop the scale.
    #[test]
    fn fill_text_falls_back_to_fillpath_under_a_scale_transform() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(200, 100);
        ctx.set_fill_color("#ffffff");
        Painter::scale(&mut ctx, 2.0, 2.0);
        TextRenderer::set_font(&mut ctx, "16px Roboto");
        TextRenderer::fill_text(&mut ctx, "Hi", 10.0, 20.0);
        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 1);
        assert!(matches!(scene.commands[0], DrawCommand::FillPath { .. }), "scaled text must fall back to FillPath, not silently drop the scale");
    }

    /// Shadow pre-pass still emits (as `GlyphRun` now, matching the
    /// main draw) BEFORE the main glyph run — same ordering the old
    /// FillPath shadow pre-pass used.
    #[test]
    fn blurred_shadow_of_a_round_rect_is_soft_layers_then_the_box() {
        let mut ctx = UrxRenderContext::new(1.0);
        Effects::set_shadow(&mut ctx, 0.0, 30.0, 80.0, "rgba(0,0,0,0.8)");
        uzor::ui::widgets::composite::dialog::fill_round_rect(&mut ctx, uzor::types::Rect::new(100.0, 100.0, 400.0, 300.0), 14.0, "#1b1b1b");
        let scene = ctx.take_scene();
        let n = scene.commands.len();
        assert!(n > 2, "layers, not one hard copy: {n}");
        // Layers grow fainter outwards and reach past the box by the blur.
        let DrawCommand::FillRect { rect, .. } = &scene.commands[0] else { panic!("layer is a FillRect") };
        assert!(rect.x0 < 100.0 - 40.0, "outermost layer spreads ~2 sigma: {rect:?}");
        // The box itself last — now the unified FillRect+radii command
        // (a cubic round-rect path fills through the same draw path the
        // legacy fill_rounded_rect emits), not a generic FillPath.
        assert!(matches!(scene.commands[n - 1], DrawCommand::FillRect { radii: Some(_), .. }), "the box itself last as a rounded FillRect");
        // Coverage built by the layers: ~A deep inside, ~A/2 on the edge, ~0 far out.
        let cov = |layers: &[(KRect, f64, f64)], x: f64| layers.iter().filter(|(r, _, _)| r.x0 <= x).fold(0.0, |c, (_, _, a)| c + (1.0 - c) * a);
        let l = soft_shadow_layers(KRect::new(0.0, 0.0, 400.0, 300.0), 0.0, 80.0, 0.8);
        assert!((cov(&l, 200.0) - 0.8).abs() < 0.05);
        assert!((cov(&l, 0.0) - 0.4).abs() < 0.12, "{}", cov(&l, 0.0));
        assert!(cov(&l, -90.0) < 0.01);
    }

    #[test]
    fn unblurred_or_odd_shapes_keep_the_translated_copy() {
        let mut ctx = UrxRenderContext::new(1.0);
        Effects::set_shadow(&mut ctx, 2.0, 2.0, 0.0, "#000000");
        ctx.fill_rect(0.0, 0.0, 10.0, 10.0);
        Effects::set_shadow(&mut ctx, 2.0, 2.0, 8.0, "#000000");
        ctx.begin_path();
        ctx.move_to(0.0, 0.0);
        ctx.line_to(10.0, 5.0);
        ctx.line_to(3.0, 9.0);
        ctx.close_path();
        ctx.fill();
        assert_eq!(ctx.take_scene().commands.len(), 4, "copy + rect, copy + triangle");
    }

    #[test]
    fn fill_text_with_shadow_emits_shadow_then_main_glyph_run() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(200, 100);
        ctx.set_fill_color("#ffffff");
        Effects::set_shadow(&mut ctx, 2.0, 2.0, 0.0, "#000000");
        TextRenderer::set_font(&mut ctx, "16px Roboto");
        TextRenderer::fill_text(&mut ctx, "Hi", 10.0, 20.0);
        let scene = ctx.take_scene();
        assert_eq!(scene.commands.len(), 2, "shadow pre-pass + main draw");
        assert!(matches!(scene.commands[0], DrawCommand::GlyphRun { .. }));
        assert!(matches!(scene.commands[1], DrawCommand::GlyphRun { .. }));
    }

    #[test]
    fn empty_text_emits_nothing() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(200, 100);
        TextRenderer::set_font(&mut ctx, "16px Roboto");
        TextRenderer::fill_text(&mut ctx, "", 10.0, 20.0);
        let scene = ctx.take_scene();
        assert!(scene.commands.is_empty());
    }

    // -----------------------------------------------------------------
    // Transform-composition regression (canvas-style incremental CTM)
    // -----------------------------------------------------------------
    //
    // Root-caused defect: `translate`/`rotate`/`scale` used to compose via
    // kurbo's `then_*` family (`Op * self` — the operation applied in the
    // OUTER/world frame, after everything already accumulated). A
    // `translate` followed by a `rotate` on a non-identity transform must
    // instead compose LOCAL-frame (`self * Op`, kurbo's `pre_*` family) —
    // exactly the semantics `uzor-render-tiny-skia`'s reference-correct
    // `Painter::translate`/`rotate`/`scale` already use. This test pins
    // the exact expected device-space mapping of a known local point so a
    // regression to `then_*` fails immediately, with no rendering
    // required.
    #[test]
    fn translate_then_rotate_matches_local_frame_composition() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);

        // translate(10, 0) then rotate(90deg) — a point drawn locally at
        // (5, 0) after these two calls must land at device (10, 5):
        // rotate(90deg) first turns local (5,0) into (0,5) in the frame
        // `translate` already established, THEN that frame's own (10, 0)
        // offset is added.
        Painter::translate(&mut ctx, 10.0, 0.0);
        Painter::rotate(&mut ctx, std::f64::consts::FRAC_PI_2);

        let p = ctx.transform * KPoint::new(5.0, 0.0);
        assert!((p.x - 10.0).abs() < 1e-9, "x mismatch: got {p:?}");
        assert!((p.y - 5.0).abs() < 1e-9, "y mismatch: got {p:?}");

        // A `then_*`-composed (world-frame) regression would instead
        // rotate the ALREADY-translated point about the origin, landing
        // at device (0, 10) — pinning the wrong-answer shape too so a
        // silent revert is unambiguous, not just "some other number."
        assert!(
            (p.x - 0.0).abs() > 1.0 || (p.y - 10.0).abs() > 1.0,
            "result matches the WRONG (then_*, world-frame) composition"
        );
    }

    #[test]
    fn translate_then_scale_matches_local_frame_composition() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(100, 100);

        // Matches Canvas2D semantics: local (0,0) -> device (10,20);
        // local (5,5) -> device (10 + 2*5, 20 + 3*5) = (20, 35).
        Painter::translate(&mut ctx, 10.0, 20.0);
        Painter::scale(&mut ctx, 2.0, 3.0);

        let origin = ctx.transform * KPoint::new(0.0, 0.0);
        assert!((origin.x - 10.0).abs() < 1e-9 && (origin.y - 20.0).abs() < 1e-9);

        let p = ctx.transform * KPoint::new(5.0, 5.0);
        assert!((p.x - 20.0).abs() < 1e-9 && (p.y - 35.0).abs() < 1e-9, "got {p:?}");
    }

    #[test]
    fn changing_rgba_frames_release_images_but_preserve_detached_scene_clones() {
        let mut ctx=UrxRenderContext::new(1.0);
        let mut ids=Vec::new();
        let mut saved=Scene::new();
        for n in 0..(2*IMAGE_INTERN_CAP+17) {
            ctx.begin_frame(4,4);
            let px=[(n&255) as u8,(n>>8) as u8,77,255];
            ImagePainter::draw_image_rgba(&mut ctx,&px,1,1,0.,0.,4.,4.);
            let DrawCommand::Image{src,..}=ctx.scene().commands[0] else {panic!("missing image")};
            ids.push(src);
            if n==0 {
                let detached=ctx.take_scene();
                saved=detached.clone();
            }
        }
        let count=||ids.iter().filter(|&&id|uzor_urx_image::lookup_image(id).is_some()).count();
        let live=count();
        drop(ctx);
        let detached=count();
        let mut composed=Scene::new();
        composed.append(saved);
        let mut buffer=uzor_urx_cpu::Pixmap::new(4,4);
        uzor_urx_cpu::CpuBackend::default().render(&composed,&mut buffer).unwrap();
        assert_eq!(&buffer.pixels()[20..24],&[0,0,77,255]);
        composed.reset();
        let remaining=count();
        eprintln!("frames={} live={live} detached={detached} after_reset={remaining}",ids.len());
        assert!(live<=3,"only the last two frames and the retained scene may survive");
        assert_eq!((detached,remaining),(1,0));
    }

    #[test]
    fn changing_rgba_reused_address_and_same_frame_eviction_keep_correct_bytes() {
        let mut ctx=UrxRenderContext::new(1.0);
        ctx.begin_frame(4,4);
        let mut px=[0,0,0,255];
        let mut ids=Vec::new();
        for n in 0..IMAGE_INTERN_CAP+5 {
            px[0]=(n&255) as u8;
            px[1]=(n>>8) as u8;
            let id=ctx.intern_rgba(&px,1,1).unwrap();
            assert_eq!(uzor_urx_image::lookup_image(id).unwrap().bytes,px);
            ctx.emit_rgba_image(id,0.,0.,4.,4.);
            ids.push(id);
        }
        let scene=ctx.take_scene();
        drop(ctx);
        assert!(ids.iter().all(|&id|uzor_urx_image::lookup_image(id).is_some()));
        drop(scene);
        assert!(ids.iter().all(|&id|uzor_urx_image::lookup_image(id).is_none()));
    }

    #[test]
    fn changing_rgba_unchanged_frame_reuses_id_and_respects_the_byte_limit() {
        let mut ctx=UrxRenderContext::new(1.0);
        let mut data=vec![255u8; 1024*1024*4];
        ctx.begin_frame(4,4);
        let first=ctx.intern_rgba(&data,1024,1024).unwrap();
        ctx.begin_frame(4,4);
        assert_eq!(ctx.intern_rgba(&data,1024,1024),Some(first));
        for n in 0..5 {
            data[0]=n;
            ctx.intern_rgba(&data,1024,1024).unwrap();
            assert!(ctx.intern_bytes<=IMAGE_INTERN_BYTES);
        }
        assert!(uzor_urx_image::lookup_image(first).is_some());
        ctx.recycle_scene();
        assert!(uzor_urx_image::lookup_image(first).is_none());
    }

    #[test]
    fn draw_image_rgba_same_slice_reuses_image_id() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(16, 16);
        let px = [255u8, 0, 0, 255];
        ImagePainter::draw_image_rgba(&mut ctx, &px, 1, 1, 2.0, 3.0, 4.0, 5.0);
        ImagePainter::draw_image_rgba(&mut ctx, &px, 1, 1, 8.0, 9.0, 4.0, 5.0);
        assert_eq!(ctx.scene().commands.len(), 2);
        let (id_a, id_b) = match (&ctx.scene().commands[0], &ctx.scene().commands[1]) {
            (
                DrawCommand::Image { src: a, src_rect: None, dest: d0, transform: t0, alpha: al0 },
                DrawCommand::Image { src: b, src_rect: None, dest: d1, transform: t1, alpha: al1 },
            ) => {
                assert_eq!(*t0, KAffine::IDENTITY);
                assert_eq!(*t1, KAffine::IDENTITY);
                assert_eq!(*al0, 1.0);
                assert_eq!(*al1, 1.0);
                assert_eq!(*d0, KRect::new(2.0, 3.0, 6.0, 8.0));
                assert_eq!(*d1, KRect::new(8.0, 9.0, 12.0, 14.0));
                (*a, *b)
            }
            other => panic!("expected two Image commands, got {other:?}"),
        };
        assert_eq!(id_a, id_b, "the same slice in one frame must not register a second id");
        uzor_urx_image::unregister_image(id_a);
    }

    #[test]
    fn draw_image_rgba_triangle_clip_emits_one_image_tri() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(64, 64);
        Painter::begin_path(&mut ctx);
        Painter::move_to(&mut ctx, 0.0, 0.0);
        Painter::line_to(&mut ctx, 10.0, 0.0);
        Painter::line_to(&mut ctx, 0.0, 10.0);
        Painter::close_path(&mut ctx);
        Masking::clip(&mut ctx);
        Painter::scale(&mut ctx, -1.0, 1.0);
        let px = [0u8, 255, 0, 255];
        ImagePainter::draw_image_rgba(&mut ctx, &px, 1, 1, 0.0, 0.0, 10.0, 10.0);
        let images = ctx.scene().commands.iter().filter(|c| matches!(c, DrawCommand::Image { .. })).count();
        let tris: Vec<_> = ctx.scene().commands.iter().filter_map(|c| match c {
            DrawCommand::ImageTri { src, uv, .. } => Some((*src, *uv)),
            _ => None,
        }).collect();
        assert_eq!(images, 0);
        assert_eq!(tris.len(), 1);
        // scale(-1, 1), image 1×1 drawn at (0,0) size 10×10, clip
        // (0,0)-(10,0)-(0,10). Negative U is the reflection. Do not clamp.
        let expect = [(0.0, 0.0), (-1.0, 0.0), (0.0, 1.0)];
        for i in 0..3 {
            let (u, v) = tris[0].1[i];
            assert!((u - expect[i].0).abs() < 1e-9, "u{i} got {u}");
            assert!((v - expect[i].1).abs() < 1e-9, "v{i} got {v}");
        }
        uzor_urx_image::unregister_image(tris[0].0);
    }

    fn assert_uvs(uv: [(f64, f64); 3], expect: [(f64, f64); 3]) {
        for i in 0..3 {
            assert!(
                (uv[i].0 - expect[i].0).abs() < 1e-9 && (uv[i].1 - expect[i].1).abs() < 1e-9,
                "uv{i} got {:?} want {:?}",
                uv[i],
                expect[i]
            );
        }
    }

    #[test]
    fn draw_image_rgba_triangle_clip_parent_scale_cancels() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(400, 400);
        Painter::translate(&mut ctx, 100.0, 50.0);
        Painter::scale(&mut ctx, 2.0, 2.0);
        Painter::begin_path(&mut ctx);
        Painter::move_to(&mut ctx, 10.0, 20.0);
        Painter::line_to(&mut ctx, 30.0, 20.0);
        Painter::line_to(&mut ctx, 10.0, 40.0);
        Painter::close_path(&mut ctx);
        Masking::clip(&mut ctx);
        let px = vec![0u8; 100 * 100 * 4];
        ImagePainter::draw_image_rgba(&mut ctx, &px, 100, 100, 0.0, 0.0, 100.0, 100.0);
        let tris: Vec<_> = ctx.scene().commands.iter().filter_map(|c| match c {
            DrawCommand::ImageTri { src, uv, .. } => Some((*src, *uv)),
            _ => None,
        }).collect();
        assert_eq!(tris.len(), 1);
        assert_uvs(tris[0].1, [(0.1, 0.2), (0.3, 0.2), (0.1, 0.4)]);
        uzor_urx_image::unregister_image(tris[0].0);
    }

    #[test]
    fn draw_image_rgba_src_one_id_two_crops() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(32, 32);
        let px = [
            255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        assert!(ImagePainter::draw_image_rgba_src(
            &mut ctx, &px, 2, 2, 0.0, 0.0, 2.0, 1.0, 1.0, 2.0, 3.0, 4.0
        ));
        assert!(ImagePainter::draw_image_rgba_src(
            &mut ctx, &px, 2, 2, 0.0, 1.0, 2.0, 1.0, 5.0, 6.0, 7.0, 8.0
        ));
        let images: Vec<_> = ctx.scene().commands.iter().filter_map(|c| match c {
            DrawCommand::Image { src, src_rect, dest, .. } => Some((*src, *src_rect, *dest)),
            _ => None,
        }).collect();
        assert_eq!(images.len(), 2);
        assert_eq!(images[0].0, images[1].0);
        assert_eq!(images[0].1, Some(KRect::new(0.0, 0.0, 2.0, 1.0)));
        assert_eq!(images[1].1, Some(KRect::new(0.0, 1.0, 2.0, 2.0)));
        assert_eq!(images[0].2, KRect::new(1.0, 2.0, 4.0, 6.0));
        assert_eq!(images[1].2, KRect::new(5.0, 6.0, 12.0, 14.0));
        uzor_urx_image::unregister_image(images[0].0);
    }

    #[test]
    fn draw_image_rgba_src_refuses_triangle_clip() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(32, 32);
        Painter::begin_path(&mut ctx);
        Painter::move_to(&mut ctx, 0.0, 0.0);
        Painter::line_to(&mut ctx, 4.0, 0.0);
        Painter::line_to(&mut ctx, 0.0, 4.0);
        Painter::close_path(&mut ctx);
        Masking::clip(&mut ctx);
        let px = [255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
        assert!(!ImagePainter::draw_image_rgba_src(
            &mut ctx, &px, 2, 2, 0.0, 0.0, 2.0, 1.0, 0.0, 0.0, 2.0, 1.0
        ));
        assert!(ctx.scene().commands.iter().all(|c| !matches!(c, DrawCommand::Image { .. } | DrawCommand::ImageTri { .. })));
    }

    /// Oasis eye: ellipse clip, then a fillRect larger than the slit.
    /// The painted command is the ellipse, not the rectangle.
    #[test]
    fn ellipse_clip_covering_fill_rect_emits_ellipse() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(200, 200);
        Painter::begin_path(&mut ctx);
        Painter::ellipse(&mut ctx, 50.0, 40.0, 5.0, 2.4, 0.0, 0.0, std::f64::consts::TAU);
        Masking::clip(&mut ctx);
        ShapeHelpers::fill_rect(&mut ctx, 50.0 - 7.0, 40.0 - 4.4, 14.0, 8.8);
        let scene = ctx.take_scene();
        let fills: Vec<_> = scene.commands.iter().filter(|c| {
            matches!(c, DrawCommand::FillPath { .. } | DrawCommand::FillRect { .. })
        }).collect();
        assert_eq!(fills.len(), 1);
        match fills[0] {
            DrawCommand::FillPath { path, .. } => {
                use kurbo::Shape;
                let b = path.bounding_box();
                assert!(b.x0 >= 45.0 - 0.2 && b.x1 <= 55.0 + 0.2, "{b:?}");
                assert!(b.y0 >= 37.6 - 0.2 && b.y1 <= 42.4 + 0.2, "{b:?}");
            }
            _ => panic!("covering fillRect under an ellipse clip must be the ellipse"),
        }
    }

    /// A rect that only cuts the ellipse is not the ellipse. Leave it
    /// as a rect under the AABB clip.
    #[test]
    fn partial_rect_under_ellipse_clip_stays_fill_rect() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(200, 200);
        Painter::begin_path(&mut ctx);
        Painter::ellipse(&mut ctx, 50.0, 40.0, 5.0, 2.4, 0.0, 0.0, std::f64::consts::TAU);
        Masking::clip(&mut ctx);
        ShapeHelpers::fill_rect(&mut ctx, 50.0, 40.0, 1.0, 1.0);
        let scene = ctx.take_scene();
        assert!(scene.commands.iter().any(|c| matches!(c, DrawCommand::FillRect { .. })));
        assert!(scene.commands.iter().all(|c| !matches!(c, DrawCommand::FillPath { .. })));
    }

    /// The pool is a closed curve, then wide fillRects. Those stay rects.
    #[test]
    fn closed_curve_clip_does_not_become_ellipse() {
        let mut ctx = UrxRenderContext::new(1.0);
        ctx.begin_frame(400, 400);
        Painter::begin_path(&mut ctx);
        Painter::move_to(&mut ctx, 10.0, 10.0);
        Painter::line_to(&mut ctx, 300.0, 20.0);
        Painter::line_to(&mut ctx, 280.0, 200.0);
        Painter::line_to(&mut ctx, 20.0, 180.0);
        Painter::close_path(&mut ctx);
        Masking::clip(&mut ctx);
        ShapeHelpers::fill_rect(&mut ctx, 0.0, 0.0, 400.0, 40.0);
        let scene = ctx.take_scene();
        assert!(scene.commands.iter().any(|c| matches!(c, DrawCommand::FillRect { .. })));
        assert!(scene.commands.iter().all(|c| !matches!(c, DrawCommand::FillPath { .. })));
    }
}
