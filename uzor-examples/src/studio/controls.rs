//! Typed widget bindings for the coordinator, accessibility and Uzor Dev.
//! On the visible surface coordinates belong to the host window. When a
//! feed is explicitly addressed they belong to the chosen local view.
use super::{Action, Op, Studio, Shot, WidgetKind, Sense, Rect, Value, json, CHANNELS, TRACKS, model};
use uzor::CursorIcon;
use uzor::testing::NullRenderContext;

pub(super) struct Control {
    pub kind:WidgetKind,
    pub cursor:CursorIcon,
    pub checked:Option<bool>,
    pub name:String,
    value:Value,
    input:&'static str,
}

impl Control {
    pub fn text(&self)->Option<String>{
        match &self.value {
            Value::Null=>None,
            Value::String(s)=>Some(s.clone()),
            value=>Some(value.to_string()),
        }
    }

    pub fn sense(&self)->Sense{
        match self.kind{
            WidgetKind::Slider=>Sense::CLICK_AND_DRAG,
            WidgetKind::Text=>Sense{ text:true,..Sense::CLICK },
            _=>Sense::CLICK|Sense::HOVER,
        }
    }
}

impl Studio {
    pub(super) fn scope(&self,p:&Value)->Result<Option<usize>,String>{
        match p.get("feed"){
            None=>Ok(None),
            Some(v)=>self.deck.resolve(v.as_str().ok_or("expected feed name")?).map(Some),
        }
    }

    pub(super) fn feed_hits(&self,k:usize)->Vec<(Action,Rect)>{
        self.feed_draw(&mut NullRenderContext,k).0
    }

    pub(super) fn describe(&self,a:Action,shot:&Shot,notes:&[i16;16],name:&str)->Control{
        use CursorIcon as C;
        use WidgetKind as K;
        use Action::*;
        use super::Tool;
        let frame=self.frame as usize;
        let win=self.deck.window(self);
        let mut label=name.trim_start_matches("studio/").split('@').next().unwrap_or("").replace('/'," ");
        let (kind,cursor,value,input)=match a{
            Sound(super::sound_desk::Knob::Seek)=>(K::Slider,C::ResizeHorizontal,json!(self.sample() as f64/self.length() as f64),"normalized 0..1"),
            Sound(k) if k.slider()=>(K::Slider,C::ResizeHorizontal,k.value(&self.score),"normalized 0..1"),
            Sound(k) if k.toggle()=>(K::Toggle,C::PointingHand,k.value(&self.score),"toggle | bool"),
            Sound(k)=>(K::Button,C::PointingHand,k.value(&self.score),"press"),
            Fader(i)|Knob(i)=>(K::Slider,C::ResizeVertical,json!(shot.trims[i]),"gain:0..2"),
            Seek=>(K::Slider,C::ResizeHorizontal,json!(frame),"frame"),
            Clip(i)=>(K::Slider,C::ResizeHorizontal,json!(self.score["film"]["clips"][i]["span"]),"select | clip patch"),
            Kit(k)=>(K::Button,C::PointingHand,json!(super::bank::label(&self.score,k)),"cycle | sample id | synth"),
            Range(tool)=>match tool{
                Tool::Wave(_)=>{
                    let [a,b]=self.edit.window(self);
                    (K::Slider,C::ResizeHorizontal,json!((self.sample() as f64-a as f64)/(b-a) as f64),"sample window:0..1")
                }
                Tool::Ripple=>(K::Toggle,C::PointingHand,json!(self.edit.ripple),"toggle | bool"),
                Tool::Zoom=>(K::Button,C::ZoomIn,json!(self.edit.zoom),"cycle | index:0..4"),
                Tool::Video(_)|Tool::Ruler=>(K::Slider,C::ResizeHorizontal,json!(win.position(self.frame)),"page:0..1"),
                Tool::Hide(k)=>(K::Toggle,C::PointingHand,json!(self.reel.as_ref().is_some_and(|r|r.hidden&(1<<k)!=0)),"toggle | bool"),
                Tool::Link=>(K::Toggle,C::PointingHand,json!(self.edit.linked),"toggle | bool"),
                Tool::Loop=>(K::Toggle,C::PointingHand,json!(self.edit.looping),"toggle | bool"),
                Tool::Move|Tool::Paste|Tool::Insert=>(K::Button,C::Move,json!(frame),"playhead | frame | {sample:n}"),
                Tool::Select=>(K::Button,C::PointingHand,Value::Null,"clip | {lane,span:[a,b)} | {lane,samples:[a,b)}"),
                _=>(K::Button,C::PointingHand,Value::Null,"press"),
            },
            Insert=>(K::Button,C::Copy,Value::Null,"duplicate | clip"),
            Panel(i)=>{
                let key=&model::objects(&self.score)[i]["id"];
                let pos=shot.panels.iter().find(|p|key==&p.0).map(|p|p.2);
                (K::Slider,C::Move,json!(pos),"[x,y,scale]")
            }
            Pad(k,i)|Cell(k,i)=>{
                label=format!("{} step {}",TRACKS[k],i+1);
                (K::Toggle,C::PointingHand,json!(shot.cells[k][i]),"cycle | velocity:0..2")
            }
            Play=>(K::Toggle,C::PointingHand,json!(self.playing),"toggle | bool"),
            Record=>(K::Toggle,C::PointingHand,json!(self.capture.active()),"toggle | bool"),
            Music=>(K::Button,C::PointingHand,self.score["music"].clone(),"next"),
            Wall=>(K::Button,C::PointingHand,json!(shot.wall),"next"),
            View(i)=>(K::Radio,C::PointingHand,json!(shot.view==model::VIEWS[i]),"select"),
            Workspace=>(K::Toggle,C::PointingHand,json!(self.editing),"toggle"),
            Deck(op)=>match op {
                Op::Desk=>(K::Button,C::PointingHand,json!(self.deck.focus.map(|i|self.deck.name(i))),"toggle | feed | off"),
                Op::Stage=>(K::Button,C::PointingHand,json!(self.deck.focus==Some(super::deck::ROOT)),"open"),
                Op::Avatar(k @ 32..=36)=>(K::Toggle,C::PointingHand,json!(super::avatar::value(self,k)>0.5),"toggle | 0 or 1"),
                Op::Avatar(29|30)=>(K::Button,C::PointingHand,json!(null),"update camera calibration"),
                Op::Avatar(k) if k<12||(22..=28).contains(&k)=>(K::Slider,C::ResizeVertical,json!(super::avatar::value(self,k)),"normalized:0..1"),
                Op::Avatar(k)=>(K::Radio,C::PointingHand,json!(super::avatar::value(self,k)>0.5),"direct performer or camera"),
                Op::Cut(k)=>(K::Radio,C::PointingHand,json!(super::air::scene(self).0==k),"take broadcast scene"),
                Op::Strike(k)=>(K::Button,C::PointingHand,json!(super::air::NOTES[k]),"record pitch on next grid step"),
                Op::Erase(k)=>(K::Button,C::PointingHand,json!(super::air::line(&self.score,self.sample() as u32)[k]),"clear loop column"),
                Op::Steer(k)=>(K::Radio,C::PointingHand,json!(super::ride::pose(self).mode==k),"steer from current sample"),
                Op::Zoom=>(K::Slider,C::ZoomIn,json!(self.deck.zoom),"cycle | index:0..3"),
                Op::Scrub|Op::Row(_)=>(K::Slider,C::ResizeHorizontal,json!(win.position(self.frame)),"page:0..1"),
                Op::Edge(k,end)=>{
                    let f=model::region(&self.score,&self.time,k)[end as usize];
                    let u=(f as f64-win.first as f64)/win.count as f64;
                    (K::Slider,C::ResizeHorizontal,json!(u),"page boundary:0..1")
                }
                Op::Region(k)=>(K::Button,C::PointingHand,json!(model::region(&self.score,&self.time,k)),"select | [first,end)"),
                Op::Mute(k)=>(K::Toggle,C::PointingHand,json!(self.score["mute"][CHANNELS[k]]==true),"toggle | bool"),
                Op::Solo(k)=>(K::Toggle,C::PointingHand,json!(self.score["solo"]==CHANNELS[k]),"toggle | bool"),
                Op::Rescore=>(K::Toggle,C::PointingHand,json!(self.score["rescore"]==true),"toggle | bool"),
                Op::Redrum=>(K::Toggle,C::PointingHand,json!(self.score["redrum"]==true),"toggle | bool"),
                Op::Engine(k)=>(K::Slider,C::ResizeVertical,json!(self.engine(k)),"multiplier:0.5..1.6"),
                Op::Map(k)=>(K::Button,C::PointingHand,json!(self.score["kit"][TRACKS[k]]),"map selection to voice"),
                Op::Slice(i)=>(K::Button,C::PointingHand,json!(self.score["review"]["samples"].get(i)),"select samples"),
                Op::SourceFrame(f)=>(K::Button,C::PointingHand,json!(f),"seek original frame"),
                Op::Moment(i)=>(K::Button,C::PointingHand,json!(self.score["review"]["events"].get(i)),"seek source event"),
                Op::Delivery(i)=>(K::Button,C::PointingHand,json!(self.score["delivery"][self.score["review"]["acoustics"]["tracks"][i]["voice"].as_str().unwrap_or("")]),"toggle | pitch, slope, swing, accent"),
                Op::Observer=>(K::Button,C::PointingHand,json!(self.deck.motion_view),"toggle subject and motion views"),
                Op::Listen(i)=>(K::Button,C::PointingHand,json!(self.score["monitorVoice"]==self.score["review"]["acoustics"]["tracks"][i]["voice"]),"toggle source voice"),
                Op::Shot(i)=>(K::Button,C::PointingHand,json!(self.score["film"]["clips"].get(i)),"select shot"),
                Op::Stem(i)=>(K::Button,C::PointingHand,json!(i==self.deck.channel),"choose stem"),
                Op::Cue(i,k)=>{
                    let row=&self.score["stage"]["children"][i];
                    let v=match k{0=>row["beats"].clone(),1=>row["feed"].clone(),
                        2=>row.get("fx").cloned().unwrap_or(json!("clean")),5=>json!(row["form"].is_object()),_=>row["beats"][0].clone()};
                    (K::Button,C::PointingHand,v,["jump","cycle | feed","cycle | clean, crush, glitch, ascii","earlier | beat","later | beat","toggle | bool | local form"][k])
                }
                Op::Scene(k)=>(K::Slider,C::ResizeHorizontal,json!(super::stagecraft::params(self)[k]),"normalized:0..1"),
                Op::Mark=>(K::Toggle,C::PointingHand,json!(super::stagecraft::marked(self)),"toggle keyframe"),
                Op::Sticker=>(K::Slider,C::Move,json!(super::stagecraft::placement(&self.score)),"drag | {position:[x,y,height]}"),
                Op::Point(i)=>(K::Radio,C::PointingHand,json!(super::direction::cursor(self)==i),"select anchor"),
                Op::Path=>(K::Button,C::PointingHand,json!(super::direction::points(self)),"reset | [[x,y,z,radius], ...]"),
                Op::Axis(k)=>(K::Slider,C::ResizeVertical,json!(super::direction::axis(self,k)),"normalized:0..1"),
                Op::Shape(i)=>(K::Radio,C::PointingHand,json!(super::direction::setting(self,0)==super::direction::OPTIONS[0][i]),"select"),
                Op::Form(k)=>(K::Button,C::PointingHand,json!(super::direction::setting(self,k)),"cycle | named option"),
                Op::Live(k)=>(K::Slider,C::ResizeVertical,json!(self.live_param(k)),"normalized:0..1"),
                Op::KitMode(k)=>(K::Radio,C::PointingHand,json!(self.live_kit()==k),"select"),
                Op::CompMode(k)=>(K::Radio,C::PointingHand,json!(self.live_comp()==k),"select"),
                Op::Seed=>(K::Button,C::PointingHand,self.score["composer"]["seed"].clone(),"next | seed:0..4294967295"),
                Op::Generate=>(K::Button,C::PointingHand,self.score["composer"].clone(),"reset | {seed?, tone?, drive?}"),
                Op::Pitch(0)=>(K::Button,C::Cell,json!(model::pitch(&self.score,self.time.step(self.frame) as usize).unwrap_or(0)),"rest / restore | MIDI:0..127"),
                Op::Dial(k)=>{
                    let v=match self.drag{Some((Deck(Op::Dial(j)),v)) if j==k=>v,_=>self.mix.knobs[frame][k]};
                    (K::Slider,C::ResizeVertical,json!(v),"normalized:0..1")
                }
                Op::Note(row,col)=>{
                    label=format!("MIDI {} step {}",model::NOTES[row],col+1);
                    (K::Toggle,C::Cell,json!(notes[col]==model::NOTES[row]),"toggle | bool")
                }
                Op::Voice(k)=>(K::Radio,C::PointingHand,json!(self.deck.voice==k),"select"),
                Op::Code(k)=>{
                    let expr=self.deck.editor.as_ref().filter(|v|v.0==k).map_or(&shot.pattern[k],|v|&v.1);
                    (K::Text,C::Text,json!(expr),"edit | rhythm string")
                }
                _=>(K::Button,C::PointingHand,Value::Null,"press"),
            },
            _=>(K::Button,C::PointingHand,Value::Null,"press"),
        };
        let checked=match a {
            Pad(..)|Cell(..)=>Some(value!=0),
            _=>value.as_bool(),
        };
        Control{kind,cursor,name:label,value,input,checked}
    }

    pub(super) fn controls(&self,p:&Value)->Result<Value,String>{
        let route=self.scope(p)?;
        let scoped=route.map(|k|self.feed_hits(k));
        let hits=scoped.as_deref().unwrap_or(&self.hits);
        let prefix=p.get("prefix").map(|v|v.as_str().ok_or("expected prefix")).transpose()?.unwrap_or("");
        let offset=p.get("offset").map(|n|n.as_u64().filter(|n|*n<=65536).ok_or("invalid offset")).transpose()?.unwrap_or(0) as usize;
        let shot=Shot::at(&self.score,&self.time,self.frame);
        let notes=model::notes(&self.score,&self.time,self.frame);
        let mut rows=vec![];
        let mut total=0usize;
        for ((a,r),id) in hits.iter().zip(self.target_ids(hits)){
            if !id.starts_with(prefix){continue;}
            total+=1;
            if total<=offset||rows.len()>=512{continue;}
            let c=self.describe(*a,&shot,&notes,&id);
            rows.push(json!({"id":id,"name":c.name,"role":format!("{:?}",c.kind),"value":c.value,
                "checked":c.checked,"input":c.input,"cursor":c.cursor.css_name(),
                "rect":[r.x,r.y,r.width,r.height]}));
        }
        Ok(json!({"revision":self.revision,"frame":self.frame,"sample":self.sample(),
            "space":if route.is_some(){"feed"}else{"window"},"feed":route.map(|k|self.deck.name(k)),
            "size":route.map(|k|self.deck.size(k)),"view":self.deck.focus.map(|k|self.deck.name(k)),
            "total":total,"offset":offset,"controls":rows,"stage":self.score["stage"],
            "timeline":self.edit.report(self),"sampler":self.inventory(),"hotkeys":self.hotkeys(),
            "feeds":self.deck.report(self)["feeds"]}))
    }
}
