//! Geometry for a scrollable worksheet range. The host supplies the content
//! rectangle and draws only the cells in the visible window.
use crate::{
    surface::Window,
    workbook::{At, Range},
};

pub use crate::surface::Rect;

impl Rect {
    fn from_axes((x, width): (f64, f64), (y, height): (f64, f64)) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct RangeView {
    pub window: Window,
    rows: Axis,
    columns: Axis,
}

impl RangeView {
    /// Source addresses are one-based. The zero-based scroll offset is
    /// clamped by the window, including when a resize exposes more cells.
    pub fn new(source: Range, offset: At, area: Rect) -> Option<Self> {
        let Range { first, last } = source;
        if !(1..=last.0).contains(&first.0)
            || !(1..=last.1).contains(&first.1)
            || last.0 > 1_048_576
            || last.1 > 16_384
        {
            return None;
        }

        let capacity = ((area.height / 21.0) as usize, (area.width / 92.0) as usize);
        let window = Window::new(source, offset, capacity);
        let Range { first, last } = window.visible;
        Some(Self {
            window,
            rows: Axis::new(area.y, area.height, last.0 - first.0 + 1, 34.0)?,
            columns: Axis::new(area.x, area.width, last.1 - first.1 + 1, 210.0)?,
        })
    }

    /// Fit a small, deliberately chosen range on a presentation surface.
    /// Preserve source addresses even when the host changes aspect ratio.
    /// Bound both axes so a malformed file cannot request a huge paint pass.
    pub fn fitted(source: Range, area: Rect) -> Option<Self> {
        let mut view = Self::new(source, (0, 0), area)?;
        let rows = source.last.0 - source.first.0 + 1;
        let cols = source.last.1 - source.first.1 + 1;
        if rows > 256 || cols > 64 { return None; }
        view.window = Window::new(source, (0, 0), (rows, cols));
        view.rows = Axis::new(area.y, area.height, rows, area.height)?;
        view.columns = Axis::new(area.x, area.width, cols, area.width)?;
        Some(view)
    }

    /// Iterate in row-major order, retaining the original sheet addresses.
    pub fn cells(&self) -> impl Iterator<Item = (At, Rect)> + '_ {
        let visible = self.window.visible;
        visible.cells().map(move |at| {
            let column = self.columns.cell(at.1 - visible.first.1);
            let row = self.rows.cell(at.0 - visible.first.0);
            (at, Rect::from_axes(column, row))
        })
    }

    /// Left and top edges belong to the cell. Unused space after a capped
    /// row or column has no address. Thumbs are overlays on the grid.
    pub fn hit(&self, x: f64, y: f64) -> Option<At> {
        let first = self.window.visible.first;
        Some((
            first.0 + self.rows.index(y)?,
            first.1 + self.columns.index(x)?,
        ))
    }

    /// Vertical and horizontal scroll thumbs, absent on axes that fit.
    pub fn thumbs(&self) -> (Option<Rect>, Option<Rect>) {
        let Window { offset, limit, .. } = self.window;
        let vertical = self
            .rows
            .thumb(offset.0, limit.0)
            .map(|row| Rect::from_axes(self.columns.rail(), row));
        let horizontal = self
            .columns
            .thumb(offset.1, limit.1)
            .map(|column| Rect::from_axes(column, self.rows.rail()));
        (vertical, horizontal)
    }
}

#[derive(Clone, Copy, Debug)]
struct Axis {
    origin: f64,
    length: f64,
    count: usize,
    step: f64,
    grid_end: f64,
}

impl Axis {
    fn new(origin: f64, length: f64, count: usize, cap: f64) -> Option<Self> {
        if !origin.is_finite()
            || !length.is_finite()
            || length <= 0.0
            || !(origin + length).is_finite()
        {
            return None;
        }
        let step = (length / count as f64).min(cap);
        let grid_end = origin + length.min(cap * count as f64);
        // Reject coordinates too large to represent distinct cell edges.
        if grid_end <= origin
            || (count > 1 && step < origin.abs().max(grid_end.abs()) * f64::EPSILON)
        {
            return None;
        }
        Some(Self {
            origin,
            length,
            count,
            step,
            grid_end,
        })
    }

    fn edge(self, i: usize) -> f64 {
        if i == self.count {
            self.grid_end
        } else {
            self.origin + i as f64 * self.step
        }
    }

    fn cell(self, i: usize) -> (f64, f64) {
        let start = self.edge(i);
        let end = self.edge(i + 1);
        // Share the next cell's edge even if repeated addition rounds differently.
        let size = if start + self.step == end {
            self.step
        } else {
            end - start
        };
        (start, size)
    }

    fn index(self, point: f64) -> Option<usize> {
        if !(self.origin..self.grid_end).contains(&point) {
            return None;
        }
        // Division can round across a fractional boundary in either direction.
        let i = (((point - self.origin) / self.step) as usize).min(self.count - 1);
        Some(if point < self.edge(i) {
            i - 1
        } else if point >= self.edge(i + 1) {
            i + 1
        } else {
            i
        })
    }

    fn thumb(self, offset: usize, limit: usize) -> Option<(f64, f64)> {
        if limit == 0 {
            return None;
        }
        let size = (self.length * self.count as f64 / (limit + self.count) as f64)
            .max(8.0)
            .min(self.length);
        let start = self.origin + (self.length - size) * offset as f64 / limit as f64;
        Some(self.fit(start, size))
    }

    fn rail(self) -> (f64, f64) {
        self.fit(self.origin + self.length - 4.0, 3.0)
    }

    fn fit(self, start: f64, size: f64) -> (f64, f64) {
        let end = self.origin + self.length;
        let size = size.min(self.length);
        let start = start.min(end - size).max(self.origin);
        (start, size.min(end - start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn scroll_then_resize_clamps_both_offsets() {
        let source = Range::new((6, 4), (50, 11));
        let view = RangeView::new(source, (5, 2), rect(0.0, 0.0, 276.0, 84.0)).unwrap();
        assert_eq!(view.window.visible, Range::new((11, 6), (14, 8)));
        assert_eq!(view.window.limit, (41, 5));
        assert_eq!(
            view.cells().next(),
            Some(((11, 6), rect(0.0, 0.0, 92.0, 21.0)))
        );

        let offset = view.window.scroll(isize::MAX, isize::MAX);
        let wider = RangeView::new(source, offset, rect(0.0, 0.0, 460.0, 126.0)).unwrap();
        assert_eq!(wider.window.offset, (39, 3));
        assert_eq!(wider.window.visible, Range::new((45, 7), source.last));
        assert_eq!(wider.window.scroll(-100, -100), (0, 0));
    }

    #[test]
    fn row_major_cells_and_hits_stop_at_the_capped_grid() {
        let source = Range::new((5, 8), (6, 9));
        let view = RangeView::new(source, (0, 0), rect(10.0, -4.0, 512.0, 120.0)).unwrap();
        assert_eq!(view.thumbs(), (None, None));
        let mut cells = view.cells();
        for at in [(5, 8), (5, 9), (6, 8), (6, 9)] {
            let (address, cell) = cells.next().unwrap();
            assert_eq!(address, at);
            assert_eq!((cell.width, cell.height), (210.0, 34.0));
            assert_eq!(view.hit(cell.x, cell.y), Some(at));
            assert_eq!(view.hit(cell.x + 105.0, cell.y + 17.0), Some(at));
        }
        assert_eq!(cells.next(), None);
        assert_eq!(view.hit(429.9, 63.9), Some((6, 9)));
        for (x, y) in [
            (9.9, 0.0),
            (10.0, -4.1),
            (430.0, 0.0),
            (10.0, 64.0),
            (500.0, 100.0),
        ] {
            assert_eq!(view.hit(x, y), None);
        }
    }

    #[test]
    fn fractional_edges_belong_to_the_next_cell() {
        let area = rect(1024.125, 1000.27, 300.5, 100.77);
        let view = RangeView::new(Range::new((1, 1), (20, 20)), (7, 4), area).unwrap();
        assert_eq!(view.window.visible, Range::new((8, 5), (11, 7)));
        for (at, cell) in view.cells() {
            let right = cell.x + cell.width;
            let bottom = cell.y + cell.height;
            let just_before = |v: f64| f64::from_bits(v.to_bits() - 1);
            assert_eq!(view.hit(cell.x, cell.y), Some(at));
            assert_eq!(view.hit(just_before(right), just_before(bottom)), Some(at));
            assert_eq!(
                view.hit(right, cell.y),
                (at.1 < 7).then_some((at.0, at.1 + 1))
            );
            assert_eq!(
                view.hit(cell.x, bottom),
                (at.0 < 11).then_some((at.0 + 1, at.1))
            );
        }
        assert_eq!(view.hit(area.x + area.width, area.y), None);
        assert_eq!(view.hit(area.x, area.y + area.height), None);
    }

    #[test]
    fn million_rows_only_expose_the_last_six_cells() {
        let source = Range::new((1, 1), (1_048_576, 16_384));
        let area = rect(0.0, 0.0, 184.0, 63.0);
        let view = RangeView::new(source, (usize::MAX, usize::MAX), area).unwrap();
        assert_eq!(view.window.visible.first, (1_048_574, 16_383));
        assert_eq!(view.cells().count(), 6);
        assert_eq!(view.hit(183.5, 62.5), Some(source.last));
        assert_eq!(
            view.thumbs(),
            (
                Some(rect(180.0, 55.0, 3.0, 8.0)),
                Some(rect(176.0, 59.0, 8.0, 3.0)),
            )
        );
    }

    #[test]
    fn proportional_thumbs_fit_even_when_the_view_is_smaller_than_a_thumb() {
        let source = Range::new((1, 1), (8, 8));
        let view = RangeView::new(source, (3, 3), rect(7.0, -2.0, 184.0, 42.0)).unwrap();
        assert_eq!(
            view.thumbs(),
            (
                Some(rect(187.0, 13.75, 3.0, 10.5)),
                Some(rect(76.0, 36.0, 46.0, 3.0)),
            )
        );
        let tiny = rect(-3.0, 1.0, 1.5, 2.5);
        let view = RangeView::new(source, (7, 7), tiny).unwrap();
        assert_eq!(view.cells().next(), Some((source.last, tiny)));
        assert_eq!(view.thumbs(), (Some(tiny), Some(tiny)));
    }

    #[test]
    fn fractional_thumb_stays_inside_the_only_scrolling_axis() {
        let area = rect(2.0, -103.5, 2.5, 114.2);
        let source = Range::new((1, 1), (8, 1));
        let view = RangeView::new(source, (3, 0), area).unwrap();
        let (vertical, horizontal) = view.thumbs();
        assert!(horizontal.is_none());
        let thumb = vertical.unwrap();
        assert_eq!((thumb.x, thumb.width), (area.x, area.width));
        assert!(thumb.y >= area.y && thumb.y + thumb.height <= area.y + area.height);
    }

    #[test]
    fn invalid_ranges_sizes_and_nonfinite_coordinates_are_rejected() {
        let area = rect(0.0, 0.0, 184.0, 42.0);
        let source = Range::new((1, 1), (10, 10));
        for bad in [
            Range::new((0, 1), source.last),
            Range::new((1, 0), source.last),
            Range {
                first: (2, 1),
                last: (1, 1),
            },
            Range {
                first: (1, 2),
                last: (1, 1),
            },
            Range::new(source.first, (1_048_577, 1)),
            Range::new(source.first, (1, 16_385)),
        ] {
            assert!(RangeView::new(bad, (0, 0), area).is_none());
        }
        let view = RangeView::new(source, (0, 0), area).unwrap();
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(RangeView::new(source, (0, 0), Rect { x: v, ..area }).is_none());
            assert!(RangeView::new(source, (0, 0), Rect { y: v, ..area }).is_none());
            assert_eq!(view.hit(v, 0.0), None);
            assert_eq!(view.hit(0.0, v), None);
        }
        for v in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(RangeView::new(source, (0, 0), Rect { width: v, ..area }).is_none());
            assert!(RangeView::new(source, (0, 0), Rect { height: v, ..area }).is_none());
        }
        let overflow = rect(f64::MAX, 0.0, f64::MAX, 1.0);
        assert!(RangeView::new(source, (0, 0), overflow).is_none());
    }
}
