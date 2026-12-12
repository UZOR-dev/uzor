//! A layout plan made from a reference picture: where the pictures go and
//! where the text, so that a document built from it has what the reference
//! has — a subject where the eye is drawn, the text where it is quiet, the
//! shadows falling the way the light does.
//!
//! A plan is JSON, and can be written and changed by hand before anything is
//! built from it:
//!
//! ```json
//! { "name": "collage", "width": 595.28, "height": 841.89, "bleed": 8.5, "margin": 42.5,
//!   "grid": { "columns": 12, "rows": 12 }, "styles": { "title": { "size": 28 } },
//!   "light": [ { "color": "#00000033", "x": -3.0, "y": -3.0, "blur": 6 } ],
//!   "slots": [ { "id": "subject", "tags": ["subject"], "x": 60, "y": 120, "width": 300, "height": 400,
//!                "rotation": -4, "holds": "image", "asset": "portrait-cut" } ] }
//! ```

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::analyse::Analysis;
use super::error::Error;
use super::model::{Content, Fit, Frame, Grid, Object, Page, Picture, Project, Shadow, Style, TextContent, TextStyle, mm};

/// Where a picture stands when the reference does not say: the place of a
/// subject first, then the places of those after it.
const STANDING: [(f64, f64); 6] = [(0.5, 0.42), (0.28, 0.74), (0.72, 0.76), (0.2, 0.2), (0.8, 0.2), (0.5, 0.88)];

/// What a slot holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "holds", rename_all = "snake_case")]
pub enum Holds {
    /// An image of the project, kept in proportion.
    Image { asset: String },
    /// Text, in the style of the slot's `id`: `title`, `caption`.
    Text { text: String },
}

/// One thing to put on the page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    pub id: String,
    /// For an agent to find it by: `subject`, `photo`, `title`, `caption`.
    pub tags: Vec<String>,
    /// In points, from the top left corner of the page.
    #[serde(flatten)]
    pub frame: Frame,
    /// Clockwise, in degrees.
    #[serde(default)]
    pub rotation: f64,
    #[serde(flatten)]
    pub holds: Holds,
}

/// A plan: a page, and what goes on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub name: String,
    /// The trim size, in points.
    pub width: f64,
    pub height: f64,
    /// On every side, in points.
    pub bleed: f64,
    /// On every side of the trim box, in points.
    pub margin: f64,
    #[serde(default)]
    pub grid: Grid,
    /// The named styles the text slots are set in.
    #[serde(default)]
    pub styles: BTreeMap<String, Style>,
    /// The light of the document: what the pictures cast.
    #[serde(default)]
    pub light: Vec<Shadow>,
    pub slots: Vec<Slot>,
}

impl Plan {
    pub fn to_json(&self) -> Result<String, Error> {
        serde_json::to_string_pretty(self).map_err(|why| Error::Project(format!("the plan could not be written as JSON: {why}")))
    }

    pub fn from_json(json: &str) -> Result<Self, Error> {
        serde_json::from_str(json).map_err(|why| Error::Project(format!("the plan could not be read: {why}")))
    }

    /// The page of the plan with nothing on it yet: its size, its bleed, its
    /// grid, its styles and its light. The caller puts it in a project.
    pub fn page(&self) -> Page {
        let mut page = Page::new(self.name.clone(), self.width, self.height);
        page.bleed = self.bleed;
        page.safe = self.bleed;
        page.grid = Some(Grid { margin: self.margin, ..self.grid });
        page
    }

    /// Puts the plan's page into `into`, with every slot on it that can be:
    /// a text slot always; an image slot when `assets` asks for its asset. A
    /// slot not asked for is left for later, and a picture the project does
    /// not have is refused. The document's styles and light become the plan's.
    pub fn build(&self, into: &mut Project, assets: &[&str]) -> Result<(), Error> {
        // Refused leaves the document as it was.
        let (was_styles, was_light) = (into.styles.clone(), into.light.clone());
        into.styles.extend(self.styles.clone());
        into.light = self.light.clone();
        let mut page = self.page();
        for slot in &self.slots {
            let mut lit = false;
            // The frame is the plan's: an image keeps its own proportions inside it.
            let content = match &slot.holds {
                Holds::Text { text } => Content::Text(TextContent {
                    text: text.clone(),
                    style: self.styles.get(&slot.id).map_or_else(TextStyle::default, |style| style.over(&TextStyle::default())),
                    ..Default::default()
                }),
                Holds::Image { asset } => {
                    if !assets.contains(&asset.as_str()) {
                        continue;
                    }
                    lit = true;
                    Content::Image(Picture { asset: asset.clone(), fit: Fit::Fit })
                }
            };
            let mut object = Object::new(slot.id.clone(), content);
            object.tags = slot.tags.clone();
            object.lit = lit;
            object.place(slot.frame);
            object.transform.rotation = slot.rotation;
            page.objects.push(object);
        }
        into.pages.push(page);
        if let Err(why) = into.validate() {
            into.pages.pop();
            into.styles = was_styles;
            into.light = was_light;
            return Err(why);
        }
        Ok(())
    }
}

/// The frame that has its centre at (`x`, `y`) of a `width` × `height` page, and is `wide` points wide and `tall` points tall, kept `inside` the margins.
fn centred(x: f64, y: f64, wide: f64, tall: f64, size: (f64, f64), inside: f64) -> Frame {
    let left = (x * size.0 - wide / 2.0).clamp(inside, (size.0 - inside - wide).max(inside));
    let top = (y * size.1 - tall / 2.0).clamp(inside, (size.1 - inside - tall).max(inside));
    Frame::new(left, top, wide, tall)
}

/// Whether the two frames share any point.
fn meet(a: &Frame, b: &Frame) -> bool {
    a.x < b.x + b.width && a.x + a.width > b.x && a.y < b.y + b.height && a.y + a.height > b.y
}

/// The colour of the reference that stands most against `zone`'s: for text on it.
fn against(reference: &Analysis, zone: [u8; 3]) -> String {
    let lightness = |color: [u8; 3]| (0.2126 * f64::from(color[0]) + 0.7152 * f64::from(color[1]) + 0.0722 * f64::from(color[2])) / 255.0;
    let of = lightness(zone);
    reference
        .palette
        .iter()
        .map(|(color, _)| (color, (lightness(*color) - of).abs()))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or_else(|| "#1a1a1a".to_owned(), |(color, _)| format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]))
}

/// The shadow the reference's light casts: opposite to where it comes from, soft.
pub fn shadow_of(light: (f64, f64)) -> Shadow {
    if light == (0.0, 0.0) { Shadow::soft("#00000030", 0.0, 3.0, 4.0) } else { Shadow::soft("#00000030", -light.0 * 6.0, -light.1 * 6.0, 6.0) }
}

/// A collage on one A4 page from what `reference` holds: each of `photos` —
/// (`asset`, `width` in pixels, `height` in pixels) — stands where the eye is
/// drawn, the first and largest of them first; where that meets a picture
/// already standing, in the next of the places a picture takes when nothing
/// says otherwise. A title goes where it is quietest and no picture is; a
/// caption goes under the first picture. The shadows fall the way the
/// reference's light does. A reference with nothing to see gets the pictures
/// and no text.
pub fn collage(reference: &Analysis, photos: &[(String, u32, u32)]) -> Plan {
    let (width, height) = (mm(210.0), mm(297.0));
    let margin = mm(15.0);
    let mut plan = Plan {
        name: "collage".into(),
        width,
        height,
        bleed: mm(3.0),
        margin,
        grid: Grid::default(),
        styles: BTreeMap::new(),
        light: vec![shadow_of(reference.light)],
        slots: Vec::new(),
    };
    let inside = margin + mm(4.0);
    let mut frames: Vec<Frame> = Vec::new();
    for (index, (asset, px_width, px_height)) in photos.iter().enumerate() {
        let wide = if index == 0 { width * 0.46 } else { width * 0.30 * 0.8_f64.powi(index as i32 - 1) };
        let tall = if *px_width > 0 && *px_height > 0 { wide * f64::from(*px_height) / f64::from(*px_width) } else { wide };
        // Taller than the page has room for: it is cut down to what there is.
        let tall = tall.min(height - 2.0 * inside);
        let standing = |place: (f64, f64)| centred(place.0, place.1, wide, tall, (width, height), inside);
        // Where the eye is drawn when it is drawn anywhere; then the other places a picture stands.
        let wanted = reference.focal.get(index).copied().unwrap_or(STANDING[index % STANDING.len()]);
        let frame = [wanted]
            .into_iter()
            .chain(STANDING.iter().copied().skip(index % STANDING.len()))
            .map(standing)
            .find(|frame| frames.iter().all(|taken| !meet(frame, taken)))
            .unwrap_or_else(|| standing(wanted));
        plan.slots.push(Slot {
            id: if index == 0 { "subject".into() } else { format!("photo-{index}") },
            tags: vec![if index == 0 { "subject".into() } else { "photo".into() }],
            frame,
            rotation: 0.0,
            holds: Holds::Image { asset: asset.clone() },
        });
        frames.push(frame);
    }
    // Nothing to see: nothing for text to stand by.
    if reference.focal.is_empty() {
        return plan;
    }
    // The title: in the first zone that is quiet and that no picture is in.
    let zone = (0..reference.zones.len())
        .filter(|zone| reference.zones[*zone].busy < 0.2)
        .map(|zone| (zone, reference.place_of(zone)))
        .find(|(_, place)| {
            let frame = Frame::new(place.0 * width, place.1 * height, place.2 * width, place.3 * height);
            frames.iter().all(|taken| !meet(&frame, taken))
        })
        .map(|(zone, place)| {
            let frame = Frame::new(place.0 * width + mm(2.0), place.1 * height + mm(2.0), place.2 * width - mm(4.0), place.3 * height - mm(4.0));
            (zone, frame)
        });
    if let Some((zone, frame)) = zone {
        plan.styles.insert("title".into(), Style { size: Some(28.0), color: Some(against(reference, reference.zones[zone].color)), ..Style::default() });
        plan.slots.push(Slot { id: "title".into(), tags: vec!["title".into()], frame, rotation: 0.0, holds: Holds::Text { text: String::new() } });
    }
    // The caption: under the first picture, above it when there is no room below.
    if let Some(first) = frames.first() {
        let tall = 14.0;
        let below = first.y + first.height + mm(3.0);
        let top = if below + tall <= height - margin { below } else { (first.y - mm(3.0) - tall).max(margin) };
        plan.styles.insert("caption".into(), Style { size: Some(9.0), color: Some("#6b6b6b".into()), ..Style::default() });
        plan.slots.push(Slot { id: "caption".into(), tags: vec!["caption".into()], frame: Frame::new(first.x, top, first.width.min(width - 2.0 * margin), tall), rotation: 0.0, holds: Holds::Text { text: String::new() } });
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::analyse;
    use crate::hybrid::model::Asset;

    /// The reference of the tests: the collage picture of `analyse`'s tests, read.
    fn reference() -> Analysis {
        let mut bitmap = crate::hybrid::asset::Bitmap::new(90, 60);
        for (at, px) in bitmap.rgba.chunks_exact_mut(4).enumerate() {
            let (x, y) = (at as u32 % 90, at as u32 / 90);
            px.copy_from_slice(&if x < 30 {
                if (14..20).contains(&x) && (26..32).contains(&y) { [40, 5, 5, 255] } else { [220, 40, 30, 255] }
            } else if x < 60 {
                if (x + y) % 2 == 0 { [110, 110, 110, 255] } else { [140, 140, 140, 255] }
            } else {
                [100, 120, 170, 255]
            });
        }
        analyse::analyse(&bitmap)
    }

    #[test]
    fn a_collage_puts_the_subject_where_the_eye_goes_and_the_title_where_it_is_quiet() {
        let plan = collage(&reference(), &[("portrait".into(), 1200, 1600), ("second".into(), 800, 600)]);
        assert_eq!(plan.slots.len(), 4);
        let (subject, photo, title, caption) = (&plan.slots[0], &plan.slots[1], &plan.slots[2], &plan.slots[3]);
        assert_eq!((subject.id.as_str(), subject.tags.clone()), ("subject", vec!["subject".to_owned()]));
        // Over where the dot is — its frame takes the eye's place in — in proportion, and whole inside the margins.
        let (x, y, wide, tall) = (subject.frame.x, subject.frame.y, subject.frame.width, subject.frame.height);
        assert!(x <= 0.19 * plan.width && x + wide >= 0.19 * plan.width && y <= 0.48 * plan.height && y + tall >= 0.48 * plan.height, "{subject:?}");
        assert!((wide / tall - 0.75).abs() < 0.01);
        for slot in plan.slots.iter().filter(|slot| matches!(slot.holds, Holds::Image { .. })) {
            let (x, y, wide, tall) = (slot.frame.x, slot.frame.y, slot.frame.width, slot.frame.height);
            assert!(x >= plan.margin && y >= plan.margin && x + wide <= plan.width - plan.margin && y + tall <= plan.height - plan.margin, "{slot:?}");
        }
        // The second picture is smaller than the subject, and stands on none of it.
        assert!(photo.frame.width < subject.frame.width, "{photo:?}");
        assert!(!meet(&subject.frame, &photo.frame), "{subject:?} {photo:?}");
        // The title stands in the blue field, the quietest zone no picture is in, in a colour that stands against it.
        assert_eq!(title.id, "title");
        assert!(title.frame.x > plan.width * 0.66, "{title:?}");
        assert_eq!(plan.styles["title"].color.as_deref(), Some("#dc281e"));
        assert_eq!(plan.styles["title"].size, Some(28.0));
        // The caption goes under the subject, as wide as it is.
        assert_eq!((caption.id.as_str(), caption.frame.x, caption.frame.width), ("caption", subject.frame.x, subject.frame.width));
        assert!(caption.frame.y > subject.frame.y + subject.frame.height);
        // The reference is lit from the right: what casts a shadow casts it to the left, soft.
        assert!((plan.light[0].x + 6.0).abs() < 1e-3 && plan.light[0].y.abs() < 0.05 && plan.light[0].blur == 6.0, "{:?}", plan.light[0]);
    }

    #[test]
    fn a_plan_round_trips_and_builds_a_document() {
        let plan = collage(&reference(), &[("portrait".into(), 1200, 1600), ("second".into(), 800, 600)]);
        let read = Plan::from_json(&plan.to_json().unwrap()).unwrap();
        assert_eq!(read, plan);
        // A project that has the pictures takes the page whole.
        let mut project = Project::new("Mine");
        for (id, width, height) in [("portrait", 1200, 1600), ("second", 800, 600)] {
            project.assets.push(Asset { id: id.into(), sha256: "00".into(), width, height, ..Default::default() });
        }
        plan.build(&mut project, &["portrait", "second"]).unwrap();
        assert_eq!(project.pages.len(), 1);
        let page = &project.pages[0];
        assert_eq!((page.id.as_str(), page.width, page.grid.as_ref().unwrap().columns, project.styles.len()), ("collage", mm(210.0), 12, 2));
        let ids: Vec<&str> = page.objects.iter().map(|object| object.id.as_str()).collect();
        assert_eq!(ids, ["subject", "photo-1", "title", "caption"]);
        let subject = &page.objects[0];
        assert!(matches!(&subject.content, Content::Image(Picture { asset, fit: Fit::Fit }) if asset == "portrait"));
        assert!(subject.lit && subject.tags == ["subject"]);
        let title = &page.objects[2];
        assert!(matches!(&title.content, Content::Text(text) if text.style.size == 28.0));
        assert!(!title.lit);
        // A picture not asked for waits, and leaves a document that holds together.
        let mut waiting = project.clone();
        waiting.pages.clear();
        plan.build(&mut waiting, &[]).unwrap();
        assert_eq!(waiting.pages[0].objects.iter().map(|object| object.id.as_str()).collect::<Vec<_>>(), ["title", "caption"]);
        // A picture the project does not have is refused.
        let mut bare = Project::new("Bare");
        assert!(plan.build(&mut bare, &["portrait"]).is_err());
        assert!(bare.pages.is_empty() && bare.styles.is_empty());
        assert!(Plan::from_json("{}").unwrap_err().to_string().starts_with("project: the plan could not be read: missing field `name`"));
    }

    #[test]
    fn a_reference_with_nothing_to_see_still_makes_a_plan() {
        let mut blank = crate::hybrid::asset::Bitmap::new(20, 20);
        for px in blank.rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[200, 200, 200, 255]);
        }
        let plan = collage(&analyse::analyse(&blank), &[("one".into(), 0, 0), ("two".into(), 100, 0), ("three".into(), 10, 10), ("four".into(), 10, 10)]);
        // Four pictures, standing where a subject stands when nothing says otherwise, and no text: nothing is quiet by contrast with anything, and nothing to stand a caption by.
        assert_eq!(plan.slots.len(), 4);
        assert_eq!(plan.slots[3].id, "photo-3");
        assert!(plan.slots.iter().all(|slot| matches!(slot.holds, Holds::Image { .. })));
        let first = &plan.slots[0];
        assert!((first.frame.x + first.frame.width / 2.0 - plan.width * 0.5).abs() < 1.0, "{first:?}");
        // The shadows still fall a little, from no side in particular.
        assert_eq!(plan.light, [Shadow::soft("#00000030", 0.0, 3.0, 4.0)]);
        let (under, aside) = (shadow_of((0.0, -1.0)), shadow_of((-0.8, -0.6)));
        assert!((under.x - 0.0).abs() < 1e-9 && (under.y - 6.0).abs() < 1e-9 && under.blur == 6.0);
        assert!((aside.x - 4.8).abs() < 1e-9 && (aside.y - 3.6).abs() < 1e-9, "{aside:?}");
    }
}
