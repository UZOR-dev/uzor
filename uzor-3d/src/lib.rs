//! Pairwise nominal geometry and ideal kinematics of external spur gears.
//!
//! All axes point along +Z. Their centres are fixed in the XY plane until an
//! explicit edit. Both gears in a pair have the same module and zero profile
//! shift. A ratio is conditional on ideal engagement, even on a conflict row.
//! The nominal report excludes contact, dynamics and printability. Separate
//! experiments carry their own input revision, assumptions and sampling domain.
//!
//! Construct an [Assembly] from a [Design]. Keep the [Report] or its [Revision]
//! as the base for an edit. Treat deserialized reports as untrusted until
//! [Assembly::verify] succeeds against the current assembly.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(feature = "gpu-proof")]
pub mod capture;
pub mod contact;
#[cfg(feature = "controls")]
pub mod controls;
pub mod editor;
pub mod motion;
pub mod plate;
pub mod rolling;
#[cfg(feature = "urx")]
pub mod urx;

/// Stable namespace assigned by the caller. Local IDs are never array indices.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct AssemblyId(pub u32);

// Include both namespace and kind in the wire format, even for nested references.
macro_rules! scoped_id {
    ($id:ident, $kind:ident, $foreign:ident) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $id {
            pub assembly: AssemblyId,
            pub $kind: u32,
        }

        impl $id {
            fn check_owner(self, assembly: AssemblyId) -> Result<(), Error> {
                if self.assembly != assembly {
                    return Err(Error::$foreign(self));
                }
                Ok(())
            }
        }

        impl AssemblyId {
            pub const fn $kind(self, $kind: u32) -> $id {
                $id { assembly: self, $kind }
            }
        }
    };
}

scoped_id!(PartId, part, ForeignPart);
scoped_id!(OccurrenceId, occurrence, ForeignOccurrence);
scoped_id!(MeshId, mesh, ForeignMesh);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Units {
    pub length: String,
    pub angle: String,
}

impl Units {
    pub fn mm_rad() -> Self {
        Self { length: "mm".into(), angle: "rad".into() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpurGear {
    pub id: PartId,
    pub teeth: u32,
    pub module_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Occurrence {
    pub id: OccurrenceId,
    pub part: PartId,
    pub center_mm: [f64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExternalMesh {
    pub id: MeshId,
    pub driver: OccurrenceId,
    pub driven: OccurrenceId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    pub assembly: AssemblyId,
    pub units: Units,
    pub parts: Vec<SpurGear>,
    pub occurrences: Vec<Occurrence>,
    pub meshes: Vec<ExternalMesh>,
}

/// Include the exact, ID-ordered input to distinguish forks at the same number.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    pub number: u32,
    pub design: Design,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "edit", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    SetTeeth { part: PartId, teeth: u32 },
    MoveAxis { occurrence: OccurrenceId, center_mm: [f64; 2] },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckMode {
    NominalGeometryAndIdealKinematics,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    PairwiseExternalSpurEqualModuleZeroShiftParallelZ,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unchecked {
    ToothContact,
    Dynamics,
    Printing,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spacing {
    Nominal,
    Conflict,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshCheck {
    /// Resolves to both occurrences and their parts in the attached revision.
    pub mesh: MeshId,
    pub required_mm: f64,
    pub actual_mm: f64,
    /// Actual minus required. A negative value means the axes are too close.
    pub residual_mm: f64,
    /// Numerical roundoff allowance only. No manufacturing tolerance is assumed.
    pub roundoff_mm: f64,
    pub spacing: Spacing,
    /// Signed ideal delta-theta driven / delta-theta driver, in rad/rad.
    pub ideal_driven_rad_per_driver_rad: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub revision: Revision,
    pub mode: CheckMode,
    pub scope: Scope,
    pub not_checked: [Unchecked; 3],
    pub checks: Vec<MeshCheck>,
    pub conflicts: Vec<MeshId>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Error {
    UnsupportedUnits(Units),
    NoMeshes,
    ForeignPart(PartId),
    ForeignOccurrence(OccurrenceId),
    ForeignMesh(MeshId),
    DuplicatePart(PartId),
    DuplicateOccurrence(OccurrenceId),
    DuplicateMesh(MeshId),
    MissingPart(PartId),
    MissingOccurrence(OccurrenceId),
    InvalidTeeth(PartId),
    InvalidModule(PartId),
    InvalidCenter(OccurrenceId),
    SelfMesh(MeshId),
    UnequalModules(MeshId),
    DistanceOutOfRange(MeshId),
    StaleRevision,
    RevisionOverflow,
    EmptyEdit,
    ReportMismatch,
    MissingMesh(MeshId),
    InvalidProfile(PartId),
    InvalidExperiment,
    InvalidMotion,
    ConflictingMesh(MeshId),
    InconsistentLoop(MeshId),
    UnreachableLinkage(OccurrenceId),
    UnresolvedStep(u32),
    InitialInterference { mesh: MeshId, teeth: [u32; 2], depth_mm: f64 },
    ExcessPenetration { step: u32, mesh: MeshId, teeth: [u32; 2], depth_mm: f64 },
    ContactNotConverged { step: u32, residual: f64 },
    InvalidProjection,
    NothingToUndo,
    AmbiguousAxis(OccurrenceId),
}

/// Validated current state. Only construction and an atomic edit can replace it.
#[derive(Clone, Debug)]
pub struct Assembly(Report);

impl Assembly {
    pub fn new(design: Design, mode: CheckMode) -> Result<Self, Error> {
        evaluate(Revision { number: 1, design }, mode).map(Self)
    }

    pub fn report(&self) -> &Report {
        &self.0
    }

    pub fn revision(&self) -> &Revision {
        &self.0.revision
    }

    pub fn axis(&self, id: OccurrenceId) -> Result<(&Occurrence, &SpurGear), Error> {
        let d = &self.revision().design;
        id.check_owner(d.assembly)?;
        let i = d.occurrences.binary_search_by_key(&id, |o| o.id)
            .map_err(|_| Error::MissingOccurrence(id))?;
        let axis = &d.occurrences[i];
        let j = d.parts.binary_search_by_key(&axis.part, |p| p.id)
            .map_err(|_| Error::MissingPart(axis.part))?;
        Ok((axis, &d.parts[j]))
    }

    pub fn mesh(&self, id: MeshId) -> Result<(&ExternalMesh, &MeshCheck), Error> {
        let d = &self.revision().design;
        id.check_owner(d.assembly)?;
        let i = d.meshes.binary_search_by_key(&id, |m| m.id)
            .map_err(|_| Error::MissingMesh(id))?;
        Ok((&d.meshes[i], &self.0.checks[i]))
    }

    /// Compare all inputs, coverage, identities and measurements to the locally
    /// computed report. A matching revision number alone is insufficient.
    pub fn verify(&self, candidate: &Report) -> Result<(), Error> {
        if self.report() != candidate {
            return Err(Error::ReportMismatch);
        }
        Ok(())
    }

    /// Apply a batch to its exact base. Conflicts are reportable design states.
    /// Invalid input, stale bases and ambiguous writes leave the state intact.
    pub fn apply(&mut self, base: &Revision, edits: &[Edit]) -> Result<&Report, Error> {
        if base != &self.0.revision {
            return Err(Error::StaleRevision);
        }
        if edits.is_empty() {
            return Err(Error::EmptyEdit);
        }
        let mut next = self.0.revision.clone();
        next.number = next.number.checked_add(1).ok_or(Error::RevisionOverflow)?;
        let mut parts = BTreeSet::new();
        let mut axes = BTreeSet::new();
        for &edit in edits {
            match edit {
                Edit::SetTeeth { part, teeth } => {
                    part.check_owner(next.design.assembly)?;
                    if !parts.insert(part) {
                        return Err(Error::DuplicatePart(part));
                    }
                    let gears = &mut next.design.parts;
                    let i = gears.binary_search_by_key(&part, |p| p.id)
                        .map_err(|_| Error::MissingPart(part))?;
                    gears[i].teeth = teeth;
                }
                Edit::MoveAxis { occurrence, center_mm } => {
                    occurrence.check_owner(next.design.assembly)?;
                    if !axes.insert(occurrence) {
                        return Err(Error::DuplicateOccurrence(occurrence));
                    }
                    let positions = &mut next.design.occurrences;
                    let i = positions.binary_search_by_key(&occurrence, |o| o.id)
                        .map_err(|_| Error::MissingOccurrence(occurrence))?;
                    positions[i].center_mm = center_mm;
                }
            }
        }
        self.0 = evaluate(next, self.0.mode)?;
        Ok(self.report())
    }
}

fn evaluate(mut revision: Revision, mode: CheckMode) -> Result<Report, Error> {
    let design = &mut revision.design;
    if design.units != Units::mm_rad() {
        return Err(Error::UnsupportedUnits(design.units.clone()));
    }
    if design.meshes.is_empty() {
        return Err(Error::NoMeshes);
    }
    design.parts.sort_unstable_by_key(|p| p.id);
    design.occurrences.sort_unstable_by_key(|o| o.id);
    design.meshes.sort_unstable_by_key(|m| m.id);

    let mut parts = BTreeMap::new();
    for part in &design.parts {
        part.id.check_owner(design.assembly)?;
        if parts.insert(part.id, part).is_some() {
            return Err(Error::DuplicatePart(part.id));
        }
        if part.teeth == 0 {
            return Err(Error::InvalidTeeth(part.id));
        }
        if !part.module_mm.is_finite() || part.module_mm <= 0.0 {
            return Err(Error::InvalidModule(part.id));
        }
    }
    let mut axes = BTreeMap::new();
    for axis in &design.occurrences {
        axis.id.check_owner(design.assembly)?;
        axis.part.check_owner(design.assembly)?;
        if !axis.center_mm.iter().all(|v| v.is_finite()) {
            return Err(Error::InvalidCenter(axis.id));
        }
        let gear = parts.get(&axis.part).ok_or(Error::MissingPart(axis.part))?;
        if axes.insert(axis.id, (axis, *gear)).is_some() {
            return Err(Error::DuplicateOccurrence(axis.id));
        }
    }
    let mut checks: Vec<MeshCheck> = Vec::with_capacity(design.meshes.len());
    let mut conflicts = Vec::new();
    let resolve = |id: OccurrenceId| {
        id.check_owner(design.assembly)?;
        axes.get(&id).copied().ok_or(Error::MissingOccurrence(id))
    };
    for mesh in &design.meshes {
        mesh.id.check_owner(design.assembly)?;
        if checks.last().is_some_and(|last| last.mesh == mesh.id) {
            return Err(Error::DuplicateMesh(mesh.id));
        }
        if mesh.driver == mesh.driven {
            return Err(Error::SelfMesh(mesh.id));
        }
        let check = measure(mesh.id, resolve(mesh.driver)?, resolve(mesh.driven)?)?;
        if check.spacing == Spacing::Conflict {
            conflicts.push(mesh.id);
        }
        checks.push(check);
    }
    Ok(Report {
        revision,
        mode,
        scope: Scope::PairwiseExternalSpurEqualModuleZeroShiftParallelZ,
        not_checked: [Unchecked::ToothContact, Unchecked::Dynamics, Unchecked::Printing],
        checks,
        conflicts,
    })
}

fn measure(
    mesh: MeshId,
    (a, driver): (&Occurrence, &SpurGear),
    (b, driven): (&Occurrence, &SpurGear),
) -> Result<MeshCheck, Error> {
    if driver.module_mm != driven.module_mm {
        return Err(Error::UnequalModules(mesh));
    }
    let z1 = f64::from(driver.teeth);
    let z2 = f64::from(driven.teeth);
    let required_mm = driver.module_mm * ((z1 + z2) / 2.0);
    let dx = b.center_mm[0] - a.center_mm[0];
    let dy = b.center_mm[1] - a.center_mm[1];
    let actual_mm = dx.hypot(dy);
    if !required_mm.is_normal() || !actual_mm.is_finite() {
        return Err(Error::DistanceOutOfRange(mesh));
    }
    let residual_mm = actual_mm - required_mm;
    let roundoff_mm = 8.0 * f64::EPSILON * required_mm;
    let spacing = if residual_mm.abs() <= roundoff_mm {
        Spacing::Nominal
    } else {
        Spacing::Conflict
    };
    Ok(MeshCheck {
        mesh,
        required_mm,
        actual_mm,
        residual_mm,
        roundoff_mm,
        spacing,
        ideal_driven_rad_per_driver_rad: -z1 / z2,
    })
}
