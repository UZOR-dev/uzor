mod support;

use serde_json::json;
use support::*;
use uzor_3d::rolling::{Drive, Frame, Push, RollingTake};
use uzor_3d::{Edit, Error};

fn travel(frames: &[Frame]) -> f64 {
    let a = frames.iter().map(|f| f.pose.links.rocker_rad.to_degrees());
    a.clone().fold(f64::NEG_INFINITY, f64::max) - a.fold(f64::INFINITY, f64::min)
}

fn delta(frames: &[Frame], i: usize) -> f64 {
    frames.last().unwrap().pose.angles_rad[i].1 - frames[0].pose.angles_rad[i].1
}

fn peaks(t: &RollingTake) -> f64 {
    t.meshes.iter().map(|m| m.peak_depth_mm).fold(0.0, f64::max)
}

fn short() -> Drive {
    let mut d = rolling(200);
    d.push.truncate(1);
    d
}

fn coast(d: &mut Drive, end: usize) {
    d.shafts[end].tyres.as_mut().unwrap().friction = 0.0;
}

#[test]
fn stops_and_reverses_under_ground_traction() {
    let model = build(5,32.0);
    let mut d = short();
    d.push.extend([
        Push { steps: 2000, end_m_s: 0.0 }, Push { steps: 1200, end_m_s: 0.0 },
        Push { steps: 3000, end_m_s: -0.135 },
    ]);
    let t = d.simulate(&model).unwrap();
    let turn = 124;
    assert!(t.frames[turn].speed_m_s.abs() < 1e-4);
    for (frames,sign) in [(&t.frames[..=turn],-1.0),(&t.frames[turn..],1.0)] {
        for i in 0..5 {
            let orientation = if i%2 == 0 { sign } else { -sign };
            assert!(delta(frames,i)*orientation > 0.6);
        }
        assert!(travel(frames) > 10.0);
        for i in 0..4 {
            assert!(frames.last().unwrap().cumulative_mesh_ns[i] > frames[0].cumulative_mesh_ns[i]);
        }
    }
    assert!(t.peak_closure_mm.unwrap() < 1e-10 && peaks(&t) < 0.003);
    assert!(t.peak_energy_excess_j < 1e-7);
}

#[test]
fn a_single_rolling_axle_drives_every_shaft_and_each_cut_stops_its_downstream_path() {
    let model = build(5,32.0);
    let mut report = vec![];
    for wheel in [0,4] {
        let mut d = short();
        coast(&mut d,4-wheel);
        if wheel == 4 { d.push[0].end_m_s *= -1.0; }
        for cut in [None, Some(0), Some(1), Some(2), Some(3)] {
            d.disconnected = cut.map(|i| ID.mesh(SHAFTS[i])).into_iter().collect();
            let t = d.clone().simulate(&model).unwrap();
            let connected = |i| cut.is_none_or(|j| (i <= j) == (wheel <= j));
            for i in 0..5 {
                let angle = delta(&t.frames,i).abs();
                if connected(i) { assert!(angle > 0.5); } else { assert!(angle < 1e-7); }
            }
            if connected(2) { assert!(travel(&t.frames) > 4.0); }
            else { assert!(travel(&t.frames) < 1e-6); }
            if let Some(i) = cut { assert_eq!(t.meshes[i].impulse_ns,0.0); }
            report.push(json!({"traction":SHAFTS[wheel],"cut":d.disconnected,
                "delta_rad":(0..5).map(|i| delta(&t.frames,i)).collect::<Vec<_>>(),
                "wing_travel_deg":travel(&t.frames),"contacts":t.meshes}));
        }
    }
    export("single-axle.json",&report);
}

#[test]
fn both_paths_and_linkage_are_causal() {
    let model = build(5,32.0);
    let mut report = vec![];
    for control in ["both","one_path","two_cuts","no_grip","no_push","no_rod","separated"] {
        let mut d = short();
        match control {
            "one_path" => d.disconnected.push(ID.mesh(75)),
            "two_cuts" => d.disconnected.extend([ID.mesh(75),ID.mesh(90)]),
            "no_grip" => { coast(&mut d,0); coast(&mut d,4); }
            "no_push" => d.force_limit_n = 0.0,
            "no_rod" => d.load = None,
            _ => {}
        }
        let far = build(5,37.0);
        let t = d.simulate(if control == "separated" { &far } else { &model }).unwrap();
        let swing = travel(&t.frames);
        let last = t.frames.last().unwrap();
        if matches!(control,"both"|"one_path") { assert!(swing > 4.0); }
        else { assert!(swing < 1e-6, "{control}: {swing}"); }
        if control == "no_push" {
            assert!(last.x_mm.abs() < 1e-6);
            assert_eq!(last.handle_work_j,0.0);
        } else {
            assert!(last.x_mm > 30.0);
        }
        if control == "no_rod" { assert!(delta(&t.frames,2) < -1.0); }
        if control == "no_grip" || control == "separated" {
            assert!(t.meshes.iter().all(|m| m.impulse_ns == 0.0));
        }
        report.push(json!({"control":control,"x_mm":last.x_mm,"wing_travel_deg":swing,
            "delta_rad":(0..5).map(|i| delta(&t.frames,i)).collect::<Vec<_>>(),
            "mesh":t.meshes,"axles":t.axles,"work_j":last.handle_work_j}));
    }
    export("controls.json",&report);
}

#[test]
fn braked_crank_stalls_after_impact_and_tyres_slide_with_bounded_traction() {
    let model = build(5,32.0);
    let mut d = short();
    d.load.as_mut().unwrap().crank_friction_nm = 0.015;
    for t in d.shafts.iter_mut().filter_map(|s| s.tyres.as_mut()) { t.friction = 0.005; }
    let time = d.dt_s*f64::from(d.push[0].steps);
    let t = d.simulate(&model).unwrap();
    for a in &t.axles {
        assert!(a.absolute_impulse_ns > 0.0 && a.absolute_impulse_ns <= time*a.normal_n*0.005+1e-12);
        assert!(a.absolute_slip_mm > 30.0);
    }
    assert!(t.meshes.iter().all(|m| m.impulse_ns > 0.0));
    assert!(t.frames.last().unwrap().x_mm > 30.0);
    export("stalled.json",&t);
    // The shafts take up backlash before transmitting the first impact.
    // A finite brake torque opposes motion but cannot erase that impact.
    assert!(travel(&t.frames) < 0.1);
    assert!(travel(&t.frames[10..]) < 1e-6);
    for f in &t.frames[10..] {
        assert!(f.omega_rad_s.iter().all(|w| w.abs() < 1e-6));
    }
}

#[test]
fn invalid_inputs_and_uncertified_motion_do_not_pass() {
    let mut model = build(5,32.0);
    let mut d = short();
    d.profiles = [12,20].map(|n| profile(ID.part(n))).to_vec();
    let err = d.simulate(&model).unwrap_err();
    assert!(matches!(err,Error::InitialInterference { .. }));
    export("original-profile.json",&err);
    for fail in 0..7 {
        let mut d = short();
        match fail {
            0 => d.shafts[0].tyres.as_mut().unwrap().weight_share = 0.1,
            1 => d.shafts[4].tyres.as_mut().unwrap().radius_mm = 26.0,
            2 => d.shafts[2].inertia_kg_m2 = f64::NAN,
            3 => d.shafts[0].tyres.as_mut().unwrap().friction = -1.0,
            4 => d.disconnected.push(ID.mesh(12345)),
            5 => d.load.as_mut().unwrap().rocker_pivot_kg_m2 = 1e-12,
            _ => d.record_every = 0,
        }
        assert!(d.simulate(&model).is_err());
    }
    let mut d = short();
    d.max_depth_mm = 1e-10;
    assert!(matches!(d.simulate(&model),Err(Error::ExcessPenetration { .. })));
    let mut d = short();
    d.push[0].steps = 650;
    let t = d.clone().simulate(&model).unwrap();
    d.shafts.reverse();
    d.profiles.reverse();
    assert_eq!(d.simulate(&model).unwrap(),t);
    let mut copy: RollingTake = serde_json::from_slice(&serde_json::to_vec(&t).unwrap()).unwrap();
    copy.replay(&model).unwrap();
    copy.frames[2].x_mm += 0.1;
    assert_eq!(copy.replay(&model),Err(Error::ReportMismatch));
    model.apply(&t.revision,&[Edit::SetTeeth { part: ID.part(12), teeth: 14 }]).unwrap();
    assert_eq!(t.replay(&model),Err(Error::StaleRevision));
}

#[test]
#[ignore = "eight-second refinement study including every tooth at 100, 50 and 25 microseconds"]
fn full_rolling_take() {
    let model = build(5,32.0);
    let mut previous: Option<RollingTake> = None;
    let mut report = vec![];
    for us in [100,50,25] {
        let t = rolling(us).simulate(&model).unwrap();
        let mut runs = vec![];
        assert_eq!(t.frames.len(),801);
        for (f,sign) in [(&t.frames[..=400],-1.0),(&t.frames[400..],1.0)] {
            let last = f.last().unwrap();
            let dx = last.x_mm - f[0].x_mm;
            assert!(dx * -sign > 400.0);
            assert!(last.speed_m_s.abs() < 1e-6);
            let impulses: Vec<_> = (0..4).map(|i| last.cumulative_mesh_ns[i]-f[0].cumulative_mesh_ns[i]).collect();
            assert!(impulses.iter().all(|&x| x > 0.4));
            assert!(delta(f,2)*sign > 16.0 && travel(f) > 47.3);
            // Backlash and flank geometry must be visible in the solution.
            let lag = f.iter().map(|s| (s.pose.angles_rad[1].1 - PHASE + 0.6*s.pose.angles_rad[0].1).abs())
                .fold(0.0,f64::max);
            assert!(lag > 0.01 && lag < 0.05);
            runs.push(json!({"dx_mm":dx,"wing_deg":travel(f),"mesh_impulses_ns":impulses,
                "peak_departure_from_ideal_rad":lag,
                "delta_rad":(0..5).map(|i| delta(f,i)).collect::<Vec<_>>() }));
        }
        assert!(peaks(&t) <= 1e-8 && t.peak_residual_m_s <= 1e-9);
        assert!(t.corrected_steps > 0);
        assert!(t.peak_energy_excess_j < 1e-8 && t.peak_closure_mm.unwrap() < 1e-10);
        assert!(t.axles.iter().all(|a| a.absolute_slip_mm > 0.0 && a.absolute_slip_mm < 1.0));
        let difference = previous.as_ref().map(|prev| {
            let pairs = t.frames.iter().zip(&prev.frames);
            let dx = pairs.clone().map(|(a,b)| (a.x_mm-b.x_mm).abs()).fold(0.0,f64::max);
            let dw = pairs.map(|(a,b)| (a.pose.links.rocker_rad-b.pose.links.rocker_rad).abs().to_degrees())
                .fold(0.0,f64::max);
            assert!(dx < 0.05 && dw < 0.1);
            json!({"peak_dx_mm":dx,"peak_wing_error_deg":dw})
        });
        let result = json!({"step_us":us,"runs":runs,"difference_to_coarser":difference,
            "end":t.frames.last(),"peak_closure_mm":t.peak_closure_mm,
            "peak_energy_excess_j":t.peak_energy_excess_j,"peak_depth_mm":peaks(&t),
            "peak_residual_m_s":t.peak_residual_m_s,"tyres":t.axles,"corrected_steps":t.corrected_steps,
            "prediction_depth_mm":t.meshes.iter().map(|m| m.predicted_depth_mm).fold(0.0,f64::max)});
        println!("{result}");
        report.push(result);
        export(&format!("roll-{us}.json"), &t);
        previous = Some(t);
    }
    export("convergence.json",&report);
}
