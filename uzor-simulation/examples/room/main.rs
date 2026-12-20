//! Night Relay. The game state lives here, independently of WebGL and the
//! web applications running in the terminal. Distances are in metres.
#[cfg(target_arch="wasm32")]
#[path="../common/software.rs"]
mod software;
mod scene;
mod arena;
mod combat;
mod motor;
mod plan;
mod props;
mod ring;
mod probe;
use std::{cell::RefCell,collections::VecDeque,f32::consts::PI};

const ITEMS:[[f32;3];13]=[
    [-0.91,1.32,-2.97], // terminal
    [1.71,0.64,0.48],   // zine
    [-4.06,1.638,-0.46], // figurine
    [-2.92,2.02,-3.56], // poster
    [4.51,1.5,1.92],    // exit
    [-4.03,0.96,1.22],  // volume two
    [1.86,1.27,-3.25],  // sequencer
    [4.55,1.85,-1.50],  // second print
    [2.41,1.50,3.54],   // entry from the previous route
    [-4.07,1.638,0.085],
    [2.26,0.74,0.16],
    [3.77,1.04,-2.95],
    [4.41,1.59,0.12], // wall directory
];
const STOPS:[[f32;2];13]=[[-0.9,-1.48],[1.55,1.72],[-2.65,-0.44],[-2.93,-1.54],[3.22,1.91],
    [-2.65,1.22],[1.86,-1.72],[3.17,-1.52],[2.5,2.1],[-2.65,0.09],[2.46,1.64],[3.32,-1.7],[3.17,0.11]];
const SOLIDS:[[f32;4];7]=[
    [-2.52,-3.65,0.72,-2.18],[-4.6,-1.92,-3.79,2.38],
    [0.81,-0.12,2.60,1.07],[0.84,-3.65,3.31,-2.55],
    [3.41,-3.65,4.6,-2.5],
    [-2.86,2.63,-0.22,3.65],[-3.67,2.63,-2.91,3.28],
];
// Arrival and departure use the same centers for geometry, automation,
// proximity and the map. The end rooms each have a single door.
#[derive(Clone,Copy,PartialEq,Debug)]
enum Door{East,West,Rear}
impl Door{
    fn center(self)->[f32;3]{
        match self{Self::East=>[4.47,1.53,1.92],Self::West=>[-4.47,1.53,-2.72],Self::Rear=>[2.41,1.53,3.54]}
    }
    fn stop(self)->[f32;2]{
        match self{Self::East=>[3.22,1.91],Self::West=>[-3.17,-2.74],Self::Rear=>[2.41,2.1]}
    }
    fn crossing(self,x:f32,z:f32,dx:f32,dz:f32)->bool{
        match self{
            Self::East=>x>3.99&&(z-1.92).abs()<0.63&&dx>0.2,
            Self::West=>x< -3.99&&(z+2.72).abs()<0.58&&dx< -0.2,
            Self::Rear=>z>3.13&&(x-2.41).abs()<0.63&&dz>0.2,
        }
    }
}
fn door(level:usize,back:bool)->Option<Door>{
    use Door::*;
    const PAIRS:[[Option<Door>;2];7]=[
        [Some(East),None],[Some(East),Some(West)],[Some(West),Some(East)],
        [Some(Rear),Some(West)],[Some(East),Some(Rear)],[Some(West),Some(Rear)],[None,Some(East)]
    ];
    PAIRS[level][back as usize]
}
const STEP:f32=0.25;

fn free(x:f32,z:f32)->bool{
    x.abs()<4.25 && z.abs()<3.30 && !SOLIDS.iter().any(|&[a,b,c,d]|x>a-0.27&&x<c+0.27&&z>b-0.27&&z<d+0.27)
}

fn angle(v:f32)->f32{(v+PI).rem_euclid(2.*PI)-PI}

// Click navigation reuses walking clearance. Orthogonal grid edges never
// cut a corner through the table or shelves.
fn route(start:[f32;2],end:[f32;2])->VecDeque<[f32;2]>{
    fn point(i:usize)->[f32;2]{[(i%37) as f32*STEP-4.5,(i/37) as f32*STEP-3.5]}
    fn index([x,z]:[f32;2])->usize{((x+4.5)/STEP).round() as usize+37*((z+3.5)/STEP).round() as usize}
    let first=index(start);
    let last=index(end);
    let mut prev=[usize::MAX;37*29];
    let mut queue=VecDeque::from([first]);
    prev[first]=first;
    while let Some(i)=queue.pop_front(){
        if i==last{break;}
        for j in [i-1,i+1,i-37,i+37]{
            let [x,z]=point(j);
            if prev[j]==usize::MAX && free(x,z){prev[j]=i;queue.push_back(j);}
        }
    }
    let mut result=VecDeque::new();
    if prev[last]!=usize::MAX{
        let mut i=last;
        while i!=first{result.push_front(point(i));i=prev[i];}
    }
    result
}

#[derive(Clone)]
struct Room{
    battle:combat::Battle,passage:f32,gate:i32,reverse:bool,
    props:props::Props,seen:u32,
    x:f32,z:f32,yaw:f32,pitch:f32,third:bool,
    stride:f32,moving:f32,face:f32,
    dest:Option<usize>,path:VecDeque<[f32;2]>,
    flags:u32,pads:u32,streak:u32,best:u32,
    event:i32,result:i32,out:[f32;96],
    motion:motor::Motion,hall:bool,level:usize,seconds:f32,attempts:u32,room_view:bool,previous:f32,records:[f32;6],remainder:f32,pending:u32,
}
impl Default for Room{
    fn default()->Self{
        Self{battle:combat::Battle::new(0,combat::Gear::default()),passage:0.,gate:0,reverse:false,props:props::Props::default(),seen:1,x:0.,z:1.88,yaw:-0.13,pitch:-0.105,third:true,stride:0.,moving:0.,face:-0.13,
            dest:None,path:VecDeque::new(),flags:0,pads:0,streak:0,best:0,event:-1,result:0,out:[0.;96],motion:motor::Motion::new(),hall:false,level:0,seconds:0.,attempts:0,room_view:true,previous:0.,records:[f32::INFINITY;6],remainder:0.,pending:0}
    }
}

impl Room{
    fn action(&mut self,cmd:u32,v:u32){
        if self.passage!=0. && !matches!(cmd,0|1|3|11|13..=17){return}
        match cmd{
            23=>self.open_gate(if v==0{1}else{-1}),
            24 if self.hall&&self.z>0.15&&self.x.abs()<1.45=>self.open_gate(-2),
            30..=37=>self.battle.change(cmd,v,self.hall),
            1=>self.third=!self.third,
            2 if !self.hall&&(v as usize)<ITEMS.len()&&(v!=4||self.level<6)&&(v!=8||self.level>0)=>{
                self.motion=motor::Motion::new();
                let i=v as usize;
                self.dest=Some(i);
                let p=self.props.items[i].pos;
                let end=if i==4||i==8{door(self.level,i==8).unwrap().stop()}else if self.props.items[i].moved{
                    let mut best=STOPS[i];
                    let mut distance=f32::INFINITY;
                    for k in 0..16{
                        let (s,c)=(k as f32*PI/8.).sin_cos();
                        let x=p.x+s*1.28;let z=p.z+c*1.28;
                        let d=(self.x-x).hypot(self.z-z);
                        if d<distance&&free(x,z){best=[x,z];distance=d;}
                    }
                    best
                }else{STOPS[i]};
                self.path=route([self.x,self.z],end);
            },
            3=>{self.dest=None;self.path.clear();}
            4=>self.flags|=1,
            5 if (1..=4).contains(&v)=>{
                self.pads=(self.pads%100)*10+v;
                self.streak+=1;
                if self.streak==3{
                    if self.pads==314{self.flags|=2;self.result=1;}else{self.result=-1;}
                    self.streak=0;self.pads=0;
                }
            },
            6=>self.flags|=4,
            7 if v>0&&v<=12=>{self.flags|=8;self.best=self.best.max(v);}
            10=>{self.flags=v&63;self.best=(v>>8).min(12);}
            11=>*self=Self::default(),
            12=>{self.streak=0;self.pads=0;}
            13=>self.corridor(),
            14 if self.hall=>self.reset_run(),
            15 if self.hall=>{self.third=self.room_view;self.enter(self.level);self.place_at_door(false);self.passage= -1.;self.gate= -2;}
            16 if !self.hall && self.level>0=>self.enter(self.level-1),
            17 if v<=6=>self.enter(v as usize),
            18 if !self.hall=>{
                self.result=if self.props.take(v as usize,self.x,self.z){1}else{-1};
            }
            19 if !self.hall=>{
                let (sn,cs)=self.yaw.sin_cos();
                let (up,f)=self.pitch.sin_cos();
                self.props.release(glam::Vec3::new(self.x,1.34+self.motion.height-self.motion.crouch*0.6,self.z),
                    glam::Vec3::new(sn*f,up,-cs*f),v!=0);
            }
            20=>self.seen|=v&127,
            22 if self.hall&&self.at_finish(2.75)=>self.open_gate(2),
            21 if self.props.punch==0.&&self.props.held.is_none()=>{
                self.props.punch=scene::STRIKE;
                if !self.hall&&props::portable(v as usize){
                    let i=v as usize;
                    let b=&mut self.props.items[i];
                    if (b.pos.x-self.x).hypot(b.pos.z-self.z)<1.86{
                        b.moved=true;b.asleep=false;
                        b.velocity=glam::Vec3::new(self.yaw.sin()*3.6,2.23,-self.yaw.cos()*3.6);
                        if b.pos.x< -3.72{b.velocity.x=2.2;}
                        b.spin=8.1;
                    }
                }
            }
            _=>{}
        }
    }

    fn reset_run(&mut self){
        self.x=0.;self.z=0.;self.yaw=0.;self.pitch=-0.16;self.face=0.;self.stride=0.;self.moving=0.;
        self.motion=motor::Motion::new();
        self.passage=0.;self.gate=0;
        let gear=self.battle.gear.clone();
        self.battle=combat::Battle::new(self.level.min(5),gear);
        self.pending=0;self.remainder=0.;
        self.dest=None;self.path.clear();self.seconds=0.;
    }
    fn enter(&mut self,n:usize){
        let cleaned=self.seen&(1<<n)!=0&&n!=self.level;
        let rear=n>self.level;
        self.seen|=1<<n;
        self.props=props::Props{cleaner:if cleaned{5.6}else{0.},rear,..props::Props::default()};
        self.event= -1;
        self.hall=false;self.level=n.min(6);
        for id in [4,8]{
            if let Some(d)=door(self.level,id==8){
                self.props.items[id].pos=glam::Vec3::from_array(d.center());
            }
        }
        self.reset_run();self.z=1.88;self.yaw=-0.13;self.pitch=-0.105;
    }
    fn at_finish(&self,reach:f32)->bool{
        -self.z>=self.battle.scene.end-reach&&self.x.abs()<1.25&&self.motion.grounded
    }
    fn open_gate(&mut self,id:i32){
        if self.passage!=0. || !self.motion.grounded{return}
        if self.hall{
            if id.abs()!=2{return}
        }else if id.abs()!=1||door(self.level,id<0).is_none(){return}
        self.dest=None;self.path.clear();
        self.passage=0.001;self.gate=id;
        self.motion.velocity=glam::Vec2::ZERO;
    }
    fn place_at_door(&mut self,back:bool){
        if let Some(side)=door(self.level,back){
            let [x,_,z]=side.center();
            self.yaw=match side{Door::East=>-PI/2.,Door::West=>PI/2.,Door::Rear=>0.};
            self.x=x+self.yaw.sin()*0.43;self.z=z-self.yaw.cos()*0.43;
            self.face=self.yaw;
        }
    }
    fn doorway(&mut self,dt:f32){
        if self.passage<0.{
            self.passage=(self.passage+dt*2.35).min(0.);
            let (s,c)=self.yaw.sin_cos();
            let x=self.x+s*dt*1.95;let z=self.z-c*dt*1.95;
            if self.hall||free(x,z){self.x=x;self.z=z;}
            self.stride+=dt*8.;self.moving=0.66;
            if !self.hall&&self.passage> -0.56{
                let target=match door(self.level,self.gate>0){
                    Some(Door::West)=>2.39,Some(Door::East)=>-1.19,_=>-0.64,
                };
                self.yaw+=angle(target-self.yaw)*(dt*14.).min(1.);self.face=self.yaw;
            }
            if self.passage==0.{self.gate=0;}
            return
        }
        let id=self.gate;
        let (x,z)=if self.hall{(0.,if id>0{-self.battle.scene.end}else{3.})}
            else{let [x,_,z]=door(self.level,id<0).unwrap().center();(x,z)};
        let d=(x-self.x).hypot(z-self.z);
        if d>0.09{
            let target=(x-self.x).atan2(self.z-z);
            self.yaw+=angle(target-self.yaw)*(dt*16.).min(1.);self.face=self.yaw;
            let factor=(dt*4.8/d).min(1.);
            self.x+=(x-self.x)*factor;self.z+=(z-self.z)*factor;
        }
        self.moving=0.78;self.stride+=dt*9.;
        self.passage+=dt*2.45;
        if self.passage<1.{return}
        match id{
            1=>{self.corridor();self.z=2.46;self.reverse=false;}
            -1=>{self.level-=1;self.corridor();self.reverse=true;
                self.z= -self.battle.scene.end+0.58;self.yaw=PI;self.face=PI;}
            2=>{
                self.previous=self.seconds;
                if !self.reverse{self.records[self.level]=self.records[self.level].min(self.seconds);}
                self.third=self.room_view;
                self.enter(self.level+1);self.place_at_door(true);
            }
            _=>{self.third=self.room_view;self.enter(self.level);self.place_at_door(false);}
        }
        self.passage= -1.;self.gate=id;
    }
    fn corridor(&mut self){
        if self.level==6||self.hall{return;}
        self.hall=true;self.attempts=0;self.props=props::Props::default();self.room_view=self.third;self.third=false;self.reverse=false;
        self.reset_run();
    }
    fn manual(&mut self,dt:f32,keys:u32,dx:f32,dz:f32){
        let dir=glam::Vec2::new(dx,dz);
        let mut p=glam::Vec2::new(self.x,self.z);
        let before=probe::walk(&self.motion);
        if self.hall{
            let mut feet=glam::Vec3::new(self.x,self.motion.height,self.z);
            let back=self.arm_length();
            let eye=self.arena_eye(back);
            let (up,f)=(self.pitch-if back>0.44{0.15}else{0.}).sin_cos();
            let aim=glam::Vec3::new(self.yaw.sin()*f,up,-self.yaw.cos()*f);
            self.battle.tick(&mut self.motion,&mut feet,&mut self.yaw,dt,keys,dir,eye,aim);
            p=glam::Vec2::new(feet.x,feet.z);
        }else{self.motion.tick(dt,keys,dir,&mut p,None);}
        let m=&self.motion;
        probe::append(uzor_simulation::telemetry::Step{
            position:glam::Vec3::new(p.x,m.height,p.y),before,after:probe::walk(m),
            contact:m.impact,flags:m.flags|if m.height< -2.8{8}else{0},input:keys,
            grounded:m.grounded,sliding:m.slide,boost:m.dash,chain:m.chain,
            area:(self.level*2+usize::from(self.hall)) as u32,
        });
        self.x=p.x;self.z=p.y;
        let speed=self.motion.velocity.length();
        self.stride+=speed*dt*3.17;
        let heading=if self.hall||speed<0.24||self.props.punch>0.||self.props.held.is_some(){self.yaw}else{self.motion.velocity.x.atan2(-self.motion.velocity.y)};
        self.face+=angle(heading-self.face)*(dt*12.).min(1.);
        self.moving+=((speed*0.26).min(1.)-self.moving)*(dt*12.).min(1.);
        if self.hall{
            self.seconds+=dt;
            if self.battle.hp<=0.{
                self.attempts+=1;
                self.reset_run();
                if self.reverse{self.z= -self.battle.scene.end+1.6;self.yaw=PI;self.face=PI;}
            }else if self.at_finish(motor::END_ZONE)&&dz< -0.05{self.open_gate(2)}
            else if self.z>2.12&&self.x.abs()<1.25&&dz>0.05{self.open_gate(-2)}
        }else if door(self.level,false).is_some_and(|d|d.crossing(self.x,self.z,dx,dz)){
            self.open_gate(1);
        }else if door(self.level,true).is_some_and(|d|d.crossing(self.x,self.z,dx,dz)){
            self.open_gate(-1);
        }
    }
    fn advance(&mut self,dt:f32,keys:u32,look:f32,tilt:f32){
        if self.passage!=0.{self.doorway(dt);return}
        self.props.tick(dt);
        let key=|bit:u32|if keys&(1<<bit)!=0{1.}else{0.};
        if keys&447!=0 || look!=0. || tilt!=0.{self.action(3,0);}
        self.yaw=angle(self.yaw+look+dt*(key(5)-key(4))*2.1);
        self.pitch=(self.pitch+tilt).clamp(-1.12,0.93);
        let (sn,cs)=self.yaw.sin_cos();
        let f=key(0)-key(1);
        let r=key(3)-key(2);
        let mut dx=f*sn+r*cs;
        let mut dz=-f*cs+r*sn;
        if self.dest.is_none(){self.manual(dt,keys,dx,dz);return;}
        let mut speed=dt*(3.73-key(6)*1.31);
        if let Some(i)=self.dest{
            if let Some(&[x,z])=self.path.front(){
                dx=x-self.x;dz=z-self.z;
                let length=dx.hypot(dz);
                if length<=speed{self.path.pop_front();speed=length;}
                if length>0.001{
                    self.yaw+=angle(dx.atan2(-dz)-self.yaw)*(dt*6.).min(1.);
                }
            }else{
                let [x,y,z]=self.props.items[i].pos.to_array();
                let aim=(x-self.x).atan2(self.z-z);
                let error=angle(aim-self.yaw);
                self.yaw+=error*(dt*11.).min(1.);
                self.pitch+=((y-1.58).atan2((x-self.x).hypot(z-self.z))-self.pitch)*(dt*11.).min(1.);
                if error.abs()<0.05{
                    if (self.x-x).hypot(self.z-z)<2.45{self.event=i as i32;}
                    self.dest=None;
                }
            }
        }
        let length=dx.hypot(dz);
        let walking=length>0.0001;
        if walking{
            let x=self.x+dx/length*speed;
            let z=self.z+dz/length*speed;
            if free(x,self.z){self.x=x;}
            if free(self.x,z){self.z=z;}
            self.stride+=speed*4.55;
        }
        let heading=if walking{dx.atan2(-dz)}else{self.yaw};
        self.face+=angle(heading-self.face)*(dt*12.).min(1.);
        self.moving+=((if walking{1.}else{0.})-self.moving)*(dt*12.).min(1.);
    }

    fn arena_eye(&self,back:f32)->glam::Vec3{
        let (sn,cs)=self.yaw.sin_cos();
        let lift=1.61+self.motion.height+back*0.23-self.motion.crouch*0.87;
        let mut eye=glam::Vec3::new(self.x-sn*back,lift,self.z+cs*back);
        if back>0.44{
            // Side-step until the same collision hull used by the boom hits a wall.
            for _ in 0..12{
                let candidate=eye+glam::Vec3::new(cs,0.,sn)*0.052;
                if !self.camera_free(candidate){break}
                eye=candidate;
            }
        }
        eye
    }
    fn camera_free(&self,p:glam::Vec3)->bool{
        let scene=&self.battle.scene;
        p.x.abs()<scene.w-0.43 && p.z<2.53 && p.z>0.47-scene.end
            &&p.y<arena::HEIGHT-0.32&&p.y>scene.floor(p.x,p.z)+0.26
    }
    fn arm_length(&self)->f32{
        let (sn,cs)=self.yaw.sin_cos();
        let mut back=0.;
        if self.third{
            for i in 1..=34{
                let k=i as f32*0.055;
                let (x,z)=(self.x-sn*k,self.z+cs*k);
                if self.hall{
                    let eye=glam::Vec3::new(x,self.motion.height+1.61+k*0.23-self.motion.crouch*0.87,z);
                    if !self.camera_free(eye){break}
                    back=k;continue;
                }
                if x.abs()>4.18||z.abs()>3.23||x< -3.69&&(-2.01..2.45).contains(&z)
                    ||z< -2.35&&(-2.59..0.7).contains(&x){break;}
                back=k;
            }
        }
        if back<0.71{0.}else{back}
    }
    fn snapshot(&mut self){
        let (sn,cs)=self.yaw.sin_cos();
        let back=self.arm_length();
        self.out[89]=self.passage;self.out[90]=self.gate as f32;self.out[91]=self.reverse as u8 as f32;
        let height=1.61+self.motion.height+back*0.23-self.motion.crouch*0.87+self.moving*(self.stride*2.).sin()*0.022;
        let camera=if self.hall{self.arena_eye(back).to_array()}else{[self.x-sn*back,height,self.z+cs*back]};
        self.out[..20].copy_from_slice(&[self.x,self.z,self.yaw,self.pitch,self.face,self.stride,self.moving,
            camera[0],camera[1],camera[2],back,self.flags as f32,self.best as f32,self.streak as f32,
            self.pads as f32,self.event as f32,self.result as f32,self.dest.map_or(-1.,|i|i as f32),
            u8::from(self.third) as f32,0.]);
        for (i,item) in self.props.items[..ITEMS.len()].iter().enumerate(){
            let at=if i<9{20+i*3}else{72+(i-9)*3};
            self.out[at..at+3].copy_from_slice(&item.pos.to_array());
        }
        self.out[84]=self.props.items.iter().filter(|b|b.moved).count() as f32;
        self.out[85]=self.props.punch;
        self.out[86]=self.props.items[13..].iter().filter(|b|b.moved).count() as f32;
        self.out[87]=self.motion.wall;
        self.out[88]=self.motion.kicks as f32;
        self.out[67]=self.props.held.map_or(-1.,|i|i as f32);
        self.out[68]=self.props.cleaner;
        self.out[69]=self.seen as f32;
        self.out[70]=self.props.items[..ITEMS.len()].iter().enumerate().fold(0u32,|mask,(i,b)|mask|((b.moved as u32)<<i)) as f32;
        self.out[71]=self.props.items.iter().filter(|b|b.asleep).count() as f32;
        let m=&self.motion;
        self.out[47..61].copy_from_slice(&[
            self.level as f32, u8::from(self.hall) as f32,m.velocity.length(),m.height,m.crouch,m.slide,m.dash,
            m.chain as f32,self.attempts as f32,self.seconds,self.previous,u8::from(m.grounded) as f32,
            if self.hall{self.battle.scene.end}else{0.},u8::from(self.room_view) as f32]);
        for(i,t) in self.records.iter().enumerate(){self.out[61+i]=if t.is_finite(){*t}else{0.};}
    }
}

thread_local!{static ROOM:RefCell<Room>=RefCell::new(Room::default());}

#[no_mangle]
pub extern "C" fn room_step(dt:f32,keys:u32,pan:f32,tilt:f32,cmd:u32,value:u32)->*const f32{
    ROOM.with(|cell|{
        let mut room=cell.borrow_mut();
        probe::begin();
        room.event=-1;room.result=0;room.battle.events=0;
        room.action(cmd,value);
        // Keep jump windows and acceleration independent of the display rate.
        const TICK:f32=1./120.;
        room.remainder+=dt.clamp(0.,0.18);
        if dt>0. {
            room.pending|=keys&(128|256|512|1024|2048|4096);
            if (pan!=0.||tilt!=0.)&&room.passage==0.{
                room.action(3,0);
                room.yaw=angle(room.yaw+pan);
                room.pitch=(room.pitch+tilt).clamp(-1.12,0.93);
            }
        }
        while room.remainder>=TICK{
            room.remainder-=TICK;
            let input=keys|room.pending;
            room.pending=0;
            room.advance(TICK,input,0.,0.);
            if room.event>=0||room.battle.events&1024!=0{room.remainder=0.;break;}
        }
        room.snapshot();
        room.out.as_ptr()
    })
}

// In-memory marks for deterministic input playback. No DOM, files or
// network are involved. A restore includes the fractional simulation tick.
thread_local!{
    static MARK:RefCell<Option<Room>>=const{RefCell::new(None)};
}
#[no_mangle]
pub extern "C" fn room_checkpoint(restore:u32)->u32{
    MARK.with(|slot|ROOM.with(|state|{
        if restore==0{*slot.borrow_mut()=Some(state.borrow().clone());}
        else if let Some(copy)=slot.borrow().as_ref(){*state.borrow_mut()=copy.clone();}
        else{return 0;}
        1
    }))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn every_station_is_reachable_without_walking_through_furniture(){
        let mut room=Room::default();
        for i in [0,1,7,5,3,6,2,4,0]{
            room.event=-1;
            room.action(2,i);
            for _ in 0..800{
                room.advance(1./90.,0,0.,0.);
                assert!(free(room.x,room.z));
                if room.event>=0{break;}
            }
            assert_eq!(room.event,i as i32);
        }
    }
    #[test]
    fn portals_match_their_map_and_never_popup_on_arrival(){
        let mut r=Room::default();
        for n in 0..=6{
            r.enter(n);
            assert_eq!(r.event,-1);
            for (id,back) in [(4,false),(8,true)]{
                if let Some(d)=door(n,back){
                    r.event= -1;
                    assert_eq!(r.props.items[id].pos.to_array(),d.center());
                    r.action(2,id as u32);
                    for _ in 0..800{
                        r.advance(1./120.,0,0.,0.);
                        if r.event>=0{break;}
                    }
                    assert_eq!(r.event,id as i32,"floor {n}");
                }
            }
            r.event= -1;
        }
    }
    #[test]
    fn using_the_finish_door_and_running_through_it_share_one_silent_arrival(){
        for i in 0..6{
            let end=arena::Layout::new(i).end;
            let mut r=Room::default();
            r.enter(i);r.corridor();r.action(22,0);
            assert!(r.hall);
            r.z=1.92-end;r.seconds=12.5;
            r.motion.grounded=false;r.action(22,0);assert!(r.hall);
            r.motion.grounded=true;
            ROOM.with(|state|*state.borrow_mut()=r.clone());
            scene::room_mesh(i as u32,1);scene::room_extras(0);
            assert_eq!(scene::room_pick(0.,1.61,r.z,0.,0.,-1.),214);
            assert_ne!(scene::room_pick(0.,1.61,r.z,1.,0.,0.),214);
            let mut walk=r.clone();
            r.action(22,0);
            walk.z=0.8-end;
            walk.manual(1./120.,1,0.,-1.);
            for _ in 0..108{r.advance(1./120.,0,0.,0.);walk.advance(1./120.,0,0.,0.);}
            for arrived in [&r,&walk]{
                assert!(!arrived.hall && arrived.level==i+1);
                assert!(arrived.third && arrived.previous>=12.5);
                assert_eq!(arrived.records[i],arrived.previous);
                let [x,_,z]=door(i+1,true).unwrap().center();
                assert!((arrived.x-x).hypot(arrived.z-z)<1.5);
                assert!(free(arrived.x,arrived.z));
                assert_eq!(arrived.event,-1);
                assert!(arrived.dest.is_none());
            }
        }
    }
    #[test]
    fn camera_clears_the_door_and_the_aim_ray_clears_the_avatar(){
        let mut r=Room::default();
        for n in 0..6{
            r.enter(n);r.corridor();r.third=true;r.z=1.63;
            let eye=r.arena_eye(r.arm_length());
            assert!(eye.z<2.54 && eye.x>0.54);
            r.z=2.4;
            assert_eq!(r.arm_length(),0.);
        }
    }
    #[test]
    fn backtrack_walks_through_both_thresholds(){
        let mut r=Room::default();
        r.enter(3);r.place_at_door(true);r.action(23,1);
        let before=r.records;
        assert!(r.passage>0.);
        for _ in 0..110{r.advance(1./120.,0,0.,0.);}
        assert!(r.hall&&r.reverse&&r.z< -30.);
        r.z=1.84;r.action(24,0);
        for _ in 0..110{r.advance(1./120.,0,0.,0.);}
        assert!(!r.hall&&r.level==2&&r.passage==0.);
        assert_eq!(before,r.records);
        let [x,_,z]=door(2,false).unwrap().center();
        assert!((r.x-x).hypot(r.z-z)<1.5);
    }
    #[test]
    fn doors_are_open_without_any_quest_state(){
        let mut r=Room::default();
        for n in 0..6{r.enter(n);r.action(13,0);assert!(r.hall);}
        r.enter(6);r.action(13,0);assert!(!r.hall);
        r.action(16,0);assert_eq!(r.level,5);
    }
    #[test]
    fn a_plain_spine_can_leave_the_shelf_and_land_on_the_floor(){
        let mut r=Room::default();
        r.x= -2.91;r.z=0.;r.yaw=PI/2.;
        r.action(18,25);assert_eq!(r.props.held,Some(25));
        r.action(19,1);
        for _ in 0..390{r.advance(1./120.,0,0.,0.);}
        assert!(r.props.items[25].asleep);
        assert!(r.props.items[25].pos.x> -2.);
    }
    #[test]
    fn cover_and_play_both_draw_pickable_shelf_books(){
        room_step(0.,0,0.,0.,11,0);
        scene::room_mesh(0,0);
        for cover in [1,0]{
            scene::room_extras(cover);
            let pos=props::shelf(25).unwrap().0;
            ROOM.with(|state|{let mut room=state.borrow_mut();room.x= -2.91;room.z=pos.z;});
            assert_eq!(scene::room_pick(-2.91,pos.y,pos.z,-1.,0.,0.),25);
        }
    }
    #[test]
    fn restoring_a_mark_repeats_a_dash_with_fractional_frame_times(){
        room_step(0.,0,0.,0.,11,0);
        room_step(0.,0,0.,0.,13,0);
        room_step(0.019,1,0.,0.,0,0);
        room_checkpoint(0);
        let sample=||{
            for _ in 0..54{room_step(0.016,1,0.,0.,0,0);}
            room_step(0.017,257,0.,0.,0,0);
            room_step(0.017,385,0.,0.,0,0);
            super::ROOM.with(|r|r.borrow().out)
        };
        let first=sample();assert!(first[53]>0.);
        assert_eq!(room_checkpoint(1),1);
        assert_eq!(first,sample());
    }
}
