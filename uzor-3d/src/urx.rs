//! Optional URX bridges. The application maps its named visual parts to
//! mechanical anchors. Renderer order, camera and tessellation are view state.

use crate::contact::Profile;
use crate::motion::{Pose, Take};
use crate::{Assembly, Error, OccurrenceId, Revision};
use std::collections::BTreeMap;
use std::sync::Arc;
use uzor_urx_3d::{MeshLit, Node, PerspectiveCamera, Quat, Scene3D, Vec3};
use uzor_urx_physics::{Body, Collider, PhysicsWorld};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Shaft(OccurrenceId),
    Rod,
    Rocker,
}

/// All rest nodes must be in the take's world frame at its first sample.
/// Scales and offsets from the pivot are preserved across the entire take.
pub struct Playback<'a> {
    take: &'a Take,
    model: &'a Assembly,
    units_per_mm: f32,
}

impl<'a> Playback<'a> {
    pub fn new(model: &'a Assembly, take: &'a Take, units_per_mm: f32) -> Result<Self, Error> {
        if !units_per_mm.is_normal() || units_per_mm < 0.0 { return Err(Error::InvalidProjection); }
        take.replay(model)?;
        Ok(Self { take, model, units_per_mm })
    }

    fn pivot(&self, anchor: Anchor, pose: &Pose) -> Result<(Vec3, f64), Error> {
        let ([x, y], angle) = match anchor {
            Anchor::Rod => (pose.links.crank_pin_mm, pose.links.rod_rad),
            Anchor::Rocker => (self.take.rig.linkage.pivot_mm, pose.links.rocker_rad),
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
        let sample = self.take.samples.get(index).ok_or(Error::InvalidProjection)?;
        let (origin, angle0) = self.pivot(anchor, &self.take.samples[0])?;
        let (target, angle) = self.pivot(anchor, sample)?;
        let rotation = Quat::from_rotation_z((angle - angle0) as f32);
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
