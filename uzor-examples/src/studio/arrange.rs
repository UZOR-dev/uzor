//! Timeline edits use sample coordinates internally. The picture projection
//! requires integral frame boundaries and preserves the source key clock.
use super::{Action, CHANNELS, Op, Studio, Value, json, Rect, Timeline, model};
use std::collections::BTreeSet;
use uzor_framework::production::splice::{self,Edit,Piece};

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
pub(super) struct Range{pub lane:Lane,pub a:u32,pub b:u32,pub fine:bool}
impl Range{
    pub fn len(self)->u32{self.b-self.a}
    pub fn samples(self,hop:u32)->[u32;2]{
        if self.fine{[self.a,self.b]}else{[self.a*hop,self.b*hop]}
    }
    pub fn json(self)->Value{
        if self.fine{json!({"lane":self.lane.name(),"samples":[self.a,self.b]})}
        else{json!({"lane":self.lane.name(),"span":[self.a,self.b]})}
    }
    fn parse(v:&Value,s:&Studio)->Result<Self,String>{
        let lane=Lane::parse(v["lane"].as_str().ok_or("expected lane")?)?;
        let fine=v.get("samples").is_some();
        if fine&&(!matches!(lane,Lane::Audio(_))||v.get("span").is_some()){
            return Err("select one audio lane for sample edits".into());
        }
        let [a,b]=serde_json::from_value(v[if fine{"samples"}else{"span"}].clone()).map_err(|_|"expected [first,end)")?;
        let limit=if fine{s.length()}else{s.time.frames};
        if a>=b||b>limit{return Err("range outside timeline".into());}
        Ok(Self{lane,a,b,fine})
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Tool{
    Select, Clear, Cut, Copy, Paste, Delete, Repeat, Move, Loop, Undo, Redo, Link, Sample,
    Ripple, RippleCut, RippleDelete, Insert, Duplicate, End, Seek, Zoom, Prev, Next, Left, Right,
    One, InLess, InMore, OutLess, OutMore, Wave(usize), Video(u8), Hide(u8), Ruler,
}
impl Tool{
    pub fn name(self)->String{
        match self{
            Self::Video(n)=>format!("range/v{}",n+1),
            Self::Hide(n)=>format!("range/hide/v{}",n+1),
            Self::Wave(k)=>format!("range/wave/{}",CHANNELS[k]),
            Self::RippleCut=>"range/ripple-cut".into(),Self::RippleDelete=>"range/ripple-delete".into(),
            _=>format!("range/{self:?}").to_lowercase(),
        }
    }
    fn commands()->impl Iterator<Item=Self>{
        use Tool::*;
        [Select,Clear,Cut,Copy,Paste,Delete,Repeat,Move,Loop,Undo,Redo,Link,Sample,
            Ripple,RippleCut,RippleDelete,Insert,Duplicate,End,Seek,Zoom,Prev,Next,Left,Right,
            One,InLess,InMore,OutLess,OutMore].into_iter().chain((0..8).map(Hide))
    }
    pub fn from_id(id:&str)->Option<Self>{
        Self::commands().find(|x|id==format!("studio/{}",x.name()))
    }
}

const KEYS:[&str;7]=["audioEdits","sampleEdits","hiddenLayers","durationSamples","laneSamples","regions","kit"];
#[derive(Clone)]
struct Snapshot{
    clips:Value, fields:Value, pick:Option<Range>, cursor:u32, selected:usize, total:u32,
}
impl Snapshot{
    fn read(s:&Studio)->Self{
        let mut fields=json!({});
        for key in KEYS{
            if let Some(value)=s.score.get(key){fields[key]=value.clone();}
        }
        Self{clips:s.score["film"]["clips"].clone(),fields,pick:s.edit.pick,cursor:s.sample() as u32,
            selected:s.reel.as_ref().map_or(0,|r|r.selected),total:s.length()}
    }
    fn restore(&self,next:&mut Value){
        if !self.clips.is_null(){next["film"]["clips"]=self.clips.clone();}
        for key in KEYS{
            if let Some(v)=self.fields.get(key){next[key]=v.clone();}else{next.as_object_mut().unwrap().remove(key);}
        }
    }
}

pub(super) fn duration(score:&Value,t:&Timeline)->u32{
    score["durationSamples"].as_u64().map_or_else(||t.samples(),|n|n as u32)
}
fn spans(v:&Value,k:usize,hop:u32,source:u32)->Vec<[u32;3]>{
    let key=CHANNELS[k];
    for (field,scale) in [("sampleEdits",1),("audioEdits",hop)]{
        if let Some(rows)=v[field][key].as_array(){
            return rows.iter().map(|row|[0,1,2].map(|i|row[i].as_u64().unwrap() as u32*scale)).collect();
        }
    }
    vec![[0,source.min(v["durationSamples"].as_u64().unwrap_or(source as u64) as u32),0]]
}
pub(super) fn sample_segments(score:&Value,k:usize,t:&Timeline)->Vec<[u32;3]>{
    let source=model::source_clock(score).map_or_else(|_|t.samples(),|src|src.samples());
    spans(score,k,t.hop(),source)
}
pub(super) fn validate(v:&Value,source:&Timeline,t:&Timeline)->Result<(),String>{
    let length=duration(v,t);
    for (field,scale) in [("sampleEdits",1),("audioEdits",t.hop())]{
        let Some(audio)=v.get(field) else{continue};
        for (name,items) in audio.as_object().ok_or("invalid audio edits")?{
            if !CHANNELS.contains(&name.as_str()){return Err("unknown audio lane".into());}
            if field=="audioEdits"&&v["sampleEdits"].get(name).is_some(){return Err("conflicting audio units".into());}
            let mut last=0;
            for row in items.as_array().filter(|a|a.len()<=4096).ok_or("invalid audio span list")?{
                let [a,b,src]=serde_json::from_value::<[u32;3]>(row.clone()).map_err(|_|"expected audio span")?;
                if a<last||a>=b||b>length/scale||src.checked_add(b-a).is_none_or(|n|n>source.samples()/scale){
                    return Err("invalid or overlapping audio spans".into());
                }
                last=b;
            }
        }
    }
    if let Some(lengths)=v.get("laneSamples"){
        for (name,n) in lengths.as_object().ok_or("invalid lane clock")?{
            let lane=Lane::parse(name)?;
            let n=n.as_u64().filter(|n|*n<=length as u64).ok_or("lane end beyond project")?;
            if !matches!(lane,Lane::Audio(_))&&(!matches!(lane,Lane::Video(_))||n%t.hop() as u64!=0){
                return Err("expected a frame-aligned video lane".into());
            }
        }
    }
    if let Some(bits)=v.get("hiddenLayers"){bits.as_u64().filter(|n|*n<=255).ok_or("invalid layer mask")?;}
    Ok(())
}

fn write_spans(next:&mut Value,k:usize,mut out:Vec<[u32;3]>,hop:u32,fine:bool){
    let sample=fine||out.iter().flatten().any(|n|n%hop!=0);
    if !sample{for n in out.iter_mut().flatten(){*n/=hop;}}
    let (to,from)=if sample{("sampleEdits","audioEdits")}else{("audioEdits","sampleEdits")};
    if let Some(old)=next.get_mut(from).and_then(Value::as_object_mut){old.remove(CHANNELS[k]);}
    next[to][CHANNELS[k]]=json!(out);
}

fn splice(next:&mut Value,base:&Snapshot,clip:&Snapshot,pick:Range,parts:&[Piece],src:&Timeline)->Result<(),String>{
    let lane=pick.lane;
    let hop=src.hop();
    for k in 0..CHANNELS.len(){
        if !lane.includes(Lane::Audio(k)){continue;}
        let mut out:Vec<[u32;3]>=vec![];
        for part in parts{
            let source=if part.external{clip}else{base};
            for [start,end,source] in spans(&source.fields,k,hop,src.samples()){
                if let Some((l,r,delta))=part.intersect(start,end){
                    let src=source+delta;
                    if let Some(prev)=out.last_mut(){
                        if prev[1]==l&&prev[2]+(prev[1]-prev[0])==src{prev[1]=r;continue;}
                    }
                    out.push([l,r,src]);
                }
            }
        }
        write_spans(next,k,out,hop,pick.fine||base.fields["sampleEdits"].get(CHANNELS[k]).is_some());
    }
    if matches!(lane,Lane::Audio(_)){return Ok(());}
    let affected=|c:&Value|lane.includes(Lane::Video(c["track"].as_u64().unwrap() as u8));
    let clips=base.clips.as_array().ok_or("no picture layers")?;
    let mut out:Vec<Value>=clips.iter().filter(|c|!affected(c)).cloned().collect();
    let mut ids:BTreeSet<_>=out.iter().map(|c|c["id"].as_str().unwrap().to_string()).collect();
    let reserved:BTreeSet<_>=clips.iter().map(|c|c["id"].as_str().unwrap()).collect();
    let mut serial=0;
    for part in parts{
        let origin=if part.external{clip}else{base};
        for c in origin.clips.as_array().ok_or("missing source layer")?.iter().filter(|c|affected(c)){
            let [a,b]=[0,1].map(|i|c["span"][i].as_u64().unwrap() as u32);
            let Some((l,r,delta))=part.intersect(a*hop,b*hop) else{continue};
            if [l,r,delta].iter().any(|x|x%hop!=0){return Err("video requires whole frames".into());}
            let (l,r,delta)=(l/hop,r/hop,delta/hop);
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

/// Every lane retains its own right edge. Shortening one layer must never
/// truncate an unrelated one. The longest surviving lane sets the output.
fn resize(s:&Studio,next:&mut Value,edit:Edit,pick:Range,bounds:[u32;2],dst:u32)->Result<(),String>{
    let total=s.length();
    let mut ends=json!({});
    let hop=s.time.hop();
    let mut longest=0;
    for lane in (0..CHANNELS.len()).map(Lane::Audio).chain((0..8).map(Lane::Video)){
        let name=lane.name();
        let fallback=match lane{
            Lane::Video(k)=>{
                let Some(r)=&s.reel else{continue};
                if !r.film.clips.iter().any(|c|c.track==k)&&s.score["laneSamples"].get(&name).is_none(){
                    continue;
                }
                total/hop*hop
            }
            _=>total,
        };
        let mut end=s.score["laneSamples"][&name].as_u64().unwrap_or(fallback as u64) as u32;
        if pick.lane.includes(lane){end=splice::extent(edit,end,bounds,dst)?;}
        if let Lane::Video(k)=lane{
            for c in model::list(&next["film"]["clips"]){
                if c["track"]==k{end=end.max(c["span"][1].as_u64().unwrap() as u32*hop);}
            }
        }
        ends[&name]=json!(end);
        longest=longest.max(end);
    }
    if longest==0{return Err("keep some material on the timeline".into());}
    if longest!=total||ends.as_object().unwrap().values().any(|v|*v!=total)||s.score.get("laneSamples").is_some(){
        next["durationSamples"]=json!(longest);
        next["laneSamples"]=ends;
    }
    if let Some(regions)=next.get_mut("regions").and_then(Value::as_object_mut){
        let frames=longest.div_ceil(hop);
        regions.retain(|_,pair|{
            if pair[0].as_u64().unwrap()>=frames as u64{return false;}
            if pair[1].as_u64().unwrap()>frames as u64{pair[1]=json!(frames);}
            true
        });
    }
    Ok(())
}

pub(super) const WINDOWS:[u32;5]=[48000,4800,480,64,16];

#[derive(Default)]
pub(super) struct Edits{
    pub pick:Option<Range>,
    pub ripple:bool,pub zoom:usize,
    pub linked:bool,
    pub looping:bool,
    pub drag:Option<Gesture>,
    compact:bool,
    clipboard:Option<Snapshot>,
    undo:Vec<Snapshot>,
    redo:Vec<Snapshot>,
}

pub(super) struct Change{
    pub pick:Option<Range>,pub cursor:Option<u32>,pub ripple:bool,pub zoom:usize,pub selected:Option<usize>,pub looping:bool,
    pub linked:bool,history:Option<Tool>,clipboard:Option<Snapshot>,
}
impl Edits{
    pub fn copied(&self)->Option<Range>{self.clipboard.as_ref().and_then(|v|v.pick)}

    pub fn window(&self,s:&Studio)->[u32;2]{
        let total=s.length();
        let width=WINDOWS[self.zoom].min(total);
        let x=(s.sample() as u32).min(total-1);
        let a=(x/width*width).min(total-width);
        [a,a+width]
    }
    pub fn report(&self,s:&Studio)->Value{
        let score=&s.score;
        json!({"selection":self.pick.map(Range::json),"clipboard":self.copied().map(Range::json),
            "loop":self.looping,"linked":self.linked,"undo":self.undo.len(),"redo":self.redo.len(),
            "ripple":self.ripple,"zoom":self.zoom,"windowSamples":self.window(s),"durationSamples":s.length(),
            "laneSamples":score["laneSamples"],"sampleEdits":score["sampleEdits"],
            "hidden":score["hiddenLayers"].as_u64().unwrap_or(0),"audio":score["audioEdits"],"channels":CHANNELS,
            "preview":self.drag.map(|g|g.preview.json()),
            "layers":score["film"]["clips"].as_array().map(|clips|clips.iter().map(|c|json!({
                "id":c["id"],"lane":format!("v{}",c["track"].as_u64().unwrap_or(0)+1),
                "source":c["source"],"span":c["span"],"slice":c["slice"],"range":c["range"]
            })).collect::<Vec<_>>()),
            "commands":Tool::commands().map(|t|format!("studio/{}",t.name())).collect::<Vec<_>>()})
    }
    pub fn available(&self,t:Tool)->bool{
        use Tool::*;
        match t{
            Cut|Copy|Delete|Move|Loop|Repeat|RippleCut|RippleDelete|Duplicate=>self.pick.is_some(),
            InLess|InMore|OutLess|OutMore=>self.pick.is_some_and(|p|matches!(p.lane,Lane::Audio(_))),
            Clear=>self.compact,
            Paste|Insert=>self.clipboard.is_some(),Undo=>!self.undo.is_empty(),Redo=>!self.redo.is_empty(),
            Sample=>self.pick.is_some_and(|p|matches!(p.lane,Lane::Audio(_)|Lane::All)),
            _=>true,
        }
    }
    pub fn mapped(&self,tool:Tool)->Tool{
        use Tool::*;
        if !self.ripple{return tool;}
        match tool{Cut=>RippleCut,Delete=>RippleDelete,Paste=>Insert,Repeat=>Duplicate,_=>tool}
    }
    pub fn plan(&self,s:&Studio,next:&mut Value,t:Tool,v:Option<&Value>)->Result<Change,String>{
        use Tool::*;
        let total=s.length();
        let hop=s.time.hop();
        let pos=s.sample() as u32;
        let mut change=Change{pick:self.pick,cursor:None,selected:None,linked:self.linked,looping:false,
            ripple:self.ripple,zoom:self.zoom,history:None,clipboard:None};
        let destination=|lane:Lane|->Result<u32,String>{
            let at=match v{
                Some(p) if p.is_object()=>p["sample"].as_u64().filter(|n|*n<=total as u64).ok_or("expected sample position")? as u32,
                Some(p)=>p.as_u64().filter(|n|*n<=s.time.frames as u64).map(|n|(n as u32*hop).min(total)).ok_or("invalid frame destination")?,
                None=>pos,
            };
            if !matches!(lane,Lane::Audio(_))&&at%hop!=0{return Err("place video at a whole frame".into());}
            Ok(at)
        };
        let flag=|old:bool|v.map(|p|p.as_bool().ok_or("expected boolean")).unwrap_or(Ok(!old));
        match t{
            Ripple=>change.ripple=flag(self.ripple)?,
            Seek=>change.cursor=Some(v.and_then(Value::as_u64).filter(|n|*n<=total as u64).ok_or("invalid sample")? as u32),
            End=>change.cursor=Some(total),
            Zoom=>change.zoom=if let Some(v)=v{
                v.as_u64().filter(|n|*n<WINDOWS.len() as u64).ok_or("invalid sample zoom")? as usize
            }else{(self.zoom+1)%WINDOWS.len()},
            Prev|Next|Left|Right=>{
                let n=if matches!(t,Left|Right){1}else{WINDOWS[self.zoom]};
                change.cursor=Some(if matches!(t,Prev|Left){pos.saturating_sub(n)}else{(pos+n).min(total)});
            }
            One=>{
                let a=pos.min(total-1);
                change.pick=Some(Range{a,b:a+1,lane:Lane::Audio(s.deck.channel),fine:true});
                change.cursor=Some(a);
            }
            InLess|InMore|OutLess|OutMore=>{
                let p=self.pick.filter(|p|matches!(p.lane,Lane::Audio(_))).ok_or("select an audio range")?;
                let [mut a,b]=p.samples(hop);
                let mut b=b.min(total);
                match t{
                    InLess=>a=a.saturating_sub(1),InMore=>a=(a+1).min(b-1),
                    OutLess=>b=(b-1).max(a+1),_=>b=(b+1).min(total),
                }
                change.pick=Some(Range{a,b,lane:p.lane,fine:true});
                change.cursor=Some(if matches!(t,InLess|InMore){a}else{b-1});
            }
            Select=>{
                let pick=if let Some(spec)=v{Range::parse(spec,s)?}else{
                    let r=s.reel.as_ref().ok_or("expected range")?;
                    let clip=&r.film.clips[r.selected];
                    Range{lane:Lane::Video(clip.track),a:clip.span[0],b:clip.span[1],fine:false}
                };
                if s.reel.is_none()&&!matches!(pick.lane,Lane::Audio(_)){return Err("no video".into());}
                change.pick=Some(pick);
                change.cursor=Some(pick.samples(hop)[0]);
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
                if change.looping{change.cursor=Some(p.samples(hop)[0]);}
            }
            Copy=>{self.pick.ok_or("select a range first")?;change.clipboard=Some(Snapshot::read(s));}
            Undo|Redo=>{
                let snap=if t==Undo{self.undo.last()}else{self.redo.last()}.ok_or("no edit in history")?;
                snap.restore(next);
                change.pick=snap.pick;change.cursor=Some(snap.cursor);change.selected=Some(snap.selected);
                change.history=Some(t);
            }
            Hide(k)=>{
                if s.reel.is_none(){return Err("no video".into());}
                let mask=next["hiddenLayers"].as_u64().unwrap_or(0);
                let bit=1u64<<k;
                next["hiddenLayers"]=json!(if flag(mask&bit!=0)?{mask|bit}else{mask&!bit});
                change.history=Some(t);
            }
            Ruler|Video(_)|Wave(_)=>return Err("expected a timeline position".into()),
            Cut|Delete|Move|Paste|Repeat|RippleCut|RippleDelete|Insert|Duplicate=>{
                let base=Snapshot::read(s);
                let material=if matches!(t,Paste|Insert){self.clipboard.as_ref().ok_or("copy or cut a range first")?}else{&base};
                let pick=material.pick.ok_or("select a range first")?;
                let [a,b]=pick.samples(hop);
                let b=b.min(material.total);
                let lane=pick.lane;
                if !matches!(lane,Lane::Audio(_))&&b%hop!=0{return Err("select whole video frames".into());}
                let dst=match t{Paste|Insert|Move=>destination(lane)?,Repeat|Duplicate=>b,_=>a};
                let edit=match t{
                    Move=>Edit::Move,Cut|Delete=>Edit::Lift,RippleCut|RippleDelete=>Edit::Ripple,
                    Insert|Duplicate=>Edit::Insert,_=>Edit::Overwrite,
                };
                let parts=splice::plan(edit,total,material.total,[a,b],dst)?;
                let source=model::source_clock(&s.score)?;
                splice(next,&base,material,pick,&parts,&source)?;
                resize(s,next,edit,pick,[a,b],dst)?;
                if matches!(t,Cut|RippleCut){change.clipboard=Some(base);}
                change.cursor=Some(dst.min(duration(next,&s.time)));
                change.pick=if matches!(edit,Edit::Lift|Edit::Ripple){None}else{
                    let end=dst+(b-a);
                    let fine=pick.fine||dst%hop!=0||end%hop!=0;
                    let units=if fine{1}else{hop};
                    Some(Range{lane,a:dst/units,b:end/units,fine})
                };
                change.history=Some(t);
            }
        }
        Ok(change)
    }

    pub fn apply(&mut self,change:Change){
        self.compact=change.pick.is_some()||matches!(change.history,Some(Tool::Cut|Tool::RippleCut));
        self.ripple=change.ripple;self.zoom=change.zoom;self.pick=change.pick;self.looping=change.looping;self.linked=change.linked;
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
        let fine=matches!(a,Action::Range(Tool::Wave(_)));
        let lane=match a{
            Action::Range(Tool::Wave(k))=>{
                [first,end]=s.edit.window(s);
                Lane::Audio(k)
            }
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
        let (mode,original)=s.edit.pick.filter(|p|p.lane==lane&&(fine||!p.fine)).map(|p|{
            if !fine{return p;}
            let [a,b]=p.samples(s.time.hop());
            Range{lane,a,b:b.min(s.length()),fine:true}
        }).and_then(|p|{
            let px=|f:u32|r.x+(f as f64-first as f64)/per_pixel;
            let grip=((px(p.b)-px(p.a))/4.).min(7.);
            if (x-px(p.a)).abs()<=grip{Some((Drag::Left,p))}
            else if (x-px(p.b)).abs()<=grip{Some((Drag::Right,p))}
            else if x>=px(p.a)&&x<px(p.b){Some((Drag::Move,p))}
            else{None}
        }).unwrap_or((Drag::Select,Range{lane,a:first,b:end,fine}));
        let origin=(first as f64+(x-r.x)*per_pixel).clamp(first as f64,end as f64);
        Some(Self{mode,x,origin,per_pixel,original,preview:original})
    }
    pub fn update(&mut self,x:f64,frames:u32,length:u32){
        let total=if self.original.fine{length}else{frames};
        let diff=((x-self.x)*self.per_pixel).round() as i64;
        let shift=|f:u32|(f as i64+diff).clamp(0,total as i64) as u32;
        let Range{a,b,lane,fine}=self.original;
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
        self.preview=Range{lane,a,b,fine};
    }
    pub fn command(self)->(Tool,Value){
        if self.moving(){(Tool::Move,if self.preview.fine{json!({"sample":self.preview.a})}else{json!(self.preview.a)})}else{(Tool::Select,self.preview.json())}
    }
}
