//! The tree interpreter of an SVG: what `draw_svg_multicolor` draws by.
//!
//! An SVG is a tree, not a list of paths: paint is inherited down the tree, a
//! group carries a transform and an opacity, a gradient is defined once and
//! named by many shapes, in units of the shape's own bounding box or of the
//! user space. This module reads the file as that tree and resolves every
//! shape to a device-space geometry and a device-space paint before anything
//! is drawn, so that a backend sees only what every backend can do: a path of
//! lines and cubics, a colour with its alpha in it, a linear or a radial
//! gradient in device units, a stroke with its caps and joins.
//!
//! Nothing here extends a backend: the interpreter works through [`Painter`]
//! and [`GradientPainter`] alone, so it draws the same on each of them. Arcs
//! are flattened to lines the way the engine draws an arc itself, and an
//! even-odd path is turned into a non-zero path of the same picture before
//! it is filled, because no backend is asked for a fill rule.
//!
//! What the interpreter could not draw it does not hide: every element and
//! attribute it skipped or approximated is named in the [`SvgDrawReport`]
//! that [`draw_multicolor`] returns.

use std::collections::HashMap;
use std::sync::Arc;

use super::color::parse_color;
use super::gradient::GradientPainter;
use super::painter::Painter;
use super::svg::arc_to_points;
use super::RenderContext;

// =============================================================================
// Report
// =============================================================================

/// What became of an element or attribute the interpreter did not draw as
/// authored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Impact {
    /// Not drawn at all: the picture is missing a part.
    Lost,
    /// Drawn, but not exactly as authored.
    Approximated,
}

/// One element or attribute that was skipped or approximated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// The element it belongs to, as it is written (`path`, `use`, `filter`).
    pub element: &'static str,
    /// What was not drawn, in words.
    pub reason: &'static str,
    /// Whether it is missing or only approximate.
    pub impact: Impact,
}

/// Everything the interpreter skipped or approximated in one SVG. Empty when
/// the picture is exact.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SvgDrawReport {
    /// Each skip once, in the order met.
    pub skipped: Vec<Skipped>,
}

impl SvgDrawReport {
    /// Whether nothing was lost. An approximation still draws.
    pub fn is_complete(&self) -> bool {
        !self.skipped.iter().any(|s| s.impact == Impact::Lost)
    }

    fn skip(&mut self, impact: Impact, element: &'static str, reason: &'static str) {
        if !self.skipped.iter().any(|s| s.element == element && s.reason == reason) {
            self.skipped.push(Skipped { element, reason, impact });
        }
    }
}

// =============================================================================
// XML
// =============================================================================

/// One element of the document; children are indices into the same arena.
struct Elem {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<usize>,
    text: String,
}

impl Elem {
    /// An attribute by name, in any case: names are kept in lower case, so
    /// `viewBox` and `viewbox` find the same one.
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

struct Tree {
    elems: Vec<Elem>,
    ids: HashMap<String, usize>,
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')
}

/// An element or attribute name without its namespace prefix, in lower case:
/// `svg:path` and `xlink:href` read as `path` and `href`.
fn local_name(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase()
}

fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        // an ampersand with no semicolon after it is an ampersand
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let name = &tail[1..end];
        let character = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if name.starts_with("#x") || name.starts_with("#X") => {
                u32::from_str_radix(&name[2..], 16).ok().and_then(char::from_u32)
            }
            _ if name.starts_with('#') => name[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match character {
            Some(c) => out.push(c),
            None => {
                out.push('&');
                out.push_str(name);
                out.push(';');
            }
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Where a `<!…>` block ends: at its first `>` outside the `[…]` of an
/// internal subset. The block is skipped, never read.
fn end_of_declaration(tail: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (at, c) in tail.char_indices().skip(2) {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            '>' if depth == 0 => return Some(at + 1),
            _ => {}
        }
    }
    None
}

/// Reads one start tag (the text starts with `<`), adds the element under
/// the top of the stack, and returns where the tag ends.
fn start_tag(tree: &mut Tree, stack: &mut Vec<usize>, tag: &str) -> Option<usize> {
    let body = &tag[1..];
    let space = |at: usize| matches!(body.as_bytes().get(at), Some(b' ' | b'\t' | b'\n' | b'\r'));
    let name_len = body.chars().take_while(|c| is_name_char(*c)).map(char::len_utf8).sum::<usize>();
    if name_len == 0 {
        return None;
    }
    let name = local_name(&body[..name_len]);
    let mut at = name_len;
    let mut attrs: Vec<(String, String)> = Vec::new();
    let self_closing = loop {
        while space(at) {
            at += 1;
        }
        match body.as_bytes().get(at) {
            Some(b'>') => break false,
            Some(b'/') if body.as_bytes().get(at + 1) == Some(&b'>') => break true,
            Some(_) => {}
            None => return None,
        }
        let key_len = body[at..]
            .chars()
            .take_while(|c| !matches!(c, '=' | '/' | '>' | ' ' | '\t' | '\n' | '\r'))
            .map(char::len_utf8)
            .sum::<usize>();
        if key_len == 0 {
            return None;
        }
        let key = local_name(&body[at..at + key_len]);
        at += key_len;
        while space(at) {
            at += 1;
        }
        if body.as_bytes().get(at) != Some(&b'=') {
            // an attribute with no value: kept, and it reads as empty
            attrs.push((key, String::new()));
            continue;
        }
        at += 1;
        while space(at) {
            at += 1;
        }
        let value = match body.as_bytes().get(at) {
            Some(&quote @ (b'"' | b'\'')) => {
                at += 1;
                let start = at;
                while body.as_bytes().get(at).is_some() && body.as_bytes()[at] != quote {
                    at += 1;
                }
                if body.as_bytes().get(at).is_none() {
                    return None;
                }
                let value = decode_entities(&body[start..at]);
                at += 1;
                value
            }
            Some(_) => {
                let start = at;
                while !matches!(body.as_bytes().get(at), None | Some(b' ' | b'\t' | b'\n' | b'\r' | b'>')) {
                    at += 1;
                }
                decode_entities(&body[start..at])
            }
            None => return None,
        };
        match attrs.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = value,
            None => attrs.push((key, value)),
        }
    };
    if stack.is_empty() && !tree.elems.is_empty() {
        // a second root
        return None;
    }
    let index = tree.elems.len();
    if let Some(id) = attrs.iter().find(|(k, _)| k == "id").map(|(_, v)| v.clone()) {
        tree.ids.entry(id).or_insert(index);
    }
    if let Some(&parent) = stack.last() {
        tree.elems[parent].children.push(index);
    }
    tree.elems.push(Elem { name, attrs, children: Vec::new(), text: String::new() });
    if !self_closing {
        stack.push(index);
    }
    // the body starts one past the `<`: the tag ends two past the `>`
    Some(at + 2 + usize::from(self_closing))
}

/// Reads an SVG as a tree. `None` for what is not well-formed XML: a tag not
/// closed, two roots, a stray end tag. A DOCTYPE is skipped, never read.
fn parse_xml(src: &str) -> Option<Tree> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut tree = Tree { elems: Vec::new(), ids: HashMap::new() };
    let mut stack: Vec<usize> = Vec::new();
    let mut rest = src;
    while let Some(lt) = rest.find('<') {
        if let Some(&top) = stack.last() {
            tree.elems[top].text.push_str(&decode_entities(&rest[..lt]));
        }
        let tail = &rest[lt..];
        let end = if tail.starts_with("<!--") {
            tail.find("-->")? + 3
        } else if tail.starts_with("<![CDATA[") {
            let end = tail.find("]]>")? + 3;
            if let Some(&top) = stack.last() {
                tree.elems[top].text.push_str(&tail[9..end - 3]);
            }
            end
        } else if tail.starts_with("<?") {
            tail.find("?>")? + 2
        } else if tail.starts_with("<!") {
            end_of_declaration(tail)?
        } else if tail.starts_with("</") {
            let end = tail.find('>')? + 1;
            let name = local_name(tail[2..end - 1].trim());
            match stack.pop() {
                Some(open) if tree.elems[open].name == name => {}
                _ => return None,
            }
            end
        } else {
            start_tag(&mut tree, &mut stack, tail)?
        };
        rest = &tail[end..];
    }
    // every tag closed, and one root: a second was refused as it opened
    (stack.is_empty() && !tree.elems.is_empty()).then_some(tree)
}

// =============================================================================
// Geometry
// =============================================================================

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pt {
    x: f64,
    y: f64,
}

/// A map of one plane to another, as SVG writes it:
/// `(x, y) → (a·x + c·y + e, b·x + d·y + f)`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Aff {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl Aff {
    const IDENTITY: Aff = Aff { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };

    fn apply(self, p: Pt) -> Pt {
        Pt { x: self.a * p.x + self.c * p.y + self.e, y: self.b * p.x + self.d * p.y + self.f }
    }

    /// This map first, then `next`.
    fn then(self, next: Aff) -> Aff {
        Aff {
            a: next.a * self.a + next.c * self.b,
            b: next.b * self.a + next.d * self.b,
            c: next.a * self.c + next.c * self.d,
            d: next.b * self.c + next.d * self.d,
            e: next.a * self.e + next.c * self.f + next.e,
            f: next.b * self.e + next.d * self.f + next.f,
        }
    }

    fn translate(tx: f64, ty: f64) -> Aff {
        Aff { e: tx, f: ty, ..Aff::IDENTITY }
    }

    fn scale(sx: f64, sy: f64) -> Aff {
        Aff { a: sx, d: sy, ..Aff::IDENTITY }
    }

    fn rotate(theta: f64, cx: f64, cy: f64) -> Aff {
        let (sin, cos) = theta.sin_cos();
        Aff { a: cos, b: sin, c: -sin, d: cos, e: cx - cx * cos + cy * sin, f: cy - cx * sin - cy * cos }
    }

    /// The same map without its shift.
    fn linear(self) -> Aff {
        Aff { e: 0.0, f: 0.0, ..self }
    }

    /// By how much the map grows a side, on average.
    fn growth(self) -> f64 {
        (self.a * self.d - self.b * self.c).abs().sqrt()
    }

    /// Whether the map only turns and scales: a circle stays a circle.
    fn is_similarity(self) -> bool {
        let (p, q) = (self.a * self.a + self.b * self.b, self.c * self.c + self.d * self.d);
        let size = (p + q).max(1e-30);
        (p - q).abs() <= 1e-9 * size && (self.a * self.c + self.b * self.d).abs() <= 1e-9 * size
    }
}

/// A path is lines and cubics; an arc is already flattened to lines.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seg {
    Line(Pt),
    Cubic(Pt, Pt, Pt),
}

impl Seg {
    fn end(self) -> Pt {
        match self {
            Seg::Line(p) | Seg::Cubic(_, _, p) => p,
        }
    }

    fn map(self, aff: Aff) -> Seg {
        match self {
            Seg::Line(p) => Seg::Line(aff.apply(p)),
            Seg::Cubic(c1, c2, p) => Seg::Cubic(aff.apply(c1), aff.apply(c2), aff.apply(p)),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Sub {
    start: Pt,
    segs: Vec<Seg>,
    closed: bool,
}

impl Sub {
    /// The same contour walked the other way: what it encloses does not
    /// change, the way it winds does.
    fn reverse(&mut self) {
        let mut points = Vec::with_capacity(self.segs.len() + 1);
        points.push(self.start);
        points.extend(self.segs.iter().map(|seg| seg.end()));
        let mut reversed = Vec::with_capacity(self.segs.len());
        for (at, seg) in self.segs.iter().enumerate().rev() {
            reversed.push(match *seg {
                Seg::Line(_) => Seg::Line(points[at]),
                Seg::Cubic(c1, c2, _) => Seg::Cubic(c2, c1, points[at]),
            });
        }
        self.start = points[points.len() - 1];
        self.segs = reversed;
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Geom {
    subs: Vec<Sub>,
}

fn cubic_at(p0: f64, c1: f64, c2: f64, p3: f64, t: f64) -> f64 {
    let m = 1.0 - t;
    m * m * m * p0 + 3.0 * m * m * t * c1 + 3.0 * m * t * t * c2 + t * t * t * p3
}

/// Where a cubic's coordinate along one axis reaches its minimum and maximum.
fn cubic_extrema(p0: f64, c1: f64, c2: f64, p3: f64) -> Vec<f64> {
    let (a, b, c) = (-p0 + 3.0 * c1 - 3.0 * c2 + p3, 2.0 * (p0 - 2.0 * c1 + c2), c1 - p0);
    let mut roots = Vec::new();
    if a.abs() < 1e-12 {
        if b.abs() >= 1e-12 {
            roots.push(-c / b);
        }
    } else {
        let discriminant = b * b - 4.0 * a * c;
        if discriminant >= 0.0 {
            let root = discriminant.sqrt();
            roots.push((-b + root) / (2.0 * a));
            roots.push((-b - root) / (2.0 * a));
        }
    }
    roots.into_iter().filter(|t| *t > 0.0 && *t < 1.0).collect()
}

fn signed_area(points: &[Pt]) -> f64 {
    let mut area = 0.0;
    for (at, a) in points.iter().enumerate() {
        let b = &points[(at + 1) % points.len()];
        area += a.x * b.y - b.x * a.y;
    }
    area / 2.0
}

/// Whether a point is inside a closed contour: an even number of the
/// contour's edges cross the ray that leaves the point towards `+x`.
fn contains(points: &[Pt], p: Pt) -> bool {
    let mut inside = false;
    for (at, a) in points.iter().enumerate() {
        let b = &points[(at + 1) % points.len()];
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if p.x < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// A point just inside a simple contour, at its leftmost and lowest corner:
/// the inside is on the right of that corner, and the corner always turns
/// around it. `None` for a contour that has no area.
fn interior_point(points: &[Pt]) -> Option<Pt> {
    let at = points
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a.x.partial_cmp(&b.x).unwrap().then(a.y.partial_cmp(&b.y).unwrap()))
        .map(|(at, _)| at)?;
    let v = points[at];
    let prev = points[(at + points.len() - 1) % points.len()];
    let next = points[(at + 1) % points.len()];
    let (to_prev, to_next) = (Pt { x: prev.x - v.x, y: prev.y - v.y }, Pt { x: next.x - v.x, y: next.y - v.y });
    let turn = to_prev.x * to_next.y - to_prev.y * to_next.x;
    let span = (to_prev.x * to_prev.x + to_prev.y * to_prev.y).sqrt() * (to_next.x * to_next.x + to_next.y * to_next.y).sqrt();
    if span <= 0.0 || turn.abs() <= 1e-6 * span {
        return None;
    }
    // a third of the way to the middle of the two neighbours: inside the
    // corner's own wedge
    Some(Pt { x: v.x + (to_prev.x + to_next.x) / 6.0, y: v.y + (to_prev.y + to_next.y) / 6.0 })
}

impl Geom {
    fn map(&self, aff: Aff) -> Geom {
        Geom {
            subs: self
                .subs
                .iter()
                .map(|sub| Sub { start: aff.apply(sub.start), segs: sub.segs.iter().map(|seg| seg.map(aff)).collect(), closed: sub.closed })
                .collect(),
        }
    }

    fn is_empty(&self) -> bool {
        self.subs.iter().all(|sub| sub.segs.is_empty())
    }

    /// The box the geometry covers, exact for lines and cubics.
    fn bbox(&self) -> Option<(Pt, Pt)> {
        let mut min = Pt { x: f64::INFINITY, y: f64::INFINITY };
        let mut max = Pt { x: f64::NEG_INFINITY, y: f64::NEG_INFINITY };
        let mut any = false;
        for sub in &self.subs {
            if sub.segs.is_empty() {
                continue;
            }
            any = true;
            let mut from = sub.start;
            let mut grow = |p: Pt| {
                min.x = min.x.min(p.x);
                min.y = min.y.min(p.y);
                max.x = max.x.max(p.x);
                max.y = max.y.max(p.y);
            };
            grow(from);
            for seg in &sub.segs {
                match *seg {
                    Seg::Line(p) => grow(p),
                    Seg::Cubic(c1, c2, p) => {
                        let mut ts = cubic_extrema(from.x, c1.x, c2.x, p.x);
                        ts.extend(cubic_extrema(from.y, c1.y, c2.y, p.y));
                        for t in ts {
                            grow(Pt { x: cubic_at(from.x, c1.x, c2.x, p.x, t), y: cubic_at(from.y, c1.y, c2.y, p.y, t) });
                        }
                    }
                }
                from = seg.end();
            }
        }
        any.then_some((min, max))
    }

    /// The contour as a closed polygon, each cubic in `steps` lines.
    fn polygon(&self, index: usize, steps: usize) -> Vec<Pt> {
        let sub = &self.subs[index];
        let mut points = vec![sub.start];
        let mut from = sub.start;
        for seg in &sub.segs {
            match *seg {
                Seg::Line(p) => points.push(p),
                Seg::Cubic(c1, c2, p) => {
                    for step in 1..=steps {
                        let t = step as f64 / steps as f64;
                        points.push(Pt { x: cubic_at(from.x, c1.x, c2.x, p.x, t), y: cubic_at(from.y, c1.y, c2.y, p.y, t) });
                    }
                }
            }
            from = seg.end();
        }
        points.dedup_by(|a, b| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9);
        points
    }

    /// The same picture under the non-zero rule. An even-odd path is filled
    /// wherever an odd number of its contours lie around a point, so every
    /// second level of containment is a hole: each contour is turned to wind
    /// one way when it is filled and the other way when it is a hole. This is
    /// exact while no contour crosses another, which is how logos are drawn.
    fn to_nonzero(&self) -> Geom {
        let mut out = self.clone();
        if self.subs.len() < 2 {
            return out;
        }
        let polygons: Vec<Vec<Pt>> = (0..self.subs.len()).map(|i| self.polygon(i, 12)).collect();
        let areas: Vec<f64> = polygons.iter().map(|p| signed_area(p)).collect();
        for i in 0..self.subs.len() {
            if areas[i].abs() < 1e-12 {
                continue;
            }
            let Some(probe) = interior_point(&polygons[i]) else { continue };
            let around = (0..polygons.len()).filter(|&j| j != i && areas[j].abs() >= 1e-12 && contains(&polygons[j], probe)).count();
            if (areas[i] > 0.0) != (around % 2 == 0) {
                out.subs[i].reverse();
            }
        }
        out
    }
}

// =============================================================================
// Numbers and path data
// =============================================================================

/// A number as SVG writes it, and what follows it. A second `.` starts a new
/// number (`1.5.5` is `1.5` and `.5`), so does a second sign.
fn split_number(text: &str) -> Option<(f64, &str)> {
    let bytes = text.as_bytes();
    let digit = |at: usize| matches!(bytes.get(at), Some(b'0'..=b'9'));
    let mut at = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let mut digits = 0;
    while digit(at) {
        at += 1;
        digits += 1;
    }
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        while digit(at) {
            at += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    let mut end = at;
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        let mut exponent = at + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        if digit(exponent) {
            end = exponent;
            while digit(end + 1) {
                end += 1;
            }
            end += 1;
        }
    }
    let value = text[..end].parse().ok()?;
    Some((value, &text[end..]))
}

/// A length in user units: a number, with a unit when it has one. A
/// percentage is so much of `whole`.
fn length(text: &str, whole: f64) -> Option<f64> {
    let (value, unit) = split_number(text.trim())?;
    Some(match unit.trim().to_ascii_lowercase().as_str() {
        "" | "px" => value,
        "%" => value / 100.0 * whole,
        "pt" => value * 4.0 / 3.0,
        "pc" => value * 16.0,
        "in" => value * 96.0,
        "cm" => value * 96.0 / 2.54,
        "mm" => value * 96.0 / 25.4,
        "q" => value * 96.0 / 101.6,
        "em" | "rem" => value * 16.0,
        "ex" => value * 8.0,
        _ => return None,
    })
}

/// An argument of a `transform` list: a number, or an angle when the
/// function takes one.
fn argument(text: &str, angle: bool) -> Option<f64> {
    let (value, unit) = split_number(text.trim())?;
    Some(match unit.trim().to_ascii_lowercase().as_str() {
        "" | "px" | "deg" => value,
        "rad" if angle => value.to_degrees(),
        "grad" if angle => value * 0.9,
        "turn" if angle => value * 360.0,
        _ => return None,
    })
}

/// A `transform` attribute: the functions in order, each applied to what the
/// ones before it produced.
fn parse_transform(text: &str) -> Option<Aff> {
    let mut total = Aff::IDENTITY;
    let mut rest = text;
    while !rest.trim().is_empty() {
        rest = rest.trim_start();
        let open = rest.find('(')?;
        let function = rest[..open].trim().to_ascii_lowercase();
        let close = open + rest[open..].find(')')?;
        let takes_angle = matches!(function.as_str(), "rotate" | "skewx" | "skewy");
        let args: Vec<f64> = rest[open + 1..close]
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|part| !part.is_empty())
            .map(|part| argument(part, takes_angle))
            .collect::<Option<Vec<f64>>>()?;
        rest = &rest[close + 1..];
        // a list applies its last function first
        total = match (function.as_str(), args.as_slice()) {
            ("matrix", [a, b, c, d, e, f]) => Aff { a: *a, b: *b, c: *c, d: *d, e: *e, f: *f },
            ("translate", [tx]) => Aff::translate(*tx, 0.0),
            ("translate", [tx, ty]) => Aff::translate(*tx, *ty),
            ("scale", [s]) => Aff::scale(*s, *s),
            ("scale", [sx, sy]) => Aff::scale(*sx, *sy),
            ("rotate", [angle]) => Aff::rotate(angle.to_radians(), 0.0, 0.0),
            ("rotate", [angle, cx, cy]) => Aff::rotate(angle.to_radians(), *cx, *cy),
            ("skewx", [angle]) => Aff { c: angle.to_radians().tan(), ..Aff::IDENTITY },
            ("skewy", [angle]) => Aff { b: angle.to_radians().tan(), ..Aff::IDENTITY },
            _ => return None,
        }
        .then(total);
    }
    Some(total)
}

/// Reads the tokens of a path one by one.
struct Scan<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Scan<'a> {
    fn skip_separator(&mut self) {
        while matches!(self.text.as_bytes().get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r' | b',')) {
            self.at += 1;
        }
    }

    fn done(&self) -> bool {
        self.at >= self.text.len()
    }

    /// A command letter, when the next token is one.
    fn command(&mut self) -> Option<char> {
        self.skip_separator();
        let c = self.text[self.at..].chars().next()?;
        if c.is_ascii_alphabetic() {
            self.at += 1;
            Some(c)
        } else {
            None
        }
    }

    fn number(&mut self) -> Option<f64> {
        self.skip_separator();
        if self.done() {
            return None;
        }
        let (value, rest) = split_number(&self.text[self.at..])?;
        self.at = self.text.len() - rest.len();
        Some(value)
    }

    /// An arc flag: one character, `0` or `1`.
    fn flag(&mut self) -> Option<bool> {
        self.skip_separator();
        match self.text.as_bytes().get(self.at) {
            Some(b'0') => {
                self.at += 1;
                Some(false)
            }
            Some(b'1') => {
                self.at += 1;
                Some(true)
            }
            _ => None,
        }
    }

    fn pair(&mut self, origin: Pt) -> Option<Pt> {
        let x = self.number()?;
        let y = self.number()?;
        Some(Pt { x: origin.x + x, y: origin.y + y })
    }

    fn two(&mut self, origin: Pt) -> Option<(Pt, Pt)> {
        let a = self.pair(origin)?;
        let b = self.pair(origin)?;
        Some((a, b))
    }

    fn three(&mut self, origin: Pt) -> Option<(Pt, Pt, Pt)> {
        let a = self.pair(origin)?;
        let b = self.pair(origin)?;
        let c = self.pair(origin)?;
        Some((a, b, c))
    }
}

/// The point that mirrors `last` through `from`: the control a smooth curve
/// takes from the curve before it.
fn reflect(from: Pt, last: Option<Pt>) -> Pt {
    last.map(|c| Pt { x: 2.0 * from.x - c.x, y: 2.0 * from.y - c.y }).unwrap_or(from)
}

/// A quadratic curve written as the cubic that is the same curve.
fn cubic_of(from: Pt, control: Pt, to: Pt) -> Seg {
    let third = |a: f64, b: f64| a + (b - a) * 2.0 / 3.0;
    Seg::Cubic(
        Pt { x: third(from.x, control.x), y: third(from.y, control.y) },
        Pt { x: third(to.x, control.x), y: third(to.y, control.y) },
        to,
    )
}

/// Reads a `d` attribute: every command of the path grammar, relative and
/// absolute, with coordinates repeated under one command. `None` for a `d`
/// that is not a path.
fn parse_path(d: &str) -> Option<Geom> {
    let mut s = Scan { text: d, at: 0 };
    let mut geom = Geom::default();
    let mut cur = Pt { x: 0.0, y: 0.0 };
    let mut start = cur;
    let mut cubic: Option<Pt> = None;
    let mut quad: Option<Pt> = None;
    let mut cmd = ' ';
    // a segment goes to the last contour and moves the current point
    macro_rules! push {
        ($seg:expr) => {{
            let seg = $seg;
            cur = seg.end();
            if let Some(last) = geom.subs.last_mut() {
                last.segs.push(seg);
            }
        }};
    }
    loop {
        if let Some(c) = s.command() {
            cmd = c;
        } else if cmd == 'z' || cmd == 'Z' {
            // nothing follows a close but a command
            break;
        }
        s.skip_separator();
        if s.done() {
            break;
        }
        let origin = if cmd.is_ascii_lowercase() { cur } else { Pt { x: 0.0, y: 0.0 } };
        match cmd.to_ascii_uppercase() {
            'M' => {
                let p = s.pair(origin)?;
                cur = p;
                start = p;
                geom.subs.push(Sub { start: p, segs: Vec::new(), closed: false });
                cubic = None;
                quad = None;
                // coordinates repeated under a move are lines
                cmd = if cmd == 'm' { 'l' } else { 'L' };
            }
            'L' => {
                let p = s.pair(origin)?;
                push!(Seg::Line(p));
                cubic = None;
                quad = None;
            }
            'H' => {
                let x = s.number()?;
                push!(Seg::Line(Pt { x: origin.x + x, y: cur.y }));
                cubic = None;
                quad = None;
            }
            'V' => {
                let y = s.number()?;
                push!(Seg::Line(Pt { x: cur.x, y: origin.y + y }));
                cubic = None;
                quad = None;
            }
            'C' => {
                let (c1, c2, p) = s.three(origin)?;
                push!(Seg::Cubic(c1, c2, p));
                cubic = Some(c2);
                quad = None;
            }
            'S' => {
                let (c2, p) = s.two(origin)?;
                let c1 = reflect(cur, cubic);
                push!(Seg::Cubic(c1, c2, p));
                cubic = Some(c2);
            }
            'Q' => {
                let (control, p) = s.two(origin)?;
                push!(cubic_of(cur, control, p));
                quad = Some(control);
                cubic = None;
            }
            'T' => {
                let p = s.pair(origin)?;
                let control = reflect(cur, quad);
                push!(cubic_of(cur, control, p));
                quad = Some(control);
            }
            'A' => {
                let rx = s.number()?.abs();
                let ry = s.number()?.abs();
                let rotation = s.number()?;
                let large = s.flag()?;
                let sweep = s.flag()?;
                let p = s.pair(origin)?;
                for (x, y) in arc_to_points(cur.x, cur.y, rx, ry, rotation, large, sweep, p.x, p.y) {
                    push!(Seg::Line(Pt { x, y }));
                }
                if cur != p {
                    push!(Seg::Line(p));
                }
                cubic = None;
                quad = None;
            }
            'Z' => {
                if let Some(last) = geom.subs.last_mut() {
                    last.closed = true;
                }
                cur = start;
                cubic = None;
                quad = None;
            }
            _ => return None,
        }
    }
    Some(geom)
}

// =============================================================================
// Shapes
// =============================================================================

fn rounded_rect(x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64) -> Sub {
    let (left, top, right, bottom) = (x, y, x + w, y + h);
    let start = Pt { x: left + rx, y: top };
    // each corner: the line that reaches it, then the quarter arc that leaves it
    let corners = [
        (Pt { x: right - rx, y: top }, Pt { x: right, y: top + ry }),
        (Pt { x: right, y: bottom - ry }, Pt { x: right - rx, y: bottom }),
        (Pt { x: left + rx, y: bottom }, Pt { x: left, y: bottom - ry }),
        (Pt { x: left, y: top + ry }, start),
    ];
    let mut segs = Vec::new();
    for (to, corner) in corners {
        segs.push(Seg::Line(to));
        segs.extend(arc_to_points(to.x, to.y, rx, ry, 0.0, false, true, corner.x, corner.y).into_iter().map(|(x, y)| Seg::Line(Pt { x, y })));
    }
    Sub { start, segs, closed: true }
}

/// The geometry of one shape in its own user space. `None` for a shape that
/// cannot be read (a `d` that is no path, a width that is not a number); an
/// empty geometry for one that has no extent.
fn shape_geometry(name: &str, el: &Elem) -> Option<Geom> {
    if name == "path" {
        return parse_path(el.attr("d")?);
    }
    if name == "line" {
        let point = |keys: (&str, &str)| -> Option<Pt> {
            Some(Pt { x: length(el.attr(keys.0)?, 0.0)?, y: length(el.attr(keys.1)?, 0.0)? })
        };
        return Some(Geom { subs: vec![Sub { start: point(("x1", "y1"))?, segs: vec![Seg::Line(point(("x2", "y2"))?)], closed: false }] });
    }
    if matches!(name, "polyline" | "polygon") {
        let numbers: Vec<f64> = el
            .attr("points")?
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|part| !part.is_empty())
            .map(|part| length(part, 0.0))
            .collect::<Option<Vec<f64>>>()?;
        let mut subs: Vec<Sub> = Vec::new();
        for pair in numbers.chunks(2) {
            if pair.len() == 2 {
                let p = Pt { x: pair[0], y: pair[1] };
                match subs.last_mut() {
                    Some(sub) => sub.segs.push(Seg::Line(p)),
                    None => subs.push(Sub { start: p, segs: Vec::new(), closed: false }),
                }
            }
        }
        if name == "polygon" {
            if let Some(sub) = subs.last_mut() {
                sub.closed = true;
            }
        }
        return Some(Geom { subs });
    }
    let number = |key: &str| el.attr(key).and_then(|v| length(v, 0.0));
    match name {
        "rect" => {
            let (x, y) = (number("x").unwrap_or(0.0), number("y").unwrap_or(0.0));
            let w = number("width").filter(|w| *w > 0.0)?;
            let h = number("height").filter(|h| *h > 0.0)?;
            // one radius given names both; neither is a sharp corner
            let (rx, ry) = (
                number("rx").or_else(|| number("ry")).unwrap_or(0.0).min(w / 2.0),
                number("ry").or_else(|| number("rx")).unwrap_or(0.0).min(h / 2.0),
            );
            if rx > 0.0 && ry > 0.0 {
                return Some(Geom { subs: vec![rounded_rect(x, y, w, h, rx, ry)] });
            }
            // sharp corners: the four sides
            let start = Pt { x, y };
            Some(Geom { subs: vec![Sub { start, segs: vec![Seg::Line(Pt { x: x + w, y }), Seg::Line(Pt { x: x + w, y: y + h }), Seg::Line(Pt { x, y: y + h })], closed: true }] })
        }
        "circle" | "ellipse" => {
            let (cx, cy) = (number("cx").unwrap_or(0.0), number("cy").unwrap_or(0.0));
            let rx = if name == "circle" { number("r")? } else { number("rx").or_else(|| number("ry"))? };
            let ry = if name == "circle" { rx } else { number("ry").or_else(|| number("rx"))? };
            if rx <= 0.0 || ry <= 0.0 {
                return Some(Geom::default());
            }
            let start = Pt { x: cx + rx, y: cy };
            let opposite = Pt { x: cx - rx, y: cy };
            let half = |from: Pt, to: Pt| arc_to_points(from.x, from.y, rx, ry, 0.0, false, true, to.x, to.y).into_iter().map(|(x, y)| Seg::Line(Pt { x, y }));
            let mut segs: Vec<Seg> = half(start, opposite).collect();
            segs.extend(half(opposite, start));
            Some(Geom { subs: vec![Sub { start, segs, closed: true }] })
        }
        _ => None,
    }
}

// =============================================================================
// Paint
// =============================================================================

#[derive(Clone, Debug, PartialEq)]
enum Paint {
    None,
    Current,
    Color(String),
    /// A paint server of the document by id, with the colour the file names
    /// for when the server is missing.
    Url(String, Option<String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    NonZero,
    EvenOdd,
}

#[derive(Clone, Debug, PartialEq)]
struct Inherit {
    fill: Paint,
    fill_opacity: f64,
    fill_rule: Rule,
    stroke: Paint,
    stroke_opacity: f64,
    stroke_width: f64,
    linecap: &'static str,
    linejoin: &'static str,
    dash: Option<Vec<f64>>,
    /// What `currentColor` is here.
    color: String,
    visible: bool,
}

impl Inherit {
    fn initial() -> Inherit {
        Inherit {
            fill: Paint::Color("black".to_string()),
            fill_opacity: 1.0,
            fill_rule: Rule::NonZero,
            stroke: Paint::None,
            stroke_opacity: 1.0,
            stroke_width: 1.0,
            // the weight the engine always drew: round, unless the file says otherwise
            linecap: "round",
            linejoin: "round",
            dash: None,
            color: "black".to_string(),
            visible: true,
        }
    }
}

/// The properties the interpreter reads, as they are written in a `style`
/// attribute or in a style sheet.
const PROPERTIES: [&str; 19] = [
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-opacity",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-dasharray",
    "opacity",
    "color",
    "visibility",
    "display",
    "transform",
    "clip-path",
    "mask",
    "filter",
    "stop-color",
    "stop-opacity",
];

/// The CSS colours the engine's own `parse_color` does not name.
fn named_color(name: &str) -> Option<&'static str> {
    Some(match name.to_ascii_lowercase().as_str() {
        "black" => "#000000",
        "white" => "#ffffff",
        "red" => "#ff0000",
        "green" => "#008000",
        "lime" => "#00ff00",
        "blue" => "#0000ff",
        "yellow" => "#ffff00",
        "cyan" | "aqua" => "#00ffff",
        "magenta" | "fuchsia" => "#ff00ff",
        "orange" => "#ffa500",
        "purple" => "#800080",
        "gold" => "#ffd700",
        "grey" | "gray" => "#808080",
        "silver" => "#c0c0c0",
        "maroon" => "#800000",
        "olive" => "#808000",
        "navy" => "#000080",
        "teal" => "#008080",
        "indigo" => "#4b0082",
        "violet" => "#ee82ee",
        "pink" => "#ffc0cb",
        "brown" => "#a52a2a",
        "crimson" => "#dc143c",
        "tomato" => "#ff6347",
        "coral" => "#ff7f50",
        "orangered" => "#ff4500",
        "chocolate" => "#d2691e",
        "salmon" => "#fa8072",
        "khaki" => "#f0e68c",
        "ivory" => "#fffff0",
        "lavender" => "#e6e6fa",
        "lightgray" | "lightgrey" => "#d3d3d3",
        "darkgray" | "darkgrey" => "#a9a9a9",
        "dimgray" | "dimgrey" => "#696969",
        "transparent" => "#00000000",
        _ => return None,
    })
}

/// A colour as the backends take it, its alpha folded in: `#rrggbb` when it
/// is opaque, `#rrggbbaa` when it is not.
fn solid(color: &str, alpha: f64) -> String {
    let color = color.trim();
    let (r, g, b, a) = match named_color(color) {
        Some(hex) => parse_color(hex),
        None => parse_color(color),
    };
    let composed = ((a as f64 / 255.0) * alpha.clamp(0.0, 1.0) * 255.0).round().clamp(0.0, 255.0) as u8;
    if composed == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{composed:02x}")
    }
}

fn parse_paint(value: &str) -> Paint {
    let value = value.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("none") {
        return Paint::None;
    }
    if value.len() >= 4 && value[..4].eq_ignore_ascii_case("url(") {
        let rest = &value[4..];
        let Some(close) = rest.find(')') else {
            return Paint::Color("black".to_string());
        };
        let id = rest[..close].trim().trim_matches(|c| c == '"' || c == '\'').trim_start_matches('#').to_string();
        let fallback = rest[close + 1..].trim();
        let fallback = if fallback.is_empty() { None } else { Some(fallback.to_string()) };
        return Paint::Url(id, fallback);
    }
    if value.eq_ignore_ascii_case("currentColor") {
        return Paint::Current;
    }
    Paint::Color(value.to_string())
}

/// A number from 0 to 1, as a number or a percentage.
fn parse_factor(value: &str) -> Option<f64> {
    let value = value.trim();
    let factor = match value.strip_suffix('%') {
        Some(percent) => percent.trim().parse::<f64>().ok()? / 100.0,
        None => value.parse::<f64>().ok()?,
    };
    Some(factor.clamp(0.0, 1.0))
}

fn parse_dash(value: &str) -> Option<Vec<f64>> {
    let pattern: Vec<f64> = value
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(|part| length(part, 0.0))
        .collect::<Option<Vec<f64>>>()?;
    if pattern.is_empty() || pattern.iter().all(|d| *d == 0.0) {
        return None;
    }
    // an odd count is the list twice, as the format says
    Some(if pattern.len() % 2 == 1 {
        let twice = pattern.clone();
        pattern.into_iter().chain(twice).collect()
    } else {
        pattern
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spread {
    Pad,
    Reflect,
    Repeat,
}

#[derive(Clone, Debug, PartialEq)]
enum GradientKind {
    Linear { from: Pt, to: Pt },
    Radial { centre: Pt, radius: f64, focal: Pt },
}

/// A paint server of the document, its coordinates in gradient units.
#[derive(Clone, Debug, PartialEq)]
struct Gradient {
    kind: GradientKind,
    /// Coordinates in fractions of the painted shape's box (`true`, the
    /// format's default) or in user units.
    bbox: bool,
    transform: Aff,
    spread: Spread,
    /// Offset and colour with its own alpha folded in, by offset.
    stops: Vec<(f64, String)>,
}

/// What one fill is painted with, in device units.
#[derive(Clone, Debug, PartialEq)]
enum GradientPaint {
    Linear { stops: Vec<(f32, String)>, from: Pt, to: Pt },
    Radial { stops: Vec<(f32, String)>, centre: Pt, radius: f64 },
}

#[derive(Clone, Debug, PartialEq)]
enum Fill {
    Solid(String),
    Gradient(GradientPaint),
}

#[derive(Clone, Debug, PartialEq)]
enum Op {
    Fill { geom: Geom, fill: Fill },
    Stroke { geom: Geom, color: String, width: f64, dash: Vec<f64>, cap: &'static str, join: &'static str },
}

fn last_stop(stops: &[(f32, String)]) -> Fill {
    Fill::Solid(stops.last().map(|(_, color)| color.clone()).unwrap_or_else(|| "#000000".to_string()))
}

impl Gradient {
    /// The paint in device units for a shape whose geometry is `user` in its
    /// own space, after the element's map `aff`.
    fn paint(&self, user: &Geom, aff: Aff, alpha: f64, report: &mut SvgDrawReport, element: &'static str) -> Fill {
        if self.spread != Spread::Pad {
            report.skip(Impact::Approximated, element, "a spread method other than pad is drawn as pad");
        }
        let stops: Vec<(f32, String)> = self.stops.iter().map(|(at, color)| (*at as f32, solid(color, alpha))).collect();
        // the shape's box, when the gradient is written in fractions of it
        let bbox = if self.bbox { user.bbox() } else { None };
        let to_device = |p: Pt| {
            let p = self.transform.apply(p);
            aff.apply(match bbox {
                Some((min, max)) => Pt { x: min.x + p.x * (max.x - min.x), y: min.y + p.y * (max.y - min.y) },
                None => p,
            })
        };
        let mut linear = self.transform.linear();
        if let Some((min, max)) = bbox {
            linear = linear.then(Aff::scale(max.x - min.x, max.y - min.y));
        }
        let linear = linear.then(aff.linear());
        match self.kind {
            GradientKind::Linear { from, to } => {
                let (from, to) = (to_device(from), to_device(to));
                // a gradient of no length paints the last colour, as the format says
                if (from.x - to.x).hypot(from.y - to.y) < 1e-9 {
                    return last_stop(&stops);
                }
                Fill::Gradient(GradientPaint::Linear { stops, from, to })
            }
            GradientKind::Radial { centre, focal, radius } => {
                let centre = to_device(centre);
                let radius = radius * linear.growth();
                if radius <= 1e-9 {
                    return last_stop(&stops);
                }
                let (c, f) = (self.transform.apply(centre), self.transform.apply(focal));
                if (c.x - f.x).hypot(c.y - f.y) > 1e-9 {
                    report.skip(Impact::Approximated, element, "the focal point of a radial gradient is ignored");
                }
                if !linear.is_similarity() {
                    report.skip(Impact::Approximated, element, "an elliptical radial gradient is drawn as a circle");
                }
                Fill::Gradient(GradientPaint::Radial { stops, centre, radius })
            }
        }
    }
}

// =============================================================================
// Style sheets
// =============================================================================

struct CssRule {
    tag: Option<String>,
    class: Option<String>,
    id: Option<String>,
    specificity: u32,
    props: Vec<(String, String)>,
}

impl CssRule {
    fn matches(&self, tag: &str, id: Option<&str>, classes: &[&str]) -> bool {
        self.tag.as_deref().is_none_or(|t| t == tag)
            && self.id.as_deref().is_none_or(|i| Some(i) == id)
            && self.class.as_deref().is_none_or(|c| classes.contains(&c))
    }
}

/// The `property: value` pairs of a style sheet body or of a `style`
/// attribute, only those the interpreter reads.
fn declarations(text: &str) -> Vec<(String, String)> {
    text.split(';')
        .filter_map(|part| {
            let (name, value) = part.split_once(':')?;
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim();
            (!value.is_empty() && PROPERTIES.contains(&name.as_str())).then(|| (name, value.to_string()))
        })
        .collect()
}

/// One selector of a tag, a class and an id (`path.x#y`, `.x`, `*`), with
/// its specificity. `None` for a selector of any other kind.
fn simple_selector(selector: &str) -> Option<(Option<String>, Option<String>, Option<String>, u32)> {
    let name = |rest: &str| -> String { rest.chars().take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_')).collect() };
    let mut rest = selector.strip_prefix('*').unwrap_or(selector);
    let (mut tag, mut class, mut id, mut specificity) = (None, None, None, 0u32);
    let named = name(rest);
    if !named.is_empty() {
        tag = Some(named.to_ascii_lowercase());
        specificity += 1;
        rest = &rest[named.len()..];
    }
    loop {
        let (is_class, tail) = match rest.strip_prefix('.') {
            Some(tail) => (true, tail),
            None => match rest.strip_prefix('#') {
                Some(tail) => (false, tail),
                None => break,
            },
        };
        let named = name(tail);
        let len = named.len();
        if named.is_empty() {
            return None;
        }
        if is_class {
            if class.replace(named).is_some() {
                return None;
            }
            specificity += 10;
        } else {
            if id.replace(named).is_some() {
                return None;
            }
            specificity += 100;
        }
        rest = &tail[len..];
    }
    rest.is_empty().then_some((tag, class, id, specificity))
}

/// The rules of one `<style>` element: blocks of `selector { … }`, a rule
/// per selector of the list. At-rules are skipped.
fn parse_css(text: &str) -> Vec<CssRule> {
    let text = strip_comments(text);
    let mut rules = Vec::new();
    let mut rest = text.as_str();
    while let Some(open) = rest.find('{') {
        // a block never closed is read as an empty one
        let close = matching_brace(rest, open).max(open + 1);
        let selectors = rest[..open].trim();
        if !selectors.starts_with('@') {
            let props = declarations(&rest[open + 1..close]);
            if !props.is_empty() {
                for selector in selectors.split(',') {
                    if let Some((tag, class, id, specificity)) = simple_selector(selector.trim()) {
                        rules.push(CssRule { tag, class, id, specificity, props: props.clone() });
                    }
                }
            }
        }
        if close + 1 >= rest.len() {
            break;
        }
        rest = &rest[close + 1..];
    }
    rules
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("/*") {
        out.push_str(&rest[..at]);
        let Some(end) = rest[at..].find("*/") else {
            return out;
        };
        rest = &rest[at + end + 2..];
    }
    out.push_str(rest);
    out
}

/// The `}` that closes the `{` at `open`.
fn matching_brace(text: &str, open: usize) -> usize {
    let mut depth = 0usize;
    for (at, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return open + at;
                }
            }
            _ => {}
        }
    }
    text.len().saturating_sub(1)
}

// =============================================================================
// The walk
// =============================================================================

/// The element's name for a report.
fn kind(name: &str) -> &'static str {
    match name {
        "path" => "path",
        "rect" => "rect",
        "circle" => "circle",
        "ellipse" => "ellipse",
        "line" => "line",
        "polyline" => "polyline",
        "polygon" => "polygon",
        "use" => "use",
        "text" => "text",
        "image" => "image",
        "foreignobject" => "foreignObject",
        _ => "svg",
    }
}

/// The viewBox as `x y width height`; `None` when it is not four numbers.
fn view_box(text: &str) -> Option<(f64, f64, f64, f64)> {
    let numbers: Vec<f64> = text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|part| !part.is_empty())
        .map(|part| part.parse().ok())
        .collect::<Option<Vec<f64>>>()?;
    match numbers.as_slice() {
        [x, y, w, h] => Some((*x, *y, *w, *h)),
        _ => None,
    }
}

/// The viewport of the root: its viewBox, else what its `width` and `height`
/// say, else the 24 the engine always assumed. `None` when it has no extent.
fn viewport(root: &Elem) -> Option<(f64, f64, f64, f64)> {
    if let Some(vb) = root.attr("viewBox").and_then(view_box).filter(|vb| vb.2 > 0.0 && vb.3 > 0.0) {
        return Some(vb);
    }
    match (root.attr("width").and_then(|v| length(v, 0.0)), root.attr("height").and_then(|v| length(v, 0.0))) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => Some((0.0, 0.0, w, h)),
        _ => Some((0.0, 0.0, 24.0, 24.0)),
    }
}

/// What an element's children start from: their parent's paint with the
/// element's own over it.
fn child_inherit(el: &Elem, props: &HashMap<String, String>, parent: &Inherit) -> Inherit {
    let mut inherit = parent.clone();
    let value = |key: &str| props.get(key).cloned().or_else(|| el.attr(key).map(str::to_string));
    if let Some(v) = value("fill") {
        inherit.fill = parse_paint(&v);
    }
    if let Some(v) = value("fill-opacity").and_then(|v| parse_factor(&v)) {
        inherit.fill_opacity = v;
    }
    if let Some(v) = value("fill-rule") {
        inherit.fill_rule = if v.trim().eq_ignore_ascii_case("evenodd") { Rule::EvenOdd } else { Rule::NonZero };
    }
    if let Some(v) = value("stroke") {
        inherit.stroke = parse_paint(&v);
    }
    if let Some(v) = value("stroke-opacity").and_then(|v| parse_factor(&v)) {
        inherit.stroke_opacity = v;
    }
    if let Some(v) = value("stroke-width").and_then(|v| length(&v, 0.0)) {
        inherit.stroke_width = v;
    }
    if let Some(v) = value("stroke-linecap") {
        inherit.linecap = match v.trim() {
            "butt" => "butt",
            "square" => "square",
            _ => "round",
        };
    }
    if let Some(v) = value("stroke-linejoin") {
        inherit.linejoin = match v.trim() {
            "miter" | "miter-clip" | "arcs" => "miter",
            "bevel" => "bevel",
            _ => "round",
        };
    }
    if let Some(v) = value("stroke-dasharray") {
        inherit.dash = if v.trim().eq_ignore_ascii_case("none") { None } else { parse_dash(&v) };
    }
    if let Some(v) = value("color").filter(|v| !v.trim().is_empty()) {
        inherit.color = v;
    }
    if matches!(value("visibility").as_deref().map(str::trim), Some("hidden" | "collapse")) {
        inherit.visible = false;
    }
    inherit
}

struct Resolver<'a> {
    tree: &'a Tree,
    css: Vec<CssRule>,
    /// The width and height of the viewBox.
    viewport: Pt,
    report: SvgDrawReport,
    ops: Vec<Op>,
}

impl<'a> Resolver<'a> {
    /// The element's effective properties: its attributes, the rules of the
    /// style sheets that select it, and its own `style`, the later two over
    /// the earlier.
    fn properties(&self, index: usize) -> HashMap<String, String> {
        let el = &self.tree.elems[index];
        let mut found: Vec<(u32, usize, &str, String)> = Vec::new();
        for (order, (key, value)) in el.attrs.iter().enumerate() {
            if PROPERTIES.contains(&key.as_str()) {
                found.push((1, order, key.as_str(), value.clone()));
            }
        }
        let classes: Vec<&str> = el.attr("class").map(|c| c.split_whitespace().collect()).unwrap_or_default();
        let id = el.attr("id");
        for (order, rule) in self.css.iter().enumerate() {
            if rule.matches(&el.name, id, &classes) {
                for (key, value) in &rule.props {
                    found.push((10 + rule.specificity, order, key.as_str(), value.clone()));
                }
            }
        }
        let own = el.attr("style").map(declarations).unwrap_or_default();
        for (order, (key, value)) in own.iter().enumerate() {
            found.push((1000, order, key.as_str(), value.clone()));
        }
        found.sort_by_key(|(weight, order, _, _)| (*weight, *order));
        let mut props = HashMap::new();
        for (_, _, key, value) in found {
            props.insert(key.to_string(), value);
        }
        props
    }

    fn walk(&mut self, index: usize, aff: Aff, inherit: &Inherit, opacity: f64, visiting: &mut Vec<usize>) {
        let tree = self.tree;
        let el = &tree.elems[index];
        let name = el.name.as_str();
        // defined to be referred to, not drawn where they stand
        if matches!(
            name,
            "defs" | "symbol" | "clippath" | "mask" | "marker" | "pattern" | "style" | "title" | "desc" | "metadata"
                | "lineargradient" | "radialgradient" | "filter" | "script" | "font" | "font-face" | "view"
                | "animate" | "animatetransform" | "animatemotion" | "set"
        ) {
            return;
        }
        let props = self.properties(index);
        if props.get("display").is_some_and(|v| v.trim().eq_ignore_ascii_case("none")) {
            return;
        }
        let opacity = opacity * props.get("opacity").and_then(|v| parse_factor(v)).unwrap_or(1.0);
        if opacity <= 0.0 {
            return;
        }
        let mut aff = aff;
        if let Some(map) = props.get("transform").and_then(|t| parse_transform(t)) {
            // its own map first, in the space it stands in; then everything above it
            aff = map.then(aff);
        }
        let inherit = child_inherit(el, &props, inherit);
        if !inherit.visible {
            return;
        }
        let before = self.ops.len();
        match name {
            "g" | "a" | "switch" => {}
            "svg" => {
                // a nested viewport has a place of its own; the root is the fit itself
                if index != 0 {
                    let (x, y) = (el.attr("x").and_then(|v| length(v, 0.0)).unwrap_or(0.0), el.attr("y").and_then(|v| length(v, 0.0)).unwrap_or(0.0));
                    let (w, h) = (el.attr("width").and_then(|v| length(v, 0.0)), el.attr("height").and_then(|v| length(v, 0.0)));
                    // its viewBox fitted into it, at its place in the parent's space
                    let local = match (el.attr("viewBox").and_then(view_box), w, h) {
                        (Some(vb), Some(w), Some(h)) if vb.2 > 0.0 && vb.3 > 0.0 && w > 0.0 && h > 0.0 => {
                            let s = (w / vb.2).min(h / vb.3);
                            Aff::translate(-vb.0, -vb.1).then(Aff::scale(s, s)).then(Aff::translate(x, y))
                        }
                        _ => Aff::translate(x, y),
                    };
                    aff = local.then(aff);
                }
            }
            "use" => {
                self.reference(el, aff, &inherit, opacity, visiting);
                return;
            }
            "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => self.shape(el, aff, &inherit, opacity, &props),
            "text" | "image" | "foreignobject" => self.report.skip(Impact::Lost, kind(name), "this element is not drawn"),
            _ => {}
        }
        for &child in &el.children {
            self.walk(child, aff, &inherit, opacity, visiting);
        }
        if opacity < 1.0 && self.ops.len() - before >= 2 {
            self.report.skip(Impact::Approximated, kind(name), "the opacity of a group is folded into its shapes, which double where they overlap");
        }
    }

    /// A `<use>`: the element it names, drawn here with the paint and the
    /// place of the `use` itself.
    fn reference(&mut self, el: &Elem, aff: Aff, inherit: &Inherit, opacity: f64, visiting: &mut Vec<usize>) {
        let target = el.attr("href").map(str::trim);
        let Some(id) = target.and_then(|t| t.strip_prefix('#')) else {
            let outside = target.is_some_and(|t| !t.is_empty());
            let reason = if outside { "a reference outside the file is never followed" } else { "no reference to draw" };
            self.report.skip(Impact::Lost, "use", reason);
            return;
        };
        let Some(&index) = self.tree.ids.get(id) else {
            self.report.skip(Impact::Lost, "use", "the element it names is not in the file");
            return;
        };
        if visiting.contains(&index) {
            self.report.skip(Impact::Lost, "use", "a reference that comes back to itself");
            return;
        }
        let x = el.attr("x").and_then(|v| length(v, 0.0)).unwrap_or(0.0);
        let y = el.attr("y").and_then(|v| length(v, 0.0)).unwrap_or(0.0);
        visiting.push(index);
        self.walk(index, Aff::translate(x, y).then(aff), inherit, opacity, visiting);
        visiting.pop();
    }

    fn shape(&mut self, el: &Elem, aff: Aff, inherit: &Inherit, opacity: f64, props: &HashMap<String, String>) {
        let element = kind(&el.name);
        let effect = |key: &str| {
            props
                .get(key)
                .cloned()
                .or_else(|| el.attr(key).map(str::to_string))
                .filter(|v| !v.trim().eq_ignore_ascii_case("none"))
        };
        // unclipped or unmasked the shape would not be the picture: better missing than wrong
        if effect("clip-path").is_some() {
            self.report.skip(Impact::Lost, element, "a clip-path is not drawn, and the shape without it would not be the picture");
            return;
        }
        if effect("mask").is_some() {
            self.report.skip(Impact::Lost, element, "a mask is not drawn, and the shape without it would not be the picture");
            return;
        }
        if effect("filter").is_some() {
            self.report.skip(Impact::Approximated, element, "a filter is not drawn: the shape is drawn plain");
        }
        let Some(user) = shape_geometry(element, el) else { return };
        let device = user.map(aff);
        if device.is_empty() {
            return;
        }
        let fill_alpha = inherit.fill_opacity * opacity;
        // a line has no inside: its fill is nothing to draw
        if el.name != "line" && !matches!(inherit.fill, Paint::None) && fill_alpha > 0.0 {
            let geometry = if inherit.fill_rule == Rule::EvenOdd { device.to_nonzero() } else { device.clone() };
            if let Some(fill) = self.paint(&inherit.fill, &user, aff, inherit, fill_alpha, element) {
                self.ops.push(Op::Fill { geom: geometry, fill });
            }
        }
        let stroke_alpha = inherit.stroke_opacity * opacity;
        let growth = aff.growth();
        if !matches!(inherit.stroke, Paint::None) && stroke_alpha > 0.0 && inherit.stroke_width > 0.0 && growth > 0.0 {
            // a stroke of a gradient is drawn in the gradient's first colour
            let color = match &inherit.stroke {
                Paint::Url(id, fallback) => {
                    let named = self.gradient(id, 0).and_then(|gradient| gradient.stops.into_iter().next()).map(|(_, color)| color);
                    if named.is_some() {
                        self.report.skip(Impact::Approximated, element, "a stroke of a gradient is drawn in the gradient's first colour");
                    }
                    named.or_else(|| fallback.clone()).unwrap_or_else(|| "black".to_string())
                }
                Paint::Current => inherit.color.clone(),
                Paint::Color(color) => color.clone(),
                Paint::None => unreachable!("a stroke of none is not drawn"),
            };
            self.ops.push(Op::Stroke {
                geom: device,
                color: solid(&color, stroke_alpha),
                width: inherit.stroke_width * growth,
                dash: inherit.dash.iter().flat_map(|dash| dash.iter().map(|d| d * growth)).collect(),
                cap: inherit.linecap,
                join: inherit.linejoin,
            });
        }
    }

    fn paint(&mut self, paint: &Paint, user: &Geom, aff: Aff, inherit: &Inherit, alpha: f64, element: &'static str) -> Option<Fill> {
        match paint {
            Paint::None => None,
            Paint::Current => Some(Fill::Solid(solid(&inherit.color, alpha))),
            Paint::Color(color) => Some(Fill::Solid(solid(color, alpha))),
            Paint::Url(id, fallback) => match self.gradient(id, 0) {
                Some(gradient) => Some(gradient.paint(user, aff, alpha, &mut self.report, element)),
                None => {
                    self.report.skip(Impact::Approximated, element, "the gradient the fill names is not in the file: drawn in one colour");
                    Some(Fill::Solid(solid(fallback.as_deref().unwrap_or("black"), alpha)))
                }
            },
        }
    }

    /// The paint server of the document by id, with what it takes from the
    /// one it refers to.
    fn gradient(&self, id: &str, depth: usize) -> Option<Gradient> {
        if depth > 8 {
            return None;
        }
        let index = *self.tree.ids.get(id)?;
        let tree = self.tree;
        let el = &tree.elems[index];
        if !matches!(el.name.as_str(), "lineargradient" | "radialgradient") {
            return None;
        }
        let parent = el
            .attr("href")
            .and_then(|href| href.trim().strip_prefix('#'))
            .and_then(|parent| self.gradient(parent, depth + 1));
        let fallback = Gradient {
            kind: GradientKind::Linear { from: Pt { x: 0.0, y: 0.0 }, to: Pt { x: 1.0, y: 0.0 } },
            bbox: true,
            transform: Aff::IDENTITY,
            spread: Spread::Pad,
            stops: Vec::new(),
        };
        let referred = parent.is_some();
        let parent = parent.unwrap_or(fallback);
        let props = self.properties(index);
        let value = |key: &str| props.get(key).cloned().or_else(|| el.attr(key).map(str::to_string));
        let bbox = match value("gradientUnits").as_deref().map(str::trim) {
            Some("userSpaceOnUse") => false,
            Some("objectBoundingBox") => true,
            _ => parent.bbox,
        };
        let spread = match value("spreadMethod").as_deref().map(str::trim) {
            Some("reflect") => Spread::Reflect,
            Some("repeat") => Spread::Repeat,
            Some("pad") => Spread::Pad,
            _ => parent.spread,
        };
        let transform = value("gradientTransform").and_then(|t| parse_transform(&t)).unwrap_or(parent.transform);
        // a percentage of user units is a percentage of the viewport
        let (vw, vh) = (self.viewport.x, self.viewport.y);
        // a coordinate of the gradient: its own, else the default. A percentage is a
        // fraction of the shape's box there, and of the viewport in user units.
        let coordinate = |key: &str, default: f64, whole: f64| -> f64 {
            let text = value(key).map(|t| t.trim().to_string()).unwrap_or_default();
            match text.strip_suffix('%') {
                Some(percent) => percent.trim().parse::<f64>().ok().map(|n| n / 100.0 * if bbox { 1.0 } else { whole }),
                None if text.is_empty() => None,
                None if bbox => text.parse::<f64>().ok(),
                None => length(&text, whole),
            }
            .unwrap_or(default)
        };
        let radial = el.name == "radialgradient";
        let named = |keys: &[&str]| keys.iter().any(|key| value(key).is_some());
        // a gradient that names no place of its own draws where the one it refers to does
        let kind = match (radial, referred && !named(if radial { &["cx", "cy", "r", "fx", "fy"] } else { &["x1", "y1", "x2", "y2"] })) {
            (true, false) => {
                let (cx, cy) = (coordinate("cx", vw / 2.0, vw), coordinate("cy", vh / 2.0, vh));
                let diagonal = (vw * vw + vh * vh).sqrt() / std::f64::consts::SQRT_2;
                GradientKind::Radial {
                    focal: Pt { x: coordinate("fx", cx, vw), y: coordinate("fy", cy, vh) },
                    centre: Pt { x: cx, y: cy },
                    radius: coordinate("r", diagonal / 2.0, diagonal),
                }
            }
            (_, true) => parent.kind,
            _ => GradientKind::Linear {
                from: Pt { x: coordinate("x1", 0.0, vw), y: coordinate("y1", 0.0, vh) },
                to: Pt { x: coordinate("x2", if bbox { 1.0 } else { vw }, vw), y: coordinate("y2", 0.0, vh) },
            },
        };
        let mut stops = Vec::new();
        for &child in &el.children {
            let stop = &tree.elems[child];
            if stop.name != "stop" {
                continue;
            }
            let props = self.properties(child);
            let value = |key: &str| props.get(key).cloned().or_else(|| stop.attr(key).map(str::to_string));
            let offset = value("offset")
                .and_then(|t| {
                    let t = t.trim();
                    t.strip_suffix('%').and_then(|p| p.trim().parse::<f64>().ok()).map(|n| n / 100.0).or_else(|| t.parse::<f64>().ok())
                })
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            let color = value("stop-color").unwrap_or_else(|| "black".to_string());
            let alpha = value("stop-opacity").and_then(|t| parse_factor(&t)).unwrap_or(1.0);
            stops.push((offset, solid(&color, alpha)));
        }
        if stops.is_empty() {
            stops = parent.stops;
        }
        stops.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        Some(Gradient { kind, bbox, transform, spread, stops })
    }
}

// =============================================================================
// Entry
// =============================================================================

/// Everything the file draws, resolved into device units for the box
/// (`x`, `y`, `width`, `height`), and what could not be drawn as authored.
fn resolve(svg: &str, x: f64, y: f64, width: f64, height: f64) -> (Vec<Op>, SvgDrawReport) {
    let mut report = SvgDrawReport::default();
    let Some(tree) = parse_xml(svg) else {
        report.skip(Impact::Lost, "svg", "the file is not well-formed XML");
        return (Vec::new(), report);
    };
    let root = &tree.elems[0];
    if root.name != "svg" {
        report.skip(Impact::Lost, "svg", "the root of the file is not an svg element");
        return (Vec::new(), report);
    }
    let Some((vx, vy, vw, vh)) = viewport(root) else {
        report.skip(Impact::Lost, "svg", "the viewport has no extent: nothing to draw");
        return (Vec::new(), report);
    };
    let mut resolver = Resolver { tree: &tree, css: Vec::new(), viewport: Pt { x: vw, y: vh }, report, ops: Vec::new() };
    resolver.css = tree.elems.iter().filter(|el| el.name == "style").flat_map(|el| parse_css(&el.text)).collect();
    let aspect = root.attr("preserveAspectRatio").map(str::trim).unwrap_or("");
    if aspect.split_whitespace().nth(1) == Some("slice") {
        resolver.report.skip(Impact::Approximated, "svg", "preserveAspectRatio slice is drawn as meet");
    }
    if width <= 0.0 || height <= 0.0 {
        return (Vec::new(), resolver.report);
    }
    // the viewport fitted into the box, in the middle of it
    let (sx, sy) = if aspect == "none" {
        (width / vw, height / vh)
    } else {
        let s = (width / vw).min(height / vh);
        (s, s)
    };
    if !(sx.is_finite() && sy.is_finite()) || sx <= 0.0 || sy <= 0.0 {
        return (Vec::new(), resolver.report);
    }
    let aff = Aff::scale(sx, sy).then(Aff::translate(
        (x + (width - vw * sx) / 2.0).floor() - vx * sx,
        (y + (height - vh * sy) / 2.0).floor() - vy * sy,
    ));
    resolver.walk(0, aff, &Inherit::initial(), 1.0, &mut Vec::new());
    (resolver.ops, resolver.report)
}

/// A multi-colour SVG resolved for a box of `width × height`: everything it
/// draws, in units of that box, the box's top-left corner at the origin.
/// Made once by [`prepare_multicolor`], drawn as often as needed by
/// [`draw_picture`]: a logo shown every frame is read once.
#[derive(Clone, Debug)]
pub struct SvgPicture {
    ops: Arc<[Op]>,
    report: SvgDrawReport,
}

impl SvgPicture {
    /// What could not be drawn as authored.
    pub fn report(&self) -> &SvgDrawReport {
        &self.report
    }

    /// Whether nothing was lost. An approximation still draws.
    pub fn is_complete(&self) -> bool {
        self.report.is_complete()
    }
}

/// Writes one geometry to the backend as the current path, moved to (`x`, `y`).
fn emit(ctx: &mut dyn Painter, geom: &Geom, x: f64, y: f64) {
    ctx.begin_path();
    for sub in &geom.subs {
        ctx.move_to(x + sub.start.x, y + sub.start.y);
        for seg in &sub.segs {
            match *seg {
                Seg::Line(p) => ctx.line_to(x + p.x, y + p.y),
                Seg::Cubic(c1, c2, p) => ctx.bezier_curve_to(x + c1.x, y + c1.y, x + c2.x, y + c2.y, x + p.x, y + p.y),
            }
        }
        if sub.closed {
            ctx.close_path();
        }
    }
}

/// Draws resolved operations, in order, with the corner of their box at (`x`, `y`).
fn paint(ctx: &mut dyn GradientPainter, ops: &[Op], x: f64, y: f64) {
    for op in ops {
        match op {
            Op::Fill { geom, fill } => {
                emit(ctx, geom, x, y);
                match fill {
                    Fill::Solid(color) => {
                        ctx.set_fill_color(color);
                        ctx.fill();
                    }
                    Fill::Gradient(GradientPaint::Linear { stops, from, to }) => {
                        let stops: Vec<(f32, &str)> = stops.iter().map(|(at, color)| (*at, color.as_str())).collect();
                        ctx.fill_linear_gradient(&stops, x + from.x, y + from.y, x + to.x, y + to.y);
                    }
                    Fill::Gradient(GradientPaint::Radial { stops, centre, radius }) => {
                        let stops: Vec<(f32, &str)> = stops.iter().map(|(at, color)| (*at, color.as_str())).collect();
                        // the square the default radial fill of a backend would cover
                        let side = 2.0 * radius;
                        let (left, top) = (x + centre.x - radius, y + centre.y - radius);
                        ctx.fill_radial_gradient(x + centre.x, y + centre.y, *radius, &stops, left, top, side, side);
                    }
                }
            }
            Op::Stroke { geom, color, width, dash, cap, join } => {
                emit(ctx, geom, x, y);
                ctx.set_stroke_color(color);
                ctx.set_stroke_width(*width);
                ctx.set_line_cap(cap);
                ctx.set_line_join(join);
                ctx.set_line_dash(dash);
                ctx.stroke();
                // a dash pattern never leaks past its stroke
                ctx.set_line_dash(&[]);
            }
        }
    }
}

/// Resolves an SVG for a box of `width × height` without drawing anything.
/// What could not be drawn as authored is in the picture's report.
pub fn prepare_multicolor(svg: &str, width: f64, height: f64) -> SvgPicture {
    let (ops, report) = resolve(svg, 0.0, 0.0, width, height);
    SvgPicture { ops: ops.into(), report }
}

/// Draws a prepared picture with the corner of its box at (`x`, `y`).
pub fn draw_picture(ctx: &mut dyn GradientPainter, picture: &SvgPicture, x: f64, y: f64) {
    paint(ctx, &picture.ops, x, y);
}

/// Draws a multi-colour SVG into the box (`x`, `y`, `width`, `height`): every
/// path keeps its own fill and stroke, paint is inherited down the tree,
/// transforms, gradients (linear and radial, in units of the shape's box or
/// of the user space), `fill-rule`, opacity and style sheets are read.
///
/// What could not be drawn as authored is named in the report instead of
/// being drawn wrong in silence. [`super::draw_svg_multicolor`] is this
/// without the report; a picture drawn every frame is better made once with
/// [`prepare_multicolor`].
pub fn draw_multicolor(ctx: &mut dyn RenderContext, svg: &str, x: f64, y: f64, width: f64, height: f64) -> SvgDrawReport {
    let picture = prepare_multicolor(svg, width, height);
    paint(ctx, &picture.ops, x, y);
    picture.report
}

/// What a multi-colour SVG would not have drawn as authored, read without
/// drawing anything. A caller reads it once, when it takes a file in, and
/// decides there what to do with a picture that would miss a part.
pub fn inspect_multicolor(svg: &str) -> SvgDrawReport {
    prepare_multicolor(svg, 1.0, 1.0).report
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interpreted(svg: &str) -> (Vec<Op>, SvgDrawReport) {
        // a box of 100 for a viewBox of 10: everything is ten times
        resolve(svg, 0.0, 0.0, 100.0, 100.0)
    }

    fn fills(ops: &[Op]) -> Vec<&Fill> {
        ops.iter().filter_map(|op| match op { Op::Fill { fill, .. } => Some(fill), _ => None }).collect()
    }

    fn geometry(ops: &[Op], at: usize) -> &Geom {
        match &ops[at] {
            Op::Fill { geom, .. } | Op::Stroke { geom, .. } => geom,
        }
    }

    fn colour(ops: &[Op], at: usize) -> String {
        match fills(ops)[at] {
            Fill::Solid(color) => color.clone(),
            fill => panic!("not a solid fill: {fill:?}"),
        }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn at(p: Pt, x: f64, y: f64) -> bool {
        near(p.x, x) && near(p.y, y)
    }

    /// Whether the geometry at `at` covers exactly this device box.
    fn covers(ops: &[Op], index: usize, x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
        let (min, max) = geometry(ops, index).bbox().expect("a geometry with extent");
        at(min, x0, y0) && at(max, x1, y1)
    }

    #[test]
    fn a_group_s_paint_reaches_its_shapes_and_the_shapes_keep_their_own() {
        let (ops, report) = interpreted(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><g fill="none"><circle cx="5" cy="5" r="5" fill="#2ebac6"/><path d="M2 2h6v6H2z" fill="#ffffff"/><path d="M1 1h1v1H1z"/></g></svg>"##,
        );
        assert!(report.is_complete(), "{report:?}");
        // the third path has no fill of its own and takes the group's: none
        assert_eq!(fills(&ops).len(), 2);
        assert_eq!(colour(&ops, 0), "#2ebac6");
        assert_eq!(colour(&ops, 1), "#ffffff");
        // a circle is drawn as its circle, not as a black disc
        assert!(covers(&ops, 0, 0.0, 0.0, 100.0, 100.0));
        assert!(covers(&ops, 1, 20.0, 20.0, 80.0, 80.0));
    }

    #[test]
    fn a_transform_moves_only_what_it_is_written_on() {
        let (ops, _) = interpreted(
            r##"<svg viewBox="0 0 10 10"><g transform="translate(5 0) rotate(90)"><rect width="2" height="1" fill="#123456"/></g><rect width="2" height="1" y="5" fill="#654321"/></svg>"##,
        );
        // inside the group: turned a quarter round the origin, then moved five to the right
        assert!(covers(&ops, 0, 40.0, 0.0, 50.0, 20.0));
        assert!(covers(&ops, 1, 0.0, 50.0, 20.0, 60.0));
    }

    #[test]
    fn a_gradient_in_bounding_box_units_spans_the_shape() {
        let (ops, report) = interpreted(
            r##"<svg viewBox="0 0 10 10"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient></defs><rect x="2" y="4" width="4" height="2" fill="url(#g)"/></svg>"##,
        );
        assert!(report.is_complete(), "{report:?}");
        assert_eq!(
            fills(&ops)[0],
            &Fill::Gradient(GradientPaint::Linear {
                stops: vec![(0.0, "#ff0000".to_string()), (1.0, "#0000ff".to_string())],
                from: Pt { x: 20.0, y: 40.0 },
                to: Pt { x: 60.0, y: 60.0 },
            })
        );
        // the same in user units: the coordinates are user units, wherever the shape is
        let (ops, _) = interpreted(
            r##"<svg viewBox="0 0 10 10"><defs><linearGradient id="g" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="10" y2="0"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient></defs><rect x="2" y="4" width="4" height="2" fill="url(#g)"/></svg>"##,
        );
        let Fill::Gradient(GradientPaint::Linear { from, to, .. }) = fills(&ops)[0] else { panic!("a linear gradient") };
        assert!(at(*from, 0.0, 0.0) && at(*to, 100.0, 0.0));
    }

    #[test]
    fn a_radial_gradient_is_a_circle_in_device_units() {
        let (ops, report) = interpreted(
            r##"<svg viewBox="0 0 10 10"><defs><radialGradient id="r" cx=".5" cy=".5" r=".5"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#000000"/></radialGradient></defs><circle cx="5" cy="5" r="5" fill="url(#r)"/></svg>"##,
        );
        assert!(report.is_complete(), "{report:?}");
        assert_eq!(
            fills(&ops)[0],
            &Fill::Gradient(GradientPaint::Radial { stops: vec![(0.0, "#ffffff".to_string()), (1.0, "#000000".to_string())], centre: Pt { x: 50.0, y: 50.0 }, radius: 50.0 })
        );
    }

    #[test]
    fn stop_opacity_is_folded_into_the_stops() {
        let (ops, _) = interpreted(
            r##"<svg viewBox="0 0 10 10"><defs><linearGradient id="g"><stop offset="0" stop-color="#ffffff" stop-opacity="0"/><stop offset=".5" stop-color="#8040c0" stop-opacity="50%" style="stop-color:#4080c0;stop-opacity:100%"/><stop offset="1" stop-color="#000000"/></linearGradient></defs><rect width="10" height="10" fill="url(#g)"/></svg>"##,
        );
        let Fill::Gradient(GradientPaint::Linear { stops, .. }) = fills(&ops)[0] else { panic!("a linear gradient") };
        assert_eq!(stops[0], (0.0, "#ffffff00".to_string()));
        assert_eq!(stops[1], (0.5, "#4080c0".to_string()));
        assert_eq!(stops[2], (1.0, "#000000".to_string()));
    }

    #[test]
    fn a_gradient_takes_what_it_lacks_from_the_one_it_refers_to() {
        // `b` names no stops and no line: both come from `a`; its own transform turns the line
        let (ops, report) = interpreted(
            r##"<svg viewBox="0 0 10 10"><defs><linearGradient id="a" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#112233"/><stop offset="1" stop-color="#445566"/></linearGradient><linearGradient id="b" href="#a" gradientTransform="rotate(90)"/></defs><rect width="10" height="10" fill="url(#b)"/></svg>"##,
        );
        assert!(report.is_complete(), "{report:?}");
        let Fill::Gradient(GradientPaint::Linear { stops, from, to }) = fills(&ops)[0] else { panic!("a linear gradient") };
        assert_eq!(stops[1], (1.0, "#445566".to_string()));
        assert!(at(*from, 0.0, 0.0) && at(*to, 0.0, 100.0));
    }

    #[test]
    fn even_odd_holes_stay_holes_under_the_non_zero_rule() {
        let (ops, report) = interpreted(
            r##"<svg viewBox="0 0 10 10"><path fill-rule="evenodd" d="M0 0h10v10H0z M2 2h6v6H2z" fill="#ff0000"/></svg>"##,
        );
        assert!(report.is_complete(), "{report:?}");
        let geom = geometry(&ops, 0);
        // the outer contour keeps its start, the inner one is walked the other way
        assert!(at(geom.subs[0].start, 0.0, 0.0));
        assert!(at(geom.subs[1].start, 20.0, 80.0));
        assert!(at(geom.subs[1].segs[0].end(), 80.0, 80.0));
        assert!(at(geom.subs[1].segs[1].end(), 80.0, 20.0));
    }

    #[test]
    fn the_opacity_of_a_later_group_reaches_its_shapes_and_a_style_is_read() {
        let (ops, _) = interpreted(
            r##"<svg viewBox="0 0 10 10"><g opacity=".5"><rect width="10" height="10" fill="#ff0000"/></g><rect width="10" height="10" style="fill:#00ff00;fill-opacity:50%"/></svg>"##,
        );
        assert_eq!(colour(&ops, 0), "#ff000080");
        assert_eq!(colour(&ops, 1), "#00ff0080");
        // hidden is hidden
        let (ops, _) = interpreted(
            r##"<svg viewBox="0 0 10 10"><rect width="10" height="10" display="none" fill="#ff0000"/><g visibility="hidden"><rect width="10" height="10" fill="#ff0000"/></g></svg>"##,
        );
        assert!(ops.is_empty());
    }

    #[test]
    fn a_view_box_with_an_origin_and_one_that_is_missing() {
        let (ops, _) = interpreted(r##"<svg viewBox="2 2 10 10"><rect x="2" y="2" width="2" height="2" fill="#000"/></svg>"##);
        assert!(covers(&ops, 0, 0.0, 0.0, 20.0, 20.0));
        // no viewBox: what width and height say
        let (ops, _) = resolve(r##"<svg width="18" height="18"><rect width="18" height="18" fill="#000"/></svg>"##, 0.0, 0.0, 36.0, 36.0);
        assert!(covers(&ops, 0, 0.0, 0.0, 36.0, 36.0));
        // neither: the 24 the engine always assumed
        let (ops, _) = resolve(r##"<svg><rect width="24" height="24" fill="#000"/></svg>"##, 0.0, 0.0, 48.0, 48.0);
        assert!(covers(&ops, 0, 0.0, 0.0, 48.0, 48.0));
    }

    #[test]
    fn caps_joins_and_dashes_are_read() {
        let (ops, _) = interpreted(
            r##"<svg viewBox="0 0 10 10"><path d="M1 1L9 9" fill="none" stroke="#000000" stroke-linecap="butt" stroke-linejoin="miter" stroke-width=".5" stroke-dasharray="1 2"/><path d="M1 9L9 1" fill="none" stroke="#000000"/></svg>"##,
        );
        let strokes: Vec<&Op> = ops.iter().filter_map(|op| matches!(op, Op::Stroke { .. }).then_some(op)).collect();
        assert!(matches!(strokes[0], Op::Stroke { width, dash, cap: "butt", join: "miter", .. } if near(*width, 5.0) && **dash == vec![10.0, 20.0]));
        // nothing said: the weight the engine always drew
        assert!(matches!(strokes[1], Op::Stroke { cap: "round", join: "round", dash, .. } if dash.is_empty()));
    }

    #[test]
    fn current_color_is_the_colour_of_the_element() {
        let (ops, _) = interpreted(
            r##"<svg viewBox="0 0 10 10" color="#f7931a"><path d="M0 0h1v1H0z" fill="currentColor"/><g color="#00ff00"><path d="M2 0h1v1H2z" fill="currentColor"/></g></svg>"##,
        );
        assert_eq!(colour(&ops, 0), "#f7931a");
        assert_eq!(colour(&ops, 1), "#00ff00");
    }

    #[test]
    fn what_is_not_drawn_is_named_in_the_report() {
        let (ops, report) = interpreted(
            r##"<svg viewBox="0 0 10 10"><defs><clipPath id="c"><rect width="5" height="5"/></clipPath><filter id="f"/></defs><rect width="10" height="10" fill="#111111" filter="url(#f)"/><rect width="10" height="10" y="1" fill="#222222" clip-path="url(#c)"/><rect width="10" height="10" y="2" fill="#333333" mask="url(#no-mask)"/><text x="1" y="9">hi</text><use href="#nowhere"/></svg>"##,
        );
        // the clipped and the masked shape are not drawn at all: only the filtered one is
        assert_eq!(fills(&ops).len(), 1);
        assert!(!report.is_complete());
        let lost: Vec<_> = report.skipped.iter().filter(|s| s.impact == Impact::Lost).map(|s| (s.element, s.reason)).collect();
        assert_eq!(
            lost,
            vec![
                ("rect", "a clip-path is not drawn, and the shape without it would not be the picture"),
                ("rect", "a mask is not drawn, and the shape without it would not be the picture"),
                ("text", "this element is not drawn"),
                ("use", "the element it names is not in the file"),
            ]
        );
        // an approximation is still complete
        let (_, report) = interpreted(r##"<svg viewBox="0 0 10 10"><rect width="10" height="10" filter="url(#f)"/></svg>"##);
        assert!(report.is_complete());
        assert_eq!(report.skipped.len(), 1);
    }

    #[test]
    fn a_style_sheet_styles_by_class_by_tag_and_by_id() {
        let (ops, _) = interpreted(
            r##"<svg viewBox="0 0 10 10"><style>/* a comment */ .a { fill: #ff0000 } rect.b, #c { fill: #00ff00; } @media (min-width: 1px) { rect { fill: #0000ff } } .a:hover { fill: #ffffff }</style><rect class="a" width="4" height="4" fill="#000"/><rect class="b" width="4" height="4" x="1"/><rect id="c" width="4" height="4" x="2" fill="#000"/><rect class="b" width="4" height="4" x="3" style="fill:#0000ff"/></svg>"##,
        );
        assert_eq!(colour(&ops, 0), "#ff0000");
        assert_eq!(colour(&ops, 1), "#00ff00");
        assert_eq!(colour(&ops, 2), "#00ff00");
        // the element's own style is over every rule
        assert_eq!(colour(&ops, 3), "#0000ff");
    }

    #[test]
    fn every_basic_shape_is_a_geometry() {
        let (ops, _) = interpreted(
            r##"<svg viewBox="0 0 10 10"><ellipse cx="5" cy="5" rx="4" ry="2" fill="#000"/><line x1="1" y1="1" x2="9" y2="9" stroke="#000"/><polygon points="0,0 10,0 5,10" fill="#000"/><rect x="1" y="1" width="8" height="8" rx="2" fill="#000"/><rect x="4" y="4" width="2" height="2" ry="9" fill="#000"/></svg>"##,
        );
        assert!(covers(&ops, 0, 10.0, 30.0, 90.0, 70.0));
        assert!(covers(&ops, 1, 10.0, 10.0, 90.0, 90.0));
        assert!(geometry(&ops, 2).subs[0].closed);
        // the closing side is the closure itself
        assert_eq!(geometry(&ops, 2).subs[0].segs.len(), 2);
        assert!(covers(&ops, 3, 10.0, 10.0, 90.0, 90.0));
        // a radius over half the side is half the side
        assert!(covers(&ops, 4, 40.0, 40.0, 60.0, 60.0));
    }

    #[test]
    fn path_data_is_read_in_every_form_it_is_written() {
        let (ops, report) = interpreted(
            r##"<svg viewBox="0 0 10 10" fill="#000"><path d="m1 1 2 0 0 2 h-2 z M6 6h2v2h-2z"/><path d="M1 5c1 0 1 1 2 1s1 1 2 0q1 -1 2 0t2 0"/><path d="M0 5a5 5 0 0110 0a5 5 0 01-10 0z"/><path d="M1.5.5L-1-2.5.5e1 1E-1H9V8h-1v-1z"/></svg>"##,
        );
        assert!(report.is_complete(), "{report:?}");
        assert!(geometry(&ops, 0).subs[0].closed);
        assert_eq!(geometry(&ops, 0).subs[0].segs.len(), 3);
        assert_eq!(geometry(&ops, 1).subs[0].segs.len(), 4);
        assert!(geometry(&ops, 1).subs[0].segs.iter().all(|seg| matches!(seg, Seg::Cubic(..))));
        // the circle of two arcs, its flags glued to the coordinates
        assert!(covers(&ops, 2, 0.0, 0.0, 100.0, 100.0));
        // `1.5.5` is two numbers, `.5e1` is five
        let segs = &geometry(&ops, 3).subs[0].segs;
        assert!(at(segs[0].end(), -10.0, -25.0));
        assert!(at(segs[1].end(), 50.0, 1.0));
        assert!(at(segs[2].end(), 90.0, 1.0));
    }

    #[test]
    fn a_use_draws_the_element_it_names() {
        let (ops, report) = interpreted(
            r##"<svg viewBox="0 0 10 10"><defs><path id="p" d="M0 0h2v2H0z" fill="#ff0000"/></defs><use href="#p"/><use href="#p" x="4" y="0"/><use href="#p" y="4" transform="scale(2)"/><use href="#p" y="8" transform="translate(1 0) scale(.5)"/><use href="#p" fill="none"/></svg>"##,
        );
        assert!(report.is_complete(), "{report:?}");
        // the fifth use says fill="none", but the path has a fill of its own: that one stands
        assert_eq!(fills(&ops).len(), 5);
        assert!(covers(&ops, 0, 0.0, 0.0, 20.0, 20.0));
        assert!(covers(&ops, 1, 40.0, 0.0, 60.0, 20.0));
        // the transform of the use is over its own x and y
        assert!(covers(&ops, 2, 0.0, 80.0, 40.0, 120.0));
        assert!(covers(&ops, 3, 10.0, 40.0, 20.0, 50.0));
        // a use that refers to itself is named and not followed
        let (_, report) = interpreted(r##"<svg viewBox="0 0 10 10"><use id="u" href="#u" x="1" fill="#000"/></svg>"##);
        assert_eq!(report.skipped, vec![Skipped { element: "use", reason: "a reference that comes back to itself", impact: Impact::Lost }]);
    }

    #[test]
    fn a_file_that_is_not_well_formed_draws_nothing_and_says_so() {
        for broken in ["<svg><path d='M0 0'", "<svg/><svg/>", "<svg></g></svg>", "<svg><rect></svg>", "not an svg", "<foo/>"] {
            let (ops, report) = interpreted(broken);
            assert!(ops.is_empty(), "{broken}");
            assert!(!report.is_complete(), "{broken}");
        }
    }

    #[test]
    fn a_picture_is_made_once_and_drawn_where_it_is_asked() {
        let picture = prepare_multicolor(
            r##"""<svg viewBox="0 0 10 10"><defs><linearGradient id="g"><stop stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient></defs><rect width="10" height="10" fill="url(#g)" stroke="#00ff00"/></svg>"""##,
            50.0,
            100.0,
        );
        assert!(picture.is_complete());
        assert!(matches!(picture.report(), SvgDrawReport { skipped } if skipped.is_empty()));

        #[derive(Default)]
        struct Places(Vec<String>);
        impl Painter for Places {
            fn save(&mut self) {}
            fn restore(&mut self) {}
            fn translate(&mut self, _: f64, _: f64) {}
            fn rotate(&mut self, _: f64) {}
            fn scale(&mut self, _: f64, _: f64) {}
            fn set_fill_color(&mut self, _: &str) {}
            fn set_global_alpha(&mut self, _: f64) {}
            fn set_stroke_color(&mut self, _: &str) {}
            fn set_stroke_width(&mut self, _: f64) {}
            fn set_line_dash(&mut self, _: &[f64]) {}
            fn set_line_cap(&mut self, _: &str) {}
            fn set_line_join(&mut self, _: &str) {}
            fn begin_path(&mut self) {}
            fn move_to(&mut self, x: f64, y: f64) { self.0.push(format!("move {x} {y}")); }
            fn line_to(&mut self, x: f64, y: f64) { self.0.push(format!("line {x} {y}")); }
            fn close_path(&mut self) {}
            fn rect(&mut self, _: f64, _: f64, _: f64, _: f64) {}
            fn arc(&mut self, _: f64, _: f64, _: f64, _: f64, _: f64) {}
            fn ellipse(&mut self, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64) {}
            fn quadratic_curve_to(&mut self, _: f64, _: f64, _: f64, _: f64) {}
            fn bezier_curve_to(&mut self, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64) {}
            fn stroke(&mut self) {}
            fn fill(&mut self) {}
        }
        impl GradientPainter for Places {
            fn fill_linear_gradient(&mut self, _: &[(f32, &str)], x1: f64, y1: f64, x2: f64, y2: f64) {
                self.0.push(format!("linear {x1} {y1} {x2} {y2}"));
            }
            fn fill_radial_gradient(&mut self, _: f64, _: f64, _: f64, _: &[(f32, &str)], _: f64, _: f64, _: f64, _: f64) {}
        }

        // the box is 50 by 100 for a square picture: it is 50 by 50, in the middle of it
        let mut places = Places::default();
        draw_picture(&mut places, &picture, 10.0, 20.0);
        assert_eq!(
            places.0,
            ["move 10 45", "line 60 45", "line 60 95", "line 10 95", "linear 10 45 60 45", "move 10 45", "line 60 45", "line 60 95", "line 10 95"]
        );
        places.0.clear();
        draw_picture(&mut places, &picture, 0.0, 0.0);
        assert_eq!(places.0[0], "move 0 25");
    }

    #[test]
    fn a_file_is_read_without_being_drawn() {
        assert!(inspect_multicolor(r##"<svg viewBox="0 0 10 10"><rect width="10" height="10" filter="url(#f)"/></svg>"##).is_complete());
        let report = inspect_multicolor(r##"<svg viewBox="0 0 10 10"><text>hi</text></svg>"##);
        assert!(!report.is_complete());
        assert_eq!(report.skipped, vec![Skipped { element: "text", reason: "this element is not drawn", impact: Impact::Lost }]);
        assert!(!inspect_multicolor("<svg><path").is_complete());
    }

    /// The logos of the world, read without drawing. Run with
    /// `UZOR_LOGO_CORPUS=<a directory of SVG files>`; without it nothing is read.
    #[test]
    #[ignore]
    fn a_directory_of_logos_is_drawn_whole() {
        let Ok(directory) = std::env::var("UZOR_LOGO_CORPUS") else { return };
        fn collect(directory: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            let Ok(entries) = std::fs::read_dir(directory) else { return };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    collect(&path, files);
                } else if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("svg")) {
                    files.push(path);
                }
            }
        }
        let mut files = Vec::new();
        collect(std::path::Path::new(&directory), &mut files);
        assert!(!files.is_empty(), "no SVG under {directory}");
        let (mut exact, mut approximated, mut lost) = (0, 0, Vec::new());
        let mut reasons = std::collections::BTreeMap::<String, usize>::new();
        for file in &files {
            let report = inspect_multicolor(&std::fs::read_to_string(file).unwrap_or_default());
            for skip in &report.skipped {
                *reasons.entry(format!("{}: {}", skip.element, skip.reason)).or_default() += 1;
            }
            if !report.is_complete() {
                lost.push(file.display().to_string());
            } else if report.skipped.is_empty() {
                exact += 1;
            } else {
                approximated += 1;
            }
        }
        println!("{} files: {exact} exact, {approximated} approximated, {} missing a part", files.len(), lost.len());
        for (reason, count) in &reasons {
            println!("  {count:4}  {reason}");
        }
        for file in lost.iter().take(60) {
            println!("  lost: {file}");
        }
    }

    #[test]
    fn the_backend_receives_the_resolved_operations() {
        #[derive(Default)]
        struct Recorder {
            calls: Vec<String>,
        }
        impl Painter for Recorder {
            fn save(&mut self) { self.calls.push("save".into()); }
            fn restore(&mut self) { self.calls.push("restore".into()); }
            fn translate(&mut self, x: f64, y: f64) { self.calls.push(format!("translate {x} {y}")); }
            fn rotate(&mut self, angle: f64) { self.calls.push(format!("rotate {angle}")); }
            fn scale(&mut self, x: f64, y: f64) { self.calls.push(format!("scale {x} {y}")); }
            fn set_fill_color(&mut self, color: &str) { self.calls.push(format!("fill colour {color}")); }
            fn set_global_alpha(&mut self, alpha: f64) { self.calls.push(format!("alpha {alpha}")); }
            fn set_stroke_color(&mut self, color: &str) { self.calls.push(format!("stroke colour {color}")); }
            fn set_stroke_width(&mut self, width: f64) { self.calls.push(format!("stroke width {width}")); }
            fn set_line_dash(&mut self, pattern: &[f64]) { self.calls.push(format!("dash {pattern:?}")); }
            fn set_line_cap(&mut self, cap: &str) { self.calls.push(format!("cap {cap}")); }
            fn set_line_join(&mut self, join: &str) { self.calls.push(format!("join {join}")); }
            fn begin_path(&mut self) { self.calls.push("begin".into()); }
            fn move_to(&mut self, x: f64, y: f64) { self.calls.push(format!("move {x} {y}")); }
            fn line_to(&mut self, x: f64, y: f64) { self.calls.push(format!("line {x} {y}")); }
            fn close_path(&mut self) { self.calls.push("close".into()); }
            fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) { self.calls.push(format!("rect {x} {y} {w} {h}")); }
            fn arc(&mut self, cx: f64, cy: f64, radius: f64, start: f64, end: f64) { self.calls.push(format!("arc {cx} {cy} {radius} {start} {end}")); }
            fn ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, rotation: f64, start: f64, end: f64) { self.calls.push(format!("ellipse {cx} {cy} {rx} {ry} {rotation} {start} {end}")); }
            fn quadratic_curve_to(&mut self, cpx: f64, cpy: f64, x: f64, y: f64) { self.calls.push(format!("quadratic {cpx} {cpy} {x} {y}")); }
            fn bezier_curve_to(&mut self, cp1x: f64, cp1y: f64, cp2x: f64, cp2y: f64, x: f64, y: f64) { self.calls.push(format!("cubic {cp1x} {cp1y} {cp2x} {cp2y} {x} {y}")); }
            fn stroke(&mut self) { self.calls.push("stroke".into()); }
            fn fill(&mut self) { self.calls.push("fill".into()); }
        }
        impl GradientPainter for Recorder {
            fn fill_linear_gradient(&mut self, stops: &[(f32, &str)], x1: f64, y1: f64, x2: f64, y2: f64) {
                self.calls.push(format!("linear {stops:?} {x1} {y1} {x2} {y2}"));
            }
            fn fill_radial_gradient(&mut self, cx: f64, cy: f64, r: f64, stops: &[(f32, &str)], x: f64, y: f64, w: f64, h: f64) {
                self.calls.push(format!("radial {stops:?} {cx} {cy} {r} {x} {y} {w} {h}"));
            }
        }

        let (ops, _) = interpreted(
            r##"<svg viewBox="0 0 10 10"><defs><linearGradient id="g"><stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient></defs><rect width="10" height="10" fill="url(#g)" stroke="#00ff00" stroke-width="1"/></svg>"##,
        );
        let mut recorder = Recorder::default();
        paint(&mut recorder, &ops, 0.0, 0.0);
        assert_eq!(
            recorder.calls,
            vec![
                "begin", "move 0 0", "line 100 0", "line 100 100", "line 0 100", "close",
                "linear [(0.0, \"#ff0000\"), (1.0, \"#0000ff\")] 0 0 100 0",
                "begin", "move 0 0", "line 100 0", "line 100 100", "line 0 100", "close",
                "stroke colour #00ff00", "stroke width 10", "cap round", "join round", "dash []", "stroke", "dash []",
            ]
        );
    }
}
