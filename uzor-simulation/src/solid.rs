//! Low-poly modelling primitives. Coordinates are local, Y up. One material
//! group per surface, shared by the software preview, URX and interchange.
use std::{collections::BTreeMap, f32::consts::{PI, TAU}};
pub use glam::{Vec3, Quat};
use crate::mesh::{Mesh,Vertex};

#[derive(Default)]
pub struct Solid(pub BTreeMap<String, Mesh>);

pub fn radial(angle: f32) -> Vec3 { Vec3::new(angle.cos(),0.,-angle.sin()) }

impl Solid {
    /// A convex polygon in counter-clockwise order, with a flat normal per triangle.
    pub fn face(&mut self, p: &[Vec3], material: &str) {
        if p.len() < 3 { return; }
        let m = self.0.entry(material.to_owned()).or_default();
        for edge in p[1..].windows(2) {
            let normal = (edge[0]-p[0]).cross(edge[1]-p[0]).normalize_or_zero();
            if normal == Vec3::ZERO { continue; }
            for position in [p[0],edge[0],edge[1]] {
                m.indices.push(m.vertices.len() as u32);
                m.vertices.push(Vertex { position,normal,uv:[0.,0.] });
            }
        }
    }

    pub fn skin(&mut self, a: &[Vec3], b: &[Vec3], material: &str) {
        assert_eq!(a.len(),b.len());
        for i in 0..a.len() {
            let j = (i+1)%a.len();
            self.face(&[a[i],a[j],b[j],b[i]],material);
        }
    }

    /// Sweep a ring of arbitrary rays through a sequence of height, scale and surface triples.
    pub fn loft(&mut self, center: Vec3, rays: &[Vec3], profile: &[(f32,f32,&str)]) {
        let mut last = vec![];
        for &(height,scale,color) in profile {
            let ring: Vec<_> = rays.iter().map(|d|center+*d*scale+Vec3::Y*height).collect();
            if last.is_empty() {
                self.face(&ring.iter().rev().copied().collect::<Vec<_>>(),color);
            } else {
                self.skin(&last,&ring,color);
            }
            last = ring;
        }
        if let Some(top) = profile.last() { self.face(&last,top.2); }
    }

    pub fn lathe(&mut self, center: Vec3, radius: f32, profile: &[(f32,f32,&str)], n: usize, depth: f32) {
        let rays: Vec<_> = (0..n).map(|i|radial(TAU*i as f32/n as f32)*radius*Vec3::new(1.,1.,depth)).collect();
        self.loft(center,&rays,profile);
    }

    pub fn orb(&mut self, p: Vec3, radius: f32, key: &str, n: usize, height: f32, depth: f32) {
        let rings = [-1.42_f32,-0.83,-0.25,0.25,0.83,1.42].map(|a|(radius*height*a.sin(),a.cos(),key));
        self.lathe(p,radius,&rings,n,depth);
    }

    pub fn rod(&mut self, a: Vec3, b: Vec3, start: f32, end: f32, n: usize, key: &str) {
        let Some(w) = (b-a).try_normalize() else { return };
        let u = w.any_orthonormal_vector();
        let v = w.cross(u);
        let ring = |p,r| (0..n).map(|i| {
            let (s,c) = (TAU*i as f32/n as f32).sin_cos();
            p+(u*c+v*s)*r
        }).collect::<Vec<Vec3>>();
        let mut low = ring(a,start);
        let high = ring(b,end);
        self.skin(&low,&high,key);
        self.face(&high,key);
        low.reverse();
        self.face(&low,key);
    }

    pub fn panel(&mut self, p: Vec3, size: [f32;3], yaw: f32, key: &str) {
        let [width,depth,height] = size;
        let x = radial(yaw)*width*0.5;
        let z = radial(yaw+PI*0.5)*depth*0.5;
        self.loft(p,&[-x-z,x-z,x+z,-x+z],&[(-height*0.5,1.,key),(height*0.5,1.,key)]);
    }

    pub fn ribbon(&mut self, p: Vec3, axis: Vec3, width: f32, arc: [f32;2], sides: [&str;2], sections: usize, split: bool) {
        if sections == 0 { return; }
        let side = Vec3::Y.cross(axis).normalize_or_zero();
        let mut prev = [p;3];
        for i in 0..=sections {
            let t = i as f32 / sections as f32;
            let mut w = width*(0.008+(t*PI).sin().max(0.).powf(0.72));
            if split && i%3==2 { w *= 0.5; }
            let v = p+axis*t+Vec3::Y*(arc[0]*t-arc[1]*t*t);
            let row = [v+side*w,v+Vec3::Y*w*0.47,v-side*w];
            if i>0 {
                for j in 0..2 {
                    self.face(&[prev[j+1],row[j+1],row[j],prev[j]],sides[j]);
                }
            }
            prev = row;
        }
    }
}
