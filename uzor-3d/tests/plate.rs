mod support;
use support::export;
use uzor_3d::plate::*;
use uzor_3d::{AssemblyId, PartId, Units};

const ROOT: AssemblyId = AssemblyId(32);
const PART: PartId = ROOT.part(6);
const LEFT: Feature = Feature { part:PART, bore:10 };
const RIGHT: Feature = Feature { part:PART, bore:30 };
const MIDDLE: Feature = Feature { part:PART, bore:20 };
const PICK: Selection = Selection { occurrence:ROOT.occurrence(2), feature:RIGHT };

fn blank() -> Sketch {
    Sketch {
        part: PART, units:Units::mm_rad(), size_mm:[40.0,24.0,8.0],
        features:Vec::new(), constraints:Vec::new(),
        placements:vec![
            Placement {id:ROOT.occurrence(1), translation_mm:[0.0;3], rotation_z_rad:0.0},
            Placement {id:ROOT.occurrence(2), translation_mm:[48.0,0.0,0.0], rotation_z_rad:0.0},
        ],
    }
}

fn add(sketch: &mut Sketch, target: Feature, x: f64, diameter: f64) {
    sketch.features.push(target);
    for (i,(dimension,offset_mm)) in [
        (Dimension::X,x),(Dimension::Y,12.0),(Dimension::Diameter,diameter)
    ].into_iter().enumerate() {
        sketch.constraints.push(Constraint {
            id:target.bore*10+i as u32, dimension, target, reference:None, offset_mm,
        });
    }
}

#[test]
fn three_nominal_fits_and_one_ambiguous_envelope() {
    let pick = Selection {feature:MIDDLE,..PICK};
    let shaft = Shaft {diameter_mm:6.1,bounds_mm:Some([0.06,0.06])};
    let mut reports = Vec::new();
    for (diameter, status, volume) in [
        (6.0,Fit::Interference,7.602654222), (6.1,Fit::Tangency,0.0), (6.2,Fit::Clearance,0.0),
    ] {
        let mut sketch = blank();
        add(&mut sketch, MIDDLE, 20.0, diameter);
        let plate = sketch.extrude().unwrap();
        let reading = plate.fit(pick,shaft).unwrap();
        assert_eq!(reading.nominal,status);
        assert!((reading.common_volume_mm3 - volume).abs() < 1e-8);
        assert!((reading.distance_mm - if diameter > 6.1 {0.05} else {0.0}).abs() < 1e-12);
        assert_eq!(reading.sign_uncertain,Some(true));
        let unknown = plate.fit(pick,Shaft {bounds_mm:None,..shaft}).unwrap();
        assert_eq!(unknown.sign_uncertain,None);
        if diameter == 6.2 {
            let [lo,hi] = reading.radial_bounds_mm.unwrap();
            assert!((lo + 0.01).abs() < 1e-12 && (hi - 0.11).abs() < 1e-12);
            assert!((plate.volume_mm3() - 7438.474356792009).abs() < 1e-8);
            export("plate.json",&plate);
        }
        reports.push(reading);
    }
    export("fits.json",&reports);
}

#[test]
fn linked_dimensions_detect_contradictions_and_count_free_components() {
    let mut sketch = blank();
    add(&mut sketch, LEFT,10.0,6.2);
    add(&mut sketch, RIGHT,30.0,6.2);
    for c in &mut sketch.constraints {
        if c.target == RIGHT {
            c.reference = Some(LEFT);
            c.offset_mm = if c.dimension == Dimension::X {20.0} else {0.0};
        }
    }
    assert_eq!(sketch.clone().extrude().unwrap().resolve(PICK).unwrap().center_mm,[30.0,12.0]);
    let mut free = sketch.clone();
    free.constraints.retain(|c| !(c.target == LEFT && c.dimension == Dimension::Y));
    let Err(Fault::Incomplete(d)) = free.extrude() else { panic!() };
    assert_eq!(d.degrees_of_freedom,1);
    assert_eq!(d.free_components,[(Dimension::Y,LEFT)]);
    sketch.constraints.push(Constraint {
        id:999, dimension:Dimension::Diameter, target:LEFT, reference:None, offset_mm:5.0,
    });
    let Err(Fault::Incomplete(d)) = sketch.extrude() else { panic!() };
    assert_eq!(d.contradictions,[999]);
    assert_eq!(d.degrees_of_freedom,0);
}

#[test]
fn bore_insertion_does_not_change_selection_or_use_face_numbers() {
    let mut sketch = blank();
    add(&mut sketch, LEFT,10.0,6.2);
    add(&mut sketch, RIGHT,30.0,6.2);
    let initial = sketch.clone().extrude().unwrap();
    add(&mut sketch,MIDDLE,20.0,6.2);
    let expanded = sketch.clone().extrude().unwrap();
    assert_eq!(initial.bores()[1].feature,RIGHT);
    assert_eq!(expanded.bores()[1].feature,MIDDLE);
    assert_eq!(expanded.resolve(PICK).unwrap(),initial.resolve(PICK).unwrap());
    sketch.features.reverse();
    sketch.constraints.reverse();
    assert_eq!(sketch.extrude().unwrap(),expanded);
    assert_eq!(initial.resolve(Selection {feature:MIDDLE,..PICK}),Err(Fault::UnresolvedFeature(MIDDLE)));
    let wrong = ROOT.occurrence(99);
    assert_eq!(expanded.resolve(Selection {occurrence:wrong,..PICK}),Err(Fault::InvalidOccurrence(wrong)));
    assert_eq!(expanded.fit(PICK,Shaft {diameter_mm:16.0,bounds_mm:None}),Err(Fault::OutsideFitScope));
    let mut rotated = expanded.source().clone();
    rotated.placements[1].rotation_z_rad = std::f64::consts::FRAC_PI_2;
    rotated.placements[1].translation_mm = [80.0,10.0,3.0];
    export("three-bores.json",&rotated.extrude().unwrap());
}

#[test]
fn reject_edge_breakout_overlapping_holes_and_invalid_tolerances() {
    let mut sketch = blank();
    add(&mut sketch,RIGHT,38.0,6.2);
    assert_eq!(sketch.extrude(), Err(Fault::Breakout(RIGHT)));
    let mut sketch = blank();
    add(&mut sketch,RIGHT,30.0,6.2);
    let plate = sketch.clone().extrude().unwrap();
    let shaft = Shaft {diameter_mm:6.1,bounds_mm:Some([0.01,-0.01])};
    assert_eq!(plate.fit(PICK,shaft),Err(Fault::Dimensions));
    add(&mut sketch,LEFT,29.0,6.2);
    assert_eq!(sketch.extrude(),Err(Fault::OverlappingBores(LEFT,RIGHT)));
}
