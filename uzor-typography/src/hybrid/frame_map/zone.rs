//! Geometric subregions of a frame, clipped to its sheet occurrence.
use super::{point, valid, FrameSlot, Matrix};

/// A frame-local rectangle intersected with the sheet clip.
///
/// Geometry only. Callers handle masks, painted pixels and occlusion.
#[derive(Clone, Debug)]
pub struct Zone {
    inverse: Matrix,
    clip: (f64, f64, f64, f64),
    local: (f64, f64, f64, f64),
    bounds: (f64, f64, f64, f64),
}

impl FrameSlot {
    /// Intersect a positive-size frame-local rectangle with the frame and sheet clip.
    pub fn zone(&self, x: f64, y: f64, width: f64, height: f64) -> Option<Zone> {
        if ![x, y, width, height, self.width, self.height, self.clip.0, self.clip.1,
            self.clip.2, self.clip.3].iter().all(|v| valid(*v)) || width <= 0.0 || height <= 0.0 {
            return None;
        }
        let right = x + width;
        let bottom = y + height;
        if !valid(right) || !valid(bottom) { return None; }
        let local = (x.max(0.0), y.max(0.0), right.min(self.width), bottom.min(self.height));
        if local.0 >= local.2 || local.1 >= local.3 || self.clip.0 >= self.clip.2 || self.clip.1 >= self.clip.3 {
            return None;
        }
        // Grid cells are commonly unrotated. Avoid allocating polygons on this path.
        if self.matrix.b == 0.0 && self.matrix.c == 0.0 {
            let a = self.matrix.apply((local.0, local.1))?;
            let b = self.matrix.apply((local.2, local.3))?;
            let left = a.0.min(b.0).max(self.clip.0);
            let top = a.1.min(b.1).max(self.clip.1);
            let width = a.0.max(b.0).min(self.clip.2) - left;
            let height = a.1.max(b.1).min(self.clip.3) - top;
            if width <= 0.0 || height <= 0.0 || !valid(width) || !valid(height) { return None; }
            return Some(Zone { inverse: self.inverse, clip: self.clip, local, bounds: (left, top, width, height) });
        }
        let mut polygon = vec![self.matrix.apply((local.0, local.1))?,
            self.matrix.apply((local.2, local.1))?, self.matrix.apply((local.2, local.3))?,
            self.matrix.apply((local.0, local.3))?];
        for (axis, edge, lower) in [(0, self.clip.0, true), (0, self.clip.2, false),
            (1, self.clip.1, true), (1, self.clip.3, false)] {
            polygon = clip_polygon(&polygon, axis, edge, lower)?;
            if polygon.len() < 3 { return None; }
        }
        // Reject tangencies and other zero-area intersections.
        let origin = polygon[0];
        let mut area = 0.0;
        for i in 1..polygon.len() - 1 {
            let a = (polygon[i].0 - origin.0, polygon[i].1 - origin.1);
            let b = (polygon[i + 1].0 - origin.0, polygon[i + 1].1 - origin.1);
            area += a.0 * b.1 - a.1 * b.0;
        }
        if !area.is_finite() || area == 0.0 { return None; }
        let (mut left, mut top, mut right, mut bottom) = (polygon[0].0, polygon[0].1, polygon[0].0, polygon[0].1);
        for &(px, py) in &polygon[1..] {
            left = left.min(px); top = top.min(py); right = right.max(px); bottom = bottom.max(py);
        }
        let bounds = (left, top, right - left, bottom - top);
        if ![bounds.0, bounds.1, bounds.2, bounds.3].iter().all(|v| valid(*v)) || bounds.2 <= 0.0 || bounds.3 <= 0.0 { return None; }
        Some(Zone { inverse: self.inverse, clip: self.clip, local, bounds })
    }
}

impl Zone {
    /// Tight axis-aligned sheet-space bounds, as (x, y, width, height).
    pub fn bounds(&self) -> (f64, f64, f64, f64) { self.bounds }

    /// Return frame-local coordinates when the sheet point is inside the zone.
    /// Local right and bottom edges are excluded, so adjacent zones do not overlap.
    pub fn hit(&self, p: (f64, f64)) -> Option<(f64, f64)> {
        if !point(p) || p.0 < self.clip.0 || p.0 > self.clip.2 || p.1 < self.clip.1 || p.1 > self.clip.3 { return None; }
        let q = self.inverse.apply(p)?;
        (q.0 >= self.local.0 && q.0 < self.local.2 && q.1 >= self.local.1 && q.1 < self.local.3).then_some(q)
    }
}

fn clip_polygon(input: &[(f64, f64)], axis: usize, edge: f64, lower: bool) -> Option<Vec<(f64, f64)>> {
    let coordinate = |p: (f64, f64)| if axis == 0 { p.0 } else { p.1 };
    let inside = |p| if lower { coordinate(p) >= edge } else { coordinate(p) <= edge };
    let mut out = Vec::new();
    let mut previous = *input.last()?;
    let mut previous_inside = inside(previous);
    for &current in input {
        let current_inside = inside(current);
        if current_inside != previous_inside {
            let t = (edge - coordinate(previous)) / (coordinate(current) - coordinate(previous));
            let mut p = (previous.0 + t * (current.0 - previous.0), previous.1 + t * (current.1 - previous.1));
            if axis == 0 { p.0 = edge; } else { p.1 = edge; }
            if !point(p) { return None; }
            out.push(p);
        }
        if current_inside { out.push(current); }
        previous = current;
        previous_inside = current_inside;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::Owner;

    fn slot(matrix: Matrix, clip: (f64, f64, f64, f64)) -> FrameSlot {
        FrameSlot { owner: Owner::Spread { id: String::new() }, ancestry: vec![], locked: false,
            width: 10.0, height: 10.0, matrix, inverse: matrix.inverse().unwrap(), clip }
    }
    fn identity() -> Matrix { Matrix::translate(0.0, 0.0) }
    fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-9, "{a} != {b}"); }

    #[test]
    fn local_intersection_and_half_open_hits() {
        let s = slot(identity(), (0.0, 0.0, 10.0, 10.0));
        let a = s.zone(-2.0, 1.0, 7.0, 4.0).unwrap();
        let b = s.zone(5.0, 1.0, 5.0, 4.0).unwrap();
        assert_eq!(a.bounds(), (0.0, 1.0, 5.0, 4.0));
        assert_eq!(a.hit((0.0, 1.0)), Some((0.0, 1.0)));
        assert!(a.hit((5.0, 2.0)).is_none());
        assert_eq!(b.hit((5.0, 2.0)), Some((5.0, 2.0)));
        assert!(a.hit((1.0, 5.0)).is_none());
    }
    #[test]
    fn rotated_polygon_clip_has_tight_bounds_and_exact_hit() {
        let m = Matrix { a: 1.0, b: 1.0, c: -1.0, d: 1.0, x: 0.0, y: 0.0 };
        let s = slot(m, (4.0, 0.0, 8.0, 5.0));
        let z = s.zone(0.0, 0.0, 10.0, 10.0).unwrap();
        let (x, y, w, h) = z.bounds();
        near(x, 4.0); near(y, 4.0); near(w, 1.0); near(h, 1.0);
        assert!(z.hit((4.9, 4.1)).is_none());
        let q = z.hit((4.2, 4.8)).unwrap(); near(q.0, 4.5); near(q.1, 0.3);
    }
    #[test]
    fn flip_and_invalid_or_empty_inputs() {
        let m = Matrix { a: -1.0, b: 0.0, c: 0.0, d: 1.0, x: 10.0, y: 0.0 };
        let s = slot(m, (2.0, 0.0, 8.0, 10.0));
        let z = s.zone(0.0, 0.0, 5.0, 5.0).unwrap();
        assert_eq!(z.bounds(), (5.0, 0.0, 3.0, 5.0));
        assert_eq!(z.hit((8.0, 2.0)), Some((2.0, 2.0)));
        assert!(s.zone(0.0, 0.0, f64::NAN, 1.0).is_none());
        assert!(s.zone(1.0e12, 0.0, 1.0, 1.0).is_none());
        assert!(s.zone(10.0, 0.0, 1.0, 1.0).is_none());
        assert!(slot(identity(), (10.0, 0.0, 11.0, 10.0)).zone(0.0, 0.0, 10.0, 10.0).is_none());
    }
}
