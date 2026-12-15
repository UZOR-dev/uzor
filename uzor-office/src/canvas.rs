//! Layered vector ink. Pointer input is in local logical pixels, storage in
//! normalized coordinates. A gesture has a live preview and one undo record.
//! Undo history, selection and pending gestures never enter the document.
use crate::studio::{Point, Stroke, Tool};
use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::{BTreeSet, VecDeque}, fmt::Write};

const HISTORY: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brush {
    pub rgb: [u8; 3],
    pub width: u8,
}

impl Default for Brush {
    fn default() -> Self { Self { rgb: [0; 3], width: 3 } }
}

impl Brush {
    fn bounded(self) -> Self { Self { width: self.width.clamp(1, 64), ..self } }

    pub fn color(self) -> String {
        let [r, g, b] = self.rgb;
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Draw(Tool),
    Select,
    Erase,
}

impl Default for Mode {
    fn default() -> Self { Self::Draw(Tool::Pen) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Mode(Mode),
    Brush(Brush),
    Delete,
    AddLayer,
    SelectLayer(usize),
    MoveLayer(usize),
    RemoveLayer,
    ToggleVisibility(usize),
    ToggleLock(usize),
    Undo,
    Redo,
}

#[derive(Debug, Serialize, Deserialize)]
struct Mark {
    stroke: Stroke,
    brush: Brush,
}

impl Mark {
    fn import(stroke: Stroke, brush: Brush) -> Option<Self> {
        let mut clean = Stroke { tool: stroke.tool, points: Vec::new() };
        for [x, y] in stroke.points {
            clean.push(x, y);
        }
        (!clean.points.is_empty()).then_some(Self { stroke: clean, brush: brush.bounded() })
    }

    fn bounds(&self) -> [Point; 2] {
        let mut bounds = [[1_f32; 2], [0_f32; 2]];
        for p in &self.stroke.points {
            for axis in 0..2 {
                bounds[0][axis] = bounds[0][axis].min(p[axis]);
                bounds[1][axis] = bounds[1][axis].max(p[axis]);
            }
        }
        bounds
    }

    fn intersects(&self, a: Point, b: Point, size: Point, radius: f32) -> bool {
        let hit = radius + self.brush.width as f32 * 0.5;
        let [lo, hi] = self.bounds();
        let pad = hit + if self.stroke.tool == Tool::Arrow { 14. } else { 1. };
        if (0..2).any(|i| {
            lo[i] * size[i] - pad > a[i].max(b[i]) || hi[i] * size[i] + pad < a[i].min(b[i])
        }) {
            return false;
        }
        self.stroke.paths(size[0], size[1]).iter().any(|path| {
            path.windows(2).any(|pair| touches(a, b, pair[0], pair[1], hit))
        })
    }
}

// A swept eraser also catches strokes between sparse pointer samples.
fn touches(a: Point, b: Point, c: Point, d: Point, radius: f32) -> bool {
    fn side(a: Point, b: Point, p: Point) -> f32 {
        (b[0]-a[0]) * (p[1]-a[1]) - (b[1]-a[1]) * (p[0]-a[0])
    }
    let near = |p: Point, a: Point, b: Point| {
        let (x, y) = (p[0]-a[0], p[1]-a[1]);
        let (u, v) = (b[0]-a[0], b[1]-a[1]);
        let t = ((x*u + y*v) / (u*u + v*v).max(f32::EPSILON)).clamp(0., 1.);
        (x-t*u).hypot(y-t*v) <= radius
    };
    (side(a,b,c) * side(a,b,d) < 0. && side(c,d,a) * side(c,d,b) < 0.)
        || near(a,c,d) || near(b,c,d) || near(c,a,b) || near(d,a,b)
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    hidden: bool,
    locked: bool,
    marks: Vec<Mark>,
}

impl Layer {
    pub fn visible(&self) -> bool { !self.hidden }
    pub fn locked(&self) -> bool { self.locked }
    pub fn editable(&self) -> bool { !self.hidden && !self.locked }
    pub fn len(&self) -> usize { self.marks.len() }
    pub fn is_empty(&self) -> bool { self.marks.is_empty() }
}

fn read_layers<'de, D: Deserializer<'de>>(de: D) -> Result<Vec<Layer>, D::Error> {
    let mut layers = Vec::<Layer>::deserialize(de)?;
    if layers.is_empty() { layers.push(Layer::default()); }
    for layer in &mut layers {
        layer.marks = layer.marks.drain(..)
            .filter_map(|m| Mark::import(m.stroke, m.brush))
            .collect();
    }
    Ok(layers)
}

#[derive(Debug)]
enum Gesture {
    Paint(Mark),
    Drag { index: usize, start: Point, delta: Point, bounds: [Point; 2] },
    Erase { from: Point, indices: BTreeSet<usize> },
}

// Entries own only displaced content. Undoing a command returns its inverse.
#[derive(Debug)]
enum Change {
    Insert(Vec<(usize, Mark)>),
    Remove(Vec<usize>),
    Replace(usize, Mark),
    AddLayer(Layer),
    RemoveLayer,
    MoveLayer(usize),
    Visibility,
    Lock,
}

#[derive(Debug, Default)]
struct Editor {
    active: usize,
    selected: Option<usize>,
    mode: Mode,
    brush: Brush,
    gesture: Option<Gesture>,
    undo: VecDeque<(usize, Change)>,
    redo: Vec<(usize, Change)>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Canvas {
    #[serde(deserialize_with = "read_layers")]
    layers: Vec<Layer>,
    #[serde(skip)]
    editor: Editor,
}

impl Default for Canvas {
    fn default() -> Self {
        Self { layers: vec![Layer::default()], editor: Editor::default() }
    }
}

fn normalized(p: Point, size: Point) -> Option<Point> {
    if !(0..2).all(|i| p[i].is_finite() && size[i].is_finite() && size[i] > 0.) {
        return None;
    }
    Some([(p[0]/size[0]).clamp(0., 1.), (p[1]/size[1]).clamp(0., 1.)])
}

impl Canvas {
    pub fn from_strokes(strokes: impl IntoIterator<Item = Stroke>, brush: Brush) -> Self {
        let mut canvas = Self::default();
        canvas.editor.brush = brush.bounded();
        canvas.layers[0].marks = strokes.into_iter().filter_map(|s| Mark::import(s, brush)).collect();
        canvas
    }

    /// Flatten visible marks for hosts that still read unstyled strokes.
    pub fn strokes(&self) -> impl Iterator<Item = &Stroke> {
        self.layers.iter().filter(|l| l.visible())
            .flat_map(|l| l.marks.iter().map(|m| &m.stroke))
    }

    pub fn layers(&self) -> &[Layer] { &self.layers }
    pub fn active(&self) -> usize { self.editor.active }
    pub fn selected(&self) -> Option<usize> { self.editor.selected }
    pub fn brush(&self) -> Brush { self.editor.brush }
    pub fn mode(&self) -> Mode { self.editor.mode }
    pub fn can_undo(&self) -> bool { !self.editor.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.editor.redo.is_empty() }
    pub fn cancel(&mut self) -> bool { self.editor.gesture.take().is_some() }

    /// Discard ephemeral state when unmounting a document, including undo payloads.
    pub fn end_session(&mut self) { self.editor = Editor::default(); }

    fn apply(&mut self, i: usize, change: Change) -> (usize, Change) {
        use Change::*;
        self.editor.active = i;
        self.editor.selected = None;
        let inverse = match change {
            Insert(marks) => {
                let mut ids = Vec::with_capacity(marks.len());
                for (id, mark) in marks {
                    self.layers[i].marks.insert(id, mark);
                    ids.push(id);
                }
                Remove(ids)
            }
            Remove(ids) => {
                let mut removed = Vec::with_capacity(ids.len());
                for id in ids.into_iter().rev() {
                    removed.push((id, self.layers[i].marks.remove(id)));
                }
                removed.reverse();
                Insert(removed)
            }
            Replace(id, mark) => {
                let old = std::mem::replace(&mut self.layers[i].marks[id], mark);
                self.editor.selected = Some(id);
                self.editor.brush = self.layers[i].marks[id].brush;
                Replace(id, old)
            }
            AddLayer(layer) => {
                self.layers.insert(i, layer);
                RemoveLayer
            }
            RemoveLayer => {
                self.editor.active = i.saturating_sub(1);
                AddLayer(self.layers.remove(i))
            }
            MoveLayer(to) => {
                let layer = self.layers.remove(i);
                self.layers.insert(to, layer);
                self.editor.active = to;
                return (to, MoveLayer(i));
            }
            Visibility => {
                self.layers[i].hidden = !self.layers[i].hidden;
                Visibility
            }
            Lock => {
                self.layers[i].locked = !self.layers[i].locked;
                Lock
            }
        };
        (i, inverse)
    }

    fn commit(&mut self, layer: usize, change: Change) -> bool {
        let inverse = self.apply(layer, change);
        self.editor.redo.clear();
        self.editor.undo.push_back(inverse);
        if self.editor.undo.len() > HISTORY { self.editor.undo.pop_front(); }
        true
    }

    /// Returns true only for a durable change. UI-only actions still need repainting.
    pub fn command(&mut self, command: Command) -> bool {
        use Command::*;
        self.cancel();
        let i = self.active();
        let n = self.layers.len();
        match command {
            Mode(m) => {
                self.editor.mode = m;
                self.editor.selected = None;
            }
            Brush(b) => {
                let brush = b.bounded();
                self.editor.brush = brush;
                if let Some(id) = self.selected() {
                    let mark = &self.layers[i].marks[id];
                    if mark.brush != brush {
                        let new = Mark { stroke: mark.stroke.clone(), brush };
                        return self.commit(i, Change::Replace(id, new));
                    }
                }
            }
            Delete => {
                if let Some(id) = self.selected() { return self.commit(i, Change::Remove(vec![id])); }
            }
            AddLayer => return self.commit(i+1, Change::AddLayer(Layer::default())),
            SelectLayer(to) if to < n => {
                self.editor.active = to;
                self.editor.selected = None;
            }
            MoveLayer(to) if to < n && to != i => return self.commit(i, Change::MoveLayer(to)),
            RemoveLayer if n > 1 && !self.layers[i].locked => return self.commit(i, Change::RemoveLayer),
            ToggleVisibility(index) if index < n => return self.commit(index, Change::Visibility),
            ToggleLock(index) if index < n => return self.commit(index, Change::Lock),
            Undo => {
                if let Some((layer, change)) = self.editor.undo.pop_back() {
                    let redo = self.apply(layer, change);
                    self.editor.redo.push(redo);
                    return true;
                }
            }
            Redo => {
                if let Some((layer, change)) = self.editor.redo.pop() {
                    let undo = self.apply(layer, change);
                    self.editor.undo.push_back(undo);
                    return true;
                }
            }
            _ => {}
        }
        false
    }

    /// The active layer is the only hit target, including for the eraser.
    pub fn begin(&mut self, p: Point, size: Point) -> bool {
        self.cancel();
        let Some(at) = normalized(p, size) else { return false };
        let layer = &self.layers[self.active()];
        if !layer.editable() { return false; }
        self.editor.selected = None;
        self.editor.gesture = Some(match self.mode() {
            Mode::Draw(tool) => Gesture::Paint(Mark {
                stroke: Stroke { tool, points: vec![at] }, brush: self.brush(),
            }),
            Mode::Select => {
                let Some(index) = layer.marks.iter().rposition(|m| m.intersects(p, p, size, 5.))
                    else { return false };
                let mark = &layer.marks[index];
                self.editor.selected = Some(index);
                self.editor.brush = mark.brush;
                Gesture::Drag { index, start: at, delta: [0.; 2], bounds: mark.bounds() }
            }
            Mode::Erase => Gesture::Erase { from: at, indices: BTreeSet::new() },
        });
        if self.mode() == Mode::Erase { self.drag(p, size); }
        true
    }

    pub fn drag(&mut self, p: Point, size: Point) {
        let Some(at) = normalized(p, size) else { return };
        let i = self.active();
        match &mut self.editor.gesture {
            Some(Gesture::Paint(m)) => m.stroke.push(at[0], at[1]),
            Some(Gesture::Drag { start, delta, bounds, .. }) => {
                for axis in 0..2 {
                    delta[axis] = (at[axis] - start[axis]).clamp(-bounds[0][axis], 1.-bounds[1][axis]);
                }
            }
            Some(Gesture::Erase { from, indices }) => {
                let px = |p: Point| [p[0]*size[0], p[1]*size[1]];
                for (id, m) in self.layers[i].marks.iter().enumerate() {
                    if !indices.contains(&id) && m.intersects(px(*from), px(at), size, 6.) {
                        indices.insert(id);
                    }
                }
                *from = at;
            }
            None => {}
        }
    }

    /// Include the pointer-up sample even when the host coalesced motion events.
    pub fn finish(&mut self, p: Point, size: Point) -> bool {
        if self.editor.gesture.is_none() { return false; }
        self.drag(p, size);
        let i = self.active();
        let change = match self.editor.gesture.take() {
            Some(Gesture::Paint(m)) => Change::Insert(vec![(self.layers[i].len(), m)]),
            Some(Gesture::Drag { index, delta, .. }) if delta != [0., 0.] => {
                let m = &self.layers[i].marks[index];
                let mut stroke = m.stroke.clone();
                for p in &mut stroke.points {
                    for axis in 0..2 { p[axis] = (p[axis] + delta[axis]).clamp(0., 1.); }
                }
                Change::Replace(index, Mark { stroke, brush: m.brush })
            }
            Some(Gesture::Erase { indices, .. }) if !indices.is_empty() => {
                Change::Remove(indices.into_iter().collect())
            }
            _ => return false,
        };
        self.commit(i, change)
    }

    fn delta(&self, layer: usize, id: usize) -> Point {
        match &self.editor.gesture {
            Some(Gesture::Drag { index, delta, .. }) if layer == self.active() && id == *index => *delta,
            _ => [0.; 2],
        }
    }

    /// Selection envelope in local pixels, including arrowheads and the current drag.
    pub fn selection_bounds(&self, size: Point) -> Option<[Point; 2]> {
        normalized([0.; 2], size)?;
        let id = self.selected()?;
        let m = &self.layers[self.active()].marks[id];
        let delta = self.delta(self.active(), id);
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        let pad = m.brush.width as f32 * 0.5;
        for p in m.stroke.paths(size[0], size[1]).into_iter().flatten() {
            for axis in 0..2 {
                let v = p[axis] + delta[axis] * size[axis];
                lo[axis] = lo[axis].min(v - pad);
                hi[axis] = hi[axis].max(v + pad);
            }
        }
        Some([lo, hi])
    }

    /// Visit polylines back to front. Pass `preview = false` for clean exports.
    pub fn paths(&self, size: Point, preview: bool, mut emit: impl FnMut(usize, Brush, &[Point])) {
        if normalized([0.; 2], size).is_none() { return; }
        for (i, layer) in self.layers.iter().enumerate() {
            if layer.hidden { continue; }
            let mut draw = |m: &Mark, delta: Point| {
                for mut path in m.stroke.paths(size[0], size[1]) {
                    if delta != [0., 0.] {
                        for p in &mut path {
                            p[0] += delta[0] * size[0];
                            p[1] += delta[1] * size[1];
                        }
                    }
                    emit(i, m.brush, &path);
                }
            };
            let gesture = if preview && i == self.active() { self.editor.gesture.as_ref() } else { None };
            for (id, m) in layer.marks.iter().enumerate() {
                if matches!(gesture, Some(Gesture::Erase { indices, .. }) if indices.contains(&id)) {
                    continue;
                }
                draw(m, if preview { self.delta(i, id) } else { [0.; 2] });
            }
            if let Some(Gesture::Paint(m)) = gesture { draw(m, [0.; 2]); }
        }
    }

    /// Render to any Uzor backend. Hosts draw selection adorners separately.
    #[cfg(feature = "figures")]
    pub fn draw(&self, ctx: &mut dyn uzor::render::RenderContext, r: uzor::Rect, preview: bool) {
        ctx.save();
        ctx.clip_rect(r.x, r.y, r.width, r.height);
        ctx.set_line_cap("round");
        ctx.set_line_join("round");
        let mut previous = None;
        self.paths([r.width as f32, r.height as f32], preview, |_, brush, path| {
            if previous != Some(brush) {
                ctx.set_stroke_color(&brush.color());
                ctx.set_stroke_width(brush.width as f64);
                previous = Some(brush);
            }
            ctx.begin_path();
            ctx.move_to(r.x + path[0][0] as f64, r.y + path[0][1] as f64);
            for &[x, y] in &path[1..] { ctx.line_to(r.x + x as f64, r.y + y as f64); }
            ctx.stroke();
        });
        ctx.restore();
    }

    /// Standalone transparent SVG with one group per visible nonempty layer.
    pub fn svg(&self, width: u32, height: u32) -> String {
        let (w, h) = (width.max(1), height.max(1));
        let mut out = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" fill="none" stroke-linecap="round" stroke-linejoin="round">"#
        );
        let mut group = None;
        self.paths([w as f32, h as f32], false, |i, b, points| {
            if group != Some(i) {
                if group.is_some() { out.push_str("</g>"); }
                let _ = write!(out, r#"<g id="layer-{}">"#, i + 1);
                group = Some(i);
            }
            let _ = write!(out, r#"<polyline stroke="{}" stroke-width="{}" points=""#, b.color(), b.width);
            for [x, y] in points { let _ = write!(out, "{x:.2},{y:.2} "); }
            out.push_str(r#""/>"#);
        });
        if group.is_some() { out.push_str("</g>"); }
        out.push_str("</svg>");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SIZE: Point = [200., 100.];

    fn line(c: &mut Canvas, x: f32) {
        c.command(Command::Mode(Mode::Draw(Tool::Line)));
        assert!(c.begin([x, 20.], SIZE));
        assert!(c.finish([x, 80.], SIZE));
    }

    #[test]
    fn eraser_sweeps_whole_segments_and_undo_restores_order() {
        let mut c = Canvas::default();
        for x in [20., 60., 100., 180.] { line(&mut c, x); }
        let before = c.svg(200, 100);
        c.command(Command::Mode(Mode::Erase));
        c.begin([40., 50.], SIZE);
        c.drag([140., 50.], SIZE);
        assert_eq!(c.svg(200, 100), before);
        let mut preview = 0;
        c.paths(SIZE, true, |_, _, _| preview += 1);
        assert_eq!(preview, 2);
        assert!(c.finish([140., 50.], SIZE));
        assert_eq!(c.strokes().count(), 2);
        assert!(c.command(Command::Undo));
        assert_eq!(c.svg(200, 100), before);
        assert!(c.command(Command::Redo));
        assert_eq!(c.layers()[0].len(), 2);
    }

    #[test]
    fn drag_preserves_geometry_and_cancel_discards_preview() {
        let mut c = Canvas::default();
        line(&mut c, 100.);
        c.command(Command::Mode(Mode::Select));
        assert!(c.begin([100., 50.], SIZE));
        c.drag([120., 60.], SIZE);
        assert!(c.selection_bounds(SIZE).unwrap()[0][0] > 110.);
        assert!(c.cancel());
        assert!(c.selection_bounds(SIZE).unwrap()[0][0] < 100.);
        c.begin([100., 50.], SIZE);
        c.finish([220., 180.], SIZE);
        let moved = c.strokes().next().unwrap();
        assert_eq!(moved.points[1], [1., 1.]);
        assert!((moved.points[0][1] - 0.4).abs() < 0.00001);
        assert!(c.command(Command::Brush(Brush { rgb: [16, 32, 255], width: 7 })));
        assert!(c.svg(200,100).contains("#1020ff"));
        assert!(c.command(Command::Delete));
        assert_eq!(c.strokes().count(), 0);
        for _ in 0..3 { assert!(c.command(Command::Undo)); }
        assert_eq!(c.strokes().next().unwrap().points[0], [0.5, 0.2]);
        line(&mut c, 70.);
        assert!(!c.can_redo());
    }

    #[test]
    fn layers_lock_reorder_and_legacy_import() {
        let old = Stroke { tool: Tool::Arrow, points: vec![[-2., 0.], [1., 0.5]] };
        let mut c = Canvas::from_strokes([old], Brush::default());
        assert!(c.svg(100, 100).contains("0.00,0.00 100.00,50.00"));
        assert!(c.command(Command::AddLayer));
        line(&mut c, 80.);
        assert!(c.command(Command::ToggleVisibility(0)));
        assert_eq!(c.svg(100,100).matches("<polyline").count(), 1);
        assert!(!c.begin([20., 20.], SIZE));
        assert!(c.command(Command::ToggleLock(1)));
        assert!(!c.begin([20., 20.], SIZE));
        assert!(!c.command(Command::RemoveLayer));
        assert!(c.command(Command::MoveLayer(0)));
        assert!(c.layers()[0].locked());
        assert!(c.command(Command::Undo));
        assert!(c.layers()[1].locked());
        assert!(c.command(Command::Undo));
        assert!(c.command(Command::RemoveLayer));
        assert_eq!(c.layers().len(), 1);
        assert!(!c.command(Command::RemoveLayer));
        assert!(c.command(Command::Undo));
        assert_eq!(c.strokes().count(), 1);
    }
}
