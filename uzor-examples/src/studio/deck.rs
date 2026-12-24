//! An addressed tree of native, interactive views. A render feed selects
//! a node in that tree, independent of the window and playback device.
use super::{Action, Studio, Shot, Value, json, model, err, CHANNELS, TRACKS};
use crate::surface::Surface;
use uzor::{Rect,render::RenderContext,ui::widgets::universal::performance::{Mount,FrameWindow}};
use super::frame_output;
use uzor_framework::offscreen;
#[path="motion.rs"]
mod motion;

pub(super) type Canvas<'a>=Surface<'a,Action,Vec<String>>;
pub(super) const NAMES:[&str;72]=["desk","desk/cut","desk/cut/monitor","desk/cut/tools",
    "desk/cut/strip","desk/cut/tracks","desk/rack","desk/rack/synth","desk/rack/roll","desk/rack/pads","desk/rack/bank","desk/timeline",
    "desk/gallery","desk/gallery/field","desk/gallery/steps","desk/gallery/mix","desk/gallery/tone","desk/gallery/glyph",
    "desk/sample","desk/kit","desk/gallery/field/art","desk/gallery/glyph/art",
    "desk/art/chrome","desk/art/laser","desk/art/orbit","desk/art/terrain","desk/art/steps","desk/analysis",
    "desk/composer","desk/art/road","desk/art/tach",
    "desk/live/drums","desk/live/code","desk/live/dynamics","desk/art/scan",
    "desk/art/pixel","desk/art/facets","desk/art/shaded","desk/art/chrome3d","desk/art/morph",
    "desk/story/signal","desk/story/echo","desk/atelier/pads","desk/atelier/synth",
    "desk/story/tide","desk/form","desk/director",
    "desk/venue/blue","desk/venue/dust","desk/venue/spring","desk/venue/cinder","desk/venue/nod","desk/venue/glass","desk/camera","desk/studies","desk/media",
    "desk/ride","desk/ride/profile","desk/ride/chase","desk/ride/nose","desk/ride/print","desk/ride/clean","desk/air","desk/air/window","desk/air/input","desk/avatar","desk/call",
    "desk/avatar/scene","desk/avatar/pair","desk/avatar/tracking","desk/avatar/performance","desk/sound"];
pub(super) const SIZES:[(u32,u32);72]=[(1404,720),(864,720),(544,306),(308,306),(864,138),
    (864,252),(528,720),(528,228),(528,214),(528,254),(528,528),(1404,720),
    (1404,720),(788,408),(788,300),(604,420),(604,288),(788,408),
    (1404,720),(522,248),(788,408),(788,408),
    (810,810),(1440,810),(810,810),(810,810),(1440,810),(1404,720),
    (1404,720),(1440,810),(810,810),
    (1404,720),(1404,720),(1404,720),(1404,720),
    (1440,810),(1440,810),(1440,810),(1440,810),(1440,810),
    (1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1440,810),
    (1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1404,720),
    (1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1440,810),
    (1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1440,810),(1440,810)];
pub(super) const ROOT:usize=NAMES.len();

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) enum Op{
    Avatar(usize), Cut(usize), Strike(usize), Erase(usize),
    Steer(usize), Slice(usize), Shot(usize), Moment(usize), SourceFrame(usize), Observer, Listen(usize), Delivery(usize), Stem(usize), Map(usize),
    Desk, Stage, Focus(usize), Zoom, Scrub, Row(usize), Dial(usize), Note(usize,usize),
    Code(usize), Run(usize), Mute(usize), Solo(usize), Region(usize), In, Out, Whole,
    Shift(i8), Step(usize), Voice(usize), Page(i8), Edge(usize,bool),
    Rescore, Redrum, Pitch(i8), Revert,
    Engine(usize), Seed, Generate,
    Live(usize), KitMode(usize), CompMode(usize),
    Cue(usize,usize), Form(usize), Shape(usize), Path, Point(usize), Axis(usize), Scene(usize), Mark, Sticker,
}
impl Op{
    pub fn name(self)->String{
        match self{
            Self::Avatar(i)=>format!("avatar/{}",super::avatar::KEYS[i]),
            Self::Cut(i)=>format!("air/take/{}",super::air::SCENES[i]),
            Self::Strike(i)=>format!("air/pad/{i}"),
            Self::Erase(i)=>format!("air/erase/{i}"),
            Self::Steer(i)=>format!("ride/{}",super::ride::NAMES[i]),
            Self::Map(i)=>format!("media/map/{}",TRACKS[i]),
            Self::Slice(i)=>format!("media/slice/{i}"),
            Self::Shot(i)=>format!("media/shot/{i}"),
            Self::Moment(i)=>format!("media/event/{i}"),
            Self::SourceFrame(i)=>format!("media/source/{i}"),
            Self::Delivery(i)=>format!("media/delivery/{i}"),
            Self::Observer=>"media/observer".into(),
            Self::Listen(i)=>format!("media/listen/{i}"),
            Self::Stem(i)=>format!("media/stem/{}",CHANNELS[i]),
            Self::Focus(i)=>format!("focus/{}",NAMES[i]),
            Self::Row(k)=>format!("lane/{}",CHANNELS[k]),
            Self::Dial(k)=>format!("dial/{}",model::PARAMS[k]),
            Self::Note(k,i)=>format!("note/{}/{i}",model::NOTES[k]),
            Self::Code(k)=>format!("program/{}",TRACKS[k]),
            Self::Run(k)=>format!("run/{}",TRACKS[k]),
            Self::Mute(k)=>format!("mute/{}",CHANNELS[k]),
            Self::Solo(k)=>format!("solo/{}",CHANNELS[k]),
            Self::Region(k)=>format!("region/{}",CHANNELS[k]),
            Self::Shift(i)=>format!("shift/{i}"),
            Self::Step(i)=>format!("step/{i}"),
            Self::Pitch(0)=>"pitch".into(),
            Self::Pitch(i)=>format!("pitch/{i}"),
            Self::Revert=>"pitch/reset".into(),
            Self::Engine(k)=>format!("composer/{}",super::composer::PARAMS[k]),
            Self::Seed=>"composer/seed".into(),
            Self::Generate=>"composer/apply".into(),
            Self::Cue(i,k)=>format!("director/{}/{i}",super::direction::EDITS[k]),
            Self::Shape(i)=>format!("form/select/{}",super::direction::OPTIONS[0][i]),
            Self::Path=>"form/path".to_string(),
            Self::Point(i)=>format!("form/point/{i}"),
            Self::Axis(k)=>format!("form/axis/{}",super::direction::AXES[k]),
            Self::Scene(k)=>format!("scene/{}",super::stagecraft::NAMES[k]),
            Self::Mark=>"scene/mark".into(),
            Self::Sticker=>"overlay".into(),
            Self::Form(k)=>format!("form/{}",super::direction::FIELDS[k]),
            Self::Live(i)=>format!("live/{}",super::live::NAMES[i]),
            Self::KitMode(i)=>format!("live/kit/{}",super::live::KITS[i]),
            Self::CompMode(i)=>format!("live/comp/{}",super::live::COMPS[i]),
            Self::Voice(i)=>format!("voice/{}",TRACKS[i]),
            Self::Page(n)=>format!("page/{n}"),
            Self::Edge(i,b)=>format!("edge/{}/{}",CHANNELS[i],if b{"end"}else{"start"}),
            _=>format!("{self:?}").to_lowercase(),
        }
    }
}

struct Node{
    path:String,
    slot:[f64;4],
    cue:motion::Cue,
    widget:Option<usize>,
    children:Vec<usize>,
    pulse:Option<usize>,
    depth:f64,
}

#[derive(Default)]
pub(super) struct Deck {
    pub focus:Option<usize>,
    pub output:Option<usize>,
    pub zoom:usize,
    pub channel:usize,
    pub motion_view:bool,
    pub voice:usize,
    pub point:usize,
    pub editor:Option<(usize,String,bool)>,
    nodes:Vec<Node>,
    pub origin:(f64,f64,f64),
    live:Option<Live>,
    live_error:Option<String>,
}

impl Deck{
    pub fn load(score:&Value)->Result<Self,String>{
        let mut d=Self::default();
        if let Some(set)=score.get("desk"){
            if !set.is_object(){return Err("desk expects a settings map".into());}
            let index=|k:&str,n:usize|set.get(k).map(|v|v.as_u64().filter(|i|*i<n as u64)
                .map(|i|i as usize).ok_or("invalid desk setting")).unwrap_or(Ok(0));
            d.zoom=index("zoom",4)?;
            d.channel=index("channel",5)?;
            d.voice=index("voice",4)?;
            // Opening an editor view must not redirect the film encoder.
            if let Some(start)=set.get("start"){
                d.focus=Some(NAMES.iter().position(|name|start==*name).ok_or("invalid start view")?);
            }
        }
        if let Some(tree)=score.get("stage"){d.parse(tree,"stage".into(),0)?;}
        Ok(d)
    }
    fn parse(&mut self,v:&Value,path:String,depth:usize)->Result<usize,String>{
        if self.nodes.len()>=64||depth>8||self.nodes.iter().any(|n|n.path==path){return Err("invalid stage tree".into());}
        let slot=if depth==0{[0.,0.,1.,1.]}else{
            serde_json::from_value::<[f64;4]>(v["box"].clone()).map_err(|_|"expected normalized stage box")?
        };
        let [x,y,w,h]=slot;
        if x<0.||y<0.||w<0.01||h<0.01||x+w>1.00001||y+h>1.00001{return Err("stage slot out of bounds".into());}
        let widget=v.get("feed").map(|id|NAMES.iter().position(|k|id==*k).ok_or("unknown child feed")).transpose()?;
        let pulse=v.get("pulse").map(|id|CHANNELS.iter().position(|k|id==*k).ok_or("unknown pulse source")).transpose()?;
        let amount=v.get("depth").map(|d|model::unit(d,0.5)).transpose()?.unwrap_or(0.08);
        let cue=motion::Cue::load(v,depth)?;
        let title=cue.card.is_some();
        if title&&widget.is_some(){return Err("choose a card or feed".into());}
        let id=self.nodes.len()+ROOT;
        self.nodes.push(Node{path:path.clone(),slot,cue,widget,children:vec![],pulse,depth:amount});
        if let Some(children)=v.get("children"){
            if widget.is_some()||title{return Err("choose a leaf or group".into());}
            for child in children.as_array().filter(|a|!a.is_empty()).ok_or("empty group")?{
                let name=child["id"].as_str().filter(|s|!s.is_empty()&&s.len()<=40&&s.bytes().all(|c|
                    c.is_ascii_alphanumeric()||c==b'_'||c==b'-')).ok_or("invalid child name")?;
                let child=self.parse(child,format!("{path}/{name}"),depth+1)?;
                self.nodes[id-ROOT].children.push(child);
            }
        }else if widget.is_none()&&!title{return Err("expected stage children, card or feed".into());}
        Ok(id)
    }
    pub fn resolve(&self,name:&str)->Result<usize,String>{
        NAMES.iter().position(|n|*n==name).or_else(||
            self.nodes.iter().position(|n|n.path==name).map(|i|i+ROOT)).ok_or_else(||"unknown feed".into())
    }
    pub fn name(&self,k:usize)->&str{
        if k<ROOT{NAMES[k]}else{&self.nodes[k-ROOT].path}
    }
    /// Resolve existing connections by path before replacing the stage.
    /// A client consuming raw frames must never see a silent resize.
    pub fn replace_stage(&mut self,score:&Value)->Result<(),String>{
        super::direction::validate(score)?;
        let next=Self::load(score)?;
        let remap=|old:usize|next.resolve(self.name(old));
        let focus=self.focus.map(remap).transpose()?;
        let output=self.output.map(remap).transpose()?;
        if let Some(live)=&self.live{
            let id=remap(live.route)?;
            if self.size(live.route)!=next.size(id){return Err("live output size must stay fixed".into());}
            self.live.as_mut().unwrap().route=id;
        }
        self.nodes=next.nodes;
        self.focus=focus;
        self.output=output;
        Ok(())
    }
    pub fn size(&self,k:usize)->(u32,u32){
        if k<ROOT{SIZES[k]}else{self.nodes[k-ROOT].widget.map_or((1440,810),|i|SIZES[i])}
    }
    pub fn window(&self,s:&Studio)->FrameWindow{
        FrameWindow::page(s.time.frames,s.frame,[s.time.frames,s.time.fps*4,s.time.fps,8][self.zoom])
    }
    pub fn report(&self,s:&Studio)->Value{
        let win=self.window(s);
        let feeds=(0..ROOT+self.nodes.len()).map(|i|(self.name(i),self.size(i))).collect::<std::collections::BTreeMap<_,_>>();
        let mut active=Vec::new();
        if !self.nodes.is_empty(){self.active(s,ROOT,&mut active);}
        json!({"view":self.focus.map(|i|self.name(i)),"output":self.output.map(|i|self.name(i)),
            "activeStage":active,"liveError":self.live_error,
            "rescore":s.score["rescore"]==true,"redrum":s.score["redrum"]==true,
            "feeds":feeds,"window":[win.first,win.count],"zoom":self.zoom,"channel":CHANNELS[self.channel],
            "instrument":s.mix.knobs[s.frame as usize],"voice":TRACKS[self.voice],
            "sequence":model::notes(&s.score,&s.time,s.frame),
            "mute":s.score["mute"],"solo":s.score["solo"],"regions":s.score["regions"]})
    }
    fn active<'a>(&'a self,s:&Studio,id:usize,out:&mut Vec<&'a str>){
        let n=&self.nodes[id-ROOT];
        if n.cue.placement(s,n.slot).is_none(){return;}
        out.push(&n.path);
        for &i in &n.children{self.active(s,i,out);}
    }
}

pub(super) fn mount(d:&mut Canvas<'_>,s:&Studio,shot:&Shot,slot:Rect,id:usize){
    let (w,h)=s.deck.size(id);
    let m=Mount::fit(slot,w as f64,h as f64);
    if m.scale<=0. {return;}
    let (x,y,z)=(d.x,d.y,d.scale);
    d.c.save();
    d.c.translate(m.bounds.x,m.bounds.y);
    d.c.scale(m.scale,m.scale);
    d.x+=m.bounds.x*z;d.y+=m.bounds.y*z;d.scale*=m.scale;
    draw(d,s,shot,id);
    d.c.restore();
    d.x=x;d.y=y;d.scale=z;
}

fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot,id:usize){
    if id<ROOT{super::instruments::draw(d,s,shot,id);return;}
    let node=&s.deck.nodes[id-ROOT];
    if node.cue.placement(s,node.slot).is_none(){return;}
    if let Some(effect)=node.cue.effect{
        motion::filtered(d,s,shot,id,effect);
    }else{
        layer(d,s,shot,id);
    }
    if id==ROOT{super::stagecraft::overlay(d,s);}
}

fn layer(d:&mut Canvas<'_>,s:&Studio,shot:&Shot,id:usize){
    let node=&s.deck.nodes[id-ROOT];
    if let Some(color)=node.cue.paper.as_deref(){
        let (w,h)=s.deck.size(id);
        d.rect(color,0.,0.,w as f64,h as f64,0.);
    }
    if let Some(card)=&node.cue.card{card.paint(d,s);return;}
    if let Some(i)=node.widget{super::instruments::draw(d,s,shot,i);return;}
    for &index in &node.children{
        let child=&s.deck.nodes[index-ROOT];
        let Some([x,y,w,h])=child.cue.placement(s,child.slot) else{continue};
        let scale=child.pulse.map_or(1.,|k|1.-child.depth*(1.-s.mix.levels[s.frame as usize][k] as f64));
        let slot=Rect::new((x+w*(1.-scale)/2.)*1440.,(y+h*(1.-scale)/2.)*810.,w*scale*1440.,h*scale*810.);
        mount(d,s,shot,slot,index);
    }
}

struct Live{
    route:usize,
    last:Option<(u32,u32,Option<super::arrange::Range>)>,
    sender:std::sync::mpsc::SyncSender<Vec<u8>>,
}

impl Studio {
    /// Select a separately addressable programme output. Interactive
    /// navigation can subsequently change the monitor without rewiring it.
    pub fn feed(&mut self,name:&str,live:bool)->Result<(),String>{
        let route=self.deck.resolve(name)?;
        self.deck.focus=Some(route);
        self.deck.output=Some(route);
        if live{
            use std::io::Write;
            let (sender,receiver)=std::sync::mpsc::sync_channel::<Vec<u8>>(1);
            std::thread::Builder::new().name("studio-feed".into()).spawn(move||{
                let mut out=std::io::stdout().lock();
                while let Ok(bytes)=receiver.recv(){
                    if out.write_all(&bytes).and_then(|_|out.flush()).is_err(){break;}
                }
            }).map_err(err)?;
            self.deck.live_error=None;
            self.deck.live=Some(Live{route,last:None,sender});
        }
        Ok(())
    }
    pub(super) fn broadcast(&mut self){
        let Some(live)=&self.deck.live else{return;};
        let stamp=(self.revision,self.frame,self.edit.drag.map(|g|g.preview));
        if live.last==Some(stamp){return;}
        let id=live.route;
        let (w,h)=self.deck.size(id);
        let frame=match frame_output::draw(w,h,|c|{self.feed_draw(c,id);}){
            Ok(frame)=>frame,
            Err(reason)=>{
                self.deck.live_error=Some(reason);
                self.deck.live=None;
                return;
            }
        };
        let live=self.deck.live.as_mut().unwrap();
        match live.sender.try_send(offscreen::straight_rgba(&frame)){
            Ok(())=>live.last=Some(stamp),
            Err(std::sync::mpsc::TrySendError::Disconnected(_))=>{
                self.deck.live_error=Some("live feed disconnected".into());
                self.deck.live=None;
            }
            Err(_)=>{}
        }
    }
    pub(super) fn feed_draw(&self,c:&mut dyn RenderContext,id:usize)->(Vec<(Action,Rect)>,Vec<String>){
        let (w,h)=self.deck.size(id);
        c.set_fill_color("#0b0d12");
        c.fill_rect(0.,0.,w as f64,h as f64);
        let mut d=Surface{c,scale:1.,x:0.,y:0.,hits:vec![],hot:None,geometry:None};
        let shot=Shot::at(&self.score,&self.time,self.frame);
        draw(&mut d,self,&shot,id);
        (d.hits,d.geometry.unwrap_or_default())
    }
    /// Lossless scheduled stream. The reader chooses its clock and backpressure.
    pub fn pipe(&mut self,start:u32,count:u32)->Result<(),String>{
        use std::io::Write;
        let id=self.deck.output.ok_or("pipe requires --feed")?;
        let end=start.checked_add(count).filter(|v|count>0&&*v<=self.time.frames).ok_or("invalid frame range")?;
        let (w,h)=self.deck.size(id);
        let mut out=std::io::stdout().lock();
        for f in start..end{
            self.seek(f)?;
            let mut frame=frame_output::draw(w,h,|c|{self.feed_draw(c,id);})?;
            offscreen::unpremultiply(frame.pixels_mut());
            out.write_all(frame.pixels()).map_err(err)?;
        }
        out.flush().map_err(err)
    }
}

impl Studio {
    /// One accelerator list drives Framework input, discovery and remote replay.
    pub(super) fn shortcuts(&self)->Vec<(uzor::input::keyboard::KeyboardShortcut,Action,bool)>{
        use uzor::input::{KeyCode::*,ModifierKeys,keyboard::KeyboardShortcut};
        use super::Tool;
        let command=|k,shift|KeyboardShortcut::new(ModifierKeys{ctrl:true,shift,..Default::default()},k);
        let plain=KeyboardShortcut::key;
        let range=|tool|Action::Range(self.edit.mapped(tool));
        let sample=self.deck.focus==Some(18);
        let mut keys=vec![
            (command(X,false),range(Tool::Cut),false),(command(C,false),range(Tool::Copy),false),
            (command(V,false),range(Tool::Paste),false),(command(X,true),Action::Range(Tool::RippleCut),false),
            (command(V,true),Action::Range(Tool::Insert),false),
            (command(Z,false),range(Tool::Undo),false),(command(Z,true),range(Tool::Redo),false),
            (command(Y,false),range(Tool::Redo),false),(plain(Space),Action::Play,false),
            (plain(ArrowLeft),if sample{range(Tool::Left)}else{Action::Prev},true),
            (plain(ArrowRight),if sample{range(Tool::Right)}else{Action::Next},true),
            (plain(End),range(Tool::End),false),(plain(Home),Action::Deck(Op::Page(0)),false),
            (plain(R),range(Tool::Ripple),false),(plain(T),Action::Deck(Op::Focus(11)),false),
            (plain(W),Action::Deck(Op::Focus(18)),false),(plain(G),Action::Deck(Op::Focus(12)),false),
            (plain(A),Action::Deck(Op::Focus(27)),false),
            (plain(C),Action::Deck(Op::Focus(28)),false),
            (plain(B),Action::Deck(Op::Focus(31)),false),(plain(K),Action::Deck(Op::Focus(32)),false),
            (plain(M),Action::Deck(Op::Focus(33)),false),(plain(F),Action::Deck(Op::Focus(34)),false),
            (plain(J),Action::Deck(Op::Focus(39)),false),
            (plain(Q),Action::Deck(Op::Focus(53)),false),
            (plain(I),Action::Deck(Op::Focus(46)),false),(plain(O),Action::Deck(Op::Focus(45)),false),
            (plain(U),Action::Deck(Op::Focus(42)),false),(plain(Y),Action::Deck(Op::Focus(43)),false),
            (plain(H),Action::Deck(Op::Form(1)),false),(plain(V),Action::Deck(Op::Form(0)),false),
            (plain(P),Action::Deck(Op::Focus(match self.deck.focus{Some(i @ 35..=37)=>i+1,_=>35})),false),
        ];
        if super::air::active(&self.score)&&!sample{
            for (i,key) in [F1,F2,F3,F4,F5].into_iter().enumerate(){keys.push((plain(key),Action::Deck(Op::Cut(i)),false));}
        }
        if super::ride::active(&self.score)&&!sample{
            for (i,key) in [Z,S,X,E].into_iter().enumerate(){keys.push((plain(key),Action::Deck(Op::Steer(i)),false));}
        }
        if self.score.get("review").is_some(){keys.push((plain(N),Action::Deck(Op::Focus(55)),false));}
        if self.edit.pick.is_some(){
            keys.extend([(plain(Escape),range(Tool::Clear),false),(plain(Delete),range(Tool::Delete),false),
                (KeyboardShortcut::shift(Delete),range(Tool::RippleDelete),false),
                (plain(L),range(Tool::Loop),false),(plain(D),range(Tool::Repeat),false)]);
        }else if self.deck.focus.is_some(){keys.push((plain(Escape),Action::Deck(Op::Desk),false));}
        if sample{
            keys.extend([(plain(Enter),range(Tool::One),false),(plain(PageUp),range(Tool::Prev),true),
                (plain(PageDown),range(Tool::Next),true),(plain(Z),range(Tool::Zoom),false)]);
        }
        keys
    }
    pub(super) fn hotkeys(&self)->Value{
        if self.deck.editor.is_some(){return json!([]);}
        Value::Array(self.shortcuts().into_iter().map(|(key,a,repeat)|json!({
            "key":key.format(),"id":a.id(&self.score),"repeat":repeat
        })).collect())
    }

    pub(super) fn keyboard(&mut self,key:&uzor_framework::KeyInput)->bool{
        use uzor::input::KeyCode::*;
        if key.state==uzor_framework::KeyState::Up||key.mods.alt||self.edit.drag.is_some()||self.drag.is_some()||self.moving.is_some(){return false;}
        if self.deck.editor.is_some()&&(key.mods.ctrl||key.mods.meta){return false;}
        if let Some((k,text,replace))=&mut self.deck.editor{
            let k=*k;
            match key.code {
                Escape=>self.deck.editor=None,
                Enter=>{
                    let txt=Value::String(text.clone());
                    let res=self.edit_action(Action::Deck(Op::Code(k)),None,None,None,Some(&txt));
                    if let Err(why)=res{self.status=why;}
                }
                Backspace=>{if *replace{text.clear();}else{text.pop();}*replace=false;}
                _=>if let Some(chars)=&key.text{
                    if chars.is_ascii()&&!chars.chars().any(char::is_control){
                        if *replace{text.clear();*replace=false;}
                        if text.len()+chars.len()<=96{text.push_str(chars);}
                    }
                },
            }
            return true;
        }
        let Some((_,action,_))=self.shortcuts().into_iter().find(|(k,_,repeat)|key.invokes(k,*repeat)) else{return false;};
        if let Err(why)=self.commit(action,None,None,None){self.status=why;}
        true
    }
}
