//! Pixel-column reduction for normalized sparklines.
use crate::linked::Point;

/// Retains endpoints and the earliest minimum and maximum in each occupied
/// column, in source order. Invalid coordinates or ordering yield no points.
/// Buckets use floating-point multiplication by `columns`, clamped at the
/// final column. Runtime is linear and storage is proportional to the output.
pub fn reduce(curve: &[Point], columns: usize) -> Vec<Point> {
    if columns == 0 { return Vec::new(); }
    let mut out = Vec::new();
    let mut bucket = None;
    let mut lo = 0;
    let mut hi = 0;
    for (i, p) in curve.iter().enumerate() {
        if !p.x.is_finite() || !p.y.is_finite()
            || !(0.0..=1.0).contains(&p.x) || !(0.0..=1.0).contains(&p.y)
            || (i > 0 && (p.x < curve[i - 1].x || p.index <= curve[i - 1].index))
        { return Vec::new(); }
        let col = ((p.x * columns as f64) as usize).min(columns - 1);
        if bucket != Some(col) {
            if bucket.is_some() { append_extrema(&mut out, curve, lo, hi); }
            bucket = Some(col);
            lo = i;
            hi = i;
        } else {
            if p.y < curve[lo].y { lo = i; }
            if p.y > curve[hi].y { hi = i; }
        }
        if i == 0 { out.push(*p); }
    }
    if let Some(&last) = curve.last() {
        append_extrema(&mut out, curve, lo, hi);
        push_distinct(&mut out, last);
    }
    out
}

fn push_distinct(out: &mut Vec<Point>, point: Point) {
    if out.last().is_none_or(|last| last.index != point.index) { out.push(point); }
}

fn append_extrema(out: &mut Vec<Point>, curve: &[Point], lo: usize, hi: usize) {
    push_distinct(out, curve[lo.min(hi)]);
    push_distinct(out, curve[lo.max(hi)]);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(index: usize, x: f64, y: f64) -> Point { Point { index, x, y } }
    fn ids(points: &[Point]) -> Vec<usize> { points.iter().map(|p| p.index).collect() }

    #[test]
    fn extrema_ties_endpoints_and_order() {
        let data = [p(0, 0., 0.5), p(1, 0.1, 1.), p(2, 0.2, 0.),
            p(3, 0.3, 0.), p(4, 0.6, 0.8), p(5, 0.7, 0.2), p(6, 1., 0.5)];
        assert_eq!(ids(&reduce(&data, 2)), [0, 1, 2, 4, 5, 6]);
        assert_eq!(ids(&reduce(&data, 1)), [0, 1, 2, 6]);
        assert_eq!(ids(&reduce(&data, usize::MAX)), [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!(ids(&reduce(&data[..1], 4)), [0]);
        assert!(reduce(&[], 4).is_empty());
    }

    #[test]
    fn flat_bucket_and_equal_x_retain_endpoints() {
        let flat = [p(1, 0., 0.5), p(2, 0.5, 0.5), p(3, 1., 0.5)];
        assert_eq!(ids(&reduce(&flat, 1)), [1, 3]);
        let stack = [p(9, 0.5, 0.5), p(12, 0.5, 0.8), p(15, 0.5, 0.4), p(16, 0.5, 0.5)];
        assert_eq!(ids(&reduce(&stack, 1)), [9, 12, 15, 16]);
    }

    #[test]
    fn rejects_invalid_input() {
        assert!(reduce(&[p(0, 0., 0.)], 0).is_empty());
        for bad in [p(1, f64::NAN, 0.), p(1, 0., f64::INFINITY),
            p(1, -0.1, 0.), p(1, 0., 1.1), p(0, 0., 0.)] {
            assert!(reduce(&[p(0, 0., 0.), bad], 2).is_empty());
        }
        assert!(reduce(&[p(2, 0.5, 0.), p(3, 0.4, 0.)], 2).is_empty());
        assert!(reduce(&[p(2, 0., 0.), p(1, 1., 0.)], 2).is_empty());
    }
}
