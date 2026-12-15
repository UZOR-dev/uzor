use std::collections::HashSet;
use uzor_office::{chart_view, formula::Cell, linked::{Binding, Kind, Snapshot}, range_view, workbook::Range};

struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 16
    }
    fn below(&mut self, n: usize) -> usize { (self.next() % n as u64) as usize }
}

fn snapshot(count: usize) -> Snapshot {
    let binding = Binding::new("Data", Range::new((37, 4), (36 + count, 4)), Kind::Bars).unwrap();
    binding.snapshot(|_, row, _| {
        let i = row - 37;
        // Repeated values, negative values, and isolated extrema.
        let value = if i == 701 { 9000 } else if i == 1201 { -9000 } else { (i * 73 % 211) as i32 - 105 };
        Ok(Cell::decimal(&value.to_string(), "", ""))
    }).unwrap()
}

fn middle(a: f64, b: f64, c: f64, d: f64) -> Option<f64> {
    let lo = a.max(c);
    let hi = b.min(d);
    (hi > lo).then_some((lo + hi) / 2.0)
}

#[test]
fn range_hit_tracks_visible_cells_after_pan_scroll_and_resize() {
    let source = Range::new((37, 4), (436, 203));
    let mut random = Random(0x9021_1256);
    for _ in 0..800 {
        // Vary both viewport origin and size, and scroll independently on both axes.
        let area = range_view::Rect {
            x: 13.0 + random.below(300) as f64 / 3.0,
            y: 29.0 + random.below(300) as f64 / 3.0,
            width: 90.0 + random.below(1800) as f64 / 2.0,
            height: 70.0 + random.below(1200) as f64 / 2.0,
        };
        let offset = if random.below(5) == 0 { (900, 500) } else { (random.below(180), random.below(80)) };
        let view = range_view::RangeView::new(source, offset, area).expect("valid viewport");
        let mut seen = HashSet::new();
        for (at, rect) in view.cells() {
            assert!(source.contains(at));
            assert!(seen.insert(at), "duplicate cell {at:?}");
            let x = middle(rect.x, rect.x + rect.width, area.x, area.x + area.width);
            let y = middle(rect.y, rect.y + rect.height, area.y, area.y + area.height);
            if let (Some(x), Some(y)) = (x, y) {
                assert_eq!(view.hit(x, y), Some(at), "cell {at:?}, offset {offset:?}");
            }
        }
        assert!(!seen.is_empty());
        assert_eq!(view.hit(area.x - 1.0, area.y - 1.0), None);
        let (vertical, horizontal) = view.thumbs();
        for thumb in [horizontal, vertical].into_iter().flatten() {
            assert!(thumb.width.is_finite() && thumb.height.is_finite());
            assert!(thumb.width >= 0.0 && thumb.height >= 0.0);
        }
    }
}

#[test]
fn bins_partition_actual_sheet_rows_and_curve_points_keep_source_identity() {
    let s = snapshot(2400);
    let mut seen = vec![false; s.values.len()];
    for (bin_index, bin) in s.bins.iter().enumerate() {
        for &row in &bin.rows {
            let i = row.checked_sub(s.range.first.0).expect("row before source");
            assert!(i < s.values.len());
            assert!(!seen[i], "duplicate row {row}");
            seen[i] = true;
            let value = s.values[i];
            assert!(value >= bin.lower);
            if bin_index + 1 == s.bins.len() {
                assert!(value <= bin.upper);
            } else {
                assert!(value < bin.upper);
            }
            assert_eq!(s.source(i), Some((row, 4)));
        }
    }
    assert!(seen.into_iter().all(|v| v));
    assert!(s.curve.len() < s.values.len());
    let mut last = None;
    for p in &s.curve {
        assert!(p.index < s.values.len());
        assert!(last.map_or(true, |i| i < p.index));
        assert!(p.x.is_finite() && p.y.is_finite());
        assert!((p.y - s.scale.position(s.values[p.index])).abs() < 1e-9);
        last = Some(p.index);
    }
    assert!(s.curve.iter().any(|p| p.index == 701));
    assert!(s.curve.iter().any(|p| p.index == 1201));
}

#[test]
fn chart_hit_returns_the_rendered_source_after_pan_and_resize() {
    let s = snapshot(2400);
    let curve_indices: HashSet<_> = s.curve.iter().map(|point| point.index).collect();
    let mut random = Random(0x7f21_4512);
    for _ in 0..600 {
        let area = chart_view::Rect {
            x: 35.0 + random.below(300) as f64,
            y: 41.0 + random.below(200) as f64,
            width: 150.0 + random.below(1200) as f64,
            height: 100.0 + random.below(800) as f64,
        };
        let start = random.below(s.values.len());
        for kind in [Kind::Bars, Kind::Curve, Kind::Histogram] {
            let selected = random.below(s.values.len());
            let view = chart_view::ChartView::new(&s, kind, area, start, Some(selected)).expect("valid chart");
            assert!(view.hit(area.x - 1.0, area.y - 1.0).is_none());
            for mark in &view.marks {
                if kind == Kind::Histogram {
                    let bin = &s.bins[mark.bin.expect("histogram bin")];
                    assert!(!bin.rows.is_empty());
                    let selected_row = s.range.first.0 + selected;
                    let expected = if bin.rows.binary_search(&selected_row).is_ok() { selected_row } else { bin.rows[0] };
                    assert_eq!(mark.row, expected);
                    assert_eq!(s.source(mark.index), Some((mark.row, 4)));
                } else {
                    assert!(mark.row >= s.range.first.0 && mark.row <= s.range.last.0);
                    assert_eq!(s.source(mark.index), Some((mark.row, 4)));
                    if kind == Kind::Curve {
                        assert!(curve_indices.contains(&mark.index));
                    }
                }
                let x = middle(mark.band.x, mark.band.x + mark.band.width, area.x, area.x + area.width);
                let y = middle(mark.band.y, mark.band.y + mark.band.height, area.y, area.y + area.height);
                // Each rendered mark has a disjoint pointer band, including reduced curves and histogram gaps.
                {
                    if let (Some(x), Some(y)) = (x, y) {
                        let hit = view.hit(x, y).expect("visible mark must be hittable");
                        assert_eq!(hit.row, mark.row);
                    }
                }
            }
        }
    }
}


#[test]
fn scrolling_clamps_and_resize_preserves_sheet_addresses() {
    let source = Range::new((73, 9), (472, 208));
    let mut random = Random(0x4182_17ab);
    for _ in 0..800 {
        let area = range_view::Rect {
            x: 17.0, y: 31.0,
            width: 120.0 + random.below(1200) as f64,
            height: 90.0 + random.below(700) as f64,
        };
        let original = range_view::RangeView::new(source, (0, 0), area).unwrap();
        let delta = (random.below(500) as isize, random.below(250) as isize);
        let offset = original.window.scroll(delta.0, delta.1);
        let scrolled = range_view::RangeView::new(source, offset, area).unwrap();
        assert_eq!(scrolled.window.offset, offset);
        let back = scrolled.window.scroll(-delta.0, -delta.1);
        let restored = range_view::RangeView::new(source, back, area).unwrap();
        assert_eq!(restored.window.visible, original.window.visible);
        let resized = range_view::Rect { width: area.width * 1.7, height: area.height * 0.6, ..area };
        let view = range_view::RangeView::new(source, offset, resized).unwrap();
        assert!(source.contains(view.window.visible.first));
        assert!(source.contains(view.window.visible.last));
        for (at, rect) in view.cells() {
            if let (Some(x), Some(y)) = (
                middle(rect.x, rect.x + rect.width, resized.x, resized.x + resized.width),
                middle(rect.y, rect.y + rect.height, resized.y, resized.y + resized.height),
            ) {
                assert_eq!(view.hit(x, y), Some(at));
            }
        }
    }
}

#[test]
fn invalid_viewports_are_rejected() {
    let source = Range::new((2, 3), (10, 5));
    let s = snapshot(1);
    for (width, height) in [(0.0, 10.0), (-1.0, 10.0), (10.0, f64::NAN), (f64::INFINITY, 10.0)] {
        assert!(range_view::RangeView::new(source, (0, 0), range_view::Rect { x: 7.0, y: 11.0, width, height }).is_none());
        assert!(chart_view::ChartView::new(&s, Kind::Bars, chart_view::Rect { x: 7.0, y: 11.0, width, height }, 0, None).is_none());
    }
}


#[test]
fn unused_range_space_is_not_a_cell() {
    let source = Range::new((19, 7), (19, 7));
    let area = range_view::Rect { x: 27.0, y: 43.0, width: 900.0, height: 500.0 };
    let view = range_view::RangeView::new(source, (usize::MAX, usize::MAX), area).unwrap();
    let (at, cell) = view.cells().next().unwrap();
    assert_eq!(at, source.first);
    let right = cell.x + cell.width;
    let bottom = cell.y + cell.height;
    if right < area.x + area.width {
        assert_eq!(view.hit((right + area.x + area.width) / 2.0, cell.y + cell.height / 2.0), None);
    }
    if bottom < area.y + area.height {
        assert_eq!(view.hit(cell.x + cell.width / 2.0, (bottom + area.y + area.height) / 2.0), None);
    }
}
