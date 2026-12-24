//! A constrained sketch of through bores in a rectangular extrusion. Each
//! dimension may be fixed relative to a datum or another bore. This linear
//! subset has one free scalar per unanchored connected component.
//! The fit experiment assumes coaxial cylinders spanning the full thickness.

use crate::{OccurrenceId, PartId, Units};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    pub part: PartId,
    pub bore: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dimension { X, Y, Diameter }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Constraint {
    pub id: u32,
    pub dimension: Dimension,
    pub target: Feature,
    /// None denotes the zero datum. Target = reference + offset.
    pub reference: Option<Feature>,
    pub offset_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub id: OccurrenceId,
    pub translation_mm: [f64; 3],
    pub rotation_z_rad: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sketch {
    pub part: PartId,
    pub units: Units,
    pub size_mm: [f64; 3],
    pub features: Vec<Feature>,
    pub constraints: Vec<Constraint>,
    pub placements: Vec<Placement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Bore {
    pub feature: Feature,
    pub center_mm: [f64; 2],
    pub diameter_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Diagnosis {
    pub degrees_of_freedom: usize,
    pub free_components: Vec<(Dimension, Feature)>,
    pub contradictions: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    Dimensions,
    UnresolvedFeature(Feature),
    InvalidOccurrence(OccurrenceId),
    InvalidConstraint(u32),
    Incomplete(Diagnosis),
    Breakout(Feature),
    OverlappingBores(Feature, Feature),
    OutsideFitScope,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Plate {
    source: Sketch,
    bores: Vec<Bore>,
    volume_mm3: f64,
}

impl Sketch {
    pub fn extrude(mut self) -> Result<Plate, Fault> {
        if self.units != Units::mm_rad() || self.size_mm.iter().any(|d| !d.is_normal() || *d < 0.0)
            || self.placements.is_empty() {
            return Err(Fault::Dimensions);
        }
        self.features.sort_unstable();
        self.placements.sort_by_key(|p| p.id);
        self.constraints.sort_by_key(|c| c.id);
        let mut ids = BTreeSet::new();
        for p in &self.placements {
            if p.id.assembly != self.part.assembly || !ids.insert(p.id)
                || !p.rotation_z_rad.is_finite() || p.translation_mm.iter().any(|v| !v.is_finite()) {
                return Err(Fault::InvalidOccurrence(p.id));
            }
        }
        let mut values = BTreeMap::new();
        for &f in &self.features {
            if f.part != self.part || values.insert(f, [0.0;3]).is_some() {
                return Err(Fault::UnresolvedFeature(f));
            }
        }
        let mut seen = BTreeSet::new();
        for c in &self.constraints {
            if !seen.insert(c.id) || !c.offset_mm.is_finite() { return Err(Fault::InvalidConstraint(c.id)); }
            for f in [Some(c.target), c.reference].into_iter().flatten() {
                if !values.contains_key(&f) { return Err(Fault::UnresolvedFeature(f)); }
            }
        }
        let mut free = Vec::new();
        let mut conflicts = BTreeSet::new();
        for (i, dim) in [Dimension::X,Dimension::Y,Dimension::Diameter].into_iter().enumerate() {
            let mut edges = BTreeMap::<_,Vec<_>>::new();
            for c in self.constraints.iter().filter(|c| c.dimension == dim) {
                edges.entry(c.reference).or_default().push((Some(c.target), c.offset_mm, c.id));
                edges.entry(Some(c.target)).or_default().push((c.reference, -c.offset_mm, c.id));
            }
            let mut known = BTreeMap::new();
            for root in std::iter::once(None).chain(self.features.iter().copied().map(Some)) {
                if known.contains_key(&root) { continue; }
                if let Some(f) = root { free.push((dim,f)); }
                known.insert(root,0.0_f64);
                let mut queue = VecDeque::from([root]);
                while let Some(here) = queue.pop_front() {
                    let x = known[&here];
                    for &(next, delta, id) in edges.get(&here).into_iter().flatten() {
                        let y = x + delta;
                        if !y.is_finite() { return Err(Fault::InvalidConstraint(id)); }
                        if let Some(previous) = known.get(&next) {
                            let roundoff = 8.0 * f64::EPSILON * x.abs().max(y.abs()).max(delta.abs());
                            if (previous - y).abs() > roundoff { conflicts.insert(id); }
                        } else {
                            known.insert(next,y);
                            queue.push_back(next);
                        }
                    }
                }
            }
            for (f, parameters) in &mut values { parameters[i] = known[&Some(*f)]; }
        }
        if !free.is_empty() || !conflicts.is_empty() {
            return Err(Fault::Incomplete(Diagnosis {
                degrees_of_freedom: free.len(), free_components: free,
                contradictions: conflicts.into_iter().collect(),
            }));
        }
        let [w,h,t] = self.size_mm;
        let mut area = w*h;
        let mut bores = Vec::<Bore>::new();
        for (feature, [x,y,d]) in values {
            if d <= 0.0 || !d.is_normal() { return Err(Fault::Dimensions); }
            if x.min(y).min(w-x).min(h-y) <= d/2.0 { return Err(Fault::Breakout(feature)); }
            for b in &bores {
                if (b.center_mm[0]-x).hypot(b.center_mm[1]-y) <= (b.diameter_mm+d)/2.0 {
                    return Err(Fault::OverlappingBores(b.feature,feature));
                }
            }
            area -= PI * (d*0.5).powi(2);
            bores.push(Bore {feature,center_mm:[x,y],diameter_mm:d});
        }
        let volume_mm3 = area * t;
        if !volume_mm3.is_normal() || volume_mm3 <= 0.0 { return Err(Fault::Dimensions); }
        Ok(Plate {source:self, bores, volume_mm3})
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub occurrence: OccurrenceId,
    pub feature: Feature,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shaft {
    pub diameter_mm: f64,
    /// Symmetric diameter bounds in mm for [bore, shaft]. None means unknown.
    pub bounds_mm: Option<[f64; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit { Interference, Tangency, Clearance }

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Measurement {
    pub selection: Selection,
    pub bore: Bore,
    pub shaft: Shaft,
    pub thickness_mm: f64,
    pub radial_clearance_mm: f64,
    pub distance_mm: f64,
    pub common_area_mm2: f64,
    pub common_volume_mm3: f64,
    pub nominal: Fit,
    pub radial_bounds_mm: Option<[f64; 2]>,
    pub sign_uncertain: Option<bool>,
}

impl Plate {
    pub fn source(&self) -> &Sketch { &self.source }
    pub fn volume_mm3(&self) -> f64 { self.volume_mm3 }
    pub fn bores(&self) -> &[Bore] { &self.bores }

    /// Match by feature and occurrence only. Do not select a nearby bore
    /// when a feature disappears or an insertion changes face enumeration.
    pub fn resolve(&self, pick: Selection) -> Result<Bore, Fault> {
        if !self.source.placements.iter().any(|p| p.id == pick.occurrence) {
            return Err(Fault::InvalidOccurrence(pick.occurrence));
        }
        self.bores.iter().find(|b| b.feature == pick.feature).copied()
            .ok_or(Fault::UnresolvedFeature(pick.feature))
    }

    pub fn fit(&self, selection: Selection, shaft: Shaft) -> Result<Measurement, Fault> {
        let bore = self.resolve(selection)?;
        let d = bore.diameter_mm;
        let pin = shaft.diameter_mm;
        let [db, dp] = shaft.bounds_mm.unwrap_or([0.0;2]);
        if !pin.is_normal() || pin <= dp || d <= db
            || [db, dp].iter().any(|b| !b.is_finite() || *b < 0.0) {
            return Err(Fault::Dimensions);
        }
        let [x,y] = bore.center_mm;
        let [w,h,t] = self.source.size_mm;
        let envelope = (d+db).max(pin+dp) * 0.5;
        if x.min(y).min(w-x).min(h-y) <= envelope || self.bores.iter().any(|other| {
            other.feature != bore.feature && (other.center_mm[0]-x).hypot(other.center_mm[1]-y)
                <= envelope + other.diameter_mm * 0.5
        }) { return Err(Fault::OutsideFitScope); }
        let gap = (d - pin) * 0.5;
        let nominal = if gap < 0.0 { Fit::Interference }
            else if gap > 0.0 { Fit::Clearance } else { Fit::Tangency };
        let area = PI * ((pin - d).max(0.0) * (pin + d)) * 0.25;
        if !(area * t).is_finite() { return Err(Fault::Dimensions); }
        let span = (db + dp) * 0.5;
        let bounds = shaft.bounds_mm.map(|_| [gap - span, gap + span]);
        Ok(Measurement {
            selection, bore, shaft, thickness_mm:t, radial_clearance_mm: gap,
            distance_mm: gap.max(0.0), common_area_mm2:area, common_volume_mm3:area*t,
            nominal, radial_bounds_mm:bounds,
            sign_uncertain: bounds.map(|[lo,hi]| lo <= 0.0 && hi >= 0.0 && lo != hi),
        })
    }
}
