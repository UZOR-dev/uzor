//! What is wrong with a document before it goes to print.

use std::fmt;

use uzor_text::CosmicShaper;

use super::asset::Bitmaps;
use super::error::Error;
use super::model::{Content, Object, Page, Project, sheets};
use super::paint::{placed, text_overflows};

/// The resolution a print shop usually asks for, in pixels per inch.
pub const TARGET_PPI: f64 = 300.0;

/// One thing wrong, or about to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IssueKind {
    /// An object names an asset the project does not have.
    MissingAsset,
    /// Text is taller than its frame.
    TextOverflow,
    /// An image has fewer pixels than the target at the size it is placed:
    /// what it has, and what was asked.
    LowResolution { effective_ppi: f64, target_ppi: f64 },
    /// An image covers a page that has no bleed: the trim will not land
    /// where the paper ends.
    BleedMissing,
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
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    /// The sheet the object is on: a page id, or a spread id.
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
            if !issue.object.is_empty() {
                write!(f, "{} {}: {}", issue.sheet, issue.object, issue.kind)?;
            } else {
                write!(f, "{}: {}", issue.sheet, issue.kind)?;
            }
            writeln!(f)?;
        }
        Ok(())
    }
}

fn visit<'a>(objects: &'a [Object], each: &mut dyn FnMut(&'a Object)) {
    for object in objects {
        each(object);
        if let Content::Group(group) = &object.content {
            visit(&group.children, each);
        }
    }
}

/// The pixels of an image per inch once it is placed: its own size against the
/// size it is drawn at, the object's scale included.
fn effective_ppi(object: &Object, width_px: u32, drawn_pt: (f64, f64)) -> f64 {
    let scale = object.transform.scale_x.abs().min(object.transform.scale_y.abs()).max(1.0e-9);
    let inches = (drawn_pt.0.min(drawn_pt.1) * scale / 72.0).max(1.0e-9);
    width_px as f64 / inches
}

fn note(issues: &mut Vec<Issue>, sheet: &str, object: &Object, kind: IssueKind) {
    issues.push(Issue { sheet: sheet.to_owned(), object: object.id.clone(), kind });
}

/// Looks for what the painter would only report on the way past: text that
/// does not fit, missing assets, images too small for their size, and images
/// that cover a page with no bleed.
pub fn check(project: &Project, bitmaps: &Bitmaps, target_ppi: f64) -> Result<Preflight, Error> {
    let shaper = CosmicShaper::headless();
    let target_ppi = if target_ppi.is_finite() && target_ppi > 0.0 { target_ppi } else { TARGET_PPI };
    let mut preflight = Preflight::default();
    for sheet in sheets(project)? {
        for at in &sheet.pages {
            let Some(page) = project.page(&at.page) else { continue };
            let mut covers = false;
            visit(&page.objects, &mut |object| {
                look(object, bitmaps, &shaper, target_ppi, sheet.id.as_str(), &mut |sheet, object, kind| {
                    note(&mut preflight.issues, sheet, object, kind)
                });
                covers |= covers_page(object, page);
            });
            if covers && page.bleed <= 0.0 {
                preflight.issues.push(Issue { sheet: sheet.id.clone(), object: String::new(), kind: IssueKind::BleedMissing });
            }
        }
        if let Some(spread) = project.spread(&sheet.id) {
            visit(&spread.objects, &mut |object| {
                look(object, bitmaps, &shaper, target_ppi, sheet.id.as_str(), &mut |sheet, object, kind| {
                    note(&mut preflight.issues, sheet, object, kind)
                })
            });
        }
    }
    Ok(preflight)
}

fn look(
    object: &Object,
    bitmaps: &Bitmaps,
    shaper: &CosmicShaper<'_>,
    target_ppi: f64,
    sheet: &str,
    issues: &mut dyn FnMut(&str, &Object, IssueKind),
) {
    match &object.content {
        Content::Image(picture) => match bitmaps.get(&picture.asset) {
            None => issues(sheet, object, IssueKind::MissingAsset),
            Some(bitmap) => {
                let (_, _, dw, dh) = placed(picture.fit, bitmap, object.width, object.height);
                let ppi = effective_ppi(object, bitmap.width, (dw, dh));
                if ppi < target_ppi {
                    issues(sheet, object, IssueKind::LowResolution { effective_ppi: ppi, target_ppi });
                }
            }
        },
        Content::Text(text) => {
            if text_overflows(shaper, object, text) {
                issues(sheet, object, IssueKind::TextOverflow);
            }
        }
        _ => {}
    }
}

/// Whether an unturned image sits over the whole trim box of a page.
fn covers_page(object: &Object, page: &Page) -> bool {
    matches!(object.content, Content::Image(_))
        && object.visible
        && object.transform.rotation == 0.0
        && object.x <= 0.0
        && object.y <= 0.0
        && object.x + object.width * object.transform.scale_x.abs() >= page.width
        && object.y + object.height * object.transform.scale_y.abs() >= page.height
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::model::{Fit, Picture, TextContent, TextStyle};

    /// A 300 × 300 pixel image, as an asset.
    fn bitmaps() -> Bitmaps {
        let mut bitmaps = Bitmaps::default();
        bitmaps.insert("photo", crate::hybrid::asset::Bitmap::new(300, 300));
        bitmaps
    }

    fn image(id: &str, width: f64, height: f64) -> Object {
        Object::new(id, Content::Image(Picture { asset: "photo".into(), fit: Fit::Stretch })).at(10.0, 10.0, width, height)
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
    }

    #[test]
    fn text_that_does_not_fit_is_found_inside_groups_too() {
        let mut project = Project::new("Book");
        project.pages.push(Page::new("p1", 200.0, 200.0));
        let text = Object::new("caption", Content::Text(TextContent { text: "A caption much too long for a frame five points tall".into(), style: TextStyle::default() }))
            .at(0.0, 0.0, 40.0, 5.0);
        project.pages[0].objects.push(Object::new("box", Content::Group(crate::hybrid::model::GroupContent { children: vec![text] })));
        let report = check(&project, &Bitmaps::default(), 300.0).unwrap();
        assert_eq!(report.issues.len(), 1);
        assert_eq!((report.issues[0].object.as_str(), report.issues[0].kind), ("caption", IssueKind::TextOverflow));
    }
}
