//! Exact running totals and horizontal hit bands for an interactive bridge.
//! Keep source indices even for zero rows. Only the paint projection uses floats.

/// A cumulative interval. Source rows retain their original ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub before: i64,
    pub after: i64,
}

/// All intervals share the same scale, including the origin.
#[derive(Clone, Debug)]
pub struct Bridge {
    pub spans: Vec<Span>,
    low: i64,
    high: i64,
}

impl Bridge {
    /// An overflowing running total rejects the entire projection.
    pub fn new(start: i64, changes: impl IntoIterator<Item = i64>) -> Option<Self> {
        let mut low = start.min(0);
        let mut high = start.max(0);
        let mut spans = Vec::new();
        let mut before = start;
        for delta in changes {
            let after = before.checked_add(delta)?;
            spans.push(Span { before, after });
            low = low.min(after);
            high = high.max(after);
            before = after;
        }
        Some(Self { spans, low, high })
    }

    /// Horizontal positions of the two ends of a bar, in traversal order.
    pub fn bar(&self, row: usize, width: f64) -> Option<(f64, f64)> {
        if !width.is_finite() || width <= 0.0 { return None; }
        let span = self.spans.get(row)?;
        if self.low == self.high { return Some((width / 2.0, width / 2.0)); }
        let range = (self.high as i128 - self.low as i128) as f64;
        let x = |n: i64| ((n as i128 - self.low as i128) as f64 / range) * width;
        Some((x(span.before), x(span.after)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_and_flat_intervals_keep_source_identity() {
        let b = Bridge::new(0, [4, -6, 0, 2]).unwrap();
        assert_eq!(b.bar(1, 90.0), Some((90.0, 0.0)));
        assert_eq!(b.bar(2, 90.0), Some((0.0, 0.0)));
        assert_eq!(b.bar(3, 90.0), Some((0.0, 30.0)));
        assert_eq!(b.bar(4, 90.0), None);
        assert!(Bridge::new(i64::MAX, [1]).is_none());
        assert_eq!(Bridge::new(0, [0]).unwrap().bar(0, 8.0), Some((4.0, 4.0)));
    }
}
