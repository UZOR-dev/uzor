//! Joint transforms for the cut illustrations.
use super::{interpolate,Pose};
use std::f64::consts::{PI,TAU};
type V=[f64;2];
// Water disturbed by the lip stays in the pool as the head lifts.
pub(super) const POOL_X:f64=1011.;

fn add(a:V,b:V)->V{[a[0]+b[0],a[1]+b[1]]}
fn sub(a:V,b:V)->V{[a[0]-b[0],a[1]-b[1]]}
fn length(a:V)->f64{a[0].hypot(a[1])}
fn spin(pt:V,angle:f64)->V{
    let (s,c)=angle.sin_cos();
    [pt[0]*c-pt[1]*s,pt[0]*s+pt[1]*c]
}
fn angle(a:V,b:V)->f64 { (a[0]*b[1]-a[1]*b[0]).atan2(a[0]*b[0]+a[1]*b[1]) }

#[derive(Clone,Copy)]
pub(super) struct Joint {
    pub origin:V,
    pub shift:V,
    pub angle:f64,
}
impl Joint{
    pub const STILL:Self=Self{origin:[0.,0.],shift:[0.,0.],angle:0.};
    // Rotation is in the isotropic poster plane, after registration.
    pub fn printed(self,p:V)->V{
        let [x,y]=sub(p,self.origin);
        let q=0.608/0.718;
        let v=spin([x*q,y],self.angle);
        add(add(self.origin,self.shift),[v[0]/q,v[1]])
    }
    pub fn at(self,p:V)->V{
        add(add(self.origin,self.shift),spin(sub(p,self.origin),self.angle))
    }
}
pub(super) struct Motion{
    pub drink:f64,
    pub jaw:Joint,
    pub leg:Joint,
    pub shin:Joint,
    pub toe:Joint,
    pub reach:f64,
    pub lift:f64,
    pub balance:f64,
    pub puff:f64,
}
impl Motion{
    pub fn new(pose:Pose,print:bool)->Self{
        let t=pose.ms/1000.;
        let phase=t*TAU/6.;
        let drink=interpolate((t-0.64)/1.44)*(1.-interpolate((t-3.74)/1.48));
        let sip=(t*8.).sin()*interpolate((drink-0.95)*20.);
        let jaw=Joint{origin:[828.,356.],shift:[90.*drink,130.*drink+2.*sip],
            angle:1.28*drink+0.013*sip+0.035*phase.sin()*(1.-drink)};

        let (drink,jaw)=if print{
            let u=pose.seconds/23.;
            let d=interpolate((u-0.5)/0.08)*(1.-interpolate((u-0.84)/0.09));
            let sip=(5.*pose.seconds).sin()*interpolate((d-0.94)/0.06);
            let wind=pose.wave(true);
            let joint=Joint{
                origin:[1019.,382.],
                shift:[75.*d-20.*(PI*d).sin(),326.*d+2.8*sip],
                angle:1.32*d+0.014*sip+(0.046*wind.sin()+0.013*(wind*2.).sin())*(1.-d),
            };
            (d,joint)
        }else{(drink,jaw)};

        // Reach, load the pad, dwell, then replace it. The supporting three
        // legs stay on the sand. Solve the knee from two fixed bone lengths.
        let (base,knee,ankle)=if print{
            ([604.,887.],[586.,1022.],[571.,1171.])
        }else{([602.,847.],[574.,974.],[533.,1156.])};
        let t=if print{pose.seconds-3.54}else{t};
        let f=((t-0.62)/1.14).clamp(0.,1.);
        let g=((t-3.17)/0.93).clamp(0.,1.);
        let reach=(interpolate(f)-interpolate(g))*(if print{53.}else{64.});
        let lift=((PI*f).sin().powi(2)+0.79*(PI*g).sin().powi(2))*(if print{42.}else{51.});
        let a=sub(knee,base);
        let b=sub(ankle,knee);
        let (l1,l2)=(length(a),length(b));
        let target=add(ankle,[reach,-lift]);
        let dir=sub(target,base);
        let d=length(dir).clamp((l1-l2).abs()+0.001,l1+l2);
        let q=(l1*l1-l2*l2+d*d)/(2.*d);
        let z=(l1*l1-q*q).max(0.).sqrt();
        let delta=[(dir[0]*q+dir[1]*z)/d,(dir[1]*q-dir[0]*z)/d];
        let dif=sub(delta,a);
        let leg=Joint{origin:base,shift:[0.,0.],angle:angle(a,delta)};
        let shin=Joint{origin:knee,shift:dif,angle:angle(b,sub(dir,delta))};
        let toe=Joint{origin:ankle,shift:[reach,-lift],angle:0.0058*lift};
        let puff=if t<3.{(t-1.69)/0.78}else{(t-4.03)/0.68};
        Self{drink,jaw,leg,shin,toe,reach,lift,balance:reach/70.+lift/51.,puff}
    }
    pub fn part(&self,name:&str,original:bool)->Joint{
        match name{
            "poll" if original=>self.jaw,
            "upper"=>self.leg, "shin"=>self.shin,"pad"=>self.toe,
            "moving-contact"=>Joint{shift:[self.reach,0.],..Joint::STILL},
            _=>Joint::STILL,
        }
    }
}
