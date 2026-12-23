//! Horizontal carriage on a flat floor. Each shaft, including each wheel
//! axle, has an independent angular velocity. A bounded horizontal force
//! pushes the carriage. The floor acts through slip-dependent traction at
//! the tyres, capped by Coulomb friction. Rotors exchange unilateral normal
//! impulses at the actual convex flank sections, without gear equalities.
//!
//! The rigid pin constraints eliminate the rod and rocker coordinates. The
//! moving mass matrix retains their horizontal coupling to the carriage,
//! gravity, and rotational inertia. Static axle load shares assume level
//! support with no pitch, lift or lateral motion. Units inside the step are SI.

use crate::contact::{Pair, Profile};
use crate::motion::{LinkPose, Linkage, Pose};
use crate::{Assembly, Error, MeshId, OccurrenceId, Revision};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[cfg(feature = "spatial")]
pub mod spatial;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tyres {
    /// Coaxial tyres share one slip velocity. Their normal loads add.
    pub radius_mm: f64,
    pub weight_share: f64,
    pub friction: f64,
    /// Slope of tyre traction versus slip speed below the Coulomb limit.
    pub traction_ns_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shaft {
    pub id: OccurrenceId,
    pub phase_rad: f64,
    /// Includes any rigidly attached wheels, excludes the moving linkage.
    pub inertia_kg_m2: f64,
    pub damping_nm_s: f64,
    pub tyres: Option<Tyres>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkLoad {
    pub rod_kg: f64,
    /// Combined mass and pivot inertia of everything fixed to the rocker.
    pub rocker_kg: f64,
    pub rocker_com_mm: [f64; 2],
    pub rocker_pivot_kg_m2: f64,
    pub hinge_damping_nm_s: f64,
    pub crank_friction_nm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Push {
    pub steps: u32,
    /// The handle ramps linearly from the preceding handle speed (initially
    /// zero). Actual carriage velocity follows from the equations of motion.
    pub end_m_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drive {
    pub shafts: Vec<Shaft>,
    pub profiles: Vec<Profile>,
    /// Removed contact interfaces, for isolation tests.
    pub disconnected: Vec<MeshId>,
    pub linkage: Linkage,
    /// None removes the rod and parks the unloaded rocker at its rest pose.
    pub load: Option<LinkLoad>,
    pub total_kg: f64,
    pub gravity_m_s2: f64,
    pub handle_ns_m: f64,
    pub force_limit_n: f64,
    pub push: Vec<Push>,
    pub dt_s: f64,
    pub record_every: u32,
    /// Abort when even a provisional step exceeds this penetration.
    pub max_depth_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeshTrace {
    pub mesh: MeshId,
    pub first_step: Option<u32>,
    pub active_steps: u32,
    pub peak_step: u32,
    pub peak_teeth: Option<[u32; 2]>,
    pub peak_impulse_ns: f64,
    pub impulse_ns: f64,
    /// Largest overlap on a provisional step before re-solving contact.
    pub predicted_depth_mm: f64,
    /// Largest overlap in accepted positions, including unrecorded steps.
    pub peak_depth_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AxleTrace {
    pub shaft: OccurrenceId,
    pub normal_n: f64,
    pub absolute_impulse_ns: f64,
    pub absolute_slip_mm: f64,
    pub peak_slip_m_s: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub pose: Pose,
    pub x_mm: f64,
    pub speed_m_s: f64,
    /// Shaft order and mesh order are canonical, by ID.
    pub omega_rad_s: Vec<f64>,
    pub cumulative_mesh_ns: Vec<f64>,
    pub kinetic_j: f64,
    pub potential_change_j: f64,
    pub handle_work_j: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RollingTake {
    pub revision: Revision,
    pub drive: Drive,
    pub solver: String,
    pub scope: String,
    pub meshes: Vec<MeshTrace>,
    pub axles: Vec<AxleTrace>,
    pub peak_residual_m_s: f64,
    pub corrected_steps: u32,
    pub peak_closure_mm: Option<f64>,
    pub peak_force_n: f64,
    /// Positive part of kinetic plus potential change minus applied work.
    /// This bounds spurious energy creation from rest, not local losses.
    pub peak_energy_excess_j: f64,
    pub frames: Vec<Frame>,
}

impl RollingTake {
    pub fn replay(&self, active: &Assembly) -> Result<(), Error> {
        if active.revision() != &self.revision { return Err(Error::StaleRevision); }
        if self.drive.clone().simulate(active)? != *self { return Err(Error::ReportMismatch); }
        Ok(())
    }
}

fn positive(v: f64) -> bool { v.is_normal() && v > 0.0 }
fn nonnegative(v: f64) -> bool { v.is_finite() && v >= 0.0 }
fn squared(p: [f64; 2]) -> f64 { p[0]*p[0] + p[1]*p[1] }

struct Interface<'a> {
    pair: Pair<'a>,
    slots: [usize; 2],
    enabled: bool,
}

impl Drive {
    fn validate(&mut self, model: &Assembly) -> Result<u32, Error> {
        let design = &model.revision().design;
        self.shafts.sort_by_key(|s| s.id);
        self.profiles.sort_by_key(|p| p.part);
        self.disconnected.sort();
        let link = self.linkage;
        model.axis(link.crank)?;
        let steps = self.push.iter().try_fold(0_u32, |n, p| n.checked_add(p.steps))
            .ok_or(Error::InvalidExperiment)?;
        if self.push.iter().any(|p| p.steps == 0 || !p.end_m_s.is_finite())
            || !(1..=1_000_000).contains(&steps) || self.record_every == 0
            || self.shafts.len() != design.occurrences.len()
            || self.profiles.len() != design.parts.len()
            || (steps / self.record_every + 2) as usize > 2_000_000 / self.shafts.len()
            || ![self.dt_s, self.max_depth_mm, self.total_kg, self.gravity_m_s2,
                link.arm_mm, link.radius_mm, link.rod_mm].into_iter().all(positive)
            || !link.pivot_mm.into_iter().all(f64::is_finite)
            || !nonnegative(self.handle_ns_m) || !nonnegative(self.force_limit_n) {
            return Err(Error::InvalidExperiment);
        }
        let mut shares = 0.0;
        for (s, axis) in self.shafts.iter().zip(&design.occurrences) {
            if s.id != axis.id || !s.phase_rad.is_finite() || !positive(s.inertia_kg_m2)
                || !nonnegative(s.damping_nm_s) {
                return Err(Error::InvalidExperiment);
            }
            if let Some(t) = s.tyres {
                if !positive(t.radius_mm) || !positive(t.weight_share) || !nonnegative(t.friction)
                    || !positive(t.traction_ns_m) || (axis.center_mm[1] - t.radius_mm).abs() > 1e-8 {
                    return Err(Error::InvalidExperiment);
                }
                shares += t.weight_share;
            }
        }
        if (shares - 1.0).abs() > 1e-12 { return Err(Error::InvalidExperiment); }
        if let Some(l) = self.load {
            if !positive(l.rod_kg) || !positive(l.rocker_kg)
                || l.rocker_kg + l.rod_kg >= self.total_kg
                || !positive(l.rocker_pivot_kg_m2) || !l.rocker_com_mm.into_iter().all(f64::is_finite)
                || l.rocker_pivot_kg_m2 <= l.rocker_kg * squared(l.rocker_com_mm) * 1e-6
                || !nonnegative(l.hinge_damping_nm_s) || !nonnegative(l.crank_friction_nm) {
                return Err(Error::InvalidExperiment);
            }
        }
        for (p, gear) in self.profiles.iter().zip(&design.parts) { p.tooth(gear)?; }
        for &mesh in &self.disconnected { model.mesh(mesh)?; }
        if self.disconnected.windows(2).any(|p| p[0] == p[1]) { return Err(Error::InvalidExperiment); }
        let mut seen = BTreeSet::new();
        for m in &design.meshes {
            if !seen.insert((m.driver.min(m.driven), m.driver.max(m.driven))) {
                return Err(Error::DuplicateMesh(m.id));
            }
        }
        Ok(steps)
    }

    fn slot(&self, id: OccurrenceId) -> usize {
        // Slot zero carries translation. IDs were checked against this model.
        1 + self.shafts.binary_search_by_key(&id, |s| s.id).unwrap()
    }

    fn interfaces<'a>(&self, model: &'a Assembly) -> Result<Vec<Interface<'a>>, Error> {
        let profile = |id| {
            let part = model.axis(id)?.0.part;
            let index = self.profiles.binary_search_by_key(&part, |p| p.part)
                .map_err(|_| Error::InvalidProfile(part))?;
            Ok::<_, Error>(self.profiles[index].clone())
        };
        model.revision().design.meshes.iter().map(|m| Ok(Interface {
            pair: Pair::new(model, m.id, [profile(m.driver)?, profile(m.driven)?])?,
            slots: [self.slot(m.driver), self.slot(m.driven)],
            enabled: self.disconnected.binary_search(&m.id).is_err(),
        })).collect()
    }
}

// K = (M v² + 2 H v ω + J ω²)/2 for the chassis and crank block.
// H includes both translating centres of mass. All other shafts are diagonal.
#[derive(Clone, Copy)]
struct Terms {
    pose: LinkPose,
    h: f64,
    j: f64,
    b: f64,
    potential: f64,
    gravity_torque: f64,
}

struct Link<'a> {
    drive: &'a Drive,
    crank: usize,
    origin: [f64; 2],
    rest: LinkPose,
}

impl Link<'_> {
    fn terms(&self, angle: f64) -> Result<Terms, Error> {
        let link = self.drive.linkage;
        let s = self.drive.shafts[self.crank - 1];
        let mut t = Terms {
            pose: self.rest, h: 0.0, j: s.inertia_kg_m2, b: s.damping_nm_s,
            potential: 0.0, gravity_torque: 0.0,
        };
        let Some(l) = self.drive.load else {
            t.pose.closure_error_mm = None;
            let (sin, cos) = angle.sin_cos();
            t.pose.crank_pin_mm = [self.origin[0]+link.radius_mm*cos, self.origin[1]+link.radius_mm*sin];
            return Ok(t);
        };
        let p = link.solve(self.origin, angle)?;
        let r = link.rates(self.origin, p, 1.0);
        let (sin, cos) = p.rocker_rad.sin_cos();
        let [x, y] = l.rocker_com_mm;
        let rx = (x*cos - y*sin) * 0.001;
        let ry = (x*sin + y*cos) * 0.001;
        let rod_y = (p.crank_pin_mm[1] + p.rocker_pin_mm[1]) * 0.0005;
        t.pose = p;
        t.h = l.rod_kg * r.centre[0] - l.rocker_kg * ry * r.rocker;
        t.j += l.rod_kg * (squared(r.centre) + (link.rod_mm * 0.001 * r.rod).powi(2) / 12.0)
            + l.rocker_pivot_kg_m2 * r.rocker.powi(2);
        t.b += l.hinge_damping_nm_s * ((r.rod - 1.0).powi(2)
            + (r.rod - r.rocker).powi(2) + r.rocker.powi(2));
        t.potential = self.drive.gravity_m_s2 * (l.rod_kg * rod_y + l.rocker_kg * ry);
        t.gravity_torque = -self.drive.gravity_m_s2
            * (l.rod_kg * r.centre[1] + l.rocker_kg * rx * r.rocker);
        if ![t.h,t.j,t.b,t.potential,t.gravity_torque].into_iter().all(f64::is_finite) {
            return Err(Error::InvalidMotion);
        }
        Ok(t)
    }
}

// Inverse of M + dt B. Only the translation / crank block is coupled.
struct Inverse {
    diag: Vec<f64>,
    crank: usize,
    cross: f64,
}

impl Inverse {
    fn free_step(&mut self, link: &Link, t: Terms, angle: f64, v: &mut [f64], f: f64) -> Result<(), Error> {
        let d = link.drive;
        let dt = d.dt_s;
        let k = self.crank;
        let eff_j = t.j + dt*t.b;
        let det = d.total_kg * eff_j - t.h*t.h;
        if !positive(det) { return Err(Error::InvalidMotion); }
        self.diag[0] = eff_j / det;
        self.diag[k] = d.total_kg / det;
        self.cross = -t.h / det;

        // Lagrange bias terms H'(q) ω² and J'(q) ω² / 2.
        let eps = 1e-5;
        let hi = link.terms(angle + eps)?;
        let lo = link.terms(angle - eps)?;
        let w = v[k];
        let slope = w*w / (2.0*eps);
        let x = dt * (f - slope*(hi.h - lo.h));
        let y = dt * (t.gravity_torque - 0.5*slope*(hi.j - lo.j) - t.b*w);
        v[0] += self.diag[0]*x + self.cross*y;
        v[k] += self.diag[k]*y + self.cross*x;
        for (i,s) in d.shafts.iter().enumerate() {
            if i+1 != k { v[i+1] *= s.inertia_kg_m2 * self.diag[i+1]; }
        }
        Ok(())
    }

    fn apply(&self, v: &mut [f64], slot: usize, delta: f64) {
        v[slot] += self.diag[slot] * delta;
        if slot == 0 { v[self.crank] += self.cross * delta; }
        if slot == self.crank { v[0] += self.cross * delta; }
    }
}

enum Kind {
    Ground(usize),
    Bearing,
    Tooth(usize, [u32; 2]),
}

// One row in the coupled velocity solve. A tyre has Jv = v + Rω and a
// symmetric Coulomb bound. A tooth has Jv + gap/dt >= 0 and λ >= 0.
// The endpoint correction re-linearizes the actual gap at the trial pose.
struct Row {
    kind: Kind,
    slots: [usize; 2],
    j: [f64; 2],
    bias: f64,
    bounds: [f64; 2],
    inverse_mass: f64,
    softness: f64,
    impulse: f64,
}

impl Row {
    fn new(kind: Kind, slots: [usize;2], j: [f64;2], bias: f64, bounds: [f64;2], m: &Inverse) -> Self {
        let [a,b] = slots;
        let cross = if (a == 0 && b == m.crank) || (b == 0 && a == m.crank) { m.cross } else { 0.0 };
        let inverse_mass = j[0]*j[0]*m.diag[a] + j[1]*j[1]*m.diag[b] + 2.0*j[0]*j[1]*cross;
        Self { kind, slots, j, bias, bounds, inverse_mass, softness: 0.0, impulse: 0.0 }
    }

    fn speed(&self, v: &[f64]) -> f64 {
        self.j[0]*v[self.slots[0]] + self.j[1]*v[self.slots[1]]
    }

    fn update(&self, v: &[f64]) -> f64 {
        (self.impulse - (self.speed(v) + self.bias + self.softness*self.impulse)
            / (self.inverse_mass + self.softness))
            .clamp(self.bounds[0], self.bounds[1])
    }
}

// Two tooth pairs can carry load simultaneously during a handoff. Their
// normals can be almost parallel, making scalar sweeps converge slowly.
// Solve the current free rows together and stop at the first impulse bound.
// Singular blocks fall back to projected sweeps with the residual test intact.
fn block_step(rows: &mut [Row], m: &Inverse, v: &mut [f64]) {
    let active: Vec<_> = (0..rows.len()).filter(|&i| {
        let r = &rows[i];
        r.bounds[0] < r.impulse && r.impulse < r.bounds[1]
    }).collect();
    let n = active.len();
    if !(2..=32).contains(&n) { return; }
    let mut system = vec![vec![0.0; n+1]; n];
    let mut unit = vec![0.0; v.len()];
    for (j,&idx) in active.iter().enumerate() {
        let r = &rows[idx];
        unit.fill(0.0);
        for k in 0..2 { m.apply(&mut unit,r.slots[k],r.j[k]); }
        for (i,&id) in active.iter().enumerate() { system[i][j] = rows[id].speed(&unit); }
        system[j][j] += r.softness;
        system[j][n] = -(r.speed(v)+r.bias+r.softness*r.impulse);
    }
    // Positive definite free block. Guard pivots relative to the diagonal.
    for j in 0..n {
        let pivot = system[j][j];
        if pivot <= rows[active[j]].inverse_mass*1e-12 { return; }
        for k in j..=n { system[j][k] /= pivot; }
        for i in 0..n {
            if i == j { continue; }
            let factor = system[i][j];
            for k in j..=n { system[i][k] -= factor*system[j][k]; }
        }
    }
    let mut alpha = 1.0_f64;
    for (i,&idx) in active.iter().enumerate() {
        let r = &rows[idx];
        let delta = system[i][n];
        if !delta.is_finite() { return; }
        if delta > 0.0 { alpha = alpha.min((r.bounds[1]-r.impulse)/delta); }
        if delta < 0.0 { alpha = alpha.min((r.bounds[0]-r.impulse)/delta); }
    }
    for (i,&idx) in active.iter().enumerate() {
        let r = &mut rows[idx];
        let next = (r.impulse+alpha*system[i][n]).clamp(r.bounds[0],r.bounds[1]);
        for j in 0..2 { m.apply(v,r.slots[j],r.j[j]*(next-r.impulse)); }
        r.impulse = next;
    }
}

fn project(rows: &mut [Row], m: &Inverse, v: &mut [f64], step: u32) -> Result<f64, Error> {
    let mut residual = 0.0_f64;
    for sweep in 0..2048 {
        if sweep % 16 == 6 { block_step(rows,m,v); }
        for row in rows.iter_mut() {
            let next = row.update(v);
            let delta = next - row.impulse;
            if delta != 0.0 {
                for i in 0..2 { m.apply(v, row.slots[i], row.j[i]*delta); }
                row.impulse = next;
            }
        }
        // Check the projected gradient again *after* every other constraint
        // has acted. A saturated friction impulse may legitimately leave slip.
        residual = 0.0;
        for row in rows.iter() {
            let miss = (row.update(v) - row.impulse).abs() * (row.inverse_mass + row.softness);
            if !miss.is_finite() { return Err(Error::UnresolvedStep(step)); }
            residual = residual.max(miss);
        }
        if residual <= 1e-9 { return Ok(residual); }
    }
    Err(Error::ContactNotConverged { step, residual })
}

impl RollingTake {
    // At a change of active face, advancing with the old moment arms can
    // still put the tip inside the neighbour. Re-linearize the signed gap
    // at q + dt v* and solve J_new (v - v*) + gap_new / dt >= 0. Remove
    // the old row's impulse first. Keep other rows warm, including tyre
    // traction. No angle or mesh is nudged after the solve.
    fn advance_contacts(
        &mut self, step: u32, pairs: &[Interface], rows: &mut [Row],
        inv: &Inverse, q: &[f64], v: &mut [f64],
    ) -> Result<(), Error> {
        let dt = self.drive.dt_s;
        for iteration in 0..12 {
            let residual = project(rows,inv,v,step)?;
            let mut replace = Vec::new();
            for (i,pair) in pairs.iter().enumerate() {
                if !pair.enabled { continue; }
                let [a,b] = pair.slots;
                let trial = [q[a]+dt*v[a],q[b]+dt*v[b]];
                pair.pair.constraints(trial, |c| {
                    if c.gap_mm < -1e-8 {
                        replace.push((i,c));
                    }
                });
            }
            if replace.is_empty() {
                self.peak_residual_m_s = self.peak_residual_m_s.max(residual);
                self.corrected_steps += u32::from(iteration > 0);
                return Ok(());
            }
            let predicted = v.to_vec();
            for (i,c) in replace {
                let m = &mut self.meshes[i];
                m.predicted_depth_mm = m.predicted_depth_mm.max(-c.gap_mm);
                if -c.gap_mm > self.drive.max_depth_mm {
                    return Err(Error::ExcessPenetration {
                        step, mesh: m.mesh, teeth: c.teeth, depth_mm: -c.gap_mm,
                    });
                }
                let r = rows.iter_mut().find(|r| matches!(r.kind,
                    Kind::Tooth(k,t) if k == i && t == c.teeth)).ok_or(Error::UnresolvedStep(step))?;
                for j in 0..2 { inv.apply(v,r.slots[j],-r.j[j]*r.impulse); }
                *r = Row::new(Kind::Tooth(i,c.teeth),r.slots,c.jacobian_m,
                    c.gap_mm*0.001/dt,[0.0,f64::INFINITY],inv);
                r.bias -= r.speed(&predicted);
            }
        }
        Err(Error::UnresolvedStep(step))
    }

    fn record_impulses(&mut self, step: u32, rows: &[Row], v: &[f64]) {
        for r in rows {
            match r.kind {
                Kind::Ground(i) => {
                    let axle = &mut self.axles[i];
                    let slip = r.speed(v).abs();
                    axle.peak_slip_m_s = axle.peak_slip_m_s.max(slip);
                    axle.absolute_slip_mm += slip * self.drive.dt_s * 1000.0;
                    axle.absolute_impulse_ns += r.impulse.abs();
                }
                Kind::Tooth(i, teeth) if r.impulse > 0.0 => {
                    let mesh = &mut self.meshes[i];
                    mesh.first_step.get_or_insert(step);
                    mesh.impulse_ns += r.impulse;
                    if r.impulse > mesh.peak_impulse_ns {
                        mesh.peak_step = step;
                        mesh.peak_impulse_ns = r.impulse;
                        mesh.peak_teeth = Some(teeth);
                    }
                }
                _ => {}
            }
        }
    }
}

impl Drive {
    /// Integrate from rest. Sampling is independent of the contact clock.
    /// No clip, shaft target or nominal transmission ratio is an input.
    pub fn simulate(mut self, model: &Assembly) -> Result<RollingTake, Error> {
        let steps = self.validate(model)?;
        let pairs = self.interfaces(model)?;
        let crank = self.slot(self.linkage.crank);
        let origin = model.axis(self.linkage.crank)?.0.center_mm;
        let mut q = vec![0.0];
        q.extend(self.shafts.iter().map(|s| s.phase_rad));
        let link = Link { drive: &self, crank, origin, rest: self.linkage.solve(origin, q[crank])? };
        let mut v = vec![0.0; q.len()];
        let dt = self.dt_s;
        let mut inv = Inverse { diag: vec![0.0], crank, cross: 0.0 };
        let mut max_angle = vec![0.0];
        let mut axles = Vec::new();
        let mut ground = Vec::new();
        for (i,s) in self.shafts.iter().enumerate() {
            inv.diag.push(1.0 / (s.inertia_kg_m2 + dt*s.damping_nm_s));
            let gear = model.axis(s.id)?.1;
            let p = self.profiles.binary_search_by_key(&gear.id, |p| p.part).unwrap();
            let reach = self.profiles[p].tooth(gear)?.into_iter()
                .map(|[x,y]| x.hypot(y)).fold(0.0, f64::max);
            let pitch = std::f64::consts::TAU / f64::from(gear.teeth);
            max_angle.push((pitch/8.0).min(0.1/reach));
            if let Some(t) = s.tyres {
                let normal_n = self.total_kg*self.gravity_m_s2*t.weight_share;
                let cap = normal_n*t.friction*dt;
                if !positive(normal_n) || !nonnegative(cap) { return Err(Error::InvalidExperiment); }
                ground.push((i+1, t.radius_mm*0.001, cap, 1.0 / (dt*t.traction_ns_m)));
                axles.push(AxleTrace {
                    shaft: s.id, normal_n, absolute_impulse_ns: 0.0,
                    absolute_slip_mm: 0.0, peak_slip_m_s: 0.0,
                });
            }
        }
        let mut take = RollingTake {
            revision: model.revision().clone(), drive: self.clone(),
            solver: "uzor-3d/rolling-normal-impulses-v1".into(),
            scope: "planar_level_fixed_load_shares_convex_flanks_rigid_pins_no_axial_contact".into(),
            meshes: model.revision().design.meshes.iter().map(|m| MeshTrace {
                mesh: m.id, first_step: None, active_steps: 0, peak_step: 0, peak_teeth: None,
                peak_impulse_ns: 0.0, impulse_ns: 0.0, predicted_depth_mm: 0.0, peak_depth_mm: 0.0,
            }).collect(),
            axles, peak_residual_m_s: 0.0, corrected_steps: 0, peak_closure_mm: None, peak_force_n: 0.0,
            peak_energy_excess_j: 0.0, frames: Vec::new(),
        };
        let initial_u = link.terms(q[crank])?.potential;
        let mut work = 0.0_f64;
        let mut rows = Vec::new();
        let mut constraints = Vec::new();
        let mut segment = 0;
        let mut start = 0;
        let mut from = 0.0;
        let mut prev = vec![0.0; pairs.len()];
        for step in 0..=steps {
            let t = link.terms(q[crank])?;
            let mut kinetic = 0.5*self.total_kg*v[0]*v[0] + t.h*v[0]*v[crank];
            for (i,s) in self.shafts.iter().enumerate() {
                let j = if i+1 == crank { t.j } else { s.inertia_kg_m2 };
                kinetic += 0.5*j*v[i+1]*v[i+1];
            }
            let du = t.potential - initial_u;
            if !kinetic.is_finite() || !du.is_finite() || !work.is_finite() {
                return Err(Error::UnresolvedStep(step));
            }
            take.peak_energy_excess_j = take.peak_energy_excess_j.max(kinetic + du - work);
            if let Some(e) = t.pose.closure_error_mm {
                take.peak_closure_mm = Some(e.max(take.peak_closure_mm.unwrap_or(0.0)));
            }
            if step % self.record_every == 0 || step == steps {
                let angles_rad = self.shafts.iter().zip(&q[1..]).map(|(s,&a)| (s.id,a)).collect();
                take.frames.push(Frame {
                    pose: Pose { step, angles_rad, links: t.pose },
                    x_mm: q[0]*1000.0, speed_m_s: v[0], omega_rad_s: v[1..].to_vec(),
                    cumulative_mesh_ns: take.meshes.iter().map(|m| m.impulse_ns).collect(),
                    kinetic_j: kinetic, potential_change_j: du, handle_work_j: work,
                });
            }
            rows.clear();
            let mut force = 0.0;
            if step < steps {
                let p = self.push[segment];
                let speed = from + (p.end_m_s-from)*f64::from(step-start+1)/f64::from(p.steps);
                if step+1 == start+p.steps {
                    start += p.steps;
                    from = p.end_m_s;
                    segment += 1;
                }
                let f = ((speed-v[0])*self.handle_ns_m).clamp(-self.force_limit_n, self.force_limit_n);
                take.peak_force_n = take.peak_force_n.max(f.abs());
                inv.free_step(&link, t, q[crank], &mut v, f)?;
                for (i, &(k, r, cap, softness)) in ground.iter().enumerate() {
                    let mut row = Row::new(Kind::Ground(i), [0,k], [1.0,r], 0.0, [-cap,cap], &inv);
                    row.softness = softness;
                    rows.push(row);
                }
                if let Some(l) = self.load {
                    let r = self.linkage.radius_mm*0.001;
                    let cap = l.crank_friction_nm*dt/r;
                    if !nonnegative(cap) { return Err(Error::InvalidExperiment); }
                    rows.push(Row::new(Kind::Bearing, [0,crank], [0.0,r], 0.0, [-cap,cap], &inv));
                }
                force = f;
            }
            for (i, pair) in pairs.iter().enumerate() {
                if !pair.enabled { continue; }
                let [a,b] = pair.slots;
                constraints.clear();
                pair.pair.constraints([q[a],q[b]], |c| constraints.push(c));
                let trace = &mut take.meshes[i];
                for c in &constraints {
                    let depth_mm = -c.gap_mm;
                    let teeth = c.teeth;
                    let mesh = trace.mesh;
                    if !depth_mm.is_finite() { return Err(Error::UnresolvedStep(step)); }
                    if step == 0 && depth_mm > 1e-10 {
                        return Err(Error::InitialInterference { mesh, teeth, depth_mm });
                    }
                    if depth_mm > self.max_depth_mm {
                        return Err(Error::ExcessPenetration { step, mesh, teeth, depth_mm });
                    }
                    trace.peak_depth_mm = trace.peak_depth_mm.max(depth_mm);
                    // The post-step guard limits each tip's arc to 0.1 mm.
                    // Larger gaps cannot close in one accepted step.
                    if step != steps && c.gap_mm <= 0.2 {
                        rows.push(Row::new(Kind::Tooth(i,teeth), pair.slots, c.jacobian_m,
                            c.gap_mm.max(0.0)*0.001/dt, [0.0, f64::INFINITY], &inv));
                    }
                }
            }
            if step == steps { break; }
            take.advance_contacts(step,&pairs,&mut rows,&inv,&q,&mut v)?;
            take.record_impulses(step, &rows, &v);
            for (m, last) in take.meshes.iter_mut().zip(&mut prev) {
                if m.impulse_ns > *last { m.active_steps += 1; }
                *last = m.impulse_ns;
            }
            for i in 0..q.len() {
                q[i] += v[i]*dt;
                if !q[i].is_finite() || (i != 0 && (v[i]*dt).abs() > max_angle[i]) {
                    return Err(Error::UnresolvedStep(step));
                }
            }
            work += force*v[0]*dt;
        }
        Ok(take)
    }
}
