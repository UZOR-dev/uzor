//! A short playable slalom. Replay from the score clock so random frame
//! reads, transport jumps and audio lookahead cannot advance the simulation.
use super::{Studio,Timeline,Value,json};
use uzor_framework::production::RATE;

pub(super) const NAMES:[&str;4]=["left","centre","right","auto"];
pub(super) const GATES:[(f32,f32);3]=[(5.,-1.42),(13.,1.42),(21.,0.)];
const RADIUS:f32=0.76;
const DT:f32=1./120.;

#[derive(Clone,Copy,Debug,Default,PartialEq)]
pub(super) struct Pose{
    pub x:f32,pub speed:f32,pub lean:f32,pub camera:f32,
    pub beat:f32,pub mode:usize,pub gates:[Option<f32>;3],
}
// The same frame can be requested by paint, stream and dev inspection.
// The cached pixels exclude editable UI. Never share them across projects.
#[derive(PartialEq)]
pub(super) struct Stamp{
    pub frame:u32,pub view:usize,pub width:usize,pub pose:Pose,
    pub levels:[f32;5],pub camera:[f64;8],
}
pub(super) type Cache=std::cell::RefCell<Option<(Stamp,Vec<u8>)>>;
impl Pose{
    pub fn hit(&self,i:usize)->bool{self.gates[i].is_some_and(|x|x.abs()<=RADIUS)}
    pub fn wins(&self)->usize{(0..3).filter(|i|self.hit(*i)).count()}
    pub fn flash(&self)->f32{
        GATES.iter().enumerate().map(|(i,(beat,_))|{
            if self.hit(i){(1.-(self.beat-beat)*1.6).clamp(0.,1.).powi(2)}else{0.}
        }).sum()
    }
    fn gains(&self,lane:usize)->[f32;2]{
        let side=(self.x*0.25+self.speed*0.035).clamp(-0.56,0.56);
        let wet=if lane==3{1.-0.18*side.abs()}else{
            let miss=GATES.iter().enumerate().any(|(i,(b,_))|self.gates[i].is_some()&&!self.hit(i)&&self.beat-b<1.5);
            if miss{0.09}else{0.72+self.flash()*0.49}
        };
        [wet*(1.-side),wet*(1.+side)]
    }
}

fn target(mode:usize,b:f32)->f32{
    match mode{
        0=> -1.42,1=>0.,2=>1.42,
        _=>match b{
            x if x<1.2=>0.42,x if x<6.9=> -1.42,x if x<9.5=> -0.32,
            x if x<14.4=>1.42,x if x<17.5=> -1.05,x if x<22.=>0.,_=>0.42,
        }
    }
}

struct Replay<'a>{
    time:&'a Timeline,offset:f64,events:&'a [Value],tick:u32,cursor:usize,pose:Pose,
}
impl<'a> Replay<'a>{
    fn new(score:&'a Value,time:&'a Timeline)->Self{
        Self{time,offset:super::air::offset(score),events:super::model::list(&score["steering"]),tick:0,cursor:0,pose:Pose{mode:3,..Pose::default()}}
    }
    fn at(&mut self,frame:u32)->Pose{
        let end=frame.min(20*self.time.fps) as u64*self.time.hop() as u64;
        let step=RATE/120;
        let p=&mut self.pose;
        while self.tick as u64*step as u64<=end{
            let sample=self.tick*step;
            while let Some(e)=self.events.get(self.cursor){
                if e[0].as_u64().unwrap_or(0)>sample as u64{break;}
                p.mode=e[1].as_u64().unwrap_or(3).min(3) as usize;
                self.cursor+=1;
            }
            for (i,&(beat,x)) in GATES.iter().enumerate(){
                if p.gates[i].is_none()&&sample>=self.time.sample(beat as f64+self.offset){p.gates[i]=Some(p.x-x);}
            }
            if self.tick as u64*step as u64+step as u64>end{break;}
            let f=sample/self.time.hop();
            let phase=(sample%self.time.hop()) as f32/self.time.hop() as f32;
            let beat=(self.time.beat(f)*(1.-phase) as f64+self.time.beat(f+1)*phase as f64) as f32;
            let accel=((target(p.mode,beat-self.offset as f32)-p.x)*48.-11.4*p.speed).clamp(-22.,22.);
            p.speed+=accel*DT;
            p.x+=p.speed*DT;
            p.camera+=(p.x-p.camera)*DT*4.2;
            p.lean+=((accel*0.022+0.042*p.speed).clamp(-0.55,0.55)-p.lean)*DT*10.;
            self.tick+=1;
        }
        p.beat=(self.time.beat(frame)-self.offset).max(0.) as f32;
        *p
    }
}
pub(super) fn active(score:&Value)->bool{score["composer"]["song"]=="volt"||score["slalom"]==true}
pub(super) fn pose(s:&Studio)->Pose{Replay::new(&s.score,&s.time).at(s.frame)}
pub(super) fn steer(score:&mut Value,t:&Timeline,f:u32,mode:usize)->Result<(),String>{
    if mode>=NAMES.len(){return Err("unknown steering input".into());}
    let sample=f*t.hop();
    let mut list=super::model::list(&score["steering"]).to_vec();
    list.retain(|e|e[0]!=sample);
    if list.len()>=4096{return Err("steering event budget exceeded".into());}
    let i=list.partition_point(|e|e[0].as_u64().unwrap_or(0)<sample as u64);
    list.insert(i,json!([sample,mode]));
    score["slalom"]=json!(true);
    score["steering"]=Value::Array(list);
    Ok(())
}
pub(super) fn telemetry(s:&Studio)->Value{
    let p=pose(s);
    let gates:Vec<_>=GATES.iter().enumerate().map(|(i,&(b,x))|json!({
        "beat":b,"x":x,"sample":s.time.sample(b as f64+super::air::offset(&s.score)),"offset":p.gates[i],
        "status":if p.hit(i){"hit"}else if p.gates[i].is_some(){"miss"}else{"approach"}
    })).collect();
    json!({"revision":s.revision,"frame":s.frame,"sample":s.sample(),"beat":p.beat,
        "mode":NAMES[p.mode],"x":p.x,"target":target(p.mode,p.beat),"mps":p.speed,"leanRad":p.lean,
        "width":2.*RADIUS,"gates":gates,"hits":p.wins(),"cameraX":p.camera,
        "leadGain":p.gains(3),"fxGain":p.gains(4),"events":super::model::list(&s.score["steering"])})
}
pub(super) fn gains(score:&Value,t:&Timeline,k:usize)->Vec<[f32;2]>{
    if k<3||!active(score){return Vec::new();}
    let mut replay=Replay::new(score,t);
    (0..=t.frames.min(20*t.fps)).map(|f|replay.at(f).gains(k)).collect()
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn slalom_has_causal_sample_events_and_seekable_collisions(){
        let time=Timeline::new(30,174,6,&[]).unwrap();
        assert_eq!(time.samples(),396800);
        let mut score=json!({"composer":{"song":"volt"}});
        assert_eq!(Replay::new(&score,&time).at(245).wins(),3);
        let before=gains(&score,&time,3);
        steer(&mut score,&time,152,3).unwrap();
        steer(&mut score,&time,64,2).unwrap();
        steer(&mut score,&time,64,0).unwrap();
        assert_eq!(super::super::model::list(&score["steering"]).len(),2);
        let after=gains(&score,&time,3);
        assert_eq!(before[..=64],after[..=64]);
        assert_ne!(before[128],after[128]);
        let mut stream=Replay::new(&score,&time);
        for f in [0,64,136,245]{
            let p=stream.at(f);
            let seek=Replay::new(&score,&time).at(f);
            assert_eq!(p.gates,seek.gates);
            assert_eq!(p.x,seek.x);
        }
        assert_eq!(stream.pose.wins(),2);
        assert!(!stream.pose.hit(1));
    }
}
