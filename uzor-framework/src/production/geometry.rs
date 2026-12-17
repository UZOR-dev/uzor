//! Procedural contours for composition. The caller supplies a closed spine
//! sampled at the current time. A flat stroke and a swept solid can share
//! the same centre line, widths and animation. No renderer or OS required.

use std::f32::consts::TAU;
use std::ops::{Add,Mul,Sub};

/// Three-dimensional point or vector in object coordinates.
#[derive(Clone,Copy,Debug,Default,PartialEq)]
pub struct V3(pub f32,pub f32,pub f32);

impl Add for V3{
    type Output=Self;
    #[inline]
    fn add(self,b:Self)->Self{Self(self.0+b.0,self.1+b.1,self.2+b.2)}
}
impl Sub for V3{
    type Output=Self;
    #[inline]
    fn sub(self,b:Self)->Self{Self(self.0-b.0,self.1-b.1,self.2-b.2)}
}
impl Mul<f32> for V3{
    type Output=Self;
    #[inline]
    fn mul(self,t:f32)->Self{Self(self.0*t,self.1*t,self.2*t)}
}
impl V3{
    /// Scalar product.
    #[inline]
    pub fn dot(self,b:Self)->f32{self.0*b.0+self.1*b.1+self.2*b.2}
    /// Oriented area.
    #[inline]
    pub fn cross(self,b:Self)->Self{
        Self(self.1*b.2-self.2*b.1,self.2*b.0-self.0*b.2,self.0*b.1-self.1*b.0)
    }
    /// Normalize, returning zero for a degenerate input vector.
    #[inline]
    pub fn unit(self)->Self{
        let d=self.dot(self);
        if d>1e-16 && d.is_finite(){self*(1./d.sqrt())}else{Self::default()}
    }
    /// Linear interpolation, also useful for RGB values.
    #[inline]
    pub fn mix(self,b:Self,t:f32)->Self{self+(b-self)*t}
}

/// A cubic segment. Joining its final point to the next start leaves the
/// sampling density independent of the number of segments.
pub fn cubic([a,b,c,d]:[V3;4],t:f32)->V3{
    let (u,v,w)=(a.mix(b,t),b.mix(c,t),c.mix(d,t));
    u.mix(v,t).mix(v.mix(w,t),t)
}

/// A point on a closed path, with an elliptical cross section and local roll.
#[derive(Clone,Copy,Debug)]
pub struct Section{
    /// Centre in object coordinates.
    pub center:V3,
    /// Two positive half axes. The first is also the half width of a stroke.
    pub radii:[f32;2],
    /// Local rotation in radians around the direction of travel.
    pub roll:f32,
}

/// Indexed triangle surface. Loops close by index, without duplicate seams.
#[derive(Default)]
pub struct Mesh{
    /// Positions and normals share one index.
    pub positions:Vec<V3>,
    /// Smooth geometric normals, computed after deformation.
    pub normals:Vec<V3>,
    /// Triangles, including those closing the ends of the loop.
    pub faces:Vec<[usize;3]>,
}

/// Create a closed variable-width 2D stroke (`sides == 2`) or 3D tube.
/// The Z axis sets the initial orientation of each section. The 2D case
/// preserves centre depth so that crossings can be composited in order.
pub fn sweep(path:&[Section],sides:usize)->Result<Mesh,&'static str>{
    let n=path.len();
    if n<3||!(2..=256).contains(&sides)||n>1_048_576/sides{return Err("invalid sweep resolution");}
    let flat=sides==2;
    let profile:Vec<_>=(0..sides).map(|k|(TAU*k as f32/sides as f32).sin_cos()).collect();
    let mut m=Mesh{positions:Vec::with_capacity(n*sides),normals:Vec::with_capacity(n*sides),
        faces:Vec::with_capacity(n*if flat{2}else{2*sides})};
    for (i,p) in path.iter().enumerate(){
        if !p.roll.is_finite()||p.radii.iter().any(|&v|!v.is_finite()||v<=0.){
            return Err("invalid cross section");
        }
        let tangent=(path[(i+1)%n].center-path[(i+n-1)%n].center).unit();
        let a=tangent.cross(V3(0.,0.,1.)).unit();
        if a==V3::default(){return Err("undefined path orientation");}
        let b=tangent.cross(a);
        let (s,c)=if flat{(0.,1.)}else{p.roll.sin_cos()};
        let u=(a*c+b*s)*p.radii[0];
        let v=(b*c-a*s)*p.radii[1];
        for (k,&(y,x)) in profile.iter().enumerate(){
            let q=p.center+u*x+v*if flat{0.}else{y};
            if !q.dot(q).is_finite(){return Err("non-finite point");}
            m.positions.push(q);
            if flat&&k==1{continue;}
            let edge=|j:usize,h:usize|((i+j)%n)*sides+(k+h)%sides;
            let (a,b,c,d)=(edge(0,0),edge(0,1),edge(1,1),edge(1,0));
            m.faces.extend([[a,b,c],[a,c,d]]);
        }
    }
    for i in 0..n{
        for k in 0..sides{
            let at=|j:usize,h:usize|m.positions[((i+j)%n)*sides+(k+h)%sides];
            let across=at(0,1)-at(0,sides-1);
            let dir=at(1,0)-at(n-1,0);
            let normal=if flat{V3(0.,0.,1.)}else{across.cross(dir).unit()};
            m.normals.push(normal);
        }
    }
    Ok(m)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn one_closed_stroke_and_solid_share_their_section_centres(){
        let path:Vec<_>=(0..64).map(|i|{
            let (s,c)=(i as f32*TAU/64.).sin_cos();
            Section{center:V3(c,s,0.),radii:[0.2,0.2],roll:0.}
        }).collect();
        let flat=sweep(&path,2).unwrap();
        let solid=sweep(&path,12).unwrap();
        assert_eq!(flat.faces.len(),128);
        assert_eq!(solid.faces.len(),1536);
        for i in 0..path.len(){
            let d=flat.positions[2*i]-solid.positions[12*i];
            assert!(d.dot(d)<1e-9);
            assert!(solid.normals[12*i].dot(path[i].center)>0.99);
        }
        assert!(solid.faces.last().unwrap().contains(&0));
        assert!(sweep(&path,1).is_err());
        assert!(sweep(&[path[0];4],3).is_err());
    }
}
