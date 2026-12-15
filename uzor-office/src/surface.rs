//! Bind object projections to one workbook revision. Geometry, selection and
//! chart kind do not enter the cache key. No host window or renderer required.
use crate::{
    formula::{Cell, Result as CellResult},
    linked::{Binding, Fault, Snapshot},
    objects::{Document, Id, Place, Source},
    workbook::{At, Range},
};
use std::sync::Arc;

/// Logical bounds shared by sheet and plot views. Origin is the top left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn right(self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(self) -> f64 {
        self.y + self.height
    }
}

type Chart = Result<Arc<Snapshot>, Fault>;

#[derive(Default)]
pub struct Views {
    charts: Vec<(Binding, Chart)>,
}

impl Views {
    /// Resolve visible charts once after a change. Pass only the active dock
    /// item to avoid walking every series in a long list of saved figures.
    pub fn resolve(
        &mut self,
        doc: &Document,
        dock: Option<Id>,
        mut read: impl FnMut(&str, usize, usize) -> CellResult<Cell>,
    ) {
        self.charts.clear();
        for object in doc.objects() {
            if object.place == Place::Dock && Some(object.id) != dock { continue; }
            let Source::Chart(link) = &object.source else { continue; };
            if self.chart(link).is_none() {
                let snapshot = link.snapshot(&mut read).map(Arc::new);
                self.charts.push((link.clone(), snapshot));
            }
        }
    }

    pub fn chart(&self, binding: &Binding) -> Option<&Chart> {
        self.charts.iter()
            .find(|(b, _)| b.sheet == binding.sheet && b.range == binding.range)
            .map(|(_, view)| view)
    }
}

/// A rectangular window into a bound sheet. Scrolling and resizing change
/// only the visible subset. Clicks always refer to the original coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub visible: Range,
    pub offset: At,
    pub limit: At,
}

impl Window {
    pub fn new(source: Range, offset: At, capacity: At) -> Self {
        let axis = |first: usize, last: usize, start: usize, count: usize| {
            let count = count.max(1);
            let limit = (last - first + 1).saturating_sub(count);
            let shift = start.min(limit);
            let start = first + shift;
            (start, start.saturating_add(count - 1).min(last), shift, limit)
        };
        let row = axis(source.first.0, source.last.0, offset.0, capacity.0);
        let col = axis(source.first.1, source.last.1, offset.1, capacity.1);
        Self {
            visible: Range::new((row.0, col.0), (row.1, col.1)),
            offset: (row.2, col.2),
            limit: (row.3, col.3),
        }
    }

    pub fn scroll(self, rows: isize, columns: isize) -> At {
        (
            self.offset.0.saturating_add_signed(rows).min(self.limit.0),
            self.offset.1.saturating_add_signed(columns).min(self.limit.1),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{linked::Kind, objects::Bounds};

    #[test]
    fn one_read_for_three_live_views_including_errors() {
        let mut doc = Document::default();
        let link = Binding::new("calc", Range::new((3,4),(12,4)), Kind::Curve).unwrap();
        let mut dock = None;
        for place in [Place::Canvas, Place::Cell { sheet: "calc".into(), at: (2,1) }, Place::Dock] {
            dock = Some(doc.insert(Source::Chart(link.clone()), place, Bounds::default()).unwrap());
        }
        let mut views = Views::default();
        let mut reads = 0;
        views.resolve(&doc, dock, |_,_,_| { reads += 1; Ok(Cell::Empty) });
        assert_eq!(reads, 1);
        assert_eq!(views.chart(&link).unwrap().as_ref().unwrap_err().at, (3,4));
    }

    #[test]
    fn resizing_and_scroll_preserve_source_coordinates() {
        let r = Range::new((6,4),(10006,10));
        let win = Window::new(r, (40,1), (12,3));
        assert_eq!(win.visible, Range::new((46,5),(57,7)));
        let last = Window::new(r, win.scroll(isize::MAX, 3), (18, 12));
        assert_eq!(last.visible.last, r.last);
        assert_eq!(last.visible.first, (9989,4));
        assert_eq!(last.scroll(-10000,-1), (0,0));
    }
}
