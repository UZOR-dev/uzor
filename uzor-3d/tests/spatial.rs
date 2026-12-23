#![cfg(feature = "spatial")]
#[allow(dead_code)]
mod support;
use support::*;
use uzor_3d::rolling::spatial::*;
use uzor_3d::Error;

#[cfg(feature="controls")]
#[path="../examples/workbench/bench.rs"]
mod bench;
#[cfg(feature="controls")]
#[path="support/live.rs"]
mod live;

fn carrier() -> Carrier {
    Carrier { centre_mm:[0.0,53.0,0.0], inertia_kg_m2:[0.00078,0.00105,0.00140],
        half_track_mm:23.0,tyre_stiffness_n_m:12000.0,tyre_damping_ns_m:30.0 }
}

fn surface() -> Surface {
    Surface { grip:0.7,rolling_resistance:0.012,flank_friction:0.08,hardness_mpa:110.0,
        wear_coefficient:1e-5,rocker_brake_nm:0.0,payload_kg:0.0 }
}

fn bands() -> Vec<ToothBand> {
    SHAFTS.into_iter().map(|n| ToothBand { shaft:ID.occurrence(n),z_mm:[30.475,37.525] }).collect()
}

fn cart() -> Vehicle { Vehicle::new(&build(5,32.0),rolling(250),carrier(),bands()).unwrap() }

#[test]
fn supports_react_to_weight_offset_and_lift() {
    let mut cart = cart();
    let m = surface();
    let s = cart.advance(1200,Wrench::default(),m).unwrap();
    for w in &s.wheels { assert!((w.normal_n-0.34*9.81/4.0).abs()<0.001); }
    assert!(s.position_mm[0].abs()<1e-6);
    let at = Wrench { force_n:[0.0,-0.6,0.0],at_mm:[40.0,80.0,20.0],..Default::default() };
    let s = cart.advance(1100,at,m).unwrap();
    assert!(s.wheels[3].normal_n>s.wheels[2].normal_n);
    assert!(s.wheels[2].normal_n>s.wheels[0].normal_n);
    assert!(s.orientation_xyzw[0].abs()>1e-5 && s.orientation_xyzw[2].abs()>1e-5);
    let s = cart.advance(100,Wrench { force_n:[0.0,4.0,0.0], at_mm:carrier().centre_mm,
        ..Default::default() },m).unwrap();
    assert!(s.wheels.iter().all(|w| w.normal_n==0.0));
    assert!(s.velocity_m_s[1]>0.0);
    // Keep the wheels airborne during the torque pulse. Static friction
    // can arrest a small yaw rate as soon as the tyres touch down.
    let s = cart.advance(20,Wrench { force_n:[0.0,4.0,0.0], at_mm:carrier().centre_mm,
        torque_nm:[0.0,0.02,0.0] },m).unwrap();
    assert!((s.omega_rad_s[1]-0.02*0.005/0.00105).abs()<0.001);
}

fn travel(cart:&mut Vehicle,m:Surface,sign:f64) -> (f64,f64) {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for _ in 0..200 {
        let f = (22.0*(sign*0.135-cart.sample().velocity_m_s[0])).clamp(-0.75,0.75);
        let s = cart.advance(40,Wrench { force_n:[f,0.0,0.0],at_mm:carrier().centre_mm,
            ..Default::default() },m).unwrap();
        let angle = s.pose.links.rocker_rad.to_degrees();
        high = high.max(angle);
        low = low.min(angle);
        for patch in &s.wheels {
            assert!(patch.traction_n[0].hypot(patch.traction_n[1])<=m.grip*patch.normal_n+1e-10);
        }
    }
    let s = cart.sample();
    println!("x {:.3} swing {:.3} work {:.6} bearing {:.6} slip {:.6} rolling {:.6} brake {:.6} residual {:.7} peak depth {:.8} wear {:.9}",
        s.position_mm[0],high-low,s.input_j,s.bearing_j,s.slip_j,s.rolling_j,s.brake_j,s.peak_contact_update_m_s,
        s.gears.iter().map(|g|g.max_depth_mm).fold(0.0,f64::max),wear(s));
    (s.position_mm[0],high-low)
}

fn wear(s:&Snapshot) -> f64 { s.gears.iter().map(|g|g.wear_mm3).sum() }

#[test]
fn rolling_reverses_via_flanks_and_stops_when_decoupled() {
    let mut vehicle = cart();
    let m = surface();
    let (x,travel_deg) = travel(&mut vehicle,m,1.0);
    assert!(x>200.0 && travel_deg>46.0);
    let first = vehicle.sample().clone();
    assert!(first.gears.iter().all(|g| g.impulse_ns>0.0 && g.friction_j>0.0 && g.wear_mm3>0.0));
    assert!(first.slip_j>0.0 && first.rolling_j>0.0 && first.bearing_j>0.0);
    let (end,angle) = travel(&mut vehicle,m,-1.0);
    assert!(x-end>190.0 && angle>46.0);
    let last = vehicle.sample();
    for (i,(a,b)) in first.pose.angles_rad.iter().zip(&last.pose.angles_rad).enumerate() {
        let dir = if i%2==0 { -1.0 } else { 1.0 };
        assert!(dir*a.1>4.0 && dir*(a.1-b.1)>4.0);
    }
    export("spatial-roundtrip.json",&[&first,last]);
    let mut d = rolling(250);
    d.disconnected = vec![ID.mesh(75),ID.mesh(90)];
    let mut separated = Vehicle::new(&build(5,32.0),d,carrier(),bands()).unwrap();
    let (x,angle) = travel(&mut separated,m,1.0);
    assert!(x>200.0 && angle<1e-5);
    let (x,angle) = travel(&mut cart(),Surface{grip:0.0,..m},1.0);
    assert!(x>200.0 && angle<1e-5);
}

#[test]
fn loads_dissipation_and_wear_follow_the_inputs() {
    let mut vehicle = cart();
    let m = surface();
    travel(&mut vehicle,m,1.0);
    let first = vehicle.sample().clone();
    for material in [m,Surface { hardness_mpa:220.0,..m },Surface { flank_friction:0.0,..m },
        Surface { rocker_brake_nm:0.008,..m },Surface { payload_kg:0.25,..m }] {
        vehicle.reset().unwrap();
        travel(&mut vehicle,material,1.0);
        let s = vehicle.sample();
        if material.hardness_mpa>110.0 {
            assert_eq!(wear(s)*2.0,wear(&first));
        } else if material.flank_friction==0.0 {
            assert!(s.gears.iter().all(|g| g.friction_j==0.0));
        } else if material.rocker_brake_nm>0.0 {
            assert!(s.brake_j>0.0 && s.input_j>first.input_j);
        } else if material.payload_kg>0.0 {
            assert!(s.rolling_j>first.rolling_j && s.input_j>first.input_j);
        } else { assert_eq!(s,&first); }
    }
}

#[test]
fn finite_axial_overlap_carries_a_line_load_and_a_gap_breaks_the_drive() {
    let mut z=bands();
    z[2].z_mm=[36.525,43.575];
    z.reverse();
    let model=build(5,32.0);
    let mut v=Vehicle::new(&model,rolling(250),carrier(),z.clone()).unwrap();
    // At backlash crossings neither flank has to carry load on a particular
    // step. Integrate every active line and compare both impulse totals.
    let mut impulses=[0.0;2];
    let dt=v.dt();
    for _ in 0..600 {
        let s=v.advance(1,Wrench { force_n:[0.5,0.0,0.0],at_mm:carrier().centre_mm,
            ..Default::default() },surface()).unwrap();
        for (i,g) in s.gears[1..3].iter().enumerate() {
            assert_eq!(g.overlap_mm,1.0);
            assert_eq!(g.midplane_mm,37.025);
            for c in &g.active {
                assert_eq!(c.normal_n,c.line_load_n_mm);
                assert_eq!(c.point_mm[2],g.midplane_mm);
                let [x,y,_]=c.force_on_second_n;
                assert!(x.hypot(y)<=c.normal_n*1.0_f64.hypot(surface().flank_friction)+1e-10);
                impulses[i]+=c.normal_n*dt;
            }
        }
    }
    for (i,g) in v.sample().gears[1..3].iter().enumerate() {
        assert!(impulses[i]>0.0 && (impulses[i]-g.impulse_ns).abs()<1e-12);
    }
    z[2].z_mm=[37.53,44.58];
    let mut v=Vehicle::new(&model,rolling(250),carrier(),z.clone()).unwrap();
    let (x,swing)=travel(&mut v,surface(),1.0);
    assert!(x>200.0 && swing<1e-5);
    assert!(v.sample().gears[1..3].iter().all(|f| f.overlap_mm==0.0 && f.impulse_ns==0.0));
    z[1]=z[2];
    assert!(Vehicle::new(&model,rolling(250),carrier(),z).is_err());
}

#[test]
fn step_refinement_and_extreme_controls() {
    let mut results=Vec::new();
    for us in [250,125,50] {
        let mut v=Vehicle::new(&build(5,32.0),rolling(us),carrier(),bands()).unwrap();
        for _ in 0..200 {
            let f=(22.0*(0.135-v.sample().velocity_m_s[0])).clamp(-0.75,0.75);
            v.advance(5000/us,Wrench { force_n:[f,0.0,0.0],at_mm:carrier().centre_mm,
                ..Default::default() },surface()).unwrap();
        }
        let s=v.sample();
        println!("dt {us} us x {:.6} mm input {:.7} J peak depth {:.8} mm",
            s.position_mm[0],s.input_j,s.gears.iter().map(|g|g.max_depth_mm).fold(0.0,f64::max));
        results.push(s.clone());
    }
    assert!((results[0].position_mm[0]-results[2].position_mm[0]).abs()<1.0);
    assert!((results[0].input_j/results[2].input_j-1.0).abs()<0.05);
    export("refinement.json",&results);
    let mut v=cart();
    for brake in [0.0,0.025] {
        for grip in [1.2,0.02] {
            let m=Surface { grip,rocker_brake_nm:brake,flank_friction:0.4,
                rolling_resistance:0.08,payload_kg:0.4,..surface() };
            for f in [0.75,-0.75] {
                let s=v.advance(1000,Wrench{force_n:[f,-1.5,0.0],at_mm:carrier().centre_mm,
                    torque_nm:[0.0195,0.0,-0.048]},m).unwrap();
                assert!(s.position_mm.into_iter().all(f64::is_finite));
                assert!(s.gears.iter().all(|g| g.max_depth_mm<0.025));
            }
        }
    }
}

#[test]
fn rejects_bad_inputs_and_rolls_back_bad_batches() {
    let mut v = cart();
    let s = v.sample().clone();
    for m in [Surface{grip:-1.0,..surface()},Surface{hardness_mpa:0.0,..surface()},
        Surface{payload_kg:f64::NAN,..surface()}] {
        assert_eq!(v.advance(2,Wrench::default(),m),Err(Error::InvalidExperiment));
    }
    assert!(v.advance(20,Wrench{force_n:[0.0,5000.0,0.0],..Default::default()},surface()).is_err());
    assert_eq!(v.sample(),&s);
}
