//! Plot geometry in top-left coordinates. The host supplies the rectangle
//! inside the axes and draws curve segments in mark order.

use crate::linked::{Kind, Scale, Snapshot};
use rust_decimal::Decimal;

pub const BAR_PAGE: usize = 18;

pub use crate::surface::Rect;

impl Rect {
    fn valid(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.right().is_finite()
            && self.bottom().is_finite()
            && self.right() > self.x
            && self.bottom() > self.y
    }

    fn ordinate(self, position: f64) -> f64 {
        (self.bottom() - position * self.height).clamp(self.y, self.bottom())
    }

    fn band(self, left: f64, right: f64) -> Option<Self> {
        (right > left).then_some(Self {
            x: left,
            width: right - left,
            ..self
        })
    }

    fn slot(self, index: usize, count: usize) -> Option<Self> {
        // Compute both edges from their ordinal so adjacent slots share an edge.
        let edge = |i: usize| self.x + self.width * (i as f64 / count as f64);
        self.band(edge(index), edge(index + 1))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Point { x: f64, y: f64 },
    Bar(Rect),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// Zero-based sample offset in `Snapshot::values`.
    pub index: usize,
    /// One-based worksheet row for navigation.
    pub row: usize,
    /// Full-height pointer target, including the space around the ink.
    pub band: Rect,
    pub shape: Shape,
    /// Original offset in `Snapshot::bins`, including gaps in the sequence.
    pub bin: Option<usize>,
}

#[derive(Debug)]
pub struct ChartView {
    /// Vertical scale, in counts for a histogram.
    pub scale: Scale,
    /// Half-open sample window `start..end` before curve reduction or binning.
    pub start: usize,
    pub end: usize,
    pub marks: Vec<Mark>,
}

impl ChartView {
    /// `bar_start` and `selected` are sample offsets. A selected histogram
    /// member represents its bin. Other bins target their first source row.
    pub fn new(
        s: &Snapshot,
        kind: Kind,
        area: Rect,
        bar_start: usize,
        selected: Option<usize>,
    ) -> Option<Self> {
        let n = s.values.len();
        let last = n.checked_sub(1)?;
        let first = s.range.first.0;
        if !area.valid()
            || first == 0
            || first.checked_add(last)? != s.range.last.0
            || s.scale.min > s.scale.max
        {
            return None;
        }

        let (start, end) = if kind == Kind::Bars {
            let start = bar_start.min(last);
            (start, start.saturating_add(BAR_PAGE).min(n))
        } else {
            (0, n)
        };
        let (scale, marks) = match kind {
            Kind::Bars => {
                let scale = s.scale.with_zero();
                (scale, bars(s, area, scale, start, end)?)
            }
            Kind::Curve => (s.scale, curve(s, area)?),
            Kind::Histogram => {
                let row = selected.filter(|&i| i < n).map(|i| first + i);
                histogram(s, area, row)?
            }
        };
        Some(Self {
            scale,
            start,
            end,
            marks,
        })
    }

    /// Shared edges belong to the band on the right. The outer edges are
    /// included. An empty histogram bin has no target.
    pub fn hit(&self, x: f64, y: f64) -> Option<&Mark> {
        let next = self.marks.partition_point(|m| m.band.x <= x);
        let mark = self.marks.get(next.checked_sub(1)?)?;
        let band = mark.band;
        let inside = x < band.right() || (next == self.marks.len() && x == band.right());
        (inside && (band.y..=band.bottom()).contains(&y)).then_some(mark)
    }
}

fn bars(s: &Snapshot, area: Rect, scale: Scale, start: usize, end: usize) -> Option<Vec<Mark>> {
    let zero = area.ordinate(scale.position(Decimal::ZERO));
    let mut marks = Vec::with_capacity(end - start);
    for index in start..end {
        let band = area.slot(index - start, end - start)?;
        let width = (band.width * 0.68).min(42.0);
        let y = area.ordinate(scale.position(s.values[index]));
        // Extend short bars away from zero, keeping the baseline fixed.
        let (top, bottom) = if y < zero || zero == area.bottom() {
            (y.min(zero - 1.5).max(area.y), zero)
        } else {
            (zero, y.max(zero + 1.5).min(area.bottom()))
        };
        let bar = Rect {
            x: band.x + (band.width - width) / 2.0,
            y: top,
            width,
            height: bottom - top,
        };
        marks.push(Mark {
            index,
            row: s.range.first.0 + index,
            band,
            shape: Shape::Bar(bar),
            bin: None,
        });
    }
    Some(marks)
}

fn curve(s: &Snapshot, area: Rect) -> Option<Vec<Mark>> {
    if s.curve.is_empty() {
        return None;
    }
    // Keep distinct endpoints even in a plot narrower than the usual insets.
    let inset = 3.0_f64.min(area.width / 4.0);
    let px = |x: f64| area.x + (inset + x * (area.width - 2.0 * inset));
    let mut left = area.x;
    let mut marks = Vec::with_capacity(s.curve.len());
    for (i, point) in s.curve.iter().enumerate() {
        if point.index >= s.values.len()
            || !(0.0..=1.0).contains(&point.x)
            || !(0.0..=1.0).contains(&point.y)
        {
            return None;
        }
        let x = px(point.x);
        let right = if let Some(next) = s.curve.get(i + 1) {
            if next.index <= point.index || next.x <= point.x {
                return None;
            }
            x + (px(next.x) - x) / 2.0
        } else {
            area.right()
        };
        marks.push(Mark {
            index: point.index,
            row: s.range.first.0 + point.index,
            band: area.band(left, right)?,
            shape: Shape::Point {
                x,
                y: area.ordinate(point.y),
            },
            bin: None,
        });
        left = right;
    }
    Some(marks)
}

fn histogram(s: &Snapshot, area: Rect, selected_row: Option<usize>) -> Option<(Scale, Vec<Mark>)> {
    let peak = s.bins.iter().map(|bin| bin.rows.len()).max()?;
    if peak == 0 {
        return None;
    }
    let scale = Scale {
        min: Decimal::ZERO,
        max: Decimal::from(peak),
    };
    let mut marks = Vec::with_capacity(s.bins.len());
    for (i, bin) in s.bins.iter().enumerate() {
        let Some(&first) = bin.rows.first() else {
            continue;
        };
        let row = selected_row
            .filter(|r| bin.rows.binary_search(r).is_ok())
            .unwrap_or(first);
        let index = row.checked_sub(s.range.first.0)?;
        if index >= s.values.len() {
            return None;
        }
        let band = area.slot(i, s.bins.len())?;
        let padding = (band.width * 0.08).clamp(0.5, 2.0).min(band.width / 4.0);
        let height = (area.height * (bin.rows.len() as f64 / peak as f64))
            .max(1.0)
            .min(area.height);
        let bar = Rect {
            x: band.x + padding,
            y: (area.bottom() - height).max(area.y),
            width: band.width - 2.0 * padding,
            height,
        };
        marks.push(Mark {
            index,
            row,
            band,
            shape: Shape::Bar(bar),
            bin: Some(i),
        });
    }
    Some((scale, marks))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{formula::Cell, linked::Binding, workbook::Range};

    const FIRST: usize = 12;
    const PLOT: Rect = Rect {
        x: 10.0,
        y: 20.0,
        width: 180.0,
        height: 100.0,
    };

    fn snapshot(values: &[i32]) -> Snapshot {
        let range = Range::new((FIRST, 3), (FIRST + values.len() - 1, 3));
        Binding::new("sheet", range, Kind::Curve)
            .unwrap()
            .snapshot(|_, r, _| Ok(Cell::decimal(&values[r - FIRST].to_string(), "", "")))
            .unwrap()
    }

    fn bar(mark: &Mark) -> Rect {
        let Shape::Bar(rect) = mark.shape else {
            panic!("expected a bar")
        };
        rect
    }

    #[test]
    fn bars_page_by_source_offset_and_preserve_the_zero_baseline() {
        let mut values = vec![0; BAR_PAGE];
        values.extend([5, -5, 0]);
        let s = snapshot(&values);
        let first = ChartView::new(&s, Kind::Bars, PLOT, 0, None).unwrap();
        assert_eq!((first.start, first.end, first.marks.len()), (0, 18, 18));
        let page = ChartView::new(&s, Kind::Bars, PLOT, BAR_PAGE, None).unwrap();
        assert_eq!((page.start, page.end, page.marks.len()), (18, 21, 3));
        let positive = bar(&page.marks[0]);
        let negative = bar(&page.marks[1]);
        assert_eq!((positive.y, positive.bottom()), (20.0, 70.0));
        assert_eq!((negative.y, negative.bottom()), (70.0, 120.0));
        assert_eq!(bar(&page.marks[2]).height, 1.5);
        let hit = page.hit(70.0, PLOT.y).unwrap();
        assert_eq!((hit.index, hit.row, hit.bin), (19, FIRST + 19, None));
        let tail = ChartView::new(&s, Kind::Bars, PLOT, usize::MAX, None).unwrap();
        assert_eq!((tail.start, tail.end), (20, 21));
        assert_eq!(bar(&tail.marks[0]).width, 42.0);
    }

    #[test]
    fn one_sided_bars_include_zero_and_clip_minimum_height() {
        for value in [-5, 5] {
            let single = ChartView::new(&snapshot(&[value]), Kind::Bars, PLOT, 0, None).unwrap();
            assert_eq!(single.scale.min, Decimal::from(value.min(0)));
            assert_eq!(single.scale.max, Decimal::from(value.max(0)));
            assert_eq!(bar(&single.marks[0]).height, PLOT.height);

            let s = snapshot(&[value, 0]);
            let view = ChartView::new(&s, Kind::Bars, PLOT, 0, None).unwrap();
            let zero = bar(&view.marks[1]);
            if value > 0 {
                assert_eq!(zero.bottom(), PLOT.bottom());
            } else {
                assert_eq!(zero.y, PLOT.y);
            }
        }
    }

    #[test]
    fn curve_bands_span_the_plot_and_split_at_midpoints() {
        let s = snapshot(&[1, 2, 3]);
        let view = ChartView::new(&s, Kind::Curve, PLOT, usize::MAX, None).unwrap();
        assert_eq!((view.start, view.end), (0, 3));
        assert_eq!(view.marks[0].shape, Shape::Point { x: 13.0, y: 120.0 });
        assert_eq!(view.marks[2].shape, Shape::Point { x: 187.0, y: 20.0 });
        assert_eq!(view.hit(10.0, 20.0).unwrap().index, 0);
        assert_eq!(view.hit(56.5, 120.0).unwrap().index, 1);
        assert_eq!(view.hit(190.0, 120.0).unwrap().index, 2);
        let one = ChartView::new(&snapshot(&[7]), Kind::Curve, PLOT, 0, None).unwrap();
        assert_eq!(one.marks[0].band, PLOT);
        assert_eq!(one.marks[0].shape, Shape::Point { x: 100.0, y: 70.0 });
    }

    #[test]
    fn downsampled_curve_keeps_the_spike_and_original_rows() {
        let mut values = vec![0; 2001];
        values[1477] = 9;
        let s = snapshot(&values);
        let view = ChartView::new(&s, Kind::Curve, PLOT, 0, Some(1477)).unwrap();
        assert!(view.marks.len() < values.len());
        assert_eq!(view.marks.len(), s.curve.len());
        assert_eq!(view.end, values.len());
        for (mark, point) in view.marks.iter().zip(&s.curve) {
            assert_eq!((mark.index, mark.row), (point.index, FIRST + point.index));
            let Shape::Point { x, y } = mark.shape else {
                panic!("expected a point")
            };
            assert_eq!(view.hit(x, y), Some(mark));
        }
        let spike = view.marks.iter().find(|m| m.index == 1477).unwrap();
        assert!(matches!(spike.shape, Shape::Point { y, .. } if y == PLOT.y));
    }

    #[test]
    fn histogram_uses_member_rows_and_leaves_empty_bins_unhittable() {
        let s = snapshot(&[0, 9, 0, 9, 0]);
        let view = ChartView::new(&s, Kind::Histogram, PLOT, 99, Some(2)).unwrap();
        assert_eq!((view.start, view.end, view.marks.len()), (0, 5, 2));
        assert_eq!(
            (view.scale.min, view.scale.max),
            (Decimal::ZERO, Decimal::from(3))
        );
        let a = view.hit(10.0, 20.0).unwrap();
        let b = view.hit(130.0, 20.0).unwrap();
        assert_eq!((a.bin, a.index, a.row), (Some(0), 2, FIRST + 2));
        assert_eq!((b.bin, b.index, b.row), (Some(2), 1, FIRST + 1));
        assert_eq!((bar(a).x, bar(a).width, bar(a).height), (12.0, 56.0, 100.0));
        assert!((bar(b).height - 200.0 / 3.0).abs() < 1e-10);
        assert!(view.hit(70.0, 70.0).is_none());
        assert!(view.hit(100.0, 70.0).is_none());
        let stale = ChartView::new(&s, Kind::Histogram, PLOT, 0, Some(usize::MAX)).unwrap();
        assert_eq!(stale.marks[0].row, FIRST);
    }

    #[test]
    fn tiny_plots_clip_ink_and_reject_outside_or_nonfinite_pointers() {
        let area = Rect {
            width: 0.75,
            height: 0.25,
            ..PLOT
        };
        let s = snapshot(&[0, 1, 0, 1]);
        for kind in [Kind::Bars, Kind::Curve, Kind::Histogram] {
            let view = ChartView::new(&s, kind, area, 0, None).unwrap();
            for m in &view.marks {
                assert!(m.band.valid() && m.band.x >= area.x && m.band.right() <= area.right());
                match m.shape {
                    Shape::Bar(r) => {
                        assert!(r.valid() && r.x >= m.band.x && r.right() <= m.band.right());
                        assert!(r.y >= area.y && r.bottom() <= area.bottom());
                    }
                    Shape::Point { x, y } => assert_eq!(view.hit(x, y), Some(m)),
                }
            }
            for (x, y) in [
                (9.9, 20.0),
                (11.0, 20.0),
                (10.0, 19.9),
                (10.0, 20.3),
                (f64::NAN, 20.0),
                (10.0, f64::INFINITY),
            ] {
                assert!(view.hit(x, y).is_none());
            }
        }
    }

    #[test]
    fn invalid_geometry_and_missing_source_data_have_no_plan() {
        let mut s = snapshot(&[1, 2]);
        for area in [
            Rect { width: 0.0, ..PLOT },
            Rect {
                height: -1.0,
                ..PLOT
            },
            Rect {
                y: f64::NAN,
                ..PLOT
            },
            Rect {
                width: f64::INFINITY,
                ..PLOT
            },
            Rect {
                x: f64::MAX,
                width: f64::MAX,
                ..PLOT
            },
        ] {
            assert!(ChartView::new(&s, Kind::Bars, area, 0, None).is_none());
        }
        s.curve[0].index = usize::MAX;
        assert!(ChartView::new(&s, Kind::Curve, PLOT, 0, None).is_none());
        s.bins[0].rows[0] = FIRST - 1;
        assert!(ChartView::new(&s, Kind::Histogram, PLOT, 0, None).is_none());
        s.values.clear();
        assert!(ChartView::new(&s, Kind::Bars, PLOT, 0, None).is_none());
    }
}
