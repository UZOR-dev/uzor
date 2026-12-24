//! Engineering fixture at the exported scale. No product defaults.
#![allow(dead_code)]

use std::f64::consts::PI;
use uzor_3d::contact::Profile;
use uzor_3d::motion::{Branch, Linkage, Loads, Pulse, Rig};
use uzor_3d::*;

pub const ID: AssemblyId = AssemblyId(21);
pub const SHAFTS: [u32; 5] = [70, 75, 90, 94, 109];
pub const PHASE: f64 = PI / 20.0;
pub const TRIAL_WIDTH: f64 = 0.91;
pub const MODE: CheckMode = CheckMode::NominalGeometryAndIdealKinematics;

pub fn build(count: usize, spacing: f64) -> Assembly {
    let parts = [12, 20].iter().map(|&teeth| SpurGear {
        id: ID.part(teeth), teeth, module_mm: 2.0,
    }).collect();
    let occurrences = SHAFTS[..count].iter().enumerate().map(|(i, &id)| Occurrence {
        id: ID.occurrence(id), part: ID.part(if i % 2 == 0 { 12 } else { 20 }),
        center_mm: [(i as f64 - 2.0) * spacing, 25.0],
    }).collect();
    let meshes = SHAFTS[..count].windows(2).map(|pair| ExternalMesh {
        id: ID.mesh(pair[0]), driver: ID.occurrence(pair[0]), driven: ID.occurrence(pair[1]),
    }).collect();
    Assembly::new(Design { assembly: ID, units: Units::mm_rad(), parts, occurrences, meshes }, MODE).unwrap()
}

pub fn profile(part: PartId) -> Profile {
    // Section between bevels. The separate root valley is omitted, as in
    // the six-point contact probe. Pitch, offsets and phases are independent.
    Profile { part, flank: vec![
        [-0.34, -2.35], [-0.24, 0.30], [-0.135, 1.90],
        [0.135, 1.90], [0.24, 0.30], [0.34, -2.35],
    ] }
}

pub fn rig() -> Rig {
    Rig {
        driver: ID.occurrence(70),
        phases_rad: SHAFTS.iter().enumerate().map(|(i, &id)| {
            (ID.occurrence(id), if i % 2 == 0 { 0.0 } else { PHASE })
        }).collect(),
        open_mesh: None, pin_connected: true,
        linkage: Linkage {
            crank: ID.occurrence(90), radius_mm: 7.0, rod_mm: 52.5,
            pivot_mm: [16.0, 76.0], arm_mm: 17.5, branch: Branch::Clockwise,
        },
    }
}

pub fn loads(us: u32) -> Loads {
    Loads {
        disk_kg: 0.020, rod_kg: 0.005, rocker_kg: 0.010, damping_nm_s: 1e-5,
        pulse: Pulse {
            dt_s: us as f64 * 1e-6, steps: 1_000_000 / us,
            active_steps: 80_000 / us, torque_nm: -0.003,
        },
        record_every: 10000 / us,
    }
}

pub fn export(name: &str, data: &impl serde::Serialize) {
    if let Some(dir) = std::env::var_os("UZOR_3D_EVIDENCE") {
        let path = std::path::PathBuf::from(dir).join(name);
        std::fs::write(path, serde_json::to_vec_pretty(data).unwrap()).unwrap();
    }
}

pub fn narrowed(part: PartId, fraction: f64) -> Profile {
    let mut profile = profile(part);
    for v in &mut profile.flank { v[0] *= fraction; }
    profile
}

pub fn rolling(us: u32) -> rolling::Drive {
    use rolling::*;
    // The exported tyre has radius 25 mm. Two tyres on each rigid axle share
    // a slip velocity. Mass assumptions are independent of visual materials.
    let shafts = rig().phases_rad.into_iter().enumerate().map(|(i,(id,phase_rad))| {
        let wheels = i == 0 || i == 4;
        let r: f64 = if i % 2 == 0 { 0.012 } else { 0.020 };
        let wheels_j = if wheels { 2.0 * 0.015 * 0.018_f64.powi(2) } else { 0.0 };
        Shaft {
            id, phase_rad, inertia_kg_m2: 0.5 * 0.020 * r*r + wheels_j, damping_nm_s: 1e-5,
            tyres: wheels.then_some(Tyres {
                radius_mm: 25.0, weight_share: 0.5, friction: 0.7, traction_ns_m: 800.0,
            }),
        }
    }).collect();
    let segment = |ms: u32, end_m_s| Push { steps: ms*1000/us, end_m_s };
    Drive {
        shafts, profiles: [12,20].map(|n| narrowed(ID.part(n),TRIAL_WIDTH)).to_vec(),
        disconnected: vec![], linkage: rig().linkage,
        load: Some(LinkLoad {
            rod_kg: 0.005, rocker_kg: 0.010,
            // Uniform volume integration on Wing 114 and its twin Wing 123.
            rocker_com_mm: [-48.4563,18.3607], rocker_pivot_kg_m2: 0.010 * 0.0608714_f64.powi(2),
            hinge_damping_nm_s: 1e-5, crank_friction_nm: 0.0028,
        }),
        total_kg: 0.34, gravity_m_s2: 9.81, handle_ns_m: 42.0, force_limit_n: 1.65,
        push: vec![
            segment(600,0.135),segment(2500,0.135),segment(600,0.0),segment(300,0.0),
            segment(600,-0.135),segment(2500,-0.135),segment(600,0.0),segment(300,0.0),
        ],
        dt_s: us as f64 * 1e-6, record_every: 10000/us, max_depth_mm: 0.025,
    }
}
