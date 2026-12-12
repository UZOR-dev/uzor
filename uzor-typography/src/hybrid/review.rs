//! Setting what was made beside what it was meant to look like: the one
//! rendered, the other the reference, both read the same way ([`Analysis`]),
//! and the difference said in words — and, where it is a matter of where
//! things stand, as changes that move the document toward the reference.

use std::fmt;

use super::analyse::{self, Analysis, light_words};
use super::asset::Bitmap;
use super::model::{Content, Frame, Project};
use super::patch::Change;
use super::plan::shadow_of;

/// What counts as far off.
const FAR: f64 = 0.8;

const ZONES: [&str; 9] = ["top left", "top", "top right", "left", "middle", "right", "bottom left", "bottom", "bottom right"];

/// How the render stands beside the reference. Each measure is 0 to 1, and 1
/// is the same.
#[derive(Clone, Debug, PartialEq)]
pub struct Review {
    /// For each colour of the reference, how near the render's nearest one
    /// is, weighed by its share: one half the range away or further has
    /// nothing near it.
    pub palette: f64,
    /// Zone for zone, how near the render is as busy.
    pub zones: f64,
    /// How near the render draws the eye to where the reference does.
    pub focal: f64,
    /// How near the render is lit the way the reference is.
    pub light: f64,
    /// How near the render's lightness is.
    pub tone: f64,
    /// The mean of the five.
    pub score: f64,
    /// What is far off, the worst first. Empty when nothing is.
    pub notes: Vec<String>,
}

impl fmt::Display for Review {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "score {:.2}: colours {:.2}, busyness {:.2}, eye {:.2}, light {:.2}, lightness {:.2}", self.score, self.palette, self.zones, self.focal, self.light, self.tone)?;
        for note in &self.notes {
            writeln!(f, "{note}")?;
        }
        Ok(())
    }
}

fn hex(color: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

/// How far two colours are apart, from 0 to 1.
fn gap(a: [u8; 3], b: [u8; 3]) -> f64 {
    let square = |at: usize| f64::from(a[at]) - f64::from(b[at]);
    (square(0).powi(2) + square(1).powi(2) + square(2).powi(2)).sqrt() / 441.673
}

/// The zone where the render's busyness is furthest from the reference's,
/// with both: the render's and the reference's.
fn busiest(render: &Analysis, reference: &Analysis) -> Option<(usize, f64, f64)> {
    let mut worst: Option<(usize, f64, f64)> = None;
    for zone in 0..render.zones.len().min(reference.zones.len()) {
        let (now, was) = (render.zones[zone].busy, reference.zones[zone].busy);
        if (now - was).abs() > 0.3 && worst.map_or(true, |(_, before, was_before)| (now - was).abs() > (before - was_before).abs()) {
            worst = Some((zone, now, was));
        }
    }
    worst
}

/// [`compare`] on pictures already read.
pub fn review(render: &Analysis, reference: &Analysis) -> Review {
    let mut notes: Vec<(f64, String)> = Vec::new();

    let (palette, palette_gap) = match reference.palette.first() {
        None => (1.0, None),
        Some(_) => {
            let mut near = 0.0;
            let mut furthest: Option<([u8; 3], [u8; 3], f64)> = None;
            for (wanted, share) in &reference.palette {
                let (distance, found) = render.palette.iter().map(|(found, _)| (gap(*wanted, *found), *found)).fold((1.0, *wanted), |best, now| if now.0 < best.0 { now } else { best });
                near += (1.0 - 2.0 * distance).max(0.0) * share;
                if furthest.map_or(true, |(_, _, was)| distance > was) {
                    furthest = Some((*wanted, found, distance));
                }
            }
            let note = furthest.map(|(wanted, found, _)| format!("the reference's colour {} has nothing near it in the render: the nearest is {}", hex(wanted), hex(found)));
            (near, note)
        }
    };
    if palette < FAR {
        notes.extend(palette_gap.map(|note| (palette, note)));
    }

    let count = render.zones.len().min(reference.zones.len());
    let zones = (0..count).map(|zone| 1.0 - (render.zones[zone].busy - reference.zones[zone].busy).abs()).sum::<f64>() / count.max(1) as f64;
    if zones < FAR {
        if let Some((zone, now, was)) = busiest(render, reference) {
            notes.push((zones, if now > was {
                format!("the {} is busier than in the reference ({now:.2} against {was:.2}): something could come off it", ZONES[zone])
            } else {
                format!("the {} is emptier than in the reference ({now:.2} against {was:.2})", ZONES[zone])
            }));
        }
    }

    let focal = match reference.focal.first() {
        None => 1.0,
        Some(wanted) => {
            let nearest = render.focal.iter().map(|now| (wanted.0 - now.0).hypot(wanted.1 - now.1)).fold(f64::INFINITY, f64::min);
            if nearest.is_finite() { 1.0 - nearest / 2.0_f64.sqrt() } else { 0.0 }
        }
    };
    if focal < FAR {
        let wanted = reference.focal[0];
        let now = render.focal.first().map_or_else(|| "nothing".to_owned(), |now| format!("({:.2}, {:.2})", now.0, now.1));
        notes.push((focal, format!("the eye is drawn to ({:.2}, {:.2}) in the reference and to {now} in the render", wanted.0, wanted.1)));
    }

    let light = 1.0 - (render.light.0 - reference.light.0).hypot(render.light.1 - reference.light.1) / 2.0;
    if light < FAR {
        notes.push((light, format!("the reference is lit {}, the render {}", light_words(reference.light), light_words(render.light))));
    }

    let tone = (1.0 - (render.tone.0 - reference.tone.0).abs() * 2.0).max(0.0);
    if tone < FAR {
        notes.push((tone, format!(
            "{} is darker ({:.2} against {:.2})",
            if render.tone.0 < reference.tone.0 { "the render" } else { "the reference" },
            render.tone.0.min(reference.tone.0),
            render.tone.0.max(reference.tone.0)
        )));
    }

    // The worst first.
    notes.sort_by(|a, b| a.0.total_cmp(&b.0));
    Review { palette, zones, focal, light, tone, score: (palette + zones + focal + light + tone) / 5.0, notes: notes.into_iter().map(|(_, note)| note).collect() }
}

/// How the picture `render` stands beside the picture `reference`.
pub fn compare(render: &Bitmap, reference: &Bitmap) -> Review {
    review(&analyse::analyse(render), &analyse::analyse(reference))
}

/// Changes that move `project` toward the reference: the first picture on
/// its first page to where the reference draws the eye, the shadows the way
/// the reference's light falls, and the last decoration off the zone that is
/// busier than the reference's. Only what is far off ([`review`]); empty
/// when nothing is.
pub fn advise(project: &Project, render: &Analysis, reference: &Analysis) -> Vec<Change> {
    let looked = review(render, reference);
    let mut changes = Vec::new();
    let Some(page) = project.pages.iter().find(|page| page.objects.iter().any(|object| matches!(object.content, Content::Image(_)))) else { return changes };
    if looked.focal < FAR {
        if let Some((x, y)) = reference.focal.first() {
            if let Some(object) = page.objects.iter().find(|object| matches!(object.content, Content::Image(_)) && object.cell.is_none()) {
                let inside = page.safe.max(0.0);
                let at = Frame::new(
                    (x * page.width - object.width / 2.0).clamp(inside, (page.width - inside - object.width).max(inside)),
                    (y * page.height - object.height / 2.0).clamp(inside, (page.height - inside - object.height).max(inside)),
                    object.width,
                    object.height,
                );
                changes.push(Change::Set { owner: Some(page.id.clone()), id: object.id.clone(), unset: Vec::new(), to: serde_json::json!({ "x": at.x, "y": at.y }) });
            }
        }
    }
    if looked.light < FAR && reference.light != (0.0, 0.0) {
        changes.push(Change::Document { unset: Vec::new(), to: serde_json::json!({ "light": [shadow_of(reference.light)] }) });
    }
    if looked.zones < FAR {
        if let Some((zone, now, was)) = busiest(render, reference) {
            if now > was {
                let (column, row) = (zone % 3, zone / 3);
                let in_zone = |object: &super::model::Object| {
                    let (x, y) = (object.x + object.width / 2.0, object.y + object.height / 2.0);
                    (x / page.width * 3.0) as usize == column && (y / page.height * 3.0) as usize == row
                };
                if let Some(decoration) = page.objects.iter().rev().find(|object| object.tags.iter().any(|tag| tag == "decoration") && in_zone(object)) {
                    changes.push(Change::Remove { owner: Some(page.id.clone()), id: decoration.id.clone() });
                }
            }
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::model::{Asset, Fit, Object, Page, Picture};

    /// The collage picture of `analyse`'s tests, as a reference.
    fn reference() -> Bitmap {
        let mut bitmap = Bitmap::new(90, 60);
        for (at, px) in bitmap.rgba.chunks_exact_mut(4).enumerate() {
            let (x, y) = (at as u32 % 90, at as u32 / 90);
            px.copy_from_slice(&match (x, y) {
                (x, y) if x < 30 && (14..20).contains(&x) && (26..32).contains(&y) => [40, 5, 5, 255],
                (x, _) if x < 30 => [220, 40, 30, 255],
                (x, y) if x < 60 => if (x + y) % 2 == 0 { [110, 110, 110, 255] } else { [140, 140, 140, 255] },
                _ => [100, 120, 170, 255],
            });
        }
        bitmap
    }

    fn plain(width: u32, height: u32, mut pixel: impl FnMut(u32, u32) -> [u8; 4]) -> Bitmap {
        let mut bitmap = Bitmap::new(width, height);
        for (at, px) in bitmap.rgba.chunks_exact_mut(4).enumerate() {
            px.copy_from_slice(&pixel(at as u32 % width, at as u32 / width));
        }
        bitmap
    }

    /// A page with a picture in its corner and, when asked, a decoration in a zone.
    fn document(decoration: Option<Frame>) -> Project {
        let mut project = Project::new("Collage");
        let mut page = Page::new("p1", 200.0, 133.0);
        page.objects.push(Object::new("subject", Content::Image(Picture { asset: "portrait".into(), fit: Fit::Fill })).at(0.0, 0.0, 50.0, 66.0));
        if let Some(frame) = decoration {
            let mut spark = Object::new("spark", Content::Image(Picture { asset: "spark".into(), fit: Fit::Stretch }));
            spark.tags = vec!["decoration".into()];
            spark.place(frame);
            page.objects.push(spark);
        }
        project.pages.push(page);
        for id in ["portrait", "spark"] {
            project.assets.push(Asset { id: id.into(), ..Default::default() });
        }
        project
    }

    #[test]
    fn a_render_that_is_the_reference_is_the_same_and_says_nothing() {
        let looked = compare(&reference(), &reference());
        for measure in [looked.palette, looked.zones, looked.focal, looked.light, looked.tone, looked.score] {
            assert!((measure - 1.0).abs() < 1e-9, "{looked}");
        }
        assert!(looked.notes.is_empty());
        assert_eq!(looked.to_string(), "score 1.00: colours 1.00, busyness 1.00, eye 1.00, light 1.00, lightness 1.00\n");
        assert!(advise(&document(None), &analyse::analyse(&reference()), &analyse::analyse(&reference())).is_empty());
    }

    #[test]
    fn what_is_far_off_is_said_worst_first() {
        let blue = plain(90, 60, |_, _| [100, 120, 170, 255]);
        let looked = compare(&blue, &reference());
        // One flat blue field against a picture of three: nothing draws the eye, the red is missing, and the render is lit flat where the reference is not.
        assert!(looked.palette < FAR && looked.focal == 0.0 && looked.light < FAR, "{looked}");
        // Only the middle column is busy in the reference, so on the whole the render is near it, and as light on average.
        assert!(looked.zones > FAR && looked.tone > FAR, "{looked}");
        assert!((looked.score - (looked.palette + looked.zones + looked.focal + looked.light + looked.tone) / 5.0).abs() < 1e-12);
        assert_eq!(looked.notes.len(), 3, "{looked}");
        // The eye first: it is furthest off.
        assert!(looked.notes[0].starts_with("the eye is drawn to (") && looked.notes[0].ends_with(" in the reference and to nothing in the render"), "{}", looked.notes[0]);
        // Then the light, then the colour.
        assert_eq!(looked.notes[1], "the reference is lit from the right, the render flat");
        assert_eq!(looked.notes[2], "the reference's colour #dc281e has nothing near it in the render: the nearest is #6478aa");
        assert!(looked.to_string().starts_with("score "), "{looked}");

        // The other way round, the render has the eye and the reference has none: only the light is far off, the reference being flat.
        let back = compare(&reference(), &blue);
        assert!(back.focal == 1.0, "{back}");
        assert_eq!(back.notes, ["the reference is lit flat, the render from the right"]);
    }

    #[test]
    fn the_picture_goes_where_the_eye_is_drawn() {
        let (render, reference) = (analyse::analyse(&plain(90, 60, |_, _| [100, 120, 170, 255])), analyse::analyse(&reference()));
        let changes = advise(&document(None), &render, &reference);
        // The picture goes where the eye is drawn, and the document takes the light of the reference.
        assert_eq!(changes.iter().map(Change::to_string).collect::<Vec<_>>(), ["set subject in p1: x, y", "document: light"], "{changes:?}");
        let Change::Set { to, .. } = &changes[0] else { panic!("a set") };
        // The picture's centre on the eye's place.
        let (x, y) = (to["x"].as_f64().unwrap(), to["y"].as_f64().unwrap());
        assert!((x + 25.0 - reference.focal[0].0 * 200.0).abs() < 1e-9 && (y + 33.0 - reference.focal[0].1 * 133.0).abs() < 1e-9, "{x} {y}");
        // Changes that can be made, and leave a document that holds together.
        let mut project = document(None);
        for change in &changes {
            crate::hybrid::patch::apply(&mut project, change).unwrap();
        }
        assert_eq!(project.pages[0].objects[0].x, x);
        assert_eq!(project.light, [shadow_of(reference.light)]);
    }

    #[test]
    fn a_zone_busier_than_the_reference_loses_its_last_decoration() {
        // A render busy everywhere, against a reference busy nowhere.
        let render = analyse::analyse(&plain(90, 60, |x, y| if (x + y) % 2 == 0 { [110, 110, 110, 255] } else { [140, 140, 140, 255] }));
        let reference = analyse::analyse(&plain(90, 60, |_, _| [125, 125, 125, 255]));
        let looked = review(&render, &reference);
        assert!(looked.zones < FAR, "{looked}");
        assert!(looked.notes.iter().any(|note| note.starts_with("the top left is busier than in the reference")), "{looked}");
        // The decoration of the top left comes off; one in another zone stays.
        let project = document(Some(Frame::new(10.0, 10.0, 30.0, 30.0)));
        let changes = advise(&project, &render, &reference);
        assert_eq!(changes.iter().map(Change::to_string).collect::<Vec<_>>(), ["remove spark in p1"], "{changes:?}");
        let elsewhere = document(Some(Frame::new(150.0, 100.0, 30.0, 30.0)));
        assert!(advise(&elsewhere, &render, &reference).is_empty());
    }

    #[test]
    fn the_light_of_the_reference_becomes_the_light_of_the_document() {
        // Lit from above and a little from the right: brighter towards the top.
        let lit = plain(60, 40, |x, y| {
            let luma = (24 + 2 * (39 - y) + x / 2).min(255) as u8;
            [luma, luma, luma, 255]
        });
        let (render, reference) = (analyse::analyse(&plain(90, 60, |_, _| [130, 130, 130, 255])), analyse::analyse(&lit));
        let looked = review(&render, &reference);
        assert!(looked.light < FAR && looked.notes.iter().any(|note| note == "the reference is lit from the upper right, the render flat"), "{looked}");
        let changes = advise(&document(None), &render, &reference);
        assert_eq!(changes.len(), 1, "{changes:?}");
        let Change::Document { to, .. } = &changes[0] else { panic!("a change to the document") };
        let shadow = &to["light"][0];
        assert_eq!(shadow["blur"], 6.0);
        assert!(shadow["y"].as_f64().is_some_and(|y| y > 5.0) && shadow["x"].as_f64().is_some_and(|x| x < 0.0), "{shadow}");

        // A reference lit flat has no light to give.
        let flat = analyse::analyse(&plain(90, 60, |_, _| [125, 125, 125, 255]));
        assert!(advise(&document(None), &render, &flat).is_empty());
        // And a document with no picture on any page is left alone.
        assert!(advise(&Project::new("Empty"), &render, &reference).is_empty());
    }
}
