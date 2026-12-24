//! Two different experiments on a pair of fixed shafts. The section sweep
//! prescribes both angles. The frictionless pulse integrates two independent
//! angular velocities and transmits impulses only through opposing tooth faces.
//! Both use convex tooth sections. Roots, bores, bevels and axial contact are
//! outside the model. The reported area is an XY section, never a volume.

use crate::{Assembly, Error, MeshId, PartId, Revision, SpurGear};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

type Point = [f64; 2];

fn sub(a: Point, b: Point) -> Point { [a[0] - b[0], a[1] - b[1]] }
fn cross(a: Point, b: Point) -> f64 { a[0] * b[1] - a[1] * b[0] }
fn dot(a: Point, b: Point) -> f64 { a[0] * b[0] + a[1] * b[1] }
fn norm(a: Point) -> f64 { a[0].hypot(a[1]) }
fn edges(p: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}

/// One convex tooth in polar order. Each point gives a fraction of tooth pitch
/// in [-0.5, 0.5) and a radial offset from pitch radius in mm. The closing edge
/// connects the two roots. Adjacent teeth remain separate contact bodies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub part: PartId,
    pub flank: Vec<[f64; 2]>,
}

impl Profile {
    pub fn tooth(&self, gear: &SpurGear) -> Result<Vec<Point>, Error> {
        let invalid = Error::InvalidProfile(self.part);
        if gear.id != self.part || !(3..=4096).contains(&gear.teeth)
            || !gear.module_mm.is_finite() || gear.module_mm <= 0.0
            || !(3..=64).contains(&self.flank.len()) {
            return Err(invalid);
        }
        let mut points = Vec::new();
        let mut previous = f64::NEG_INFINITY;
        for &[fraction, offset] in &self.flank {
            let r = gear.module_mm * f64::from(gear.teeth) / 2.0 + offset;
            if !(-0.5..0.5).contains(&fraction) || fraction <= previous || !r.is_normal() || r < 0.0 {
                return Err(invalid);
            }
            previous = fraction;
            let (s, c) = (TAU * fraction / f64::from(gear.teeth)).sin_cos();
            let p = [r * c, r * s];
            if points.contains(&p) { return Err(invalid); }
            points.push(p);
        }
        for (a, b) in edges(&points) {
            for &p in &points {
                if p != a && p != b {
                    let turn = cross(sub(b, a), sub(p, a));
                    if !turn.is_finite() || turn <= 0.0 { return Err(invalid); }
                }
            }
        }
        Ok(points)
    }
}

/// Signed angle samples are absolute, in each shaft's local +Z convention.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sweep {
    pub start_rad: [f64; 2],
    pub driver_travel_rad: f64,
    pub intervals: u32,
    pub threshold_mm2: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Observation {
    pub index: u32,
    pub angles_rad: [f64; 2],
    pub area_mm2: f64,
    pub worst_tooth_pair: Option<[u32; 2]>,
}

#[derive(Debug, Serialize)]
pub struct SweepReport {
    pub revision: Revision,
    pub mesh: MeshId,
    pub profiles: [Profile; 2],
    pub prescribed: Sweep,
    pub samples: u32,
    pub above_threshold: u32,
    pub first: Option<Observation>,
    pub worst: Observation,
    pub scope: &'static str,
}

struct Rotor {
    center: Point,
    teeth: u32,
    tooth: Vec<Point>,
    reach: f64,
    // Bounding circle of the tooth about its centroid.
    centroid: Point,
    bound: f64,
}

impl Rotor {
    fn new(model: &Assembly, id: crate::OccurrenceId, profile: &Profile) -> Result<Self, Error> {
        let (axis, gear) = model.axis(id)?;
        let tooth = profile.tooth(gear)?;
        let mut centroid = [0.0; 2];
        for p in &tooth {
            for i in 0..2 { centroid[i] += p[i] / tooth.len() as f64; }
        }
        let bound = tooth.iter().map(|&p| norm(sub(p, centroid))).fold(0.0, f64::max);
        let reach = tooth.iter().map(|&p| norm(p)).fold(0.0, f64::max);
        Ok(Self { center: axis.center_mm, teeth: gear.teeth, tooth, reach, centroid, bound })
    }

    fn facing(&self, angle: f64, other: &Self) -> Vec<(u32, Vec<Point>)> {
        let mut near = Vec::new();
        for index in 0..self.teeth {
            let (s, c) = (angle + TAU * f64::from(index) / f64::from(self.teeth)).sin_cos();
            let world = |[x, y]: Point| [
                self.center[0] + c * x - s * y,
                self.center[1] + s * x + c * y,
            ];
            if norm(sub(world(self.centroid), other.center)) <= other.reach + self.bound {
                near.push((index, self.tooth.iter().copied().map(world).collect()));
            }
        }
        near
    }
}

pub struct Pair<'a> {
    model: &'a Assembly,
    mesh: MeshId,
    profiles: [Profile; 2],
    rotors: [Rotor; 2],
}

impl<'a> Pair<'a> {
    pub fn new(model: &'a Assembly, mesh: MeshId, profiles: [Profile; 2]) -> Result<Self, Error> {
        let (link, _) = model.mesh(mesh)?;
        let a = Rotor::new(model, link.driver, &profiles[0])?;
        let b = Rotor::new(model, link.driven, &profiles[1])?;
        Ok(Self { model, mesh, profiles, rotors: [a, b] })
    }

    fn visit(&self, angles: Point, mut visit: impl FnMut([u32; 2], &[Point], &[Point])) {
        let [a, b] = &self.rotors;
        let left = a.facing(angles[0], b);
        let right = b.facing(angles[1], a);
        for (i, p) in &left {
            for (j, q) in &right { visit([*i, *j], p, q); }
        }
    }

    pub fn section(&self, index: u32, angles_rad: Point) -> Result<Observation, Error> {
        if angles_rad.iter().any(|a| !a.is_finite()) { return Err(Error::InvalidExperiment); }
        let mut area_mm2 = 0.0;
        let mut peak = 0.0;
        let mut worst_tooth_pair = None;
        self.visit(angles_rad, |ids, p, q| {
            let area = intersection_area(p, q);
            area_mm2 += area;
            if area > peak {
                peak = area;
                worst_tooth_pair = Some(ids);
            }
        });
        if !area_mm2.is_finite() { return Err(Error::UnresolvedStep(index)); }
        Ok(Observation { index, angles_rad, area_mm2, worst_tooth_pair })
    }

    /// Include both endpoints. A clear sample does not imply continuous clearance.
    pub fn sweep(&self, input: Sweep) -> Result<SweepReport, Error> {
        if !(1..=1_000_000).contains(&input.intervals) || !input.driver_travel_rad.is_finite()
            || !input.threshold_mm2.is_finite() || input.threshold_mm2 < 0.0 {
            return Err(Error::InvalidExperiment);
        }
        let slope = self.model.mesh(self.mesh)?.1.ideal_driven_rad_per_driver_rad;
        let mut worst = self.section(0, input.start_rad)?;
        let mut first = (worst.area_mm2 > input.threshold_mm2).then(|| worst.clone());
        let mut above_threshold = u32::from(first.is_some());
        for i in 1..=input.intervals {
            let delta = input.driver_travel_rad * (f64::from(i) / f64::from(input.intervals));
            let sample = self.section(i, [input.start_rad[0] + delta, input.start_rad[1] + slope * delta])?;
            if sample.area_mm2 > input.threshold_mm2 {
                above_threshold += 1;
                if first.is_none() { first = Some(sample.clone()); }
            }
            if sample.area_mm2 > worst.area_mm2 { worst = sample; }
        }
        Ok(SweepReport {
            revision: self.model.revision().clone(), mesh: self.mesh, profiles: self.profiles.clone(),
            prescribed: input, samples: input.intervals + 1, above_threshold, first, worst,
            scope: "sampled_ideal_path_convex_teeth_xy_only",
        })
    }
}

// Clip the first convex polygon against the left half-plane of each CCW edge.
fn intersection_area(a: &[Point], b: &[Point]) -> f64 {
    let mut polygon = a.to_vec();
    let mut out = Vec::new();
    for (u, v) in edges(b) {
        let edge = sub(v, u);
        for (p, q) in edges(&polygon) {
            let x = cross(edge, sub(p, u));
            let y = cross(edge, sub(q, u));
            if x >= 0.0 { out.push(p); }
            if (x < 0.0) != (y < 0.0) {
                let t = x / (x - y);
                out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
            }
        }
        if out.len() < 3 { return 0.0; }
        std::mem::swap(&mut polygon, &mut out);
        out.clear();
    }
    let origin = polygon[0];
    edges(&polygon).map(|(p, q)| cross(sub(p, origin), sub(q, origin))).sum::<f64>().abs() * 0.5
}

/// SI loads and inertia. Initial velocities are zero. Positive angles are CCW.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FreeDrive {
    pub start_rad: Point,
    pub inertia_kg_m2: Point,
    pub damping_nm_s: Point,
    pub pulse: crate::motion::Pulse,
}

#[derive(Clone, Debug, Serialize)]
pub struct ContactEvent {
    pub step: u32,
    pub teeth: [u32; 2],
    pub angles_rad: Point,
    pub depth_mm: f64,
}

#[derive(Debug, Serialize)]
pub struct FreeResponse {
    pub revision: Revision,
    pub mesh: MeshId,
    pub profiles: [Profile; 2],
    pub drive: FreeDrive,
    pub solver: &'static str,
    pub scope: &'static str,
    pub final_delta_rad: Point,
    pub peak_abs_rad: Point,
    pub impulse_steps: u32,
    pub first_binding: Option<ContactEvent>,
    pub worst_overlap: Option<ContactEvent>,
    pub max_unresolved_speed_m_s: f64,
    /// A finite step can still leave geometric overlap after velocity
    /// projection. Expose both observations independently.
    pub response: Response,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Response {
    NoInput,
    InitiallyOverlapping,
    NoImpulseObserved,
    ImpulsesObserved,
}

pub(crate) struct Constraint {
    pub teeth: [u32; 2],
    pub gap_mm: f64,
    pub jacobian_m: Point,
    #[cfg(feature = "spatial")]
    pub sliding_m: Point,
    #[cfg(feature = "spatial")]
    pub tip_mm: Point,
    #[cfg(feature = "spatial")]
    pub normal_on_second: Point,
}

// The face with the largest signed support gap is the separating axis.
// Its two moment arms map shaft speeds to relative normal velocity.
fn constraint(teeth: [u32; 2], p: &[Point], q: &[Point], centers: [Point; 2]) -> Constraint {
    let mut best = Constraint {
        teeth, gap_mm: f64::NEG_INFINITY, jacobian_m: [0.0; 2],
        #[cfg(feature = "spatial")]
        sliding_m: [0.0;2],
        #[cfg(feature = "spatial")]
        tip_mm: [0.0;2],
        #[cfg(feature = "spatial")]
        normal_on_second: [0.0;2],
    };
    for (faces, vertices, i) in [(p, q, 0), (q, p, 1)] {
        for (u, v) in edges(faces) {
            let e = sub(v, u);
            let len = norm(e);
            let n = [e[1] / len, -e[0] / len];
            let mut gap = f64::INFINITY;
            let mut tip = vertices[0];
            for &w in vertices {
                let d = dot(sub(w, u), n);
                if d < gap { gap = d; tip = w; }
            }
            if gap > best.gap_mm {
                best.gap_mm = gap;
                best.jacobian_m[i] = -cross(sub(tip, centers[i]), n) * 0.001;
                best.jacobian_m[1-i] = cross(sub(tip, centers[1-i]), n) * 0.001;
                #[cfg(feature = "spatial")]
                {
                    let tangent = [-n[1], n[0]];
                    best.tip_mm = tip;
                    best.normal_on_second = if i==0 { n } else { [-n[0],-n[1]] };
                    best.sliding_m[i] = -cross(sub(tip,centers[i]),tangent)*0.001;
                    best.sliding_m[1-i] = cross(sub(tip,centers[1-i]),tangent)*0.001;
                }
            }
        }
    }
    best
}

impl Pair<'_> {
    pub(crate) fn constraints(&self, angles: Point, mut visit: impl FnMut(Constraint)) {
        let centers = [self.rotors[0].center, self.rotors[1].center];
        self.visit(angles, |ids, p, q| visit(constraint(ids, p, q, centers)));
    }

    /// Speculative frictionless normal impulses, zero restitution. Initial
    /// penetration is recorded, never converted into a fictitious launch.
    /// No ratio term or target follower angle enters this solver.
    pub fn free_response(&self, drive: FreeDrive) -> Result<FreeResponse, Error> {
        drive.pulse.validate()?;
        if drive.start_rad.iter().any(|a| !a.is_finite())
            || drive.inertia_kg_m2.iter().any(|x| !x.is_normal() || *x <= 0.0)
            || drive.damping_nm_s.iter().any(|x| !x.is_finite() || *x < 0.0) {
            return Err(Error::InvalidExperiment);
        }
        let mut result = FreeResponse {
            revision: self.model.revision().clone(), mesh: self.mesh, profiles: self.profiles.clone(),
            drive, solver: "uzor-3d/shaft-normal-impulse-v1",
            scope: "discrete_frictionless_convex_teeth_only_no_root_or_axial_contact",
            final_delta_rad: [0.0; 2], peak_abs_rad: [0.0; 2], impulse_steps: 0,
            first_binding: None, worst_overlap: None, max_unresolved_speed_m_s: 0.0,
            response: Response::NoInput,
        };
        let dt = drive.pulse.dt_s;
        let mut angles = drive.start_rad;
        let mut velocity = [0.0; 2];
        let mut constraints = Vec::new();
        for step in 0..=drive.pulse.steps {
            constraints.clear();
            self.constraints(angles, |c| constraints.push(c));
            for c in &constraints {
                if !c.gap_mm.is_finite() { return Err(Error::UnresolvedStep(step)); }
                if -c.gap_mm > result.worst_overlap.as_ref().map_or(0.0, |e| e.depth_mm) {
                    result.worst_overlap = Some(ContactEvent {
                        step, angles_rad: angles, teeth: c.teeth, depth_mm: -c.gap_mm,
                    });
                }
            }
            if step == drive.pulse.steps { break; }
            if step == 0 && drive.pulse.active_steps > 0 && drive.pulse.torque_nm != 0.0 {
                result.response = if result.worst_overlap.is_some() {
                    Response::InitiallyOverlapping
                } else { Response::NoImpulseObserved };
            }
            let torque = [drive.pulse.load(step), 0.0];
            let inv = std::array::from_fn::<_, 2, _>(|i| {
                1.0 / (drive.inertia_kg_m2[i] + drive.damping_nm_s[i] * dt)
            });
            for i in 0..2 {
                velocity[i] = (velocity[i] * drive.inertia_kg_m2[i] + torque[i] * dt) * inv[i];
                let limit = TAU / (f64::from(self.rotors[i].teeth) * 4.0);
                if (velocity[i] * dt).abs() > limit { return Err(Error::UnresolvedStep(step)); }
            }
            let closing = |c: &Constraint, v| -dot(c.jacobian_m, v) - c.gap_mm.max(0.0) * 0.001 / dt;
            if let Some(c) = constraints.iter().find(|c| closing(c, velocity) > 0.0) {
                velocity = project(&constraints, velocity, inv, dt);
                if result.response == Response::NoImpulseObserved {
                    result.response = Response::ImpulsesObserved;
                }
                result.impulse_steps += 1;
                result.first_binding.get_or_insert(ContactEvent {
                    step, teeth: c.teeth, angles_rad: angles, depth_mm: (-c.gap_mm).max(0.0),
                });
            }
            for c in &constraints {
                let miss = closing(c, velocity);
                if !miss.is_finite() || miss > 1e-9 { return Err(Error::UnresolvedStep(step)); }
                result.max_unresolved_speed_m_s = result.max_unresolved_speed_m_s.max(miss);
            }
            for i in 0..2 {
                angles[i] += velocity[i] * dt;
                if !angles[i].is_finite()
                    || (velocity[i] * dt).abs() > TAU / (f64::from(self.rotors[i].teeth) * 4.0) {
                    return Err(Error::UnresolvedStep(step));
                }
                result.final_delta_rad[i] = angles[i] - drive.start_rad[i];
                result.peak_abs_rad[i] = result.peak_abs_rad[i].max(result.final_delta_rad[i].abs());
            }
        }
        Ok(result)
    }
}

// Solve the two-variable frictionless impulse problem simultaneously. In
// mass-scaled coordinates this is projection onto an intersection of half
// planes. The origin is feasible. On each boundary clip its tangent line by
// the other inequalities and minimize distance along the surviving segment.
// Opposing flanks can lock both shafts even when nearly parallel.
fn project(contacts: &[Constraint], velocity: Point, inv: Point, dt: f64) -> Point {
    let weights = inv.map(f64::sqrt);
    let free = [velocity[0] / weights[0], velocity[1] / weights[1]];
    let mut best = [0.0; 2];
    let mut cost = dot(free, free);
    let normal = |c: &Constraint| [
        c.jacobian_m[0] * weights[0], c.jacobian_m[1] * weights[1],
    ];
    let limit = |c: &Constraint| -c.gap_mm.max(0.0) * 0.001 / dt;
    'face: for face in contacts {
        let n = normal(face);
        if dot(n, free) >= limit(face) { continue; }
        let base = scale(n, limit(face) / dot(n, n));
        let tangent = [-n[1], n[0]];
        let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
        for c in contacts {
            if std::ptr::eq(c, face) { continue; }
            let axis = normal(c);
            let slope = dot(axis, tangent);
            let b = limit(c) - dot(axis, base);
            if slope > 0.0 { lo = lo.max(b / slope); }
            else if slope < 0.0 { hi = hi.min(b / slope); }
            else if b > 0.0 { continue 'face; }
            if lo > hi { continue 'face; }
        }
        let t = (dot(tangent, sub(free, base)) / dot(n, n)).clamp(lo, hi);
        let point = [base[0] + t*tangent[0], base[1] + t*tangent[1]];
        let change = sub(point, free);
        let distance = dot(change, change);
        if distance < cost { cost = distance; best = point; }
    }
    [best[0] * weights[0], best[1] * weights[1]]
}

fn scale([x, y]: Point, s: f64) -> Point { [x * s, y * s] }
