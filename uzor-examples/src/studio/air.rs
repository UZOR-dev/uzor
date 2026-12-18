//! The broadcast switcher and the bar recorder are score data. Audio and
//! drawing read the same event list. The studio window is a mounted feed.
use super::{Studio,Timeline,Value,json,model};
use super::composer::onair;
pub(super) const SCENES:[&str;5]=["pads","ride","host","wall","call"];
pub(super) const NOTES:[u8;8]=[54,57,59,61,64,66,69,73];
pub(super) const START:f64=16.;
pub(super) fn active(score:&Value)->bool{score["air"].is_object()}
pub(super) fn offset(score:&Value)->f64{if active(score){START}else{0.}}

pub(super) fn validate(score:&Value)->Result<(),String>{
    let Some(air)=score.get("air")else{return Ok(())};
    if !air.is_object(){return Err("expected broadcast object".into());}
    for key in ["notes","cuts"]{
        let events=air[key].as_array().filter(|a|a.len()<=1024).ok_or("invalid broadcast events")?;
        let mut last=0;
        for e in events{
            let at=e[0].as_u64().filter(|v|*v<=u32::MAX as u64&&*v>=last).ok_or("invalid broadcast time")?;
            let pitch=key=="notes";
            if !e[1].as_u64().is_some_and(|k|k<if pitch{16}else{SCENES.len() as u64})||
                pitch&&(!e[2].is_null()&&!e[2].as_u64().is_some_and(|k|k<8)||e.get(2).is_none()){
                return Err("invalid broadcast cue".into());
            }
            last=at;
        }
    }
    Ok(())
}
pub(super) fn scene(s:&Studio)->(usize,u32){
    let sample=s.sample() as u64;
    model::list(&s.score["air"]["cuts"]).iter().rev().find(|row|row[0].as_u64().unwrap()<=sample)
        .map_or((0,0),|e|(e[1].as_u64().unwrap() as usize,e[0].as_u64().unwrap() as u32))
}

pub(super) fn line(score:&Value,sample:u32)->[Option<usize>;16]{
    let mut keys=[None;16];
    for e in model::list(&score["air"]["notes"]){
        if e[0].as_u64().unwrap()>sample as u64{break;}
        keys[e[1].as_u64().unwrap() as usize]=e[2].as_u64().map(|n|n as usize);
    }
    keys
}
pub(super) fn write(s:&Studio,score:&mut Value,cut:Option<usize>,pad:Option<usize>,erase:Option<usize>)->Result<(),String>{
    if !active(score){return Err("open an onair score".into());}
    let sample=s.sample() as u32;
    let (key,event)=if let Some(view)=cut{
        ("cuts",json!([sample,view]))
    }else{
        // Never rewrite samples already heard. Latch a played note at the
        // next sixteenth. An erase affects only its column from now on.
        let mut step=s.time.step(s.frame);
        while step<s.time.beats*4&&s.time.sample(step as f64*0.25)<sample{step+=1;}
        if step>=s.time.beats*4{return Err("no remaining grid onset".into());}
        let column=erase.unwrap_or(step as usize%16);
        ("notes",json!([sample,column,pad]))
    };
    let list=score["air"][key].as_array_mut().ok_or("missing switcher list")?;
    let i=list.partition_point(|e|e[0].as_u64().unwrap()<=sample as u64);
    if list.len()>=1024{return Err("too many broadcast events".into());}
    list.insert(i,event);
    Ok(())
}

pub(super) fn state(s:&Studio)->Result<Value,String>{
    if !active(&s.score){return Err("open an onair score".into());}
    let (k,cut)=scene(s);
    Ok(json!({"revision":s.revision,"frame":s.frame,"sample":s.sample(),"playing":s.playing,
        "scene":SCENES[k],"cutSample":cut,"drop":s.time.sample(START),"step":s.time.step(s.frame)%16,
        "midi":NOTES,"slots":line(&s.score,s.sample() as u32),"air":s.score["air"],
        "steering":model::list(&s.score["steering"]),"ride":super::ride::telemetry(s),
        "return":"desk/air/window","input":"desk/air/input","stream":s.mix.stats()}))
}

// Render the sparse notes once when a new mix pass starts. Keep the
// sample-addressed impulses separate from the written response for reload.
pub(super) fn layer(score:&Value,time:&Timeline,k:usize)->Vec<[f32;2]>{
    if k!=3||!active(score)||model::list(&score["air"]["notes"]).is_empty(){return vec![];}
    let n=time.samples() as usize;
    let mut bus=vec![[0.;2];n];
    let mut keys=[None;16];
    let mut events=model::list(&score["air"]["notes"]).iter().peekable();
    for step in 0..time.beats*4{
        let at=time.sample(step as f64*0.25) as usize;
        if at>=n{break;}
        while let Some(e)=events.next_if(|e|e[0].as_u64().unwrap()<=at as u64){
            keys[e[1].as_u64().unwrap() as usize]=e[2].as_u64().map(|v|v as usize);
        }
        let Some(pad)=keys[step as usize%16]else{continue;};
        onair::play(&mut bus[at..],pad,step as usize);
    }
    bus
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn nested_studio_forwards_live_pad_actions_without_a_proxy(){
        let mut s=Studio::from_score(json!({"version":1,"bars":11,"bpm":174,"fps":30,
            "performance":{},"air":{"cuts":[[0,3]],"notes":[]},
            "stage":{"children":[{"id":"live","feed":"desk/air","beats":[0,44],"box":[0.,0.,1.,1.]}]}
        }),None,None,None,true).unwrap();
        s.feed("stage",false).unwrap();
        let data=s.controls(&json!({"feed":"stage","prefix":"studio/air/pad/2"})).unwrap();
        let pads=data["controls"].as_array().unwrap();
        assert_eq!(pads.len(),2);
        assert_eq!(pads[1]["id"],"studio/air/pad/2@1");
        assert!(pads[0]["rect"][1].as_f64().unwrap()<580.);
        assert!(pads[1]["rect"][1].as_f64().unwrap()>680.);
        s.command(&json!({"feed":"stage","revision":0,"id":"studio/air/pad/2"})).unwrap();
        assert_eq!(line(&s.score,0)[0],Some(2));
        s.command(&json!({"feed":"desk/air","revision":1,"id":"studio/air/erase/0"})).unwrap();
        assert_eq!(line(&s.score,0)[0],None);
        s.seek(211).unwrap();
        let right=s.controls(&json!({"feed":"stage","prefix":"studio/ride/right"})).unwrap();
        assert_eq!(right["total"],2);
        s.command(&json!({"feed":"stage","revision":2,"id":"studio/ride/right"})).unwrap();
        assert_eq!(s.score["steering"][0][1],2);
        assert!(s.proxy.is_none());
        s.print_transport(true);
        assert!(s.transport_running()&&!s.playing);
        s.print_transport(false);
        assert!(!s.transport_running());
    }
    #[test]
    fn direct_a_call_and_replay_expression_cues_in_the_programme(){
        let mut s=Studio::from_score(json!({"version":1,"bars":2,"bpm":120,"fps":30,
            "performance":{},"air":{"cuts":[],"notes":[]},"avatar":{"events":[]},
            "stage":{"children":[{"id":"live","feed":"desk/air","beats":[0,8],"box":[0.,0.,1.,1.]}]}
        }),None,None,None,true).unwrap();
        s.feed("stage",false).unwrap();
        let data=s.controls(&json!({"feed":"desk/avatar","prefix":"studio/avatar/"})).unwrap();
        assert_eq!(data["total"],22);
        let inputs=s.controls(&json!({"feed":"desk/avatar/tracking","prefix":"studio/avatar/track/"})).unwrap();
        assert_eq!(inputs["total"],9);
        for (i,(feed,id,v)) in [("stage","air/take/call",1.),("stage","avatar/camera/side",1.),
            ("stage","avatar/gesture/wave",1.),("desk/avatar","avatar/smile",0.97),
            ("desk/avatar","avatar/look-x",0.91)].into_iter().enumerate(){
            s.command(&json!({"feed":feed,"revision":i,"id":format!("studio/{id}"),"value":v})).unwrap();
        }
        s.seek(16).unwrap();
        let p=super::super::avatar::pose(&s);
        assert!(p.smile>0.95&&p.cam==2&&p.hand==1&&p.lift>0.9&&p.look[0]>0.8);
        assert_eq!(scene(&s).0,4);
        s.command(&json!({"feed":"stage","revision":5,"id":"studio/air/take/ride"})).unwrap();
        assert_eq!(scene(&s).0,1);
        s.seek(0).unwrap();
        assert_eq!(scene(&s).0,4);
        s.seek(16).unwrap();
        assert_eq!(super::super::avatar::pose(&s),p);
    }
    #[test]
    fn loop_is_causal_repeats_and_erases_at_an_absolute_sample(){
        let t=Timeline::new(30,174,11,&[]).unwrap();
        assert_eq!(t.samples(),728000);
        let at=t.sample(0.5);
        let s=json!({"air":{"cuts":[],"notes":[[at-1,2,3],[t.sample(7.),2,null]]}});
        validate(&s).unwrap();
        let data=layer(&s,&t,3);
        assert!(data[..at as usize].iter().all(|v|*v==[0.;2]));
        for b in [0.5,4.5]{let i=t.sample(b) as usize;assert!(data[i..i+512].iter().any(|a|a[0].abs()>0.03));}
        assert!(data[t.sample(8.5) as usize..].iter().all(|v|*v==[0.;2]));
        assert!(layer(&s,&t,0).is_empty());
        assert!(validate(&json!({"air":{"cuts":[[0,5]],"notes":[]}})).is_err());
    }
}
