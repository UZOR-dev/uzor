//! What an object covers: the contour text keeps clear of when it is told to
//! flow around the object. It is only ever read, never drawn.

use super::super::asset::{Bitmap, Bitmaps};
use super::super::model::{Content, Fit, Grid, Mask, Object, Transform, WrapShape};
use super::super::paint::placed;
use super::super::path::{self, Segment};

/// How many points between two readings of a contour.
const STEP: f64 = 1.0;

/// An object text was told to keep clear of, placed in the coordinates of
/// what holds it and the text.
pub struct Obstacle<'a> {
    at: (f64, f64),
    turn: Turn,
    contour: Contour<'a>,
}

enum Contour<'a> {
    /// The frame.
    Rect(f64, f64),
    /// Where an image is not transparent, its own mask multiplied in.
    Alpha { image: &'a Bitmap, mask: Option<(&'a Bitmap, bool)>, fit: Fit, frame: (f64, f64) },
    /// The filled polygons of a vector path, in the frame's points.
    Polygons(Vec<Vec<(f64, f64)>>),
    Children(Vec<Obstacle<'a>>),
}

/// Where a point of what holds an object is in the object's own coordinates.
struct Turn {
    cos: f64,
    sin: f64,
    scale: (f64, f64),
    origin: (f64, f64),
}

impl Turn {
    fn of(transform: Transform, frame: (f64, f64)) -> Self {
        let angle = transform.rotation.to_radians();
        Self {
            cos: angle.cos(),
            sin: angle.sin(),
            scale: (transform.scale_x, transform.scale_y),
            origin: (transform.origin_x * frame.0, transform.origin_y * frame.1),
        }
    }

    /// The point, taken from the object's corner, back into the object's own
    /// coordinates: what the painter's transform does, undone.
    fn back(&self, x: f64, y: f64) -> (f64, f64) {
        let (u, v) = (x - self.origin.0, y - self.origin.1);
        let (across, down) = (u * self.cos + v * self.sin, v * self.cos - u * self.sin);
        (self.origin.0 + across / self.scale.0, self.origin.1 + down / self.scale.1)
    }
}

impl<'a> Obstacle<'a> {
    /// The obstacle `object` makes, where it sits on a box of `size` points.
    pub fn new(object: &Object, bitmaps: &'a Bitmaps, grid: Option<&Grid>, size: (f64, f64)) -> Self {
        let frame = object.frame_on(grid, size);
        Self {
            at: (frame.x, frame.y),
            turn: Turn::of(object.transform, (frame.width, frame.height)),
            contour: contour(object, bitmaps, (frame.width, frame.height)),

        }
    }

    /// Whether it covers the point (`x`, `y`) of the coordinates it was
    /// placed in.
    pub fn covers(&self, x: f64, y: f64) -> bool {
        let (x, y) = self.turn.back(x - self.at.0, y - self.at.1);
        match &self.contour {
            Contour::Rect(width, height) => (0.0..*width).contains(&x) && (0.0..*height).contains(&y),
            Contour::Alpha { image, mask, fit, frame } => {
                let (dx, dy, dw, dh) = placed(*fit, image, frame.0, frame.1);
                let (across, down) = ((x - dx) / dw, (y - dy) / dh);
                if !(0.0..1.0).contains(&across) || !(0.0..1.0).contains(&down) {
                    return false;
                }
                let at = |bitmap: &Bitmap| ((down * bitmap.height as f64) as u32 * bitmap.width + (across * bitmap.width as f64) as u32) as usize * 4;
                if image.rgba.get(at(image) + 3).is_none_or(|alpha| *alpha < 128) {
                    return false;
                }
                mask.is_none_or(|(mask, by_alpha)| {
                    let Some(px) = mask.rgba.get(at(mask)..at(mask) + 4) else { return true };
                    if by_alpha {
                        px[3] >= 128
                    } else {
                        (u32::from(px[0]) * 299 + u32::from(px[1]) * 587 + u32::from(px[2]) * 114) / 1000 >= 128
                    }
                })
            }
            Contour::Polygons(polygons) => polygons.iter().map(|polygon| winding(polygon, x, y)).sum::<i32>() != 0,
            Contour::Children(children) => children.iter().any(|child| child.covers(x, y)),
        }
    }
}

/// The contour of `object` in a frame of `frame` points: the one its
/// `contour` asks for, else the first that applies to what it shows.
fn contour<'a>(object: &Object, bitmaps: &'a Bitmaps, frame: (f64, f64)) -> Contour<'a> {
    let rect = || Contour::Rect(frame.0, frame.1);
    let wanted = object.contour.unwrap_or(match &object.content {
        Content::Image(_) | Content::Reference(_) => WrapShape::Alpha,
        Content::Shape(_) => WrapShape::Path,
        _ => WrapShape::Rect,
    });
    match &object.content {
        Content::Image(picture) | Content::Reference(picture) => match wanted {
            WrapShape::Rect => rect(),
            WrapShape::Alpha => match bitmaps.get(&picture.asset) {
                // An image with nothing transparent is its frame.
                Some(image) if image.rgba.chunks_exact(4).any(|px| px[3] < 255) => Contour::Alpha {
                    image,
                    mask: match &object.mask {
                        Some(Mask::Asset(id)) => bitmaps.get(id).map(|mask| (mask, mask.rgba.chunks_exact(4).any(|px| px[3] < 255))),
                        _ => None,
                    },
                    fit: picture.fit,
                    frame,
                },
                _ => rect(),
            },
            WrapShape::Path => object.clip.as_ref().map_or_else(rect, |clip| polygons(&clip.path, clip.viewbox, frame)),
        },
        Content::Shape(content) => match wanted {
            // A vector shape has no alpha: its frame stands in.
            WrapShape::Rect | WrapShape::Alpha => rect(),
            WrapShape::Path => polygons(&content.path, content.viewbox, frame),
        },
        Content::Group(group) => Contour::Children(
            group.children.iter().filter(|child| child.visible).map(|child| Obstacle::new(child, bitmaps, group.grid.as_ref(), frame)).collect(),
        ),
        _ => rect(),
    }
}

/// A path's fill as polygons: every curve read as short straight pieces,
/// scaled from its viewbox onto the frame.
fn polygons(data: &str, viewbox: Option<(f64, f64)>, frame: (f64, f64)) -> Contour<'static> {
    let Ok(segments) = path::parse(data) else { return Contour::Rect(frame.0, frame.1) };
    let (vw, vh) = viewbox.unwrap_or(frame);
    let (kx, ky) = if vw > 0.0 && vh > 0.0 { (frame.0 / vw, frame.1 / vh) } else { (1.0, 1.0) };

    let mut out: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut polygon: Vec<(f64, f64)> = Vec::new();
    let (mut at, mut start) = ((0.0, 0.0), (0.0, 0.0));
    let pieces = |points: &[(f64, f64)]| {
        let length: f64 = points.windows(2).map(|pair| (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1)).sum();
        (length / 2.0).ceil().clamp(4.0, 64.0) as usize
    };
    for segment in segments {
        match segment {
            Segment::Move(x, y) => {
                if polygon.len() >= 3 {
                    out.push(std::mem::take(&mut polygon));
                }
                at = (x, y);
                start = at;
                polygon = vec![at];
            }
            Segment::Line(x, y) => {
                at = (x, y);
                polygon.push(at);
            }
            Segment::Quad { cx, cy, x, y } => {
                let (control, end) = ((cx, cy), (x, y));
                let count = pieces(&[at, control, end]);
                for piece in 1..=count {
                    polygon.push(quad(at, control, end, piece as f64 / count as f64));
                }
                at = end;
            }
            Segment::Cubic { c1x, c1y, c2x, c2y, x, y } => {
                let (first, second, end) = ((c1x, c1y), (c2x, c2y), (x, y));
                let count = pieces(&[at, first, second, end]);
                for piece in 1..=count {
                    polygon.push(cubic(at, first, second, end, piece as f64 / count as f64));
                }
                at = end;
            }
            Segment::Close => at = start,
        }
    }
    if polygon.len() >= 3 {
        out.push(polygon);
    }
    Contour::Polygons(out.into_iter().map(|polygon| polygon.into_iter().map(|(x, y)| (x * kx, y * ky)).collect()).collect())
}

fn quad(from: (f64, f64), control: (f64, f64), to: (f64, f64), t: f64) -> (f64, f64) {
    let a = 1.0 - t;
    (a * a * from.0 + 2.0 * a * t * control.0 + t * t * to.0, a * a * from.1 + 2.0 * a * t * control.1 + t * t * to.1)
}

fn cubic(from: (f64, f64), first: (f64, f64), second: (f64, f64), to: (f64, f64), t: f64) -> (f64, f64) {
    let a = 1.0 - t;
    let (b, c, d) = (a * a * a, 3.0 * a * a * t, 3.0 * a * t * t);
    (
        b * from.0 + c * first.0 + d * second.0 + t * t * t * to.0,
        b * from.1 + c * first.1 + d * second.1 + t * t * t * to.1,
    )
}

/// How many times the outline of `polygon` winds around the point, counter
/// to clockwise: not zero is inside, however many outlines overlap.
fn winding(polygon: &[(f64, f64)], x: f64, y: f64) -> i32 {
    let mut turns = 0;
    let closing = [polygon[polygon.len() - 1], polygon[0]];
    for pair in polygon.windows(2).chain(std::iter::once(closing.as_slice())) {
        let (from, to) = (pair[0], pair[1]);
        let across = (to.0 - from.0) * (y - from.1) - (x - from.0) * (to.1 - from.1);
        if from.1 <= y {
            if to.1 > y && across > 0.0 {
                turns += 1;
            }
        } else if to.1 <= y && across < 0.0 {
            turns -= 1;
        }
    }
    turns
}

/// What one text object stays out of: the objects it wraps around, and the
/// rectangles of its own, all in the coordinates of what holds them.
pub struct Obstacles<'a> {
    around: Vec<Obstacle<'a>>,
    out_of: Vec<(f64, f64, f64, f64)>,
}

impl<'a> Obstacles<'a> {
    /// For the text object `text` among its `siblings`.
    pub fn new(text: &Object, siblings: &'a [Object], bitmaps: &'a Bitmaps, grid: Option<&Grid>, size: (f64, f64)) -> Self {
        let frame = text.frame_on(grid, size);
        Self {
            around: match &text.content {
                Content::Text(content) => content
                    .wrap
                    .iter()
                    .filter_map(|id| siblings.iter().find(|sibling| &sibling.id == id))
                    .map(|sibling| Obstacle::new(sibling, bitmaps, grid, size))
                    .collect(),
                _ => Vec::new(),
            },
            out_of: match &text.content {
                Content::Text(content) => content.exclude.iter().map(|rect| (frame.x + rect.x, frame.y + rect.y, rect.width, rect.height)).collect(),
                _ => Vec::new(),
            },
        }
    }

    /// Nothing to stay out of.
    pub fn none() -> Obstacles<'static> {
        Obstacles { around: Vec::new(), out_of: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.around.is_empty() && self.out_of.is_empty()
    }

    /// The parts of `left` to `right`, on the band from `top` to `bottom`,
    /// that keep `clearance` points from everything: each as (`left`,
    /// `right`), from the left. Nothing when the band is taken.
    pub fn free(&self, left: f64, right: f64, top: f64, bottom: f64, clearance: f64) -> Vec<(f64, f64)> {
        let mut taken: Vec<(f64, f64)> = Vec::new();
        for &(x, y, width, height) in &self.out_of {
            if y < bottom + clearance && y + height > top - clearance {
                taken.push((x - clearance, x + width + clearance));
            }
        }
        if !self.around.is_empty() {
            // The obstacles are read on a grid of `STEP` points over the
            // band and a clearance above and below it. A column of the band
            // is taken where a reading that is covered lies within the
            // clearance of the column's whole height: as far across as the
            // clearance leaves it at its distance up or down from the band.
            let from = left - clearance;
            let columns = (((right + clearance) - from) / STEP).ceil().max(0.0) as usize;
            let rows = ((bottom - top) / STEP).ceil().max(1.0) as usize;
            let aside = (clearance / STEP).ceil() as usize;
            let mut blocked = vec![false; columns];
            for row in 0..=(aside + rows + aside) {
                // How far the row is off the band, and where it is.
                let (off, y) = if row < aside {
                    ((aside - row) as f64 * STEP, top - (aside - row) as f64 * STEP)
                } else if row <= aside + rows {
                    (0.0, top + (row - aside) as f64 / rows as f64 * (bottom - top))
                } else {
                    ((row - aside - rows) as f64 * STEP, bottom + (row - aside - rows) as f64 * STEP)
                };
                // A row as far off as the clearance is touches nothing.
                if off > 0.0 && off >= clearance {
                    continue;
                }
                let reach = ((clearance * clearance - off * off).max(0.0).sqrt() / STEP).ceil() as usize;
                for column in 0..columns {
                    let x = from + (column as f64 + 0.5) * STEP;
                    if self.around.iter().any(|obstacle| obstacle.covers(x, y)) {
                        blocked[column.saturating_sub(reach)..=(column + reach).min(columns.saturating_sub(1))].fill(true);
                    }
                }
            }
            let mut start: Option<usize> = None;
            for column in 0..=columns {
                let covered = blocked.get(column).copied().unwrap_or(false);
                match (covered, start) {
                    (true, None) => start = Some(column),
                    (false, Some(from_column)) => {
                        taken.push((from + from_column as f64 * STEP, from + column as f64 * STEP));
                        start = None;
                    }
                    _ => {}
                }
            }
        }
        taken.retain(|(from, to)| to - from > 1e-9);
        taken.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut free = Vec::new();
        let mut at = left;
        for (from, to) in taken {
            if to <= at {
                continue;
            }
            if from > at {
                free.push((at, from.min(right)));
            }
            at = at.max(to);
            if at >= right {
                break;
            }
        }
        if at < right {
            free.push((at, right));
        }
        free.retain(|(from, to)| to - from > 1e-6);
        free
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::model::{Picture, ShapeContent, TextContent};

    fn round(frame: (f64, f64, f64, f64)) -> Object {
        // A circle of 100 points, as four cubic arcs.
        Object::new("ball", Content::Shape(ShapeContent { path: "M50 0C77.6 0 100 22.4 100 50C100 77.6 77.6 100 50 100C22.4 100 0 77.6 0 50C0 22.4 22.4 0 50 0Z".into(), viewbox: Some((100.0, 100.0)), fill: Some("#000000".into()) }))
            .at(frame.0, frame.1, frame.2, frame.3)
    }

    fn text_with(wrap: Vec<String>, exclude: Vec<crate::hybrid::model::Frame>) -> Object {
        Object::new("body", Content::Text(TextContent { wrap, exclude, ..Default::default() })).at(0.0, 0.0, 200.0, 200.0)
    }

    fn free(objects: &[Object], top: f64, bottom: f64, clearance: f64) -> Vec<(f64, f64)> {
        let text = &objects[0];
        Obstacles::new(text, objects, &Bitmaps::default(), None, (200.0, 200.0)).free(0.0, 200.0, top, bottom, clearance)
    }

    #[test]
    fn text_keeps_a_ball_at_its_own_width_on_every_band() {
        let objects = vec![text_with(vec!["ball".into()], vec![]), round((60.0, 50.0, 80.0, 80.0))];
        // Above the ball: the whole width.
        assert_eq!(free(&objects, 0.0, 10.0, 0.0), [(0.0, 200.0)]);
        // Across its middle: taken from 60 to 140, with the same free on both sides.
        let mid = free(&objects, 85.0, 95.0, 0.0);
        assert_eq!(mid.len(), 2, "{mid:?}");
        assert!((mid[0].1 - 60.0).abs() <= 1.0 && (200.0 - mid[1].0 - 60.0).abs() <= 1.0, "{mid:?}");
        // Near its top the ball is narrower than at its middle.
        let near_top = free(&objects, 55.0, 60.0, 0.0);
        assert!(near_top[0].1 > mid[0].1 + 5.0, "{near_top:?}");
        // Below it: the whole width again.
        assert_eq!(free(&objects, 135.0, 150.0, 0.0), [(0.0, 200.0)]);
        // A clearance takes as much on both sides.
        let clear = free(&objects, 85.0, 95.0, 12.0);
        assert!((clear[0].1 - 48.0).abs() <= 1.5 && (200.0 - clear[1].0 - 48.0).abs() <= 1.5, "{clear:?}");
    }

    #[test]
    fn a_cut_out_is_read_by_its_alpha_and_the_rest_by_the_frame() {
        // The left half of the image is opaque, the right half cut away.
        let mut image = Bitmap::new(2, 1);
        image.rgba = vec![0, 0, 0, 255, 0, 0, 0, 0].into();
        let mut bitmaps = Bitmaps::default();
        bitmaps.insert("cut", image);
        let cut = Object::new("cut", Content::Image(Picture { asset: "cut".into(), fit: Fit::Stretch })).at(100.0, 0.0, 100.0, 100.0);
        let opaque = Object::new("full", Content::Image(Picture { asset: "none".into(), fit: Fit::Fill })).at(0.0, 0.0, 30.0, 30.0);
        let mut objects = vec![text_with(vec!["cut".into(), "full".into()], vec![]), cut, opaque];
        // An image that is not there, and one with nothing transparent: the frame.
        let spans = Obstacles::new(&objects[0], &objects[1..], &bitmaps, None, (200.0, 200.0)).free(0.0, 200.0, 10.0, 20.0, 0.0);
        assert_eq!(spans.len(), 2, "{spans:?}");
        assert_eq!(spans, [(30.0, 100.0), (150.0, 200.0)], "cut-out by its alpha, whole image by its frame");

        // Told to take the frame instead, the cut-out is its frame.
        objects[1].contour = Some(WrapShape::Rect);
        let spans = Obstacles::new(&objects[0], &objects[1..], &bitmaps, None, (200.0, 200.0)).free(0.0, 200.0, 10.0, 20.0, 0.0);
        assert!(spans.iter().all(|(from, to)| *to <= 100.0 || *from >= 200.0), "{spans:?}");

        // By its alpha again; and a turned object is read where its turning puts it: 30 × 30 turned is where it was.
        objects[1].contour = None;
        objects[2].transform.rotation = 90.0;
        let spans = Obstacles::new(&objects[0], &objects[1..], &bitmaps, None, (200.0, 200.0)).free(0.0, 200.0, 10.0, 20.0, 0.0);
        assert_eq!(spans, [(30.0, 100.0), (150.0, 200.0)], "{spans:?}");
    }

    #[test]
    fn a_rectangle_of_the_texts_own_is_stayed_out_of() {
        let objects = vec![text_with(vec![], vec![crate::hybrid::model::Frame::new(10.0, 10.0, 20.0, 20.0)])];
        assert_eq!(free(&objects, 12.0, 18.0, 0.0), [(0.0, 10.0), (30.0, 200.0)]);
        assert_eq!(free(&objects, 12.0, 18.0, 5.0), [(0.0, 5.0), (35.0, 200.0)]);
        // Beside it on the band there is nothing to stay out of.
        assert_eq!(free(&objects, 40.0, 50.0, 5.0), [(0.0, 200.0)]);
    }
}
