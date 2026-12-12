//! What is wrong with a document before it goes to print: what would only
//! be seen on the way past while painting, and what the painter cannot see
//! at all.

use std::collections::BTreeMap;
use std::fmt;

use uzor_text::StyledRun;
use uzor_text::book::missing_glyphs_in_runs;

use super::asset::Bitmaps;
use super::error::Error;
use super::model::{Content, Frame, Grid, Mask, Object, Project, Style, TextureSource, Texture, sheets, spine_of};

use super::paint::{overflowing, placed};
use super::text::{flow, markup};

/// The resolution a print shop usually asks for, in pixels per inch.
pub const TARGET_PPI: f64 = 300.0;

/// One thing wrong, or about to be.
#[derive(Clone, Debug, PartialEq)]
pub enum IssueKind {
    /// An object names an asset the project does not have.
    MissingAsset,
    /// Text is taller than its frame, and than the frames it goes on into.
    TextOverflow,
    /// An image has fewer pixels than the target at the size it is placed:
    /// what it has, and what was asked.
    LowResolution { effective_ppi: f64, target_ppi: f64 },
    /// An image covers a page that has no bleed: the trim will not land
    /// where the paper ends.
    BleedMissing,
    /// The bundled fonts have no glyph for these characters.
    MissingGlyphs { text: String },
    /// Text sits where it may be cut: `area` says where.
    InUnsafeArea { area: &'static str },
    /// An asset is in a colour profile. The output is sRGB and nothing here
    /// converts it, so it prints with its colours shifted.
    ColourProfile { profile: String },
    /// What shows through the object: the PDF keeps it as transparency,
    /// which a print shop that flattens will change.
    Transparency { what: &'static str },
}

impl fmt::Display for IssueKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingAsset => write!(f, "names an asset the project does not have"),
            Self::TextOverflow => write!(f, "text does not fit its frame"),
            Self::LowResolution { effective_ppi, target_ppi } => {
                write!(f, "{effective_ppi:.0} ppi at the size it is placed, {target_ppi:.0} asked")
            }
            Self::BleedMissing => write!(f, "an image covers a page that has no bleed"),
            Self::MissingGlyphs { text } => write!(f, "the font has no glyph for {text}"),
            Self::InUnsafeArea { area } => write!(f, "text sits in {area}"),
            Self::ColourProfile { profile } => write!(f, "is in the colour profile {profile:?}; the output is sRGB and nothing converts it"),
            Self::Transparency { what } => write!(f, "{what}: the PDF keeps transparency"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// The sheet the object is on: a page id, or a spread id. Empty for a
    /// finding about an asset, which names the asset in `object`.
    pub sheet: String,
    /// Empty for a finding about the page itself.
    pub object: String,
    pub kind: IssueKind,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preflight {
    pub issues: Vec<Issue>,
}

impl Preflight {
    pub fn is_empty(&self) -> bool {
        self.issues.is_empty()
    }

    pub fn len(&self) -> usize {
        self.issues.len()
    }
}

impl fmt::Display for Preflight {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for issue in &self.issues {
            if issue.object.is_empty() {
                write!(f, "{}: {}", issue.sheet, issue.kind)?;
            } else if issue.sheet.is_empty() {
                write!(f, "{}: {}", issue.object, issue.kind)?;
            } else {
                write!(f, "{} {}: {}", issue.sheet, issue.object, issue.kind)?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

/// A box, in points: where it starts and how wide and tall it is.
type Rect = (f64, f64, f64, f64);

/// Where a point of one box is in another: `x` and `y` of the first become
/// `a·x + c·y + e` and `b·x + d·y + f` of the second.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place(f64, f64, f64, f64, f64, f64);

impl Place {
    fn shift(x: f64, y: f64) -> Self {
        Self(1.0, 0.0, 0.0, 1.0, x, y)
    }

    /// This one, read from the box `next` starts from.
    fn then(self, next: Self) -> Self {
        Self(
            next.0 * self.0 + next.2 * self.1,
            next.1 * self.0 + next.3 * self.1,
            next.0 * self.2 + next.2 * self.3,
            next.1 * self.2 + next.3 * self.3,
            next.0 * self.4 + next.2 * self.5 + next.4,
            next.1 * self.4 + next.3 * self.5 + next.5,
        )
    }

    /// An object's own turn and scale about the origin of its frame, from
    /// the corner of the frame: what the painter does.
    fn of(object: &Object, frame: Frame) -> Self {
        let t = object.transform;
        let (ox, oy) = (t.origin_x * frame.width, t.origin_y * frame.height);
        let (cos, sin) = (t.rotation.to_radians().cos(), t.rotation.to_radians().sin());
        let (a, b, c, d) = (cos * t.scale_x, sin * t.scale_x, -sin * t.scale_y, cos * t.scale_y);
        Self(a, b, c, d, frame.x + ox - (a * ox + c * oy), frame.y + oy - (b * ox + d * oy))
    }

    /// How long a unit of each axis is after it: the scale the object is
    /// drawn at, the groups that hold it included.
    fn scales(&self) -> (f64, f64) {
        (self.0.hypot(self.1), self.2.hypot(self.3))
    }

    /// The smallest box in the second box around `rect` of the first.
    fn around(&self, rect: Rect) -> Rect {
        let corners = [(rect.0, rect.1), (rect.0 + rect.2, rect.1), (rect.0, rect.1 + rect.3), (rect.0 + rect.2, rect.1 + rect.3)];
        let mut left = f64::INFINITY;
        let mut top = f64::INFINITY;
        let mut right = f64::NEG_INFINITY;
        let mut bottom = f64::NEG_INFINITY;
        for (x, y) in corners {
            let (x, y) = (self.0 * x + self.2 * y + self.4, self.1 * x + self.3 * y + self.5);
            left = left.min(x);
            top = top.min(y);
            right = right.max(x);
            bottom = bottom.max(y);
        }
        (left, top, (right - left).max(0.0), (bottom - top).max(0.0))
    }
}

/// Whether the two boxes share any point.
fn touches(a: Rect, b: Rect) -> bool {
    a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
}

/// Whether `a` is nowhere outside `b`.
fn inside(a: Rect, b: Rect) -> bool {
    a.0 >= b.0 && a.1 >= b.1 && a.0 + a.2 <= b.0 + b.2 && a.1 + a.3 <= b.1 + b.3
}

/// A band of a sheet where text may be cut.
struct Zone {
    /// What is wrong with text there.
    area: &'static str,
    /// The band, in the sheet's coordinates.
    band: Rect,
    /// For a band around the edge of a box: the box inside it, where text is safe.
    kept: Option<Rect>,
}

impl Zone {
    fn catches(&self, text: Rect) -> bool {
        touches(text, self.band) && self.kept.map_or(true, |kept| !inside(text, kept))
    }
}

/// Visits `objects` and, at any depth, the children of their groups. Each
/// is given with its place, from its own coordinates into the sheet's, and
/// its own frame in the coordinates of what holds it.
fn walk(objects: &[Object], here: Place, grid: Option<&Grid>, size: (f64, f64), each: &mut dyn FnMut(&Object, Place, Frame)) {
    for object in objects {
        let frame = object.frame_on(grid, size);
        let there = here.then(Place::of(object, frame));
        each(object, there, frame);
        if let Content::Group(group) = &object.content {
            walk(&group.children, there, group.grid.as_ref(), (frame.width, frame.height), each);
        }
    }
}

/// The pixels of an image per inch once it is placed: its own size against
/// the size it is drawn at, every scale above it included.
fn effective_ppi(width_px: u32, drawn_pt: (f64, f64), scales: (f64, f64)) -> f64 {
    let scale = scales.0.abs().min(scales.1.abs()).max(1.0e-9);
    let inches = (drawn_pt.0.min(drawn_pt.1) * scale / 72.0).max(1.0e-9);
    f64::from(width_px) / inches
}

/// What shows through the object.
fn transparency(object: &Object) -> Option<IssueKind> {
    let what = if object.opacity < 1.0 {
        "is drawn partly transparent"
    } else if matches!(object.mask, Some(Mask::Asset(_) | Mask::Gradient(_))) {
        "is masked by pixels"
    } else if object.shadows(&[]).any(|shadow| shadow.blur > 0.0) {
        "has a soft shadow"
    } else if object.texture.is_some() {
        "has a texture over it"
    } else {
        return None;
    };
    Some(IssueKind::Transparency { what })
}

/// What is wrong with one object. `zones` are the bands of its sheet where
/// text may be cut.
fn look(object: &Object, there: Place, frame: Frame, bitmaps: &Bitmaps, styles: &BTreeMap<String, Style>, target_ppi: f64, zones: &[Zone]) -> Vec<IssueKind> {
    let mut found = Vec::new();
    match &object.content {
        Content::Image(picture) => match bitmaps.get(&picture.asset) {
            None => found.push(IssueKind::MissingAsset),
            Some(bitmap) => {
                let (_, _, dw, dh) = placed(picture.fit, bitmap, frame.width, frame.height);
                let ppi = effective_ppi(bitmap.width, (dw, dh), there.scales());
                if ppi < target_ppi {
                    found.push(IssueKind::LowResolution { effective_ppi: ppi, target_ppi });
                }
            }
        },
        Content::Text(text) => {
            if !text.text.trim().is_empty() {
                let shown = there.around((0.0, 0.0, frame.width, frame.height));
                if let Some(zone) = zones.iter().find(|zone| zone.catches(shown)) {
                    found.push(IssueKind::InUnsafeArea { area: zone.area });
                }
                let mut absent: Vec<char> = Vec::new();
                for line in text.text.split('\n') {
                    for piece in markup::pieces(line, &text.style, styles).unwrap_or_default() {
                        let runs = [StyledRun::new(&piece.text, flow::font(&piece.style))];
                        absent.extend(missing_glyphs_in_runs(&runs).unwrap_or_default().into_iter().map(|glyph| glyph.ch));
                    }
                }
                absent.sort();
                absent.dedup();
                if !absent.is_empty() {
                    found.push(IssueKind::MissingGlyphs { text: absent.iter().collect() });
                }
            }
        }
        _ => {}
    }
    if let Some(Mask::Asset(mask)) = &object.mask {
        if bitmaps.get(mask).is_none() {
            found.push(IssueKind::MissingAsset);
        }
    }
    if let Some(Texture { source: TextureSource::Asset(asset), .. }) = &object.texture {
        if bitmaps.get(asset).is_none() {
            found.push(IssueKind::MissingAsset);
        }
    }
    found.extend(transparency(object));
    found
}

/// Whether an image sits over the whole trim box of `page`, unturned.
fn covers_page(object: &Object, there: Place, frame: Frame, bitmaps: &Bitmaps, page: Rect) -> bool {
    let Content::Image(picture) = &object.content else { return false };
    let (a, b, c, d) = (there.0, there.1, there.2, there.3);
    if b.abs() > 1.0e-9 || c.abs() > 1.0e-9 || a <= 0.0 || d <= 0.0 {
        return false;
    }
    // What the image shows: where its pixels meet the frame, when they are there to be placed.
    let shown = match bitmaps.get(&picture.asset) {
        Some(bitmap) => {
            let (x, y, width, height) = placed(picture.fit, bitmap, frame.width, frame.height);
            (x, y, width, height)
        }
        None => (0.0, 0.0, frame.width, frame.height),
    };
    let shown = there.around(shown);
    shown.0 <= page.0 && shown.1 <= page.1 && shown.0 + shown.2 >= page.0 + page.2 && shown.1 + shown.3 >= page.1 + page.3
}

/// Looks for what the painter would only report on the way past — text
/// that does not fit, missing assets, images too small for their size —
/// and for what it cannot see: text where the trim may cut it, characters
/// the fonts cannot draw, an asset in another colour profile, and
/// transparency a print shop may be told about.
pub fn check(project: &Project, bitmaps: &Bitmaps, target_ppi: f64) -> Result<Preflight, Error> {
    let target_ppi = if target_ppi.is_finite() && target_ppi > 0.0 { target_ppi } else { TARGET_PPI };
    let mut preflight = Preflight::default();
    for asset in &project.assets {
        if let Some(profile) = asset.profile.as_deref().filter(|profile| !super::profile::is_srgb(profile)) {
            preflight.issues.push(Issue { sheet: String::new(), object: asset.id.clone(), kind: IssueKind::ColourProfile { profile: profile.to_owned() } });
        }
    }
    for sheet in sheets(project)? {
        // The fold comes first: text across it is told of as that, not as text the trim may shave.
        let mut zones: Vec<Zone> = Vec::new();
        if let Some(spine) = spine_of(&sheet, project).filter(|spine| spine.half > 0.0) {
            zones.push(Zone { area: "the spine of the spread", band: (spine.at - spine.half, 0.0, 2.0 * spine.half, sheet.height), kept: None });
        }
        for at in &sheet.pages {
            let Some(page) = project.page(&at.page) else { continue };
            if page.safe > 0.0 {
                zones.push(Zone {
                    area: "the band a guillotine may shave",
                    band: (at.x, at.y, page.width, page.height),
                    kept: Some((at.x + page.safe, at.y + page.safe, (page.width - 2.0 * page.safe).max(0.0), (page.height - 2.0 * page.safe).max(0.0))),
                });
            }
        }
        for at in &sheet.pages {
            let Some(page) = project.page(&at.page) else { continue };
            let page_box = (at.x, at.y, page.width, page.height);
            let shown = project.shown(&page.id);
            let grid = page.grid.as_ref();
            let size = (page.width, page.height);
            let mut covers = false;
            walk(&shown, Place::shift(at.x, at.y), grid, size, &mut |object, there, frame| {
                if !object.visible {
                    return;
                }
                covers |= covers_page(object, there, frame, bitmaps, page_box);
                for kind in look(object, there, frame, bitmaps, &project.styles, target_ppi, &zones) {
                    preflight.issues.push(Issue { sheet: sheet.id.clone(), object: object.id.clone(), kind });
                }
            });
            if covers && page.bleed <= 0.0 {
                preflight.issues.push(Issue { sheet: sheet.id.clone(), object: String::new(), kind: IssueKind::BleedMissing });
            }
            for id in overflowing(project, bitmaps, &shown, grid, size, &page.id)? {
                preflight.issues.push(Issue { sheet: sheet.id.clone(), object: id, kind: IssueKind::TextOverflow });
            }
        }
        if let Some(spread) = project.spread(&sheet.id) {
            let (grid, size) = project.grid_of(&spread.id);
            let shown = project.shown(&spread.id);
            walk(&shown, Place::shift(sheet.bleed, sheet.bleed), grid, size, &mut |object, there, frame| {
                if !object.visible {
                    return;
                }
                for kind in look(object, there, frame, bitmaps, &project.styles, target_ppi, &zones) {
                    preflight.issues.push(Issue { sheet: sheet.id.clone(), object: object.id.clone(), kind });
                }
            });
            let page = sheet.pages.first().map(|at| at.page.as_str()).unwrap_or("");
            for id in overflowing(project, bitmaps, &shown, grid, size, page)? {
                preflight.issues.push(Issue { sheet: sheet.id.clone(), object: id, kind: IssueKind::TextOverflow });
            }
        }
    }
    Ok(preflight)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::model::{Fit, Page, Picture, TextContent};

    /// A 300 × 300 pixel image, as an asset.
    fn bitmaps() -> Bitmaps {
        let mut bitmaps = Bitmaps::default();
        bitmaps.insert("photo", crate::hybrid::asset::Bitmap::new(300, 300));
        bitmaps
    }

    fn image(id: &str, width: f64, height: f64) -> Object {
        Object::new(id, Content::Image(Picture { asset: "photo".into(), fit: Fit::Stretch })).at(10.0, 10.0, width, height)
    }

    fn text(id: &str, what: &str) -> Object {
        Object::new(id, Content::Text(TextContent { text: what.into(), ..Default::default() })).at(0.0, 0.0, 150.0, 20.0)
    }

    fn kinds(report: &Preflight) -> Vec<String> {
        report.issues.iter().map(|issue| issue.kind.to_string()).collect()
    }

    #[test]
    fn a_small_image_at_a_large_size_is_found_and_a_large_one_is_not() {
        let mut project = Project::new("Book");
        project.pages.push(Page::new("p1", 200.0, 200.0));
        // 300 px over 100 pt (1.39 in) is 216 ppi; over 50 pt it is 432.
        project.pages[0].objects.push(image("big", 100.0, 100.0));
        project.pages[0].objects.push(image("fine", 50.0, 50.0));
        let report = check(&project, &bitmaps(), 300.0).unwrap();
        assert_eq!(report.len(), 1);
        assert_eq!(report.issues[0].object, "big");
        assert!(matches!(report.issues[0].kind, IssueKind::LowResolution { effective_ppi, target_ppi } if (effective_ppi - 216.0).abs() < 1.0 && target_ppi == 300.0));
        assert!(report.to_string().contains("p1 big: 216 ppi"));
    }

    #[test]
    fn the_scale_of_an_object_counts() {
        let mut project = Project::new("Book");
        project.pages.push(Page::new("p1", 200.0, 200.0));
        let mut it = image("zoomed", 100.0, 100.0);
        it.transform.scale_x = 2.0;
        it.transform.scale_y = 2.0;
        project.pages[0].objects.push(it);
        // Drawn at twice its frame: 300 px over 200 pt is 108 ppi, under a target of 150.
        let report = check(&project, &bitmaps(), 150.0).unwrap();
        assert!(matches!(report.issues[0].kind, IssueKind::LowResolution { effective_ppi, .. } if (effective_ppi - 108.0).abs() < 1.0));

        // The same inside a group drawn at twice its size.
        let mut project = Project::new("Book");
        project.pages.push(Page::new("p1", 200.0, 200.0));
        let mut group = Object::new(
            "box",
            Content::Group(super::super::model::GroupContent { children: vec![image("small", 100.0, 100.0)], ..Default::default() }),
        )
        .at(0.0, 0.0, 100.0, 100.0);
        group.transform.scale_x = 2.0;
        group.transform.scale_y = 2.0;
        project.pages[0].objects.push(group);
        let report = check(&project, &bitmaps(), 150.0).unwrap();
        assert!(matches!(&report.issues[..], [Issue { kind: IssueKind::LowResolution { effective_ppi, .. }, .. }] if (effective_ppi - 108.0).abs() < 1.0), "{report}");
    }

    #[test]
    fn a_missing_asset_and_a_full_page_without_bleed_are_found() {
        let mut project = Project::new("Book");
        project.pages.push(Page::new("p1", 200.0, 200.0));
        project.pages[0].objects.push(Object::new("gone", Content::Image(Picture { asset: "nope".into(), fit: Fit::Fill })).at(0.0, 0.0, 200.0, 200.0));
        let report = check(&project, &bitmaps(), 300.0).unwrap();
        assert_eq!(report.issues.len(), 2);
        assert!(matches!(report.issues[0].kind, IssueKind::MissingAsset));
        assert!(matches!(report.issues[1].kind, IssueKind::BleedMissing));
        assert!(report.to_string().contains("p1: an image covers a page that has no bleed"));

        // The same page with a bleed is nothing to warn about.
        project.pages[0].bleed = 3.0;
        project.pages[0].objects[0].content = Content::Image(Picture { asset: "photo".into(), fit: Fit::Fill });
        project.pages[0].objects[0].id = "photo".into();
        assert!(check(&project, &bitmaps(), 100.0).unwrap().is_empty());

        // An image that leaves a strip of paper uncovered does not ask for a bleed.
        project.pages[0].bleed = 0.0;
        project.pages[0].objects[0].content = Content::Image(Picture { asset: "photo".into(), fit: Fit::Fit });
        project.pages[0].objects[0].height = 100.0;
        assert!(check(&project, &bitmaps(), 100.0).unwrap().is_empty(), "{:?}", kinds(&check(&project, &bitmaps(), 100.0).unwrap()));
    }

    #[test]
    fn text_that_does_not_fit_is_found_inside_groups_too() {
        let mut project = Project::new("Book");
        project.pages.push(Page::new("p1", 200.0, 200.0));
        project.pages[0].objects.push(Object::new("box", Content::Group(super::super::model::GroupContent { children: vec![text("caption", "A caption much too long for a frame five points tall").at(0.0, 0.0, 40.0, 5.0)], ..Default::default() })));
        let report = check(&project, &Bitmaps::default(), 300.0).unwrap();
        assert_eq!(report.issues.len(), 1);
        assert_eq!((report.issues[0].object.as_str(), &report.issues[0].kind), ("caption", &IssueKind::TextOverflow));


        // A frame it goes on into is its own one finding, wherever the text ends.
        let mut project = Project::new("Book");
        project.pages.push(Page::new("p1", 200.0, 200.0));
        let mut first = text("first", "Line one\nLine two\nLine three\nLine four").at(0.0, 0.0, 100.0, 30.0);
        if let Content::Text(content) = &mut first.content {
            content.next = Some("second".into());
        }
        project.pages[0].objects.push(first);
        project.pages[0].objects.push(text("second", "").at(0.0, 40.0, 100.0, 30.0));
        // Four lines are two and two: nothing to warn about.
        let report = check(&project, &Bitmaps::default(), 300.0).unwrap();
        assert!(report.is_empty(), "{report}");
        // A fifth line is left over, and it is the frame the text starts in that is named.
        if let Content::Text(content) = &mut project.pages[0].objects[0].content {
            content.text.push_str("\nLine five");
        }
        let report = check(&project, &Bitmaps::default(), 300.0).unwrap();
        assert_eq!(kinds(&report), ["text does not fit its frame"]);
        assert_eq!(report.issues[0].object, "first");
    }

    #[test]
    fn text_where_the_trim_may_cut_it_is_found() {
        let mut project = Project::new("Book");
        let mut page = Page::new("p1", 200.0, 200.0);
        page.safe = 10.0;
        page.objects.push(text("edge", "Caption").at(2.0, 50.0, 40.0, 20.0));
        page.objects.push(text("fine", "Caption").at(12.0, 50.0, 40.0, 20.0));
        project.pages.push(page);
        let report = check(&project, &Bitmaps::default(), 300.0).unwrap();
        assert_eq!(report.issues.len(), 1);
        assert_eq!(report.issues[0].object, "edge");
        assert!(report.to_string().contains("p1 edge: text sits in the band a guillotine may shave"));

        // Inside a group that sits near the edge, counted from the page.
        let mut project = Project::new("Book");
        let mut page = Page::new("p1", 200.0, 200.0);
        page.safe = 10.0;
        page.objects.push(Object::new("box", Content::Group(super::super::model::GroupContent { children: vec![text("edge", "Caption").at(0.0, 0.0, 40.0, 20.0)], ..Default::default() })).at(1.0, 50.0, 50.0, 20.0));
        project.pages.push(page);
        assert_eq!(check(&project, &Bitmaps::default(), 300.0).unwrap().issues[0].object, "edge");
    }

    #[test]
    fn text_across_the_spine_is_found() {
        let mut project = Project::new("Book");
        project.pages.push(Page::new("p1", 200.0, 200.0));
        project.pages.push(Page::new("p2", 200.0, 200.0));
        project.spreads.push(super::super::model::Spread {
            id: "s1".into(),
            pages: vec!["p1".into(), "p2".into()],
            spine: 12.0,
            objects: vec![text("over", "Across").at(185.0, 40.0, 40.0, 20.0), text("clear", "Clear").at(20.0, 40.0, 40.0, 20.0)],
            ..Default::default()
        });
        let report = check(&project, &Bitmaps::default(), 300.0).unwrap();
        assert_eq!(report.issues.len(), 1);
        assert_eq!((report.issues[0].sheet.as_str(), report.issues[0].object.as_str()), ("s1", "over"));
        assert!(report.to_string().contains("text sits in the spine of the spread"));
    }

    #[test]
    fn a_character_the_fonts_cannot_draw_is_named() {
        let mut project = Project::new("Book");
        let mut page = Page::new("p1", 200.0, 200.0);
        page.objects.push(text("cjk", "Привет 中文 и снова"));
        page.objects.push(text("fine", "Привет, мир!"));
        project.pages.push(page);
        let report = check(&project, &Bitmaps::default(), 300.0).unwrap();
        let found: Vec<_> = report.issues.iter().filter_map(|issue| match &issue.kind {
            IssueKind::MissingGlyphs { text } => Some((issue.object.as_str(), text.as_str())),
            _ => None,
        }).collect();
        assert_eq!(found, [("cjk", "中文")]);
    }

    #[test]
    fn transparency_and_a_foreign_profile_are_told_of() {
        let mut project = Project::new("Book");
        project.pages.push(Page::new("p1", 200.0, 200.0));
        let mut faint = image("faint", 50.0, 50.0);
        faint.opacity = 0.5;
        project.pages[0].objects.push(faint);
        let mut paper = image("paper", 50.0, 50.0).at(100.0, 10.0, 50.0, 50.0);
        paper.texture = Some(Texture::default());
        project.pages[0].objects.push(paper);
        project.pages[0].objects.push(image("solid", 50.0, 50.0).at(10.0, 100.0, 50.0, 50.0));
        let report = check(&project, &bitmaps(), 100.0).unwrap();
        assert_eq!(kinds(&report), ["is drawn partly transparent: the PDF keeps transparency", "has a texture over it: the PDF keeps transparency"]);

        project.assets.push(super::super::model::Asset { id: "wide".into(), profile: Some("Adobe RGB (1998)".into()), ..Default::default() });
        project.assets.push(super::super::model::Asset { id: "plain".into(), profile: Some("sRGB IEC61966-2.1".into()), ..Default::default() });
        let report = check(&project, &bitmaps(), 100.0).unwrap();
        // The assets are looked at first.
        assert_eq!(report.issues[0].object, "wide");
        assert!(report.to_string().contains("wide: is in the colour profile \"Adobe RGB (1998)\""));
    }

    #[test]
    fn a_mask_or_a_texture_that_is_not_there_is_a_missing_asset() {
        let mut project = Project::new("Book");
        project.pages.push(Page::new("p1", 200.0, 200.0));
        let mut masked = image("masked", 50.0, 50.0);
        masked.mask = Some(Mask::Asset("nope".into()));
        project.pages[0].objects.push(masked);
        let mut textured = image("textured", 50.0, 50.0).at(100.0, 10.0, 50.0, 50.0);
        textured.texture = Some(Texture { source: TextureSource::Asset("gone".into()), ..Texture::default() });
        project.pages[0].objects.push(textured);
        let report = check(&project, &bitmaps(), 100.0).unwrap();
        assert_eq!(
            kinds(&report),
            [
                "names an asset the project does not have",
                "is masked by pixels: the PDF keeps transparency",
                "names an asset the project does not have",
                "has a texture over it: the PDF keeps transparency",
            ]
        );
        assert_eq!(report.issues.iter().map(|issue| issue.object.as_str()).collect::<Vec<_>>(), ["masked", "masked", "textured", "textured"]);

    }
}
