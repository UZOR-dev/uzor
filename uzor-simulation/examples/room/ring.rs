//! Ring 207. Arc length and lateral displacement in metres. The track is
//! a closed radius-48 curve. Collision and the renderer share each strip.
use std::{cell::RefCell,f32::consts::TAU};
pub const R:f32=48.;
pub const LENGTH:f32=R*TAU;
pub const LANES:f32=5.6;
pub const RACERS:usize=6;
// Arc, lateral centre, half width, kind. 1 nitro, 2 concrete, 3 jump.
pub const STRIPS:[(f32,f32,f32,u8);11]=[
    (14.,0.,1.7,1),(39.,2.85,1.44,2),(68.,-2.,1.63,3),(90.,-2.,1.56,2),
    (109.,2.,1.58,1),(137.,-1.,1.26,2),(163.,1.,1.56,3),(190.,3.2,1.3,2),
    (218.,-2.85,1.8,1),(251.,0.,1.48,2),(275.,2.,1.67,1),
];
#[derive(Clone,Copy,Default)]
pub struct Driver{
    pub d:f32,pub x:f32,pub v:f32,pub side:f32,pub h:f32,pub vy:f32,
    pub boost:f32,pub fall:f32,pub damage:f32,pub spin:f32,
    pub slip:f32,pub attack:f32,pub kind:u32,pub arm:f32,
    pub hit:f32,pub impacts:u32,pub strikes:u32,pub pads:u32,
    previous:u32,cool:f32,
}
impl Driver{
    pub fn out(&self)->bool{self.damage>=1.}
    fn crash(&mut self,bike:bool,force:f32){
        if self.hit>0.||self.out()||self.fall>0.{return;}
        self.impacts+=1;self.hit=0.56;self.boost=0.;
        self.v*=if bike{0.29}else{0.56};
        if bike{
            self.fall=1.38;
            self.vy=3.65;
        }else{
            self.damage=(self.damage+force).min(1.);self.spin=0.74;
        }
    }
    fn tick(&mut self,dt:f32,bike:bool,keys:u32,steer:f32){
        self.hit=(self.hit-dt).max(0.);
        self.fall=(self.fall-dt).max(0.);
        self.boost=(self.boost-dt).max(0.);
        self.spin=(self.spin-dt).max(0.);
        self.attack=(self.attack-dt).max(0.);
        self.cool=(self.cool-dt).max(0.);
        let fallen=self.fall>0.||self.out();
        let gas=keys&1!=0&&!fallen;
        let brake=keys&2!=0;
        let drift=keys&16!=0&&self.v>6.&&!fallen;
        let slide=if drift{1.}else{0.};
        self.slip+=(slide-self.slip)*dt*8.;
        let grip=if self.h>0.{0.55}else{6.5-self.slip*4.76};
        let speed=self.v;
        let a=if fallen{-12.}else if brake{-24.}else if gas{if bike{14.}else{12.}}else{-4.};
        self.v=(self.v+dt*(a+(if self.boost>0.{22.}else{0.})-speed*speed*0.012-self.slip*4.)).clamp(0.,51.);
        // At speed the outward acceleration exceeds the tyres' lateral grip.
        let bias=(speed*speed/(R+self.x)-18.).max(0.);
        let target=if fallen{0.}else{steer*(8.8+self.slip*4.)*(speed*0.19).min(1.)};
        self.side+=((target-self.side)*grip+bias+steer*self.slip*7.)*dt;
        self.x+=self.side*dt;
        if self.x.abs()>LANES{
            self.x=self.x.clamp(-LANES,LANES);
            if self.side.abs()>3.8||self.v>24.{self.crash(bike,0.22);}
            self.side=-self.x.signum()*self.side.abs().max(3.)*0.71;
        }
        let start=self.d;
        self.d+=self.v*dt*R/(R+self.x);
        self.vy-=15.6*dt;self.h+=self.vy*dt;
        if self.h<=0.{self.h=0.;self.vy=0.;}
        for (arc,lane,w,kind) in STRIPS{
            let crossed=(self.d-arc).rem_euclid(LENGTH)<self.d-start;
            if !crossed||(self.x-lane).abs()>w+if bike{0.27}else{0.66}||self.h>0.76||fallen{continue;}
            match kind{
                1=>{self.boost=0.90;self.pads+=1;}
                2=>{self.crash(bike,0.33);self.side=if self.x<lane{-5.}else{5.};}
                3=>self.vy=(self.v*0.236).min(8.7),
                _=>{}
            }
        }
        if bike&&!fallen&&self.cool==0.{
            let edge=keys&!self.previous;
            self.kind=if edge&32!=0{1}else if edge&64!=0{2}else if edge&128!=0{3}else{0};
            if self.kind!=0{self.attack=0.34;self.cool=if self.kind==3{1.04}else{0.57};}
        }
        self.previous=keys;
    }
}
#[derive(Clone)]
pub struct Race{
    pub riders:[Driver;RACERS],pub bike:bool,pub clock:f32,pub done:bool,
    pub remaining:f32,pub state:[f32;32],pub pending:u32,
}
impl Race{
    pub fn new(bike:bool)->Self{
        let mut r=Self{riders:[Driver::default();RACERS],bike,clock:0.,done:false,
            remaining:0.,state:[0.;32],pending:0};
        for(i,(d,x))in [(0.,0.),(0.37,1.64),(0.96,-2.16),(6.,-3.54),(8.,2.08),(-5.,-1.)].into_iter().enumerate(){
            r.riders[i].d=d;r.riders[i].x=if bike{x}else{x*1.28};
        }
        r
    }
    fn tick(&mut self,keys:u32,dt:f32){
        if self.done{return;}
        self.clock+=dt;
        let delta=|a:f32,b:f32|(a-b+LENGTH*0.5).rem_euclid(LENGTH)-LENGTH*0.5;
        for (i,p) in self.riders.iter_mut().enumerate(){
            let (input,steer)=if i==0{(keys,((keys&8!=0) as i32-(keys&4!=0)as i32)as f32)}
            else{
                let base=(-3.75+i as f32*1.42)+(self.clock*0.75+i as f32).sin()*0.95;
                let mut target=base;
                for (d,x,w,kind) in STRIPS{
                    if kind==2&&delta(d,p.d)>0.&&delta(d,p.d)<19.&&(x-target).abs()<w+0.9{
                        target=if x<0.{x+w+1.3}else{x-w-1.3};
                    }
                }
                (u32::from(p.v<23.+i as f32*1.37),((target-p.x)*0.45).clamp(-1.,1.))
            };
            p.tick(dt,self.bike,input,steer);
        }
        if self.bike&&self.riders[0].attack>0.&&self.riders[0].kind>0&&self.riders[0].arm==0.{
            let p=self.riders[0];
            let reach=[0.,2.02,2.7,4.35][p.kind as usize];
            let mut nearest=None;let mut best=reach;
            for (i,b) in self.riders.iter().enumerate().skip(1){
                let dist=delta(p.d,b.d).hypot(b.x-p.x);
                if dist<best&&b.fall==0.&&b.hit==0.&&(p.h-b.h).abs()<1.25{nearest=Some(i);best=dist;}
            }
            let side=nearest.map_or(if keys&4!=0{-1.}else{1.},|i|(self.riders[i].x-p.x).signum());
            self.riders[0].arm=side;
            if let Some(i)=nearest{
                self.riders[0].strikes+=1;
                self.riders[i].crash(true,0.);
                self.riders[i].side=side*5.;
            }
        }
        if self.riders[0].attack<=0.{self.riders[0].arm=0.;}
        for i in 0..RACERS{
            for j in i+1..RACERS{
                let (head,tail)=self.riders.split_at_mut(j);
                let (a,b)=(&mut head[i],&mut tail[0]);
                if a.fall>0.||b.fall>0.||a.out()||b.out()||(a.h-b.h).abs()>1.{continue;}
                let dist=delta(a.d,b.d);
                let width=if self.bike{0.89}else{1.94};
                let length=if self.bike{1.96}else{3.73};
                if dist.abs()>length||(a.x-b.x).abs()>=width{continue;}
                let side=if a.x>b.x{1.}else{-1.};
                let dv=(a.v-b.v).abs()+(a.side-b.side).abs()*0.6;
                let diff=(width-(a.x-b.x).abs())*0.51;
                a.x+=diff*side;b.x-=diff*side;
                if dv>7.{
                    for rider in [a,b]{rider.crash(self.bike,(dv*0.016).min(0.42));}
                }else{a.side=side*2.;b.side=-side*2.;}
            }
        }
        let me=self.riders[0];self.done=me.d>=LENGTH*3.||me.out();
    }
    fn snapshot(&mut self){
        let me=self.riders[0];
        let rank=1+self.riders.iter().filter(|b|b.d>me.d&&!b.out()).count();
        self.state[..21].copy_from_slice(&[me.x,me.d,me.v,me.h,me.side,me.slip,me.boost,me.strikes as f32,me.impacts as f32,
            ((me.d/LENGTH).floor()+1.).min(3.),u8::from(me.h<=0.) as f32,self.clock,me.damage,me.fall,
            rank as f32,u8::from(self.done) as f32,u8::from(self.bike) as f32,LENGTH,me.pads as f32,me.attack,me.kind as f32]);
    }
}
thread_local!{
    pub static RACE:RefCell<Race>=RefCell::new(Race::new(true));
    static MARK:RefCell<Option<Race>>=const{RefCell::new(None)};
}
#[no_mangle]
pub extern "C" fn ring_checkpoint(restore:u32){
    RACE.with(|race|MARK.with(|mark|{
        if restore==0{*mark.borrow_mut()=Some(race.borrow().clone());}
        else if let Some(r)=mark.borrow().as_ref(){*race.borrow_mut()=r.clone();}
    }));
}
#[no_mangle]
pub extern "C" fn ring_step(dt:f32,keys:u32,cmd:u32,mode:u32)->*const f32{
    super::probe::begin();
    RACE.with(|r|{
        let mut state=r.borrow_mut();
        if cmd==1{*state=Race::new(mode==0);}
        const STEP:f32=1./120.;
        state.remaining+=dt.clamp(0.,0.18);
        state.pending|=keys&224;
        while state.remaining>=STEP{
            state.remaining-=STEP;
            let input=keys|state.pending;
            state.pending=0;
            if state.done{break;}
            let last=state.riders[0];
            state.tick(input,STEP);
            let d=state.riders[0];
            let mut flags=0;
            if last.h>0.&&d.h==0.{flags|=1;}
            if last.slip==0.&&d.slip>0.{flags|=16;}
            if last.h==0.&&d.h>0.{flags|=32;}
            if last.strikes!=d.strikes{flags|=128;}
            if last.pads!=d.pads{flags|=256;}
            if last.fall==0.&&d.fall>0.{flags|=512;}
            if last.spin==0.&&d.spin>0.{flags|=1024;}
            if last.impacts!=d.impacts{flags|=2048;}
            let before=super::probe::drive(&last);
            let after=super::probe::drive(&d);
            let contact=if flags&2048!=0{after-before}
                else if flags&1!=0{glam::Vec3::Y*(-last.vy)}else{glam::Vec3::ZERO};
            super::probe::append(uzor_simulation::telemetry::Step{
                position:glam::Vec3::new(d.x,d.h,d.d),before,after,contact,flags,input,
                grounded:d.h==0.,sliding:d.slip,boost:d.boost,chain:d.strikes,
                area:if state.bike{100}else{101},
            });
        }
        state.snapshot();
        state.state.as_ptr()
    })
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn bike_can_strike_and_cars_instead_break(){
        for button in [32,64,128]{
            let mut race=Race::new(true);
            race.tick(1|button,1./120.);
            assert_eq!(race.riders[0].strikes,1);
            assert!(race.riders[1].fall>0.);
        }
        let mut race=Race::new(false);
        race.tick(225,1./120.);
        assert_eq!(race.riders[0].strikes,0);
        let car=&mut race.riders[0];
        for _ in 0..4{car.hit=0.;car.crash(false,0.31);}
        assert!(car.out());
    }
    #[test]
    fn steering_drift_boost_and_overpasses_are_physical(){
        let mut driver=Driver{d:13.9,v:24.,..Driver::default()};
        driver.tick(1./120.,true,1,1.);
        assert!(driver.boost>0.);
        driver.d=67.9;driver.x= -2.;
        for _ in 0..21{driver.tick(1./120.,true,17,1.);}
        assert!(driver.h>0.&&driver.slip>0.&&driver.side>0.);
    }
}
