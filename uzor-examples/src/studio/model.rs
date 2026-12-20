use serde_json::{json,Value};
use uzor_framework::production::{Timeline,pattern,pattern_at};

pub const CHANNELS: [&str;5]=["drums","bass","chords","lead","fx"];
pub const TRACKS: [&str;4]=["kick","clap","hat","bell"];
pub const PARAMS:[&str;6]=["index","release","level","low","mid","high"];
pub const INITIAL:[f64;6]=[0.35,0.44,0.60,0.5,0.5,0.5];
pub const NOTES:[i16;8]=[74,73,71,69,67,66,64,62];
/// Speech and pictures without audio use a storage clock, not a score.
pub fn source_only(score:&Value)->bool{
    score["review"]["mode"]=="speech"||score["review"]["audio"]==false
}
/// A residual from the additive split is not evidence of a drum part.
/// Apply the same rule to old scores which predate the evidence field.
pub fn analysis_lanes(score:&Value)->Vec<usize>{
    if score["review"]["audio"]==false{return vec![];}
    if source_only(score){return vec![4];}
    let scan=&score["transcription"];
    if scan["method"]!="estimated"{return (0..5).collect();}
    let mut power=[0.;5];
    let mut pulses=0;
    for s in list(&scan["steps"]){
        for (k,v) in power.iter_mut().enumerate(){
            *v+=s["levels"][k].as_f64().unwrap_or(0.).powi(2);
        }
        if list(&s["velocity"]).iter().take(3).any(|v|v.as_u64().unwrap_or(0)>0){pulses+=1;}
    }
    let sum=power.iter().sum::<f64>();
    let beats=pulses>=3&&power[0]>=sum*0.05&&scan["confidence"].as_f64().unwrap_or(0.)>=0.5;
    (0..5).filter(|&k|power[k]>1e-10&&power[k]>=sum*0.02&&(k!=0||beats)).collect()
}
pub fn band_label(k:usize)->&'static str{
    ["drums","low band","harmonics","pitch","residual"][k]
}
pub fn analysis_channels(score:&Value)->Vec<&'static str>{
    if source_only(score)&&score["review"]["audio"]!=false{return vec!["source"];}
    analysis_lanes(score).into_iter().map(|k|CHANNELS[k]).collect()
}
pub fn tempo_source(score:&Value)->&'static str{
    if score["review"]["audio"]==false{return "unavailable";}
    if source_only(score){return "not_requested";}
    let data=&score["transcription"];
    if data["method"]!="estimated"{return "project";}
    if data["tempoSource"]=="fixed"{return "fixed";}
    if data["confidence"].as_f64().is_some_and(|v|v>=0.5){"estimated"}else{"unresolved"}
}
/// Source steps are immutable. Zero in an override is a deliberate rest.
pub fn pitch(score:&Value,i:usize)->Option<u8>{
    score["pitchEdits"].get(i.to_string()).unwrap_or(&score["transcription"]["steps"][i]["pitch"])
        .as_u64().filter(|n|(1..=127).contains(n)).map(|n|n as u8)
}
pub fn sequence(v:&Value)->Result<[i16;16],String>{
    let a=serde_json::from_value::<[i16;16]>(v.clone()).map_err(|_|"expected 16 notes")?;
    if a.iter().any(|n|*n!=0&&!NOTES.contains(n)){return Err("note outside the keyboard".into());}
    Ok(a)
}
pub fn notes(score:&Value,t:&Timeline,f:u32)->[i16;16]{
    let v=events(score).iter().rev().find(|e|e["action"]=="notes"&&
        t.frame(e["beat"].as_f64().unwrap())<=f).map_or(&score["sequence"],|e|&e["value"]);
    sequence(v).unwrap_or([0;16])
}
pub fn controls(score:&Value,t:&Timeline)->[Vec<(u32,f64)>;6]{
    std::array::from_fn(|i|{
        let mut line=vec![(0,score["instrument"][PARAMS[i]].as_f64().unwrap_or(INITIAL[i]))];
        for e in events(score).iter().filter(|e|e["action"]=="control"&&e["key"]==PARAMS[i]){
            let s=t.sample(e["beat"].as_f64().unwrap());
            if line.last().unwrap().0==s{line.pop();}
            line.push((s,e["value"].as_f64().unwrap()));
        }
        line
    })
}
pub fn region(score:&Value,t:&Timeline,k:usize)->[u32;2]{
    serde_json::from_value(score["regions"][CHANNELS[k]].clone()).unwrap_or([0,t.frames])
}
pub const VIEWS: [&str;8]=["art","desktop","phone","tablet","drums","code","amp","empty"];
pub const WALLS: [&str;5]=["clear","mesh","tape","notation","rack"];
const DEFAULTS:[&str;4]=["every(4,0)","every(8,4)","euclid(7,2)","mask(..x...x....x..x.)"];
pub fn initial_patterns(score:&Value)->[&str;4]{
    std::array::from_fn(|i|score["performance"]["program"][TRACKS[i]].as_str().unwrap_or(DEFAULTS[i]))
}

pub fn list(value:&Value)->&[Value] { value.as_array().map(Vec::as_slice).unwrap_or_default() }
pub fn events(score:&Value)->&[Value] { list(&score["performance"]["events"]) }
fn integer(v:&Value)->Result<u32,String> {
    v.as_u64().and_then(|n|n.try_into().ok()).ok_or_else(||"expected a nonnegative integer".into())
}
pub fn unit(v:&Value,limit:f64)->Result<f64,String> {
    v.as_f64().filter(|x|(0.0..=limit).contains(x)).ok_or_else(||"value out of range".into())
}
pub fn position(v: &Value) -> Result<[f64;3],String> {
    let pos = serde_json::from_value::<[f64;3]>(v.clone()).map_err(|_| "expected [x,y,scale]")?;
    if !(-1.0..=2.0).contains(&pos[0]) || !(-1.0..=2.0).contains(&pos[1])
        || !(0.1..=4.0).contains(&pos[2]) { return Err("invalid panel position".into()); }
    Ok(pos)
}
pub fn objects(score: &Value) -> &[Value] { list(&score["performance"]["objects"]) }
pub fn source_clock(score:&Value)->Result<Timeline,String>{
    if score["version"]!=1 || !score["performance"].is_object(){return Err("expected performance score v1".into());}
    let mut anchors=vec![];
    for a in list(&score["anchors"]){anchors.push((integer(&a["beat"])?,integer(&a["frame"])?));}
    let t=Timeline::new(integer(&score["fps"])?,integer(&score["bpm"])?,integer(&score["bars"])?,&anchors)?;
    Ok(t)
}

pub fn clock(score:&Value)->Result<Timeline,String>{
    super::live::validate(score)?;
    super::direction::validate(score)?;
    super::stagecraft::validate(score)?;
    let source=source_clock(score)?;
    let length=score.get("durationSamples").map(integer).transpose()?.unwrap_or(source.samples());
    let t=source.for_samples(length)?;
    // The current offline host keeps five dry stereo parts plus output,
    // waveform bins and a playback buffer in memory. Guard allocations in
    // bytes, independently of tempo, bar count or picture duration.
    let bytes=source.samples() as u64*56+t.samples() as u64*12+t.frames as u64*768;
    let budget=if cfg!(target_arch="wasm32"){768}else{2048};
    if bytes>budget*1024*1024{return Err("mix exceeds this host's PCM memory budget".into());}
    super::arrange::validate(score,&source,&t)?;
    let spec=&score["performance"];
    if let Some(v)=score.get("sequence"){sequence(v)?;}
    let steps=list(&score["transcription"]["steps"]);
    for field in ["rescore","redrum"]{
        if score.get(field).is_some_and(|v|!v.is_boolean()||v==true&&steps.is_empty()){
            return Err("synthesis requires a source sequence and a boolean switch".into());
        }
    }
    if let Some(v)=score.get("pitchEdits"){
        for (i,n) in v.as_object().ok_or("expected a map of note overrides")?{
            let step=i.parse::<usize>().map_err(|_|"invalid step")?;
            if step>=steps.len()||step.to_string()!=*i||!n.as_u64().is_some_and(|k|k<=127){
                return Err("expected source step and pitch 0..127".into());
            }
        }
    }
    for (field,allowed) in [("instrument",&PARAMS[..]),("regions",&CHANNELS[..]),("mute",&CHANNELS[..])]{
        if let Some(v)=score.get(field){
            for (name,item) in v.as_object().ok_or("expected an instrument or channel map")?{
                if !allowed.contains(&name.as_str()){return Err(format!("unknown {field} control"));}
                match field{
                    "instrument"=>{unit(item,1.)?;}
                    "mute"=>{item.as_bool().ok_or("expected mute flag")?;}
                    _=>{
                        let [a,b]=serde_json::from_value::<[u32;2]>(item.clone()).map_err(|_|"expected region")?;
                        if a>=b||b>t.frames{return Err("invalid audio range".into());}
                    }
                }
            }
        }
    }
    if !score["solo"].is_null()&&!CHANNELS.contains(&score["solo"].as_str().unwrap_or("")){
        return Err("unknown solo track".into());
    }
    if events(score).len()>4096 || list(&spec["objects"]).len()>48 {return Err("score too large".into());}
    let mut ids = std::collections::BTreeSet::new();
    for obj in objects(score) {
        let id = obj["id"].as_str().ok_or("missing object id")?;
        if id.len()>40 || !id.starts_with(|c:char| c.is_ascii_lowercase()) || id=="stage"
            || !id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c==b'_' || c==b'-')
            || !ids.insert(id) { return Err("invalid or duplicate object id".into()); }
        if let Some(pos) = obj.get("pos") { position(pos)?; }
    }
    for (i,key) in TRACKS.iter().enumerate(){
        pattern(spec["program"][key].as_str().unwrap_or(DEFAULTS[i]))?;
    }
    let mut prev=0.0;
    for e in events(score) {
        // A shorter arrangement can hide automation that is still needed
        // by a dry source, a later insert or an undo.
        let edited=score.get("durationSamples").is_some();
        let b=unit(&e["beat"],if edited{u32::MAX as f64/8000.}else{t.beats as f64})?;
        if b<prev || (!edited&&t.sample(b)>=t.samples()) || t.sample(b)==u32::MAX {return Err("invalid cue order".into());}
        prev=b;
        match e["action"].as_str(){
            Some("pattern")=>{pattern(e["value"].as_str().ok_or("missing pattern")?)?;}
            Some("notes")=>{sequence(&e["value"])?;}
            Some("control")=>{
                if !PARAMS.contains(&e["key"].as_str().unwrap_or("")){return Err("unknown control".into());}
                unit(&e["value"],1.)?;
            }
            Some("fader")=>{unit(&e["value"],2.0)?;}
            Some("place")=>{position(&e["value"])?;}
            Some("view") if !VIEWS.contains(&e["value"].as_str().unwrap_or(""))=>return Err("unknown view".into()),
            Some("pointer")=>{unit(&e["value"][0],1.0)?;unit(&e["value"][1],1.0)?;}
            None=>return Err("missing cue action".into()),
            _=>{}
        }
    }
    Ok(t)
}

#[derive(Clone)]
pub struct Shot {
    pub view:String,
    pub wall:String,
    pub open:String,
    pub shade:bool,
    pub pattern:[String;4],
    pub cells:[[u8;16];4],
    pub trims:[f64;5],
    pub active:Vec<String>,
    pub messages:Vec<(String,bool)>,
    pub pointer:Option<(f64,f64,bool)>,
    pub panels:Vec<(String,[f64;4],[f64;3])>,
    pub timer:Option<u32>,
    pub player:Option<String>,
    pub caption:String,
}
pub fn lines(score:&Value,t:&Timeline,key:&str)->Vec<(u32,f64)>{
    let mut points=vec![(0,1.0)];
    for e in events(score).iter().filter(|e|e["action"]=="fader" && e["key"]==key){
        let s=t.sample(e["beat"].as_f64().unwrap());
        if points.last().is_some_and(|p|p.0==s){points.pop();}
        points.push((s,e["value"].as_f64().unwrap()));
    }
    points
}
pub fn value(points:&[(u32,f64)],s:u32)->f64{
    let i=points.partition_point(|p|p.0<=s).saturating_sub(1);
    let (a,u)=points[i];
    if let Some(&(b,v))=points.get(i+1) {
        if s<=a {return u;}
        u+(v-u)*(s-a) as f64/(b-a) as f64
    }else{u}
}

impl Shot {
    pub fn at(score:&Value,t:&Timeline,frame:u32)->Self{
        let spec=&score["performance"];
        let mut voices=std::array::from_fn(|i|spec["program"][TRACKS[i]].as_str().unwrap_or(DEFAULTS[i]).to_owned());
        let trims=std::array::from_fn(|i|value(&lines(score,t,CHANNELS[i]),frame*t.hop()));
        let mut view="amp";
        let mut wall="clear";
        let mut open="window";
        let mut shade=false;
        let mut active=vec![];
        let mut messages=vec![];
        let mut caption=String::new();
        let mut pointer=None;
        let mut panels=vec![];
        let mut timer=None;
        let mut player=None;
        for obj in list(&spec["objects"]){
            let start=t.frame(obj["start"].as_f64().unwrap_or(0.));
            let end=t.frame(obj["end"].as_f64().unwrap_or(t.beats as f64));
            if frame<start||frame>=end||obj["opacity"].as_f64()==Some(0.){continue;}
            if let Some(id)=obj["id"].as_str(){active.push(id.to_owned());}
            match obj["kind"].as_str().unwrap_or(""){
                "caption"=>caption=obj["text"].as_str().unwrap_or_default().into(),
                "post"=>messages.push((obj["text"].as_str().unwrap_or_default().into(),false)),
                "player"=>player=Some(obj["title"].as_str().unwrap_or("Master").to_owned()),
                "timer"=>{
                    let mut running=true;
                    let mut cursor=start;
                    let mut elapsed=0;
                    for e in events(score).iter().filter(|e|e["action"]=="running"&&e["key"]==obj["id"]){
                        let at=t.frame(e["beat"].as_f64().unwrap());
                        if at<cursor||at>frame{continue;}
                        if running{elapsed+=at-cursor;}
                        cursor=at;running=e["value"]==true;
                    }
                    if running{elapsed+=frame-cursor;}
                    let duration=obj["seconds"].as_u64().unwrap_or(60).min(5999) as u32;
                    timer=Some(duration.saturating_sub(elapsed/t.fps));
                }
                "panel"=>{
                    let crop=serde_json::from_value::<[f64;4]>(obj["crop"].clone()).unwrap_or([0.,0.,1.,1.]);
                    let mut pos=serde_json::from_value::<[f64;3]>(obj["pos"].clone()).unwrap_or([0.5,0.5,1.]);
                    let mut prev=start;
                    for e in events(score).iter().filter(|e|e["action"]=="place"&&e["key"]==obj["id"]){
                        let at=t.frame(e["beat"].as_f64().unwrap());
                        let Ok(next)=serde_json::from_value::<[f64;3]>(e["value"].clone()) else {continue};
                        if at>frame{
                            let u=(frame-prev) as f64/(at-prev) as f64;
                            pos=std::array::from_fn(|i|pos[i]+(next[i]-pos[i])*u*u*(3.-2.*u));
                            break;
                        }
                        prev=at;pos=next;
                    }
                    panels.push((obj["id"].as_str().unwrap_or_default().into(),crop,pos));
                }
                _=>{}
            }
        }
        let mut last_cursor=0;
        let mut approaching=false;
        for e in events(score){
            let at=t.frame(e["beat"].as_f64().unwrap());
            let k=e["key"].as_str().unwrap_or_default();
            let v=&e["value"];
            let name=v.as_str().unwrap_or_default();
            if at>frame {
                if e["action"]=="pointer"{
                    if let Some((x,y,_))=pointer {
                        let span=((at-last_cursor) as f64).min(t.fps as f64/2.);
                        let u=(1.-(at-frame) as f64/span).clamp(0.,1.);
                        let w=u*u*(3.-2.*u);
                        if u>0. {approaching=true;pointer=Some((x+(v[0].as_f64().unwrap()-x)*w,y+(v[1].as_f64().unwrap()-y)*w,false));}
                        else if frame-last_cursor>t.fps {pointer=None;}
                    }
                    break;
                }
                continue;
            }
            match e["action"].as_str().unwrap_or_default(){
                "view"=>{view=name;shade=false;}
                "open"=>{open=name;shade=false;}
                "shade"=>shade=v.as_bool().unwrap_or(false),
                "background"=>wall=name,
                "pattern"=>if let Some(i)=TRACKS.iter().position(|&id|k==id){voices[i]=name.to_owned();},
                "send"|"receive"|"publish" if active.iter().any(|id|id==k)=>{
                    messages.push((name.to_owned(),e["action"]=="send"));
                }
                "pointer"=>{
                    last_cursor=at;
                    pointer=Some((v[0].as_f64().unwrap(),v[1].as_f64().unwrap(),v[2]==true&&frame-at<t.fps/3));
                }
                _=>{}
            }
        }
        if !approaching && frame-last_cursor>t.fps{pointer=None;}
        let cells=std::array::from_fn(|i|pattern_at(&voices[i],t.step(frame)/16).unwrap_or_default());
        Self {view:view.into(),wall:wall.into(),open:open.into(),shade,pattern:voices,cells,trims,
            active,messages,pointer,panels,caption,player,timer}
    }
}

/// Write one semantic slot. An earlier key on the same display frame is
/// replaced. Gesture edits never ramp back to the start of the entire song.
pub fn write(score:&mut Value,t:&Timeline,frame:u32,op:&str,key:Option<&str>,v:Value){
    let mut e=json!({"action":op,"value":v,"beat":t.beat(frame)});
    if let Some(k)=key{e["key"]=json!(k);}
    let slot=|x:&Value| x["action"]==op && x["key"].as_str()==key;
    let mut items=events(score).to_vec();
    if op=="pattern"||op=="notes"{
        // The printed arrangements have one pattern per bar. Editing a
        // column to the left of the playhead updates that bar on replay.
        let step=t.step(frame);
        let onset=if op=="pattern" && score["composer"].is_object(){step/16*16}else{step};
        e["beat"]=json!(onset as f64/4.);
        items.retain(|x|!slot(x)||x["beat"].as_f64()!=e["beat"].as_f64());
    }else{
        items.retain(|x|!slot(x)||t.frame(x["beat"].as_f64().unwrap())!=frame);
    }
    if (op=="fader"||op=="control") && frame>0 && !items.iter().any(|x|slot(x)&&t.frame(x["beat"].as_f64().unwrap())==frame-1){
        let mut anchor=e.clone();
        anchor["beat"]=json!(t.beat(frame-1));
        let line=if op=="control"{
            let k=PARAMS.iter().position(|k|Some(*k)==key).unwrap();
            controls(score,t)[k].clone()
        }else{lines(score,t,key.unwrap())};
        anchor["value"]=json!(value(&line,(frame-1)*t.hop()));
        items.push(anchor);
    }
    items.push(e);
    items.sort_by(|a,b|a["beat"].as_f64().unwrap().total_cmp(&b["beat"].as_f64().unwrap()));
    score["performance"]["events"]=Value::Array(items);
}
