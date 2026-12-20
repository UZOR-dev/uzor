//! Procedural room and articulated visitor. A vertex contains position,
//! flat normal, sRGB paint, UV and material (-1 paint, -2 lamp, 0..8 prints).
use glam::{Vec3,Quat};
use std::cell::RefCell;
use std::f32::consts::TAU;
#[path="shapes.rs"] mod shapes;
struct Mesh{
    data:Vec<f32>,
    origin:Vec3,
    yaw:Quat,
    // Set only for freshly generated, opaque arena geometry. Retained meshes
    // must keep every face because the camera can turn without rebuilding them.
    crowd_eye:Option<Vec3>,
}
fn v(x:f32,y:f32,z:f32)->Vec3{Vec3::new(x,y,z)}
const WOOD:u32=0x875648;
const EDGE:u32=0x492f39;
const DARK:u32=0x242239;
const SHELL:u32=0xcebaa0;
const GLOW:u32=0x1000000;

// The CRT, its glass, the operator and the webcam all use one desk transform.
#[derive(Clone,Copy)]
struct Terminal{center:Vec3,turn:f32}
fn desk()->Terminal{Terminal{center:v(-0.88,1.45,-3.),turn:0.}}
impl Terminal{
    const GLASS:Vec3=Vec3::new(0.,0.02,0.428);
    const WIDTH:f32=0.995;
    const HEIGHT:f32=0.68;
    const PIVOT:Vec3=Vec3::new(0.,0.565,0.354);
    const OPERATOR:Vec3=Vec3::new(0.,-0.045,1.53);
    fn rotation(self)->Quat{Quat::from_rotation_y(self.turn)}
    fn at(self,p:Vec3)->Vec3{self.center+self.rotation()*p}
    fn axis()->Vec3{(Self::OPERATOR-Self::PIVOT).normalize()}
    fn lens()->Vec3{Self::PIVOT+Self::axis()*0.096}
    fn pose(self)->[f32;14]{
        let mut data=[0.;14];
        let q=self.rotation();
        data[0..3].copy_from_slice(&self.at(Self::lens()).to_array());
        data[3..6].copy_from_slice(&(q*Self::axis()).to_array());
        data[6..9].copy_from_slice(&self.at(Self::GLASS).to_array());
        data[9..12].copy_from_slice(&(q*Vec3::X).to_array());
        data[12]=Self::WIDTH;data[13]=Self::HEIGHT;
        data
    }
}
thread_local!{static TERMINAL:[f32;14]=desk().pose();}
#[no_mangle]
pub extern "C" fn room_terminal()->*const f32{TERMINAL.with(|m|m.as_ptr())}


// Arm angles are relative to the chest. The elbow and hand are downstream
// of the shoulder, including during recoil, a slide and the first-person pass.
pub(super) const STRIKE:f32=0.40;

#[derive(Clone,Copy,Default)]
struct Reach{remaining:f32,carrying:bool,pitch:f32}

impl Reach{
    fn from_room(room:&super::Room)->Self{
        Self{remaining:room.props.punch,carrying:room.props.held.is_some(),pitch:room.pitch}
    }
    fn arm(self,d:f32,swing:f32,duck:f32)->[Vec3;3]{
        let shoulder=v(d*0.205,1.173,0.);
        let rest=-swing*0.63+duck*0.48;
        let (mut raise,mut bend,mut spread,mut cross)=(rest,0.42,0.30*d,-0.10*d);
        if d>0.&&self.carrying{
            raise=0.67+duck*0.62;
            bend=1.18;
            spread=0.34;
            cross=-0.16;
        }else if self.remaining>0.{
            let t=1.-self.remaining/STRIKE;
            let smooth=|x:f32|{let a=x.clamp(0.,1.);a*a*(3.-2.*a)};
            let guard=smooth(t/0.22)*smooth((1.-t)/0.38);
            let reach=smooth((t-0.18)/0.25)*smooth((0.82-t)/0.34);
            let aim=self.pitch.clamp(-0.65,0.65)+duck*0.87;
            raise+=(0.29+aim*0.45-rest)*guard;
            bend+=1.36*guard;
            if d>0.{
                raise+=(1.25+aim*0.55)*reach;
                bend-=1.63*reach;
                spread+=0.24*guard-0.64*reach;
                cross-=0.20*reach;
            }
        }
        let link=|a:f32,b:f32|v(b,-a.cos(),-a.sin()).normalize();
        let elbow=shoulder+link(raise,spread)*0.274;
        let hand=elbow+link(raise+bend,cross)*0.253;
        [shoulder,elbow,hand]
    }
}

fn swing(walk:f32,amount:f32,duck:f32,air:f32)->f32{
    (walk.sin()*(1.-air)+air*0.86)*amount*(1.-duck)
}
fn body_y(height:f32,walk:f32,amount:f32,air:f32,duck:f32)->f32{
    0.062+height-duck*0.556+amount*(walk*2.).cos()*0.022*(1.-air)
}
fn chest(duck:f32)->(Vec3,Quat){
    (v(0.,0.74,0.),Quat::from_rotation_x(-duck*0.87))
}

fn third_person(room:&super::Room)->bool{room.out[10]>0.44}
fn right_arm(room:&super::Room)->[Vec3;3]{
    let m=&room.motion;
    let air=if m.grounded{0.}else{1.};
    let mut reach=Reach::from_room(room);
    if !third_person(room){
        let eye=Vec3::from_slice(&room.out[7..10]);
        let turn=Quat::from_rotation_y(-room.yaw)*Quat::from_rotation_x(room.pitch);
        reach.pitch=0.;
        let [a,b,c]=reach.arm(1.,0.,0.);
        let shoulder=eye+turn*v(0.223,-0.237,-0.072);
        return [a,b,c].map(|p|shoulder+turn*(p-a));
    }
    let base=v(room.x,body_y(m.height,room.stride,room.moving,air,m.crouch),room.z);
    let turn=Quat::from_rotation_y(-room.face);
    let (pivot,tilt)=chest(m.crouch);
    reach.arm(1.,swing(room.stride,room.moving,m.crouch,air),m.crouch)
        .map(|p|base+turn*(pivot+tilt*(p-pivot)))
}

thread_local!{static ARM:RefCell<[f32;9]>=const{RefCell::new([0.;9])};}
#[no_mangle]
pub extern "C" fn room_arm()->*const f32{
    super::ROOM.with(|state|ARM.with(|slot|{
        let mut out=slot.borrow_mut();
        for (xyz,p) in out.chunks_exact_mut(3).zip(right_arm(&state.borrow())){
            xyz.copy_from_slice(&p.to_array());
        }
        out.as_ptr()
    }))
}

#[cfg(test)]
mod arm_tests{
    use super::*;
    #[test]
    fn punch_recovers_on_the_48th_tick(){
        let mut r=super::super::Room::default();
        r.action(21,999);
        for _ in 0..47{r.props.tick(1./120.);}
        assert!(r.props.punch>0.);
        r.props.tick(1./120.);
        assert_eq!(r.props.punch,0.);
        r.action(21,999);
        assert_eq!(r.props.punch,STRIKE);
    }
    #[test]
    fn shoulder_stays_on_chest_and_links_keep_length(){
        let mut room=super::super::Room::default();
        for third in [true,false]{
            room.third=third;
            for duck in [0.,0.5,1.]{
                room.motion.crouch=duck;
                room.face=0.63;
                room.snapshot();
                assert_eq!(third_person(&room),third);
                let anchor=right_arm(&room)[0];
                if third&&duck==0.{assert!((anchor.y-1.235).abs()<0.001);}
                for frame in 0..=48{
                    room.props.punch=STRIKE*(1.-frame as f32/48.);
                    let [a,b,c]=right_arm(&room);
                    assert!(a.distance(anchor)<1e-5);
                    assert!((a.distance(b)-0.274).abs()<1e-5);
                    assert!((b.distance(c)-0.253).abs()<1e-5);
                    if frame==22{assert!(c.distance(a)>0.51);}
                }
            }
        }
    }
}

impl Mesh{
    fn sleeve(&mut self,[shoulder,elbow,hand]:[Vec3;3],fist:bool){
        self.oval(shoulder,Vec3::splat(0.108),0x459590);
        self.rod(shoulder,elbow,0.111,0.093,0x459590);
        self.oval(elbow,Vec3::splat(0.094),0x337984);
        self.rod(elbow,hand,0.095,0.068,0x337984);
        self.rod(elbow.lerp(hand,0.77),elbow.lerp(hand,0.93),0.077,0.074,0xf7a643);
        self.oval(hand,Vec3::splat(if fist{0.088}else{0.072}),0xffc399);
    }
    fn new()->Self{Self{data:vec![],origin:Vec3::ZERO,yaw:Quat::IDENTITY,crowd_eye:None}}
    fn push(&mut self,p:Vec3,n:Vec3,c:u32,uv:[f32;2],kind:f32){
        self.data.extend((self.origin+self.yaw*p).to_array());
        self.data.extend((self.yaw*n).to_array());
        for shift in [16,8,0]{self.data.push(((c>>shift)&255) as f32/255.);}
        self.data.extend(uv);
        self.data.push(if c>=GLOW{-2.}else{kind});
    }
    fn poly(&mut self,p:[Vec3;4],c:u32,t:f32){
        let n=(p[1]-p[0]).cross(p[2]-p[0]).normalize_or_zero();
        for i in [0,1,2,2,3,0]{self.push(p[i],n,c,[[0.,1.],[1.,1.],[1.,0.],[0.,0.]][i],t);}
    }
    fn print(&mut self,pos:Vec3,across:Vec3,up:Vec3,id:i32){
        let (x,y)=(across*0.5,up*0.5);
        self.poly([pos-x-y,pos+x-y,pos+x+y,pos-x+y],0xffffff,id as f32);
    }
    fn block(&mut self,p:Vec3,s:Vec3,q:Quat,c:u32){
        let [x,y,z]=[Vec3::X,Vec3::Y,Vec3::Z].map(|a|q*(a*s)*0.5);
        let eye=self.crowd_eye.map(|eye|self.yaw.conjugate()*(eye-self.origin)-p);
        for (u,w,t) in [(x,y,z),(z,y,-x),(x,-z,y)]{
            for d in [1.,-1.]{
                if eye.is_some_and(|eye|eye.dot(t)*d<t.length_squared()){continue}
                let b=p+t*d;
                self.poly([b-u*d-w,b+u*d-w,b+u*d+w,b-u*d+w],c,-1.);
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn b(&mut self,x:f32,y:f32,z:f32,w:f32,h:f32,d:f32,c:u32){
        self.block(v(x,y,z),v(w,h,d),Quat::IDENTITY,c);
    }
    fn beam(&mut self,a:Vec3,b:Vec3,r:f32,c:u32){
        let axis=b-a;
        if axis.length_squared()<1e-8{return}
        self.block((a+b)*0.5,v(2.*r,2.*r,axis.length()),Quat::from_rotation_arc(Vec3::Z,axis.normalize()),c);
    }
    fn rod(&mut self,a:Vec3,b:Vec3,r:f32,s:f32,c:u32){
        if let Some(eye)=self.crowd_eye{
            // Distant limbs and thin hoops occupy a few pixels. A prism uses
            // at most six visible triangles instead of 32 sides and caps.
            let midpoint=self.origin+self.yaw*((a+b)*0.5);
            if r.max(s)<0.06||eye.distance_squared(midpoint)>4.5*4.5{
                self.beam(a,b,(r+s)*0.5,c);return
            }
        }
        let axis=(b-a).normalize_or_zero();
        if axis==Vec3::ZERO{return}
        let eye=self.crowd_eye.map(|p|self.yaw.conjugate()*(p-self.origin));
        let base=axis.any_orthonormal_vector();
        let radial=axis.cross(base);
        let edge=|i:usize|{let (sn,cs)=(i as f32*TAU/8.).sin_cos();base*sn+radial*cs};
        for i in 0..8{
            let (u,w)=(edge(i),edge(i+1));
            // A closed tapered limb needs only its outward-facing half in
            // the projected crowd. Retained meshes keep the full silhouette.
            let side=[a+u*r,a+w*r,b+w*s,b+u*s];
            let outward=(side[2]-side[0]).cross(side[1]-side[0]);
            if eye.is_none_or(|p|outward.dot(p-side[0])>=0.){
                self.poly(side,c,-1.);
            }
            // One triangle per cap sector. Duplicating the centre in a quad
            // used to emit a second zero-area triangle for every sector.
            if r>0.&&eye.is_none_or(|p|axis.dot(p-a)<=0.){
                for point in [a,a+w*r,a+u*r]{self.push(point,axis,c,[0.,0.],-1.)}
            }
            if s>0.&&eye.is_none_or(|p|axis.dot(p-b)>=0.){
                for point in [b,b+u*s,b+w*s]{self.push(point,-axis,c,[0.,0.],-1.)}
            }
        }
    }
    fn oval(&mut self,p:Vec3,size:Vec3,c:u32){
        let at=|i:usize,j:usize|{
            let (sn,cs)=(i as f32*TAU/10.).sin_cos();
            let (h,r)=((j as f32/5.-0.5)*TAU*0.5).sin_cos();
            p+v(sn*r,h,cs*r)*size
        };
        for j in 0..5{for i in 0..10{
            self.poly([at(i,j),at(i+1,j),at(i+1,j+1),at(i,j+1)],c,-1.);
        }}
    }
    fn contact(&mut self,x:f32,y:f32,z:f32,w:f32,d:f32){
        self.oval(v(x,y,z),v(w,0.008,d),0x241d30);
    }
    // Keys carry their MIDI note or pad ID in the material channel. The
    // renderer can animate just one key and pick the same triangles.
    fn key(&mut self,at:Vec3,size:Vec3,paint:u32,id:u32){
        let start=self.data.len();
        self.block(at,size,Quat::IDENTITY,paint);
        for vertex in self.data[start..].chunks_exact_mut(12){vertex[11]=-100.-id as f32;}
    }
    fn instrument(&mut self){
        self.origin=v(1.86,1.04,-2.945);
        self.b(0.,0.067,0.,1.992,0.144,0.76,0x211d30);
        self.b(0.,0.138,0.,1.978,0.05,0.75,0x49405b);
        for d in [-1.,1.]{
            self.b(0.984*d,0.109,0.,0.047,0.218,0.785,0xa75137);
            self.b(0.98*d,0.22,0.,0.037,0.009,0.78,0xda8255);
        }
        self.b(0.,0.166,0.121,1.91,0.015,0.46,0x201c2b);
        self.b(0.,0.186,-0.23,1.91,0.053,0.28,0x302a41);
        self.b(0.,0.203,-0.084,1.905,0.01,0.014,0xd39865);
        for octave in 0..3{
            for (i,key) in [0,2,4,5,7,9,11].into_iter().enumerate(){
                let x=(octave as f32*7.+i as f32-10.)*0.089;
                let id=48+octave*12+key;
                self.key(v(x,0.188,0.139),v(0.085,0.055,0.429),0xffedc7,id);
                if !matches!(key,4|11){
                    self.key(v(x+0.0445,0.238,0.057),v(0.053,0.058,0.252),0x241e31,id+1);
                }
            }
        }
        for (i,c) in [0xff7653,0x62efca,0xffcb45,0xbb83ff].into_iter().enumerate(){
            let x=-0.843+i as f32*0.181;
            self.b(x,0.221,-0.23,0.166,0.02,0.172,0x141526);
            self.key(v(x,0.238,-0.23),v(0.147,0.026,0.149),c,1+i as u32);
            for j in 0..=i{self.b(x+(j as f32-i as f32*0.5)*0.024,0.223,-0.117,0.012,0.006,0.008,GLOW+c);}
        }
        self.b(-0.027,0.225,-0.231,0.293,0.024,0.18,DARK);
        self.b(-0.027,0.238,-0.231,0.265,0.003,0.152,0x134f4b);
        for j in 0..31{
            let x=j as f32*0.008;
            self.b(-0.147+x,0.242,-0.232+(x*63.).sin()*0.039,0.007,0.002,0.019,GLOW+0x9efeac);
        }
        for j in 0..4{
            let x=0.192+j as f32*0.123;
            self.rod(v(x,0.212,-0.238),v(x,0.273,-0.238),0.045,0.042,0x171427);
            self.b(x-0.007+j as f32*0.004,0.275,-0.263,0.008,0.004,0.031,0xf5c477);
            for k in 0..3{self.b(x-0.027+k as f32*0.027,0.215,-0.154,0.018,0.003,0.008,if k<=j{GLOW+0xff8261}else{0x683041});}
        }
        for j in 0..10{self.b(0.653+j as f32*0.027,0.215,-0.232,0.013,0.005,0.177,0x151527);}
        self.origin=Vec3::ZERO;
    }
    fn speaker(&mut self,p:Vec3,yaw:f32){
        self.origin=p;self.yaw=Quat::from_rotation_y(yaw);
        self.b(0.,0.,0.,0.357,0.57,0.311,0x563444);
        self.b(0.,0.,0.161,0.324,0.536,0.029,0x1b1929);
        for (y,r) in [(-0.085,0.124),(0.14,0.062)]{
            self.rod(v(0.,y,0.176),v(0.,y,0.183),r,r,0x97706b);
            self.rod(v(0.,y,0.184),v(0.,y,0.198),r*0.9,r*0.64,0x38344b);
            self.rod(v(0.,y,0.199),v(0.,y,0.21),r*0.43,r*0.32,0x131221);
        }
        self.b(0.113,0.175,0.18,0.024,0.024,0.016,GLOW+0x9dffd1);
        self.origin=Vec3::ZERO;self.yaw=Quat::IDENTITY;
    }
    fn deck(&mut self){
        self.b(3.095,0.535,-2.95,0.427,0.97,0.84,WOOD);
        self.b(3.095,1.015,-2.95,0.46,0.058,0.86,EDGE);
        self.b(3.095,1.095,-3.146,0.395,0.115,0.36,0x965451);
        self.speaker(super::plan::MONITOR,0.);
        for (i,c) in [0x975972,0xe29d5c,0x386473].into_iter().enumerate(){
            self.block(v(3.09,1.058+i as f32*0.022,-2.756),v(0.395,0.021,0.39),Quat::from_rotation_y(i as f32*0.04),c);
        }
        self.b(3.09,1.149,-2.757,0.421,0.073,0.391,0xb97864);
        self.b(3.09,1.194,-2.757,0.417,0.022,0.388,0x312f40);
        for (i,(r,c)) in [(0.171,0x997470),(0.163,0x181929),(0.065,0xe25b45),(0.016,SHELL)].into_iter().enumerate(){
            let y=1.206+i as f32*0.006;
            self.rod(v(3.055,y,-2.755),v(3.055,y+0.006,-2.755),r,r,c);
        }
        self.rod(v(3.25,1.21,-2.893),v(3.176,1.24,-2.69),0.008,0.008,SHELL);
        self.b(3.176,1.237,-2.69,0.027,0.024,0.041,0xe18c49);
        self.b(3.253,1.21,-2.616,0.029,0.011,0.032,GLOW+0xff9a5c);
    }
    fn terminal(&mut self,desk:Terminal){
        let restore=(self.origin,self.yaw);
        self.origin=desk.center;self.yaw=desk.rotation();
        self.b(0.,-0.48,0.,0.63,0.16,0.59,EDGE);
        self.b(0.,0.,0.,1.22,0.93,0.73,SHELL);
        self.b(0.,0.02,0.38,1.09,0.77,0.075,0x3c3942);
        self.print(Terminal::GLASS,Vec3::X*Terminal::WIDTH,Vec3::Y*Terminal::HEIGHT,1);
        self.b(0.38,-0.40,0.43,0.06,0.021,0.018,GLOW+0x9fff87);
        // Hinge clamped to the top bezel. Both lens geometry and view use its axis.
        let pivot=Terminal::PIVOT;
        let axis=Terminal::axis();
        let tilt=Quat::from_rotation_arc(Vec3::Z,axis);
        self.b(0.,0.478,0.306,0.161,0.029,0.15,DARK);
        self.b(0.,0.518,0.324,0.068,0.078,0.052,0x565374);
        self.block(pivot,v(0.227,0.099,0.087),tilt,DARK);
        self.rod(pivot+axis*0.042,pivot+axis*0.083,0.039,0.033,0x86819f);
        self.block(Terminal::lens()-axis*0.014,v(0.047,0.047,0.008),tilt,0x1b274c);
        self.block(pivot+axis*0.045+Vec3::X*0.081,v(0.014,0.012,0.007),tilt,GLOW+0xff5839);
        (self.origin,self.yaw)=restore;
    }
    fn studio(&mut self,level:usize){
        // Recessed floor, wall mouldings and a rug.
        self.b(0.,-0.09,0.,9.2,0.16,7.3,EDGE);
        for i in 0..28{
            let z=i as f32*0.26-3.51;
            for k in -2..=2{
                let x=k as f32*2.35+(i%3) as f32*0.61-0.67;
                self.b(x,-0.032,z,2.34,0.06,0.252,[0x88564c,0x794942,0x714541,0x885247][(i*9+(k+2) as usize)%4]);
            }
        }
        self.b(0.,3.53,0.,9.2,0.12,7.3,0x60546a);
        for i in 0..4{
            self.yaw=Quat::from_rotation_y(i as f32*TAU/4.);
            let (x,z)=if i%2==0{(9.2,-3.65)}else{(7.3,-4.6)};
            self.b(0.,1.75,z-0.066,x,3.54,0.13,0x938292);
            self.b(0.,0.49,z+0.01,x,0.98,0.05,0x534052);
            for h in [0.085,0.96,3.4]{self.b(0.,h,z+0.07,x,0.10,0.12,EDGE);}
            for j in -9..=9{self.b(j as f32*0.48,0.51,z+0.04,0.025,0.88,0.02,0x674954);}
        }
        self.yaw=Quat::IDENTITY;
        for x in [-4.47,-2.16,0.55,4.48]{self.b(x,1.72,-3.55,0.115,3.5,0.15,EDGE);}
        self.b(0.1,0.009,0.56,5.3,0.018,3.63,0xa34543);
        self.b(0.1,0.023,0.56,5.10,0.014,3.44,0xd99059);
        let rug=[0x62334b,0x783c36,0x285248,0x304075,0x66253c,0x573272,0x7d5842][level];
        self.b(0.1,0.032,0.56,4.99,0.012,3.33,rug);
        if level>0{
            let neon=GLOW+[0xff9053,0x71edab,0x75bfff,0xff5d4b,0xcd97fd,0xeaff63][level-1];
            // Each stop leaves a new groove above the workstation.
            for j in 0..level{
                let x=-1.85+j as f32*0.39;
                self.rod(v(x,2.88,-3.561),v(x,2.88,-3.526),0.179,0.179,0x302437);
                self.rod(v(x,2.88,-3.521),v(x,2.88,-3.514),0.063,0.063,neon);
            }
            self.b(2.42,3.21,-3.37,3.35,0.045,0.045,neon);
            for j in 0..=level{
                self.b(-3.73,2.83,-1.7+j as f32*0.45,0.09,0.24,0.09,neon);
            }
        }
        for k in 0..18{
            for y in [-0.95,2.06]{
                self.block(v(-2.16+k as f32*0.266,0.042,y),v(0.14,0.01,0.14),Quat::from_rotation_y(0.78),0xc77b59);
            }
        }
        // The large window has a moving texture, layered mullions and blinds.
        self.b(2.42,2.05,-3.55,3.54,2.43,0.14,EDGE);
        self.print(v(2.42,2.05,-3.46),Vec3::X*3.34,Vec3::Y*2.26,0);
        for x in [0.74,1.87,2.98,4.10]{self.b(x,2.05,-3.415,0.052,2.31,0.07,DARK);}
        for y in [0.95,1.93,3.18]{self.b(2.42,y,-3.412,3.4,0.058,0.06,DARK);}
        for j in 0..5{self.b(2.42,3.16-j as f32*0.093,-3.33,3.53,0.048,0.13,0x47374f);}
        self.b(2.42,0.91,-3.33,3.62,0.12,0.37,WOOD);
        self.b(2.0,0.47,-2.99,2.22,0.90,0.83,WOOD);
        self.b(2.,0.96,-2.98,2.32,0.12,0.91,EDGE);
        for n in 0..3{
            self.b(2.,0.2+n as f32*0.29,-2.54,2.06,0.24,0.08,0xb67555);
            self.b(2.,0.2+n as f32*0.29,-2.49,0.43,0.04,0.045,SHELL);
        }
        self.instrument();
        self.deck();
        // Desk and beige workstation.
        self.b(-0.88,0.82,-2.89,3.28,0.14,1.34,WOOD);
        self.b(-0.88,0.76,-2.22,3.28,0.055,0.06,0xe29b6a);
        for x in [-2.27,0.53]{self.b(x,0.39,-2.84,0.18,0.78,1.18,EDGE);}
        self.terminal(desk());
        self.b(0.14,1.29,-3.,0.48,0.81,0.72,0xaf9d88);
        for j in 0..5{self.b(0.14,1.57-j as f32*0.068,-2.63,0.336,0.04,0.024,EDGE);}
        self.b(0.15,1.07,-2.62,0.05,0.05,0.026,GLOW+0xff7442);
        self.b(-0.86,0.93,-2.40,0.95,0.07,0.32,SHELL);
        for k in 0..4{for j in 0..13{
            self.b(-1.27+j as f32*0.068,0.98,-2.501+k as f32*0.067,0.059,0.034,0.057,if j<12{0x756476}else{0xe66b48});
        }}
        self.oval(v(-0.13,0.944,-2.38),v(0.089,0.062,0.13),SHELL);
        self.rod(v(-1.76,0.9,-2.44),v(-1.76,1.14,-2.44),0.079,0.11,0xf5b048);
        self.rod(v(-1.76,1.14,-2.44),v(-1.76,1.15,-2.44),0.084,0.084,0x462e32);
        self.rod(v(-1.94,0.91,-3.01),v(-2.18,1.56,-3.01),0.033,0.033,DARK);
        self.rod(v(-2.18,1.56,-3.01),v(-1.88,2.04,-3.01),0.035,0.035,DARK);
        self.rod(v(-1.88,2.04,-3.01),v(-1.79,1.80,-3.01),0.11,0.26,0xe87839);
        self.oval(v(-1.75,1.77,-3.01),Vec3::splat(0.10),GLOW+0xffedb5);
        for i in 0..3{
            self.b(-0.9+i as f32*0.44,2.37+(i%2) as f32*0.09,-3.57,0.33,0.41,0.02,0xead8b1);
            for j in 0..4{self.b(-0.9+i as f32*0.44,2.44+(i%2) as f32*0.09-j as f32*0.064,-3.55,0.23,0.024,0.01,EDGE);}
        }
        self.b(-2.99,2.01,-3.56,1.40,2.02,0.11,EDGE);
        self.print(v(-2.99,2.01,-3.493),Vec3::X*1.275,Vec3::Y*1.89,2);
        self.interior(level);
    }
    fn ceramic_cat(&mut self){
        // A ceramic cat, based on the artwork on the terminal.
        self.b(-4.06,1.37,-0.46,0.42,0.09,0.58,0xdf945b);
        self.oval(v(-4.07,1.52,-0.46),v(0.126,0.15,0.141),0xeac690);
        self.oval(v(-4.06,1.73,-0.46),v(0.18,0.17,0.205),0x3c3657);
        for d in [-1.,1.]{
            self.rod(v(-4.06,1.83,-0.46+d*0.126),v(-4.06,1.962,-0.46+d*0.183),0.083,0.009,0x463750);
            self.oval(v(-3.898,1.754,-0.46+d*0.079),v(0.024,0.042,0.031),GLOW+0xb6f798);
            self.oval(v(-3.972,1.436,-0.46+d*0.094),v(0.094,0.054,0.062),0xfed2a4);
        }
        self.b(-3.866,1.68,-0.46,0.026,0.029,0.044,0xf5aac0);
        // Seven-segment embossing on the underside of the actual base.
        for (i,bits) in [0b1011011,0b0111111,0b0000111].into_iter().enumerate(){
            let z=-0.46+(1.-i as f32)*0.163;
            for (k,(u,w)) in [(0.,1.),(1.,0.5),(1.,-0.5),(0.,-1.),(-1.,-0.5),(-1.,0.5),(0.,0.)].into_iter().enumerate(){
                if bits&(1<<k)==0{continue;}
                let (dx,dz)=if u==0.{(0.017,0.105)}else{(0.079,0.017)};
                self.b(-4.06+w*0.089,1.323,z-u*0.053,dx,0.005,dz,0x4c2631);
            }
        }
    }
    fn interior(&mut self,level:usize){
        self.b(-4.51,1.34,0.2,0.15,2.7,4.24,EDGE);
        for z in [-1.88,0.39,2.29]{self.b(-4.14,1.35,z,0.72,2.7,0.086,WOOD);}
        for y in [0.12,0.74,1.29,1.98,2.65]{self.b(-4.14,y,0.2,0.77,0.081,4.2,WOOD);}
        // Low table. The zine is distinct from its loose sheets.
        for x in [0.99,2.42]{for z in [0.02,0.94]{self.b(x,0.28,z,0.12,0.50,0.12,EDGE);}}
        self.b(1.71,0.54,0.48,1.79,0.12,1.2,WOOD);
        self.b(1.07,0.636,0.72,0.30,0.071,0.38,0xc76c41);
        self.b(1.07,0.675,0.72,0.23,0.01,0.18,0xf9dcab);
        use super::{door,Door};
        for back in [false,true]{
            let Some(side)=door(level,back)else{continue;};
            self.origin=Vec3::from_array(side.center());self.origin.y=0.;
            self.yaw=Quat::from_rotation_y(match side{Door::East=>-TAU/4.,Door::West=>TAU/4.,Door::Rear=>TAU/2.});
            self.b(0.,1.39,0.,1.543,2.78,0.14,EDGE);
            self.b(0.,2.71,0.164,0.77,0.16,0.22,if back{GLOW+0x71d7ae}else{GLOW+0xff8766});
            self.origin=Vec3::ZERO;self.yaw=Quat::IDENTITY;
        }
        // A brass lockbox beside the couch. Operated via the same shop as the board.
        self.b(-3.29,0.29,2.95,0.74,0.55,0.63,DARK);
        self.b(-3.29,0.625,2.95,0.76,0.16,0.65,0xaf5939);
        for x in [-3.54,-3.04]{self.b(x,0.369,2.95,0.07,0.718,0.67,0xf2bb68);}
        self.b(-3.29,0.494,2.61,0.149,0.143,0.063,GLOW+0xffca5e);
        self.b(-3.29,0.494,2.568,0.05,0.075,0.036,DARK);
        // Physical directory between the print and the doorway.
        self.b(4.481,1.62,0.12,0.17,1.145,1.624,0x272337);
        self.print(v(4.384,1.64,0.12),Vec3::Z*1.52,Vec3::Y*0.99,9);
        for j in 0..3{self.b(4.381,1.09,-0.5+j as f32*0.077,0.033,0.029,0.047,GLOW+0x9bffc1);}
        self.b(4.51,1.85,-1.50,0.11,1.89,1.38,EDGE);
        self.print(v(4.44,1.85,-1.50),Vec3::Z*1.25,Vec3::Y*1.75,3);
        // Pot, angular leaves and a suspended lamp.
        self.rod(v(3.77,0.,-2.95),v(3.77,0.54,-2.95),0.24,0.32,0xc8724a);
        for i in 0..11{
            let (s,c)=(i as f32*2.39).sin_cos();
            let a=v(3.77,0.53,-2.95);let b=a+v(s*0.36,0.53+(i%4) as f32*0.19,c*0.36);
            self.rod(a,b,0.017,0.012,0x407456);
            self.rod(b,b+v(s*0.44,-0.28,c*0.44),0.14,0.002,if i%2==0{0x598d63}else{0x3f7769});
        }
        self.rod(v(2.38,3.5,0.4),v(2.38,2.77,0.4),0.019,0.019,DARK);
        self.rod(v(2.38,2.77,0.4),v(2.38,2.47,0.4),0.13,0.38,0xad4344);
        self.oval(v(2.38,2.46,0.4),v(0.27,0.08,0.27),GLOW+0xffcf85);
        self.b(-1.54,0.39,3.2,2.62,0.68,1.02,0x406569);
        self.b(-1.54,0.85,3.54,2.62,0.85,0.22,0x346065);
        for x in [-2.15,-0.90]{self.b(x,0.72,3.05,1.15,0.25,0.75,0x5b8582);}
        self.b(-1.54,2.19,3.58,2.43,1.3,0.06,EDGE);
        self.print(v(-1.54,2.19,3.53),-Vec3::X*2.28,Vec3::Y*1.17,7);
    }

    fn visitor(&mut self,x:f32,z:f32,yaw:f32,walk:f32,amount:f32,height:f32,duck:f32,air:f32,reach:Reach,style:usize,arms:Option<([u32;2],[f32;2])>){
        self.data.clear();
        self.yaw=Quat::from_rotation_y(-yaw);
        self.origin=v(x,0.062,z);
        if air==0.{self.contact(0.,0.,0.,0.33,0.26);}
        self.origin.y=body_y(height,walk,amount,air,duck);
        let root=self.origin;
        let heading=self.yaw;
        let (pivot,tilt)=chest(duck);
        self.origin+=heading*(pivot-tilt*pivot);
        self.yaw*=tilt;
        let skin=if style==1{0xede6cb}else{0xffc399};
        let coat=crate::combat::SHADES[style];
        let hair=if style==0{0x332139}else{coat};
        let flame=if style==0{0xff713b}else{crate::combat::SHADES[(style+6)%12]};
        let shoe=0x492834;
        if style==1{
            self.b(0.,0.96,0.,0.091,0.57,0.1,skin);
            for j in 0..4{self.b(0.,0.83+0.094*j as f32,0.,0.345,0.052,0.208,skin)}
        }else{        self.rod(v(0.,0.72,0.),v(0.,1.22,0.),0.249,0.202,coat);}
        self.rod(v(0.,0.69,0.),v(0.,0.76,0.),0.252,0.253,0x1d515e);
        self.rod(v(0.,1.16,0.),v(0.,1.31,0.),0.216,0.149,0xf7a643);
        self.oval(v(0.,1.10,0.16),v(0.21,0.155,0.118),0x235464);
        self.b(0.,0.90,0.216,0.32,0.342,0.116,0x86413e);
        self.b(0.,0.92,0.276,0.287,0.267,0.045,0xda7449);
        self.b(0.,1.01,0.302,0.26,0.063,0.019,0xe59a57);
        self.b(0.,0.912,0.309,0.126,0.052,0.014,0xffdb9c);
        self.oval(v(0.,1.49,-0.016),v(0.19,0.219,0.189),skin);
        if style==1{
            self.b(0.,1.54,0.,0.38,0.36,0.38,skin);
            for d in [-1.,1.]{self.b(d*0.091,1.52,-0.192,0.119,0.099,0.04,DARK)}
            for j in 0..5{self.b(j as f32*0.048-0.096,1.351,-0.153,0.035,0.09,0.066,skin)}
        }else if style>1{
            self.oval(v(0.,1.565,-0.007),v(0.25,0.248,0.235),coat);
            self.b(0.,1.54,-0.207,0.363,0.107,0.072,DARK);
            self.b(0.,1.552,-0.247,0.31,0.022,0.021,flame|GLOW);
            for d in [-1.,1.]{
                let h=0.07+0.056*(style%4) as f32;
                self.rod(v(0.16*d,1.68,0.),v(d*(0.12+(style/4) as f32*0.087),1.72+h,-0.05),0.071,0.012,flame);
            }
        }else{
        self.oval(v(0.,1.561,0.031),v(0.227,0.227,0.196),hair);
        self.oval(v(0.,1.781,0.09),v(0.119,0.119,0.107),0x50283e);
        self.rod(v(0.,1.724,0.092),v(0.,1.763,0.092),0.12,0.118,flame);
        self.rod(v(0.,1.527,0.038),v(0.,1.348,0.076),0.209,0.187,hair);
        self.b(0.,1.425,-0.196,0.049,0.012,0.014,0xaa5247);
        }
        for d in [-1.,1.]{
            if style==0{
            self.oval(v(d*0.078,1.485,-0.19),v(0.027,0.038,0.01),0x342638);
            self.b(d*0.078,1.532,-0.185,0.076,0.015,0.018,hair);
            self.rod(v(d*0.20,1.513,0.),v(d*0.255,1.513,0.),0.113,0.10,flame);
            self.rod(v(d*0.253,1.513,0.),v(d*0.26,1.513,0.),0.06,0.046,0xffcc79);
            self.rod(v(d*0.21,1.54,0.),v(d*0.07,1.79,0.),0.038,0.044,flame);
            self.rod(v(d*0.12,1.633,-0.09),v(d*0.164,1.374,-0.125),0.09,0.024,hair);
            }
            let mut arm=reach.arm(d,d*swing(walk,amount,duck,air),duck);
            if let Some((guns,shots))=arms{
                let j=usize::from(d>0.);
                let dir=Quat::from_rotation_x(reach.pitch);
                arm[1]=arm[0]+dir*v(0.08*d,-0.119,-0.265);
                arm[2]=arm[1]+dir*v(-0.09*d,0.06,-0.33+shots[j]*0.27);
                self.weapon(arm[2],guns[j],shots[j],d);
            }
            if style==1{
                self.rod(arm[0],arm[1],0.057,0.042,skin);
                self.rod(arm[1],arm[2],0.045,0.034,skin);
                for at in arm{self.oval(at,Vec3::splat(0.065),skin)}
            }else if style>1{
                self.rod(arm[0],arm[1],0.114,0.096,coat);
                self.rod(arm[1],arm[2],0.097,0.078,DARK);
                self.oval(arm[2],Vec3::splat(0.096),flame);
            }else{self.sleeve(arm,reach.remaining>0.);}
        }
        self.origin=root;
        self.yaw=heading;
        for d in [-1.,1.]{
            let swing=d*swing(walk,amount,duck,air);
            let hip=v(d*0.119,0.742,0.);
            let knee=hip+v(d*0.01,-0.327+swing.abs()*0.045,-swing*0.169-0.037)
                .lerp(v(d*0.035,0.045,-0.31),duck).lerp(v(0.,-0.15,-0.27*d),air*0.65);
            let foot=v(d*0.128,0.105+(d*walk.cos()).max(0.)*amount*0.097,-swing*0.263)
                .lerp(v(d*0.15,0.661,-0.542),duck)+v(0.,air*0.18,air*0.09);
            if style==1{
                self.rod(hip,knee,0.068,0.057,skin);self.rod(knee,foot,0.06,0.045,skin);
                self.oval(knee,Vec3::splat(0.074),skin);
            }else{
                self.rod(hip,knee,0.116,0.098,0x32304e);
                self.rod(knee,foot,0.103,0.070,0x433962);
            }
            self.b(foot.x,foot.y-0.004,foot.z-0.037,0.186,0.179,0.293,shoe);
            self.b(foot.x,foot.y-0.074,foot.z-0.037,0.193,0.052,0.301,0xf7b570);
        }
    }
}

thread_local!{
    static SET:RefCell<Mesh>=RefCell::new(Mesh::new());
    static AVATAR:RefCell<Mesh>=RefCell::new(Mesh::new());
}

#[no_mangle]
pub extern "C" fn room_mesh(level:u32,hall:u32)->*const f32{
    SET.with(|slot|{
        let mut m=slot.borrow_mut();
        m.data.clear();
        if hall!=0{
            let center=super::ROOM.with(|slot|{let r=slot.borrow();v(r.x,0.,r.z)});
            m.hall(level.min(5) as usize,center);
        }else{m.studio(level.min(6) as usize);}
        m.data.as_ptr()
    })
}
#[no_mangle]
pub extern "C" fn room_vertices(actor:u32)->usize{
    if actor==0{SET.with(|m|m.borrow().data.len()/12)}else{AVATAR.with(|m|m.borrow().data.len()/12)}
}
#[no_mangle]
pub extern "C" fn room_actor(cover:u32)->*const f32{
    AVATAR.with(|a|{
        let mut m=a.borrow_mut();
        if cover>=2{
            let tick=(cover-2)as f32*0.001;
            let phase=tick*TAU*(124./60.);
            let style=super::ROOM.with(|slot|slot.borrow().battle.gear.0[0] as usize);
            // The camera is mounted above the monitor glass. Stand at the keyboard.
            let terminal=desk();
            let seat=terminal.at(Terminal::OPERATOR);
            m.visitor(seat.x,seat.z,-terminal.turn+0.062*(phase*0.25).sin(),phase,0.08,-0.04,0.07,0.,Reach::default(),style,None);
        }else if cover!=0{
            m.visitor(0.50,-0.45,-2.76,0.,0.,0.,0.,0.,Reach::default(),0,None);
        }else{
            super::ROOM.with(|slot|{
                let r=slot.borrow();
                m.visitor(r.x,r.z,r.face,r.stride,r.moving,r.motion.height,r.motion.crouch,
                    if r.motion.grounded{0.}else{1.},Reach::from_room(&r),r.battle.gear.0[0] as usize,
                    r.hall.then_some(([r.battle.gear.0[1],r.battle.gear.0[2]],r.battle.firing)));
            });
        }
        m.data.as_ptr()
    })
}

// Reuse the avatar scratch buffer after a draw. Item space is centred at
// the origin and scaled to roughly one metre per display unit.
#[no_mangle]
pub extern "C" fn room_object(index:u32)->*const f32{
    AVATAR.with(|slot|{
        let mut m=slot.borrow_mut();
        m.data.clear();
        m.yaw=Quat::IDENTITY;
        m.origin=Vec3::ZERO;
        match index{
            2=>{
                m.ceramic_cat();
                let turn=Quat::from_rotation_y(-TAU/4.);
                for point in m.data.chunks_exact_mut(12){
                    let pos=turn*(Vec3::from_slice(point)-v(-4.06,1.638,-0.46))*1.41;
                    let normal=turn*Vec3::from_slice(&point[3..]);
                    point[..3].copy_from_slice(&pos.to_array());
                    point[3..6].copy_from_slice(&normal.to_array());
                }
            }
            9=>{
                m.visitor(0.,0.,TAU/2.,0.,0.,0.,0.,0.,Reach::default(),0,None);
                for point in m.data.chunks_exact_mut(12){
                    let pos=(Vec3::from_slice(point)-v(0.,1.,0.))*0.51;
                    point[..3].copy_from_slice(&pos.to_array());
                }
            }
            10=>{
                m.rod(v(0.,-0.39,0.),v(0.,0.39,0.),0.243,0.264,0x77ae9c);
                m.rod(v(0.,0.39,0.),v(0.,0.392,0.),0.223,0.223,0x452a29);
                for i in 0..8{
                    let at=|n:i32|{let a=n as f32*TAU/16.;v(0.224+0.187*a.sin(),a.cos()*0.234,0.)};
                    m.rod(at(i),at(i+1),0.045,0.045,0x77ae9c);
                }
            }
            _=>{
                let (kind,depth,color)=match index{
                    1=>(4,0.061,0xdd9247),
                    5=>(5,0.148,0x28616a),
                    3=>(2,0.025,0xca634c),
                    _=>(3,0.025,0x413561),
                };
                m.b(0.,0.,0.,0.681,0.94,depth,0xebd2a7);
                for side in [-1.,1.]{
                    m.b(0.,0.,side*depth*0.5,0.704,0.962,0.009,color);
                }
                m.b(-0.348,0.,0.,0.022,0.96,depth+0.009,color);
                m.print(v(0.,0.,depth*0.5+0.007),Vec3::X*0.69,Vec3::Y*0.953,kind);
                for j in 0..4{
                    m.b(0.,-0.18-j as f32*0.028,-depth*0.5-0.006,0.32-j as f32*0.043,0.009,0.004,SHELL);
                }
            }
        }
        m.data.as_ptr()
    })
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn dynamic_culling_retains_the_facing_surface_and_leaves_the_world_intact(){
        let mut mesh=Mesh::new();
        mesh.origin=v(1.,2.,3.);
        mesh.yaw=Quat::from_rotation_y(0.7);
        mesh.crowd_eye=Some(mesh.origin+mesh.yaw*Vec3::Z*5.);
        mesh.block(Vec3::ZERO,Vec3::ONE,Quat::IDENTITY,0x112233);
        assert_eq!(mesh.data.len(),6*12);
        for vertex in mesh.data.chunks_exact(12){
            assert!(Vec3::from_slice(&vertex[3..]).dot(mesh.yaw*Vec3::Z)>0.999);
        }
        mesh.crowd_eye=None;
        mesh.data.clear();
        mesh.block(Vec3::ZERO,Vec3::ONE,Quat::IDENTITY,0x112233);
        assert_eq!(mesh.data.len(),36*12);
    }
    #[test]
    fn projected_limb_keeps_the_near_cap_and_no_degenerate_faces(){
        let mut mesh=Mesh::new();
        mesh.crowd_eye=Some(Vec3::Z*2.);
        mesh.rod(Vec3::ZERO,Vec3::Z,0.12,0.16,0xffffff);
        assert_eq!(mesh.data.len(),8*36);
        for triangle in mesh.data.chunks_exact(36){
            let [a,b,c]=[0,12,24].map(|i|Vec3::from_slice(&triangle[i..]));
            assert_eq!(a.z,1.);
            assert!((b-a).cross(c-a).length_squared()>1e-8);
        }
        mesh.crowd_eye=Some(Vec3::X*2.+Vec3::Z*0.5);
        mesh.data.clear();
        mesh.rod(Vec3::ZERO,Vec3::Z,0.12,0.12,0xffffff);
        assert_eq!(mesh.data.len(),8*36);
        assert!(mesh.data.chunks_exact(12).all(|p|p[0]>= -1e-6));
    }
    #[test]
    fn webcam_and_screen_follow_the_monitor_in_world_space(){
        for d in [desk(),Terminal{center:v(1.7,1.45,0.2),turn:1.13}]{
            let mut mesh=Mesh::new();
            mesh.terminal(d);
            let p=d.pose();
            let eye=Vec3::from_slice(&p[..3]);
            let axis=Vec3::from_slice(&p[3..6]);
            let glass=Vec3::from_slice(&p[6..9]);
            let right=Vec3::from_slice(&p[9..12]);
            let face=d.at(Terminal::OPERATOR);
            assert!(eye.y>glass.y+p[13]*0.5);
            assert!(axis.dot((face-eye).normalize())>0.99999);
            let mut corners=0;
            let mut lens=false;
            for vertex in mesh.data.chunks_exact(12){
                let point=Vec3::from_slice(vertex);
                if vertex[11]==1.{
                    corners+=1;
                    let delta=point-glass;
                    assert!((delta.dot(right).abs()-p[12]*0.5).abs()<0.00001);
                    assert!((delta.y.abs()-p[13]*0.5).abs()<0.00001);
                    assert!((point-eye).dot(right.cross(Vec3::Y))<0.);
                }
                if point.distance(eye)<0.04{lens=true}
            }
            assert!(lens&&corners==6);
        }
    }
    #[test]
    fn inspectable_objects_and_all_stops_have_finite_triangles(){
        for n in 0..=6{
            for hall in 0..=u32::from(n<6){
                room_mesh(n,hall);
                SET.with(|mesh|{
                    let data=&mesh.borrow().data;
                    assert!(data.len()>360 && data.len()%36==0);
                    assert!(data.iter().all(|x|x.is_finite()));
                    if hall==0{
                        let key_count=(1..=4).chain(48..84).filter(|k|data.chunks_exact(12).any(|p|p[11]==-100.-*k as f32)).count();
                        assert_eq!(key_count,40);
                    }
                });
            }
        }
        for item in [1,2,3,5,7,9]{
            room_object(item);
            let count=room_vertices(1);
            assert!(count>3&&count%3==0);
        }
    }
}

thread_local!{
    static RANGES:RefCell<Vec<(usize,usize,i32)>>=const{RefCell::new(Vec::new())};
    static EXTRAS:RefCell<Mesh>=RefCell::new(Mesh::new());
    static LOOSE:[Vec<f32>;5]=super::props::OBJECTS.map(|i|{
        room_object(i as u32);
        AVATAR.with(|a|a.borrow().data.clone())
    });
}

fn visitor_cleaning(m:&mut Mesh,elapsed:f32,side:super::Door){
    // A non-solid apparition walks to the only appropriate door.
    let turn=match side{super::Door::Rear=>0.,super::Door::East=>TAU*0.25,super::Door::West=> -TAU*0.25};
    let phase=(elapsed/5.56).clamp(0.,1.);
    let (x,z)=match side{super::Door::Rear=>(0.36+phase*2.08,1.31+phase*2.53),super::Door::East=>(0.14+phase*4.68,1.85),super::Door::West=>(-1.6-phase*3.3,-1.7-phase)};
    m.origin=v(x,0.,z);
    m.yaw=Quat::from_rotation_y(turn);
    let coat=0x77bcad;
    m.rod(v(0.,0.31,0.),v(0.,1.24,0.),0.359,0.21,coat);
    m.oval(v(0.,1.43,0.),v(0.211,0.249,0.201),0xf9dfaf);
    m.oval(v(0.,1.55,-0.05),v(0.226,0.18,0.22),0xc7d7e5);
    m.oval(v(0.,1.68,-0.19),v(0.095,0.095,0.095),0xe1e0e0);
    for side in [-1.,1.]{
        let foot=v(side*0.13,0.083,side*(elapsed*7.).sin()*0.15);
        m.rod(v(side*0.13,0.52,0.),foot,0.104,0.069,0x688294);
        m.rod(v(side*0.178,1.16,0.),v(0.22,0.92,0.32),0.108,0.07,coat);
    }
    let wand=v(0.207,0.084,0.77+(elapsed*5.64).sin()*0.23);
    m.rod(v(0.22,0.92,0.32),wand,0.031,0.031,SHELL);
    m.b(wand.x,wand.y,wand.z,0.456,0.099,0.171,0xa6c6d6);
    let tank=v(-0.38,0.24,-0.68);
    m.oval(tank,v(0.24,0.22,0.31),0x6baeee);
    for side in [-1.,1.]{m.oval(tank+v(side*0.196,-0.079,0.),v(0.079,0.142,0.142),0x516284);}
    for i in 0..10{
        let hose=|j:i32|{let k=j as f32*0.1;tank.lerp(v(0.22,0.92,0.32),k)+v(0.61,0.15,0.)*(k*TAU*0.5).sin()};
        m.rod(hose(i),hose(i+1),0.045,0.045,0x79a9c2);
    }
    for point in m.data.chunks_exact_mut(12){point[11]= -5.;}
}

#[no_mangle]
pub extern "C" fn room_extras(cover:u32)->*const f32{extras(cover,0.,0.)}
#[no_mangle]
pub extern "C" fn room_arena_extras(fx:f32,fy:f32)->*const f32{extras(0,fx,fy)}
fn extras(cover:u32,fx:f32,fy:f32)->*const f32{
    EXTRAS.with(|slot|super::ROOM.with(|state|LOOSE.with(|objects|{
        let mut mesh=slot.borrow_mut();
        let state=state.borrow();
        mesh.data.clear();mesh.origin=Vec3::ZERO;mesh.yaw=Quat::IDENTITY;
        RANGES.with(|r|r.borrow_mut().clear());
        mesh.doors(&state);
        if state.hall&&cover==0{mesh.battle_fx(&state,fx,fy)}
        if state.props.cleaner>0.&&cover==0{
            let side=super::door(state.level,state.props.rear).or_else(||super::door(state.level,!state.props.rear));
            visitor_cleaning(&mut mesh,5.6-state.props.cleaner,side.unwrap_or(super::Door::East));
        }
        for id in 0..super::props::COUNT{
            let regular=super::props::shelf(id);
            if regular.is_none()&&!super::props::OBJECTS.contains(&id){continue;}
            if state.hall&&cover==0{break;}
            let item=&state.props.items[id];
            let start=mesh.data.len();
            let held=cover==0&&state.props.held==Some(id);
            let mut center=if cover!=0{regular.map(|s|s.0).unwrap_or_else(||Vec3::from_array(super::ITEMS[id]))}else{item.pos};
            let mut scale=match id{1=>0.81,2=>0.708,9=>0.598,10=>0.321,_=>0.529};
            let mut q=if item.moved&&cover==0{Quat::from_rotation_y(item.yaw)}else if id==1||id==10{Quat::IDENTITY}else{Quat::from_rotation_y(TAU*0.25)};
            if held{
                let third=third_person(&state);
                q=if third{Quat::from_rotation_y(-state.face)}
                    else{Quat::from_rotation_y(-state.yaw)*Quat::from_rotation_x(state.pitch)};
                center=right_arm(&state)[2]+q*v(-0.038,0.085,-0.051);
                scale=if third{scale*0.68}else{0.246};
                q*=Quat::from_rotation_y(-0.39);
            }else if id==1||id==5&&item.moved{
                q*=Quat::from_rotation_x(-TAU/4.);
            }
            if let Some((_,size,color))=regular{
                mesh.origin=center;
                mesh.yaw=if held{q*Quat::from_rotation_y(-TAU/4.)}
                    else if item.moved&&cover==0{q*Quat::from_rotation_x(TAU/4.)}else{Quat::IDENTITY};
                let size=if held&&!third_person(&state){size*0.61}else{size};
                mesh.block(Vec3::ZERO,size,Quat::IDENTITY,color);
                mesh.b(0.011,0.,0.,size.x-0.032,size.y-0.042,size.z+0.003,SHELL);
                mesh.b(size.x*0.5+0.001,0.043,0.,0.008,0.029,size.z*0.7,0xf6d8a3);
                mesh.origin=Vec3::ZERO;mesh.yaw=Quat::IDENTITY;
            }else{
            let data=&objects[super::props::OBJECTS.iter().position(|v|*v==id).unwrap()];
            for p in data.chunks_exact(12){
                let pos=center+q*(Vec3::from_slice(p)*scale);
                let normal=q*Vec3::from_slice(&p[3..]);
                mesh.data.extend(pos.to_array());
                mesh.data.extend(normal.to_array());
                mesh.data.extend_from_slice(&p[6..]);
            }
            }
            if !held{RANGES.with(|r|r.borrow_mut().push((start,mesh.data.len(),id as i32)));}
        }
        if cover==0&&!third_person(&state)&&(state.props.punch>0.||state.props.held.is_some()){
            mesh.origin=Vec3::ZERO;
            mesh.yaw=Quat::IDENTITY;
            mesh.sleeve(right_arm(&state),state.props.punch>0.);
        }
        mesh.data.as_ptr()
    })))
}
#[no_mangle]
pub extern "C" fn room_extra_vertices()->usize{EXTRAS.with(|s|s.borrow().data.len()/12)}

// Hit testing uses the visible surfaces, including occluders. Only the
// foremost triangle can supply an action. Held props never intercept a ray.
fn intersect(points:&[f32],eye:Vec3,dir:Vec3,best:&mut f32)->Option<usize>{
    let mut index=None;
    for (i,p) in points.chunks_exact(36).enumerate(){
        let a=Vec3::from_slice(p);
        let b=Vec3::from_slice(&p[12..])-a;
        let c=Vec3::from_slice(&p[24..])-a;
        let n=dir.cross(c);
        let det=b.dot(n);
        if det.abs()<0.0000001{continue;}
        let s=eye-a;
        let u=s.dot(n)/det;
        if !(0.0..=1.0).contains(&u){continue;}
        let q=s.cross(b);
        let v=dir.dot(q)/det;
        if v<0.||u+v>1.00001{continue;}
        let distance=c.dot(q)/det;
        if distance>0.065&&distance<*best{*best=distance;index=Some(i*36);}
    }
    index
}

fn fixture(p:Vec3,material:i32,level:usize,hall:bool)->i32{
    let [x,y,z]=p.to_array();
    if hall{
        let end=crate::arena::Layout::bounds(level).1;
        if z>2.65&&x.abs()<1.14&&(0.03..2.72).contains(&y){return 215;}

        if z< -end+0.36 && x.abs()<1.14 && (0.03..2.72).contains(&y){return 214;}
        return if y<0.1{201}else if y>3.1{202}else{212};
    }
    if material<= -100{return 6;}
    if material>=0{
        return match material{0=>204,1=>0,2=>3,3=>7,6=>4,7=>211,8=>8,9=>12,_=>200};
    }
    for back in [false,true]{
        if let Some(side)=super::door(level,back){
            let h=Vec3::from_array(side.center());
            if (h.x-x).hypot(h.z-z)<0.81&&y<2.8{return if back{8}else{4};}
        }
    }
    if (-3.72..-2.88).contains(&x)&&z>2.53&&z<3.32&&y<0.75&&y>0.035{return 216;}
    if y<0.08{return if x.abs()<2.7&&z> -1.26&&z<2.38{203}else{201};}
    if y>3.34{return 202;}
    if x>4.33&&z> -0.75&&z<0.98&&y>1.02&&y<2.23{return 12;}
    if x>4.31&&z< -0.79&&z> -2.22&&y>0.87&&y<2.86{return 7;}
    if x< -3.72&&(-1.92..2.38).contains(&z)&&y<2.72{return 205;}
    if (x+2.99).abs()<0.78&&z< -3.44&&y>0.93&&y<3.12{return 3;}
    if (2.865..3.342).contains(&x)&&(-3.34..-2.536).contains(&z)&&(1.034..1.74).contains(&y){return 213;}
    if x>3.16&&z< -2.31&&y<2.67{return 11;}
    if x>0.78&&x<2.98&&z< -2.49&&z> -3.39&&(1.026..1.37).contains(&y){return 6;}
    if z< -2.19&&x> -1.55&&x<0.41&&(0.897..1.95).contains(&y){return 0;}
    if (x+1.86).abs()<0.4&&z< -2.28&&y>0.9&&y<2.24{return 206;}
    if x>0.68&&z< -3.31&&y>0.86{return 204;}
    if z< -2.16&&x> -2.58&&x<3.08&&y<1.04{return 207;}
    if (x-2.38).hypot(z-0.4)<0.44&&y>2.25{return 206;}
    if (0.78..2.65).contains(&x)&&(-0.15..1.1).contains(&z)&&y<0.8{return 208;}
    if z>2.55&&x> -2.94&&x<0.04&&y<1.53{return 209;}
    200
}

#[no_mangle]
pub extern "C" fn room_pick(x:f32,y:f32,z:f32,dx:f32,dy:f32,dz:f32)->i32{
    let eye=v(x,y,z);
    let dir=v(dx,dy,dz).normalize_or_zero();
    let mut best=42.;
    let surface=SET.with(|s|{
        let mesh=s.borrow();
        intersect(&mesh.data,eye,dir,&mut best).map(|p|mesh.data[p+11] as i32)
    });
    let mut prop=None;
    RANGES.with(|ranges|EXTRAS.with(|s|{
        let mesh=s.borrow();
        for &(start,end,id)in ranges.borrow().iter(){
            if intersect(&mesh.data[start..end],eye,dir,&mut best).is_some(){prop=Some(id);}
        }
    }));
    super::ROOM.with(|r|{
        let r=r.borrow();
        let p=eye+dir*best;
        let id=prop.or_else(||surface.map(|kind|fixture(p,kind,r.level,r.hall))).unwrap_or(-1);
        if id>=0&&(r.x-p.x).hypot(r.z-p.z)>2.47{1000+id}else{id}
    })
}

// The night circuit runs in the desktop app. No room colliders or room props
// are used here. Both vehicle types use the same circuit coordinates.
fn track(d:f32,x:f32,y:f32)->Vec3{
    let (a,b)=(d/super::ring::R).sin_cos();
    v(b*(super::ring::R+x),y,-a*(super::ring::R+x))
}
impl Mesh{
    fn circuit(&mut self){
        use super::ring::{LENGTH,R,STRIPS};
        let hot=GLOW+0xff7767;
        let cold=GLOW+0x46ffe2;
        for i in 0..160{
            let d=i as f32*LENGTH/160.;
            let next=(i+1)as f32*LENGTH/160.;
            let mut plane=|x1,x2,y,c|{
                self.poly([track(d,x1,y),track(d,x2,y),track(next,x2,y),track(next,x1,y)],c,-1.);
            };
            plane(-6.5,6.5,0.,if i%2==0{0x464061}else{0x403955});
            for s in [-1.,1.]{
                plane(s*5.84,s*6.32,0.015,if i%4<2{hot}else{0xf6d8b2});
                plane(s*5.60,s*5.67,0.016,cold);
                if i%3==0{plane(s*1.94,s*2.08,0.018,0xf5dfcc);}
            }
            if i%2==0{
                self.origin=track(d,0.,0.);self.yaw=Quat::from_rotation_y(d/R);
                for s in [-1.,1.]{
                    self.b(6.57*s,0.33,0.,0.32,0.71,3.98,0x44385c);
                    self.b(6.52*s,0.74,0.,0.34,0.076,4.0,if s<0.{cold}else{hot});
                    if i%8==0{
                        self.b(s*6.64,2.38,0.,0.126,4.94,0.15,DARK);
                        self.b(s*5.82,4.82,0.,1.78,0.145,0.17,0x806489);
                        self.b(s*5.54,4.71,0.,1.13,0.092,0.24,GLOW+0xffecb2);
                    }
                    let h=(i*17%23) as f32+5.;
                    let x=(18.+(i*7%11) as f32)*s;
                    self.b(x,h*0.5-5.,0.,5.,h+8.,4.8,0x28284d);
                    for j in 0..(h*0.63)as i32{
                        let paint=if (j+i)%3==0{GLOW+0xffa77e}else{0x50659a};
                        self.b(x-2.53*s,j as f32*1.31,0.,0.07,0.37,3.24,paint);
                    }
                }
                self.origin=Vec3::ZERO;self.yaw=Quat::IDENTITY;
            }
        }
        for (arc,lane,w,kind) in STRIPS{
            self.origin=track(arc,lane,0.);self.yaw=Quat::from_rotation_y(arc/R);
            if kind==1{
                self.b(0.,0.023,0.,2.*w,0.032,4.3,0x127c86);
                for z in -1..=1{
                    for side in [-1.,1.]{
                        self.block(v(side*w*0.45,0.055,z as f32*1.26),v(w,0.029,0.215),Quat::from_rotation_y(-side*0.51),cold);
                    }
                }
            }else if kind==2{
                self.b(0.,0.584,0.,2.*w,1.17,0.65,0xac3f40);
                self.b(0.,1.18,0.,2.*w+0.07,0.09,0.71,hot);
                for j in -2..=2{
                    self.block(v(j as f32*0.48,0.59,0.33),v(0.19,1.14,0.05),Quat::from_rotation_z(-0.4),0xffcf73);
                }
            }else{
                self.block(v(0.,0.154,0.8),v(w*2.,0.081,1.7),Quat::from_rotation_x(0.18),0x897893);
                for j in 0..4{self.b(0.,0.36-j as f32*0.066,j as f32*0.363,w*2.,0.044,0.145,GLOW+0xffb84f);}
            }
        }
        self.origin=Vec3::ZERO;self.yaw=Quat::IDENTITY;
        for j in -10..10{for k in 0..2{
            self.b(R+j as f32*0.58,0.024,-0.32-k as f32*0.58,0.58,0.02,0.58,if (j+k)%2==0{0xffffff}else{DARK});
        }}
        for side in [-1.,1.]{self.b(R+6.46*side,2.71,0.,0.26,5.46,0.27,0xd55944);}
        self.b(R,5.45,0.,13.15,0.22,0.21,hot);
    }

    fn racers(&mut self,race:&super::ring::Race){
        for (i,p) in race.riders.iter().enumerate(){
            let color=[0xf56b36,0x4ab4e9,0xc979e7,0xf5d644,0x77de94,0xc44857][i];
            let angle=p.d/super::ring::R;
            self.origin=track(p.d,p.x,0.016);
            self.yaw=Quat::from_rotation_y(angle-p.side*0.048+p.spin*5.);
            self.contact(0.,0.,0.,if race.bike{0.65}else{1.12},1.87);
            let broken=p.out();
            self.origin.y+=p.h;
            if p.boost>0.{
                for side in [-1.,1.]{
                    self.rod(v(side*0.25,0.36,0.94),v(side*0.26,0.21,2.76),0.143,0.014,GLOW+0x63ffe4);
                }
            }
            if race.bike{
                let base=self.yaw;
                self.yaw*=Quat::from_rotation_z(if p.fall>0.{1.33}else{-p.side*0.043});
                if p.fall>0.{self.origin.y+=0.24;}
                for z in [-0.75,0.75]{
                    self.rod(v(-0.125,0.355,z),v(0.125,0.355,z),0.36,0.36,0x151625);
                    self.rod(v(-0.13,0.355,z),v(0.13,0.355,z),0.21,0.21,0xa7a0a9);
                    for side in [-1.,1.]{
                        self.rod(v(side*0.14,0.35,z),v(side*0.11,0.82,z*0.53),0.05,0.071,0x86879c);
                    }
                }
                self.b(0.,0.72,0.,0.56,0.39,1.33,color);
                self.b(0.,0.922,0.43,0.46,0.124,0.83,DARK);
                self.b(0.,0.916,-0.62,0.88,0.078,0.125,0x2a233e);
                self.b(0.,0.816,0.745,0.41,0.12,0.062,GLOW+0xff543e);
                self.b(0.,0.875,-0.756,0.41,0.14,0.088,GLOW+0xffedb5);
                if p.fall>0.{
                    self.yaw=base*Quat::from_rotation_x(-p.fall*6.);
                    self.origin+=base*v(0.97,0.68,1.26);
                }
                self.rod(v(0.,0.97,0.17),v(0.,1.448,-0.178),0.215,0.277,color);
                self.oval(v(0.,1.69,-0.27),v(0.256,0.26,0.253),0x1d1d39);
                self.b(0.,1.717,-0.393,0.459,0.113,0.26,GLOW+0x77e7da);
                let reach=(p.attack*TAU/0.68).sin().max(0.);
                for side in [-1.,1.]{
                    let extend=if p.arm==side{reach}else{0.};
                    let kick=if p.kind==2{extend}else{0.};
                    let punch=if p.kind==2{0.}else{extend};
                    self.rod(v(side*0.175,0.99,0.14),v(side*(0.356+1.23*kick),0.47+kick*0.72,-0.15),0.154,0.093,DARK);
                    let end=v(side*(0.391+punch*0.984),0.938+punch*0.515,-0.62+punch*0.43);
                    self.rod(v(side*0.22,1.38,-0.139),end,0.102,0.081,color);
                    self.oval(end,v(0.112,0.104,0.124),DARK);
                    if p.kind==3&&extend>0.{
                        for n in 0..16{
                            let t=n as f32/16.;
                            self.oval(end+v(side*t*extend*2.76,(t*TAU).sin()*0.16,0.35*t),v(0.096,0.052,0.06),if n%2==0{0xffd379}else{0xb3abb3});
                        }
                    }
                }
            }else{
                let tint=if p.damage>0.7{0x50444c}else{color};
                for x in [-0.906,0.906]{for z in [-1.17,1.17]{
                    self.rod(v(x-0.15,0.396,z),v(x+0.15,0.396,z),0.413,0.413,0x141522);
                }}
                self.b(0.,0.685,0.,1.99,0.776,3.87-p.damage*0.81,tint);
                if !broken{
                    self.b(0.,1.182,0.166,1.70,0.556,1.928,0x203055);
                    self.b(0.,1.493,0.166,1.73,0.09,1.81,tint);
                    self.b(-0.38,1.546,0.166,0.247,0.024,1.82,SHELL);
                    if p.damage<0.44{self.b(0.,1.11,1.57,2.06,0.084,0.379,DARK);}
                    for x in [-0.64,0.64]{
                        self.b(x,0.83,1.942-p.damage*0.4,0.52,0.165,0.05,GLOW+0xff442a);
                    }
                }
                if p.hit>0.||broken{
                    for n in 0..13{
                        let k=n as f32;
                        let t=(0.56-p.hit)*2.21;
                        self.block(v((k*1.76).sin()*t*2.39,0.213+((k%3.+4.)*t-5.*t*t).max(0.),k.cos()*3.05*t),
                            v(0.323,0.165,0.54),Quat::from_rotation_x(k+t*7.),if n%2==0{color}else{DARK});
                    }
                }
            }
        }
    }
}
thread_local!{
    static ROAD:RefCell<Mesh>=RefCell::new(Mesh::new());
    static RIDERS:RefCell<Mesh>=RefCell::new(Mesh::new());
}
#[no_mangle]
pub extern "C" fn ring_mesh(dynamic:u32)->*const f32{
    if dynamic==0{
        ROAD.with(|r|{let mut m=r.borrow_mut();if m.data.is_empty(){m.circuit();}m.data.as_ptr()})
    }else{
        RIDERS.with(|r|{let mut m=r.borrow_mut();m.data.clear();
            super::ring::RACE.with(|race|m.racers(&race.borrow()));m.data.as_ptr()})
    }
}
#[no_mangle]
pub extern "C" fn ring_vertices(dynamic:u32)->usize{
    if dynamic==0{ROAD.with(|r|r.borrow().data.len()/12)}else{RIDERS.with(|r|r.borrow().data.len()/12)}
}

// Submit the same geometry to the software fallback without copying a
// world-sized vertex buffer across the JS boundary.
#[cfg(target_arch="wasm32")]
#[no_mangle]
pub extern "C" fn sw_layer(layer:u32) {
    let source=match layer {
        0=>&SET,1=>&EXTRAS,2=>&AVATAR,3=>&ROAD,4=>&RIDERS,_=>return,
    };
    source.with(|slot|super::software::layer(&slot.borrow().data));
}
