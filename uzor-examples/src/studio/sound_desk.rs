//! Native sound desk. Immutable source clips and analysis are read at project load.
//! Only the score stores edits. Playback, save and Dev all use the same mix.
use super::{Action, Studio, Tool, Value, json, model::list, deck::Canvas};
use base64::{Engine,engine::general_purpose::STANDARD};
use std::path::Path;
#[path="sound_shape.rs"] mod shape;
#[path="sound_view.rs"] mod view;
pub(super) use view::draw;

type Pair=[f32;2];
type Curve=[f64;9];
const NAMES:[&str;10]=["gain","pan","intonation","accent","rhythm","pitch","slope","formant","mute","solo"];
const DIM:[&str;3]=["intonation","accent","rhythm"];
const NX:usize=192;
const NY:usize=24;

struct Layer{
    pcm:Vec<Pair>,
    peaks:Vec<f32>,
    heat:Vec<u8>,
    hz:Vec<f64>,
    groups:Vec<shape::Group>,
    nuclei:Vec<usize>,
    events:Vec<[usize;2]>,
    median:f64,
}

struct Shot{
    id:String,
    pcm:Vec<Pair>,
    peak:f32,
}

impl Shot{
    fn replace(&self,layer:&Layer)->Vec<Pair>{
        let mut wet=layer.pcm.clone();
        for &[a,b] in &layer.events{
            let clip=&mut wet[a..b];
            let target=clip.iter().flatten().map(|x|x.abs()).fold(0.,f32::max);
            let n=clip.len().min(self.pcm.len());
            let level=target/self.peak.max(0.00001);
            clip.fill([0.;2]);
            for (j,p) in clip[..n].iter_mut().enumerate(){
                let fade=((n-1-j) as f32/240.).min(1.)*(j as f32/12.).min(1.);
                *p=self.pcm[j].map(|x|x*level*fade);
            }
        }
        wet
    }
}

pub(super) struct Board{
    original:Vec<Pair>,
    layers:Vec<Layer>,
    profiles:Vec<[Curve;3]>,
    bank:Vec<Shot>,
    peak:f32,
    clipped:usize,
    compute_us:u128,
}

fn curve(v:&Value,max:f64)->Result<Curve,String>{
    let c:Curve=serde_json::from_value(v.clone()).map_err(|_|"expected nine knots")?;
    if c.iter().any(|a|a.abs()>max){return Err("invalid gesture range".into());}
    Ok(c)
}

fn pcm(dir:&Path,file:&Value,n:usize)->Result<Vec<Pair>,String>{
    let name=file.as_str().filter(|s|s.ends_with(".wav")&&s.len()<100&&s[..s.len()-4].bytes()
        .all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-')).ok_or("invalid layer filename")?;
    let path=dir.join(name).canonicalize().map_err(super::err)?;
    if path.parent()!=Some(dir)||path.metadata().map_err(super::err)?.len()!=(44+4*n) as u64{
        return Err("wrong layer path or duration".into());
    }
    let b=std::fs::read(path).map_err(super::err)?;
    if b.len()!=44+4*n||&b[..4]!=b"RIFF"||&b[8..16]!=b"WAVEfmt "||b[16..24]!=[16,0,0,0,1,0,2,0]
        ||b[24..28]!=48000u32.to_le_bytes()||b[32..36]!=[4,0,16,0]||&b[36..40]!=b"data"
        ||b[40..44]!=((n*4) as u32).to_le_bytes(){
        return Err("expected canonical 48 kHz stereo s16le".into());
    }
    Ok(b[44..].chunks_exact(4).map(|p|std::array::from_fn(|i|
        i16::from_le_bytes([p[i*2],p[i*2+1]]) as f32/32768.)).collect())
}

fn selected(d:&Value)->usize{d["selected"].as_u64().unwrap_or(0) as usize}
fn current(v:&Value)->Option<usize>{v["group"].as_u64().map(|j|j as usize)}
fn local(v:&Value,j:usize)->&Value{
    v["overrides"].get(j.to_string()).filter(|p|p.is_object()).unwrap_or(v)
}
fn visible(v:&Value)->&Value{current(v).map_or(v,|j|local(v,j))}
fn controls(v:&mut Value)->&mut Value{
    let Some(j)=current(v) else{return v};
    let key=j.to_string();
    if v["overrides"][&key].is_null(){
        let mut copy=json!({"profile":v["profile"],"points":v["points"]});
        for &name in &NAMES[2..8]{copy[name]=v[name].clone();}
        v["overrides"][&key]=copy;
    }
    &mut v["overrides"][&key]
}
fn number(v:&Value,key:&str,default:f64)->f64{v[key].as_f64().unwrap_or(default).clamp(0.,1.)}
fn setting(v:&Value,key:&str)->f64{
    number(v,key,match key{"gain"=>0.75,"intonation"|"accent"|"rhythm"=>0.,_=>0.5})
}
fn muted(d:&Value,i:usize)->bool{
    let v=&d["edits"][i];
    v["mute"]==true||(list(&d["edits"]).iter().any(|e|e["solo"]==true)&&v["solo"]!=true)
}

impl Board{
    pub fn load(score:&Value,dir:&Path,len:usize)->Result<Self,String>{
        let dir=dir.canonicalize().map_err(super::err)?;
        let d=&score["soundDesk"];
        let n=score["durationSamples"].as_u64().filter(|n|(1..=1440000).contains(n)&&*n<=len as u64)
            .ok_or("expected up to 30 seconds")? as usize;
        let rows=list(&d["layers"]);
        let edits=list(&d["edits"]);
        if d["version"]!=1||d["rate"]!=48000||!(1..=8).contains(&rows.len())||selected(d)>=rows.len()
            ||rows.len()!=edits.len()||list(&d["profiles"]).len()!=4||score["master"]!="linear"
            ||score["review"]["mode"]!="speech"||score["review"]["origin"].as_u64().is_none_or(|a|a>u64::MAX-n as u64){
            return Err("invalid sound desk score".into());
        }
        let mut profiles=vec![];
        for p in list(&d["profiles"]){
            profiles.push([curve(&p["st"],8.)?,curve(&p["db"],10.)?,curve(&p["delay"],0.2)?]);
        }
        let original=pcm(&dir,&d["original"],n)?;
        let mut bank=vec![];
        for r in list(&score["bank"]).iter().take(8){
            let pcm=super::bank::one_shot(r)?;
            let peak=pcm.iter().flatten().map(|x|x.abs()).fold(0.,f32::max);
            bank.push(Shot{id:r["id"].as_str().ok_or("missing bank ID")?.into(),pcm,peak});
        }
        let mut layers=vec![];
        for (r,v) in rows.iter().zip(edits){
            if !v.is_object()||list(&v["profile"]).len()!=3||list(&v["points"]).len()!=9
                ||list(&v["profile"]).iter().any(|i|i.as_u64().is_none_or(|j|j>=4)){
                return Err("invalid layer controls".into());
            }
            let pcm=pcm(&dir,&r["file"],n)?;
            let peaks=(0..768).map(|i|pcm[i*n/768..(i+1)*n/768].iter()
                .flat_map(|x|x.iter()).map(|x|x.abs()).fold(0.,f32::max)).collect();
            let heat=STANDARD.decode(r["spectrum"].as_str().unwrap_or("")).map_err(super::err)?;
            if heat.len()!=NX*NY{return Err("invalid spectral grid".into());}
            let hz:Vec<_>=list(&r["hz"]).iter().map(|p|p.as_f64()
                .filter(|f|(62.0..=420.0).contains(f)).unwrap_or(0.)).collect();
            let median=r["median"].as_f64().filter(|f|(62.0..=420.0).contains(f)).unwrap_or(120.);
            let mut groups=vec![];
            let mut prev=0;
            for g in list(&r["groups"]){
                let item=shape::Group::parse(g,n,prev)?;
                prev=item.b;
                groups.push(item);
            }
            if !groups.is_empty()&&hz.len()!=n.div_ceil(480){return Err("invalid pitch clock".into());}
            if current(v).is_some_and(|j|j>=groups.len())||(!v["overrides"].is_null()&&!v["overrides"].is_object()){
                return Err("invalid phrase selection".into());
            }
            if let Some(edits)=v["overrides"].as_object(){
                for (j,p) in edits{
                    if !j.parse::<usize>().is_ok_and(|j|j<groups.len())||list(&p["profile"]).len()!=3||list(&p["points"]).len()!=9{
                        return Err("invalid phrase edit".into());
                    }
                }
            }
            let nuclei=list(&r["nuclei"]).iter().filter_map(|p|p.as_u64().filter(|j|*j<n as u64).map(|j|j as usize)).collect();
            let mut events=vec![];
            for e in list(&r["events"]){
                let [a,b]:[usize;2]=serde_json::from_value(e.clone()).map_err(|_|"invalid event")?;
                if r["type"]!="two_tone_candidate"||a>=b||b>n||events.len()>=128{
                    return Err("invalid replacement window".into());
                }
                events.push([a,b]);
            }
            if !v["replace"].is_null()&&(events.is_empty()||!bank.iter().any(|s|v["replace"]==s.id)){
                return Err("unknown replacement".into());
            }
            layers.push(Layer{pcm,peaks,heat,hz,groups,nuclei,median,events});
        }
        for (i,p) in original.iter().enumerate(){
            for c in 0..2{
                if layers.iter().map(|l|l.pcm[i][c]).sum::<f32>()!=p[c]{return Err(format!("layer sum differs at {i}"));}
            }
        }
        Ok(Self{original,layers,profiles,bank,peak:0.,clipped:0,compute_us:0})
    }

    pub fn render(&mut self,score:&Value,out:&mut [Pair]){
        let start=std::time::Instant::now();
        let d=&score["soundDesk"];
        let dst=&mut out[..self.original.len()];
        if d["bypass"]==true{
            dst.copy_from_slice(&self.original);
        }else{
            dst.fill([0.;2]);
            for (i,l) in self.layers.iter().enumerate(){
                if muted(d,i){continue;}
                let v=&d["edits"][i];
                let level=10f32.powf((setting(v,"gain") as f32*48.-36.)/20.);
                let pan=setting(v,"pan") as f32*2.-1.;
                let gain=[level*(1.-pan.max(0.)),level*(1.+pan.min(0.))];
                let changed=v["overrides"].is_object()||NAMES[2..8].iter().any(|k|setting(v,k)!=setting(&Value::Null,k))
                    ||list(&v["points"]).iter().any(|x|x.as_f64()!=Some(0.5));
                let wet=if let Some(shot)=self.bank.iter().find(|s|v["replace"]==s.id){
                    Some(shot.replace(l))
                }else{(!l.groups.is_empty()&&changed).then(||shape::morph(l,&self.profiles,v))};
                for (p,x) in dst.iter_mut().zip(wet.as_deref().unwrap_or(&l.pcm)){
                    p[0]+=gain[0]*x[0];
                    p[1]+=gain[1]*x[1];
                }
            }
        }
        self.peak=0.;
        self.clipped=0;
        for p in dst{
            self.peak=self.peak.max(p[0].abs()).max(p[1].abs());
            if p.iter().any(|x|*x > 32767./32768.||*x < -1.){self.clipped+=1;}
        }
        self.compute_us=start.elapsed().as_micros();
    }
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) enum Knob{
    Select(usize),Mix(usize,usize),Profile(usize,usize),Point(usize),
    Focus(usize),Reset,Bypass,Seek,Word(usize),Group(Option<usize>),Revert,
    Replace(Option<usize>),
}

impl Knob{
    pub fn name(self)->String{
        let suffix=match self{
            Self::Select(i)=>format!("layer/{i}/select"),
            Self::Mix(i,k)=>format!("layer/{i}/{}",NAMES[k]),
            Self::Point(i)=>format!("point/{i}"),
            Self::Profile(d,k)=>format!("profile/{}/{k}",DIM[d]),
            Self::Focus(i)=>format!("region/{i}"),
            Self::Word(i)=>format!("word/{i}"),
            Self::Group(Some(i))=>format!("group/{i}"),
            Self::Group(None)=>"group/all".into(),
            Self::Revert=>"group/revert".into(),
            Self::Replace(Some(i))=>format!("event/replace/{i}"),
            Self::Replace(None)=>"event/original".into(),
            Self::Seek=>"seek".into(),
            Self::Bypass=>"bypass".into(),Self::Reset=>"reset".into(),
        };
        format!("sound/{suffix}")
    }
    pub fn slider(self)->bool{matches!(self,Self::Mix(_,0..=7)|Self::Point(_)|Self::Seek)}
    pub fn toggle(self)->bool{matches!(self,Self::Mix(_,8|9)|Self::Bypass)}
    pub fn value(self,score:&Value)->Value{
        let d=&score["soundDesk"];
        let sel=selected(d);
        match self{
            Self::Select(i)=>json!(i==sel),
            Self::Mix(i,k) if k>=8=>json!(d["edits"][i][NAMES[k]]==true),
            Self::Mix(i,k)=>json!(setting(if k<2{&d["edits"][i]}else{visible(&d["edits"][i])},NAMES[k])),
            Self::Point(i)=>json!(visible(&d["edits"][sel])["points"][i].as_f64().unwrap_or(0.5)),
            Self::Profile(t,k)=>json!(visible(&d["edits"][sel])["profile"][t]==k),
            Self::Word(i)=>d["layers"][sel]["words"][i].clone(),
            Self::Group(g)=>json!(g==current(&d["edits"][sel])),
            Self::Revert=>Value::Null,
            Self::Replace(Some(j))=>json!(d["edits"][sel]["replace"]==score["bank"][j]["id"]),
            Self::Replace(None)=>json!(d["edits"][sel]["replace"].is_null()),
            Self::Focus(i)=>d["regions"][i]["samples"].clone(),
            Self::Bypass=>json!(d["bypass"]==true),
            Self::Reset|Self::Seek=>Value::Null,
        }
    }
}

pub(super) fn edit(score:&mut Value,k:Knob,u:Option<f64>,patch:Option<&Value>)->Result<bool,String>{
    let old=k.value(score);
    let value=if k.slider(){
        json!(u.filter(|a|(0.0..=1.0).contains(a)).ok_or("normalized value outside 0..1")?)
    }else if k.toggle(){
        json!(if let Some(v)=patch{v.as_bool().ok_or("expected bool")?}else{old!=true})
    }else{
        if patch.is_some(){return Err("button takes no value".into());}
        Value::Null
    };
    let replacement=match k{
        Knob::Replace(Some(j))=>score["bank"][j]["id"].clone(),
        _=>Value::Null,
    };
    let d=&mut score["soundDesk"];
    let sel=selected(d);
    match k{
        Knob::Select(i)=>{d["selected"]=json!(i);return Ok(false);}
        Knob::Replace(_)=>d["edits"][sel]["replace"]=replacement,
        Knob::Group(g)=>{d["edits"][sel]["group"]=json!(g);return Ok(false);}
        Knob::Revert=>{
            let e=&mut d["edits"][sel];
            if let Some(j)=current(e){
                if let Some(map)=e["overrides"].as_object_mut(){map.remove(&j.to_string());}
            }else{
                for &name in &NAMES[2..8]{e[name]=Value::Null;}
                e["profile"]=json!([0,0,0]);
                e["points"]=json!(vec![0.5;9]);
            }
        }
        Knob::Mix(i,k @ 2..=7)=>controls(&mut d["edits"][i])[NAMES[k]]=value,
        Knob::Mix(i,k)=>d["edits"][i][NAMES[k]]=value,
        Knob::Bypass=>d["bypass"]=value,
        Knob::Point(i)=>controls(&mut d["edits"][sel])["points"][i]=value,
        Knob::Profile(t,p)=>controls(&mut d["edits"][sel])["profile"][t]=json!(p),
        Knob::Reset=>{
            for e in d["edits"].as_array_mut().ok_or("missing edits")?{
                *e=json!({"profile":[0,0,0],"points":vec![0.5;9]});
            }
            d["bypass"]=json!(false);
        }
        Knob::Focus(_)|Knob::Word(_)|Knob::Seek=>return Err("expected a timeline edit".into()),
    }
    Ok(true)
}

pub(super) fn query(s:&Studio,p:&Value)->Result<Value,String>{
    let kind=p["kind"].as_str().unwrap_or_default();
    if !matches!(kind,"state"|"curve"|"spectrum"){return super::sound_control::query(&s.score,p);}
    let b=s.mix.board.as_ref().ok_or("no sound project")?;
    let d=&s.score["soundDesk"];
    let first=s.score["review"]["origin"].as_u64().unwrap_or(0);
    let n=b.original.len();
    let mut reply=json!({"kind":kind,"feed":"desk/sound","revision":s.revision,"sourceSample":first,
        "endSample":first+n as u64,"rate":48000,"playhead":first+s.sample() as u64,"selected":selected(d)});
    if kind=="state"{
        let tracks:Vec<_>=list(&d["layers"]).iter().enumerate().map(|(i,r)|json!({
            "index":i,"id":r["id"],"voice":r["voice"],"type":r["type"],"probability":r["probability"],
            "file":r["file"],"method":r["method"],"sha256":r["sha256"],"active":r["active"],
            "mutedByMixer":muted(d,i),"settings":d["edits"][i],"eventWindows":r["events"]})).collect();
        reply["layers"]=json!(tracks);
        reply["regions"]=d["regions"].clone();
        reply["bypass"]=json!(d["bypass"]==true);
        reply["provenance"]=d["provenance"].clone();
        reply["meter"]=json!({"peak":b.peak,"clippedFrames":b.clipped,"renderUs":b.compute_us});
        return Ok(reply);
    }
    let i=match p.get("layer"){None=>selected(d),Some(v)=>v.as_u64().ok_or("invalid layer")? as usize};
    let l=b.layers.get(i).ok_or("layer outside project")?;
    reply["layer"]=json!(i);
    if kind=="spectrum"{
        reply["spectrum"]=json!({"columns":NX,"rows":NY,"rowOrder":"low to high",
            "bytes":d["layers"][i]["spectrum"],"bandsHz":d["bandsHz"],"dbRange":[-85,-15],"stage":"dry"});
    }else{
        let groups:Vec<_>=l.groups.iter().enumerate().map(|(j,g)|{
            let shape=shape::Shape::new(&b.profiles,g,local(&d["edits"][i],j));
            let points:Vec<_>=l.nuclei.iter().filter(|&&a|a>=g.a&&a<g.b).map(|&a|
                json!([first+a as u64,first+shape.target(g,a).round() as u64])).collect();
            json!({"sourceSample":first+g.a as u64,"endSample":first+g.b as u64,"nuclei":points,
                "deltaSt":shape.shifts,"deltaDb":shape.gain,"delaySamples":shape.timing})
        }).collect();
        reply["groups"]=json!(groups);
        reply["f0Hz"]=d["layers"][i]["hz"].clone();
        reply["medianHz"]=d["layers"][i]["median"].clone();
        reply["hop"]=json!(480);
        reply["centerOffset"]=json!(240);
        reply["words"]=d["layers"][i]["words"].clone();
    }
    Ok(reply)
}
