mod support;

use serde_json::json;
use std::f64::consts::TAU;
use support::*;
use uzor_3d::contact::{FreeDrive, Pair, Response, Sweep};
use uzor_3d::motion::Train;
use uzor_3d::*;

fn pair(model: &Assembly, i: usize) -> Pair<'_> {
    let a = model.axis(ID.occurrence(SHAFTS[i])).unwrap().1.id;
    let b = model.axis(ID.occurrence(SHAFTS[i+1])).unwrap().1.id;
    Pair::new(model, ID.mesh(SHAFTS[i]), [profile(a), profile(b)]).unwrap()
}

#[test]
fn four_pairs_at_every_roll_frame() {
    let model = build(5, 32.0);
    let train = Train::new(&model, rig()).unwrap();
    let pairs: Vec<_> = (0..4).map(|i| pair(&model, i)).collect();
    let reference = std::env::var_os("UZOR_3D_ROLL_CSV").map(|path| {
        std::fs::read_to_string(path).unwrap().lines().skip(1).map(|row| {
            row.split(',').map(|s| s.parse::<f64>().unwrap()).collect::<Vec<_>>()
        }).collect::<Vec<_>>()
    });
    if let Some(rows) = &reference { assert_eq!(rows.len(), 115); }
    let mut frames = Vec::new();
    let mut max_wing_error = 0.0_f64;
    let mut max_area_error = 0.0_f64;
    let mut max_phase_error = 0.0_f64;
    for frame in 144..=258 {
        let t = ((frame as f64 - 161.0) / 95.0).clamp(0.0, 1.0);
        let prescribed = -14.0 * t*t * (3.0 - 2.0*t);
        let row = reference.as_ref().map(|rows| &rows[frame as usize - 144]);
        let input = row.map_or(prescribed, |r| r[2]);
        assert!((input - prescribed).abs() < 3e-6);
        let pose = train.prescribed(frame, input).unwrap();
        assert!(pose.links.closure_error_mm.unwrap() < 1e-10);
        let mut sections = Vec::new();
        for (i, pair) in pairs.iter().enumerate() {
            let angles = [pose.angles_rad[i].1, pose.angles_rad[i+1].1];
            let sample = pair.section(frame, angles).unwrap();
            assert!(sample.area_mm2 > 1e-6, "frame {frame}, pair {i}");
            sections.push(sample);
        }
        if let Some(r) = row {
            assert_eq!(r[0], frame as f64);
            max_phase_error = max_phase_error.max((pose.angles_rad[1].1 - r[3]).abs());
            max_wing_error = max_wing_error.max((pose.links.rocker_rad - r[4]).abs());
            max_area_error = max_area_error.max((sections[0].area_mm2 - r[12]).abs());
        }
        frames.push(json!({"pose": pose, "sections": sections}));
    }
    let errors = reference.as_ref().map(|_| json!({
        "peak_rocker_rad":max_wing_error, "peak_phase_rad":max_phase_error,
        "peak_section_mm2":max_area_error
    }));
    export("roll.json", &json!({
        "source":model.revision(), "rig":rig(), "fps":25,
        "mode":"prescribed_input_ideal_mates_convex_tooth_sections",
        "comparison_with_export":errors, "frames":frames
    }));
    assert!(max_wing_error < 2e-6 && max_phase_error < 1e-6 && max_area_error < 1e-4,
        "{max_wing_error}, {max_phase_error}, {max_area_error}");
}

#[test]
fn prescribed_sweep_finds_false_clearance_at_the_start() {
    let mut reports = Vec::new();
    for (spacing, count) in [(32.0,601), (32.2,573), (32.4,304), (32.6,0), (37.0,0)] {
        let model = build(2, spacing);
        let pair = pair(&model, 0);
        let input = Sweep {
            start_rad: [0.0, PHASE], driver_travel_rad: TAU / 12.0,
            intervals: 600, threshold_mm2: 1e-6,
        };
        let report = pair.sweep(input).unwrap();
        assert_eq!(report.samples, 601);
        assert_eq!(report.above_threshold, count, "{spacing}");
        if spacing == 32.2 { assert!(report.first.as_ref().unwrap().index > 0); }
        if spacing == 32.0 {
            let shifted = pair.section(0, [0.0, 2.0 * PHASE]).unwrap();
            assert!(shifted.area_mm2 > 10.0 * report.worst.area_mm2);
        }
        let reverse = pair.sweep(Sweep { driver_travel_rad: -input.driver_travel_rad, ..input }).unwrap();
        assert_eq!(reverse.above_threshold, count);
        reports.push(report);
    }
    export("sweeps.json", &reports);
}

#[test]
fn torque_causality_and_step_refinement() {
    let model = build(5, 32.0);
    let mut results = Vec::new();
    for mode in ["coupled", "chain_open", "pin_open", "no_input", "reverse"] {
        let mut previous = None::<f64>;
        for us in [1000, 500, 250] {
            let mut input = loads(us);
            let mut setup = rig();
            match mode {
                "chain_open" => setup.open_mesh = Some(ID.mesh(75)),
                "pin_open" => setup.pin_connected = false,
                "no_input" => input.pulse.torque_nm = 0.0,
                "reverse" => input.pulse.torque_nm *= -1.0,
                _ => {}
            }
            let train = Train::new(&model, setup).unwrap();
            let take = train.simulate(input).unwrap();
            let travel = (take.rocker_range_rad[1] - take.rocker_range_rad[0]).to_degrees();
            let delta = take.driver_delta_rad;
            assert_eq!(take.samples.first().unwrap().step, 0);
            assert_eq!(take.samples.last().unwrap().step, input.pulse.steps);
            assert!(take.peak_closure_error_mm.unwrap_or(0.0) < 1e-10);
            match mode {
                "coupled" => {
                    assert!((delta + 5.015).abs() < 0.05, "{delta}");
                    assert!((travel - 47.365).abs() < 0.1, "{travel}");
                    assert_eq!(delta, take.crank_delta_rad);
                    if us == 500 { export("take.json", &take); }
                }
                "chain_open" => {
                    assert!((delta + 17.456).abs() < 0.01);
                    assert_eq!((take.crank_delta_rad, travel), (0.0, 0.0));
                }
                "pin_open" => {
                    assert!((delta + 6.103).abs() < 0.05, "{delta}");
                    assert_eq!(travel, 0.0);
                    assert!(take.peak_closure_error_mm.is_none());
                }
                "no_input" => assert_eq!((delta, travel), (0.0, 0.0)),
                _ => assert!(delta > 0.0 && travel > 30.0),
            }
            if let Some(old) = previous { assert!((old - delta).abs() < 0.001); }
            previous = Some(delta);
            results.push(json!({
                "mode":mode, "dt_us":us, "driver_rad":delta, "crank_rad":take.crank_delta_rad,
                "rocker_span_deg":travel, "peak_closure_error_mm":take.peak_closure_error_mm,
                "loads":input, "rig":take.rig, "solver":take.solver
            }));
        }
    }
    export("interventions.json", &json!({"source":model.revision(),"trials":results}));
}

#[test]
fn tooth_impulses_alone_drive_the_follower() {
    let mut results = Vec::new();
    for spacing in [32.0, 32.2, 32.4, 32.6, 37.0] {
        let model = build(2, spacing);
        let pair = pair(&model, 0);
        let mut previous = None::<f64>;
        for us in [200, 100, 50] {
            let mut pulse = loads(us).pulse;
            pulse.steps = 250000 / us;
            for torque in [-0.003, 0.003, 0.0] {
                pulse.torque_nm = torque;
                let response = pair.free_response(FreeDrive {
                    start_rad: [0.0, PHASE], inertia_kg_m2: [1.44e-6, 4e-6],
                    damping_nm_s: [1e-5; 2], pulse,
                }).unwrap();
                let [a,b] = response.final_delta_rad;
                if torque == 0.0 {
                    assert_eq!(response.peak_abs_rad, [0.0; 2]);
                    assert_eq!(response.response, Response::NoInput);
                } else if spacing == 37.0 {
                    assert_eq!(response.impulse_steps, 0);
                    assert_eq!(response.response, Response::NoImpulseObserved);
                    assert!(a.abs() > 18.0 && b == 0.0);
                } else {
                    assert!(response.first_binding.is_some());
                    if spacing == 32.6 || spacing == 32.4 {
                        assert!(a * torque > 0.0 && a * b < 0.0 && b.abs() > 4.0, "{a} {b}");
                    }
                    if spacing == 32.2 {
                        assert!(response.peak_abs_rad[0] > 0.01 && response.peak_abs_rad[0] < 0.05);
                    }
                    if spacing == 32.0 {
                        assert_eq!(response.response, Response::InitiallyOverlapping);
                        assert!(response.worst_overlap.as_ref().unwrap().depth_mm > 0.08);
                        assert!(response.peak_abs_rad[0] < 0.01, "{response:?}");
                    }
                }
                if torque < 0.0 {
                    if let Some(old) = previous {
                        assert!((old - a).abs() < 0.15, "step sensitivity at {spacing}: {old} -> {a}");
                    }
                    previous = Some(a);
                }
                assert!(response.max_unresolved_speed_m_s < 1e-9);
                results.push(response);
            }
        }
    }
    export("contact.json", &results);
}

#[test]
fn invalid_inputs_open_constraints_and_bad_geometry_are_not_evidence() {
    let model = build(5, 32.0);
    let mut setup = rig();
    setup.linkage.rod_mm = 1.0;
    assert!(matches!(Train::new(&model, setup), Err(Error::UnreachableLinkage(_))));
    assert!(matches!(Train::new(&build(5, 32.4), rig()), Err(Error::ConflictingMesh(_))));
    let mut setup = rig();
    setup.phases_rad[1].0 = setup.phases_rad[2].0;
    assert!(matches!(Train::new(&model, setup), Err(Error::InvalidMotion)));
    let mut setup = rig();
    setup.open_mesh = Some(ID.mesh(999));
    assert!(matches!(Train::new(&model, setup), Err(Error::MissingMesh(_))));
    let mut input = loads(500);
    input.pulse.dt_s = f64::NAN;
    assert!(Train::new(&model, rig()).unwrap().simulate(input).is_err());
    let mut bad = profile(ID.part(12));
    bad.flank[2][1] = -9.0;
    assert!(Pair::new(&model, ID.mesh(70), [bad, profile(ID.part(20))]).is_err());
    assert!(pair(&model, 0).section(0, [f64::NAN,0.0]).is_err());
}

#[test]
fn archived_motion_survives_edits_without_becoming_new_evidence() {
    let source = build(5, 32.0);
    let train = Train::new(&source, rig()).unwrap();
    let take = train.simulate(loads(500)).unwrap();
    let bytes = serde_json::to_vec(&take).unwrap();
    let mut edited = source.clone();
    edited.apply(&take.revision, &[Edit::SetTeeth {part: ID.part(12), teeth: 14}]).unwrap();
    let mut saved: uzor_3d::motion::Take = serde_json::from_slice(&bytes).unwrap();
    saved.replay(&source).unwrap();
    assert_eq!(saved.replay(&edited), Err(Error::StaleRevision));
    saved.samples[1].angles_rad[0].1 += 1e-6;
    assert_eq!(saved.replay(&source), Err(Error::ReportMismatch));
    let mut unstable = loads(500);
    unstable.pulse.torque_nm = 1e6;
    assert!(matches!(train.simulate(unstable), Err(Error::UnresolvedStep(_))));
}

#[test]
fn odd_external_loop_is_locked_even_with_three_nominal_spacings() {
    let mut design = build(5, 32.0).revision().design.clone();
    design.occurrences.truncate(3);
    design.occurrences[2].center_mm = [-55.0, 25.0 + 495.0_f64.sqrt()];
    design.meshes.truncate(2);
    design.meshes.push(ExternalMesh {
        id: ID.mesh(90), driver: ID.occurrence(90), driven: ID.occurrence(70),
    });
    let model = Assembly::new(design, MODE).unwrap();
    assert!(model.report().conflicts.is_empty());
    let mut setup = rig();
    setup.phases_rad.truncate(3);
    assert!(matches!(Train::new(&model, setup), Err(Error::InconsistentLoop(_))));
}

#[test]
fn compare_tooth_widths_at_fixed_spacing() {
    let model = build(2, 32.0);
    let mut widths = Vec::new();
    let mut chosen = None;
    for percent in (70..=100).rev() {
        let factor = f64::from(percent) / 100.0;
        let profiles = [narrowed(ID.part(12),factor),narrowed(ID.part(20),factor)];
        let probe = Pair::new(&model,ID.mesh(70),profiles.clone()).unwrap();
        let mut counts = Vec::new();
        for offset in [-0.1_f64,0.0,0.1] {
            let trial = probe.sweep(Sweep {
                start_rad:[0.0, PHASE + offset.to_radians()], driver_travel_rad:TAU/12.0,
                intervals:600, threshold_mm2:1e-6,
            }).unwrap();
            counts.push(trial.above_threshold);
        }
        widths.push(json!({"factor":factor,"intersections":counts}));
        if chosen.is_none() && counts == [0,0,0] { chosen = Some((factor,profiles)); }
    }
    let (factor,profiles) = chosen.unwrap();
    assert_eq!(factor,TRIAL_WIDTH);
    let pair = Pair::new(&model,ID.mesh(70),profiles.clone()).unwrap();
    let mut responses = Vec::new();
    for us in [200,100,50,25] {
        for torque in [-0.003,0.003,0.0] {
            let mut pulse = loads(us).pulse;
            pulse.steps = 250000/us;
            pulse.torque_nm = torque;
            let response = pair.free_response(FreeDrive {
                start_rad:[0.0,PHASE], inertia_kg_m2:[1.44e-6,4e-6],
                damping_nm_s:[1e-5;2], pulse,
            }).unwrap();
            if torque != 0.0 {
                let [a,b] = response.final_delta_rad;
                assert!(a*torque > 0.0 && b*torque < 0.0 && b.abs() > 4.0, "{factor} {a} {b}");
                assert_eq!(response.response,Response::ImpulsesObserved);
            } else {
                assert_eq!(response.peak_abs_rad,[0.0;2]);
            }
            responses.push(response);
        }
    }
    let assembly = build(5,32.0);
    let train = Train::new(&assembly,rig()).unwrap();
    let mut checked = 0;
    for i in 0..4 {
        let p = if i % 2 == 0 { profiles.clone() } else { [profiles[1].clone(),profiles[0].clone()] };
        let pair = Pair::new(&assembly,ID.mesh(SHAFTS[i]),p).unwrap();
        for frame in 144..=258 {
            let t = ((frame as f64 - 161.0) / 95.0).clamp(0.0, 1.0);
            let pose = train.prescribed(frame,-14.0*t*t*(3.0-2.0*t)).unwrap();
            let angles = [pose.angles_rad[i].1,pose.angles_rad[i+1].1];
            assert!(pair.section(frame,angles).unwrap().area_mm2 <= 1e-6);
            checked += 1;
        }
    }
    export("widths.json",&json!({
        "method":"widest sampled angular width with no section above threshold at all three phases",
        "scope":"convex flanks only, prescribed path, no strength or manufacturing checks",
        "threshold_mm2":1e-6,"samples_per_pitch":601,"phase_offsets_deg":[-0.1,0.0,0.1],
        "widths":widths,"factor":factor,"profiles":profiles,"clear_roll_samples":checked,
        "free_pair":responses
    }));
}
