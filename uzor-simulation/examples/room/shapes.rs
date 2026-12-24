//! Solid surfaces shared with collision, articulated foes and first-person equipment.
use super::*;
use crate::{arena::Layout,combat::Enemy,Door,Room};
const INK:u32=0x202235;
const MINT:u32=0x168ffe3;
const GOLD:u32=0x1ffbb51;
const RED:u32=0x1ff4255;
const PAINT:[u32;16]=[GOLD,RED,0x1ff7f48,MINT,MINT,0x1ffe6ab,0x1ff964b,0x1f6cf57,
    0x182e7ff,0x1b78fff,0x1ff3266,0x1f87721,0x1cdfaff,0x1ff792e,0x1c78cff,0x1ffd66d];

impl Mesh{
    pub(super) fn hall(&mut self,level:usize,focus:Vec3){
        let map=Layout::new(level);
        let (w,end)=(map.w,map.end);
        // Rebuild local detail only on a sector boundary. The simple enclosing
        // shell remains behind the fog even when the next sector is absent.
        let visible=|x:f32,z:f32,dx:f32,dz:f32|
            (x-focus.x).abs()<=52.+dx&&(z-focus.z).abs()<=52.+dz;
        let roof=crate::arena::HEIGHT;
        let length=end+3.;let mid=(3.-end)*0.5;
        let ink=[0x33394c,0x35384a,0x363e53,0x44404f,0x343451,0x352945][level];
        let panel=[0x665469,0x4f7286,0x427873,0x925951,0x524f88,0x794160][level];
        let accent=[0xffaa57,0x75cdef,0x6fffba,0xff7946,0xd18aff,0xff4287][level];
        let lamp=accent+GLOW;
        self.b(0.,-0.21,mid,2.*w,0.4,length,ink);
        for i in -(w as i32)..w as i32{
            let x=i as f32+0.5;
            if (x-focus.x).abs()>52.{continue}
            // Split long strips so CPU depth fog remains local on wide arenas.
            for j in 0..(length/12.).ceil()as usize{
                let d=(length-12.*j as f32).min(12.);
                let z=3.-12.*j as f32-0.5*d;
                if visible(x,z,0.5,d*0.5){
                    let a=v(x,0.,z);let b=Vec3::X*0.491;let c=Vec3::Z*d*0.5;
                    self.poly([a-b+c,a+b+c,a+b-c,a-b-c],if i%3==0{0x535566}else{0x48495b},-1.);
                }
            }
        }
        for i in 0..(length/2.)as usize{
            let z=2.9-i as f32*2.;
            if !visible(0.,z,w,1.){continue}
            self.b(0.,0.004,z,2.*w,0.008,0.025,INK);
            for s in [-1.,1.]{
                self.b(1.86*s,0.009,z,0.055,0.01,1.24,if i%4==0{lamp}else{accent});
                if i%4==1{
                    self.block(v(0.23*s,0.01,z),v(0.64,0.01,0.12),Quat::from_rotation_y(-s*0.56),accent);
                }
            }
        }
        for side in [-1.,1.]{
            self.b((w+0.16)*side,roof*0.5,mid,0.32,roof+0.2,length,ink);
            if (w*side-focus.x).abs()>52.{continue}
            self.print(v((w-0.018)*side,8.48,mid),Vec3::Z*side*(length-1.),Vec3::Y*5.2,0);
            for j in 0..=(length/4.)as i32{
                let z=2.7-j as f32*4.;
                if !visible(w*side,z,0.,4.){continue}
                self.b((w-0.08)*side,roof*0.5,z,0.15,roof,0.23,INK);
                if j%3==0{self.b((w-0.18)*side,15.,z,0.055,4.7,0.14,lamp)}
                self.b((w-0.16)*side,8.,z,0.035,3.8,0.045,lamp);
                self.b((w-0.06)*side,3.,z-1.95,0.1,5.48,3.61,panel);
                if j%3==2{
                    self.print(v((w-0.17)*side,4.4,z-1.96),Vec3::Z*(side*2.85),Vec3::Y*2.2,if j%2==0{2}else{3});
                }
            }
            for (z,_) in map.panels(){
                if !visible(w*side,z,0.,3.){continue}
                let x=(w-0.19)*side;
                self.b(x,4.,z,0.085,8.,5.02,0x204762);
                for i in -3..=3{
                    self.b(x-side*0.052,3.93,z+i as f32*0.76,0.03,7.77,0.035,if i%3==0{MINT}else{0x38848e});
                }
                for i in 0..9{self.b(x-side*0.057,i as f32*0.87,z,0.041,0.027,4.81,0x4dacb0);}
                self.b(x-side*0.057,7.91,z,0.06,0.13,4.94,MINT);
            }
            for i in 0..4{
                self.b(side*(w-0.48-i as f32*0.27),11.38,mid,0.2,0.26,length,if i==2{lamp}else{panel});
            }
        }
        for i in 0..(length/6.)as i32{
            let z=1.6-i as f32*6.;
            if !visible(0.,z,w,1.){continue}
            self.b(0.,roof-0.1,z,2.*w,0.39,0.46,INK);
            self.b(0.,roof-0.34,z,5.1,0.09,0.18,lamp);
            for s in [-1.,1.]{
                self.b(s*w*0.56,roof-0.33,z,3.41,0.19,0.28,MINT);
                if level==2||level==5{
                    self.rod(v(s*6.,roof-0.06,z),v(s*6.,roof-2.74,z),0.05,0.05,DARK);
                    self.rod(v(s*6.,roof-2.54,z),v(s*6.,roof-2.97,z),0.12,0.6,panel);
                    self.b(s*6.,roof-3.,z,0.68,0.11,0.68,GOLD);
                }
            }
        }
        self.b(0.,roof+0.19,mid,2.*w,0.38,length,0x252435);
        for (i,d) in map.decks.iter().enumerate(){
            if !visible(d.x,d.z,d.w,d.d){continue}
            let q=|a:f32,b:f32|{let x=d.x+a*d.w;let z=d.z+b*d.d;v(x,d.top(x,z),z)};
            let c=[q(-1.,1.),q(1.,1.),q(1.,-1.),q(-1.,-1.)];
            self.poly(c,if d.bank(){0x398798}else if i%2==0{panel}else{0x697287},-1.);
            for k in 0..4{
                let (a,b)=(c[k],c[(k+1)%4]);
                self.poly([b,a,v(a.x,0.,a.z),v(b.x,0.,b.z)],if k%2==0{panel}else{ink},-1.);
                self.beam(a,b,0.046,if d.bank(){MINT}else{lamp});
            }
            if d.slope!=glam::Vec2::ZERO{
                let count=if d.bank(){(d.d*0.92)as i32}else{9};
                for n in 1..count{
                    let z=2.*n as f32/count as f32-1.;
                    self.beam(q(-1.,z),q(1.,z),0.038,if d.bank(){0x78cad6}else{0x26263b});
                }
            }else{
                for side in [-1.,1.]{
                    for j in [-1.,1.]{
                        self.b(d.x+side*(d.w-0.1),d.h*0.5,d.z+j*d.d,0.15,d.h,0.16,INK);
                    }
                }
                for s in [-1.,1.]{
                    let f=d.z+d.d*s;
                    self.b(d.x,d.h-0.31,f,1.88,0.082,0.058,lamp);
                    self.b(d.x,0.21,f,2.*d.w-0.15,0.28,0.048,INK);
                    if d.h>1.55{
                        let h=d.h*0.47;
                        match level{
                            0|1=>{
                                for j in -2..=2{
                                    let x=d.x+j as f32*d.w*0.32;
                                    self.b(x,h,f,0.241,h,0.09,INK);
                                    self.b(x,h*1.26,f+s*0.057,0.14,0.077,0.051,if j==0{GOLD}else{MINT});
                                }
                            }
                            2|5=>{
                                for j in [-1.,1.]{
                                    let x=d.x+j*d.w*0.46;
                                    let r=h.min(d.w)*0.45;
                                    self.rod(v(x,h,f),v(x,h,f+s*0.12),r,r,INK);
                                    self.rod(v(x,h,f+s*0.12),v(x,h,f+s*0.14),r*0.67,r*0.67,panel);
                                    self.b(x,h,f+s*0.17,r,0.07,0.03,MINT);
                                }
                            }
                            _=>{
                                for j in [-1.,1.]{
                                    let k=0.5*(h/d.w).atan();
                                    self.block(v(d.x,h,f),v(1.73*d.w,0.11,0.08),Quat::from_rotation_z(j*k),INK);
                                }
                            }
                        }
                    }
                }
            }
        }
        for (z,side) in [(-end,1.),(3.,-1.)]{
            self.b(0.,roof*0.5,z-side*0.16,w*2.,roof,0.32,ink);
            if !visible(0.,z,w,0.){continue}
            self.print(v(0.,7.3,z+side*0.025),Vec3::X*side*15.,Vec3::Y*7.,2);
            for j in 0..=4{
                for s in [-1.,1.]{
                    let x=(2.8+j as f32*(w-4.)/4.)*s;
                    self.b(x,5.9,z+side*0.057,0.44,11.7,0.12,panel);
                    self.b(x,3.8,z+side*0.14,0.096,6.6,0.09,if j==0{MINT}else{lamp});
                }
            }
            self.b(0.,1.44,z+side*0.052,2.52,2.88,0.1,INK);
            self.b(0.,2.83,z+side*0.158,2.57,0.16,0.15,if side>0.{MINT}else{GOLD});
        }
        for p in crate::plan::speakers(level){if visible(p.x,p.z,1.,1.){self.speaker(p,-p.x.signum()*TAU/4.)}}
    }
    fn leaf(&mut self,at:Vec3,turn:f32,wide:bool,back:bool,open:f32){
        let w=if wide{2.25}else{1.37};
        let base=Quat::from_rotation_y(turn);
        self.yaw=base*Quat::from_rotation_y(-open*1.41);
        self.origin=at+base*v(-w*0.5,0.,0.1)+self.yaw*v(w*0.5,0.,0.);
        self.b(0.,1.34,0.,w,2.66,0.087,if back{0x425969}else{0x855354});
        self.print(v(0.,1.66,0.052),Vec3::X*(w*0.65),Vec3::Y*if wide{0.72}else{0.46},if back{8}else{6});
        self.b(w*0.36,1.03,0.083,0.21,0.088,0.1,GOLD);
        self.yaw=Quat::IDENTITY;self.origin=Vec3::ZERO;
    }
    pub(super) fn doors(&mut self,r:&Room){
        let opening=if r.passage>0.{r.passage}else{-r.passage};
        let opening=opening*opening*(3.-2.*opening);
        for back in [false,true]{
            let active=if r.passage>=0.{back==(r.gate<0)}else{back==(r.gate>0)};
            let angle=if active{opening}else{0.};
            if r.hall{
                self.leaf(v(0.,0.,if back{3.}else{-r.battle.scene.end}),if back{TAU/2.}else{0.},true,back,angle);
            }else if let Some(side)=crate::door(r.level,back){
                let [x,_,z]=side.center();
                self.leaf(v(x,0.,z),match side{Door::East=>-TAU/4.,Door::West=>TAU/4.,Door::Rear=>TAU/2.},false,back,angle);
            }
        }
    }
    fn creature(&mut self,e:&Enemy,t:f32,far:bool){
        let k=e.kind;
        let s=e.radius;
        let bob=(t*7.+e.id as f32).sin();
        if !far{
            let center=e.p+Vec3::Y*0.024;
            let point=|i:f32|{
                let (sn,cs)=(i*TAU/10.).sin_cos();
                center+v(sn*0.95,0.,cs*0.83)*s
            };
            for i in [0.,2.,4.,6.,8.]{self.poly([center,point(i),point(i+1.),point(i+2.)],0x241d30,-1.)}
        }
        self.origin=e.p;self.yaw=Quat::from_rotation_y(-e.facing);
        let paint=if e.flash>0.{0x1ffffff}else if e.chill>0.{0x171d1ff}else if e.burn>0.{0x1ff7634}else{
            [0xc94761,0xa83445,0xa666bb,0x894864,0xd77742,0xb15684,0x648282,0x76546b,0xb23854,0xad7062,
             0x7d4860,0x555473,0xff6a28,0x695dc8,0x327db6,0x566d9f,0x315e88,0x7f4694,0x555388,0x596598][k]};
        let hot=if e.burn>0.{GOLD}else if k<13{RED}else{0x18bfaff};
        let y=1.44+0.08*bob;
        let a=|x:f32,y:f32,z:f32|v(x,y,z)*s;
        if far&&k!=12{
            self.block(a(0.,y,0.),a(1.45,1.97,1.31),Quat::IDENTITY,paint);
            self.block(a(0.,y+0.63,-0.69),a(1.16,0.25,0.1),Quat::IDENTITY,hot);
            self.block(a(0.,y+0.22,0.),a(2.26,0.42,0.55),Quat::IDENTITY,INK);
        }else if k==12{
            let scale=1.+e.fuse*0.48;
            let col=if e.fuse>0.&&(t*(12.+e.fuse*29.)).sin()>0.{GLOW+0xffffd6}else{paint};
            self.oval(a(0.,y,0.),Vec3::splat(s*scale),col);
            self.b(0.,s*y,-s*scale,0.95*s,0.24*s,0.12,RED);
            self.rod(a(0.,y+0.71,0.),a(0.43,y+1.46,0.),0.04,0.04,INK);
            self.b(s*0.44,s*(y+1.48),0.,0.21,0.21,0.21,GOLD);
            if e.fuse>0.{self.hoop(a(0.,0.15,0.),Vec3::X,Vec3::Z,4.6,4.6,RED)}
        }else{
            let body=match k%5{
                0=>a(1.45,0.83,1.48),1=>a(0.93,1.52,0.82),2=>a(1.87,1.04,0.74),
                3=>a(1.93,1.64,1.56),_=>a(1.18,1.,1.21),
            };
            self.block(a(0.,y,0.),body,Quat::from_rotation_z(0.08*bob),paint);
            self.block(a(0.,y+0.82,-0.18),a(1.31,0.85,1.08),Quat::IDENTITY,INK);
            self.block(a(0.,y+0.83,-0.74),a(1.05,0.16,0.12),Quat::IDENTITY,hot);
            for d in [-1.,1.]{
                let swing=0.38*d*bob;
                self.block(a(0.44*d,0.46,swing),a(0.44,0.91,0.47),Quat::from_rotation_x(swing),INK);
                let claw=a(1.15*d,y+0.12+swing,if e.wait>0.87&&k<12{-1.57}else{-0.67});
                self.rod(a(0.45*d,y+0.27,0.),claw,0.14*s,0.27*s,paint);
                if k>12{
                    self.block(claw,a(0.48,0.46,0.92),Quat::IDENTITY,INK);
                    self.block(claw+a(0.,0.,-0.5),a(0.31,0.33,0.08),Quat::IDENTITY,hot);
                }else{self.rod(claw,claw+a(0.,-0.61,-0.36),0.17*s,0.012,hot);}
                match k/5{
                    0=>self.rod(a(d*0.47,y+1.,0.),a(d*(0.62+0.1*k as f32),y+1.88,0.1),s*0.25,0.01,paint),
                    1=>self.block(a(d,y+0.78,0.12),a(0.47,1.32,0.68),Quat::from_rotation_z(-d*0.36),paint),
                    2=>self.rod(a(d*0.55,y+0.1,0.31),a(d*1.89,y+1.51+bob*0.26,0.44),0.38*s,0.12*s,paint),
                    _=>self.block(a(1.19*d,y+1.35,0.),a(0.48,0.36,1.65),Quat::from_rotation_x(bob*0.2),paint)
                }
            }
            if k%2==0{self.block(a(0.,y+1.37,0.),a(0.22,0.35,1.12),Quat::IDENTITY,hot)}
        }
        if e.boss{
            for d in [-1.,1.]{
                self.rod(a(0.42*d,y+0.98,0.),a(d,y+2.32,0.),0.26,0.012,GOLD);
                self.rod(a(0.28*d,y+1.12,-0.66),a(0.27*d,y+0.73,-0.69),0.17,0.09,RED);
            }
            self.hoop(a(0.,y+1.58,0.),Vec3::X,Vec3::Z,1.18,1.18,GOLD);
        }
        if e.hp<e.start{
            self.b(0.,s*3.67,0.,1.26*s,0.075,0.053,INK);
            self.b(0.,s*3.67,-0.04,1.26*s*e.hp/e.start,0.061,0.055,hot);
        }
        self.origin=Vec3::ZERO;self.yaw=Quat::IDENTITY;
    }
    fn hoop(&mut self,at:Vec3,u:Vec3,w:Vec3,a:f32,b:f32,col:u32){
        let point=|i:f32|at+u*a*(TAU*i/16.).cos()+w*b*(TAU*i/16.).sin();
        for j in 0..16{self.rod(point(j as f32),point((j+1)as f32),0.044,0.044,col)}
    }
    pub(super) fn weapon(&mut self,hand:Vec3,gun:u32,fire:f32,d:f32){
        let base=(self.origin,self.yaw);
        self.origin+=self.yaw*hand;
        let col=PAINT[gun as usize];
        if crate::combat::melee(gun as usize){
            let swing=(fire*12.566).sin();
            self.yaw*=Quat::from_rotation_z(d*(-0.15+swing*1.92))*Quat::from_rotation_x(-0.49-0.69*swing);
            self.b(0.,0.,0.,0.038,0.28,0.044,INK);
            if gun==15{
                self.b(0.,0.39,0.,0.053,0.96,0.054,0x8c5c58);
                self.b(0.,0.78,0.,0.26,0.28,0.52,INK);
                for k in [-1.,1.]{self.b(0.,0.78,k*0.241,0.27,0.22,0.055,col)}
            }else if gun==14{
                self.b(0.,0.42,0.,0.038,1.17,0.047,0x766480);
                for j in 0..7{
                    let t=j as f32*0.22;
                    self.block(v(0.,0.48+t.cos()*0.49,-0.6*t.sin()),v(0.047,0.112-0.048*t,0.15),Quat::from_rotation_x(-t),col);
                }
            }else{
                self.b(0.,0.14,0.,0.19,0.044,0.065,0xe39344);
                self.b(0.,0.54,0.,0.067,0.76,0.029,0x646185);
                self.b(-d*0.037,0.57,0.,0.012,0.82,0.032,MINT);
            }
        }else if (8..=11).contains(&gun){
            self.yaw*=Quat::from_rotation_x(fire*1.1);
            self.b(0.,0.015,0.,0.046,0.31,0.047,0x654954);
            self.rod(v(0.,0.11,0.),v(0.,0.22,0.),0.04,0.09,0xb1976a);
            for j in 0..(gun-5){
                let q=Quat::from_rotation_z(j as f32*TAU/(gun-5)as f32+fire*4.);
                self.block(v(0.,0.307,0.)+q*Vec3::Y*0.117,v(0.08,0.028,0.03),q,col);
            }
            self.block(v(0.,0.303,0.),v(0.082,0.128+fire,0.09),Quat::from_rotation_z(0.78),col);
        }else if gun==12||gun==13{
            self.yaw*=Quat::from_rotation_x(1.9*fire-0.25);
            if gun==12{
                for j in 0..4{
                    let q=Quat::from_rotation_z(TAU*j as f32*0.25+fire*7.);
                    self.block(v(0.,0.146,0.)+q*Vec3::Y*0.082,v(0.058,0.164,0.017),q*Quat::from_rotation_z(0.42),col)
                }
            }else{
                self.b(0.,0.15,0.,0.045,0.58,0.054,0x773f3d);
                self.b(0.,0.37,-0.049,0.075,0.131,0.26,0x625e7c);
                self.b(0.,0.36,-0.197,0.036,0.21,0.06,col);
            }
        }else{
            let length=match gun{0=>0.26,1=>0.39,2=>0.54,3=>0.32,5=>0.37,6=>0.58,_=>0.49};
            if gun==5{self.rod(v(0.,0.048,-0.09),v(0.,0.048,-0.168),0.087,0.087,0xae8957)}
            if gun==6{
                for side in [-1.,1.]{self.b(side*0.058,0.078,-0.31,0.069,0.091,0.49,INK)}
                self.b(0.,0.015,-0.32,0.17,0.073,0.185,0x894435);
            }
            if gun==7{
                self.block(v(0.,-0.036,-0.11),v(0.068,0.19,0.092),Quat::from_rotation_x(0.37),INK);
                self.b(0.,0.166,-0.09,0.074,0.066,0.15,0x787284);
            }
            self.yaw*=Quat::from_rotation_x(fire*0.93);
            self.b(0.,0.,0.,0.061,0.168,0.074,INK);
            self.b(0.,0.076,0.065-length*0.5,0.105,0.104,length,0x46415b);
            self.b(0.,0.134,0.025-length*0.28,0.035,0.019,length*0.64,col);
            self.b(0.,0.071,0.064,0.059,0.043,0.012,INK);
            if gun==2{self.rod(v(0.,0.07,-0.06),v(0.,0.07,-length),0.099,0.125,0x635563)}
            if gun==1{self.b(0.,-0.07,-0.14,0.069,0.23,0.074,INK)}
            if gun==3{self.oval(v(0.,0.12,-0.16),Vec3::splat(0.072),col)}
            self.b(0.,0.08,-length,0.086,0.089,0.081,col);
            if fire>0.052{self.rod(v(0.,0.08,-length),v(0.,0.08,-length-0.18),0.076,0.004,0x1fffda7)}
        }
        (self.origin,self.yaw)=base;
    }
    pub(super) fn battle_fx(&mut self,r:&Room,fx:f32,fy:f32){
        let b=&r.battle;
        let eye=v(r.out[7],r.out[8],r.out[9]);
        let view=Quat::from_rotation_y(-r.yaw)*Quat::from_rotation_x(r.pitch-if r.out[10]>0.45{0.15}else{0.});
        let forward=view*-Vec3::Z;
        let (sn,cs)=(r.motion.wall*0.103).sin_cos();
        let right=view*v(cs,sn,0.);
        let up=view*v(-sn,cs,0.);
        let horizontal=(1.+fx*fx).sqrt();
        let vertical=(1.+fy*fy).sqrt();
        let projected=fx>0.&&fy>0.;
        let visible=|d:Vec3,radius:f32|{
            if d.length_squared()>42.*42.{return false}
            if !projected{return true}
            let z=d.dot(forward);
            z>= -radius&&d.dot(right).abs()*fx<=z+radius*horizontal
                &&d.dot(up).abs()*fy<=z+radius*vertical
        };
        self.crowd_eye=projected.then_some(eye);
        for e in &b.enemies{
            let delta=e.center()-eye;
            if !visible(delta,if e.fuse>0.{5.}else{e.radius*2.85}){continue}
            // A pursuer can pass through the chase camera. Suppress only the
            // intersecting mesh, never its hitbox, AI, attack or fuse warning.
            let clearance=e.radius*1.35+0.18;
            if projected&&e.fuse==0.&&delta.x*delta.x+delta.z*delta.z<clearance*clearance
                &&delta.y.abs()<e.radius*1.75&&delta.dot(forward)<clearance{continue}
            self.creature(e,b.age,!e.boss&&delta.length_squared()>13.*13.)
        }
        for s in &b.shots{
            if !visible(s.p-eye,0.45){continue}
            let c=if s.hostile{RED}else{PAINT[s.arm]};
            let size=if s.hostile{0.194}else if s.arm==2{0.154}else{0.073};
            self.block(s.p,Vec3::splat(size),Quat::from_rotation_x(b.age*5.),c);
            let dir=s.v.normalize_or_zero();
            if matches!(s.arm,12|13){
                let spin=Quat::from_rotation_x(b.age*17.);
                self.block(s.p,v(0.066,0.38,0.058),spin,c);
                self.block(s.p,v(0.064,0.059,0.32),spin,c);
            }else if dir.length_squared()>0.5&&s.p.distance_squared(eye)<169.{
                self.block(s.p-dir*0.17,v(0.023,0.023,0.34),Quat::from_rotation_arc(Vec3::Z,dir),c);
            }
        }
        for d in &b.drops{
            let delta=d.p-eye;
            if !visible(delta,1.35){continue}
            let t=b.age*3.+d.id as f32;
            if d.kind==15{
                let p=d.p;
                self.block(p,v(1.04,0.72,0.84),Quat::IDENTITY,INK);
                self.block(p+Vec3::Y*0.33,v(1.09,0.19,0.91),Quat::IDENTITY,0x854466);
                for side in [-1.,1.]{
                    self.block(p+Vec3::X*(side*0.36),v(0.071,0.88,0.94),Quat::IDENTITY,GOLD);
                    self.block(p+Vec3::Z*(side*0.46),v(0.22,0.22,0.11),Quat::from_rotation_z(0.78),MINT);
                }
                continue
            }
            let p=d.p+Vec3::Y*(0.1*t.sin());
            let spin=Quat::from_rotation_y(t);
            if d.kind<2{
                let col=if d.kind==1{GOLD}else{MINT};
                self.block(p,v(0.184,0.226,0.13),spin*Quat::from_rotation_z(0.72),col);
            }else{
                let tier=[INK,0x1d7cfbf,0x18af48b,MINT,0x169acff,0x1d889ff,GOLD,0x1ff644a][d.value as usize];
                self.block(p,v(0.044,0.88,0.044),Quat::IDENTITY,tier);
                if let Some(gun)=crate::combat::drop_gun(d.kind){
                    if delta.length_squared()>12.*12.{continue}
                    self.origin=p;self.yaw=spin;
                    self.weapon(Vec3::ZERO,gun,0.,1.);
                    self.origin=Vec3::ZERO;self.yaw=Quat::IDENTITY;
                }else{
                    self.block(p,v(0.43,0.43,0.18),spin*Quat::from_rotation_z(0.785),tier);
                    self.block(p,v(0.22,0.22,0.199),spin*Quat::from_rotation_z(0.785),INK);
                }
            }
        }
        for s in &b.sparks{
            if !visible(s.p-eye,s.size*1.15+0.3){continue}
            let scale=s.t*4.3;
            for k in 0..8{
                let a=k as f32*TAU/8.;
                let p=s.p+v(a.sin(),if k%2==0{0.38}else{-0.21},a.cos())*s.size*(1.-scale);
                self.block(p,Vec3::splat(0.013+scale*0.21),Quat::from_rotation_z(a),s.col|GLOW);
            }
        }
        for (i,g) in b.gates.iter().enumerate(){
            if let Some(g)=g{
                self.hoop(g.p+g.normal*0.12,Vec3::Z,Vec3::Y,0.88,1.31,if i==0{MINT}else{GOLD});
            }
        }
        self.crowd_eye=None;
        let view=Quat::from_rotation_y(-r.yaw)*Quat::from_rotation_x(r.pitch);
        if let Some(p)=b.line{
            let grip=if third_person(r){v(r.x,r.motion.height+1.24,r.z)}else{eye+view*v(-0.21,-0.14,-0.39)};
            if p.distance(grip)>0.02{self.rod(grip,p,0.015,0.024,GOLD)}
        }
        if !third_person(r){
            self.origin=eye;self.yaw=view;
            for i in 0..2{
                let d=i as f32*2.-1.;
                let hand=v(0.342*d,-0.292+r.moving*r.stride.cos()*0.008,-0.571+b.firing[i]*0.26);
                self.rod(v(d*0.27,-0.32,-0.1),hand,0.085,0.052,crate::combat::SHADES[b.gear.0[0] as usize]);
                self.b(hand.x,hand.y,hand.z,0.102,0.095,0.11,0x41354e);
                self.weapon(hand,b.gear.0[1+i],b.firing[i],d);
            }
            self.origin=Vec3::ZERO;self.yaw=Quat::IDENTITY;
        }
    }
}
