//! Editable performance parameters shared by a score, the view tree and the mixer.
use super::{Action,Op,Studio,model,Value,json};

pub(super) const NAMES:[&str;10]=["tune","decay","color","drive","threshold","ratio","attack","release","orbit","energy"];
pub(super) const KITS:[&str;4]=["analog","hard","fm","original"];
pub(super) const COMPS:[&str;4]=["bypass","fet","optical","vca"];

fn mode(score:&Value,key:&str,names:&[&str],default:usize)->usize{
    names.iter().position(|name|score["live"][key]==*name).unwrap_or(default)
}

pub(super) fn validate(score:&Value)->Result<(),String>{
    let Some(settings)=score.get("live") else{return Ok(())};
    for (name,v) in settings.as_object().ok_or("expected live settings")?{
        match name.as_str(){
            "kit" if KITS.iter().any(|k|v==*k)=>(),
            "comp" if COMPS.iter().any(|k|v==*k)=>(),
            "base" if score["composer"].is_object()&&v.is_object()=>(),
            param if NAMES.contains(&param)=>{model::unit(v,1.)?;}
            _=>return Err(format!("invalid live parameter {name}")),
        }
    }
    Ok(())
}

#[derive(Clone,Copy,PartialEq)]
pub(super) struct Patch{
    pub kit:usize,pub comp:usize,pub p:[f32;10],pub seed:u32,
    pub tone:f32,pub drive:f32,pub pinned:bool,
}

impl Patch{
    pub fn read(score:&Value)->Self{
        let live=&score["live"];
        let recipe=&score["composer"];
        let base=&live["base"]["recipe"];
        let ratio=|k:&str|recipe[k].as_f64().zip(base[k].as_f64()).map_or(1.,|(a,b)|(a/b) as f32);
        let seed=recipe["seed"].as_u64().unwrap_or(808) as u32;
        let delta=seed^base["seed"].as_u64().unwrap_or(seed as u64) as u32;
        let spice=if delta==0{1.}else{0.87+0.26*delta.wrapping_mul(2654435761) as f32/u32::MAX as f32};
        Self{kit:mode(score,"kit",&KITS,3),comp:mode(score,"comp",&COMPS,0),
            p:NAMES.map(|k|live[k].as_f64().unwrap_or(0.5) as f32),
            tone:ratio("tone")*spice,drive:ratio("drive"),seed,pinned:base.is_object()}
    }
}

impl Studio{
    pub(super) fn live_param(&self,k:usize)->f64{
        if let Some((Action::Deck(Op::Live(i)),v))=self.drag{
            if i==k{return v;}
        }
        self.score["live"][NAMES[k]].as_f64().unwrap_or(0.5)
    }
    pub(super) fn live_kit(&self)->usize{mode(&self.score,"kit",&KITS,3)}
    pub(super) fn live_comp(&self)->usize{mode(&self.score,"comp",&COMPS,0)}
    pub(super) fn live_reduction(&self)->f32{self.mix.reduction[self.frame as usize]}
    pub(super) fn live_state(&self)->Value{
        let values=NAMES.iter().enumerate().map(|(i,name)|(name.to_string(),json!(self.live_param(i))))
            .collect::<serde_json::Map<_,_>>();
        let shot=model::Shot::at(&self.score,&self.time,self.frame);
        json!({"tracks":model::TRACKS,"cells":shot.cells,"pattern":shot.pattern,
            "step":self.time.step(self.frame)%16,"loopSamples":self.cycle_bounds(),
            "kit":KITS[self.live_kit()],"comp":COMPS[self.live_comp()],"params":values,
            "reductionDb":self.live_reduction(),"kitOptions":KITS,"compOptions":COMPS,
            "stream":self.mix.stats(),"frame":self.frame,"sample":self.sample(),"playing":self.playing,
            "revision":self.revision,"sourcePinned":self.score["live"]["base"].is_object()})
    }

    // Pointer moves preview the very same parameter range. Only release
    // writes a revision, so recording never gets one edit per mouse move.
    pub(super) fn monitor_drag(&mut self,a:Action,v:f64){
        if !self.playing{return;}
        let mut next=self.score.clone();
        let k=match a{
            Action::Deck(Op::Live(i)) if i<8=>{
                next["live"][NAMES[i]]=json!(v);
                if i<4{
                    next["redrum"]=json!(false);
                    if self.live_kit()==3{next["live"]["kit"]=json!(KITS[0]);}
                }
                i<4
            }
            Action::Deck(Op::Engine(i))=>{
                self.mix.pin(&mut next,&self.score);
                next["composer"][super::composer::PARAMS[i]]=json!(v);
                false
            }
            Action::Deck(Op::Dial(i))=>{
                model::write(&mut next,&self.time,self.frame,"control",Some(model::PARAMS[i]),json!(v));
                false
            }
            Action::Fader(i)|Action::Knob(i)=>{
                model::write(&mut next,&self.time,self.frame,"fader",Some(model::CHANNELS[i]),json!(v));
                false
            }
            _=>return,
        };
        let notes=matches!(a,Action::Deck(Op::Dial(0..=2)))||k&&self.live_kit()==3;
        self.mix.update(&next,&self.time,self.frame,k,notes,self.cycle_bounds());
    }
    pub(super) fn cycle_bounds(&self)->Option<(u32,u32)>{
        self.edit.pick.filter(|_|self.edit.looping).map(|p|{
            let [a,b]=p.samples(self.time.hop());(a,b.min(self.length()))
        })
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn page()->Studio{
        Studio::from_score(json!({"version":1,"bars":3,"bpm":120,"fps":30,
            "live":{"kit":"analog"},"performance":{"program":{
                "kick":"every(4)|accent(4)","hat":"every(4,2)","bell":"mask(................)"}}}),
                None,None,None,true).unwrap()
    }
    fn edit(s:&mut Studio,feed:&str,id:&str,value:Value)->Result<Value,String>{
        s.command(&json!({"revision":s.revision,"id":format!("studio/{id}"),"feed":feed,"value":value}))
    }
    #[test]
    fn live_editions_have_a_complete_grid_and_resolvable_scene(){
        for data in [include_str!("presets/live/prism-64.json"),include_str!("presets/live/deep-50.json"),
            include_str!("presets/live/ion-54.json")]{
            let score:Value=serde_json::from_str(data).unwrap();
            let t=model::clock(&score).unwrap();
            assert_eq!(t.frames,720);
            let rows=&score["live"]["base"]["rows"];
            assert_eq!(rows.as_array().unwrap().len(),model::source_clock(&score).unwrap().beats as usize*4);
            super::super::deck::Deck::load(&score).unwrap();
            assert!(Patch::read(&score).pinned);
        }
    }

    #[test]
    fn live_edit_keeps_transport_and_renders_the_next_block_before_the_tail(){
        let mut s=page();
        let feed="desk/live/drums";
        s.feed(feed,false).unwrap();
        s.playing=true;
        s.started=Some((730,0));
        let before=s.mix.wave(0,4800);
        let far=s.mix.wave(96000,98400);
        let initial=s.mix.stats();
        edit(&mut s,feed,"scene/pad/kick/0",json!(0)).unwrap();
        let m=s.mix.stats();
        assert_eq!(s.started,Some((730,0)));
        assert!(s.playing);
        assert_ne!(before,s.mix.wave(0,4800));
        assert_eq!(far,s.mix.wave(96000,98400));
        assert_eq!(m["passes"],initial["passes"]);
        assert_eq!(m["synthesizedHits"],initial["synthesizedHits"]);
        assert!(m["lastEditSamples"][1].as_u64().unwrap()<12000);
        assert!(m["drumSamplesChanged"].as_u64().unwrap()<s.length() as u64);
        edit(&mut s,feed,"live/tune",json!(0.72)).unwrap();
        let rev=s.revision;
        assert!(edit(&mut s,feed,"live/tune",json!(1.01)).is_err());
        assert_eq!(s.revision,rev);
        edit(&mut s,"desk/live/dynamics","live/comp/fet",Value::Null).unwrap();
        edit(&mut s,"desk/live/dynamics","live/threshold",json!(0.14)).unwrap();
        assert_eq!(s.started,Some((730,0)));
        s.mix.advance(&s.score,&s.time,1,None);
        assert!(s.mix.reduction.iter().any(|&db|db>0.2));
        let live=s.mix.wave(0,12800);
        edit(&mut s,feed,"play",json!(false)).unwrap();
        assert!(!s.playing);
        assert_eq!(live,s.mix.wave(0,12800));
        let reload=Studio::from_score(s.score.clone(),None,None,None,true).unwrap();
        assert_eq!(s.mix.wave(0,s.length() as usize),reload.mix.wave(0,s.length() as usize));
    }
    #[test]
    fn every_visual_leaf_exposes_live_controls_and_shares_the_score(){
        let mut s=page();
        for i in 31..40{
            let feed=super::super::deck::NAMES[i];
            let h=s.feed_hits(i);
            assert!(!h.is_empty(),"{feed}");
            let k=h.iter().find_map(|(a,_)|if let Action::Deck(Op::Live(j))=a{Some(*j)}else{None});
            if let Some(k)=k{
                edit(&mut s,feed,&format!("live/{}",NAMES[k]),json!(0.3)).unwrap();
                assert_eq!(s.live_param(k),0.3);
            }
        }
        let a=s.mix.wave(0,9000);
        edit(&mut s,"desk/live/drums","live/kit/fm",Value::Null).unwrap();
        assert_ne!(a,s.mix.wave(0,9000));
        edit(&mut s,"desk/live/drums","live/kit/analog",Value::Null).unwrap();
        assert_eq!(a,s.mix.wave(0,9000));
    }
}
