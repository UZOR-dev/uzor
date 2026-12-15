//! Portable slide editing. Sources and image handles are opaque to the model.
//! A duplicate shares the immutable image but owns its text and framing.
use crate::studio::{Deck, Slide};
mod link;
pub use link::{Link, LinkError};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    /// Full-size image. Also the default for snapshots made by older clients.
    #[default]
    Image,
    Heading,
    Side,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Crop {
    /// Magnification relative to a fit of the complete image.
    pub zoom: f64,
    /// Offset as a fraction of the available travel, independent of resolution.
    pub x: f64,
    pub y: f64,
}

impl Default for Crop {
    fn default() -> Self {
        Self { zoom: 1., x: 0.5, y: 0.5 }
    }
}

impl Crop {
    fn normalized(self) -> Self {
        let valid = |v: f64, fallback| if v.is_finite() { v } else { fallback };
        let zoom = valid(self.zoom, 1.).clamp(1., 5.);
        if zoom == 1. {
            return Self::default();
        }
        Self {
            zoom,
            x: valid(self.x, 0.5).clamp(0., 1.),
            y: valid(self.y, 0.5).clamp(0., 1.),
        }
    }

    pub fn magnify(self, factor: f64) -> Self {
        Self { zoom: self.zoom * factor, ..self }.normalized()
    }

    /// Mouse displacement in fractions of the displayed image frame.
    pub fn dragged(self, dx: f64, dy: f64) -> Self {
        let crop = self.normalized();
        let travel = crop.zoom - 1.;
        if travel == 0. {
            return crop;
        }
        Self { x: crop.x - dx / travel, y: crop.y - dy / travel, ..crop }.normalized()
    }

    /// Normalized left, top, width, height, usable as GPU texture coordinates.
    pub fn source(self) -> [f64; 4] {
        let crop = self.normalized();
        let extent = crop.zoom.recip();
        [crop.x * (1. - extent), crop.y * (1. - extent), extent, extent]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub layout: Layout,
    pub light: bool,
    pub crop: Crop,
}

/// Keep the original `slides` array in serialized files. Moves and removals are
/// coupled to their styles, including when opening an unstyled legacy deck.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Presentation {
    #[serde(flatten)]
    deck: Deck,
    styles: Vec<Style>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    objects: Vec<crate::objects::Document>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    links: Vec<Vec<Link>>,
}

impl std::ops::Deref for Presentation {
    type Target = Deck;
    fn deref(&self) -> &Deck { &self.deck }
}

impl From<Deck> for Presentation {
    fn from(deck: Deck) -> Self { Self { deck, styles: vec![], objects: vec![], links: vec![] } }
}

impl Presentation {
    fn align(&mut self) {
        self.styles.resize(self.deck.slides.len(), Style::default());
        self.objects.resize_with(self.deck.slides.len(), Default::default);
        self.links.resize_with(self.deck.slides.len(), Vec::new);
    }

    /// Live worksheet placements for a slide. Legacy picture-only slides read as empty.
    pub fn objects(&self, slide: usize) -> Option<&crate::objects::Document> {
        if slide >= self.slides.len() { return None; }
        static EMPTY: std::sync::OnceLock<crate::objects::Document> = std::sync::OnceLock::new();
        Some(self.objects.get(slide).unwrap_or_else(|| EMPTY.get_or_init(Default::default)))
    }

    /// Materialize a canvas only for an existing slide.
    pub fn objects_mut(&mut self, slide: usize) -> Option<&mut crate::objects::Document> {
        if slide >= self.slides.len() { return None; }
        self.align();
        self.objects.get_mut(slide)
    }

    pub fn style(&self, index: usize) -> Style {
        let mut style = self.styles.get(index).copied().unwrap_or_default();
        style.crop = style.crop.normalized();
        style
    }

    pub fn set_style(&mut self, index: usize, mut style: Style) -> bool {
        if index >= self.slides.len() { return false; }
        self.align();
        style.crop = style.crop.normalized();
        self.styles[index] = style;
        true
    }

    /// Leave the link to the original record and the immutable asset intact.
    pub fn set_text(&mut self, index: usize, title: &str, caption: &str) -> bool {
        let Some(slide) = self.deck.slides.get_mut(index) else { return false };
        slide.title = title.to_owned();
        slide.caption = caption.to_owned();
        true
    }

    pub fn append(&mut self, slide: Slide, style: Style) -> usize {
        self.align();
        let i = self.slides.len();
        self.deck.slides.push(slide);
        self.styles.push(Style { crop: style.crop.normalized(), ..style });
        self.objects.push(Default::default());
        self.links.push(Vec::new());
        i
    }

    pub fn duplicate(&mut self, index: usize) -> Option<usize> {
        let slide = self.slides.get(index)?.clone();
        let style = self.style(index);
        self.align();
        let mut objects = self.objects[index].clone();
        objects.select(None);
        self.objects.insert(index + 1, objects);
        self.links.insert(index + 1, self.links[index].clone());
        self.deck.slides.insert(index + 1, slide);
        self.styles.insert(index + 1, style);
        Some(index + 1)
    }

    pub fn move_slide(&mut self, from: usize, to: usize) -> bool {
        self.align();
        if !self.deck.move_slide(from, to) { return false; }
        let objects = self.objects.remove(from);
        self.objects.insert(to, objects);
        let links = self.links.remove(from);
        self.links.insert(to, links);
        let style = self.styles.remove(from);
        self.styles.insert(to, style);
        true
    }

    pub fn remove(&mut self, index: usize) -> Option<Slide> {
        if index >= self.slides.len() { return None; }
        self.align();
        self.styles.remove(index);
        self.objects.remove(index);
        self.links.remove(index);
        Some(self.deck.slides.remove(index))
    }
}

#[cfg(feature = "figures")]
mod render {
    use super::*;
    use uzor::{Rect, render::{RenderContext, TextAlign, TextBaseline}};

    /// An asset borrowed from the host, in straight-alpha RGBA.
    #[derive(Clone, Copy)]
    pub struct Picture<'a> {
        pub bytes: &'a [u8],
        pub width: u32,
        pub height: u32,
    }

    /// Largest centered 16:9 page in the supplied viewport.
    pub fn page_rect(area: Rect) -> Rect {
        fit(area, 16., 9.)
    }

    fn fit(area: Rect, w: f64, h: f64) -> Rect {
        let k = (area.width / w).min(area.height / h).max(0.);
        Rect::new(
            area.x + (area.width - w * k) * 0.5,
            area.y + (area.height - h * k) * 0.5,
            w * k, h * k,
        )
    }

    fn fill(ctx: &mut dyn RenderContext, r: Rect, color: &str) {
        ctx.set_fill_color(color);
        ctx.fill_rect(r.x, r.y, r.width, r.height);
    }

    /// Word wrapping also breaks identifiers that are wider than the column.
    fn lines(ctx: &mut dyn RenderContext, text: &str, width: f64, limit: usize) -> Vec<String> {
        let mut out = vec![];
        let mut line = String::new();
        for word in text.split_whitespace() {
            let joined = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if ctx.measure_text(&joined) <= width {
                line = joined;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
                if out.len() > limit { return out; }
            }
            for ch in word.chars() {
                line.push(ch);
                if ctx.measure_text(&line) > width && line.len() > ch.len_utf8() {
                    line.pop();
                    out.push(std::mem::take(&mut line));
                    if out.len() > limit { return out; }
                    line.push(ch);
                }
            }
        }
        if !line.is_empty() { out.push(line); }
        out
    }

    fn paragraph(
        ctx: &mut dyn RenderContext, r: Rect, text: &str, color: &str,
        bold: bool, max_rows: usize, size: f64,
    ) {
        if text.is_empty() { return; }
        let text: String = text.chars().take(512).collect();
        let weight = if bold { "bold " } else { "" };
        let mut font = size.max(1.).round();
        let mut rows = loop {
            ctx.set_font(&format!("{weight}{font}px Inter, sans-serif"));
            let rows = lines(ctx, &text, r.width, max_rows);
            if (rows.len() <= max_rows && rows.len() as f64 * font * 1.22 <= r.height)
                || font <= (size * 0.50).max(1.) {
                break rows;
            }
            font -= 1.;
        };
        if rows.len() > max_rows {
            rows.truncate(max_rows);
            if let Some(last) = rows.last_mut() {
                while !last.is_empty() && ctx.measure_text(&format!("{last}…")) > r.width {
                    last.pop();
                }
                last.push('…');
            }
        }
        ctx.set_fill_color(color);
        ctx.set_text_align(TextAlign::Left);
        ctx.set_text_baseline(TextBaseline::Middle);
        for (i, row) in rows.iter().enumerate() {
            ctx.fill_text(row, r.x, r.y + (i as f64 + 0.5) * font * 1.22);
        }
    }

    impl Style {
        /// Shared by the painter and pointer handling. No zoom stretches the image.
        pub fn image_rect(self, area: Rect, width: u32, height: u32) -> Rect {
            let page = page_rect(area);
            let k = page.width / 1920.;
            let bounds = match self.layout {
                Layout::Image => page,
                Layout::Heading => Rect::new(page.x + 160.*k, page.y + 150.*k, 1600.*k, 900.*k),
                Layout::Side => Rect::new(page.x + 576.*k, page.y + 180.*k, 1280.*k, 720.*k),
            };
            fit(bounds, width.max(1) as f64, height.max(1) as f64)
        }

        /// Render the same composition in a live pane and on an export surface.
        /// Use source rectangles where supported and clipped blits otherwise.
        pub fn draw(
            self, ctx: &mut dyn RenderContext, area: Rect, slide: &Slide,
            page_number: usize, picture: Picture<'_>,
        ) -> bool {
            let page = page_rect(area);
            let k = page.width / 1920.;
            if k <= 0. || picture.width == 0 || picture.height == 0
                || u64::from(picture.width) * u64::from(picture.height) != (picture.bytes.len() / 4) as u64
                || picture.bytes.len() % 4 != 0 { return false; }
            let r = |x: f64, y: f64, w: f64, h: f64| {
                Rect::new(page.x + x*k, page.y + y*k, w*k, h*k)
            };
            let (bg, fg, muted, accent) = if self.light {
                ("#f7f9fc", "#172339", "#435875", "#285faa")
            } else {
                ("#101723", "#eef4ff", "#a9bbd4", "#90bbff")
            };
            ctx.save();
            ctx.clip_rect(page.x, page.y, page.width, page.height);
            fill(ctx, page, bg);
            let page_label = format!("{page_number:02}");
            match self.layout {
                Layout::Heading => {
                    paragraph(ctx, r(160., 18., 1450., 65.), &slide.title, fg, true, 1, 50.*k);
                    paragraph(ctx, r(160., 85., 1450., 60.), &slide.caption, muted, false, 2, 28.*k);
                    paragraph(ctx, r(1650., 33., 110., 50.), &page_label, accent, true, 1, 32.*k);
                }
                Layout::Side => {
                    paragraph(ctx, r(72., 182., 420., 52.), &page_label, accent, true, 1, 32.*k);
                    fill(ctx, r(72., 254., 86., 5.), accent);
                    paragraph(ctx, r(72., 305., 464., 265.), &slide.title, fg, true, 4, 60.*k);
                    paragraph(ctx, r(72., 584., 452., 340.), &slide.caption, muted, false, 9, 36.*k);
                }
                Layout::Image => {}
            }
            let dest = self.image_rect(area, picture.width, picture.height);
            let [x, y, w, h] = self.crop.source();
            let (iw, ih) = (picture.width as f64, picture.height as f64);
            let Some(painter) = ctx.image_painter() else {
                ctx.restore();
                return false;
            };
            if !painter.draw_image_rgba_src(
                picture.bytes, picture.width, picture.height, x*iw, y*ih, w*iw, h*ih,
                dest.x, dest.y, dest.width, dest.height,
            ) {
                ctx.clip_rect(dest.x, dest.y, dest.width, dest.height);
                if let Some(painter) = ctx.image_painter() {
                    painter.draw_image_rgba(
                        picture.bytes, picture.width, picture.height,
                        dest.x - x*dest.width/w, dest.y - y*dest.height/h,
                        dest.width/w, dest.height/h,
                    );
                }
            }
            ctx.restore();
            true
        }
    }
}

#[cfg(feature = "figures")]
pub use render::{Picture, page_rect};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slide_objects_follow_edits_and_duplicates_are_independent() {
        use crate::objects::{Bounds, Place, Source};
        use crate::workbook::Range;
        let mut p = Presentation::from(Deck { slides: vec![Slide::default()] });
        assert!(p.objects(0).unwrap().objects().is_empty());
        assert!(p.objects(1).is_none());
        let doc = p.objects_mut(0).unwrap();
        let id = doc.insert(Source::Cells { sheet: "s".into(), range: Range::new((1, 1), (2, 2)) }, Place::Canvas, Bounds::default()).unwrap();
        assert!(doc.begin_drag(id, 0.2, 0.2, false));
        doc.drag(0.4, 0.4);
        p.duplicate(0).unwrap();
        assert_eq!(p.objects(1).unwrap().selected(), None);
        assert_eq!(p.objects(1).unwrap().bounds(id), Some(Bounds::default()));
        assert!(p.objects_mut(1).unwrap().remove(id));
        assert!(p.objects(0).unwrap().get(id).is_some());
        assert!(p.move_slide(0, 1));
        assert!(p.objects(1).unwrap().get(id).is_some());
        p.remove(0);
        assert!(p.objects(0).unwrap().get(id).is_some());
        p.append(Slide::default(), Style::default());
        assert!(p.objects(1).unwrap().objects().is_empty());
    }

    #[test]
    fn crop_is_bounded_and_resolution_independent() {
        let zoom = Crop::default().magnify(2.);
        assert_eq!(zoom.source(), [0.25, 0.25, 0.5, 0.5]);
        assert_eq!(zoom.dragged(0.25, -5.).source(), [0.125, 0.5, 0.5, 0.5]);
        assert_eq!(zoom.dragged(1., 2.).magnify(0.5), Crop::default());
        assert_eq!(zoom.magnify(f64::NAN), Crop::default());
    }

    #[test]
    fn legacy_snapshot_and_duplicate_keep_independent_styles_and_one_source() {
        let legacy = Slide { source: "row".into(), asset: "snap.png".into(), ..Slide::default() };
        let mut p = Presentation::from(Deck { slides: vec![legacy] });
        assert_eq!(p.style(0).layout, Layout::Image);
        assert_eq!(p.duplicate(0), Some(1));
        p.set_style(1, Style { layout: Layout::Side, ..Style::default() });
        p.set_text(1, "Copy", "New caption");
        assert!(p.move_slide(1, 0));
        assert_eq!(p.slides[0].source, p.slides[1].source);
        assert_eq!(p.slides[0].asset, p.slides[1].asset);
        assert_eq!(p.style(0).layout, Layout::Side);
        assert_eq!(p.remove(0).unwrap().title, "Copy");
        assert_eq!(p.style(0).layout, Layout::Image);
        assert_eq!(p.slides[0].title, "");
        assert_eq!(p.duplicate(9), None);
    }
}
