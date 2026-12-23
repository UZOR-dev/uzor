use serde::{Deserialize, Serialize};
use uzor_3d::*;

const MODE: CheckMode = CheckMode::NominalGeometryAndIdealKinematics;
const RIG: AssemblyId = AssemblyId(7);
const PINION: PartId = RIG.part(1);
const WHEEL: PartId = RIG.part(2);
const CENTER: OccurrenceId = RIG.occurrence(1);
const LEFT: OccurrenceId = RIG.occurrence(2);
const RIGHT: OccurrenceId = RIG.occurrence(3);
const TO_LEFT: MeshId = RIG.mesh(1);
const TO_RIGHT: MeshId = RIG.mesh(2);
const RESIZE: Edit = Edit::SetTeeth { part: PINION, teeth: 14 };
const MOVE_LEFT: Edit = Edit::MoveAxis { occurrence: LEFT, center_mm: [-34.0, 0.0] };
const MOVE_RIGHT: Edit = Edit::MoveAxis { occurrence: RIGHT, center_mm: [34.0, 0.0] };

fn pilot() -> Design {
    Design {
        assembly: RIG,
        units: Units::mm_rad(),
        parts: vec![
            SpurGear { id: PINION, teeth: 12, module_mm: 2.0 },
            SpurGear { id: WHEEL, teeth: 20, module_mm: 2.0 },
        ],
        occurrences: vec![
            Occurrence { id: CENTER, part: PINION, center_mm: [0.0, 0.0] },
            Occurrence { id: LEFT, part: WHEEL, center_mm: [-32.0, 0.0] },
            Occurrence { id: RIGHT, part: WHEEL, center_mm: [32.0, 0.0] },
        ],
        meshes: vec![
            ExternalMesh { id: TO_LEFT, driver: CENTER, driven: LEFT },
            ExternalMesh { id: TO_RIGHT, driver: CENTER, driven: RIGHT },
        ],
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Pilot {
    initial: Report,
    fixed_axes: Report,
    // These are independent edits of fixed_axes, at the same revision number.
    left_only: Report,
    corrected: Report,
}

fn exercise(design: Design) -> Pilot {
    let source = Assembly::new(design, MODE).unwrap();
    let initial = source.report().clone();
    let mut assembly = source.clone();
    let fixed_axes = assembly.apply(&initial.revision, &[RESIZE]).unwrap().clone();
    let mut fork = assembly.clone();
    let left_only = fork.apply(&fixed_axes.revision, &[MOVE_LEFT]).unwrap().clone();
    let corrected = assembly.apply(&fixed_axes.revision, &[MOVE_LEFT, MOVE_RIGHT]).unwrap().clone();

    assert_eq!(source.report(), &initial);
    assert_eq!(assembly.verify(&initial), Err(Error::ReportMismatch));
    assert_eq!(assembly.verify(&left_only), Err(Error::ReportMismatch));
    assert_eq!(fork.apply(&corrected.revision, &[MOVE_RIGHT]), Err(Error::StaleRevision));
    assert_eq!(fork.report(), &left_only);
    Pilot { initial, fixed_axes, left_only, corrected }
}

fn expect_pair(report: &Report, required: f64, actual: [f64; 2], ratio: f64, conflicts: &[MeshId]) {
    assert_eq!(report.mode, MODE);
    assert_eq!(report.revision.design.units, Units::mm_rad());
    assert_eq!(report.not_checked, [Unchecked::ToothContact, Unchecked::Dynamics, Unchecked::Printing]);
    assert_eq!(report.conflicts, conflicts);
    assert_eq!(report.checks.len(), 2);
    for (i, row) in report.checks.iter().enumerate() {
        assert_eq!(row.mesh, [TO_LEFT, TO_RIGHT][i]);
        assert_eq!(row.required_mm, required);
        assert_eq!(row.actual_mm, actual[i]);
        assert_eq!(row.residual_mm, actual[i] - required);
        assert_eq!(row.ideal_driven_rad_per_driver_rad, ratio);
        let status = if conflicts.contains(&row.mesh) { Spacing::Conflict } else { Spacing::Nominal };
        assert_eq!(row.spacing, status);
    }
}

/// Set UZOR_3D_M0_REPORT to an output file to reproduce the checked JSON example.
#[test]
fn pilot_report() {
    let result = exercise(pilot());
    let Pilot { initial, fixed_axes, left_only, corrected } = &result;
    expect_pair(initial, 32.0, [32.0, 32.0], -0.6, &[]);
    expect_pair(fixed_axes, 34.0, [32.0, 32.0], -0.7, &[TO_LEFT, TO_RIGHT]);
    expect_pair(left_only, 34.0, [34.0, 32.0], -0.7, &[TO_RIGHT]);
    expect_pair(corrected, 34.0, [34.0, 34.0], -0.7, &[]);
    assert_eq!(initial.revision.design, pilot());
    assert_eq!(fixed_axes.revision.design.occurrences, pilot().occurrences);
    assert_eq!(fixed_axes.revision.design.parts[0].teeth, 14);
    assert_eq!(corrected.revision.design.parts, fixed_axes.revision.design.parts);
    assert_eq!(corrected.revision.design.meshes, pilot().meshes);
    let ends = &corrected.revision.design.occurrences[1..];
    assert_eq!(ends[0], Occurrence { id: LEFT, part: WHEEL, center_mm: [-34.0, 0.0] });
    assert_eq!(ends[1], Occurrence { id: RIGHT, part: WHEEL, center_mm: [34.0, 0.0] });
    assert_eq!(initial.revision.number, 1);
    assert_eq!(fixed_axes.revision.number, 2);
    assert_eq!(left_only.revision.number, 3);
    assert_eq!(corrected.revision.number, 3);

    let json = serde_json::to_string_pretty(&result).unwrap();
    assert_eq!(serde_json::from_str::<Pilot>(&json).unwrap(), result);
    assert_eq!(serde_json::to_string_pretty(&exercise(pilot())).unwrap(), json);
    if let Some(path) = std::env::var_os("UZOR_3D_M0_REPORT") {
        std::fs::write(path, json + "\n").unwrap();
    }
}

#[test]
fn every_registration_order_produces_the_same_bytes() {
    let expected = serde_json::to_vec(&exercise(pilot())).unwrap();
    for mask in 0..8 {
        for rotation in 0..3 {
            let mut input = pilot();
            if mask & 1 != 0 { input.parts.reverse(); }
            if mask & 2 != 0 { input.meshes.reverse(); }
            if mask & 4 != 0 { input.occurrences.reverse(); }
            input.occurrences.rotate_left(rotation);
            assert_eq!(serde_json::to_vec(&exercise(input)).unwrap(), expected);
        }
    }
}

#[test]
fn shared_part_edit_reaches_both_instances_without_moving_either_axis() {
    let mut assembly = Assembly::new(pilot(), MODE).unwrap();
    let base = assembly.report().revision.clone();
    let report = assembly.apply(&base, &[Edit::SetTeeth { part: WHEEL, teeth: 18 }]).unwrap();
    expect_pair(report, 30.0, [32.0, 32.0], -12.0 / 18.0, &[TO_LEFT, TO_RIGHT]);
    assert_eq!(report.revision.design.occurrences, base.design.occurrences);
}

#[test]
fn diagonal_pair_with_fractional_module_and_unequal_teeth() {
    let rig = AssemblyId(91);
    let input = Design {
        assembly: rig,
        units: Units::mm_rad(),
        parts: vec![
            SpurGear { id: rig.part(5), module_mm: 1.25, teeth: 17 },
            SpurGear { id: rig.part(9), module_mm: 1.25, teeth: 23 },
        ],
        occurrences: vec![
            Occurrence { id: rig.occurrence(8), part: rig.part(5), center_mm: [-8.0, 4.0] },
            Occurrence { id: rig.occurrence(1), part: rig.part(9), center_mm: [7.0, 24.0] },
        ],
        meshes: vec![
            ExternalMesh { id: rig.mesh(4), driver: rig.occurrence(8), driven: rig.occurrence(1) },
        ],
    };
    let mut assembly = Assembly::new(input, MODE).unwrap();
    let row = &assembly.report().checks[0];
    assert_eq!((row.required_mm, row.actual_mm, row.residual_mm), (25.0, 25.0, 0.0));
    assert_eq!(row.ideal_driven_rad_per_driver_rad, -17.0 / 23.0);
    let json = serde_json::to_string(assembly.report()).unwrap();
    assembly.verify(&serde_json::from_str(&json).unwrap()).unwrap();
    let base = assembly.report().revision.clone();
    let shift = Edit::MoveAxis { occurrence: rig.occurrence(1), center_mm: [10.0, 28.0] };
    let changed = assembly.apply(&base, &[shift]).unwrap();
    assert_eq!(changed.checks[0].residual_mm, 5.0);
    assert_eq!(changed.conflicts, [rig.mesh(4)]);
}

#[test]
fn old_or_fabricated_reports_cannot_attest_a_revision() {
    let mut assembly = Assembly::new(pilot(), MODE).unwrap();
    let mut old = assembly.report().clone();
    let current = assembly.apply(&old.revision, &[RESIZE]).unwrap().clone();
    old.revision = current.revision.clone();
    assert_eq!(assembly.verify(&old), Err(Error::ReportMismatch));
    let mut forged = current.clone();
    forged.checks[0].residual_mm = 0.0;
    assert_eq!(assembly.verify(&forged), Err(Error::ReportMismatch));
    let mut missing = current.clone();
    missing.conflicts.pop();
    assert_eq!(assembly.verify(&missing), Err(Error::ReportMismatch));
    let mut partial = current.clone();
    partial.checks.pop();
    assert_eq!(assembly.verify(&partial), Err(Error::ReportMismatch));
    let mut coverage = current.clone();
    coverage.not_checked[0] = Unchecked::Printing;
    assert_eq!(assembly.verify(&coverage), Err(Error::ReportMismatch));

    // Same assembly, number, links and measurements, different physical placement.
    let mut other = assembly.clone();
    let flip = Edit::MoveAxis { occurrence: LEFT, center_mm: [0.0, -34.0] };
    let branch = other.apply(&current.revision, &[flip]).unwrap();
    let expected = assembly.apply(&current.revision, &[MOVE_LEFT]).unwrap();
    assert_eq!(expected.revision.number, branch.revision.number);
    assert_eq!(expected.checks, branch.checks);
    assert_eq!(assembly.verify(branch), Err(Error::ReportMismatch));
    assert_eq!(assembly.apply(&branch.revision, &[MOVE_RIGHT]), Err(Error::StaleRevision));
}

#[test]
fn rejected_changes_are_atomic() {
    let mut assembly = Assembly::new(pilot(), MODE).unwrap();
    let initial = assembly.report().clone();
    let base = &initial.revision;
    let foreign = AssemblyId(8).occurrence(LEFT.occurrence);
    let foreign_part = AssemblyId(8).part(PINION.part);
    let unknown = RIG.part(404);
    let bad_axis = Edit::MoveAxis { occurrence: foreign, center_mm: [0.0, 0.0] };
    let bad_owner = Edit::SetTeeth { part: foreign_part, teeth: 10 };
    let bad_gear = Edit::SetTeeth { part: unknown, teeth: 10 };
    let zero = Edit::SetTeeth { part: PINION, teeth: 0 };
    assert_eq!(assembly.apply(base, &[]), Err(Error::EmptyEdit));
    assert_eq!(assembly.apply(base, &[RESIZE, bad_axis]), Err(Error::ForeignOccurrence(foreign)));
    assert_eq!(assembly.apply(base, &[MOVE_LEFT, bad_owner]), Err(Error::ForeignPart(foreign_part)));
    assert_eq!(assembly.apply(base, &[MOVE_LEFT, bad_gear]), Err(Error::MissingPart(unknown)));
    assert_eq!(assembly.apply(base, &[MOVE_LEFT, zero]), Err(Error::InvalidTeeth(PINION)));
    assert_eq!(assembly.apply(base, &[RESIZE, RESIZE]), Err(Error::DuplicatePart(PINION)));
    assert_eq!(assembly.apply(base, &[MOVE_LEFT, MOVE_LEFT]), Err(Error::DuplicateOccurrence(LEFT)));
    assert_eq!(assembly.report(), &initial);
    let current = assembly.apply(base, &[RESIZE]).unwrap().clone();
    assert_eq!(assembly.apply(base, &[MOVE_RIGHT]), Err(Error::StaleRevision));
    assert_eq!(assembly.report(), &current);
}

fn reject(change: impl FnOnce(&mut Design), error: Error) {
    let mut design = pilot();
    change(&mut design);
    assert_eq!(Assembly::new(design, MODE).unwrap_err(), error);
}

#[test]
fn identities_are_scoped_unique_and_resolvable() {
    let foreign = AssemblyId(8);
    let part = foreign.part(PINION.part);
    let axis = foreign.occurrence(LEFT.occurrence);
    let mesh = foreign.mesh(TO_LEFT.mesh);
    reject(|d| d.parts[0].id = part, Error::ForeignPart(part));
    reject(|d| d.occurrences[1].id = axis, Error::ForeignOccurrence(axis));
    reject(|d| d.meshes[0].id = mesh, Error::ForeignMesh(mesh));
    reject(|d| d.occurrences[0].part = part, Error::ForeignPart(part));
    reject(|d| d.meshes[0].driven = axis, Error::ForeignOccurrence(axis));
    reject(|d| d.parts.truncate(1), Error::MissingPart(WHEEL));
    reject(|d| d.occurrences.truncate(2), Error::MissingOccurrence(RIGHT));
    reject(|d| d.parts.push(d.parts[0]), Error::DuplicatePart(PINION));
    reject(|d| d.occurrences.push(d.occurrences[2]), Error::DuplicateOccurrence(RIGHT));
    reject(|d| d.meshes.push(d.meshes[1]), Error::DuplicateMesh(TO_RIGHT));
    reject(|d| d.meshes[1].driven = CENTER, Error::SelfMesh(TO_RIGHT));
    reject(|d| d.meshes.clear(), Error::NoMeshes);
}

#[test]
fn bad_dimensions_and_nonrepresentable_results_are_rejected() {
    reject(|d| d.parts[0].teeth = 0, Error::InvalidTeeth(PINION));
    for module in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        reject(|d| d.parts[0].module_mm = module, Error::InvalidModule(PINION));
    }
    reject(|d| d.parts[0].module_mm = 2.01, Error::UnequalModules(TO_LEFT));
    for value in [f64::NAN, f64::NEG_INFINITY, f64::INFINITY] {
        reject(|d| d.occurrences[1].center_mm[1] = value, Error::InvalidCenter(LEFT));
    }
    reject(|d| {
        d.occurrences[0].center_mm[0] = f64::MAX;
        d.occurrences[1].center_mm[0] = -f64::MAX;
    }, Error::DistanceOutOfRange(TO_LEFT));
    for value in [f64::MAX, f64::from_bits(1)] {
        reject(|d| {
            for part in &mut d.parts { part.module_mm = value; }
        }, Error::DistanceOutOfRange(TO_LEFT));
    }
}

#[test]
fn numerical_roundoff_preserves_the_measured_residual() {
    let mut design = pilot();
    let one_step = f64::from_bits(32.0_f64.to_bits() + 1);
    design.occurrences[1].center_mm[0] = -one_step;
    design.occurrences[2].center_mm[0] += 1e-10;
    let assembly = Assembly::new(design, MODE).unwrap();
    let report = assembly.report();
    let left = &report.checks[0];
    let right = &report.checks[1];
    assert_eq!(left.residual_mm, one_step - 32.0);
    assert!(left.residual_mm > 0.0 && left.residual_mm <= left.roundoff_mm);
    assert_eq!(left.spacing, Spacing::Nominal);
    assert!(right.residual_mm > right.roundoff_mm);
    assert_eq!(report.conflicts, [TO_RIGHT]);
    let json = serde_json::to_string(report).unwrap();
    assembly.verify(&serde_json::from_str(&json).unwrap()).unwrap();
}

#[test]
fn units_mode_and_reference_kinds_are_explicit() {
    for units in [
        Units { length: "in".into(), angle: "rad".into() },
        Units { length: "mm".into(), angle: "deg".into() },
    ] {
        reject(|d| d.units = units.clone(), Error::UnsupportedUnits(units.clone()));
    }
    let mut input = serde_json::to_value(pilot()).unwrap();
    input["meshes"][0]["driver"] = serde_json::to_value(PINION).unwrap();
    assert!(serde_json::from_value::<Design>(input).is_err());
    let mut input = serde_json::to_value(pilot()).unwrap();
    input["parts"][0]["teeth"] = (-1).into();
    assert!(serde_json::from_value::<Design>(input).is_err());
    let mut input = serde_json::to_value(pilot()).unwrap();
    input.as_object_mut().unwrap().remove("units");
    assert!(serde_json::from_value::<Design>(input).is_err());
    let mut input = serde_json::to_value(pilot()).unwrap();
    input["parts"][0]["profile_shift"] = 0.25.into();
    assert!(serde_json::from_value::<Design>(input).is_err());
    let mut edit = serde_json::to_value(MOVE_LEFT).unwrap();
    edit["units"] = "in".into();
    assert!(serde_json::from_value::<Edit>(edit).is_err());
    let mut report = serde_json::to_value(Assembly::new(pilot(), MODE).unwrap().report()).unwrap();
    report["mode"] = "tooth_contact".into();
    assert!(serde_json::from_value::<Report>(report).is_err());
}
