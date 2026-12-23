use super::*;

/// Global transforms. All rest orientations are identity. Parent indices precede children.
#[derive(Clone,Debug)]
pub struct Joint {
    pub name:String, pub parent:Option<usize>, pub pos:V, pub rot:Quat,
    pub(super) pivot:V,
}
impl Joint {
    fn carry(&self,p:V)->V {self.pos+self.rot*(p-self.pivot)}
}
#[derive(Default)]
pub struct Skeleton {
    pub joints:Vec<Joint>,
    pub feet:[usize;4], pub head:usize, pub lamp:usize, pub hood:usize, pub pipe:usize,
    pub(super) legs:[[usize;2];4], pub(super) neck:[usize;3],
    pub(super) ears:[usize;2], pub(super) tail:[usize;6], pub(super) reins:[usize;25],
    pub(super) body:usize, pub(super) chest:usize, pub(super) seat:usize,
    pub(super) cloak:[usize;12], pub(super) fringe:[usize;18],
    pub(super) shoulders:usize, pub(super) charm:[usize;5],
}
pub(super) const LIMBS:[[(f32,f32);3];4]=[
    [(304.,724.),(220.,972.),(198.,1149.)],
    [(362.,724.),(292.,969.),(325.,1149.)],
    [(642.,716.),(585.,972.),(534.,1149.)],
    [(692.,716.),(696.,967.),(692.,1149.)],
];
pub(super) const LANTERN:V=V::new(367.,539.,198.);
pub(super) const BIT:V=V::new(1051.,412.,84.);
pub(super) const REIN:V=V::new(685.,406.,216.);
pub(super) const PIPE:V=V::new(736.,163.,168.);
pub(super) fn charm_at(i:usize)->V {
    let u=i as f32/4.;
    v(764.+153.*u,715.-82.*u+27.*(PI*u).sin(),115.-28.*u)
}
pub(super) fn hem(u:f32)->V {
    v(304.+366.*u,731.-45.*u+16.*(TAU*u).sin(),160.+24.*(u*PI).sin())
}

fn rz(a:f32)->Quat {Quat::from_rotation_z(a)}
fn ry(a:f32)->Quat {Quat::from_rotation_y(a)}
// Periodic, damped, driven pendulum. Use the steady state so random seeking
// and real-time stepping share a phase and there is no startup transient.
fn swing(t:f32,length:f32,harmonic:f32,offset:f32)->f32 {
    let w=TAU*harmonic/6.;
    let natural=9.81/length;
    let damping=1.6*w;
    let lag=damping.atan2(natural-w*w);
    let response=natural/(natural-w*w).hypot(damping);
    response*((harmonic*t+offset-lag).sin()-(offset-lag).sin())
}
fn rope(a:V,b:V)->[V;25] {
    // Solve the sag for a strap of constant length and resample by arc length.
    let curve=|h:f32,u:f32|a.lerp(b,u)+V::Y*(4.*u*(1.-u)*h);
    let (mut lo,mut hi)=(0.,360.);
    let mut dist=[0.;65];
    for _ in 0..17 {
        let h=(lo+hi)*0.5;
        let mut last=a;
        for i in 1..=64 {
            let p=curve(h,i as f32/64.);
            dist[i]=dist[i-1]+last.distance(p);last=p;
        }
        if dist[64]<674. {lo=h}else{hi=h}
    }
    std::array::from_fn(|i|{
        let s=dist[64]*i as f32/24.;
        let j=dist.partition_point(|&d|d<s).clamp(1,64);
        curve((lo+hi)*0.5,((j-1) as f32+(s-dist[j-1])/(dist[j]-dist[j-1]))/64.)
    })
}

impl Skeleton {
    fn joint(&mut self,parent:usize,name:impl Into<String>,p:V,d:V,q:Quat)->usize {
        let id=self.joints.len();
        let (pos,rot)=if id==0 {(p+d,q)} else {
            let a=&self.joints[parent];
            (a.carry(p+d),a.rot*q)
        };
        self.joints.push(Joint{name:name.into(),parent:(id!=0).then_some(parent),pos,rot,pivot:p});
        id
    }

    /// Time in seconds, stride phase in radians, stride weight in [0,1].
    pub fn sample(seconds:f32,stride:f32,weight:f32)->Self {
        let mut r=Self::default();
        let k=weight.clamp(0.,1.);
        let t=seconds.rem_euclid(6.)*(TAU/6.);
        let breathe=t.sin();
        let step=stride.sin()*k;
        let bob=(stride*2.).sin()*k;
        let sw=|n:f32,p:f32|(t*n+p).sin()-p.sin();
        let root=r.joint(0,"Ground",v(500.,1206.,0.),V::ZERO,Quat::IDENTITY);
        // The visible breath belongs to the chest. Moving the hips even a
        // centimetre on near-straight legs caused the knees to pop at rest.
        r.body=r.joint(root,"Withers",v(502.,655.,0.),v(0.,8.*bob+6.*k,17.*step),rz(0.013*step));
        r.chest=r.joint(r.body,"Brisket",v(674.,655.,0.),v(1.7*breathe,-5.5*breathe,0.),rz(0.008*breathe));
        // Lateral pace. The lifted hoof swings forward while the loaded hoof
        // moves back at the ground speed. The two links solve to the ankle.
        for (i,p) in LIMBS.iter().enumerate(){
            let z=if i%2==0 {95.}else{-95.};
            let [hip,knee,ankle]=p.map(|(x,y)|v(x,y,z));
            let phase=(stride/TAU+(i%2) as f32*0.5+if i>1 {0.09}else{0.}).rem_euclid(1.);
            let (dx,lift)=if phase<0.6 {(0.30-phase,0.)}else{
                let u=(phase-0.6)/0.4;
                (-0.30+0.60*u*u*(3.-2.*u),(PI*u).sin().powi(2))
            };
            let target=ankle+v(dx*515.,-98.*lift,0.)*k;
            let h=r.joints[r.body].carry(hip);
            let dir=(target-h).normalize();
            let d=target.distance(h);
            let a=hip.distance(knee);
            let b=knee.distance(ankle);
            let along=(d*d+a*a-b*b)/(2.*d);
            let side=V::Z.cross(dir).normalize()*if i<2 {1.}else{-1.};
            let j=if k==0. { knee } else {
                h+along*dir+side*(a*a-along*along).max(0.).sqrt()
            };
            let mut parent=r.body;
            for (n,(base,end,start,finish)) in [(hip,knee,h,j),(knee,ankle,j,target)].into_iter().enumerate(){
                let q=Quat::from_rotation_arc((end-base).normalize(),(finish-start).normalize());
                let b=&r.joints[parent];
                let id=r.joint(parent,format!("Leg.{i}.{n}"),base,b.rot.inverse()*(start-b.pos)+b.pivot-base,b.rot.inverse()*q);
                parent=id;r.legs[i][n]=id;
            }
            let b=&r.joints[parent];
            r.feet[i]=r.joint(parent,format!("Foot.{i}"),ankle,b.rot.inverse()*(target-b.pos)+b.pivot-ankle,b.rot.inverse()*rz(-0.2*lift*k));
        }
        let mut parent=r.chest;
        for (i,p) in [v(708.,674.,0.),v(848.,639.,0.),v(920.,508.,0.)].into_iter().enumerate(){
            parent=r.joint(parent,format!("Neck.{i}"),p,V::ZERO,
                rz(0.022*sw(1.,i as f32*0.48)+0.029*bob)*ry(0.033*sw(1.,0.3)));
            r.neck[i]=parent;
        }
        r.head=r.joint(parent,"Crown",v(961.,392.,0.),V::ZERO,
            rz(-0.063*breathe+0.026*sw(2.,0.7)-0.055*bob)*ry(0.11*sw(1.,-0.4)+step*0.04));
        for (i,ear) in [1.,-1.].into_iter().enumerate(){
            let peak=if i==0 {1.55}else{4.45};
            let twitch=|t:f32|((t-peak).cos()*0.5+0.5).powi(54);
            let a=(twitch(t)-twitch(0.))*0.49;
            r.ears[i]=r.joint(r.head,format!("Ear.{i}"),v(954.,354.,ear*43.),V::ZERO,rz(a-0.07*breathe)*ry(ear*a));
        }
        parent=r.body;
        for i in 0..r.tail.len(){
            let p=v(244.-i as f32*14.,625.+i as f32*53.,12.);
            let wave=sw(2.,-0.48*i as f32);
            parent=r.joint(parent,format!("Tail.{i}"),p,V::ZERO,rz(0.051*wave+0.037*step)*ry(0.12*wave));
            r.tail[i]=parent;
        }
        r.seat=r.joint(r.body,"Saddle",v(528.,482.,0.),v(0.,-2.8*breathe,0.),Quat::from_rotation_x(-0.046*step));
        r.shoulders=r.joint(r.seat,"Spine",v(510.,409.,0.),v(0.,-3.*sw(2.,0.3),0.),rz(0.014*sw(2.,0.1)-0.038*step));
        r.hood=r.joint(r.shoulders,"Hood",v(586.,186.,47.),V::ZERO,
            rz(-0.036*sw(2.,0.65)+0.042*bob)*ry(0.085*sw(1.,-0.35)));
        r.pipe=r.joint(r.hood,"Pipe",PIPE,V::ZERO,Quat::IDENTITY);
        r.lamp=r.joint(r.seat,"Lantern",LANTERN,V::ZERO,rz(0.10*swing(t,0.27,3.,0.3)+0.19*step));
        for i in 0..r.charm.len(){
            r.charm[i]=r.joint(r.neck[0],format!("Medallion.{i}"),charm_at(i),V::ZERO,
                rz(0.12*swing(t,0.09,4.,i as f32*0.31)+0.21*bob));
        }
        for i in 0..r.fringe.len(){
            let u=i as f32/17.;
            r.fringe[i]=r.joint(r.seat,format!("Fringe.{i}"),hem(u),V::ZERO,
                rz(0.117*swing(t,0.13,3.,u*4.)+0.22*step));
        }
        for i in 0..r.cloak.len(){
            let u=i as f32/11.;
            let f=sw(2.,-5.*u);
            let move_by=v(-4.*u*f,-u*(19.*f+12.*sw(1.,-4.*u)+20.*k),u*(29.*sw(1.,-5.*u)+12.*step));
            r.cloak[i]=r.joint(r.shoulders,format!("Silk.{i}"),v(488.-300.*u,179.+134.*u,0.),move_by,Quat::from_rotation_x(u*f*0.167));
        }
        let line=rope(r.joints[r.shoulders].carry(REIN),r.joints[r.head].carry(BIT));
        for (i,base) in rope(REIN,BIT).into_iter().enumerate(){
            r.reins[i]=r.joint(0,format!("Rein.{i}"),base,line[i]-base,Quat::IDENTITY);
        }
        for b in &mut r.joints{
            b.pos=point(b.pos);
            b.rot=Quat::from_xyzw(-b.rot.x,b.rot.y,-b.rot.z,b.rot.w).normalize();
        }
        r
    }
}
