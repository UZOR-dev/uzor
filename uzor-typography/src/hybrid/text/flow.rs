//! Text that flows: around contours, out of rectangles of its own, and on
//! from one frame to the next. A plain frame is set by `uzor-text`; this is
//! for what that does not know. The same inputs give the same lines, so the
//! PNG proof and the PDF page break the same way.

use std::collections::BTreeMap;

use uzor_text::linebreak::{hyphenation_points, Lang};
use uzor_text::{layout_text, CosmicShaper, FontSpec, ParagraphLayout};

use super::super::colour;
use super::super::error::Error;
use super::super::model::{Align, Frame, Hyphen, Style, TextStyle};
use super::markup;
use super::silhouette::Obstacles;

/// A stretch of text set in one font: kept whole, or split at a hyphen.
#[derive(Clone)]
struct Word {
    text: String,
    font: FontSpec,
    color: u32,
    letter_spacing: f64,
    underline: bool,
    size: f64,
}

enum Atom {
    Word(Word),
    Space,
}

struct Paragraph {
    atoms: Vec<Atom>,
    line_height: f64,
    lang: Option<Lang>,
    /// An empty line came before it.
    gap_before: bool,
}

/// Where the flow stands: the paragraph, the atom in it, and the rest of a
/// word that was split at a hyphen.
#[derive(Clone)]
struct Place {
    paragraph: usize,
    atom: usize,
    remainder: Option<String>,
}

impl Place {
    fn start(paragraph: usize) -> Self {
        Self { paragraph, atom: 0, remainder: None }
    }

    /// Past a word that was placed whole, or on to the rest of one that was split.
    fn past(&mut self, remainder: Option<String>) {
        let whole = remainder.is_none();
        self.remainder = remainder;
        if whole {
            self.atom += 1;
        }
    }

    /// Past the spaces that follow, and past a paragraph that is done.
    fn settle(&mut self, paragraphs: &[Paragraph]) {
        while self.remainder.is_none() && matches!(paragraphs.get(self.paragraph).and_then(|paragraph| paragraph.atoms.get(self.atom)), Some(Atom::Space)) {
            self.atom += 1;
        }
        if self.remainder.is_none() && paragraphs.get(self.paragraph).is_some_and(|paragraph| self.atom >= paragraph.atoms.len()) {
            *self = Place::start(self.paragraph + 1);
        }
    }
}

/// A stretch of one line, set in one font.
#[derive(Clone)]
pub struct Run {
    /// An index into [`Flow::layouts`].
    pub layout: usize,
    /// From the left of the frame's text box.
    pub x: f64,
    pub width: f64,
    pub letter_spacing: f64,
    /// `0xRRGGBBAA`.
    pub color: u32,
    pub underline: bool,
    pub size: f64,
}

/// One placed line, in the coordinates of its frame's text box.
pub struct Line {
    pub top: f64,
    pub height: f64,
    /// From the top of the line.
    pub baseline: f64,
    pub runs: Vec<Run>,
    paragraph: usize,
    start: Place,
}

impl Line {
    /// The text it sets, hyphens and all, without the spaces between words.
    pub fn text(&self, flow: &Flow) -> String {
        self.runs.iter().flat_map(|run| flow.layouts[run.layout].glyphs.iter()).map(|glyph| glyph.cluster.as_str()).collect()
    }
}

/// The outcome of [`flow`]: the lines of each frame in the coordinates of
/// that frame's text box.
pub struct Flow {
    pub layouts: Vec<ParagraphLayout>,
    pub frames: Vec<Vec<Line>>,
    /// Text is left over after the last frame.
    pub overflow: bool,
}

/// Every stretch of text shaped once.
struct Measurer<'a> {
    shaper: &'a CosmicShaper<'a>,
    layouts: Vec<ParagraphLayout>,
    keys: Vec<String>,
    spaces: Vec<(FontSpec, f64)>,
}

impl<'a> Measurer<'a> {
    fn layout(&mut self, text: &str, font: &FontSpec) -> usize {
        let key = format!("{font:?}\u{1}{text}");
        if let Some(at) = self.keys.iter().position(|known| *known == key) {
            return at;
        }
        self.layouts.push(layout_text(text, font, f64::MAX, self.shaper));
        self.keys.push(key);
        self.layouts.len() - 1
    }

    fn width(&self, layout: usize, letter_spacing: f64) -> f64 {
        let laid = &self.layouts[layout];
        laid.width + laid.glyphs.len() as f64 * letter_spacing
    }

    fn ascent(&self, layout: usize) -> f64 {
        self.layouts[layout].lines.first().map_or(0.0, |line| line.baseline_y)
    }

    /// How wide a space is in `font`. A space on its own is laid out as
    /// nothing, so it is read from what it costs between two letters.
    fn space(&mut self, font: &FontSpec) -> f64 {
        if let Some((_, width)) = self.spaces.iter().find(|(known, _)| known == font) {
            return *width;
        }
        let with = self.layout("n n", font);
        let without = self.layout("nn", font);
        let width = (self.width(with, 0.0) - self.width(without, 0.0)).max(0.0);
        self.spaces.push((*font, width));
        width
    }
}

/// What fills one free span of a line.
struct Segment {
    left: f64,
    width: f64,
    runs: Vec<Run>,
    /// The space before each of `runs`.
    gaps: Vec<f64>,
    used: f64,
}

/// Sets `text` in the text boxes of `frames`, each placed in the coordinates
/// of what holds it, its text and its obstacles. What the first frame cannot
/// hold goes on in the second, and so on; a paragraph does not leave fewer
/// than [`TextStyle::min_orphan_lines`] at the foot of a frame, nor fewer
/// than [`TextStyle::min_widow_lines`] at the top of the next, where it can.
pub fn flow(
    shaper: &CosmicShaper<'_>,
    text: &str,
    style: &TextStyle,
    styles: &BTreeMap<String, Style>,
    obstacles: &Obstacles<'_>,
    frames: &[Frame],
) -> Result<Flow, Error> {
    let paragraphs = paragraphs(text, style, styles)?;
    let count = paragraphs.len();
    let mut placer = Placer { measure: Measurer { shaper, layouts: Vec::new(), keys: Vec::new(), spaces: Vec::new() }, style, paragraphs, obstacles };
    let mut laid: Vec<Vec<Line>> = Vec::new();
    let mut cursor = Cursor { place: Place::start(0), y: 0.0 };
    let mut frame = 0;
    let mut fixes = 0;
    while frame < frames.len() {
        let mut lines = Vec::new();
        cursor.y = 0.0;
        let box_size = (frames[frame].width, frames[frame].height);
        let origin = (frames[frame].x, frames[frame].y);
        placer.fill(box_size, origin, &mut cursor, &mut lines);
        fixes += 1;
        if fixes > 4 * frames.len() + 8 {
            break;
        }
        match frame_break(placer.style, &laid, frame, &lines, cursor.place.paragraph, count) {
            // Too few of a paragraph's first lines to leave them at the foot of this frame.
            Some(Fix::TakeThemAlong(first)) if frame + 1 < frames.len() => {
                cursor.place = lines[first].start.clone();
                lines.truncate(first);
            }
            // Too few of a paragraph's last lines at the top of this one: as
            // many as makes it even come off the frame before, and this
            // frame is laid again from there.
            Some(Fix::BringSome(leave, from)) if frame > 0 => {
                laid[frame - 1].truncate(leave);
                cursor.place = from;
                continue;
            }
            _ => {}
        }
        laid.push(lines);
        frame += 1;
    }
    Ok(Flow { layouts: placer.measure.layouts, frames: laid, overflow: cursor.place.paragraph < count })
}

struct Cursor {
    place: Place,
    y: f64,
}

enum Fix {
    TakeThemAlong(usize),
    BringSome(usize, Place),
}

/// What a break between frames does to the paragraph it cuts, when it
/// leaves too few lines of it on one side. `after` is the paragraph the flow
/// stands in, and `count` how many there are.
fn frame_break(style: &TextStyle, laid: &[Vec<Line>], frame: usize, lines: &[Line], after: usize, count: usize) -> Option<Fix> {
    let orphan = style.min_orphan_lines.max(1) as usize;
    let widow = style.min_widow_lines.max(1) as usize;
    // A paragraph that goes on past this frame, and began here.
    if after < count {
        let here = lines.iter().filter(|line| line.paragraph == after).count();
        let first = lines.iter().position(|line| line.paragraph == after)?;
        let began_here = lines[first].start.atom == 0 && lines[first].start.remainder.is_none();
        if here < orphan && began_here {
            return Some(Fix::TakeThemAlong(first));
        }
    }
    // A paragraph that ended in this frame, and began before it.
    let last = lines.last()?;
    let ended = last.paragraph;
    if after <= ended || frame == 0 {
        return None;
    }
    let here = lines.iter().filter(|line| line.paragraph == ended).count();
    let before = laid[frame - 1].iter().rposition(|line| line.paragraph != ended).map_or(laid[frame - 1].len(), |other| laid[frame - 1].len() - other - 1);
    let began_earlier = laid[..frame - 1].iter().flatten().any(|line| line.paragraph == ended);
    if here > 0 && here < widow {
        // Bring what makes it even, and never leave the frame before with
        // too few of the paragraph's first lines.
        let bring = (widow - here).min(before);
        let left = before - bring;
        let bring = if left == 0 || began_earlier || left >= orphan { bring } else { before.saturating_sub(orphan) };
        if bring > 0 {
            let cut = laid[frame - 1].len() - bring;
            return Some(Fix::BringSome(cut, laid[frame - 1][cut].start.clone()));
        }
    }
    None
}

struct Placer<'a> {
    measure: Measurer<'a>,
    style: &'a TextStyle,
    paragraphs: Vec<Paragraph>,
    obstacles: &'a Obstacles<'a>,
}

impl Placer<'_> {
    /// Fills one frame's text box from where the cursor stands, as far as
    /// the box goes.
    fn fill(&mut self, size: (f64, f64), origin: (f64, f64), cursor: &mut Cursor, out: &mut Vec<Line>) {
        let mut guard = 0;
        while let Some(paragraph) = self.paragraphs.get(cursor.place.paragraph) {
            guard += 1;
            if guard > 100_000 {
                break;
            }
            if cursor.place.atom == 0 && paragraph.gap_before && cursor.y > 0.0 {
                cursor.y += self.style.paragraph_gap.max(0.0);
            }
            let height = paragraph.line_height;
            if cursor.y + height > size.1 + 1e-9 {
                return;
            }
            let spans = self.spans(origin, size.0, cursor.y, cursor.y + height);
            if spans.is_empty() {
                cursor.y += height;
                continue;
            }
            // Nothing in the way: a word too wide for the line is set anyway.
            let full = spans.len() == 1 && spans[0].0 <= 1e-9 && spans[0].1 >= size.0 - 1e-9;
            // Whether the next word is wider than the whole box, and so could go nowhere else.
            let nowhere_else = wider_than(&mut self.measure, paragraph, &cursor.place, size.0);
            // One line set from where the cursor stands, into `spans`; `forced` sets a first word whole that fits nowhere.
            let mut set = |measure: &mut Measurer<'_>, spans: &[(f64, f64)], forced: bool| -> bool {
                let start = cursor.place.clone();
                let mut place = start.clone();
                let Some(segments) = line(measure, paragraph, &mut place, spans, forced) else { return false };
                place.settle(&self.paragraphs);
                out.push(assemble(measure, self.style, segments, (cursor.y, height), &start, &place));
                cursor.y += height;
                cursor.place = place;
                true
            };
            if set(&mut self.measure, &spans, full) {
                continue;
            }
            // Not one word fits what is free on this line. One wider than the whole box can go nowhere else: it is set over what is in the way, and cut at the frame's edge. Any other waits for a line with room.
            if !(nowhere_else && set(&mut self.measure, &[(0.0, size.0)], true)) {
                cursor.y += height;
            }
        }
    }

    /// The parts of the box's width that are free on a band, in the box's
    /// own coordinates.
    fn spans(&self, origin: (f64, f64), width: f64, top: f64, bottom: f64) -> Vec<(f64, f64)> {
        if self.obstacles.is_empty() {
            return vec![(0.0, width)];
        }
        self.obstacles
            .free(origin.0, origin.0 + width, origin.1 + top, origin.1 + bottom, self.style.clearance.max(0.0))
            .into_iter()
            .map(|(from, to)| (from - origin.0, to - origin.0))
            .collect()
    }
}

fn lang(hyphen: Hyphen) -> Option<Lang> {
    match hyphen {
        Hyphen::None => None,
        Hyphen::English => Some(Lang::English),
        Hyphen::Russian => Some(Lang::Russian),
    }
}

pub(crate) fn font(style: &TextStyle) -> FontSpec {
    let mut font = FontSpec::new(style.family.uzor(), style.size);
    if style.bold {
        font = font.bold();
    }
    if style.italic {
        font = font.italic();
    }
    font
}

pub(crate) fn packed(color: &str) -> u32 {

    let [r, g, b, a] = colour::rgba(color).unwrap_or([0, 0, 0, 255]);
    (u32::from(r) << 24) | (u32::from(g) << 16) | (u32::from(b) << 8) | u32::from(a)
}

/// `text` as paragraphs of atoms. Each line of it is a paragraph; an empty
/// line puts [`TextStyle::paragraph_gap`] before the next.
fn paragraphs(text: &str, style: &TextStyle, styles: &BTreeMap<String, Style>) -> Result<Vec<Paragraph>, Error> {
    let mut out: Vec<Paragraph> = Vec::new();
    let mut blank_before = false;
    for line in text.split('\n') {
        if line.trim().is_empty() {
            blank_before = true;
            continue;
        }
        let mut atoms = Vec::new();
        let mut size: f64 = 0.0;
        let mut hyphen = style.hyphen;
        for piece in markup::pieces(line, style, styles)? {
            let font = font(&piece.style);
            hyphen = piece.style.hyphen;
            size = size.max(piece.style.size);
            for (at, part) in piece.text.split(' ').enumerate() {
                if at > 0 {
                    atoms.push(Atom::Space);
                }
                if !part.is_empty() {
                    atoms.push(Atom::Word(Word {
                        text: part.to_owned(),
                        font,
                        color: packed(&piece.style.color),
                        letter_spacing: piece.style.letter_spacing,
                        underline: piece.style.underline,
                        size: piece.style.size,
                    }));
                }
            }
        }
        if atoms.is_empty() {
            continue;
        }
        out.push(Paragraph { atoms, line_height: style.line_height.unwrap_or(size * 1.2).max(1.0), lang: lang(hyphen), gap_before: blank_before && !out.is_empty() });
        blank_before = false;
    }
    Ok(out)
}

/// Whether the next word to set, the spaces before it passed over, is wider
/// than `width`.
fn wider_than(measure: &mut Measurer<'_>, paragraph: &Paragraph, place: &Place, width: f64) -> bool {
    let mut at = place.atom;
    while place.remainder.is_none() && matches!(paragraph.atoms.get(at), Some(Atom::Space)) {
        at += 1;
    }
    let Some(Atom::Word(word)) = paragraph.atoms.get(at) else { return false };
    let layout = measure.layout(place.remainder.as_deref().unwrap_or(&word.text), &word.font);
    measure.width(layout, word.letter_spacing) > width
}

/// The part of `word` up to the last hyphenation point that fits in
/// `available`: the layout of that part with its hyphen, its width, and the
/// rest of the word.
fn split(measure: &mut Measurer<'_>, word: &Word, available: f64, lang: Lang) -> Option<(usize, f64, String)> {
    hyphenation_points(&word.text, lang, 2, 3).into_iter().rev().find_map(|point| {
        let head = format!("{}-", &word.text[..point]);
        let layout = measure.layout(&head, &word.font);
        let width = measure.width(layout, word.letter_spacing);
        (width <= available + 1e-9).then_some((layout, width, word.text[point..].to_owned()))
    })
}

/// One line of `paragraph` from `place`, into the free `spans` of its band
/// as far as they hold, moving `place` past what it set. `None` when not one
/// word fits and `force` does not make it: forced, the first word of the
/// line goes in whole where no hyphen splits it, whatever its width.
fn line(measure: &mut Measurer<'_>, paragraph: &Paragraph, place: &mut Place, spans: &[(f64, f64)], force: bool) -> Option<Vec<Segment>> {
    let mut segments: Vec<Segment> = Vec::new();
    let mut any = false;
    // Each span, from its left edge to its right.
    for &(left, right) in spans {
        let mut segment = Segment { left, width: right - left, runs: Vec::new(), gaps: Vec::new(), used: 0.0 };
        loop {
            while place.remainder.is_none() && matches!(paragraph.atoms.get(place.atom), Some(Atom::Space)) {

                place.atom += 1;
            }
            // The next word: the rest of one that was split, else the next atom.
            let word = match (&place.remainder, paragraph.atoms.get(place.atom)) {
                (Some(tail), Some(Atom::Word(word))) => Some(Word { text: tail.clone(), ..word.clone() }),
                (None, Some(Atom::Word(word))) => Some(word.clone()),
                _ => None,
            };
            let Some(word) = word else { break };
            let space = if segment.runs.is_empty() { 0.0 } else { measure.space(&word.font) + word.letter_spacing };
            let layout = measure.layout(&word.text, &word.font);
            let whole = measure.width(layout, word.letter_spacing);
            let set = |segment: &mut Segment, layout: usize, width: f64| {
                // A space goes before every run but the first of the span.
                let space = if segment.used == 0.0 { 0.0 } else { space };
                segment.runs.push(Run { layout, x: left, width, letter_spacing: word.letter_spacing, color: word.color, underline: word.underline, size: word.size });
                segment.gaps.push(space);
                segment.used += space + width;
            };
            if segment.used + space + whole <= segment.width + 1e-9 {
                set(&mut segment, layout, whole);
                place.past(None);
                any = true;
            } else if segment.used == 0.0 {
                // The first word of the span: a hyphen may let part of it in. Where none does and the line is forced, it goes in whole.
                match paragraph.lang.and_then(|lang| split(measure, &word, segment.width, lang)) {
                    Some((layout, width, tail)) => {
                        set(&mut segment, layout, width);
                        place.past(Some(tail));
                        any = true;
                    }
                    None if force && !any => {
                        set(&mut segment, layout, whole);
                        place.past(None);
                        any = true;
                    }
                    None => break,
                }
            } else {
                // The next span goes on with this line.
                break;
            }
        }
        if !segment.runs.is_empty() {
            segments.push(segment);
        }
    }
    any.then_some(segments)
}

/// The segments of a line placed on it: each in its span as the style
/// aligns it, a justified one stretched to the span.
fn assemble(measure: &Measurer<'_>, style: &TextStyle, segments: Vec<Segment>, line: (f64, f64), start: &Place, end: &Place) -> Line {
    let last_of_paragraph = end.paragraph > start.paragraph;
    let mut runs = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let slack = (segment.width - segment.used).max(0.0);
        let last = index + 1 == segments.len();
        let spaces = segment.gaps.iter().filter(|gap| **gap > 0.0).count();
        let stretch = if style.align == Align::Justify && !(last && last_of_paragraph) && spaces > 0 { slack / spaces as f64 } else { 0.0 };
        let shift = match style.align {
            Align::Left | Align::Justify => 0.0,
            Align::Center => slack / 2.0,
            Align::Right => slack,
        };
        let mut pen = segment.left + shift;
        for (run, space) in segment.runs.iter().zip(&segment.gaps) {
            pen += space + if *space > 0.0 { stretch } else { 0.0 };
            runs.push(Run { x: pen, ..run.clone() });
            pen += run.width;
        }
    }
    let ascent = runs.iter().map(|run| measure.ascent(run.layout)).fold(0.0, f64::max);
    let size = runs.iter().map(|run| run.size).fold(0.0, f64::max);
    Line { top: line.0, height: line.1, baseline: ascent + ((line.1 - size * 1.2).max(0.0)) / 2.0, runs, paragraph: start.paragraph, start: start.clone() }
}

/// Whether `text` does not fit the frames it is set in.
pub fn overflows(shaper: &CosmicShaper<'_>, text: &str, style: &TextStyle, styles: &BTreeMap<String, Style>, obstacles: &Obstacles<'_>, frames: &[Frame]) -> Result<bool, Error> {
    Ok(flow(shaper, text, style, styles, obstacles, frames)?.overflow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hybrid::asset::Bitmaps;
    use crate::hybrid::model::{Content, Object, Picture, ShapeContent, TextContent};

    const TEXT: &str = "Жил-был у бабушки серенький козлик. Вот как, вот как, серенький козлик. Бабушка козлика очень любила, \
вот как, вот как, очень любила. Вздумалось козлику в лес погуляти, вот как, вот как, в лес погуляти.";

    fn style() -> TextStyle {
        TextStyle::default()
    }

    fn box_of(width: f64, height: f64) -> Frame {
        Frame::new(0.0, 0.0, width, height)
    }

    fn text(shaper: &CosmicShaper<'_>, text: &str, style: &TextStyle, obstacles: &Obstacles<'_>, frames: &[Frame]) -> Flow {
        flow(shaper, text, style, &BTreeMap::new(), obstacles, frames).unwrap()
    }

    fn words(flow: &Flow) -> Vec<String> {
        flow.frames.iter().flatten().map(|line| line.text(flow)).collect()
    }

    #[test]
    fn plain_text_is_set_line_by_line_and_all_of_it() {
        let shaper = CosmicShaper::headless();
        let flow = text(&shaper, TEXT, &style(), &Obstacles::none(), &[box_of(200.0, 500.0)]);
        let lines = &flow.frames[0];
        assert!(!flow.overflow);
        assert!(lines.len() > 4);
        // Every line is the whole width from the left, one under another.
        for (index, line) in lines.iter().enumerate() {
            assert_eq!(line.runs[0].x, 0.0);
            assert!(line.runs.iter().map(|run| run.x + run.width).fold(0.0, f64::max) <= 200.0);
            if index > 0 {
                assert!((line.top - lines[index - 1].top - lines[index - 1].height).abs() < 1e-9);
            }
        }
        assert_eq!(words(&flow).join(" ").replace(' ', ""), TEXT.replace(' ', ""));
        // A space stands between the words of a line.
        assert!(lines.iter().flat_map(|line| &line.runs).count() > 20);
        for line in lines {
            for pair in line.runs.windows(2) {
                assert!(pair[1].x - (pair[0].x + pair[0].width) > 1.5, "no space: a run ends at {:.2} and the next starts at {:.2}", pair[0].x + pair[0].width, pair[1].x);
            }
        }
    }

    #[test]
    fn text_flows_around_a_ball_and_back_to_full_width() {
        let shaper = CosmicShaper::headless();
        let siblings = vec![
            Object::new("body", Content::Text(TextContent { wrap: vec!["ball".into()], ..Default::default() })),
            Object::new(
                "ball",
                Content::Shape(ShapeContent {
                    path: "M50 0C77.6 0 100 22.4 100 50C100 77.6 77.6 100 50 100C22.4 100 0 77.6 0 50C0 22.4 22.4 0 50 0Z".into(),
                    viewbox: Some((100.0, 100.0)),
                    fill: Some("#000000".into()),
                }),
            )
            .at(60.0, 50.0, 80.0, 80.0),
        ];
        let bitmaps = Bitmaps::default();
        let obstacles = Obstacles::new(&siblings[0], &siblings[1..], &bitmaps, None, (200.0, 200.0));
        let flow = text(&shaper, TEXT, &style(), &obstacles, &[box_of(200.0, 200.0)]);
        let lines = &flow.frames[0];
        assert!(!flow.overflow);
        assert_eq!(words(&flow).join(" ").replace(' ', ""), TEXT.replace(' ', ""));
        // No run comes within the clearance of the ball, which is round: near its top and its foot the text comes nearer than the box around it allows.
        let (middle, radius): ((f64, f64), f64) = ((100.0, 90.0), 40.0);
        for line in lines {
            let (top, bottom) = (line.top, line.top + line.height);
            for run in &line.runs {
                let near = (middle.0.clamp(run.x, run.x + run.width), middle.1.clamp(top, bottom));
                let clear = (near.0 - middle.0).hypot(near.1 - middle.1) - radius;
                assert!(clear >= 6.0 - 1.1, "a run is over the ball: {:.1}..{:.1} on {:.0}..{:.0}: {clear:.1} from it", run.x, run.x + run.width, top, bottom);
            }
        }
        // Above the ball and below it the lines run from the left edge; beside it some line starts right of it.
        assert!(lines.iter().filter(|line| line.top + line.height <= 50.0).all(|line| line.runs[0].x == 0.0));
        assert!(lines.iter().any(|line| line.runs.iter().any(|run| run.x >= 139.0)));
        assert!(lines.iter().any(|line| line.top >= 130.0 && line.runs[0].x == 0.0));
        // Without room to pass on either side, the text goes below the ball: still all of it.
        let narrow = vec![siblings[0].clone(), siblings[1].clone().at(20.0, 50.0, 80.0, 80.0)];
        let obstacles = Obstacles::new(&narrow[0], &narrow[1..], &bitmaps, None, (120.0, 120.0));

        let flow = text(&shaper, TEXT, &style(), &obstacles, &[Frame::new(0.0, 0.0, 120.0, 400.0)]);
        assert_eq!(words(&flow).join(" ").replace(' ', ""), TEXT.replace(' ', ""));
    }

    #[test]
    fn text_goes_on_to_the_next_frame_and_no_further_than_it_has() {
        let shaper = CosmicShaper::headless();
        let one = text(&shaper, TEXT, &style(), &Obstacles::none(), &[box_of(200.0, 50.0)]);
        assert!(one.overflow);
        let both = text(&shaper, TEXT, &style(), &Obstacles::none(), &[box_of(200.0, 50.0), box_of(200.0, 500.0)]);
        assert!(!both.overflow);
        assert!(!both.frames[1].is_empty());
        assert_eq!(words(&both).join(" ").replace(' ', ""), TEXT.replace(' ', ""));
        // A paragraph does not leave one line behind at the foot of a frame.
        let mut prose = String::new();
        for _ in 0..8 {
            prose.push_str("Это абзац из нескольких строк, который переходит из рамки в рамку и не должен оставлять в конце рамки одну строку.\n");
        }
        // Seven lines in the first frame: a whole paragraph, and the first two lines of the next.
        let chained = text(&shaper, prose.trim_end(), &style(), &Obstacles::none(), &[box_of(150.0, 101.0), box_of(150.0, 800.0)]);
        assert!(!chained.overflow);
        let on: Vec<Vec<usize>> = chained.frames.iter().map(|frame| frame.iter().map(|line| line.paragraph).collect()).collect();
        // A paragraph that crosses from one frame to the next leaves two or more lines in each.
        let mut crossing = 0;
        for paragraph in 0..8 {
            let (first, second) = (on[0].iter().filter(|p| **p == paragraph).count(), on[1].iter().filter(|p| **p == paragraph).count());
            if first > 0 && second > 0 {
                crossing += 1;
                assert!(first >= 2 && second >= 2, "paragraph {paragraph}: {first} lines then {second}");
            }
        }
        assert!(crossing > 0, "no paragraph crossed: {on:?}");
    }

    #[test]
    fn a_line_is_aligned_and_justified_as_asked() {
        let shaper = CosmicShaper::headless();
        let short = "Короткая строка";
        let mut right = style();
        right.align = Align::Right;
        let flow = text(&shaper, short, &right, &Obstacles::none(), &[box_of(200.0, 100.0)]);
        let end = flow.frames[0][0].runs.iter().map(|run| run.x + run.width).fold(0.0, f64::max);
        assert!((end - 200.0).abs() < 1e-6, "{end}");
        let mut center = style();
        center.align = Align::Center;
        let flow = text(&shaper, short, &center, &Obstacles::none(), &[box_of(200.0, 100.0)]);
        let (start, end) = (flow.frames[0][0].runs[0].x, flow.frames[0][0].runs.iter().map(|run| run.x + run.width).fold(0.0, f64::max));
        assert!((start - (200.0 - end)).abs() < 1e-6, "{start} {end}");

        // Justified: every line but the last of a paragraph ends at the right edge.
        let mut justify = style();
        justify.align = Align::Justify;
        let flow = text(&shaper, TEXT, &justify, &Obstacles::none(), &[box_of(160.0, 400.0)]);
        let lines = &flow.frames[0];
        for (index, line) in lines.iter().enumerate() {
            let end = line.runs.iter().map(|run| run.x + run.width).fold(0.0, f64::max);
            if index + 1 < lines.len() {
                assert!((end - 160.0).abs() < 1e-6, "line {index} ends at {end}");
            } else {
                assert!(end < 160.0);
            }
        }
    }

    #[test]
    fn a_long_word_is_split_at_a_hyphen_only_when_asked() {
        let shaper = CosmicShaper::headless();
        let prose = "Серенький козлик пошёл гулять в лес и встретил там очень длинное слово электрофотополупроводниковый которое пришлось переносить по слогам чтобы строка не разъехалась";
        let plain = text(&shaper, prose, &style(), &Obstacles::none(), &[box_of(110.0, 200.0)]);
        assert!(words(&plain).iter().all(|line| !line.ends_with('-')));
        let mut russian = style();
        russian.hyphen = Hyphen::Russian;
        let split = text(&shaper, prose, &russian, &Obstacles::none(), &[box_of(110.0, 200.0)]);
        assert!(words(&split).iter().any(|line| line.ends_with('-')), "{:?}", words(&split));
        assert!(split.overflow == plain.overflow);
    }

    #[test]
    fn an_image_with_alpha_is_wrapped_by_its_edge() {
        let shaper = CosmicShaper::headless();
        let mut image = crate::hybrid::asset::Bitmap::new(2, 1);
        image.rgba = vec![0, 0, 0, 255, 0, 0, 0, 0].into();
        let mut bitmaps = Bitmaps::default();
        bitmaps.insert("cut", image);
        let siblings = vec![
            Object::new("body", Content::Text(TextContent { wrap: vec!["cut".into()], ..Default::default() })).at(0.0, 0.0, 200.0, 200.0),
            Object::new("cut", Content::Image(Picture { asset: "cut".into(), fit: crate::hybrid::model::Fit::Stretch })).at(100.0, 0.0, 100.0, 60.0),
        ];
        let obstacles = Obstacles::new(&siblings[0], &siblings[1..], &bitmaps, None, (200.0, 200.0));
        let flow = text(&shaper, TEXT, &style(), &obstacles, &[box_of(200.0, 300.0)]);
        assert_eq!(words(&flow).join(" ").replace(' ', ""), TEXT.replace(' ', ""));
        // Beside the cut-out the text stays out of the half of it that is opaque, x = 100 to 150, and goes on in the half cut away.
        for line in &flow.frames[0] {
            for run in &line.runs {
                if line.top < 60.0 + 6.0 {
                    assert!(run.x + run.width <= 100.0 + 0.5 || run.x >= 150.0 - 0.5, "over the cut-out: {:.1}..{:.1}", run.x, run.x + run.width);
                }
            }
        }
        assert!(flow.frames[0].iter().take_while(|line| line.top < 60.0 + 6.0).any(|line| line.runs.iter().any(|run| run.x >= 150.0)), "nothing set in the half cut away");
        // Below it, from the left edge again.
        let tops = || flow.frames[0].iter().map(|line| (line.top, line.runs.iter().map(|run| run.x).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert!(flow.frames[0].iter().any(|line| line.top >= 60.0 + 6.0 && line.runs[0].x == 0.0), "nothing below the cut-out from the left edge: {:?}", tops());
        assert!(flow.frames[0].iter().any(|line| line.top >= 60.0 && line.runs.iter().map(|run| run.x + run.width).fold(0.0, f64::max) > 150.0));
    }

    #[test]
    fn a_paragraph_keeps_a_gap_and_an_empty_frame_is_no_error() {
        let shaper = CosmicShaper::headless();
        let mut style = style();
        style.paragraph_gap = 20.0;
        let flow = text(&shaper, "Одна строка\n\nДругая строка", &style, &Obstacles::none(), &[box_of(200.0, 100.0)]);
        let lines = &flow.frames[0];
        assert_eq!(lines.len(), 2);
        assert!((lines[1].top - lines[0].top - lines[0].height - 20.0).abs() < 1e-9);
        assert!(!flow.overflow);
        let empty = text(&shaper, "", &style, &Obstacles::none(), &[box_of(10.0, 10.0)]);
        assert!(empty.frames[0].is_empty() && !empty.overflow);
        assert!(overflows(&shaper, "Слова, которые не поместятся", &style, &BTreeMap::new(), &Obstacles::none(), &[box_of(200.0, 3.0)])
.unwrap());
    }
}
