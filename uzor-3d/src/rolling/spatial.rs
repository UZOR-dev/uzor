//! Spatial carriage with rigid axles and independent wheel patches on a
//! horizontal floor. The carrier is free in SE(3). Shaft coordinates and
//! the pin linkage are relative to the carrier. All velocities use SI.
//!
//! The wheel patches solve compliant support and a two-dimensional Coulomb
//! friction cone. Gear impulses act at the measured cross-section of the
//! parallel, axially retained flanks. Slip work and Archard wear are estimates.
//! No wear changes the mesh, and no contact temperature is inferred.

use super::{Drive, Interface, Link};
use crate::{Assembly, Error, OccurrenceId, motion::Pose};
use glam::{DQuat, DVec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Carrier {
    pub centre_mm: [f64;3],
    /// Principal moments at the centre, excluding rotor axial spin.
    pub inertia_kg_m2: [f64;3],
    pub half_track_mm: f64,
    pub tyre_stiffness_n_m: f64,
    pub tyre_damping_ns_m: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Surface {
    pub grip: f64,
    pub rolling_resistance: f64,
    pub flank_friction: f64,
    pub hardness_mpa: f64,
    pub wear_coefficient: f64,
    pub rocker_brake_nm: f64,
    pub payload_kg: f64,
}

impl Surface {
    pub fn validate(self) -> Result<(),Error> {
        if ![self.grip,self.rolling_resistance,self.flank_friction,self.wear_coefficient,
            self.rocker_brake_nm,self.payload_kg].into_iter().all(super::nonnegative)
            || !super::positive(self.hardness_mpa) || self.flank_friction>1.0 || self.grip>3.0
            || self.rolling_resistance>1.0 || self.wear_coefficient>1.0 {
            return Err(Error::InvalidExperiment);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Wrench {
    /// World force applied at a point in the chassis drawing frame.
    pub force_n: [f64;3],
    pub at_mm: [f64;3],
    /// Additional couple in local coordinates.
    pub torque_nm: [f64;3],
}

/// Retained axial extent of the straight portion of a spur gear, excluding
/// chamfers. For parallel extruded teeth, 3D overlap requires both an
/// overlapping Z interval and overlapping convex transverse profiles.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToothBand {
    pub shaft: OccurrenceId,
    pub z_mm: [f64;2],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Contact {
    pub teeth: [u32;2],
    /// Centre of the loaded line in the chassis drawing frame.
    pub point_mm: [f64;3],
    /// Includes Coulomb friction. The first shaft receives its opposite.
    pub force_on_second_n: [f64;3],
    pub normal_n: f64,
    pub line_load_n_mm: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Patch {
    pub normal_n: f64,
    pub traction_n: [f64;2],
    pub slip_m_s: [f64;2],
    pub slip_mm: f64,
    pub gap_mm: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Flank {
    pub overlap_mm: f64,
    pub midplane_mm: f64,
    pub active: Vec<Contact>,
    pub load_n: f64,
    pub peak_n: f64,
    pub last_teeth: Option<[u32;2]>,
    pub impulse_ns: f64,
    pub sliding_mm: f64,
    pub wear_mm3: f64,
    pub friction_j: f64,
    pub max_depth_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Snapshot {
    pub time_s: f64,
    pub position_mm: [f64;3],
    pub orientation_xyzw: [f64;4],
    pub velocity_m_s: [f64;3],
    pub omega_rad_s: [f64;3],
    pub shaft_rad_s: Vec<f64>,
    pub pose: Pose,
    pub wheels: Vec<Patch>,
    pub gears: Vec<Flank>,
    pub input_j: f64,
    pub slip_j: f64,
    pub rolling_j: f64,
    pub tyre_damping_j: f64,
    pub bearing_j: f64,
    pub brake_j: f64,
    /// Largest last-sweep velocity updates. Rotational brake and linear
    /// contact residuals have separate tolerances and units.
    pub peak_contact_update_m_s: f64,
    pub peak_brake_update_rad_s: f64,
}

pub struct Vehicle {
    pub(crate) model: Assembly,
    pub(crate) drive: Drive,
    initial: Pose,
    bands: Vec<ToothBand>,
    frame: Carrier,
    wheels: Vec<Wheel>,
    state: State,
}

#[derive(Clone)]
struct State {
    centre: DVec3,
    attitude: DQuat,
    velocity: Velocity,
    angles: Vec<f64>,
    sample: Snapshot,
}

struct Wheel {
    shaft: usize,
    arm: DVec3,
    radius: f64,
    traction: f64,
}

#[derive(Clone)]
struct Velocity {
    linear: DVec3,  // world
    spin: DVec3,    // chassis axes
    // Absolute angular speeds about local Z. Subtract spin.z for a bearing.
    axial: Vec<f64>,
}

struct Mobility {
    translation: f64,
    rotation: DVec3,
    axial: Vec<f64>,
}

#[derive(Clone, Copy, Default)]
struct Jacobian {
    linear: DVec3,
    spin: DVec3,
    shafts: [(usize,f64);2],
}

impl Jacobian {
    fn relative(a: usize, b: usize, j: [f64;2]) -> Self {
        Self { linear:DVec3::ZERO, spin:-DVec3::Z*(j[0]+j[1]), shafts:[(a,j[0]),(b,j[1])] }
    }

    fn speed(self, v: &Velocity) -> f64 {
        self.linear.dot(v.linear)+self.spin.dot(v.spin)
            + self.shafts[0].1*v.axial[self.shafts[0].0]+self.shafts[1].1*v.axial[self.shafts[1].0]
    }

    fn weighted(self, inv: &Mobility) -> Self {
        Self {
            linear:self.linear*inv.translation, spin:self.spin*inv.rotation,
            shafts:self.shafts.map(|(i,j)| (i,j*inv.axial[i])),
        }
    }

    fn add(self, v: &mut Velocity, impulse: f64) {
        v.linear += self.linear*impulse;
        v.spin += self.spin*impulse;
        for (i,j) in self.shafts { v.axial[i] += j*impulse; }
    }
}

struct Row {
    j: Jacobian,
    response: Jacobian,
    mass: f64,
    bias: f64,
    softness: f64,
    impulse: f64,
}

impl Row {
    fn new(j: Jacobian, inv: &Mobility, bias: f64, softness: f64) -> Self {
        let response = j.weighted(inv);
        let diagonal = j.linear.dot(response.linear)+j.spin.dot(response.spin)
            + j.shafts[0].1*response.shafts[0].1+j.shafts[1].1*response.shafts[1].1;
        Self { j,response,mass:1.0/(diagonal+softness),bias,softness,impulse:0.0 }
    }

    fn free(&self,v: &Velocity) -> f64 {
        self.impulse - self.mass*(self.j.speed(v)+self.bias+self.softness*self.impulse)
    }

    fn apply(&mut self,v: &mut Velocity,next: f64) -> f64 {
        let change = next-self.impulse;
        if change != 0.0 { self.response.add(v,change); }
        self.impulse = next;
        change.abs()/self.mass
    }

    fn clamp(&mut self,v: &mut Velocity,lo: f64,hi: f64) -> f64 {
        self.apply(v,self.free(v).clamp(lo,hi))
    }
}

struct Ground {
    normal: Row,
    tangent: [Row;2],
    roll: Row,
}

struct Tooth {
    index: usize,
    teeth: [u32;2],
    tip_mm: [f64;2],
    direction: [f64;2],
    normal: Row,
    tangent: Row,
}

#[derive(Default)]
struct Workspace {
    ground: Vec<Ground>,
    teeth: Vec<Tooth>,
    candidates: Vec<(usize,crate::contact::Constraint)>,
}

impl Ground {
    fn solve(&mut self, v: &mut Velocity, material: Surface) -> f64 {
        let mut err = self.normal.clamp(v,0.0,f64::INFINITY);
        let cap = self.normal.impulse*material.grip;
        let [a,b] = &mut self.tangent;
        // A shared step in the tangent plane makes this a Euclidean
        // projection onto a disk, including at a change of slip direction.
        let rate = 0.84*a.mass.min(b.mass);
        let trial = |r:&Row| r.impulse-rate*(r.j.speed(v)+r.softness*r.impulse);
        let (x,y) = (trial(a),trial(b));
        let length2 = x*x+y*y;
        let scale = if length2>cap*cap { cap/length2.sqrt() } else { 1.0 };
        err = err.max(a.apply(v,x*scale)).max(b.apply(v,y*scale));
        let brake = self.normal.impulse*material.rolling_resistance;
        err.max(self.roll.clamp(v,-brake,brake))
    }
}

impl Vehicle {
    pub fn new(model: &Assembly, mut drive: Drive, frame: Carrier,
               mut bands: Vec<ToothBand>) -> Result<Self,Error> {
        drive.validate(model)?;
        bands.sort_by_key(|b| b.shaft);
        if bands.len()!=drive.shafts.len() || bands.iter().zip(&drive.shafts).any(|(b,s)| {
            let [lo,hi]=b.z_mm;
            b.shaft!=s.id || !super::positive(hi-lo) || !((lo+hi)*0.5).is_finite()
        }) { return Err(Error::InvalidExperiment); }
        if !frame.centre_mm.into_iter().all(f64::is_finite)
            || !frame.inertia_kg_m2.into_iter().all(super::positive)
            || !super::positive(frame.half_track_mm) || !super::positive(frame.tyre_stiffness_n_m)
            || !super::positive(frame.tyre_damping_ns_m) || drive.load.is_none() {
            return Err(Error::InvalidExperiment);
        }
        let centre = DVec3::from_array(frame.centre_mm)*0.001;
        let mut wheels = Vec::new();
        let mut angles = Vec::new();
        for (i,s) in drive.shafts.iter().enumerate() {
            angles.push(s.phase_rad);
            if let Some(t) = s.tyres {
                let [x,y] = model.axis(s.id)?.0.center_mm;
                for z in [-frame.half_track_mm,frame.half_track_mm] {
                    wheels.push(Wheel { shaft:i,arm:DVec3::new(x,y,z)*0.001-centre,
                        radius:t.radius_mm*0.001,traction:t.traction_ns_m*0.5 });
                }
            }
        }
        let k = drive.slot(drive.linkage.crank)-1;
        let origin = model.axis(drive.linkage.crank)?.0.center_mm;
        let links = drive.linkage.solve(origin,angles[k])?;
        let mut gears = Vec::new();
        for (i,p) in drive.interfaces(model)?.iter().enumerate() {
            let [a,b]=p.slots.map(|j| bands[j-1].z_mm);
            let (lo,hi)=(a[0].max(b[0]),a[1].min(b[1]));
            gears.push(Flank { overlap_mm:(hi-lo).max(0.0),
                midplane_mm:if hi>lo { (hi+lo)*0.5 } else { 0.0 },..Default::default() });
            if !p.enabled || hi<=lo { continue; }
            let mut interference = None;
            p.pair.constraints(p.slots.map(|j| angles[j-1]),|c| {
                if c.gap_mm < -1e-8 {
                    interference = Some(Error::InitialInterference {
                        mesh:model.revision().design.meshes[i].id, teeth:c.teeth, depth_mm:-c.gap_mm,
                    });
                }
            });
            if let Some(e) = interference { return Err(e); }
        }
        let sample = Snapshot {
            time_s:0.0,position_mm:frame.centre_mm,orientation_xyzw:DQuat::IDENTITY.to_array(),
            velocity_m_s:[0.0;3],omega_rad_s:[0.0;3],shaft_rad_s:vec![0.0;angles.len()],
            pose:Pose { step:0,angles_rad:drive.shafts.iter().map(|s| (s.id,s.phase_rad)).collect(),links },
            wheels:vec![Patch::default();wheels.len()],
            gears,
            input_j:0.0,slip_j:0.0,rolling_j:0.0,tyre_damping_j:0.0,bearing_j:0.0,brake_j:0.0,
            peak_contact_update_m_s:0.0,peak_brake_update_rad_s:0.0,
        };
        let velocity = Velocity { linear:DVec3::ZERO,spin:DVec3::ZERO,axial:vec![0.0;angles.len()] };
        Ok(Self { model:model.clone(),drive,frame,wheels,bands,initial:sample.pose.clone(),
            state:State {centre,attitude:DQuat::IDENTITY,velocity,angles,sample} })
    }

    pub fn sample(&self) -> &Snapshot { &self.state.sample }
    pub fn initial(&self) -> &Pose { &self.initial }
    pub fn frame(&self) -> Carrier { self.frame }
    pub fn dt(&self) -> f64 { self.drive.dt_s }

    pub fn reset(&mut self) -> Result<(),Error> {
        *self = Self::new(&self.model,self.drive.clone(),self.frame,self.bands.clone())?;
        Ok(())
    }

    /// Reject the whole batch if any step exceeds the numerical guard.
    pub fn advance(&mut self, steps: u32, input: Wrench, material: Surface) -> Result<&Snapshot,Error> {
        material.validate()?;
        if steps>100_000 || !input.force_n.into_iter().chain(input.at_mm).chain(input.torque_nm)
            .all(f64::is_finite) {
            return Err(Error::InvalidExperiment);
        }
        let mut pairs = self.drive.interfaces(&self.model)?;
        for (pair,gear) in pairs.iter_mut().zip(&self.state.sample.gears) {
            pair.enabled &= gear.overlap_mm>0.0;
        }
        let origin = self.model.axis(self.drive.linkage.crank)?.0.center_mm;
        let crank = self.drive.slot(self.drive.linkage.crank);
        let link = Link { drive:&self.drive,origin,crank,rest:self.state.sample.pose.links };
        let mut state = self.state.clone();
        let mut work = Workspace::default();
        state.detect(self,&pairs,&mut work)?;
        for _ in 0..steps {
            state.step(self,&pairs,&link,input,material,&mut work)?;
            state.detect(self,&pairs,&mut work)?;
        }
        self.state = state;
        Ok(&self.state.sample)
    }
}

impl State {
    // Validate every integrated pose before accepting it. Reuse its
    // separating axes on the next step, including across flank changes.
    fn detect(&mut self, rig:&Vehicle, pairs:&[Interface], work:&mut Workspace) -> Result<(),Error> {
        work.candidates.clear();
        for (index,p) in pairs.iter().enumerate() {
            if !p.enabled { continue; }
            let mut problem = None;
            p.pair.constraints(p.slots.map(|j| self.angles[j-1]), |c| {
                let f = &mut self.sample.gears[index];
                f.max_depth_mm = f.max_depth_mm.max(-c.gap_mm);
                if !c.gap_mm.is_finite() || -c.gap_mm>rig.drive.max_depth_mm {
                    problem = Some(Error::ExcessPenetration {
                        step:self.sample.pose.step,mesh:rig.model.revision().design.meshes[index].id,
                        teeth:c.teeth,depth_mm:-c.gap_mm,
                    });
                }
                if c.gap_mm<=0.4 { work.candidates.push((index,c)); }
            });
            if let Some(e) = problem { return Err(e); }
        }
        Ok(())
    }

    fn step(&mut self, rig: &Vehicle, pairs: &[Interface], link: &Link, input: Wrench,
            material: Surface, work: &mut Workspace) -> Result<(),Error> {
        let Workspace { ground,teeth,candidates } = work;
        let d = &rig.drive;
        let dt = d.dt_s;
        let s = &mut self.sample;
        let step = s.pose.step.checked_add(1).ok_or(Error::InvalidMotion)?;
        let k = link.crank-1;
        let a = self.angles[k];
        let terms = link.terms(a)?;
        let load = d.load.ok_or(Error::InvalidExperiment)?;
        let inertia = DVec3::from_array(rig.frame.inertia_kg_m2);
        let mut inv = Mobility {
            translation:1.0/(d.total_kg+material.payload_kg), rotation:inertia.recip(),
            axial:d.shafts.iter().map(|shaft| 1.0/shaft.inertia_kg_m2).collect(),
        };
        inv.axial[k] = 1.0/terms.j;
        let q = self.attitude;
        let n = q.conjugate()*DVec3::Y;
        let force = DVec3::from_array(input.force_n);
        let arm = (DVec3::from_array(input.at_mm)-DVec3::from_array(rig.frame.centre_mm))*0.001;
        let torque = arm.cross(q.conjugate()*force)+DVec3::from_array(input.torque_nm);
        let v = &mut self.velocity;
        let h = inertia*v.spin + DVec3::Z*v.axial.iter().zip(&inv.axial)
            .map(|(speed,inverse)| speed/inverse).sum::<f64>();
        let eps = 1e-5;
        let slope = (link.terms(a+eps)?.j-link.terms(a-eps)?.j)/(2.0*eps);
        let old_spin = v.spin;
        let old_velocity = v.linear;
        v.linear += dt*(force*inv.translation-DVec3::Y*d.gravity_m_s2);
        v.spin += dt*(torque-v.spin.cross(h))*inv.rotation;
        // Reduced linkage inertia and gravitational moment. The carrier
        // centre and its principal inertias are held fixed in body space.
        for (i,shaft) in d.shafts.iter().enumerate() {
            let w = v.axial[i]-old_spin.z;
            let (bias,b) = if i==k {
                (n.y*terms.gravity_torque-n.x*d.gravity_m_s2*terms.h-0.5*slope*w*w,terms.b)
            } else { (0.0,shaft.damping_nm_s) };
            let viscous = b*w/(1.0+dt*b*(inv.axial[i]+inv.rotation.z));
            Jacobian::relative(i,i,[1.0,0.0]).weighted(&inv).add(v,dt*(bias-viscous));
            s.bearing_j += dt*viscous*w;
        }
        let rate = d.linkage.rates(link.origin,terms.pose,1.0).rocker.abs();
        let external = material.rocker_brake_nm*rate;
        let limit = dt*(load.crank_friction_nm+external);
        let mut dry = Row::new(Jacobian::relative(k,k,[1.0,0.0]),&inv,0.0,0.0);
        let down = -DVec3::new(n.x,n.y,0.0).normalize_or_zero();
        if down == DVec3::ZERO || n.y<=0.0 { return Err(Error::UnresolvedStep(step)); }
        let forward = DVec3::Z.cross(down);
        let side = n.cross(forward);
        ground.clear();
        for (wheel,out) in rig.wheels.iter().zip(&mut s.wheels) {
            let radial = down*wheel.radius;
            let r = wheel.arm+radial;
            let gap = self.centre.y+n.dot(r);
            out.gap_mm = gap*1000.0;
            let i = wheel.shaft;
            let j = |dir| {
                let mut row = Jacobian::relative(i,i,[radial.cross(dir).z,0.0]);
                row.linear = q*dir;
                row.spin += r.cross(dir);
                row
            };
            let spring = rig.frame.tyre_stiffness_n_m;
            let damping = rig.frame.tyre_damping_ns_m+dt*spring;
            let bias = if gap>0.0 { gap/dt } else { gap*spring/damping };
            ground.push(Ground {
                normal:Row::new(j(n),&inv,bias,1.0/(dt*damping)),
                tangent:[forward,side].map(|dir| Row::new(j(dir),&inv,0.0,1.0/(dt*wheel.traction))),
                roll:Row::new(Jacobian::relative(i,i,[wheel.radius,0.0]),&inv,0.0,0.0),
            });
        }
        teeth.clear();
        for gear in &mut s.gears {
            gear.load_n = 0.0;
            gear.active.clear();
        }
        for &(index,ref c) in candidates.iter() {
            let [i,j] = pairs[index].slots.map(|x| x-1);
            let bias = (c.gap_mm.max(0.0)+0.15*c.gap_mm.min(0.0))*0.001/dt;
            teeth.push(Tooth { index,teeth:c.teeth,
                tip_mm:c.tip_mm,direction:c.normal_on_second,
                normal:Row::new(Jacobian::relative(i,j,c.jacobian_m),&inv,bias,0.0),
                tangent:Row::new(Jacobian::relative(i,j,c.sliding_m),&inv,0.0,0.0),
            });
        }
        let mut error = 0.0_f64;
        let mut angular = 0.0_f64;
        for _ in 0..144 {
            angular = dry.clamp(v,-limit,limit);
            error = 0.0;
            for patch in ground.iter_mut() { error = error.max(patch.solve(v,material)); }
            for t in teeth.iter_mut() {
                error = error.max(t.normal.clamp(v,0.0,f64::INFINITY));
                let cap = t.normal.impulse*material.flank_friction;
                error = error.max(t.tangent.clamp(v,-cap,cap));
            }
            if error<2e-7 && angular<1e-5 { break; }
        }
        if !v.linear.is_finite() || !v.spin.is_finite() || !error.is_finite() || !angular.is_finite()
            || v.spin.length()*dt>0.04 || v.linear.length()*dt>0.001 {
            return Err(Error::UnresolvedStep(step));
        }
        s.peak_contact_update_m_s = s.peak_contact_update_m_s.max(error);
        s.peak_brake_update_rad_s = s.peak_brake_update_rad_s.max(angular);
        s.input_j += 0.5*dt*(force.dot(v.linear+old_velocity)+torque.dot(v.spin+old_spin));
        if limit>0.0 {
            let work = (-dry.impulse*dry.j.speed(v)).max(0.0);
            s.brake_j += work*(dt*external/limit);
            s.bearing_j += work*(dt*load.crank_friction_nm/limit);
        }
        for (out,g) in s.wheels.iter_mut().zip(ground) {
            out.normal_n = g.normal.impulse/dt;
            if out.gap_mm<=0.0 && out.normal_n>0.0 {
                s.tyre_damping_j += dt*rig.frame.tyre_damping_ns_m*g.normal.j.speed(v).powi(2);
            }
            out.traction_n = g.tangent.each_ref().map(|row| row.impulse/dt);
            out.slip_m_s = g.tangent.each_ref().map(|row| row.j.speed(v));
            out.slip_mm += out.slip_m_s[0].hypot(out.slip_m_s[1])*dt*1000.0;
            s.slip_j += (-g.tangent.iter().map(|r| r.impulse*r.j.speed(v)).sum::<f64>()).max(0.0);
            s.rolling_j += (-g.roll.impulse*g.roll.j.speed(v)).max(0.0);
        }
        for t in teeth.iter().filter(|t| t.normal.impulse>0.0) {
            let f = &mut s.gears[t.index];
            let ds = t.tangent.j.speed(v);
            let [x,y]=t.direction;
            let normal=t.normal.impulse/dt;
            let drag=t.tangent.impulse/dt;
            f.active.push(Contact {
                teeth:t.teeth, point_mm:[t.tip_mm[0],t.tip_mm[1],f.midplane_mm],
                force_on_second_n:[normal*x-drag*y,normal*y+drag*x,0.0],
                normal_n:normal,line_load_n_mm:normal/f.overlap_mm,
            });
            f.last_teeth = Some(t.teeth);
            f.load_n += t.normal.impulse/dt;
            f.peak_n = f.peak_n.max(f.load_n);
            f.impulse_ns += t.normal.impulse;
            f.sliding_mm += ds.abs()*dt*1000.0;
            f.friction_j += (-ds*t.tangent.impulse).max(0.0);
            f.wear_mm3 += material.wear_coefficient*t.normal.impulse*ds.abs()*1000.0
                /material.hardness_mpa;
        }
        self.centre += v.linear*dt;
        self.attitude = (q*DQuat::from_scaled_axis(v.spin*dt)).normalize();
        for i in 0..self.angles.len() {
            let w = v.axial[i]-v.spin.z;
            let delta = dt*w;
            if !delta.is_finite() || delta.abs()>0.005 {
                return Err(Error::UnresolvedStep(step));
            }
            self.angles[i] += delta;
            s.pose.angles_rad[i].1 = self.angles[i];
            s.shaft_rad_s[i] = w;
        }
        s.time_s = f64::from(step)*dt;
        s.pose.step = step;
        s.pose.links = link.terms(self.angles[k])?.pose;
        s.position_mm = (self.centre*1000.0).to_array();
        s.orientation_xyzw = self.attitude.to_array();
        s.velocity_m_s = v.linear.to_array();
        s.omega_rad_s = v.spin.to_array();
        Ok(())
    }
}
