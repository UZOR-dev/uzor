//! Frame-based non-destructive edits. A move rotates an interval through
//! its neighbours. Paste and repeat replace only their destination span.
//! Picture fragments keep the original interpolation clock. Audio spans
//! point to the source before lane gain, muting and the master bus.
use super::{Action, CHANNELS, Op, Studio, Value, json, Rect};
use std::collections::BTreeSet;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Lane{Audio(usize),Video(u8),Picture,All}
impl Lane{
    pub fn name(self)->String{
        match self{
            Self::Audio(k)=>CHANNELS[k].into(),Self::Video(k)=>format!("v{}",k+1),
            Self::Picture=>"picture".into(),Self::All=>"all".into(),
        }
    }
    fn parse(name:&str)->Result<Self,String>{
        if let Some(i)=CHANNELS.iter().position(|k|*k==name){return Ok(Self::Audio(i));}
        match name{
            "picture"=>Ok(Self::Picture),"all"=>Ok(Self::All),
            _=>(0..8).find(|i|name==format!("v{}",i+1)).map(Self::Video).ok_or("unknown lane".into())
        }
    }
    pub fn includes(self,lane:Lane)->bool{
        self==Self::All||self==lane||self==Self::Picture&&matches!(lane,Self::Video(_))
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct Range{pub lane:Lane,pub a:u32,pub b:u32}
impl Range{
    pub fn len(self)->u32{self.b-self.a}
    pub fn json(self)->Value{json!({"lane":self.lane.name(),"span":[self.a,self.b]})}
    fn parse(v:&Value,total:u32)->Result<Self,String>{
        let lane=Lane::parse(v["lane"].as_str().ok_or("expected lane")?)?;
        let [a,b]=serde_json::from_value(v["span"].clone()).map_err(|_|"expected [first,end)")?;
        if a>=b||b>total{return Err("range outside timeline".into());}
        Ok(Self{lane,a,b})
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Tool{
    Select, Clear, Cut, Copy, Paste, Delete, Repeat, Move, Loop, Undo, Redo, Link, Sample,
    Video(u8), Hide(u8), Ruler,
}
impl Tool{
    pub fn name(self)->String{
        match self{
            Self::Video(n)=>format!("range/v{}",n+1),
            Self::Hide(n)=>format!("range/hide/v{}",n+1),
            _=>format!("range/{self:?}").to_lowercase(),
        }
    }
    pub fn from_id(id:&str)->Option<Self>{
        use Tool::*;
        [Select,Clear,Cut,Copy,Paste,Delete,Repeat,Move,Loop,Undo,Redo,Link,Sample]
            .into_iter().chain((0..8).map(Hide)).find(|x|id==format!("studio/{}",x.name()))
    }
}

#[derive(Clone)]
struct Snapshot{
    clips:Value, audio:Value, hidden:Value, pick:Option<Range>, frame:u32, selected:usize,
}
impl Snapshot{
    fn read(s:&Studio)->Self{
        Self{clips:s.score["film"]["clips"].clone(),audio:s.score["audioEdits"].clone(),
            hidden:s.score["hiddenLayers"].clone(),pick:s.edit.pick,frame:s.frame,selected:s.reel.as_ref().map_or(0,|r|r.selected)}
    }
    fn restore(&self,next:&mut Value){
        if !self.clips.is_null(){next["film"]["clips"]=self.clips.clone();}
        for (key,v) in [("audioEdits",&self.audio),("hiddenLayers",&self.hidden)]{
            if v.is_null(){next.as_object_mut().unwrap().remove(key);}else{next[key]=v.clone();}
        }
    }
}

/// Each triple is [output start, output end, source start]. Missing
/// intervals are intentional rests. A missing lane is an identity map.
pub(super) fn segments(audio:&Value,k:usize,total:u32)->Vec<[u32;3]>{
    if let Some(rows)=audio[CHANNELS[k]].as_array(){
        rows.iter().map(|v|[0,1,2].map(|i|v[i].as_u64().unwrap() as u32)).collect()
    }else{vec![[0,total,0]]}
}
pub(super) fn validate(v:&Value,total:u32)->Result<(),String>{
    if let Some(audio)=v.get("audioEdits"){
        for (name,items) in audio.as_object().ok_or("invalid audio edits")?{
            if !CHANNELS.contains(&name.as_str()){return Err("unknown audio lane".into());}
            let mut last=0;
            for row in items.as_array().filter(|a|a.len()<=1024).ok_or("invalid audio span list")?{
                let [a,b,src]=serde_json::from_value::<[u32;3]>(row.clone()).map_err(|_|"expected audio span")?;
                if a<last||a>=b||b>total||src>total-(b-a){return Err("invalid or overlapping audio spans".into());}
                last=b;
            }
        }
    }
    if let Some(bits)=v.get("hiddenLayers"){bits.as_u64().filter(|n|*n<=255).ok_or("invalid layer mask")?;}
    Ok(())
}

#[derive(Clone,Copy)]
struct Piece<'a>{source:&'a Snapshot,a:u32,b:u32,at:u32}
impl Piece<'_>{
    fn intersect(self,start:u32,end:u32)->Option<(u32,u32,u32)>{
        let l=self.a.max(start);
        let r=self.b.min(end);
        if r<=l{return None;}
        Some((self.at+(l-self.a),self.at+(r-self.a),l-start))
    }
}

fn splice(next:&mut Value,base:&Snapshot,lane:Lane,total:u32,parts:&[Piece<'_>])->Result<(),String>{
    for k in 0..CHANNELS.len(){
        if !lane.includes(Lane::Audio(k)){continue;}
        let mut out:Vec<[u32;3]>=vec![];
        for part in parts{
            for [start,end,source] in segments(&part.source.audio,k,total){
                if let Some((l,r,delta))=part.intersect(start,end){
                    let src=source+delta;
                    if let Some(prev)=out.last_mut(){
                        if prev[1]==l&&prev[2]+prev[1]-prev[0]==src{prev[1]=r;continue;}
                    }
                    out.push([l,r,src]);
                }
            }
        }
        next["audioEdits"][CHANNELS[k]]=json!(out);
    }
    if matches!(lane,Lane::Audio(_)){return Ok(());}
    let affected=|c:&Value|lane.includes(Lane::Video(c["track"].as_u64().unwrap() as u8));
    let clips=base.clips.as_array().ok_or("no picture layers")?;
    let mut out:Vec<Value>=clips.iter().filter(|c|!affected(c)).cloned().collect();
    let mut ids:BTreeSet<_>=out.iter().map(|c|c["id"].as_str().unwrap().to_string()).collect();
    let reserved:BTreeSet<_>=clips.iter().map(|c|c["id"].as_str().unwrap()).collect();
    let mut serial=0;
    for part in parts{
        for c in part.source.clips.as_array().ok_or("missing source layer")?.iter().filter(|c|affected(c)){
            let [a,b]=[0,1].map(|i|c["span"][i].as_u64().unwrap() as u32);
            let Some((l,r,delta))=part.intersect(a,b) else{continue};
            let mut copy=c.clone();
            copy["span"]=json!([l,r]);
            if r-l!=b-a{
                let offset=c["slice"][0].as_u64().unwrap_or(0);
                let length=c["slice"][1].as_u64().unwrap_or((b-a) as u64);
                copy["slice"]=json!([offset+delta as u64,length]);
            }
            if !ids.insert(c["id"].as_str().unwrap().to_owned()){
                loop{
                    serial+=1;
                    let id=format!("edit_{serial}");
                    if !reserved.contains(id.as_str())&&ids.insert(id.clone()){copy["id"]=json!(id);break;}
                }
            }
            out.push(copy);
            if out.len()>256{return Err("picture edit exceeds 256 clips".into());}
        }
    }
    if out.is_empty(){return Err("keep one picture or title in the project".into());}
    next["film"]["clips"]=Value::Array(out);
    Ok(())
}

#[derive(Default)]
pub(super) struct Edits{
    pub pick:Option<Range>,
    pub linked:bool,
    pub looping:bool,
    pub drag:Option<Gesture>,
    compact:bool,
    clipboard:Option<Snapshot>,
    undo:Vec<Snapshot>,
    redo:Vec<Snapshot>,
}

pub(super) struct Change{
    pub pick:Option<Range>,pub frame:Option<u32>,pub selected:Option<usize>,pub looping:bool,
    pub linked:bool,history:Option<Tool>,clipboard:Option<Snapshot>,
}
impl Edits{
    pub fn copied(&self)->Option<Range>{self.clipboard.as_ref().and_then(|v|v.pick)}
    pub fn report(&self,score:&Value)->Value{
        json!({"selection":self.pick.map(Range::json),"clipboard":self.clipboard.as_ref().and_then(|v|v.pick).map(Range::json),
            "loop":self.looping,"linked":self.linked,"undo":self.undo.len(),"redo":self.redo.len(),
            "hidden":score["hiddenLayers"].as_u64().unwrap_or(0),"audio":score["audioEdits"],"channels":CHANNELS,
            "preview":self.drag.map(|g|g.preview.json()),
            "layers":score["film"]["clips"].as_array().map(|clips|clips.iter().map(|c|json!({
                "id":c["id"],"lane":format!("v{}",c["track"].as_u64().unwrap_or(0)+1),
                "source":c["source"],"span":c["span"],"slice":c["slice"],"range":c["range"]
            })).collect::<Vec<_>>()),
            "commands":["studio/range/select","studio/range/clear","studio/range/cut","studio/range/copy",
                "studio/range/paste","studio/range/delete","studio/range/move","studio/range/repeat",
                "studio/range/loop","studio/range/undo","studio/range/redo","studio/range/link","studio/range/sample"]})
    }
    pub fn available(&self,t:Tool)->bool{
        use Tool::*;
        match t{
            Cut|Copy|Delete|Move|Loop|Repeat=>self.pick.is_some(),
            Clear=>self.compact,
            Paste=>self.clipboard.is_some(),Undo=>!self.undo.is_empty(),Redo=>!self.redo.is_empty(),
            Sample=>self.pick.is_some_and(|p|matches!(p.lane,Lane::Audio(_)|Lane::All)),
            _=>true,
        }
    }
    pub fn plan(&self,s:&Studio,next:&mut Value,t:Tool,v:Option<&Value>)->Result<Change,String>{
        use Tool::*;
        let total=s.time.frames;
        let mut change=Change{pick:self.pick,frame:None,selected:None,linked:self.linked,looping:false,history:None,clipboard:None};
        let number=||v.map(|p|p.as_u64().filter(|n|*n<total as u64).map(|n|n as u32).ok_or("invalid destination")).unwrap_or(Ok(s.frame));
        let flag=|old:bool|v.map(|p|p.as_bool().ok_or("expected boolean")).unwrap_or(Ok(!old));
        match t{
            Select=>{
                let pick=if let Some(spec)=v{Range::parse(spec,total)?}else{
                    let r=s.reel.as_ref().ok_or("expected range")?;
                    let clip=&r.film.clips[r.selected];
                    Range{lane:Lane::Video(clip.track),a:clip.span[0],b:clip.span[1]}
                };
                if s.reel.is_none()&&!matches!(pick.lane,Lane::Audio(_)){return Err("no video".into());}
                change.pick=Some(pick);
                change.frame=Some(pick.a);
            }
            Clear=>change.pick=None,
            Link=>{
                change.linked=flag(self.linked)?;
                if let Some(p)=&mut change.pick{
                    if matches!(p.lane,Lane::Picture|Lane::All){
                        p.lane=if change.linked{Lane::All}else{Lane::Picture};
                    }
                }
            }
            Sample=>{
                if !s.can_save(){return Err("sample export requires --library".into());}
                if !self.available(Sample){return Err("select audio or a linked range".into());}
                if let Some(Lane::Audio(k))=self.pick.map(|p|p.lane){
                    let name=CHANNELS[k];
                    if next["mute"][name]==true||next["solo"].as_str().is_some_and(|id|id!=name){
                        return Err("unmute this track before exporting a sample".into());
                    }
                }
            }
            Loop=>{
                let p=self.pick.ok_or("select a range first")?;
                change.looping=flag(self.looping)?;
                if change.looping{change.frame=Some(p.a);}
            }
            Copy=>{self.pick.ok_or("select a range first")?;change.clipboard=Some(Snapshot::read(s));}
            Undo|Redo=>{
                let snap=if t==Undo{self.undo.last()}else{self.redo.last()}.ok_or("no edit in history")?;
                snap.restore(next);
                change.pick=snap.pick;change.frame=Some(snap.frame);change.selected=Some(snap.selected);
                change.history=Some(t);
            }
            Hide(k)=>{
                if s.reel.is_none(){return Err("no video".into());}
                let mask=next["hiddenLayers"].as_u64().unwrap_or(0);
                let bit=1u64<<k;
                next["hiddenLayers"]=json!(if flag(mask&bit!=0)?{mask|bit}else{mask&!bit});
                change.history=Some(t);
            }
            Ruler|Video(_)=>return Err("expected a timeline position".into()),
            Cut|Delete|Move|Paste|Repeat=>{
                let base=Snapshot::read(s);
                let material=if t==Paste{self.clipboard.as_ref().ok_or("copy or cut a range first")?}else{&base};
                let range=material.pick.ok_or("select a range first")?;
                let Range{a,b,lane}=range;
                let len=range.len();
                let dst=match t{Paste|Move=>number()?,Repeat=>b,_=>a};
                if dst>total-len{return Err("range would cross the end of the project".into());}
                let piece=|a,b,at|Piece{source:&base,a,b,at};
                let relocated=Piece{source:material,a,b,at:dst};
                let parts=match t{
                    Move if dst<a=>vec![piece(0,dst,0),relocated,piece(dst,a,dst+len),piece(b,total,b)],
                    Move if dst>a=>vec![piece(0,a,0),piece(b,dst+len,a),relocated,piece(dst+len,total,dst+len)],
                    Move=>return Err("already at this position".into()),
                    Cut|Delete=>vec![piece(0,a,0),piece(b,total,b)],
                    _=>vec![piece(0,dst,0),relocated,piece(dst+len,total,dst+len)],
                };
                splice(next,&base,lane,total,&parts)?;
                if t==Cut{change.clipboard=Some(base);}
                change.frame=Some(dst);
                change.pick=if matches!(t,Cut|Delete){None}else{Some(Range{lane,a:dst,b:dst+len})};
                change.history=Some(t);
            }
        }
        Ok(change)
    }

    pub fn apply(&mut self,change:Change){
        self.compact=change.pick.is_some()||change.history==Some(Tool::Cut);
        self.pick=change.pick;self.looping=change.looping;self.linked=change.linked;
        if let Some(data)=change.clipboard{self.clipboard=Some(data);}
    }
    pub fn remember(s:&mut Studio,change:Option<&Change>){
        let now=Snapshot::read(s);
        let history=&mut s.edit;
        match change.and_then(|c|c.history){
            Some(Tool::Undo)=>{history.undo.pop();history.redo.push(now);}
            Some(Tool::Redo)=>{history.redo.pop();history.undo.push(now);}
            _=>{
                history.redo.clear();
                if history.undo.len()>=32{history.undo.remove(0);}
                history.undo.push(now);
            }
        }
    }
}

#[derive(Clone,Copy,Debug,PartialEq)]
enum Drag{Select,Left,Right,Move}

#[derive(Clone,Copy,Debug)]
pub(super) struct Gesture{
    mode:Drag,x:f64,origin:f64,per_pixel:f64,original:Range,
    pub preview:Range,
}

impl Gesture{
    pub fn moving(&self)->bool{self.mode==Drag::Move}

    /// Interpret a gesture relative to the original page. Panning, zoom and
    /// translated or rescaled mounts must not change its time coordinates.
    pub fn begin(s:&Studio,a:Action,r:Rect,x:f64)->Option<Self>{
        let win=s.deck.window(s);
        let mut first=win.first;
        let mut end=first+win.count;
        let lane=match a{
            Action::Deck(Op::Row(k))=>Lane::Audio(k),
            Action::Deck(Op::Scrub) if s.reel.is_some()=>if s.edit.linked{Lane::All}else{Lane::Picture},
            Action::Range(Tool::Video(n))=>{
                if s.deck.focus.is_none(){first=0;end=s.time.frames;}
                Lane::Video(n)
            }
            Action::Clip(i)=>{
                let clip=s.reel.as_ref()?.film.clips.get(i)?;
                if s.deck.focus.is_none(){first=0;end=s.time.frames;}
                first=first.max(clip.span[0]);
                end=end.min(clip.span[1]);
                Lane::Video(clip.track)
            }
            _=>return None,
        };
        if end<=first||r.width<=0.{return None;}
        let per_pixel=(end-first) as f64/r.width;
        let (mode,original)=s.edit.pick.filter(|p|p.lane==lane).and_then(|p|{
            let px=|f:u32|r.x+(f as f64-first as f64)/per_pixel;
            let grip=((px(p.b)-px(p.a))/4.).min(7.);
            if (x-px(p.a)).abs()<=grip{Some((Drag::Left,p))}
            else if (x-px(p.b)).abs()<=grip{Some((Drag::Right,p))}
            else if x>=px(p.a)&&x<px(p.b){Some((Drag::Move,p))}
            else{None}
        }).unwrap_or((Drag::Select,Range{lane,a:first,b:end}));
        let origin=(first as f64+(x-r.x)*per_pixel).clamp(first as f64,end as f64);
        Some(Self{mode,x,origin,per_pixel,original,preview:original})
    }
    pub fn update(&mut self,x:f64,total:u32){
        let diff=((x-self.x)*self.per_pixel).round() as i64;
        let shift=|f:u32|(f as i64+diff).clamp(0,total as i64) as u32;
        let Range{a,b,lane}=self.original;
        let (a,b)=match self.mode{
            Drag::Select=>{
                let p=self.origin.round() as u32;
                let q=(self.origin+(x-self.x)*self.per_pixel).round().clamp(0.,total as f64) as u32;
                let l=p.min(q).min(total-1);
                (l,p.max(q).max(l+1))
            }
            Drag::Left=>(shift(a).min(b-1),b),
            Drag::Right=>(a,shift(b).max(a+1)),
            Drag::Move=>{let l=shift(a).min(total-(b-a));(l,l+(b-a))}
        };
        self.preview=Range{lane,a,b};
    }
    pub fn command(self)->(Tool,Value){
        if self.moving(){(Tool::Move,json!(self.preview.a))}else{(Tool::Select,self.preview.json())}
    }
}
