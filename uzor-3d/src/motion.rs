//! Fixed-axis ideal meshes and a planar crank, rod and rocker. The prescription
//! and the torque experiment share geometry. Neither simulates tooth contact.
//! Coordinates in the design are mm, rotation about +Z is CCW in radians.

use crate::{Assembly, Error, MeshId, OccurrenceId, Revision, Spacing};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

type Point = [f64; 2];
fn add(a: Point, b: Point) -> Point { [a[0] + b[0], a[1] + b[1]] }
fn sub(a: Point, b: Point) -> Point { [a[0] - b[0], a[1] - b[1]] }
fn norm(a: Point) -> f64 { a[0].hypot(a[1]) }
fn dot(a: Point, b: Point) -> f64 { a[0] * b[0] + a[1] * b[1] }
fn perp([x, y]: Point) -> Point { [-y, x] }
fn scale([x, y]: Point, s: f64) -> Point { [x * s, y * s] }
fn polar(r: f64, angle: f64) -> Point { [r * angle.cos(), r * angle.sin()] }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pulse {
    pub dt_s: f64,
    pub steps: u32,
    pub active_steps: u32,
    pub torque_nm: f64,
}

impl Pulse {
    pub(crate) fn validate(self) -> Result<(), Error> {
        if !self.dt_s.is_normal() || self.dt_s <= 0.0 || !(1..=1_000_000).contains(&self.steps)
            || self.active_steps > self.steps || !self.torque_nm.is_finite()
            || !(self.dt_s * f64::from(self.steps)).is_finite() {
            return Err(Error::InvalidExperiment);
        }
        Ok(())
    }

    pub(crate) fn load(self, step: u32) -> f64 {
        if step < self.active_steps { self.torque_nm } else { 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Branch { Clockwise, Counterclockwise }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Linkage {
    pub crank: OccurrenceId,
    pub radius_mm: f64,
    pub rod_mm: f64,
    pub pivot_mm: Point,
    pub arm_mm: f64,
    /// Elbow side relative to the ray from rocker pivot to crank pin.
    pub branch: Branch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rig {
    pub driver: OccurrenceId,
    /// Exactly one initial angle for every occurrence.
    pub phases_rad: Vec<(OccurrenceId, f64)>,
    pub open_mesh: Option<MeshId>,
    pub linkage: Linkage,
    pub pin_connected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkPose {
    pub crank_pin_mm: Point,
    pub rod_end_mm: Point,
    pub rocker_pin_mm: Point,
    pub rod_rad: f64,
    /// The local rocker pin is on its negative X axis at zero.
    pub rocker_rad: f64,
    pub closure_error_mm: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pose {
    pub step: u32,
    pub angles_rad: Vec<(OccurrenceId, f64)>,
    pub links: LinkPose,
}

/// Slender uniform links and identical mass (not inertia) for each pitch disk.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Loads {
    pub disk_kg: f64,
    pub rod_kg: f64,
    pub rocker_kg: f64,
    pub damping_nm_s: f64,
    pub pulse: Pulse,
    pub record_every: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Take {
    pub revision: Revision,
    pub rig: Rig,
    pub loads: Loads,
    pub solver: String,
    pub scope: String,
    pub driver_delta_rad: f64,
    pub crank_delta_rad: f64,
    pub rocker_range_rad: [f64; 2],
    pub peak_closure_error_mm: Option<f64>,
    pub samples: Vec<Pose>,
}

impl Take {
    /// Validate the stored samples using a trusted assembly at this revision.
    /// Passing a newer active assembly rejects the historical take as stale.
    pub fn replay(&self, active: &Assembly) -> Result<(), Error> {
        if active.revision() != &self.revision { return Err(Error::StaleRevision); }
        let fresh = Train::new(active, self.rig.clone())?.simulate(self.loads)?;
        if fresh != *self { return Err(Error::ReportMismatch); }
        Ok(())
    }
}

pub struct Train<'a> {
    model: &'a Assembly,
    rig: Rig,
    scales: BTreeMap<OccurrenceId, f64>,
    origin: Point,
    crank_phase: f64,
    crank_rate: f64,
    initial: LinkPose,
}

impl Linkage {
    pub(crate) fn solve(self, origin: Point, angle: f64) -> Result<LinkPose, Error> {
        let pin = add(origin, polar(self.radius_mm, angle));
        let v = sub(pin, self.pivot_mm);
        let d = norm(v);
        let cosine = (d*d + self.arm_mm*self.arm_mm - self.rod_mm*self.rod_mm)
            / (2.0 * d * self.arm_mm);
        // Dead centres have no unique finite velocity on the chosen branch.
        if !cosine.is_finite() || cosine.abs() >= 1.0 {
            return Err(Error::UnreachableLinkage(self.crank));
        }
        let sign = if self.branch == Branch::Clockwise { -1.0 } else { 1.0 };
        let arm = v[1].atan2(v[0]) + sign * cosine.acos();
        let elbow = add(self.pivot_mm, polar(self.arm_mm, arm));
        let rod = sub(elbow, pin);
        let rod_rad = rod[1].atan2(rod[0]);
        let rod_end_mm = add(pin, polar(self.rod_mm, rod_rad));
        let error = norm(sub(rod_end_mm, elbow));
        if !error.is_finite() { return Err(Error::InvalidMotion); }
        Ok(LinkPose {
            crank_pin_mm: pin, rod_end_mm, rocker_pin_mm: elbow, rod_rad,
            rocker_rad: (-arm.sin()).atan2(-arm.cos()), closure_error_mm: Some(error),
        })
    }
}

pub(crate) struct Rates {
    pub centre: Point,
    pub rod: f64,
    pub rocker: f64,
}

impl Linkage {
    // Differentiate the two closed pin constraints. Centre motion is in
    // metres per unit input angle. The spin derivatives are dimensionless.
    pub(crate) fn rates(self, origin: Point, pose: LinkPose, crank_rate: f64) -> Rates {
        let wrist = scale(perp(sub(pose.crank_pin_mm, origin)), crank_rate);
        let arm = perp(sub(pose.rocker_pin_mm, self.pivot_mm));
        let rod = sub(pose.rocker_pin_mm, pose.crank_pin_mm);
        let rocker = dot(rod, wrist) / dot(rod, arm);
        let elbow = scale(arm, rocker);
        Rates {
            centre: scale(add(wrist, elbow), 0.0005),
            rod: dot(perp(rod), sub(elbow, wrist)) / dot(rod, rod),
            rocker,
        }
    }
}

impl<'a> Train<'a> {
    /// Resolve increments in either direction. A disconnected component
    /// stays at its initial phase. Odd external gear loops lock the drive.
    pub fn new(model: &'a Assembly, mut rig: Rig) -> Result<Self, Error> {
        let (origin, _) = model.axis(rig.linkage.crank)?;
        let (_, driver) = model.axis(rig.driver)?;
        let link = rig.linkage;
        if [link.radius_mm, link.rod_mm, link.arm_mm].iter().any(|r| !r.is_normal() || *r <= 0.0)
            || !link.pivot_mm.iter().all(|v| v.is_finite()) {
            return Err(Error::InvalidMotion);
        }
        if let Some(id) = rig.open_mesh { model.mesh(id)?; }
        let d = &model.revision().design;
        rig.phases_rad.sort_by_key(|p| p.0);
        if rig.phases_rad.len() != d.occurrences.len()
            || rig.phases_rad.iter().zip(&d.occurrences).any(|(&(id, phase), axis)| {
                id != axis.id || !phase.is_finite()
            }) {
            return Err(Error::InvalidMotion);
        }
        let mut neighbors = BTreeMap::<_, Vec<_>>::new();
        for (m, row) in d.meshes.iter().zip(&model.report().checks) {
            if Some(m.id) == rig.open_mesh { continue; }
            if row.spacing != Spacing::Nominal { return Err(Error::ConflictingMesh(m.id)); }
            for (a, b) in [(m.driver, m.driven), (m.driven, m.driver)] {
                neighbors.entry(a).or_default().push((b, m.id));
            }
        }
        let mut queue = VecDeque::from([rig.driver]);
        let mut scales = BTreeMap::from([(rig.driver, 1.0_f64)]);
        while let Some(a) = queue.pop_front() {
            for &(b, mesh) in neighbors.get(&a).into_iter().flatten() {
                let ratio = -scales[&a].signum() * f64::from(driver.teeth)
                    / f64::from(model.axis(b)?.1.teeth);
                if let Some(previous) = scales.get(&b) {
                    if *previous != ratio { return Err(Error::InconsistentLoop(mesh)); }
                } else {
                    scales.insert(b, ratio);
                    queue.push_back(b);
                }
            }
        }
        let crank_rate = scales.get(&link.crank).copied().unwrap_or(0.0);
        let index = rig.phases_rad.binary_search_by_key(&link.crank, |p| p.0)
            .map_err(|_| Error::MissingOccurrence(link.crank))?;
        let crank_phase = rig.phases_rad[index].1;
        let initial = link.solve(origin.center_mm, crank_phase)?;
        Ok(Self { model, rig, scales, origin: origin.center_mm, crank_phase, crank_rate, initial })
    }

    fn pose(&self, step: u32, delta: f64, links: LinkPose) -> Result<Pose, Error> {
        let angles_rad = self.rig.phases_rad.iter().map(|&(id, phase)| {
            (id, phase + delta * self.scales.get(&id).copied().unwrap_or(0.0))
        }).collect::<Vec<_>>();
        if angles_rad.iter().any(|p| !p.1.is_finite()) { return Err(Error::UnresolvedStep(step)); }
        Ok(Pose { step, angles_rad, links })
    }

    /// Prescribe input travel relative to the initial phase. With an open pin
    /// the free rod needs an integration, so no prescribed pose is inferred.
    pub fn prescribed(&self, step: u32, driver_delta_rad: f64) -> Result<Pose, Error> {
        if !self.rig.pin_connected { return Err(Error::InvalidMotion); }
        let angle = self.crank_phase + self.crank_rate * driver_delta_rad;
        self.pose(step, driver_delta_rad, self.rig.linkage.solve(self.origin, angle)?)
    }

    fn drive_terms(&self, loads: Loads) -> Result<[f64; 2], Error> {
        let mut inertia = 0.0;
        let mut damping = 0.0;
        for (&id, &k) in &self.scales {
            let gear = self.model.axis(id)?.1;
            let radius_m = gear.module_mm * f64::from(gear.teeth) * 0.0005;
            inertia += 0.5 * loads.disk_kg * (radius_m * k).powi(2);
            damping += loads.damping_nm_s * k * k;
        }
        if !inertia.is_normal() || !damping.is_finite() { return Err(Error::InvalidExperiment); }
        Ok([inertia, damping])
    }

    // Differentiate the two pin constraints with respect to the input angle.
    // Reflect the rod centre, rod spin and rocker inertia into that coordinate.
    fn closed_terms(&self, q: f64, base: Point, loads: Loads) -> Result<(LinkPose, Point), Error> {
        let link = self.rig.linkage;
        let pose = link.solve(self.origin, self.crank_phase + self.crank_rate * q)?;
        let Rates { centre, rod: rod_rate, rocker: rocker_rate } =
            link.rates(self.origin, pose, self.crank_rate);
        let j = base[0] + loads.rod_kg * (dot(centre, centre)
            + (link.rod_mm * 0.001 * rod_rate).powi(2) / 12.0)
            + loads.rocker_kg * (link.arm_mm * 0.001 * rocker_rate).powi(2) / 3.0;
        let b = base[1] + loads.damping_nm_s
            * ((rod_rate - self.crank_rate).powi(2) + rocker_rate.powi(2));
        if !j.is_normal() || !b.is_finite() { return Err(Error::InvalidMotion); }
        Ok((pose, [j, b]))
    }

    // The closed mechanism uses p = sqrt(J(q)) * qdot so that varying inertia
    // needs no numerical differentiation. Opening the rocker pin restores a
    // second degree of freedom, the angle of the rod about the moving wrist.
    fn derivatives(
        &self, state: [f64; 4], torque: f64, base: Point, loads: Loads,
    ) -> Result<([f64; 4], LinkPose), Error> {
        let [q, speed, beta, omega] = state;
        if self.rig.pin_connected {
            let (links, [j, b]) = self.closed_terms(q, base, loads)?;
            let rate = speed / j.sqrt();
            return Ok(([rate, (torque - b * rate) / j.sqrt(), 0.0, 0.0], links));
        }
        let link = self.rig.linkage;
        let k = self.crank_rate;
        let theta = self.crank_phase + k * q;
        let pin = add(self.origin, polar(link.radius_mm, theta));
        let links = LinkPose {
            crank_pin_mm: pin, rod_end_mm: add(pin, polar(link.rod_mm, beta)),
            rod_rad: beta, closure_error_mm: None, ..self.initial
        };
        let r = link.radius_mm * 0.001;
        let l = link.rod_mm * 0.001;
        let m = loads.rod_kg;
        let (s, c) = (beta - theta).sin_cos();
        let a = base[0] + m * (r * k).powi(2);
        let b = m * l * l / 3.0;
        let h = m * r * l * k * 0.5;
        let coupling = h * c;
        let det = a * b - coupling * coupling;
        let friction = loads.damping_nm_s * (omega - k * speed);
        let x = torque - base[1] * speed + k * friction + h * s * omega * omega;
        let y = -friction - h * s * k * speed * speed;
        if !det.is_normal() || det < 0.0 { return Err(Error::InvalidMotion); }
        Ok(([speed, (b*x - coupling*y)/det, omega, (a*y - coupling*x)/det], links))
    }

    /// Explicit midpoint at a fixed clock, from rest. Extrema are measured
    /// at every integration step independently of the take's sample stride.
    pub fn simulate(&self, loads: Loads) -> Result<Take, Error> {
        let pulse = loads.pulse;
        pulse.validate()?;
        if [loads.disk_kg, loads.rod_kg, loads.rocker_kg].iter().any(|m| !m.is_normal() || *m <= 0.0)
            || !loads.damping_nm_s.is_finite() || loads.damping_nm_s < 0.0
            || loads.record_every == 0
            || (pulse.steps / loads.record_every + 2) as usize > 2_000_000 / self.rig.phases_rad.len() {
            return Err(Error::InvalidExperiment);
        }
        let base = self.drive_terms(loads)?;
        let mut state = [0.0, 0.0, self.initial.rod_rad, 0.0];
        let mut samples = Vec::new();
        let mut range = [self.initial.rocker_rad; 2];
        let mut rocker = self.initial.rocker_rad;
        let mut peak = None;
        for step in 0..=pulse.steps {
            let torque = pulse.load(step);
            let (d, mut links) = self.derivatives(state, torque, base, loads)?;
            let delta = links.rocker_rad - rocker;
            rocker += delta.sin().atan2(delta.cos());
            links.rocker_rad = rocker;
            range = [range[0].min(rocker), range[1].max(rocker)];
            if let Some(error) = links.closure_error_mm {
                peak = Some(error.max(peak.unwrap_or(0.0)));
            }
            if step % loads.record_every == 0 || step == pulse.steps {
                samples.push(self.pose(step, state[0], links)?);
            }
            if step == pulse.steps { break; }
            let mid = std::array::from_fn(|i| state[i] + 0.5 * pulse.dt_s * d[i]);
            let (rate, _) = self.derivatives(mid, torque, base, loads)?;
            for i in 0..4 { state[i] += pulse.dt_s * rate[i]; }
            if state.iter().any(|v| !v.is_finite())
                || pulse.dt_s * (rate[0] * self.crank_rate).abs().max(rate[2].abs()) > 0.5 {
                return Err(Error::UnresolvedStep(step));
            }
        }
        Ok(Take {
            revision: self.model.revision().clone(), rig: self.rig.clone(), loads,
            solver: "uzor-3d/ideal-shafts-midpoint-v1".into(),
            scope: "planar_rigid_ideal_ratios_zero_gravity_no_tooth_contact".into(),
            driver_delta_rad: state[0], crank_delta_rad: self.crank_rate * state[0],
            rocker_range_rad: range, peak_closure_error_mm: peak, samples,
        })
    }
}
