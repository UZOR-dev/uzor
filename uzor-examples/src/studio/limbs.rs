//! A shared three-dimensional skeleton for both performers. Sleeve bones
//! use a constrained two-link solve. Finger segments follow the detected
//! phalanx directions, independently of camera angle and character scale.
use super::*;
use uzor_framework::production::dynamics::two_link;

fn v(p:[f32;3])->V{V(p[0],p[1],p[2])}
fn length(p:V)->f32{p.dot(p).sqrt()}

pub(super) fn torso(p:V,r:Rig)->V{
    let Some(b)=r.body else{return p;};
    let (a,z)=(v(b.shoulder(0)),v(b.shoulder(1)));
    let center=(a+z)*0.5;
    let axis=z-a;
    let roll=(-axis.1).atan2(axis.0.max(0.13)).clamp(-0.41,0.41)*0.84;
    let yaw=axis.2.clamp(-0.59,0.59)*0.57;
    let lean=(r.offset[2]*0.55+(axis.0-0.35)*0.86).clamp(-0.24,0.27);
    let pivot=V(0.,-1.42,0.);
    let chest=V(((center.0-0.5)*2.46).clamp(-0.52,0.52),((0.617-center.1)*1.46).clamp(-0.32,0.25),r.offset[2]*0.62);
    let shift=chest.mix(v(r.offset),((p.1+1.6)*0.86).clamp(0.,1.));
    let rig=rot(p-pivot,yaw,lean,roll)+pivot+shift;
    let rest=rot(p,r.yaw*0.21,0.,r.roll*0.15)+v(r.offset)*(1.+(p.1+0.69)*0.27).clamp(0.28,1.);
    rest.mix(rig,b.mix[0])
}

impl Mesh{
    pub(super) fn limbs(&mut self){
        let r=self.r;
        let Some(b)=r.body else{return;};
        let animal=r.actor==1;
        let cream=V(255.,226.,169.);
        let trim=if animal{V(246.,165.,69.)}else{TEAL};
        let cloth=if animal{V(42.,94.,99.)}else{V(44.,35.,76.)};
        let lining=if animal{V(79.,40.,35.)}else{INK};
        let (a,z)=(v(b.shoulder(0)),v(b.shoulder(1)));
        let center=(a+z)*0.5;
        let span=(z.0-a.0).clamp(0.29,0.52);
        let unit=(1.74/span).clamp(3.9,5.25);
        self.world=true;
        for side in 0..2{
            let f=if side==0{-1.}else{1.};
            let k=b.arm(side);
            let root=torso(V(f*0.824,if animal{-1.419}else{-1.674},-0.055),r);
            let wrist=v(b.point(k+3));
            let elbow=v(b.point(k));
            let weight=b.mix[1]*b.raw[k+6];
            let rest=root+V(0.298*f,-2.61,0.41);
            let mut goal=V(((wrist.0-center.0)*unit).clamp(-2.44,2.44),
                (-0.728+(center.1-wrist.1)*unit*1.16).clamp(-3.17,1.63),
                (0.6-0.77*wrist.2).clamp(0.67,1.48))+V(root.0-f*0.81,root.1+1.5,0.)*0.42;
            let [dx,dy,presence]=b.contact[side];
            if presence>0.{
                let face=V(0.,if animal{-0.443}else{-0.475},if animal{0.954}else{0.707});
                let lip=rot(face+Y*0.55,r.yaw,r.pitch,r.roll)-Y*0.55+self.offset;
                let anchor=V(lip.0+dx,lip.1+dy,(lip.2+0.29).clamp(0.74,1.52));
                goal=goal.mix(anchor,presence*b.mix[2]);
            }
            let pole=V((elbow.0-center.0)*unit*1.03+0.38*f,
                -1.53+(center.1-elbow.1)*unit,-0.21-0.49*elbow.2);
            let target=rest.mix(goal,weight);
            let guide=(root+V(1.13*f,-1.23,-0.4)).mix(pole,weight);
            let (joint,w)=two_link(root,target,guide,1.44,1.42)
                .unwrap_or((root+V(0.34*f,-1.25,0.),rest));
            let axis=(w-joint).unit();
            self.oval(root,V(0.327,0.337,0.333),cloth,0.11);
            self.line([root,root.mix(joint,0.32),root.mix(joint,0.72),joint],0.322,0.252,cloth,0.13);
            let up=(joint-root).unit();
            self.rod(root+up*0.28,root+up*0.347,0.318,if animal{cream}else{PINK});
            self.rod(root+up*0.371,root+up*0.414,0.315,trim);
            self.oval(joint,V(0.255,0.255,0.255),cloth,0.105);
            let tip=w-axis*0.071;
            self.line([joint,joint.mix(tip,0.22)+Z*0.043,tip-axis*0.35,tip],0.257,0.156,cloth,0.15);
            self.rod(w-axis*0.25,w-axis*0.046,0.185,lining);
            self.rod(w-axis*0.171,w-axis*0.108,0.193,trim);
            self.rod(w-axis*0.069,w-axis*0.043,0.178,if animal{cream}else{ICE});
            if w.1< -3.32{continue;}
            let mut offsets=[V::default();21];
            for j in 1..21{
                let p=v(b.point(k+9+(j-1)*3));
                offsets[j]=V(p.0,-p.1,-p.2);
            }
            let strength=b.mix[2]*b.raw[k+8]*weight;
            self.digits(w,axis,f,offsets,strength,animal);
        }
        self.world=false;
    }

    fn digits(&mut self,w:V,axis:V,f:f32,offset:[V;21],confidence:f32,animal:bool){
        let fur=if animal{V(74.,39.,44.)}else{SKIN};
        let pad=if animal{V(239.,128.,105.)}else{V(255.,182.,167.)};
        let palm=if animal{0.362}else{0.329};
        let up=V(axis.0,axis.1,axis.2*0.37).unit();
        let fallback=V(up.1,-up.0,0.)*f;
        let blend=confidence.clamp(0.,1.);
        let dir=up.mix(offset[9].unit(),blend).unit();
        let side=fallback.mix((offset[17]-offset[5]).unit(),blend).unit();
        let normal=side.cross(dir).unit();
        let cross=dir.cross(normal).unit();
        let heart=w+dir*(palm*0.53);
        let radius=if animal{0.202}else{0.169};
        let depth=if animal{0.124}else{0.091};
        self.oval(w,V(0.128,0.137,0.128),fur,0.08);
        self.grid(24,16,0.062,|u,v|{
            let (x,z)=(u*TAU).sin_cos();
            let (y,c)=((v-0.5)*PI).sin_cos();
            (heart+dir*(palm*0.654*y)+cross*(x*radius*c)+normal*(z*depth*c),fur)
        });
        if animal{
            let front=normal*f;
            self.grid(18,12,0.064,|u,v|{
                let (x,z)=(u*TAU).sin_cos();
                let (y,c)=((v-0.5)*PI).sin_cos();
                (heart+dir*(0.113*y)+cross*(x*0.117*c)+front*(0.105+z*0.022*c),pad)
            });
        }
        for (finger,base) in [1,5,9,13,17].into_iter().enumerate(){
            let thumb=finger==0;
            let spread=if thumb{-0.83}else{(finger as f32-2.5)*0.268};
            let rest=dir*(if thumb{0.39}else{0.91-0.41*spread*spread})+cross*spread;
            let raw=offset[base];
            let target=raw.unit()*length(raw).clamp(if thumb{0.22}else{0.75},1.13);
            let mut p=w+rest.mix(target,blend)*palm;
            let start=heart.mix(w,if thumb{0.46}else{0.11});
            self.rod(start,p,if animal{0.077}else{0.057},fur);
            let scale=if animal{0.86}else{1.};
            let size=[0.267,0.303,0.338,0.307,0.239][finger]*scale;
            for k in 0..3{
                let natural=(dir+cross*(spread*if thumb{1.57}else{0.72})+normal*(0.25+0.34*k as f32)*f).unit();
                let measured=(offset[base+k+1]-offset[base+k]).unit();
                let vector=natural.mix(measured,blend).unit();
                let q=p+vector*(size*[0.442,0.319,0.239][k]);
                let rad=(if animal{0.065}else{0.046})*(if thumb{1.15}else{1.})*(1.-0.08*k as f32);
                self.rod(p,q,rad,fur);
                self.oval(p,V(rad,rad,rad),fur,0.055);
                if k==2{
                    self.oval(q,V(rad,rad,rad),fur,0.04);
                    if animal{self.oval(q+normal*(0.77*rad*f),V(0.032,0.034,0.025),pad,0.065);}
                }
                p=q;
            }
        }
    }
}
