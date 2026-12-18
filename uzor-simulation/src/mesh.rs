//! Freehand asset compiler. A spine makes tapered tubes. A painted silhouette
//! supplies the support and thickness of a deterministic field of leaf clusters.
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;
use crate::contact::P;
use crate::texture::noise;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Tree {
    pub root: P,
    pub height: f64,
    pub seed: u32,
    /// Local XY sketch in a six-unit square centred horizontally on the root.
    pub trunk: Vec<P>,
    pub crown: Vec<P>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn triangles(&self) -> impl Iterator<Item = [Vertex; 3]> + '_ {
        self.indices.chunks_exact(3).map(|i| [i[0],i[1],i[2]].map(|j| self.vertices[j as usize]))
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.vertices.iter().fold((Vec3::splat(f32::INFINITY),Vec3::splat(f32::NEG_INFINITY)),
            |(lo,hi),v| (lo.min(v.position),hi.max(v.position)))
    }

    #[cfg(feature = "urx")]
    pub fn urx(&self) -> uzor_urx_3d::MeshUv {
        use uzor_urx_3d::{MeshUv, VertexUv};
        MeshUv { indices: self.indices.clone(), vertices: self.vertices.iter().map(|v| {
            VertexUv::new(v.position, v.normal, v.uv)
        }).collect() }
    }

    // Emit flat normals so a hard turn in a ring remains a crease under light.
    fn face(&mut self, p: [Vec3;3], uv: [[f32;2];3], outside: Vec3) {
        let n = (p[1]-p[0]).cross(p[2]-p[0]).normalize_or_zero();
        if n == Vec3::ZERO { return; }
        let flip = n.dot(outside) < 0.;
        let normal = if flip { -n } else { n };
        for i in if flip { [0,2,1] } else { [0,1,2] } {
            self.indices.push(self.vertices.len() as u32);
            self.vertices.push(Vertex { position: p[i], normal, uv: uv[i] });
        }
    }

    /// Closed tapered tube. The left quarter of the atlas is reserved for bark.
    pub fn tube(&mut self, a: Vec3, b: Vec3, ra: f32, rb: f32) {
        let axis = (b-a).normalize_or_zero();
        if axis == Vec3::ZERO { return; }
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        let ring = |i: usize| {
            let t = i as f32 * TAU / 8.;
            u*t.cos() + v*t.sin()
        };
        for i in 0..8 {
            let (n,m) = (ring(i), ring(i+1));
            let (p,q,r,s) = (a+n*ra, a+m*ra, b+m*rb, b+n*rb);
            let x = 0.006 + i as f32 * 0.029;
            let y = x + 0.029;
            self.face([p,q,r], [[x,1.],[y,1.],[y,0.]], n);
            self.face([p,r,s], [[x,1.],[y,0.],[x,0.]], n);
            self.face([a,p,q], [[0.08,0.4];3], -axis);
            self.face([b,r,s], [[0.1,0.6];3], axis);
        }
    }

    fn cluster(&mut self, center: Vec3, size: Vec3, seed: u32) {
        let phase = noise(seed, 1, 2) * TAU;
        let u = 0.26 + 0.46 * noise(seed, 3, 5);
        let v = 0.55 * noise(seed, 6, 8);
        let at = |i: usize, j: usize| {
            let k = i % 7;
            let a = k as f32 * TAU / 7. + phase + j as f32 * 0.41;
            let y = j as f32 * 0.5 - 1.;
            let rho = (1. - y*y).sqrt() * (0.76 + 0.42 * noise(seed, k as i32, j as i32));
            let point = center + size * Vec3::new(rho * a.cos(), y, rho * a.sin());
            (point,[u + i as f32 * 0.038, v + (4-j) as f32 * 0.11])
        };
        for i in 0..7 {
            for j in 0..4 {
                let (a,t) = at(i,j);
                let (b,s) = at(i+1,j);
                let (c,r) = at(i+1,j+1);
                let (d,q) = at(i,j+1);
                self.face([a,b,c], [t,s,r], (a+b+c)/3.-center);
                self.face([a,c,d], [t,r,q], (a+c+d)/3.-center);
            }
        }
    }
}

/// Signed distance to a closed contour. Positive in the even-odd interior.
pub fn clearance(p: P, contour: &[P]) -> f64 {
    let mut inside = false;
    let mut best = f64::INFINITY;
    for (&a,&b) in contour.iter().zip(contour.iter().cycle().skip(1)) {
        let d = b-a;
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + d.0*(p.1-a.1)/d.1 { inside = !inside; }
        let t = ((p-a).dot(d) / d.dot(d).max(1e-12)).clamp(0.,1.);
        best = best.min((p-a-d*t).len());
    }
    if inside { best } else { -best }
}

impl Tree {
    pub fn build(&self) -> Result<Mesh, &'static str> {
        if !(2..=128).contains(&self.trunk.len()) || !(3..=512).contains(&self.crown.len())
            || !(2.0..=10.).contains(&self.height) || !self.root.0.is_finite() || !self.root.1.is_finite()
            || self.root.0.abs() > 256. || self.root.1.abs() > 256.
            || self.trunk.iter().chain(&self.crown).any(|p| !(0.0..=6.).contains(&p.1)
                || !(-3.0..=3.).contains(&p.0))
            || self.trunk[0] != P(0.,0.) || self.trunk.last().unwrap().1 < 0.6 {
            return Err("invalid tree sketch");
        }
        let mut mesh = Mesh::default();
        let scale = self.height as f32 / 6.;
        let point = |p: P| Vec3::new(p.0 as f32, p.1 as f32 * scale, 0.);
        let width = |p: P| 0.055 + 0.20 * (1.-p.1 as f32/6.).powi(2);
        for ab in self.trunk.windows(2) {
            mesh.tube(point(ab[0]),point(ab[1]),width(ab[0]),width(ab[1]));
        }
        let mut count = 0;
        let tip = point(*self.trunk.last().unwrap());
        for i in 0..18 {
            for j in 0..18 {
                let seed = self.seed.wrapping_add((18*i+j) as u32);
                let rand = |n| noise(seed, n, 91);
                let p = P(-3. + (i as f64 + 0.2 + 0.6 * rand(0) as f64)/3.,
                    (j as f64 + 0.2 + 0.6 * rand(1) as f64)/3.);
                let distance = clearance(p, &self.crown) as f32;
                if distance < 0. { continue; }
                let radius = 0.235 + rand(2) * 0.16 + distance.min(1.) * 0.17;
                let half_depth = (0.24 + distance * 0.92).min(1.7);
                let mut center = point(p) + Vec3::Z * ((rand(3)-0.5) * half_depth * 0.75);
                let extent = Vec3::new(radius, radius*scale, half_depth);
                center.y = center.y.max(extent.y);
                mesh.cluster(center, extent, seed);
                if count % 8 == 0 {
                    let bend = tip.lerp(center,0.52) - Vec3::Y * 0.14;
                    mesh.tube(tip,bend,0.085,0.055);
                    mesh.tube(bend,center,0.055,0.022);
                }
                count += 1;
            }
        }
        if count < 2 { return Err("crown area too small"); }
        Ok(mesh)
    }
}
