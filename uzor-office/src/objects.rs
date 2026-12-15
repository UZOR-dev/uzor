//! Live worksheet objects. A source describes what to resolve, a placement
//! describes where to show it. No samples, rendered pixels or host IDs are
//! copied from the sheet. The host resolves bindings against its current data.
use crate::{
    canvas::{self, Canvas},
    linked::{Binding, Fault, Kind},
    workbook::{At, Range},
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{collections::HashMap, fmt};

/// Document-local, monotonic identifiers remain exact in JSON number consumers.
pub type Id = u64;
const MAX_ID: Id = (1 << 53) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Missing(Id),
    InvalidId(Id),
    DuplicateId(Id),
    InvalidReference,
    InvalidBinding(Fault),
    InvalidBounds,
    IncompatiblePlace,
    NotChart(Id),
    Exhausted,
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(id) => write!(out, "Unknown object {id}"),
            Self::InvalidId(id) => write!(out, "Invalid object ID {id}"),
            Self::DuplicateId(id) => write!(out, "Duplicate object ID {id}"),
            Self::InvalidReference => out.write_str("Invalid worksheet reference"),
            Self::InvalidBinding(fault) => write!(out, "Invalid chart binding at {:?}", fault.at),
            Self::InvalidBounds => out.write_str("Non-finite object geometry"),
            Self::IncompatiblePlace => out.write_str("Only a chart can be attached to a cell or dock"),
            Self::NotChart(id) => write!(out, "Object {id} is not a chart"),
            Self::Exhausted => out.write_str("Object ID space exhausted"),
        }
    }
}

impl std::error::Error for Error {}

fn check_address(sheet: &str, (row, col): At) -> Result<(), Error> {
    if sheet.trim().is_empty() || !(1..=1_048_576).contains(&row) || !(1..=16_384).contains(&col) {
        Err(Error::InvalidReference)
    } else {
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Source {
    Cells { sheet: String, range: Range },
    Chart(Binding),
}

impl Source {
    fn checked(self) -> Result<Self, Error> {
        let Range { first, last } = self.range();
        if first.0 > last.0 || first.1 > last.1 { return Err(Error::InvalidReference); }
        match self {
            Self::Cells { sheet, range } => {
                check_address(&sheet, range.first)?;
                check_address(&sheet, range.last)?;
                Ok(Self::Cells { sheet, range })
            }
            Self::Chart(b) => Binding::new(b.sheet, b.range, b.kind)
                .map(Self::Chart)
                .map_err(Error::InvalidBinding),
        }
    }

    pub fn sheet(&self) -> &str {
        match self {
            Self::Cells { sheet, .. } => sheet,
            Self::Chart(b) => &b.sheet,
        }
    }

    pub fn range(&self) -> Range {
        match self {
            Self::Cells { range, .. } => *range,
            Self::Chart(b) => b.range,
        }
    }
}

/// A cell is an anchor in the destination sheet. It may belong to a different
/// sheet from the source. Placement never writes to the underlying cell.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Place {
    Canvas,
    Cell { sheet: String, at: At },
    Dock,
}

impl Place {
    fn check(&self, source: &Source) -> Result<(), Error> {
        if !matches!(self, Self::Canvas) && !matches!(source, Source::Chart(_)) {
            return Err(Error::IncompatiblePlace);
        }
        if let Self::Cell { sheet, at } = self { check_address(sheet, *at)?; }
        Ok(())
    }
}

/// Relative to the full canvas with its origin at the upper left. The last
/// canvas rectangle is retained while an object is attached to a cell.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Default for Bounds {
    fn default() -> Self { Self::new(0.1, 0.1, 0.4, 0.3) }
}

impl Bounds {
    pub const MIN_WIDTH: f64 = 0.04;
    pub const MIN_HEIGHT: f64 = 0.04;

    /// Bounds are checked and fitted when entering a document, including on load.
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    /// Fit the size first, then move the origin so the whole object is visible.
    pub fn fitted(self) -> Result<Self, Error> {
        if ![self.x, self.y, self.width, self.height].iter().all(|v| v.is_finite()) {
            return Err(Error::InvalidBounds);
        }
        let width = self.width.clamp(Self::MIN_WIDTH, 1.);
        let height = self.height.clamp(Self::MIN_HEIGHT, 1.);
        Ok(Self {
            x: self.x.clamp(0., 1. - width),
            y: self.y.clamp(0., 1. - height),
            width,
            height,
        })
    }

    pub fn contains(self, x: f64, y: f64) -> bool {
        self.x <= x && x <= self.x + self.width && self.y <= y && y <= self.y + self.height
    }

    fn translated(self, dx: f64, dy: f64) -> Result<Self, Error> {
        Self { x: self.x + dx, y: self.y + dy, ..self }.fitted()
    }

    // Resizing from the lower right keeps the opposite corner fixed.
    fn resized(self, width: f64, height: f64) -> Result<Self, Error> {
        if !width.is_finite() || !height.is_finite() { return Err(Error::InvalidBounds); }
        Ok(Self {
            width: width.min(1. - self.x).max(Self::MIN_WIDTH),
            height: height.min(1. - self.y).max(Self::MIN_HEIGHT),
            ..self
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: Id,
    pub source: Source,
    pub place: Place,
    #[serde(default)]
    pub bounds: Bounds,
}

impl Object {
    pub fn sheet(&self) -> &str { self.source.sheet() }
    pub fn range(&self) -> Range { self.source.range() }
}

/// Commands operate on IDs, never mutable positions in the stacking order.
/// Move uses normalized deltas. Resize uses absolute normalized dimensions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Insert { source: Source, place: Place, #[serde(default)] bounds: Bounds },
    Duplicate { id: Id },
    Remove { id: Id },
    Place { id: Id, place: Place },
    SetBounds { id: Id, bounds: Bounds },
    Move { id: Id, dx: f64, dy: f64 },
    Resize { id: Id, width: f64, height: f64 },
    Reorder { id: Id, index: usize },
    Select { id: Option<Id> },
    Bind { id: Id, source: Source },
    Kind { id: Id, kind: Kind },
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    last_id: Id,
    objects: Vec<Object>,
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    id: Id,
    start: [f64; 2],
    resize: bool,
    initial: Bounds,
    preview: Bounds,
}

/// A document owns its stacking order and stable ID counter. Its lookup
/// indices, selection and live drag preview are rebuilt or reset on load.
#[derive(Clone, Debug, Default)]
pub struct Document {
    saved: Saved,
    indices: HashMap<Id, usize>,
    anchors: HashMap<String, HashMap<At, Id>>,
    selected: Option<Id>,
    gesture: Option<Drag>,
}

impl Serialize for Document {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.saved.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Document {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::restore(Saved::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl Document {
    fn restore(saved: Saved) -> Result<Self, Error> {
        if saved.last_id > MAX_ID { return Err(Error::InvalidId(saved.last_id)); }
        let mut doc = Self::default();
        doc.saved.last_id = saved.last_id;
        for object in saved.objects {
            doc.push(object.id, object.source, object.place, object.bounds)?;
        }
        Ok(doc)
    }

    fn track(&mut self, index: usize) {
        let obj = &self.saved.objects[index];
        self.indices.insert(obj.id, index);
        if let Place::Cell { sheet, at } = &obj.place {
            self.anchors.entry(sheet.clone()).or_default().insert(*at, obj.id);
        }
    }

    fn reindex(&mut self) {
        self.indices.clear();
        self.anchors.clear();
        for i in 0..self.saved.objects.len() { self.track(i); }
    }

    fn push(&mut self, id: Id, source: Source, place: Place, bounds: Bounds) -> Result<(), Error> {
        if id == 0 || id > MAX_ID { return Err(Error::InvalidId(id)); }
        if self.indices.contains_key(&id) { return Err(Error::DuplicateId(id)); }
        let source = source.checked()?;
        place.check(&source)?;
        let obj = Object { id, source, place, bounds: bounds.fitted()? };
        let i = self.saved.objects.len();
        self.saved.objects.push(obj);
        self.track(i);
        self.saved.last_id = self.saved.last_id.max(id);
        Ok(())
    }

    fn index(&self, id: Id) -> Result<usize, Error> {
        self.indices.get(&id).copied().ok_or(Error::Missing(id))
    }

    /// Back to front, including cell-anchored and docked objects.
    pub fn objects(&self) -> &[Object] { &self.saved.objects }

    pub fn get(&self, id: Id) -> Option<&Object> {
        self.saved.objects.get(*self.indices.get(&id)?)
    }

    /// Topmost object at this address. An underlying attachment is revealed
    /// if its covering object is moved, detached or deleted.
    pub fn cell(&self, sheet: &str, at: At) -> Option<&Object> {
        self.get(*self.anchors.get(sheet)?.get(&at)?)
    }

    pub fn selected(&self) -> Option<Id> { self.selected }

    pub fn select(&mut self, id: Option<Id>) -> bool {
        if id.is_some_and(|id| !self.indices.contains_key(&id)) { return false; }
        self.cancel();
        self.selected = id;
        true
    }

    /// Return the preview while dragging. Object fields remain the committed
    /// geometry, so serializing during a gesture is safe.
    pub fn bounds(&self, id: Id) -> Option<Bounds> {
        if let Some(g) = self.gesture.filter(|g| g.id == id) { return Some(g.preview); }
        self.get(id).map(|o| o.bounds)
    }

    pub fn hit(&self, x: f64, y: f64) -> Option<Id> {
        self.objects().iter().rev().find(|obj| {
            obj.place == Place::Canvas && self.bounds(obj.id).is_some_and(|b| b.contains(x, y))
        }).map(|o| o.id)
    }

    pub fn insert(&mut self, source: Source, place: Place, bounds: Bounds) -> Result<Id, Error> {
        if self.saved.last_id >= MAX_ID { return Err(Error::Exhausted); }
        let id = self.saved.last_id + 1;
        self.push(id, source, place, bounds)?;
        self.select(Some(id));
        Ok(id)
    }

    /// The new canvas object links to the same live range without copying any data.
    pub fn duplicate(&mut self, id: Id) -> Result<Id, Error> {
        let mut obj = self.get(id).ok_or(Error::Missing(id))?.clone();
        if obj.place == Place::Canvas {
            let b = obj.bounds;
            let offset = |end: f64| if end + 0.025 > 1. { -0.025 } else { 0.025 };
            obj.bounds = b.translated(offset(b.x + b.width), offset(b.y + b.height))?;
        }
        self.insert(obj.source, Place::Canvas, obj.bounds)
    }

    pub fn remove(&mut self, id: Id) -> bool {
        let Ok(i) = self.index(id) else { return false };
        self.saved.objects.remove(i);
        self.reindex();
        if self.selected == Some(id) { self.select(None); }
        true
    }

    pub fn place(&mut self, id: Id, place: Place) -> Result<(), Error> {
        let i = self.index(id)?;
        place.check(&self.saved.objects[i].source)?;
        self.cancel();
        self.saved.objects[i].place = place;
        self.reindex();
        Ok(())
    }

    pub fn set_bounds(&mut self, id: Id, bounds: Bounds) -> Result<(), Error> {
        let i = self.index(id)?;
        let bounds = bounds.fitted()?;
        self.cancel();
        self.saved.objects[i].bounds = bounds;
        Ok(())
    }

    /// Zero is the back. A destination past the end brings the object to front.
    pub fn reorder(&mut self, id: Id, index: usize) -> Result<(), Error> {
        let from = self.index(id)?;
        let to = index.min(self.saved.objects.len() - 1);
        if from != to {
            let obj = self.saved.objects.remove(from);
            self.saved.objects.insert(to, obj);
            self.reindex();
        }
        Ok(())
    }

    /// Returns the affected ID, or None after deletion or deselection.
    pub fn apply(&mut self, cmd: Command) -> Result<Option<Id>, Error> {
        match cmd {
            Command::Insert { source, place, bounds } => self.insert(source, place, bounds).map(Some),
            Command::Duplicate { id } => self.duplicate(id).map(Some),
            Command::Remove { id } => {
                if !self.remove(id) { return Err(Error::Missing(id)); }
                Ok(None)
            }
            Command::Select { id } => {
                if let Some(id) = id { self.index(id)?; }
                self.select(id);
                Ok(id)
            }
            Command::Place { id, place } => self.place(id, place).map(|_| Some(id)),
            Command::SetBounds { id, bounds } => self.set_bounds(id, bounds).map(|_| Some(id)),
            Command::Reorder { id, index } => self.reorder(id, index).map(|_| Some(id)),
            Command::Move { id, dx, dy } => {
                let b = self.get(id).ok_or(Error::Missing(id))?.bounds;
                self.set_bounds(id, b.translated(dx, dy)?)?;
                Ok(Some(id))
            }
            Command::Resize { id, width, height } => {
                let b = self.get(id).ok_or(Error::Missing(id))?.bounds;
                self.set_bounds(id, b.resized(width, height)?)?;
                Ok(Some(id))
            }
            Command::Bind { id, source } => {
                let i = self.index(id)?;
                let source = source.checked()?;
                self.saved.objects[i].place.check(&source)?;
                self.saved.objects[i].source = source;
                Ok(Some(id))
            }
            Command::Kind { id, kind } => {
                let i = self.index(id)?;
                let Source::Chart(b) = &mut self.saved.objects[i].source else {
                    return Err(Error::NotChart(id));
                };
                b.kind = kind;
                Ok(Some(id))
            }
        }
    }
}

impl Document {
    /// Pick the topmost object. The grip is a normalized region inside its
    /// lower-right corner, usually the desired hit size in pixels / viewport.
    pub fn begin(&mut self, x: f64, y: f64, grip: [f64; 2]) -> Option<Id> {
        if ![x, y, grip[0], grip[1]].iter().all(|v| v.is_finite()) { return None; }
        self.cancel();
        let Some(id) = self.hit(x, y) else {
            self.select(None);
            return None;
        };
        let b = self.get(id)?.bounds;
        let resize = grip[0] > 0. && grip[1] > 0.
            && x >= b.x + b.width - grip[0].min(b.width * 0.5)
            && y >= b.y + b.height - grip[1].min(b.height * 0.5);
        self.begin_drag(id, x, y, resize).then_some(id)
    }

    /// Capture an explicit handle, e.g. a handle drawn outside the object's bounds.
    pub fn begin_drag(&mut self, id: Id, x: f64, y: f64, resize: bool) -> bool {
        let Some(obj) = self.get(id) else { return false };
        if obj.place != Place::Canvas || !x.is_finite() || !y.is_finite() { return false; }
        let initial = obj.bounds;
        self.selected = Some(id);
        self.gesture = Some(Drag {
            id, start: [x, y], resize, initial, preview: initial,
        });
        true
    }

    /// Compute from the original capture on every event. Overshooting a
    /// boundary and returning never accumulates clamping or rounding drift.
    pub fn drag(&mut self, x: f64, y: f64) -> bool {
        let Some(g) = &mut self.gesture else { return false };
        let (dx, dy) = (x - g.start[0], y - g.start[1]);
        let candidate = if g.resize {
            g.initial.resized(g.initial.width + dx, g.initial.height + dy)
        } else {
            g.initial.translated(dx, dy)
        };
        let Ok(next) = candidate else { return false };
        let changed = next != g.preview;
        g.preview = next;
        changed
    }

    /// Commit only a changed rectangle, including a coalesced pointer-up event.
    pub fn finish(&mut self, x: f64, y: f64) -> bool {
        if !x.is_finite() || !y.is_finite() {
            self.cancel();
            return false;
        }
        self.drag(x, y);
        let Some(g) = self.gesture.take() else { return false };
        g.preview != g.initial && self.set_bounds(g.id, g.preview).is_ok()
    }

    pub fn cancel(&mut self) -> bool { self.gesture.take().is_some() }

    /// Optional shared input path for hosts layering live objects over ink.
    /// Coordinates are local logical pixels, as for Canvas::begin.
    pub fn begin_canvas(
        &mut self, ink: &mut Canvas, point: [f32; 2], size: [f32; 2], grip_px: f32,
    ) -> bool {
        let Some([x, y]) = normalized(point, size) else { return false };
        self.select(None);
        if ink.mode() == canvas::Mode::Select {
            let grip = [grip_px as f64 / size[0] as f64, grip_px as f64 / size[1] as f64];
            if self.begin(x, y, grip).is_some() {
                // Clear any existing stroke selection while keeping the tool.
                ink.command(canvas::Command::Mode(canvas::Mode::Select));
                return true;
            }
        }
        ink.begin(point, size)
    }

    pub fn drag_canvas(&mut self, ink: &mut Canvas, point: [f32; 2], size: [f32; 2]) {
        if self.gesture.is_some() {
            if let Some([x, y]) = normalized(point, size) { self.drag(x, y); }
        } else {
            ink.drag(point, size);
        }
    }

    pub fn finish_canvas(&mut self, ink: &mut Canvas, point: [f32; 2], size: [f32; 2]) -> bool {
        if self.gesture.is_none() { return ink.finish(point, size); }
        let Some([x, y]) = normalized(point, size) else {
            self.cancel();
            return false;
        };
        self.finish(x, y)
    }
}

fn normalized(point: [f32; 2], size: [f32; 2]) -> Option<[f64; 2]> {
    if !(0..2).all(|i| point[i].is_finite() && size[i].is_finite() && size[i] > 0.) {
        return None;
    }
    Some([point[0] as f64 / size[0] as f64, point[1] as f64 / size[1] as f64])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart() -> Source {
        let b = Binding::new("source", Range::new((2, 1), (12, 1)), Kind::Curve).unwrap();
        Source::Chart(b)
    }

    fn cells() -> Source {
        Source::Cells { sheet: "source".into(), range: Range::new((1, 1), (6, 8)) }
    }

    fn anchor() -> Place { Place::Cell { sheet: "destination".into(), at: (4, 3) } }

    #[test]
    fn duplicate_reuses_the_range_and_ids_survive_deletion_and_reload() {
        let mut doc = Document::default();
        let a = doc.insert(chart(), Place::Dock, Bounds::default()).unwrap();
        let b = doc.duplicate(a).unwrap();
        assert_eq!(doc.selected(), Some(b));
        assert_eq!(doc.get(b).unwrap().place, Place::Canvas);
        assert_eq!(doc.get(a).unwrap().range(), doc.get(b).unwrap().range());
        assert_eq!(doc.get(b).unwrap().sheet(), "source");
        doc.apply(Command::Kind { id: b, kind: Kind::Histogram }).unwrap();
        assert_eq!(doc.get(a).unwrap().source, chart());
        assert_ne!(doc.get(b).unwrap().source, chart());
        doc.remove(b);
        let mut loaded = Document::restore(doc.saved).unwrap();
        assert!(loaded.duplicate(a).unwrap() > b);
        assert!(matches!(loaded.apply(Command::Remove { id: b }), Err(Error::Missing(_))));
    }

    #[test]
    fn z_order_selects_top_object_and_restores_covered_cell() {
        let mut doc = Document::default();
        let a = doc.insert(chart(), anchor(), Bounds::default()).unwrap();
        let b = doc.insert(chart(), anchor(), Bounds::default()).unwrap();
        assert_eq!(doc.cell("destination", (4, 3)).unwrap().id, b);
        assert!(doc.cell("source", (4, 3)).is_none());
        doc.reorder(b, 0).unwrap();
        assert_eq!(doc.cell("destination", (4, 3)).unwrap().id, a);
        doc.place(a, Place::Canvas).unwrap();
        assert_eq!(doc.cell("destination", (4, 3)).unwrap().id, b);
        doc.place(b, Place::Canvas).unwrap();
        assert!(doc.cell("destination", (4, 3)).is_none());
        assert_eq!(doc.hit(0.25, 0.25), Some(a));
        doc.reorder(b, usize::MAX).unwrap();
        assert_eq!(doc.begin(0.25, 0.25, [0.02; 2]), Some(b));
        assert!(doc.remove(b));
        assert_eq!(doc.selected(), None);
        assert!(!doc.finish(0.4, 0.5));
        assert_eq!(doc.hit(0.25, 0.25), Some(a));
    }

    #[test]
    fn preview_is_transient_and_resize_preserves_the_opposite_corner() {
        let mut doc = Document::default();
        let bounds = Bounds::new(0.25, 0.25, 0.25, 0.25);
        let a = doc.insert(cells(), Place::Canvas, bounds).unwrap();
        assert_eq!(doc.begin(0.3, 0.3, [0.02; 2]), Some(a));
        assert!(doc.drag(-2., 2.));
        assert_eq!(doc.bounds(a).unwrap(), Bounds::new(0., 0.75, 0.25, 0.25));
        assert_eq!(doc.hit(0.05, 0.9), Some(a));
        let loaded = Document::restore(doc.saved.clone()).unwrap();
        assert_eq!(loaded.bounds(a), Some(bounds));
        assert_eq!(loaded.selected(), None);
        assert!(!doc.finish(0.3, 0.3));
        doc.begin(0.49, 0.49, [0.02; 2]);
        assert!(doc.finish(2., -2.));
        assert_eq!(doc.bounds(a), Some(Bounds::new(0.25, 0.25, 0.75, Bounds::MIN_HEIGHT)));
        assert!(doc.begin_drag(a, 0.5, 0.25, false));
        doc.drag(0., 0.);
        assert!(doc.cancel());
        assert_eq!(doc.get(a).unwrap().bounds.x, 0.25);
    }

    #[test]
    fn malformed_sources_and_incompatible_targets_are_rejected_atomically() {
        let mut doc = Document::default();
        for range in [
            Range::new((0, 1), (2, 2)),
            Range::new((1, 1), (1, 16_385)),
            Range { first: (5, 1), last: (1, 1) },
        ] {
            let source = Source::Cells { sheet: "source".into(), range };
            assert_eq!(doc.insert(source, Place::Canvas, Bounds::default()), Err(Error::InvalidReference));
            let b = Binding { sheet: "source".into(), range, kind: Kind::Bars };
            assert!(doc.insert(Source::Chart(b), Place::Canvas, Bounds::default()).is_err());
        }
        assert_eq!(doc.insert(cells(), anchor(), Bounds::default()), Err(Error::IncompatiblePlace));
        let id = doc.insert(chart(), Place::Dock, Bounds::default()).unwrap();
        assert_eq!(id, 1);
        let before = doc.get(id).unwrap().clone();
        assert_eq!(doc.apply(Command::Bind { id, source: cells() }), Err(Error::IncompatiblePlace));
        assert!(doc.apply(Command::Move { id, dx: f64::NAN, dy: 0. }).is_err());
        assert!(doc.apply(Command::Resize { id, width: f64::INFINITY, height: 1. }).is_err());
        assert!(doc.place(id, Place::Cell { sheet: "dst".into(), at: (1, 0) }).is_err());
        assert_eq!(doc.get(id), Some(&before));
        let mut damaged = doc.saved.clone();
        damaged.objects.push(before);
        assert!(matches!(Document::restore(damaged), Err(Error::DuplicateId(1))));
        let mut damaged = doc.saved;
        damaged.objects[0].source = Source::Cells {
            sheet: "src".into(), range: Range::new((1, 0), (1, 1)),
        };
        assert!(matches!(Document::restore(damaged), Err(Error::InvalidReference)));
    }

    #[test]
    fn selection_routes_to_object_while_pen_draws_over_it() {
        let mut doc = Document::default();
        let id = doc.insert(cells(), Place::Canvas, Bounds::default()).unwrap();
        let mut ink = Canvas::default();
        let size = [800., 400.];
        assert!(doc.begin_canvas(&mut ink, [120., 80.], size, 12.));
        assert!(doc.finish_canvas(&mut ink, [160., 80.], size));
        ink.command(canvas::Command::Mode(canvas::Mode::Select));
        assert!(doc.begin_canvas(&mut ink, [120., 80.], size, 12.));
        doc.drag_canvas(&mut ink, [400., 260.], size);
        assert!(doc.finish_canvas(&mut ink, [400., 260.], size));
        assert_eq!(doc.selected(), Some(id));
        assert_eq!(ink.strokes().count(), 1);
        assert!(doc.begin_canvas(&mut ink, [120., 80.], size, 12.));
        assert_eq!(doc.selected(), None);
        assert_eq!(ink.selected(), Some(0));
    }
}
