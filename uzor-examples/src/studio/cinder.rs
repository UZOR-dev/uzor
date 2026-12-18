//! A small stamping press. All geometry is in metres. The same part list
//! drives camera projection, depth-tested software rendering and URX 3D.
use super::*;
use super::super::stagecraft;
use uzor_framework::production::{geometry::V3 as V,dynamics::{Camera,Ball,two_link}};
use std::f32::consts::TAU;
#[path="talent.rs"] pub(super) mod talent;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Kind{Box,Cylinder,Sphere}
type Color=[u8;3];
pub(super) struct Part{
    pub kind:Kind,pub center:[f32;3],pub basis:[[f32;3];3],pub tint:Color,pub surface:u8,
}
pub(super) struct World{
    pub sky:Option<Color>,pub eye:[f32;3],pub target:[f32;3],pub focal:f32,pub parts:Vec<Part>,pub grain:f32,
}
const X:V=V(1.,0.,0.);
const Y:V=V(0.,1.,0.);
const Z:V=V(0.,0.,1.);
const DARK:Color=[30,44,55];
const IRON:Color=[79,102,111];
const BLACK:Color=[21,27,34];
const STEEL:Color=[181,203,205];
const PAINT:Color=[222,73,23];
const YELLOW:Color=[254,173,39];
const RED:Color=[255,57,9];
const LAMP:Color=[255,209,124];
const COOL:Color=[169,238,255];
fn a(p:V)->[f32;3]{[p.0,p.1,p.2]}
fn v(p:[f32;3])->V{V(p[0],p[1],p[2])}
fn noise(mut h:u32)->f32{
    h^=h>>16;h=h.wrapping_mul(0x7feb352d);h^=h>>15;h=h.wrapping_mul(0x846ca68b);
    (h^(h>>16)) as f32/u32::MAX as f32
}
impl World{
    fn add(&mut self,kind:Kind,p:V,x:V,y:V,z:V,tint:Color,surface:u8){
        self.parts.push(Part{kind,center:a(p),basis:[a(x),a(y),a(z)],tint,surface});
    }
    fn block(&mut self,c:V,h:V,t:Color,m:u8){
        self.add(Kind::Box,c,X*h.0,Y*h.1,Z*h.2,t,m);
    }
    fn rod(&mut self,p:V,q:V,r:f32,t:Color,m:u8){
        let dir=(q-p).unit();
        if dir==V::default(){return;}
        let x=dir.cross(if dir.2.abs()<0.96{Z}else{X}).unit();
        self.add(Kind::Cylinder,(p+q)*0.5,x*r,(q-p)*0.5,x.cross(dir)*r,t,m);
    }
    fn ball(&mut self,c:V,r:f32,t:Color,m:u8){
        self.add(Kind::Sphere,c,X*r,Y*r,Z*r,t,m);
    }
    fn lens(&self)->Camera{
        Camera::look_at(v(self.eye),v(self.target),self.focal,16./9.).unwrap()
    }
}
struct Pose{
    beat:f32,eye:V,target:V,focal:f32,stroke:f32,tool:V,elbow:V,root:V,spin:f32,
    gravity:f32,bounce:f32,finish:f32,flash:f32,
}
impl Pose{
    fn sample(s:&Studio)->Self{
        let [zoom,truck,crane,g,b,finish,_,_]=stagecraft::params(s).map(|p|p as f32);
        let beat=s.time.beat(s.frame) as f32;
        let phase=beat.fract();
        let kick=s.mix.levels[s.frame as usize][0];
        let energy=s.live_param(9) as f32;
        let active=if (12.0..16.0).contains(&beat)||beat>=26.25{0.}else{1.};
        let stroke=(0.5+0.5*(TAU*phase).cos()).powi(3)*active;
        let spin=TAU*beat*0.25;
        let dwell=((beat-12.)/4.).clamp(0.,1.);
        let reach=(std::f32::consts::PI*dwell).sin().max(0.);
        // The pivot and its axle stand clear of the rear conveyor rail.
        // Leave room between the raised die and the wrist during tool change.
        let root=V(2.06,0.46,-1.31);
        let y=1.26+0.21*spin.sin();
        let p=V(1.13-1.6*reach,y+(1.0-y)*reach,0.28-0.18*reach);
        let (elbow,tool)=two_link(root,p,V(2.8,3.8,1.3),1.69,1.61).unwrap();
        let (az,r,h,target,focal)=if beat<4.{
            (-0.68+0.102*beat,8.4-beat*0.38,2.1,V(0.,1.16,0.),0.98)
        }else if beat<8.{
            (-0.14+0.08*(beat-4.),4.48,1.0,V(-0.74,1.08,-0.12),1.08)
        }else if beat<12.{
            (-0.86+0.079*(beat-8.),3.82,3.82,V(-0.78,2.38,-0.15),1.25)
        }else if beat<14.{
            (0.34+0.09*(beat-12.),5.6,2.05,V(1.4-0.8*reach,1.4,0.),1.13)
        }else if beat<16.{
            (0.16-0.29*(beat-14.),2.77,0.98,tool-Y*0.15,1.37)
        }else if beat<24.{
            (0.32-0.085*(beat-16.),7.3+0.55*(spin*0.45).cos(),1.7+(beat-16.)*0.25,V(0.,1.38,0.),0.98)
        }else{
            (-0.24+0.09*(beat-24.),6.3+0.77*(beat-24.),2.6,V(0.,1.45,0.),1.04)
        };
        let az=az+(truck-0.5)*0.83+(s.live_param(8) as f32-0.44)*0.58;
        let target=target+Y*((crane-0.5)*1.15+energy*kick*0.07);
        let eye=V(target.0+r*az.sin(),h+(crane-0.5)*2.,r*az.cos());
        Self{beat,eye,target,focal:focal*(1.+0.76*zoom),stroke,tool,elbow,root,spin,gravity:4.+g*15.,
             bounce:0.22+0.61*b,finish,flash:active*(1.-phase*4.).max(0.)*(0.6+energy*0.4)}
    }
    fn contact(&self)->V{
        let lift=((self.beat-12.).min(16.-self.beat)*2.).clamp(0.,1.);
        V(-0.72,0.45+(1.-self.stroke)*0.89+0.43*lift,0.)
    }
    fn spark(&self,i:u32,age:f32)->V{
        let phi=noise(i*13+1)*TAU;
        let speed=1.5+noise(i*17+2)*3.;
        let launch=Ball{position:V(-0.72,0.47,0.),velocity:V(phi.cos()*speed,1.1+3.1*noise(i*193),phi.sin()*speed)};
        launch.at(age,self.gravity,0.29,self.bounce).position
    }
    fn world(&self)->World{
        let mut w=World{sky:None,eye:a(self.eye),target:a(self.target),focal:self.focal,parts:Vec::with_capacity(410),grain:self.finish};
        w.block(V(0.,-0.8,0.),V(7.,0.15,5.),DARK,5);
        // Steel catwalks and service lights. No baked shadow or camera.
        w.block(V(0.,2.8,-4.9),V(9.,3.7,0.1),DARK,5);
        for i in -5..=5{
            let x=i as f32*1.52;
            w.block(V(x,2.4,-4.62),V(0.13,3.2,0.17),IRON,1);
            w.block(V(x+0.76,3.52,-4.68),V(0.58,0.054,0.06),COOL,4);
            w.block(V(x+0.2,1.25,-4.61),V(0.022,1.85,0.04),PAINT,2);
            w.block(V(x, -0.643,1.62),V(0.7,0.01,0.041),YELLOW,2);
        }
        for y in [0.19,0.56,2.,5.]{
            w.rod(V(-8.,y,-3.85),V(8.,y,-3.85),0.12,IRON,1);
            for j in -2..=2{
                let x=j as f32*2.7;
                w.rod(V(x-0.05,y,-3.85),V(x+0.05,y,-3.85),0.175,STEEL,1);
            }
        }
        for x in [-3.6,3.65]{
            w.block(V(x,1.76,-1.62),V(0.19,2.46,0.24),BLACK,1);
            w.block(V(x,1.77,-1.34),V(0.037,1.94,0.031),LAMP,4);
            w.rod(V(x-0.25,-0.7,-1.8),V(x-0.25,4.,-1.8),0.075,PAINT,1);
        }
        // Conveyor, slats and raised chevrons.
        let travel=if (12.0..16.0).contains(&self.beat){0.}else{self.beat.fract()};
        w.block(V(0.,-0.24,0.),V(4.3,0.31,0.78),BLACK,1);
        for i in -9..=9{
            let x=(i as f32+travel)*0.46;
            w.rod(V(x,0.12,-0.73),V(x,0.12,0.73),0.149,IRON,1);
            w.rod(V(x,0.12,0.72),V(x,0.12,0.81),0.078,STEEL,1);
        }
        w.block(V(0.,-0.13,0.82),V(4.3,0.114,0.044),YELLOW,3);
        for j in -2..=2{
            let x=-0.72+(j as f32+((travel-0.20)/0.70).clamp(0.,1.))*1.81;
            w.block(V(x,0.346,0.),V(0.53,0.075,0.42),if j==0{RED}else{PAINT},if j==0{4}else{1});
        }
        let c=-0.72;
        for side in [-1.,1.]{
            let x=c+side*1.08;
            w.block(V(x,1.56,-0.94),V(0.225,2.12,0.28),IRON,2);
            w.rod(V(x,0.12,-0.58),V(x,3.21,-0.58),0.098,STEEL,1);
            w.block(V(x,2.68,-0.61),V(0.26,0.52,0.12),PAINT,2);
            for j in 0..5{
                w.block(V(x,2.43+0.107*j as f32,-0.483),V(0.149,0.019,0.021),BLACK,6);
            }
        }
        w.block(V(c,3.26,-0.38),V(1.36,0.26,0.67),PAINT,2);
        w.block(V(c,3.26,0.314),V(1.14,0.109,0.028),YELLOW,3);
        let contact=self.contact();
        w.rod(contact+Y*0.12,V(c,2.89,0.),0.27,STEEL,1);
        w.rod(V(c,2.28,0.),V(c,3.06,0.),0.435,BLACK,1);
        for y in [2.28,2.38,2.87,2.97]{w.rod(V(c,y,0.),V(c,y+0.048,0.),0.49,IRON,1);}
        w.block(contact+Y*0.19,V(0.76,0.19,0.54),DARK,1);
        w.block(contact+Y*0.24+Z*0.548,V(0.61,0.077,0.018),YELLOW,3);
        w.block(contact+Y*0.016,V(0.72,0.042,0.51),if self.flash>0.4{LAMP}else{STEEL},if self.flash>0.4{4}else{1});
        for j in -3..=3{
            let x=c+j as f32*0.37;
            w.rod(V(x,3.43,0.28),V(x,3.43,0.337),0.039,STEEL,1);
        }
        // Flywheel, crank and rotating handwheel.
        let hub=V(-2.39,1.68,-0.41);
        w.rod(hub-Z*0.22,hub+Z*0.01,0.74,DARK,1);
        for i in 0..12{
            let t=self.spin+i as f32*TAU/12.;
            let dir=X*t.cos()+Y*t.sin();
            w.add(Kind::Box,hub+dir*0.52+Z*0.1,dir*0.303,V(-t.sin(),t.cos(),0.)*0.074,Z*0.08,PAINT,2);
            w.rod(hub+dir*0.066+Z*0.2,hub+dir*0.53+Z*0.2,0.027,IRON,1);
        }
        w.rod(hub,hub+Z*0.32,0.206,STEEL,1);
        // Articulated two-link pick arm, clamping jaws and hydraulic lines.
        w.rod(V(2.06,-0.65,-1.31),self.root,0.36,BLACK,6);
        for (p,q) in [(self.root,self.elbow),(self.elbow,self.tool)]{
            let along=(q-p).unit();
            let transverse=along.cross(Z).unit();
            let depth=transverse.cross(along);
            w.add(Kind::Box,(p+q)*0.5,transverse*0.19,(q-p)*0.5,depth*0.21,YELLOW,2);
            w.rod(p+Z*0.235,q+Z*0.235,0.062,BLACK,6);
            w.rod(p+transverse*0.217,q+transverse*0.217,0.042,STEEL,1);
        }
        for j in [self.root,self.elbow,self.tool]{
            w.rod(j-Z*0.3,j+Z*0.3,0.263,DARK,1);
            w.rod(j+Z*0.3,j+Z*0.382,0.168,STEEL,1);
            w.rod(j+Z*0.38,j+Z*0.394,0.087,BLACK,6);
            w.ball(j+Z*0.397,0.041,COOL,4);
        }
        for side in [-1.,1.]{
            let p=self.tool+X*(side*0.16);
            let q=self.tool+X*(side*(0.18+0.07*self.spin.sin()))-Y*0.43;
            w.rod(p,q,0.05,STEEL,1);
            w.block(q,V(0.086,0.107,0.12),BLACK,6);
        }
        for i in 0..4{
            w.ball(V(-1.43+0.44*i as f32,3.71,-0.16),0.066,if self.beat.floor() as i32%4==i{RED}else{COOL},4);
        }
        if !(12.0..16.0).contains(&self.beat)&&self.beat<27.{
            for i in 0..44{
                let age=self.beat.fract()*0.357;
                let tip=self.spark(i,age);
                w.rod(self.spark(i,(age-0.017).max(-0.001)),tip+Y*0.001,0.008,if i%3==0{RED}else{LAMP},4);
            }
        }
        w
    }
}

// CPU fallback for browser hosts and machines without a compatible adapter.
// Shared screen-space interpolation uses reciprocal depth for texture UV.
#[derive(Clone,Copy)]
struct Vertex{x:f32,y:f32,z:f32,uv:[f32;2],light:V}
struct Frame{
    w:usize,h:usize,buf:Vec<u8>,depth:Vec<f32>,camera:Camera,forward:V,grain:f32,
}
impl Frame{
    fn point(&self,p:V,n:V,u:f32,v:f32,part:&Part)->Option<Vertex>{
        let q=self.camera.project(p)?;
        let eye=(self.camera.position()-p).unit();
        let key=V(-0.49,0.82,0.27);
        let half=(key+eye).unit();
        let rim=(1.-n.dot(eye).abs()).max(0.).powi(3);
        let diffuse=0.25+0.65*n.dot(key).max(0.)+0.45*n.dot(V(0.65,0.45,-0.61)).max(0.);
        let spec=n.dot(half).max(0.).powi(14);
        let t=part.tint;
        let tint=V(t[0] as f32,t[1] as f32,t[2] as f32);
        let steel=matches!(part.surface,1|9);
        let reflect=if steel{(18.*(n.1+0.23)).cos()*0.16+0.04}else{0.};
        let light=if part.surface>=16{velodrome::light(p,n,eye,tint,part.surface)}
            else if part.surface==4{tint*1.35}else{
            let warm=(p-V(-0.72,0.48,0.)).dot(p-V(-0.72,0.48,0.));
            tint*(diffuse+reflect)+V(74.,137.,160.)*rim
                +V(245.,253.,255.)*(spec*if steel{0.94}else{0.35})
                +V(182.,64.,8.)*(0.39/(warm+0.20))
        };
        Some(Vertex{x:q.0*self.w as f32,y:q.1*self.h as f32,z:q.2,uv:[u*q.2,v*q.2],light})
    }
    fn tri(&mut self,a:Vertex,b:Vertex,c:Vertex,surface:u8){
        let (ux,uy,vx,vy)=(b.x-a.x,b.y-a.y,c.x-a.x,c.y-a.y);
        let det=ux*vy-vx*uy;
        if det.abs()<0.001{return;}
        let x0=a.x.min(b.x).min(c.x) as usize;
        let x1=(a.x.max(b.x).max(c.x).ceil() as usize).min(self.w);
        let y0=a.y.min(b.y).min(c.y) as usize;
        let y1=(a.y.max(b.y).max(c.y).ceil() as usize).min(self.h);
        let inv=1./det;
        // A rail or the near-clipped side of a tower can span almost
        // the whole image. Bound long triangle rows before pixel tests.
        let spans=x1.saturating_sub(x0)>64&&surface>=16;
        for y in y0..y1{
            let dy=y as f32+0.5-a.y;
            let (mut begin,mut stop)=(x0,x1);
            if spans{
                let (mut lo,mut hi)=(f32::INFINITY,f32::NEG_INFINITY);
                for (p,q) in [(a,b),(b,c),(c,a)]{
                    let t=(y as f32+0.5-p.y)/(q.y-p.y);
                    if (0.0..=1.0).contains(&t){
                        let x=p.x+(q.x-p.x)*t;
                        lo=lo.min(x);hi=hi.max(x);
                    }
                }
                if lo<=hi{
                    begin=begin.max((lo as usize).saturating_sub(1));
                    stop=stop.min((hi as usize).saturating_add(2));
                }
            }
            for x in begin..stop{
                let dx=x as f32+0.5-a.x;
                let b1=(dx*vy-dy*vx)*inv;
                let c1=(dy*ux-dx*uy)*inv;
                let a1=1.-b1-c1;
                if a1.min(b1).min(c1)< -0.00001{continue;}
                let i=y*self.w+x;
                let z=a1*a.z+b1*b.z+c1*c.z;
                if z<=self.depth[i]{continue;}
                self.depth[i]=z;
                let u=(a.uv[0]*a1+b.uv[0]*b1+c.uv[0]*c1)/z;
                let v=(a.uv[1]*a1+b.uv[1]*b1+c.uv[1]*c1)/z;
                let scratch=noise((v*818.).abs() as u32+(u*48.).abs() as u32*971);
                let mut light=a.light*a1+b.light*b1+c.light*c1;
                let material=match surface{
                    1=>1.+(scratch-0.5)*self.grain*0.19,
                    2=>if scratch>0.84&&(u.min(v)<0.038||u.max(v)>0.965){1.49}else{1.},
                    3=>if (u*9.+v*0.66).fract()<0.5{0.11}else{1.},
                    5=>if (u*54.).fract()<0.084||(v*42.).fract()<0.078{0.35}else{1.},
                    6=>if (v*16.).fract()<0.36{0.79}else{1.},
                    7=>0.89+0.10*(v*92.+(u*8.).sin()*2.2).sin()+0.04*scratch,
                    8=>0.99+0.01*scratch,
                    9=>0.86+0.19*scratch,
                    10=>1.+(u*9.+v).cos()*0.06,
                    11=>if ((u*82.) as u32+(v*78.) as u32)%2==0{0.83}else{0.97},
                    17|20=>1.+(scratch-0.5)*self.grain*0.056,
                    21=>{light=velodrome::facade(u,v,light);1.},
                    22=>0.84+0.12*scratch+0.12*(u*10.+v*3.).sin(),
                    23=>0.81+0.18*scratch,
                    _=>1.,
                };
                light=light*material;
                let haze=(1./z*0.035-0.12).clamp(0.,0.46);
                let l=if surface>=16{
                    let fog=(1./z*0.019-0.085).clamp(0.,0.88);
                    light.mix(V(49.,55.,116.),if surface==19{fog*0.56}else{fog})
                }else{light.mix(V(28.,45.,55.),haze)};
                self.buf[i*4..i*4+4].copy_from_slice(&[l.0 as u8,l.1 as u8,l.2 as u8,255]);
            }
        }
    }
    fn quad(&mut self,part:&Part,p:[V;4],normals:[V;4]){
        let uv=[[0.,0.],[1.,0.],[1.,1.],[0.,1.]];
        let vertices:[_;4]=std::array::from_fn(|i|self.point(p[i],normals[i],uv[i][0],uv[i][1],part));
        if let [Some(a),Some(b),Some(c),Some(d)]=vertices{
            self.tri(a,b,c,part.surface);self.tri(a,c,d,part.surface);
        }else if vertices.iter().any(Option::is_some){
            // A close lens can put half of a floor or windshield behind
            // the eye. Interpolate the clipped polygon before projection.
            let distances=p.map(|q|(q-self.camera.position()).dot(self.forward)-0.0801);
            let mut fan=[None;6];
            let mut count=0;
            for i in 0..4{
                let j=(i+3)%4;
                let (a,b)=(distances[j],distances[i]);
                if (a>=0.)!=(b>=0.){
                    let u=a/(a-b);
                    fan[count]=self.point(p[j].mix(p[i],u),normals[j].mix(normals[i],u).unit(),
                        uv[j][0]+u*(uv[i][0]-uv[j][0]),uv[j][1]+u*(uv[i][1]-uv[j][1]),part);
                    count+=1;
                }
                if b>=0.{fan[count]=vertices[i];count+=1;}
            }
            for i in 2..count{
                if let (Some(a),Some(b),Some(c))=(fan[0],fan[i-1],fan[i]){self.tri(a,b,c,part.surface);}
            }
        }
    }
    fn part(&mut self,part:&Part){
        let [x,y,z]=part.basis.map(v);
        let center=v(part.center);
        if part.kind==Kind::Box{
            for (r,t,u) in [(x,y,z),(y,z,x),(z,x,y)]{
                for sign in [-1.,1.]{
                    let a=center+u*sign;
                    let n=(u*sign).unit();
                    if n.dot(self.camera.position()-a)<0.{continue;}
                    self.quad(part,[a-r-t,a+r-t,a+r+t,a-r+t],[n;4]);
                }
            }
        }else{
            let dist=(center-self.camera.position()).dot(self.forward);
            let radius=x.dot(x).max(z.dot(z)).sqrt();
            if dist+radius+y.dot(y).sqrt()<0.08{return;}
            let pixels=radius*self.h as f32/dist.max(0.08);
            let steps=if part.surface>=16&&pixels<3.{5}else if pixels<8.{8}else if pixels<24.{14}else{24};
            let inverse=[x,y,z].map(|v|v*(1./v.dot(v).max(0.0000001)));
            let normal=|p:V|(inverse[0]*p.dot(inverse[0])+inverse[1]*p.dot(inverse[1])+inverse[2]*p.dot(inverse[2])).unit();
            let ring=|j|{let a=j as f32*TAU/steps as f32;x*a.cos()+z*a.sin()};
            for j in 0..steps{
                let (r,t)=(ring(j),ring(j+1));
                if part.kind==Kind::Sphere{
                    for i in -3..3{
                        let p=|v:V,k|{let a=k as f32*TAU/12.;v*a.cos()+y*a.sin()};
                        let pts=[p(r,i),p(t,i),p(t,i+1),p(r,i+1)];
                        let ns=pts.map(normal);
                        let eye=self.camera.position()-center;
                        if (0..4).all(|k|ns[k].dot(eye-pts[k])<0.){continue;}
                        self.quad(part,pts.map(|a|center+a),ns);
                    }
                    continue;
                }
                let (a,b)=(center+r,center+t);
                let (na,nb)=(normal(r),normal(t));
                if na.dot(self.camera.position()-a)>=0.||nb.dot(self.camera.position()-b)>=0.{
                    self.quad(part,[a-y,b-y,b+y,a+y],[na,nb,nb,na]);
                }
                for d in [y,y*(-1.)]{
                    if d.dot(self.camera.position()-(center+d))>0.{
                        self.quad(part,[center+d,a+d,b+d,center+d],[d.unit();4]);
                    }
                }
            }
        }
    }
}
fn render(w:&World,width:u32,height:u32)->Vec<u8>{
    let (a,b)=(width as usize,height as usize);
    let mut f=Frame{w:a,h:b,camera:w.lens(),forward:(v(w.target)-v(w.eye)).unit(),buf:vec![0;a*b*4],depth:vec![0.;a*b],grain:w.grain};
    let [r,g,b]=w.sky.unwrap_or([14,22,32]);
    for px in f.buf.chunks_exact_mut(4){px.copy_from_slice(&[r,g,b,255]);}
    for p in &w.parts{f.part(p);}
    f.buf
}

#[path="velodrome.rs"] pub(super) mod velodrome;
#[path="cards.rs"] pub(super) mod cards;
fn screen(d:&mut Canvas<'_>,s:&Studio,world:&World,width:u32){
    let height=width*9/16;
    #[cfg(all(feature="studio-urx",not(target_arch="wasm32")))]
    let gpu=if std::env::var_os("UZOR_STUDIO_CPU").is_some(){Err("CPU requested".to_string())}
        else{super::venue_gpu::render(world,width,height)};
    #[cfg(not(all(feature="studio-urx",not(target_arch="wasm32"))))]
    let gpu:Result<Vec<u8>,String>=Err("portable build".into());
    let pixels=match gpu{
        Ok(pixels)=>{*s.backend.borrow_mut()="URX 3D".into();pixels}
        Err(error)=>{
            if std::env::var_os("UZOR_STUDIO_GPU_TRACE").is_some() && s.backend.borrow().is_empty(){
                eprintln!("URX fallback: {error}");
            }
            *s.backend.borrow_mut()=format!("CPU / {error}");render(world,width,height)}
    };
    if let Some(t)=d.c.image_painter(){t.draw_image_rgba(&pixels,width,height,0.,0.,1440.,810.);}
}
pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,_shot:&Shot){
    let pose=Pose::sample(s);
    let world=pose.world();
    let lens=world.lens();
    for (pt,act,r) in [(pose.root,Action::Deck(Op::Mute(1)),66.),(pose.tool,Action::Deck(Op::Mute(3)),54.),
        (pose.contact(),Action::Deck(Op::Mute(0)),86.),(V(-2.39,1.68,0.),Action::Play,92.)]{
        if let Some(q)=lens.project(pt){
            let (x,y)=(q.0 as f64*1440.,q.1 as f64*810.);
            if (r..1440.-r).contains(&x)&&(r..810.-r).contains(&y){d.hit(act,x-r,y-r,2.*r,2.*r);}
        }
    }
    d.hit(Action::Deck(Op::Live(8)),0.,0.,93.,810.);
    d.hit(Action::Deck(Op::Live(9)),1347.,0.,93.,810.);
    if d.c.image_painter().is_none(){return;}
    let width=if d.scale<0.58{768}else if s.playing{960}else{1440};
    screen(d,s,&world,width);
    // Optical flare from the die on actual impact.
    if pose.flash>0.01{
        if let Some(q)=lens.project(pose.contact()){
            let (x,y)=(q.0 as f64*1440.,q.1 as f64*810.);
            d.c.save();
            for i in 1..13{
                d.c.set_global_alpha(0.047*pose.flash as f64);
                d.dot("#ff7820",x,y,i as f64*19.);
            }
            d.c.set_global_alpha(pose.flash as f64*0.74);
            d.rect("#fffbd3",x-154.,y-1.,308.,2.8,1.);
            d.c.restore();
        }
    }
}
pub(super) fn report(s:&Studio)->serde_json::Value{
    let p=Pose::sample(s);
    serde_json::json!({"camera":{"eye":a(p.eye),"target":a(p.target),"focal":p.focal},
        "gravity":p.gravity,"bounce":p.bounce,"wrist":a(p.tool),"elbow":a(p.elbow),"die":a(p.contact()),
        "impact":p.flash,"spark":a(p.spark(3,p.beat.fract()*0.357))})
}
