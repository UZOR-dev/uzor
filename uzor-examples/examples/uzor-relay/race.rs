//! A deterministic rhythm trial. The road is sampled at the two tyre contacts.
//! Distances are in metres. Only a jump edge enters the input log.
use serde::{Deserialize,Serialize};
use serde_json::{Value,json};
use uzor_simulation::{contact::{P,simplify},take::Clock};

pub const HZ:u32=120;
pub const BPM:u32=174;
pub const SPEED:f64=4.4*BPM as f64/60.;
pub const GATES:[f64;3]=[22.,57.2,92.4];
pub const FINISH:u32=984;
pub const END:u32=988;
pub const DIST:f64=SPEED*END as f64/HZ as f64;

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Run {pub road:Vec<P>,pub jumps:Vec<u32>}

impl Default for Run {
    fn default()->Self {Self{road:vec![],jumps:vec![]}}
}

impl Run {
    pub fn demo()->Self {Self{road:vec![],jumps:vec![157,488,819]}}
    pub fn validate(&self)->Result<(),String> {
        if self.jumps.len()>128 || self.jumps.iter().any(|&v|v==0||v>FINISH)
            || self.jumps.windows(2).any(|s|s[1]<=s[0]) {return Err("invalid jump ticks".into());}
        if self.road.len()>512 || self.road.len()==1
            || self.road.iter().any(|p|!(0.0..=DIST).contains(&p.0)||!(0.0..=2.3).contains(&p.1))
            || self.road.windows(2).any(|w|w[1].0<=w[0].0) {return Err("draw the ramp from left to right".into());}
        Ok(())
    }
    pub fn draw(&mut self,mut points:Vec<P>)->Result<(),String> {
        if points.len()>1 && points[0].0>points.last().unwrap().0 {points.reverse();}
        let mut path=vec![];
        for p in simplify(&points).ok_or("invalid road stroke")? {
            if path.last().is_none_or(|a:&P|p.0>a.0+0.03) {path.push(p);}
        }
        let next=Self{road:path,jumps:self.jumps.clone()};
        next.validate()?;
        *self=next;
        Ok(())
    }
    pub fn ground(&self,x:f64)->f64 {
        if self.road.is_empty(){return 0.;}
        let i=self.road.partition_point(|p|p.0<x);
        if i==0 {return (self.road[0].1-(self.road[0].0-x)*0.48).max(0.);}
        let a=self.road[i-1];
        if i==self.road.len(){return (a.1-(x-a.0)*0.48).max(0.);}
        let b=self.road[i];
        a.1+(b.1-a.1)*(x-a.0)/(b.0-a.0)
    }
    pub fn replay(&self,end:u32)->Bike {
        let mut state=Bike::new(self);
        for _ in 0..end.min(END) {state.step(self);}
        state
    }
}

#[derive(Clone,Debug,PartialEq,Serialize)]
pub struct Bike {
    pub tick:u32,pub x:f64,pub y:f64,pub vy:f64,pub pitch:f64,pub flight:bool,
    pub hits:u8,pub cells:u8,pub events:Vec<(u32,&'static str,usize)>,
}

impl Bike {
    pub fn new(ride:&Run)->Self {
        Self{tick:0,x:0.,y:(ride.ground(-0.74)+ride.ground(0.74))*0.5,vy:0.,pitch:0.,
            flight:false,hits:0,cells:0,events:vec![]}
    }
    pub fn won(&self)->bool { self.tick>=FINISH && self.cells==3 && self.hits==0 }
    pub fn step(&mut self,ride:&Run){
        if self.tick>=END{return;}
        self.tick+=1;
        if self.tick>FINISH {return;}
        let prev=self.x;
        self.x=self.tick as f64*SPEED/HZ as f64;
        let front=ride.ground(self.x+0.72);
        let back=ride.ground(self.x-0.755);
        let ground=(front+back)*0.5;
        let dt=1./HZ as f64;
        if ride.jumps.binary_search(&self.tick).is_ok() && !self.flight {
            self.vy=9.;
            self.flight=true;
            self.events.push((self.tick,"jump",0));
        }
        self.vy-=22.*dt;
        let next=self.y+dt*self.vy;
        if next<=ground+0.0005 {
            if self.flight {self.events.push((self.tick,"land",0));}
            self.flight=false;
            self.vy=((ground-self.y)/dt).clamp(-5.,7.);
            self.y=ground;
        }else {
            if !self.flight {self.events.push((self.tick,"ramp",0));}
            self.flight=true;
            self.y=next;
        }
        let target=if self.flight {(self.vy/SPEED).atan()*0.53} else {((front-back)/1.475).atan()};
        self.pitch+=(target-self.pitch)*0.19;
        for (i,&gate) in GATES.iter().enumerate() {
            if prev<gate-0.74 && self.x>=gate-0.74 && self.y<0.76 {
                self.hits+=1;
                self.events.push((self.tick,"hit",i));
            }
            if prev<gate && self.x>=gate {
                if (self.y-1.8).abs()<=0.63 {
                    self.cells+=1;
                    self.events.push((self.tick,"pickup",i));
                }else{self.events.push((self.tick,"miss",i));}
            }
        }
        if self.tick==FINISH {self.events.push((self.tick,if self.won(){"exit"}else{"incomplete"},0));}
    }
    pub fn cues(&self)->Vec<Value>{
        let clock=Clock::new(48000,30).unwrap();
        self.events.iter().map(|&(tick,kind,id)|json!({"at":clock.stamp(tick),"kind":kind,"id":id})).collect()
    }
    pub fn recent(&self,kind:&str)->f64{
        self.events.iter().rev().find(|e|e.1==kind).map_or(0.,|e|(1.-(self.tick-e.0) as f64/40.).max(0.))
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn replay_at_arbitrary_ticks_matches_linear_play_and_ordered_cues(){
        let run=Run::demo();
        let mut b=Bike::new(&run);
        for i in 1..=END{
            b.step(&run);
            if i%31==0{assert_eq!(run.replay(i),b);}
        }
        assert!(b.won());
        assert_eq!(b.cells,3);
        assert_eq!(b.hits,0);
        let empty=Run::default().replay(END);
        assert_eq!(empty.hits,3);
        assert_eq!(empty.cells,0);
    }
    #[test]
    fn a_stroke_changes_tyre_contact_without_changing_the_input(){
        let mut run=Run::default();
        run.draw(vec![P(15.,0.),P(20.,1.61),P(24.,1.75),P(29.,0.)]).unwrap();
        let mid=run.replay(225);
        assert_eq!(mid.hits,0);
        assert_eq!(mid.cells,1);
        assert!(run.jumps.is_empty());
        assert!(run.draw(vec![P(2.,0.),P(2.,1.)]).is_err());
    }
}
