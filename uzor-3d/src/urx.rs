//! Optional URX bridges. The application maps its named visual parts to
//! mechanical anchors. Renderer order, camera and tessellation are view state.

use crate::contact::Profile;
use crate::motion::{Pose, Take};
use crate::rolling::RollingTake;
use crate::{Assembly, Error, OccurrenceId, Revision};
use std::collections::BTreeMap;
use std::sync::Arc;
use uzor_urx_3d::{MeshLit, MeshPbr, Node, PerspectiveCamera, Quat, Scene3D, Vec3, VertexPbr};
use uzor_urx_physics::{Body, Collider, PhysicsWorld};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Chassis,
    Shaft(OccurrenceId),
    Rod,
    Rocker,
}

/// All rest nodes must be in the take's world frame at its first sample.
/// Scales and offsets from the pivot are preserved across the entire take.
pub struct Playback<'a> {
    motion: Motion<'a>,
    model: &'a Assembly,
    units_per_mm: f32,
}

enum Motion<'a> {
    Ideal(&'a Take),
    Rolling(&'a RollingTake),
    #[cfg(feature = "spatial")]
    Live(&'a crate::rolling::spatial::Vehicle),
}

impl<'a> Playback<'a> {
    pub fn new(model: &'a Assembly, take: &'a Take, units_per_mm: f32) -> Result<Self, Error> {
        if !units_per_mm.is_normal() || units_per_mm < 0.0 { return Err(Error::InvalidProjection); }
        take.replay(model)?;
        Ok(Self { motion: Motion::Ideal(take), model, units_per_mm })
    }

    /// Validate the coupled trajectory against the assembly before binding
    /// any URX nodes. Subsequent seeks reuse the immutable take.
    pub fn rolling(model: &'a Assembly, take: &'a RollingTake, units_per_mm: f32) -> Result<Self, Error> {
        if !units_per_mm.is_normal() || units_per_mm < 0.0 { return Err(Error::InvalidProjection); }
        take.replay(model)?;
        Ok(Self { motion: Motion::Rolling(take), model, units_per_mm })
    }

    /// Two local poses from one vehicle. Zero denotes assembly and one
    /// denotes the current step. Apply the spatial carrier after place_local.
    #[cfg(feature = "spatial")]
    pub fn live(vehicle: &'a crate::rolling::spatial::Vehicle, units_per_mm:f32) -> Result<Self,Error> {
        if !units_per_mm.is_normal() || units_per_mm < 0.0 { return Err(Error::InvalidProjection); }
        Ok(Self { motion:Motion::Live(vehicle),model:&vehicle.model,units_per_mm })
    }

    fn sample(&self, index: usize) -> Result<(&Pose, f64), Error> {
        match self.motion {
            #[cfg(feature = "spatial")]
            Motion::Live(v) => [v.initial(),&v.sample().pose].get(index).map(|p| (*p,0.0)),
            Motion::Ideal(t) => t.samples.get(index).map(|p| (p,0.0)),
            Motion::Rolling(t) => t.frames.get(index).map(|f| (&f.pose,f.x_mm)),
        }.ok_or(Error::InvalidProjection)
    }

    fn pivot(&self, anchor: Anchor, pose: &Pose) -> Result<(Vec3, f64), Error> {
        let link = match self.motion {
            #[cfg(feature = "spatial")]
            Motion::Live(v) => v.drive.linkage,
            Motion::Ideal(t) => t.rig.linkage,
            Motion::Rolling(t) => {
                if anchor == Anchor::Rod && t.drive.load.is_none() { return Err(Error::InvalidProjection); }
                t.drive.linkage
            }
        };
        let ([x, y], angle) = match anchor {
            Anchor::Chassis => ([0.0,0.0], 0.0),
            Anchor::Rod => (pose.links.crank_pin_mm, pose.links.rod_rad),
            Anchor::Rocker => (link.pivot_mm, pose.links.rocker_rad),
            Anchor::Shaft(id) => {
                let (axis, _) = self.model.axis(id)?;
                let slot = pose.angles_rad.binary_search_by_key(&id, |p| p.0)
                    .map_err(|_| Error::MissingOccurrence(id))?;
                (axis.center_mm, pose.angles_rad[slot].1)
            }
        };
        Ok((Vec3::new(x as f32, y as f32, 0.0) * self.units_per_mm, angle))
    }

    /// Always transform the rest node. Random seeking has no accumulated drift.
    pub fn place(&self, rest: &Node, anchor: Anchor, index: usize) -> Result<Node, Error> {
        let mut node = self.place_local(rest,anchor,index)?;
        let x = self.sample(index)?.1 - self.sample(0)?.1;
        node.translation.x += x as f32 * self.units_per_mm;
        if !node.translation.is_finite() { return Err(Error::InvalidProjection); }
        Ok(node)
    }

    /// Keep subassemblies in their chassis frame when exporting a moving
    /// parent. This avoids losing contact precision to long travel in f32.
    pub fn place_local(&self, rest: &Node, anchor: Anchor, index: usize) -> Result<Node, Error> {
        let sample = self.sample(index)?.0;
        let rest_pose = self.sample(0)?.0;
        let (origin, angle0) = self.pivot(anchor, rest_pose)?;
        let (target, angle) = self.pivot(anchor, sample)?;
        let (s,c) = ((angle-angle0)*0.5).sin_cos();
        let rotation = Quat::from_xyzw(0.0,0.0,s as f32,c as f32);
        let mut node = rest.clone();
        node.translation = target + rotation * (rest.translation - origin);
        // The shaft model has no axial displacement. Preserve the layer
        // exactly even when the f32 quaternion is a few ulps off unit length.
        node.translation.z = rest.translation.z;
        node.rotation = rotation * rest.rotation;
        if !node.translation.is_finite() || !node.rotation.is_finite() {
            return Err(Error::InvalidProjection);
        }
        Ok(node)
    }
}

/// Candidate shaft pairs from URX sphere bounds in the XY plane. This is a
/// disposable display proxy. A positive hit says nothing about tooth contact.
pub fn proxy_pairs(model: &Assembly, profiles: &[Profile]) -> Result<Vec<[OccurrenceId; 2]>, Error> {
    let mut world = PhysicsWorld::new();
    let mut ids = BTreeMap::new();
    for axis in &model.revision().design.occurrences {
        let mut matching = profiles.iter().filter(|p| p.part == axis.part);
        let profile = matching.next().ok_or(Error::InvalidProfile(axis.part))?;
        if matching.next().is_some() { return Err(Error::InvalidProfile(axis.part)); }
        let points = profile.tooth(model.axis(axis.id)?.1)?;
        let r = points.iter().map(|p| p[0].hypot(p[1])).fold(0.0, f64::max) as f32;
        let [x, y] = axis.center_mm;
        let pos = Vec3::new(x as f32, y as f32, 0.0);
        if !pos.is_finite() || !r.is_normal() { return Err(Error::InvalidProjection); }
        let key = world.fresh_id();
        world.add(Body::kinematic(key, Collider::sphere(r), pos));
        ids.insert(key, axis.id);
    }
    Ok(world.find_contacts().iter().map(|c| [ids[&c.a], ids[&c.b]]).collect())
}

/// A drawing plane at Z = 0, right-handed Y up. Camera units are explicit.
#[derive(Clone, Copy)]
pub struct Viewport {
    pub camera: PerspectiveCamera,
    pub size_px: [f32; 2],
    pub units_per_mm: f32,
}

impl Viewport {
    fn valid(&self) -> bool {
        self.size_px.into_iter().chain([self.units_per_mm]).all(|x| x.is_normal() && x > 0.0)
    }

    pub fn project(&self, [x, y]: [f64; 2]) -> Option<[f32; 2]> {
        if !self.valid() { return None; }
        let p = Vec3::new(x as f32, y as f32, 0.0) * self.units_per_mm;
        let clip = self.camera.view_proj() * p.extend(1.0);
        if !clip.is_finite() || clip.w <= 0.0 { return None; }
        let ndc = clip / clip.w;
        if !(0.0..=1.0).contains(&ndc.z) || ndc.x.abs() > 1.0 || ndc.y.abs() > 1.0 {
            return None;
        }
        Some([(1.0 + ndc.x) * self.size_px[0] * 0.5, (1.0 - ndc.y) * self.size_px[1] * 0.5])
    }

    pub fn unproject(&self, [x, y]: [f32; 2]) -> Option<[f64; 2]> {
        if !self.valid() { return None; }
        let inv = self.camera.view_proj().inverse();
        let ndc = Vec3::new(2.0 * x / self.size_px[0] - 1.0, 1.0 - 2.0 * y / self.size_px[1], 0.0);
        let a = inv.project_point3(ndc);
        let b = inv.project_point3(ndc + Vec3::Z);
        let t = -a.z / (b.z - a.z);
        let p = a.lerp(b, t) / self.units_per_mm;
        if !(0.0..=1.0).contains(&t) || !p.is_finite() { return None; }
        Some([p.x.into(), p.y.into()])
    }

    /// Hit test the same projected centre handles that are visible. Withhold
    /// ownership when two projected handles are equally close.
    pub fn pick(&self, revision: &Revision, at: [f32; 2], radius_px: f32) -> Option<OccurrenceId> {
        if !radius_px.is_normal() || radius_px < 0.0
            || at.iter().zip(self.size_px).any(|(&v, size)| !(0.0..size).contains(&v)) {
            return None;
        }
        let mut nearest = f32::INFINITY;
        let mut hit = None;
        for axis in &revision.design.occurrences {
            let Some([x, y]) = self.project(axis.center_mm) else { continue };
            let distance = (x - at[0]).hypot(y - at[1]);
            if distance <= radius_px && distance <= nearest {
                hit = if distance == nearest { None } else { Some(axis.id) };
                nearest = distance;
            }
        }
        hit
    }

    /// Add shared pitch rings and axis markers. The caller supplies the
    /// colours, stroke width in world units and tessellation budget.
    pub fn guides(
        &self, model: &Assembly, slices: u32, stroke: f32,
        pitch: [f32; 4], marker: [f32; 4],
    ) -> Result<Scene3D, Error> {
        if !self.valid() || !(8..=4096).contains(&slices) || !stroke.is_normal() || stroke < 0.0 {
            return Err(Error::InvalidProjection);
        }
        let mut scene = Scene3D::new();
        let mut rings = BTreeMap::new();
        let handle = Arc::new(MeshLit::sphere(stroke * 3.0, 8, 16, marker));
        for axis in &model.revision().design.occurrences {
            let (_, gear) = model.axis(axis.id)?;
            let radius = (gear.module_mm * f64::from(gear.teeth) * 0.5) as f32 * self.units_per_mm;
            let [x, y] = axis.center_mm;
            let p = Vec3::new(x as f32, y as f32, 0.0) * self.units_per_mm;
            if !radius.is_normal() || !p.is_finite() { return Err(Error::InvalidProjection); }
            let ring = rings.entry(axis.part).or_insert_with(|| {
                Arc::new(MeshLit::torus(radius, stroke, slices, 8, pitch))
            });
            scene.push(Node::new_lit(Arc::clone(ring)).with_translation(p)
                .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
            scene.push(Node::new_lit(Arc::clone(&handle)).with_translation(p));
        }
        Ok(scene)
    }
}

/// Extrude a repeated tooth section about +Z. This display mesh joins adjacent
/// roots by chords and uses a radial chamfer. The polygonal bore and bevel
/// must not be used as evidence for analytic fit or tooth clearance.
pub fn gear_mesh(
    gear: &crate::SpurGear, profile: &Profile, bore_mm: f64, thickness_mm: f64,
    chamfer_mm: f64, bore_sides: u32,
) -> Result<MeshPbr, Error> {
    use std::f64::consts::TAU;
    let invalid = Error::InvalidProfile(gear.id);
    let tooth = profile.tooth(gear)?;
    let bore = bore_mm * 0.5;
    let half = thickness_mm * 0.5;
    if !bore.is_normal() || bore <= 0.0 || !half.is_normal() || half <= chamfer_mm
        || !chamfer_mm.is_finite() || chamfer_mm < 0.0 || !(8..=4096).contains(&bore_sides) {
        return Err(invalid);
    }
    let point = |theta: f64, r: f64, z: f64| {
        Vec3::new((r*theta.cos()) as f32, (r*theta.sin()) as f32, z as f32)
    };
    let pitch = TAU / f64::from(gear.teeth);
    let start = -pitch * 0.5;
    // The bore has its own angular grid. Flank edits cannot distort it.
    let mut inner = Vec::new();
    for i in 0..bore_sides {
        let t = start + TAU * f64::from(i) / f64::from(bore_sides);
        inner.push((t,[point(t,bore,-half),point(t,bore,half)]));
    }
    let mut outer = Vec::new();
    for i in 0..gear.teeth {
        for (&[x,y], sample) in tooth.iter().zip(&profile.flank) {
            let r = x.hypot(y);
            if r <= bore + chamfer_mm { return Err(invalid); }
            let t = pitch * (f64::from(i) + sample[0]);
            outer.push((t,[
                point(t,r-chamfer_mm,-half),point(t,r,-half+chamfer_mm),
                point(t,r,half-chamfer_mm),point(t,r-chamfer_mm,half),
            ]));
        }
    }
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut face = |p: &[Vec3]| -> Result<(), Error> {
        let edge = p[1] - p[0];
        let normal = edge.cross(p[2] - p[0]).normalize();
        let tangent = edge.normalize().extend(1.0).to_array();
        if !normal.is_finite() { return Err(Error::InvalidProfile(gear.id)); }
        let n = vertices.len() as u32;
        for (&v,uv) in p.iter().zip([[0.,0.],[1.,0.],[1.,1.],[0.,1.]]) {
            vertices.push(VertexPbr::new(v,normal,tangent,uv));
        }
        indices.extend([n,n+1,n+2]);
        if p.len() == 4 { indices.extend([n,n+2,n+3]); }
        Ok(())
    };
    // Merge the two angular sequences, closing the annular caps one
    // triangle at a time. Reject folded caps on excessively thin stock.
    let (mut i,mut j) = (0,0);
    while i < outer.len() || j < inner.len() {
        let a = outer[i % outer.len()].1;
        let b = inner[j % inner.len()].1;
        let oi = (i+1) % outer.len();
        let ij = (j+1) % inner.len();
        let next_a = outer[oi].0 + if oi == 0 { TAU } else { 0.0 };
        let next_b = inner[ij].0 + if ij == 0 { TAU } else { 0.0 };
        let (top, bottom) = if i < outer.len() && (j == inner.len() || next_a <= next_b) {
            let c = outer[oi].1;
            for k in 0..3 {
                if k != 1 && chamfer_mm == 0.0 { continue; }
                face(&[a[k],c[k],c[k+1],a[k+1]])?;
            }
            i += 1;
            (c[3], c[0])
        } else {
            let c = inner[ij].1;
            face(&[c[0],b[0],b[1],c[1]])?;
            j += 1;
            (c[1], c[0])
        };
        if (a[3]-b[1]).cross(top-b[1]).z <= 0.0 { return Err(invalid); }
        face(&[b[1],a[3],top])?;
        face(&[b[0],bottom,a[0]])?;
    }
    Ok(MeshPbr::new(vertices,indices))
}
