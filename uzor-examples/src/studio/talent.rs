//! Echo. Parametric portrait in head, shoulder and wrist space. Surfaces
//! share the same perspective and depth buffer, including the eyelids.
use super::*;
use super::super::super::avatar::{self,Pose as Rig};

#[path="limbs.rs"] mod limbs;
#[path="rook.rs"] mod rook;

const SKIN:V=V(255.,211.,186.);
const INK:V=V(35.,21.,54.);
const TEAL:V=V(49.,194.,186.);
const ICE:V=V(139.,255.,224.);
const PINK:V=V(255.,63.,103.);
const SUIT:V=V(53.,43.,88.);
const GOLD:V=V(255.,216.,74.);
const PI:f32=TAU*0.5;
fn rot(p:V,a:f32,b:f32,c:f32)->V{
    let (s,t)=a.sin_cos();
    let (u,v)=b.sin_cos();
    let (h,k)=c.sin_cos();
    let y=p.1*v+p.2*u;
    let z=p.2*v-p.1*u;
    let x=p.0*t+z*s;
    V(x*k-y*h,x*h+y*k,z*t-p.0*s)
}
fn curve(p:[V;4],t:f32)->V{
    let [a,b,c,d]=p;
    a.mix(b,t).mix(b.mix(c,t),t).mix(b.mix(c,t).mix(c.mix(d,t),t),t)
}
fn width(y:f32)->f32{
    0.786*(1.+0.245*y.min(0.))*(1.-((y-0.06)/1.01).powi(2)).max(0.).sqrt()
}
fn face(x:f32,y:f32)->V{
    let w=width(y);
    let z=0.795*(1.-((y-0.06)/1.01).powi(2)-(x/w.max(0.001)).powi(2)*(1.-((y-0.06)/1.01).powi(2))).max(0.).sqrt();
    let nose=(-((x/0.088).powi(2)+((y+0.276)/0.137).powi(2))).exp();
    V(x,y,z+0.114*nose+0.068*(-((y+0.54)/0.25).powi(2)).exp())
}
struct Mesh{
    f:Frame,r:Rig,head:bool,world:bool,offset:V,
    points:Vec<(V,V)>,vertices:Vec<Vertex>,
}
impl Mesh{
    fn grid(&mut self,n:usize,m:usize,gloss:f32,gen:impl Fn(f32,f32)->(V,V)){
        self.points.clear();self.vertices.clear();
        let r=self.r;
        for j in 0..=m{for i in 0..=n{
            let (mut p,c)=gen(i as f32/n as f32,j as f32/m as f32);
            if self.head{
                p=rot(p+Y*0.55,r.yaw,r.pitch,r.roll)-Y*0.55+self.offset;
            }else if !self.world&&r.body.is_some(){
                p=limbs::torso(p,r);
            }else if !self.world&&r.capture.is_some(){
                let k=(1.+(p.1+0.69)*0.27).clamp(0.28,1.);
                p=rot(p,r.yaw*0.21,0.,r.roll*0.15)+self.offset*k;
            }
            self.points.push((p,c));
        }}
        let pts=&self.points;
        for j in 0..=m{for i in 0..=n{
            let a=j*(n+1)+i;
            let (p,c)=pts[a];
            let l=if gloss<0.{c}else{
                let dx=pts[a+usize::from(i<n)].0-pts[a-usize::from(i>0)].0;
                let dy=pts[a+usize::from(j<m)*(n+1)].0-pts[a-usize::from(j>0)*(n+1)].0;
                let mut normal=dx.cross(dy).unit();
                let eye=(self.f.camera.position()-p).unit();
                if normal.dot(eye)<0.{normal=normal* -1.;}
                let incidence=normal.dot(eye).clamp(0.,1.);
                let diffuse=normal.dot(V(-0.47,0.56,0.68));
                let spec=normal.dot((V(-0.56,0.63,0.54)+eye).unit()).max(0.).powi(31);
                let rim=normal.dot(V(0.82,0.28,-0.43)).max(0.).powi(2);
                let key=(0.5+diffuse*0.67).clamp(0.,1.);
                let tint=c.mix(c*0.57+V(31.,-13.,26.),1.-key);
                let shade=tint+V(98.,212.,232.)*(spec*gloss)+V(106.,44.,96.)*rim
                    +V(2.,39.,46.)*(1.-incidence).powi(3);
                shade.mix(INK,(0.16-incidence).max(0.)*3.6)
            };
            let q=self.f.camera.project(p).expect("fixed cameras clear all bones");
            self.vertices.push(Vertex{x:q.0*self.f.w as f32,y:q.1*self.f.h as f32,z:q.2,uv:[0.,0.],light:l});
        }}
        let v=&self.vertices;
        for j in 0..m{for i in 0..n{
            let k=j*(n+1)+i;
            self.f.tri(v[k],v[k+n+1],v[k+1],25);
            self.f.tri(v[k+1],v[k+n+1],v[k+n+2],25);
        }}
    }
    fn oval(&mut self,p:V,rad:V,c:V,g:f32){
        self.grid(24,16,g,|u,v|{
            let (a,b)=(u*TAU).sin_cos();
            let (s,t)=((v-0.5)*PI).sin_cos();
            (p+V(a*t*rad.0,s*rad.1,b*t*rad.2),c)
        });
    }
    fn line(&mut self,p:[V;4],a:f32,b:f32,c:V,g:f32){
        self.grid(10,17,g,|u,v|{
            let dir=(curve(p,v+0.001)-curve(p,v-0.001)).unit();
            let nx=dir.cross(if dir.2.abs()>0.96{Y}else{Z}).unit();
            let (s,t)=(u*TAU).sin_cos();
            (curve(p,v)+(nx*s+dir.cross(nx)*t)*(a+(b-a)*v),c)
        });
    }
    fn rod(&mut self,a:V,b:V,w:f32,col:V){
        self.line([a,a.mix(b,0.33),a.mix(b,0.67),b],w,w,col,0.22);
    }
    fn lock(&mut self,p:[V;4],wide:f32,col:V,phase:f32){
        let t=self.r.time;
        let swing=self.r.follow[0]*(p[0].1-p[3].1).clamp(0.,2.7)*0.43;
        self.grid(22,34,0.16,|u,v|{
            let swish=v*v*(swing+0.025*(t*3.66+phase).sin());
            let dir=(curve(p,v+0.001)-curve(p,v-0.001)).unit();
            let side=dir.cross(Z).unit();
            let w=wide*(0.49+0.59*(PI*v).sin())*(1.-v.powi(5));
            let (a,b)=(TAU*u).sin_cos();
            let streak=(0.5+0.5*(a*15.+phase).sin()).powi(7);
            let band=(1.-(v-0.39-0.055*a).abs()*23.).max(0.);
            let c=col*(0.67+0.34*b.abs()+0.14*streak)+ICE*(0.17*band+0.11*v);
            (curve(p,v)+side*(a*w)+Z*(b*w*0.55)+X*swish,c)
        });
    }
    fn eye(&mut self,sign:f32){
        let r=self.r;
        let open=((1.-r.blink[usize::from(sign>0.)])*(1.-r.accent[2]*0.27)).clamp(0.,1.09);
        let lid=|t:f32,v:f32|{
            let a=(1.-t*t).max(0.).powf(0.68);
            let x=(0.304+0.208*t)*sign;
            let y=-0.077+0.043*t+0.028*a*(1.-open)+a*open*(-0.134+0.305*v);
            face(x,y)+Z*(0.014+0.037*a*v*(1.-v)*4.)
        };
        self.grid(72,38,-1.,|u,v|{
            let t=2.*u-1.;let pos=lid(t,v);
            let x=(pos.0-0.307*sign-r.look[0]*0.075)/0.124;
            let y=(pos.1+0.05-r.look[1]*0.059)/0.161;
            let d=x*x+y*y;
            let mut c=V(255.,245.,245.)*(1.-0.24*v.powi(5));
            if d<1.{
                let rays=((x.atan2(y)*19.).sin()+1.)*0.5;
                c=if d>0.78||d<0.273{INK}else{
                    V(32.,24.,67.).mix(TEAL,(-y+0.22).clamp(0.,1.))+ICE*((rays*0.19+0.22)*(-y).max(0.))
                };
                if (x+0.34).powi(2)+(y-0.37).powi(2)<0.063||(x-0.46).powi(2)+(y+0.38).powi(2)<0.016{
                    c=V(255.,255.,253.);
                }
            }
            (pos,c)
        });
        self.grid(42,4,-1.,|u,v|{
            let t=u*2.-1.;
            let p=lid(t,1.);
            (p+Z*0.009+Y*((v-0.23)*(0.006+0.039*(1.-t*t)+0.014*u)),INK)
        });
        let corner=lid(0.92,1.)+Z*0.008;
        for i in [0.,1.]{
            self.rod(corner,corner+V(sign*(0.062-0.021*i),0.027+0.038*i,-0.041),0.011,INK);
        }
        self.grid(28,3,-1.,|u,v|{
            let p=lid(2.*u-1.,0.);
            (p+Z*0.004-Y*(v*(0.002+0.008*u)),V(111.,49.,66.))
        });
        self.grid(36,4,-1.,|u,v|{
            let x=(0.135+u*0.36)*sign;
            let y=0.158+0.13*r.brow+sign*r.accent[0]*0.046+u*(0.10-0.13*r.brow)+0.043*(PI*u).sin()+0.038*v*(1.-u*u);
            (face(x,y)+Z*0.018,V(46.,52.,74.))
        });
    }
    fn head(&mut self){
        self.head=true;
        let r=self.r;
        let [jaw,o,e]=r.lips;
        self.grid(88,64,0.041,|u,v|{
            let y=-0.95+2.02*v;
            let (a,b)=((u-0.5)*TAU).sin_cos();
            let x=width(y)*a;
            let mut p=if b>=0.{face(x,y)}else{V(x,y,b*width(y))};
            p.1-=jaw*0.062*(1.-v*4.).max(0.);
            let blush=(-((x.abs()-0.429)/0.184).powi(2)-((y+0.26)/0.099).powi(2)).exp();
            (p,SKIN.mix(V(255.,117.,123.),blush*(0.44+r.smile*0.25)))
        });
        self.oval(V(0.,-0.321,0.887),V(0.038,0.013,0.009),V(193.,104.,97.),-0.1);
        let half=0.116+0.054*r.smile+0.051*e-0.075*o;
        let lip=|t:f32,v:f32|{
            let y=-0.475+0.026*t*r.accent[1]+0.048*r.smile*t*t+0.052*jaw-0.024*jaw*(1.-t*t)
                -v*(0.014+0.186*jaw)*(1.-t*t).max(0.).sqrt();
            face(t*half,y)+Z*0.023
        };
        self.grid(44,23,-1.,|u,v|{
            let t=u*2.-1.;
            let c=if v<0.21&&jaw>0.28&&t.abs()<0.8{V(255.,239.,225.)}
                else if v>0.62+0.3*t*t&&jaw>0.17{V(249.,104.,120.)}else{V(96.,29.,58.)};
            (lip(t,v),c)
        });
        self.grid(42,3,-1.,|u,v|{
            (lip(u*2.-1.,0.)+Y*(0.013*(v-0.5))+Z*0.006,V(137.,49.,66.))
        });
        for f in [-1.,1.]{self.eye(f);}
    }
    fn hair(&mut self){
        let t=self.r.time;
        self.grid(70,32,0.28,|u,v|{
            let (a,b)=(TAU*u).sin_cos();
            let (s,c)=(v*(2.61-1.42*b.max(0.).powi(2))).sin_cos();
            (V(0.907*s*a,0.12+c*1.10,-0.103+0.954*b*s),V(36.,151.,164.)*(0.92+0.094*(u*96.).sin()))
        });
        self.oval(V(0.,-0.33,-0.575),V(0.90,1.05,0.555),V(29.,85.,117.),0.28);
        for f in [-1.,1.]{
            for i in 0..5{
                let u=i as f32/4.;
                let end=V(f*(1.15+0.16*(t*3.+u*2.).sin()+u*0.36),-1.84+0.75*u,-0.67-0.32*u);
                self.lock([V(0.692*f,0.53,-0.42),V(f*(1.15+0.44*u),1.1-0.64*u,-0.81),
                    V(f*(1.23-0.43*u),-1.32,-0.24),end],0.242,V(38.,141.,164.)*(0.75+0.41*u),i as f32);
            }
            // Headband, anodised housings, neon ear fins.
            self.oval(V(0.82*f,0.54,-0.411),V(0.221,0.202,0.26),INK,0.4);
            let a=V(0.913*f,0.33,-0.15);
            let b=V(1.038*f,1.184,-0.145);
            let c=V(0.561*f,0.843,-0.088);
            for (s,z,col) in [(1.,0.,SUIT),(0.78,0.046,PINK),(0.61,0.065,INK)]{
                let mid=(a+b+c)*(1./3.);
                self.grid(3,3,-1.,|u,v|{
                    (mid.mix(a.mix(b.mix(c,u),v),s)+Z*z,col)
                });
            }
            for (x,w,r,col) in [(0.759,0.173,0.398,INK),(0.884,0.116,0.371,SUIT),(0.962,0.066,0.302,PINK),(0.991,0.092,0.249,INK)]{
                self.oval(V(f*x,-0.105,0.024),V(w,r,r*0.79),col,0.24);
            }
            for n in 0..3{
                let x=1.078*f;
                let z=(n as f32-1.)*0.071;
                let h=if n==1{0.104}else{0.064};
                self.rod(V(x,-0.1-h,z),V(x,-0.1+h,z),0.015,ICE);
            }
            for i in 0..3{
                let u=i as f32;
                self.lock([V(f*0.294,1.095,0.24),V(f*(0.831+u*0.026),0.98,0.49),V(f*(0.72-0.11*u),-0.13,0.45+0.086*u),
                    V(f*(0.76-0.12*u),-0.951+0.239*u,0.321+u*0.137)],0.133,TEAL*(0.85+0.049*u),u+f);
            }
            self.lock([V(0.24*f,1.11,0.22),V(0.29*f,1.,0.763),V(f*0.632,0.565,0.732),
                V(0.603*f,0.004,0.533)],0.191,TEAL*1.04,f);
        }
        // Swept fringe, parting and enamel hair clips.
        for i in 0..4{
            let u=i as f32/3.;
            self.lock([V(0.329-0.25*u,1.089,0.265),V(0.21-0.42*u,0.934,0.771),V(0.18-0.78*u,0.41,0.888),
                V(0.034-0.593*u,0.141+0.17*u,0.89-0.202*u)],0.171,TEAL*(0.95+0.13*u),u);
        }
        self.lock([V(0.22,1.113,0.223),V(0.353,0.839,0.813),V(0.281,0.443,0.838),V(0.419,0.199,0.737)],0.124,TEAL*1.099,2.);
        self.line([V(-0.23,1.193,-0.079),V(-0.31,1.438,0.169),V(0.194,1.517,0.167),V(0.24,1.307,0.09)],0.047,0.001,TEAL,0.32);
        for i in 0..2{
            let y=0.33+i as f32*0.094;
            self.rod(V(-0.745,y+0.121,0.655),V(-0.502,y,0.768),0.026,if i==0{PINK}else{GOLD});
        }
        self.line([V(-0.905,-0.301,0.124),V(-0.976,-0.61,0.91),V(-0.628,-0.64,1.),V(-0.471,-0.545,1.024)],0.021,0.014,INK,0.24);
        self.oval(V(-0.452,-0.541,1.024),V(0.118,0.068,0.071),INK,0.22);
        self.oval(V(-0.421,-0.535,1.088),V(0.048,0.019,0.012),ICE,-1.);
    }
    fn jacket(&mut self){
        self.head=false;
        let y=0.03*self.r.breath;
        self.oval(V(0.,-1.002+y,0.),V(0.263,0.615,0.259),SKIN,0.03);
        self.oval(V(0.,-2.54+y,-0.026),V(0.986,1.34,0.532),SUIT,0.11);
        self.oval(V(0.,-1.197+y,0.),V(0.331,0.154,0.315),INK,0.113);
        self.oval(V(0.,-1.166+y,0.),V(0.334,0.036,0.318),PINK,0.103);
        self.oval(V(0.,-1.201+y,0.327),V(0.096,0.105,0.043),GOLD,0.53);
        for f in [-1.,1.]{
            if self.r.body.is_none(){
            self.oval(V(f*0.886,-2.015+y,-0.012),V(0.468,0.661,0.512),INK,0.11);
            let elbow=V(f*1.109,-2.613+y,0.071);
            self.line([V(f*0.924,-1.976+y,0.),elbow,elbow-Y*0.34,elbow-Y*0.97],0.407,0.312,INK,0.15);
            for j in 0..3{
                let x=f*(0.942+0.086*j as f32);
                self.rod(V(x,-1.83+y,0.448),V(x+f*0.149,-2.004+y,0.428),0.019,if j==0{PINK}else{TEAL});
            }
            }
            let hood=[V(0.18*f,-1.272+y,-0.265),V(1.74*f,-1.08+y,-0.126),V(0.49*f,-1.434+y,0.415),V(0.088*f,-1.899+y,0.432)];
            self.line(hood,0.234,0.16,V(82.,68.,144.),0.165);
            self.line(hood.map(|p|p+V(0.058*f,0.131,0.066)),0.156,0.045,TEAL,0.142);
            self.line(hood.map(|p|p+V(0.114*f,0.056,0.134)),0.065,0.044,ICE,0.117);
            self.rod(V(0.42*f,-1.657+y,0.585),V(0.379*f,-2.21+y,0.661),0.026,GOLD);
            self.rod(V(0.42*f,-1.657+y,0.585),V(0.409*f,-1.811+y,0.61),0.043,INK);
        }
        self.rod(V(0.,-1.88+y,0.508),V(0.,-3.31,0.542),0.028,ICE);
        self.rod(V(-0.063,-1.983+y,0.591),V(0.066,-1.906+y,0.591),0.04,PINK);
    }
    fn hand(&mut self){
        let r=self.r;
        if r.lift<0.01{return;}
        let wave=if r.hand==1{0.32*(r.age*14.).sin()}else{0.};
        let wrist=V(0.93+0.138*(r.age*5.).sin(),-2.97+2.18*r.lift,1.02);
        let at=|x,y,z|wrist+rot(V(x,y,z),-0.27,0.13,-0.11+wave+if r.hand==3{1.35}else{0.});
        let base=V(1.125,-2.08,0.12);
        self.line([base,base+V(0.17,-0.26,0.3),wrist-Y*0.71-Z*0.18,wrist],0.34,0.174,SUIT,0.19);
        self.oval(wrist-Y*0.116,V(0.203,0.16,0.199),TEAL,0.34);
        self.oval(wrist-Y*0.052,V(0.176,0.081,0.192),INK,0.107);
        self.rod(wrist-Y*0.049,at(0.,0.174,0.),0.106,SKIN);
        self.grid(24,18,0.04,|u,v|{
            let (a,b)=(u*TAU).sin_cos();
            let (s,c)=((v-0.5)*PI).sin_cos();
            (at(0.171*c*a,0.194+0.226*s,0.105*c*b),SKIN)
        });
        for i in 0..5{
            let k=i as f32;
            let thumb=i==4;
            let bend=if r.hand==1||i==0||r.hand==2&&i==1{0.}else{1.};
            let root=if thumb{at(-0.117,0.132,0.056)}else{at((k-1.5)*0.081,0.317,0.011)};
            let len=[0.301,0.337,0.301,0.234,0.179][i];
            let spread=if thumb{-1.36}else if r.hand==2&&i<2{(k-0.5)*0.99}else{(k-1.5)*0.285};
            let dir=|a:f32|at(spread,a.cos(),a.sin())-wrist;
            let joint=root+dir(0.092+bend*0.887)*(len*0.53);
            let tip=joint+dir(0.181+bend*2.39)*(len*0.47);
            let w=if thumb{0.064}else{0.044-k*0.002};
            self.rod(root,joint,w,SKIN);self.rod(joint,tip,w,SKIN);
            self.oval(joint,V(w,w,w),SKIN,0.02);
            self.oval(tip,V(w,w,w),SKIN,0.02);
        }
    }
}

fn portrait(r:Rig,w:usize,h:usize)->Frame{
    let (eye,target,focal)=match r.cam{
        1=>(V(-0.37,0.136,4.52),V(0.,-0.028,0.02),1.625),
        2=>(V(2.42,0.385,4.69),V(0.,-0.276,0.111),1.447),
        3 if r.body.is_some()=>(V(-0.19,0.03,6.51),V(0.,-0.32,0.07),1.284),
        3=>(V(-1.22,0.47,5.83),V(0.,-0.648,0.037),1.354),
        _=>(V(0.,0.077,5.122),V(0.,-0.277,0.07),1.388),
    };
    let f=Frame{w,h,camera:Camera::look_at(eye,target,focal,w as f32/h as f32).unwrap(),
        forward:(target-eye).unit(),grain:0.,buf:vec![0;4*w*h],depth:vec![0.;w*h]};
    let mut m=Mesh{f,r,head:true,world:false,offset:V(0.038*r.breath+r.offset[0],0.031*r.breath+r.offset[1],r.offset[2]),points:vec![],vertices:vec![]};
    if r.actor==1{m.rook();}else{m.head();m.hair();m.jacket();if r.body.is_none(){m.hand();}}
    m.limbs();
    m.f
}
pub(in super::super) fn draw(d:&mut Canvas<'_>,s:&Studio,x:f64,y:f64,w:f64,h:f64,actor:usize){
    let Some(t)=d.c.image_painter() else{return;};
    let height=(h*1.32).min(940.) as usize;
    let width=(height as f64*w/h) as usize;
    let mut r=avatar::pose(s);
    r.actor=actor;
    let frame=portrait(r,width,height);
    t.draw_image_rgba(&frame.buf,width as u32,height as u32,x,y,w,h);
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn four_real_perspectives_render_with_open_and_closed_eyes(){
        let mut r=Rig{time:0.,body:None,switches:[false;5],actor:0,accent:[0.;3],offset:[0.;3],dials:[0.;7],capture:None,calibrated:false,follow:[0.;2],yaw:0.11,pitch:0.,roll:0.,look:[0.,0.],smile:0.6,brow:0.5,
            blink:[0.,0.],lips:[0.36,0.1,0.2],cam:0,hand:1,lift:1.,age:0.51,breath:0.1};
        let front=portrait(r,280,210);
        for i in 0..4{
            r.cam=i;r.blink=[1.,1.];
            let other=portrait(r,280,210);
            assert!(other.depth.iter().filter(|z|**z>0.).count()>4500);
            assert_ne!(other.buf,front.buf);
            let animal=portrait(Rig{actor:1,..r},280,210);
            assert_ne!(other.buf,animal.buf);
            let awake=portrait(Rig{actor:1,blink:[0.;2],..r},280,210);
            assert!(animal.buf.chunks_exact(4).zip(awake.buf.chunks_exact(4))
                .filter(|(a,b)|a!=b).count()>70);
            assert!(animal.depth.iter().filter(|z|**z>0.).count()>4500);
        }
    }
}
