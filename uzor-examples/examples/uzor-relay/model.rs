//! The same rider feeds an indexed asset and a lit transparent texture.
use crate::{courier::{self,Brush,Parts},glb::Scene,Result};
use std::collections::BTreeMap;
use std::f32::consts::{PI,TAU};
use uzor_framework::production::geometry::V3 as V;
use uzor_simulation::{mesh::{Mesh,Vertex},raster::Layer,solid::{Solid,Vec3},texture::Image};

type Paint=[u8;3];
type Sample=(V,V);
#[derive(Default)]
struct Model {
    meshes: BTreeMap<(Option<usize>,u8,Paint),Mesh>,
    axle: Option<usize>,
    split: bool,
}
fn vec(p:V)->Vec3 {Vec3::new(p.0,p.1,p.2)}
fn point(p:Vec3)->V {V(p.x,p.y,p.z)}

impl Model {
    fn patch(&mut self, paint:Paint,m:u8,n:usize,steps:usize,at:impl Fn(usize,usize)->Sample) {
        let mesh=self.meshes.entry((self.axle,m,paint)).or_default();
        let base=mesh.vertices.len() as u32;
        for i in 0..=steps {
            for j in 0..n {
                let (p,v)=at(i,j);
                mesh.vertices.push(Vertex{position:vec(p),normal:vec(v),uv:[0.;2]});
            }
        }
        let row=n as u32;
        for i in 0..steps as u32 {
            for j in 0..row {
                let a=base+i*row+j;
                let b=base+i*row+(j+1)%row;
                for mut ids in [[a,b,b+row],[a,b+row,a+row]] {
                    let [p,q,r]=ids.map(|k|mesh.vertices[k as usize]);
                    let normal=(q.position-p.position).cross(r.position-p.position);
                    if normal.length_squared()<1e-18 {continue;}
                    if normal.dot(p.normal+q.normal+r.normal)<0. {ids.swap(1,2);}
                    mesh.indices.extend(ids);
                }
            }
        }
    }

    fn build(t:f32,split:bool)->Self {
        let empty=|| Self {split, ..Self::default()};
        let (mut parts,mut brush)=(empty(),empty());
        courier::draw(&mut parts,&mut brush,0.,0.,0.,0.,t,0.);
        for (k,v) in brush.meshes {
            let into=parts.meshes.entry(k).or_default();
            let start=into.vertices.len() as u32;
            into.vertices.extend(v.vertices);
            into.indices.extend(v.indices.into_iter().map(|idx|start+idx));
        }
        parts
    }
}

impl Brush for Model {
    fn skin(&mut self,c:V,x:V,y:V,slices:&[[f32;4]],paint:Paint,m:u8) {
        let z=x.cross(y).unit();
        self.patch(paint,m,24,slices.len()-1,|k,j|{
            let [at,base,w,h]=slices[k];
            let (sin,cos)=(j as f32*TAU/24.).sin_cos();
            let next=slices[(k+1).min(slices.len()-1)];
            let prev=slices[k.saturating_sub(1)];
            let tangent=z*(next[0]-prev[0])+y*(next[1]-prev[1]+(next[3]-prev[3])*sin)
                +x*((next[2]-prev[2])*cos);
            let across=y*(h*cos)-x*(w*sin);
            (c+z*at+y*(base+h*sin)+x*(w*cos),across.cross(tangent).unit())
        });
    }

    fn tyre(&mut self,index:usize,c:V,x:V,y:V,z:V,r:f32,w:f32) {
        self.wheel(Some(index));
        self.patch(courier::RUBBER,courier::TIRE,12,48,|i,j|{
            let (sa,ca)=(TAU*i as f32/48.).sin_cos();
            let (sb,cb)=(TAU*j as f32/12.).sin_cos();
            let axis=y*ca+z*sa;
            (c+axis*(r-0.066+0.066*cb)+x*(w*sb),(axis*cb+x*(sb*0.78)).unit())
        });
        self.wheel(None);
    }
}
impl Parts for Model {
    fn wheel(&mut self,index:Option<usize>) {
        if self.split { self.axle=index; }
    }
    fn rod(&mut self,a:V,b:V,r:f32,color:Paint,m:u8) {
        let axis=vec(b-a).normalize_or_zero();
        if axis==Vec3::ZERO{return;}
        let u=axis.any_orthonormal_vector();
        let v=axis.cross(u);
        let n=if r>0.08 {32} else {8};
        self.patch(color,m,n,3,|i,j|{
            let (s,c)=(j as f32*TAU/n as f32).sin_cos();
            let d=point(u*c+v*s);
            match i {
                0=>(a,point(-axis)), 1=>(a+d*r,d), 2=>(b+d*r,d), _=>(b,point(axis))
            }
        });
    }
    fn ball(&mut self,c:V,r:f32,color:Paint,m:u8) {
        self.shell(c,V(r,0.,0.),V(0.,r,0.),V(0.,0.,r),color,m);
    }
    fn shell(&mut self,p:V,x:V,y:V,z:V,color:Paint,m:u8) {
        self.patch(color,m,20,12,|i,j|{
            let (h,r)=(PI*(i as f32/12.-0.5)).sin_cos();
            let (s,c)=(TAU*j as f32/20.).sin_cos();
            let d=x*(r*c)+y*h+z*(r*s);
            (p+d,(x*(r*c/x.dot(x))+y*(h/y.dot(y))+z*(r*s/z.dot(z))).unit())
        });
    }
}
pub fn parts(scene:&mut Scene,split:bool)->[Solid;3] {
    let mut pieces:[Solid;3]=Default::default();
    for ((axle,m,[r,g,b]),mesh) in Model::build(0.,split).meshes {
        let rgb=u32::from_be_bytes([0,r,g,b]);
        let name=format!("paint_{m}_{rgb:06x}");
        let metal=if m==courier::METAL {0.83} else {0.12};
        scene.material(&name,rgb,if m==courier::TIRE {0.85} else {0.31},metal,if m==courier::LED {1.38} else {0.});
        pieces[axle.map_or(0,|i|i+1)].0.insert(name,mesh);
    }
    pieces
}

pub fn glb()->Result<Vec<u8>> {
    let mut scene=Scene::default();
    let [body,_,_]=parts(&mut scene,false);
    scene.add("Courier",Vec3::ZERO,body);
    scene.encode(&[])
}

pub const SIZE:usize=288;
pub const PPM:f32=106.;
pub const GROUND:f32=231.;
pub fn sprite(t:f32)->Image {
    let mut raster=Layer::new(SIZE,SIZE);
    let eye=V(0.974,0.159,0.165).unit();
    let x=V(0.,1.,0.).cross(eye).unit();
    let y=eye.cross(x);
    for ((_,surface,[r,g,b]),mesh) in Model::build(t,false).meshes {
        let tint=V(r as f32,g as f32,b as f32);
        let vertices:Vec<_>=mesh.vertices.into_iter().map(|v|{
            let p=point(v.position);
            let pos=Vec3::new(SIZE as f32*0.5+p.dot(x)*PPM,GROUND-p.dot(y)*PPM,p.dot(eye));
            let light=courier::light(p,point(v.normal),eye,tint,surface);
            (pos,vec(light)*1.17)
        }).collect();
        for tri in mesh.indices.chunks_exact(3) {
            let v=[0,1,2].map(|i|vertices[tri[i] as usize]);
            raster.triangle(v.map(|q|q.0),v.map(|q|q.1));
        }
    }
    raster.image
}
