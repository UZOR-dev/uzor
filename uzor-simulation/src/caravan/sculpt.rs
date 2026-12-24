use super::*;
use crate::mesh::Vertex;

#[derive(Clone,Copy,Default)]
pub(super) struct Bind(usize,usize,f32);
impl From<usize> for Bind {fn from(a:usize)->Self {Self(a,a,0.)}}
impl Bind {
    pub fn blend(a:usize,b:usize,t:f32)->Self { Self(a,b,t.clamp(0.,1.)) }
    pub fn chain(ids:&[usize],u:f32)->Self {
        let t=u.clamp(0.,1.)*(ids.len()-1) as f32;
        let i=(t as usize).min(ids.len()-2);
        Self(ids[i],ids[i+1],t-i as f32)
    }
}
#[derive(Default)]
pub(super) struct Form { pub geo:Geometry }
fn spline(p:&[V],i:usize,t:f32)->V {
    let (a,b,c,d)=(p[i.saturating_sub(1)],p[i],p[i+1],p[(i+2).min(p.len()-1)]);
    b+0.5*t*(c-a+t*((2.*a-5.*b+4.*c-d)+t*(3.*(b-c)+d-a)))
}

impl Form {
    pub fn finish(mut self)->Geometry{
        for vertex in &mut self.geo.mesh.vertices{
            vertex.position=point(vertex.position);
            vertex.normal.y = -vertex.normal.y;
        }
        self.geo
    }
    // Analytic grids share smooth normals. The direction hint disambiguates
    // inward bends. Winding anticipates the Y reflection at the export boundary.
    pub fn grid(&mut self,n:usize,m:usize,mat:Mat,wrap:bool,mut eval:impl FnMut(usize,usize,f32,f32)->(V,V,Bind)){
        let g=&mut self.geo;
        let first=g.mesh.vertices.len();
        let stride=m+1;
        for i in 0..=n{
            for j in 0..=m{
                let (u,w)=(i as f32/n as f32,j as f32/m as f32);
                let (position,normal,Bind(a,b,t))=eval(i,j,u,w);
                g.mesh.vertices.push(Vertex{position,normal,uv:[u,w]});
                g.material.push(mat);g.bones.push([a as u16,b as u16]);g.mix.push(t);
            }
        }
        let idx=|i:usize,j:usize|first+i*stride+j;
        for i in 0..=n{
            for j in 0..=m{
                let k=idx(i,j);
                let p=|i,j|g.mesh.vertices[idx(i,j)].position;
                let x=p((i+1).min(n),j)-p(i.saturating_sub(1),j);
                let y=p(i,if wrap&&j==m {1}else{(j+1).min(m)})-p(i,if wrap&&j==0 {m-1}else{j.saturating_sub(1)});
                let hint=g.mesh.vertices[k].normal;
                let mut normal=x.cross(y).try_normalize().unwrap_or_else(||hint.try_normalize().unwrap_or(V::Y));
                if normal.dot(hint)<0. {normal = -normal}
                g.mesh.vertices[k].normal=normal;
            }
        }
        for i in 0..n{for j in 0..m{
            let k=idx(i,j);
            for [a,b,c] in [[k,k+stride,k+1],[k+stride,k+stride+1,k+1]]{
                let [p,q,r]=[a,b,c].map(|i|g.mesh.vertices[i]);
                let cross=(q.position-p.position).cross(r.position-p.position);
                if cross.length_squared()<1e-14{continue}
                let flip=cross.dot(p.normal+q.normal+r.normal)>0.;
                g.mesh.indices.extend((if flip {[a,c,b]}else{[a,b,c]}).map(|id|id as u32));
            }
        }}
    }
    pub fn ell(&mut self,id:usize,c:Mat,p:V,r:V,a:f32){
        let q=Quat::from_rotation_z(a);
        let n=if r.max_element()>39. {16}else{10};
        self.grid(n/2,n,c,true,|_,_,u,w|{
            let (s,k)=(PI*(u-0.5)).sin_cos();
            let (st,ct)=(TAU*w).sin_cos();
            let d=q*(r*v(ct*k.max(0.),s,st*k.max(0.)));
            (p+d,d,id.into())
        });
    }
    pub fn ball(&mut self,id:usize,c:Mat,p:V,r:V){self.ell(id,c,p,r,0.)}
    // Elliptical sections along a curved centre line. Axis 1 sweeps planes
    // at fixed X, 2 at fixed Y. Free tubes use a parallel-transport frame.
    pub fn loft(&mut self,c:Mat,axis:usize,sides:usize,knots:&[(f32,f32,f32,f32,f32)],bind:impl Fn(f32,V)->Bind){
        let centers:Vec<_>=knots.iter().map(|&(x,y,z,_,_)|v(x,y,z)).collect();
        let radii:Vec<_>=knots.iter().map(|&(_,_,_,a,b)|v(a,b,0.)).collect();
        let n=(knots.len()-1)*if knots.len()>2&&sides>=10 {3}else{1};
        let at=|i:usize,p:&[V]|{
            let u=i as f32*(p.len()-1) as f32/n as f32;
            let j=(u as usize).min(p.len()-2);
            spline(p,j,u-j as f32)
        };
        let mut d=V::Z;
        let mut a=V::X;
        let mut b=V::Z;
        self.grid(n,sides,c,true,|i,j,u,w|{
            let center=at(i,&centers);
            if j==0{
                let along=(at((i+1).min(n),&centers)-at(i.saturating_sub(1),&centers)).normalize_or_zero();
                (a,b)=match axis{
                    1=>(V::Y,V::Z),
                    2=>(V::X,V::Z),
                    _=>{
                        let cross=along.cross(d).try_normalize().unwrap_or(V::X);
                        d=cross.cross(along).normalize_or_zero();
                        (cross,d)
                    }
                }
            }
            let r=at(i,&radii).max(V::ZERO);
            let (s,k)=(TAU*w).sin_cos();
            let offset=a*(k*r.x)+b*(s*r.y);
            (center+offset,offset,bind(u,center))
        })
    }
    pub fn volume(&mut self,id:usize,c:Mat,axis:usize,knots:&[(f32,f32,f32,f32,f32)]){
        self.loft(c,axis,16,knots,|_,_|id.into())
    }
    pub fn line(&mut self,id:usize,c:Mat,points:&[(f32,f32,f32,f32)]){
        let p:Vec<_>=points.iter().map(|&(x,y,z,r)|(x,y,z,r,r)).collect();
        self.loft(c,0,if p.len()<=2 {7}else{10},&p,|_,_|id.into())
    }
    pub fn link(&mut self,id:usize,c:Mat,a:V,b:V,r:f32,s:f32){
        self.line(id,c,&[(a.x,a.y,a.z,r),(b.x,b.y,b.z,s)])
    }
    pub fn loop_xy(&mut self,id:usize,c:Mat,p:V,rx:f32,ry:f32,r:f32){
        let path:Vec<_>=(0..=18).map(|i|{
            let (s,k)=(i as f32*TAU/18.).sin_cos();
            (p.x+rx*k,p.y+ry*s,p.z,r,r)
        }).collect();
        self.loft(c,0,6,&path,|_,_|id.into());
    }
    pub fn gem(&mut self,id:usize,p:V,r:f32,c:Mat){
        self.ball(id,Brass,p,v(r,r,r*0.47));
        self.ball(id,c,p+v(0.,0.,r*0.44),v(0.65*r,0.65*r,0.34*r))
    }
}
