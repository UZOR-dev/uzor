//! A live figure binds to worksheet coordinates, never to the last rendered pixels.
//! Persist only the binding. Resolve a fresh snapshot after a workbook change
//! and reuse that snapshot for paint, hover, navigation and chart-type changes.
use crate::{
    formula::{Cell, Error, Result as CellResult},
    workbook::{At, Range},
};
use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde::{Deserialize, Serialize};

const MAX_SAMPLES: usize = 250_000;
const MAX_CURVE_POINTS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Bars,
    Curve,
    Histogram,
}

/// One numeric column in a stable worksheet namespace. Range endpoints are
/// inclusive and one-based, including any header managed by the host.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub sheet: String,
    pub range: Range,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    pub at: At,
    pub error: Error,
}

impl Binding {
    pub fn new(sheet: impl Into<String>, range: Range, kind: Kind) -> Result<Self, Fault> {
        let binding = Self {
            sheet: sheet.into(),
            range: Range::new(range.first, range.last),
            kind,
        };
        binding.checked_len()?;
        Ok(binding)
    }

    fn checked_len(&self) -> Result<usize, Fault> {
        let Range { first, last } = self.range;
        if self.sheet.trim().is_empty()
            || first.0 == 0 || first.0 > last.0 || last.0 > 1_048_576
            || first.1 == 0 || first.1 != last.1 || first.1 > 16_384
        {
            return Err(Fault { at: first, error: Error::Reference });
        }
        let count = last.0 - first.0 + 1;
        if count > MAX_SAMPLES {
            return Err(Fault { at: first, error: Error::Limit });
        }
        Ok(count)
    }

    /// Validate again here: a binding may have been deserialized from a file.
    /// Stop at the first faulty cell instead of shifting subsequent values
    /// left across a gap or merging amounts from unrelated dimensions.
    pub fn snapshot(
        &self,
        mut read: impl FnMut(&str, usize, usize) -> CellResult<Cell>,
    ) -> Result<Snapshot, Fault> {
        let count = self.checked_len()?;
        let mut values = Vec::with_capacity(count);
        let mut unit = String::new();
        let mut domain = String::new();
        let mut low = 0;
        let mut high = 0;
        for at in self.range.cells() {
            let cell = read(&self.sheet, at.0, at.1).map_err(|error| Fault { at, error })?;
            let Cell::Numeric(number) = cell else {
                return Err(Fault { at, error: Error::Empty });
            };
            if values.is_empty() {
                unit = number.unit;
                domain = number.domain;
            } else {
                if number.unit != unit || number.domain != domain {
                    return Err(Fault { at, error: Error::Unit });
                }
                if number.value < values[low] { low = values.len(); }
                if number.value > values[high] { high = values.len(); }
            }
            values.push(number.value);
        }
        let scale = Scale { min: values[low], max: values[high] };
        let curve = envelope(&values, scale);
        let bins = histogram(&values, scale, self.range.first.0);
        Ok(Snapshot {
            range: self.range, values, unit, domain, low, high, scale, curve, bins,
        })
    }
}

/// The numeric data and the two expensive views are independent of the current
/// chart type. Bar windows can address the original values directly.
#[derive(Debug)]
pub struct Snapshot {
    pub range: Range,
    pub values: Vec<Decimal>,
    pub unit: String,
    pub domain: String,
    /// Offsets in values. Ties resolve to the first worksheet occurrence.
    pub low: usize,
    pub high: usize,
    pub scale: Scale,
    pub curve: Vec<Point>,
    pub bins: Vec<Bin>,
}

impl Snapshot {
    pub fn source(&self, index: usize) -> Option<At> {
        self.values.get(index)?;
        Some((self.range.first.0 + index, self.range.first.1))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub index: usize,
    /// Normalized coordinates, with the origin at the lower left.
    pub x: f64,
    pub y: f64,
}

#[derive(Debug)]
pub struct Bin {
    /// Half-open except for the last bin, which includes the maximum.
    pub lower: Decimal,
    pub upper: Decimal,
    /// Actual sheet rows, in input order. Empty bins remain visible gaps.
    pub rows: Vec<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct Scale {
    pub min: Decimal,
    pub max: Decimal,
}

impl Scale {
    pub fn with_zero(self) -> Self {
        Self { min: self.min.min(Decimal::ZERO), max: self.max.max(Decimal::ZERO) }
    }

    /// Subtract in decimal space first: two large adjacent monetary amounts
    /// can otherwise round to the same floating-point ordinate.
    pub fn position(self, value: Decimal) -> f64 {
        if self.min == self.max { return 0.5; }
        let v = value.clamp(self.min, self.max);
        let number = |d: Decimal| d.to_f64().unwrap_or_default();
        if let (Some(a), Some(b)) = (v.checked_sub(self.min), self.max.checked_sub(self.min)) {
            return (number(a) / number(b)).clamp(0., 1.);
        }
        // The span can exceed Decimal::MAX for opposite signs.
        ((number(v) - number(self.min)) / (number(self.max) - number(self.min))).clamp(0., 1.)
    }

    fn boundary(self, index: usize, bins: usize) -> Option<Decimal> {
        let fraction = Decimal::from(index) / Decimal::from(bins);
        if let Some(span) = self.max.checked_sub(self.min) {
            return self.min.checked_add(span.checked_mul(fraction)?);
        }
        self.min.checked_mul(Decimal::ONE - fraction)?
            .checked_add(self.max.checked_mul(fraction)?)
    }
}

/// Keep both extremes of each consecutive block in original row order, plus
/// both endpoints. A one-row spike still has a precise source after reduction.
fn envelope(values: &[Decimal], scale: Scale) -> Vec<Point> {
    let count = values.len();
    let point = |index: usize| Point {
        index,
        x: if count == 1 { 0.5 } else { index as f64 / (count - 1) as f64 },
        y: scale.position(values[index]),
    };
    if count <= MAX_CURVE_POINTS {
        return (0..count).map(point).collect();
    }
    let stride = (count - 2).div_ceil((MAX_CURVE_POINTS - 2) / 2);
    let mut out = Vec::with_capacity(MAX_CURVE_POINTS);
    out.push(point(0));
    for start in (1..count - 1).step_by(stride) {
        let mut lo = start;
        let mut hi = start;
        for i in start + 1..(start + stride).min(count - 1) {
            if values[i] < values[lo] { lo = i; }
            if values[i] > values[hi] { hi = i; }
        }
        out.push(point(lo.min(hi)));
        if lo != hi { out.push(point(lo.max(hi))); }
    }
    out.push(point(count - 1));
    out
}

fn histogram(values: &[Decimal], scale: Scale, first_row: usize) -> Vec<Bin> {
    let count = ((values.len() as f64).sqrt().ceil() as usize).clamp(1, 12);
    let mut edges = vec![scale.min];
    for i in 1..count {
        if let Some(value) = scale.boundary(i, count) {
            if value > *edges.last().unwrap() && value < scale.max { edges.push(value); }
        }
    }
    edges.push(scale.max);
    let mut bins: Vec<_> = edges.windows(2)
        .map(|w| Bin { lower: w[0], upper: w[1], rows: vec![] }).collect();
    for (i, value) in values.iter().enumerate() {
        let bin = edges[1..edges.len() - 1].partition_point(|cut| cut <= value);
        bins[bin].rows.push(first_row + i);
    }
    bins
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(first: usize, last: usize) -> Binding {
        Binding::new("sheet-a", Range::new((first, 3), (last, 3)), Kind::Curve).unwrap()
    }

    #[test]
    fn resolves_live_values_and_reports_the_exact_bad_cell() {
        let link = binding(6, 3);
        let read = |r: usize| Cell::decimal(&r.to_string(), "kg", "inventory");
        let mut calls = vec![];
        let s = link.snapshot(|key, r, c| {
            assert_eq!(key, "sheet-a");
            calls.push((r, c));
            Ok(read(r))
        }).unwrap();
        assert_eq!(calls, [(3, 3), (4, 3), (5, 3), (6, 3)]);
        assert_eq!(s.source(s.high), Some((6, 3)));
        let updated = link.snapshot(|_, r, _| Ok(read(if r == 4 { 90 } else { r }))).unwrap();
        assert_eq!(updated.source(updated.high), Some((4, 3)));
        for (bad, expected) in [
            (Ok(Cell::decimal("1", "m", "inventory")), Error::Unit),
            (Ok(Cell::decimal("1", "kg", "unrelated")), Error::Unit),
            (Ok(Cell::Text), Error::Empty), (Ok(Cell::Empty), Error::Empty),
            (Err(Error::Cycle), Error::Cycle), (Err(Error::Divide), Error::Divide),
        ] {
            let err = link.snapshot(|_, r, _| if r == 5 { bad.clone() } else { Ok(read(r)) });
            assert_eq!(err.unwrap_err(), Fault { at: (5, 3), error: expected });
        }
    }

    #[test]
    fn malformed_or_oversized_saved_ranges_never_query_the_host() {
        for (last, expected) in [
            ((0, 3), Error::Reference), ((7, 4), Error::Reference),
            ((usize::MAX, 3), Error::Reference), ((250_001, 3), Error::Limit),
        ] {
            let mut link = binding(1, 2);
            link.range.last = last;
            assert_eq!(link.snapshot(|_, _, _| panic!("unvalidated read")).unwrap_err().error, expected);
        }
    }

    #[test]
    fn dense_curve_retains_spike_and_histogram_keeps_every_row() {
        let sheet = binding(20, 10_020).snapshot(|_, r, _| Ok(Cell::decimal(
            match r { 305 => "-800", 307 => "900", _ => "0" }, "", "",
        ))).unwrap();
        assert!(sheet.curve.len() <= MAX_CURVE_POINTS);
        assert!(sheet.curve.windows(2).all(|p| p[0].index < p[1].index));
        assert!(sheet.curve.iter().any(|p| p.index == 285 && p.y == 0.));
        assert!(sheet.curve.iter().any(|p| p.index == 287 && p.y == 1.));
        assert_eq!(sheet.bins.first().unwrap().rows, [305]);
        assert_eq!(sheet.bins.last().unwrap().rows, [307]);
        assert_eq!(sheet.bins.iter().map(|b| b.rows.len()).sum::<usize>(), 10_001);
    }

    #[test]
    fn exact_edges_constants_and_large_adjacent_values() {
        let uniform = binding(3, 6).snapshot(|_, _, _| Ok(Cell::decimal("5", "", ""))).unwrap();
        assert_eq!(uniform.bins.len(), 1);
        assert!(uniform.curve.iter().all(|p| p.y == 0.5));
        let two = Decimal::from(2u32);
        let s = Scale { min: Decimal::MAX - two, max: Decimal::MAX };
        assert_eq!(s.position(Decimal::MAX - Decimal::ONE), 0.5);
        let all = Scale { min: Decimal::MIN, max: Decimal::MAX };
        assert_eq!(all.position(Decimal::ZERO), 0.5);
        let values = [Decimal::ZERO, Decimal::ONE, Decimal::ONE, two];
        let bins = histogram(&values, Scale { min: Decimal::ZERO, max: two }, 5);
        assert_eq!(bins[0].rows, [5]);
        assert_eq!(bins[1].rows, [6, 7, 8]);
    }
}
