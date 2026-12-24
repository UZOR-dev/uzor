//! Deterministic UI measurements, using the same Uzor Dev channel as a running page.
use super::{array,bundle,err,exit,Boring,Value,json,Path};
use crate::{boring::{atlas,collection},page_app::{PageApp,PageSpec}};
use serde::Deserialize;
use std::{fs,path::PathBuf,collections::BTreeSet,time::Duration};
use uzor::input::{MouseButton,ModifierKeys};
use uzor_framework::{HeadlessHost,WindowId,SizePx,Point,PointerInput,InputEvent,
    automation::{self,AutoCmd,AutoReply,AutomationClient,AutomationPort,ShotSource}};
mod raster;
mod rules;
mod report;
use rules::Rule;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan{version:u32,cases:Vec<Case>}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case{
    name:String,viewport:[u32;2],template:Option<String>,study:Option<String>,project:Option<Value>,
    #[serde(default)] editor:bool,steps:Vec<Step>,
}
#[derive(Default,Copy,Clone,Deserialize,serde::Serialize,PartialEq,Debug)]
#[serde(rename_all="snake_case")]
enum Action{#[default] Inspect,Hover,Tap,DoubleTap,Grab,Move,Release,Type,Wheel,Paste,FileHover,FileDrop,FileLeave}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step{
    id:String,#[serde(default)] action:Action,target:Option<String>,point:Option<[f64;2]>,
    drop:Option<String>,#[serde(default)] child:bool,#[serde(default)] wait_ms:u32,
    text:Option<String>,
    pixels:Option<i32>,
    file:Option<String>,
    reference:Option<String>,#[serde(default)] checks:Vec<Rule>,
}

fn collection_plan()->Value{
    let mut cases=Vec::new();
    for sample in &collection::SAMPLES{
        let handle=match sample.key{
            "touch"|"mind"|"reroute"|"execution"=>"panel/scene/menu",
            "mini"=>"panel/inline/trend/0","events"=>"panel/inline/annotation",
            "inline-value"=>"panel/inline/weight/1",
            "field-pair"=>"panel/1/mismatch","queue"=>"panel/1/object/0",
            "daily-payments"=>"panel/1/scrub","slope"=>"panel/1/slope",
            "stream"=>"panel/1/pause","inbox"=>"panel/1/compose",
            "terminal"=>"panel/1/primary","network"=>"panel/1/sheet/0",
            "thin"|"flush"=>"canvas/split/1",
            "thread-feed"=>"panel/thread/playback",
            "thread-ade"=>"panel/thread/block/2/scrub",
            "thread-trace"|"thread-layout"=>"panel/thread/block/2/row/2",
            "thread-board"|"thread-report"=>"panel/thread/preview",
            "thread"|"thread-phone"|"thread-sheet"=>"panel/thread/grip",
            _=>"unassigned",
        };
        let target=format!("bs/work/{handle}");
        for size in [[1360,860],[390,844]]{
            cases.push(json!({"template":sample.key,"name":format!("{} · {}",sample.name,size[0]),
                "viewport":size,"steps":[
                    {"id":"Открытие","checks":[
                        {"label":"Размер кадра","at":"/image/size","is":size},
                        {"label":"Полнота замера текста и заливок","at":"/omitted","is":0},
                        {"label":"Одна цель","in":"targets","by":{"id":target},"at":"","count":true,"is":1}
                    ]},
                    {"id":"Наведение","action":"hover","target":target,"checks":[
                        {"label":"Достигнута выбранная цель","at":"/pointer/hit","is":target},
                        {"label":"Без захвата","at":"/pointer/capture","is":null}
                    ]}
                ]}));
        }
    }
    json!({"version":1,"cases":cases})
}
impl Plan{
    fn validate(&self)->Result<(),String>{
        if self.version!=1||!(1..=128).contains(&self.cases.len()){return Err("expected version 1 and 1..128 cases".into())}
        let mut names=BTreeSet::new();
        let mut count=0;
        for c in &self.cases{
            let [w,h]=c.viewport;
            if [c.template.is_some(),c.study.is_some(),c.project.is_some()].into_iter().filter(|v|*v).count()!=1{
                return Err("select one template, study or project per case".into())
            }
            if !(280..=4096).contains(&w)||!(180..=4096).contains(&h)||w*h>12_000_000{return Err("invalid viewport".into())}
            if c.name.trim().is_empty()||!names.insert(&c.name)||c.steps.is_empty(){return Err("expected named unique cases with steps".into())}
            let mut ids=BTreeSet::new();
            for s in &c.steps{
                count+=1;
                if count>512||s.id.trim().is_empty()||!ids.insert(&s.id)||s.checks.len()>128||s.wait_ms>10000{
                    return Err("invalid step id or plan budget".into())
                }
                let destinations=usize::from(s.point.is_some())+usize::from(s.target.is_some())+usize::from(s.drop.is_some());
                if (s.action==Action::Wheel)!=s.pixels.is_some()||s.pixels.is_some_and(|x|x==0||x.unsigned_abs()>1600){
                    return Err("wheel expects a nonzero signed distance of up to 1600 pixels".into())
                }
                if matches!(s.action,Action::FileDrop|Action::FileHover)!=s.file.is_some(){
                    return Err("file_drop and file_hover require one relative fixture".into())
                }
                if matches!(s.action,Action::Type|Action::Paste)!=s.text.is_some()||s.text.as_ref().is_some_and(|t|
                    t.is_empty()||t.len()>4096||(s.action==Action::Type&&t.chars().count()>96)||t.chars().any(char::is_control)){
                    return Err("type expects up to 96 printable characters, paste up to 4 KiB".into())
                }
                if destinations!=usize::from(!matches!(s.action,Action::Inspect|Action::Type|Action::Paste|Action::FileLeave)){
                    return Err(format!("{} needs exactly one target, point or drop for each input",s.id))
                }
                for rule in &s.checks{rule.validate()?;}
            }
        }
        Ok(())
    }
}
type Host=HeadlessHost<PageSpec,PageApp<Boring>>;
struct Session{
    host:Host,client:AutomationClient,port:AutomationPort,main:WindowId,held:Option<(WindowId,String)>,
    enabled:Vec<WindowId>,events:Vec<Value>,
}
impl Session{
    fn open(case:&Case)->Result<Self,String>{
        let mut page=Boring::open(case.project.as_ref().map(Value::to_string).as_deref())?;
        if let Some(key)=&case.template{
            if collection::sample(key).is_none(){return Err(format!("unknown template {key}"))}
            page.browse(key)?;
            page.browsing=None;
        }
        if let Some(key)=&case.study{
            let index=atlas::CASES.iter().position(|v|v.key==key).ok_or("unknown study")?;
            page.work.apply(crate::boring::W::Case(index),&page.jobs);
        }
        page.work.edit=case.editor;
        page.work.welcome=false;
        page.meter.collect=true;
        let app=PageApp::new(page);
        let mut cfg=app.runtime_config();
        cfg.windows[0].inner_size=SizePx::new(case.viewport[0],case.viewport[1]);
        let (mut host,_)=HeadlessHost::new(app,cfg);
        for _ in 0..5{host.advance(0.02);}
        let main=host.snapshot().windows.first().ok_or("window missing")?.id;
        let (client,port)=automation::channel();
        let mut s=Self{host,client,port,main,held:None,enabled:vec![],events:vec![]};
        s.enable(main)?;
        Ok(s)
    }
    fn page(&self)->&Boring{&self.host.runtime().app().page}
    fn call(&mut self,cmd:AutoCmd)->Result<AutoReply,String>{
        let answer=self.client.call_async(cmd,Duration::from_secs(10));
        self.host.serve_automation(&self.port,0.02);
        self.host.ctx.ops.clear();
        match automation::block_on(answer).map_err(err)?{
            AutoReply::Error(e)=>Err(err(e)),reply=>Ok(reply)
        }
    }
    fn enable(&mut self,win:WindowId)->Result<(),String>{
        if !self.enabled.contains(&win){
            match self.call(AutoCmd::Cursor{win:Some(win),visible:Some(true)})?{
                AutoReply::Cursor{enabled:true,window,..} if window==win=>{
                    self.enabled.push(win);
                    self.events.push(json!({"op":"cursor","window":win.0,"enabled":true}));
                }
                _=>return Err("virtual cursor unavailable".into())
            }
        }
        Ok(())
    }
    fn layout(&mut self,win:WindowId)->Result<(),String>{
        // Use the full logical viewport, but clip work for a pre-input
        // registration pass. Only evidence frames need a full PNG.
        self.page().meter.shooting.set(true);
        let mut size=None;
        let result=uzor_framework::offscreen::render(1,1,1.,[0;4],|ctx|{
            size=self.host.paint_window(win,1.,ctx);
        });
        self.page().meter.shooting.set(false);
        result?;
        size.ok_or("window unavailable for layout")?;
        Ok(())
    }
    fn shot(&mut self,win:WindowId)->Result<Vec<u8>,String>{
        self.page().meter.shooting.set(true);
        let reply=self.call(AutoCmd::Screenshot{win:Some(win),source:ShotSource::Offscreen});
        self.page().meter.shooting.set(false);
        match reply?{
            AutoReply::Shot(v) if v.window==win=>Ok(v.png),
            _=>Err("missing surface".into())
        }
    }
    fn pointer(&mut self,win:WindowId,phase:&str,p:[f64;2])->Result<(),String>{
        if !self.enabled.contains(&win){return Err("cursor disabled".into())}
        let pos=Point::new(p[0],p[1]);let mods=ModifierKeys::default();let button=MouseButton::Left;
        let event=match phase{
            "down"=>PointerInput::Down{pos,mods,button},"up"=>PointerInput::Up{pos,mods,button},
            _=>PointerInput::Moved{pos,mods}
        };
        match self.call(AutoCmd::Input{win:Some(win),events:vec![InputEvent::Pointer(event)]})?{
            AutoReply::InputDone{window,..} if window==win=>{
                self.events.push(json!({"window":win.0,"kind":"pointer","phase":phase,"x":p[0],"y":p[1]}));Ok(())
            }
            _=>Err("input delivery failed".into())
        }
    }
    fn destination(&self,s:&Step)->Result<[f64;2],String>{
        if let Some(p)=s.point{return Ok(p)}
        if let Some(place)=&s.drop{
            let thread=self.page().thread_state();
            let zone=array(&thread["targets"]).iter().find(|t|t["shortcut"]==true&&t["place"]==*place)
                .ok_or("unknown message drop region")?;
            let r=&zone["rect"];
            let at=|i:usize|r[i].as_f64().unwrap();
            return Ok([at(0)+at(2)/2.,at(1)+at(3)/2.])
        }
        let name=s.target.as_ref().ok_or("missing target")?;
        // Resolve against this document, never a cached element index from before a reflow.
        let owned;
        let name=if let Some((id,key))=name.strip_prefix("guest/").and_then(|v|v.split_once('/')){
            let id=id.parse::<u16>().map_err(|_|"invalid guest id")?;
            let state=self.page().thread_state();
            let item=array(&state["blocks"]["items"]).iter().find(|row|row["id"]==id).ok_or("unknown guest")?;
            let matches=array(&item["media"]["targets"]).iter().filter(|row|row["key"]==key).collect::<Vec<_>>();
            if matches.len()!=1{return Err(format!("missing or ambiguous guest target {name}"))}
            owned=matches[0]["id"].as_str().ok_or("bad guest target")?.to_owned();
            &owned
        }else{name};
        let source=self.page().meter.get(s.child)?;
        let t=array(&source["targets"]).iter().find(|t|t["id"]==*name).ok_or_else(||format!("missing target {name}"))?;
        if t["duplicate"]==true||t["aim"].is_null(){return Err(format!("ambiguous or fully covered target {name}"))}
        if s.action==Action::Grab&&t["draggable"]!=true{return Err(format!("{name} does not accept a drag"))}
        serde_json::from_value(t["aim"].clone()).map_err(err)
    }
    fn act(&mut self,win:WindowId,s:&Step,root:&Path)->Result<(),String>{
        self.enable(win)?;
        if matches!(s.action,Action::Paste|Action::FileHover|Action::FileDrop|Action::FileLeave){
            use uzor_framework::{DropInput,DroppedFile};
            if self.held.is_some()||!self.enabled.contains(&win){return Err("transfer requires a free virtual cursor".into())}
            let event=match s.action{
                Action::Paste=>InputEvent::Paste(s.text.clone().ok_or("missing text")?),
                Action::FileLeave=>InputEvent::Drop(DropInput::Cancelled),
                _=>{
                    let file=s.file.as_deref().ok_or("missing fixture")?;
                    let root=root.canonicalize().map_err(err)?;
                    if Path::new(file).components().any(|c|!matches!(c,std::path::Component::Normal(_)))||file.contains(':'){
                        return Err("expected fixture below plan".into())
                    }
                    let path=root.join(file).canonicalize().map_err(err)?;
                    if !path.starts_with(&root)||!path.is_file(){return Err("file outside plan".into())}
                    let name=path.file_name().unwrap().to_string_lossy().into_owned();
                    let at=self.destination(s)?;
                    self.pointer(win,"moved",at)?;
                    let f=DroppedFile{name,path:Some(path),bytes:None};
                    InputEvent::Drop(if s.action==Action::FileHover{DropInput::Hovered(f)}else{DropInput::Dropped(f)})
                }
            };
            match self.call(AutoCmd::Input{win:Some(win),events:vec![event]})?{
                AutoReply::InputDone{window,..} if window==win=>{
                    self.events.push(json!({"window":win.0,"kind":s.action,"file":s.file,"text":s.text}));
                }
                _=>return Err("transfer delivery failed".into())
            }
        }else if s.action==Action::Type{
            use uzor_framework::{KeyInput,KeyState};
            if self.held.is_some()||!self.enabled.contains(&win){return Err("typing requires a free virtual cursor".into())}
            let text=s.text.as_deref().ok_or("missing input")?;
            let events=text.chars().flat_map(|ch|[KeyState::Down,KeyState::Up].map(|state|{
                InputEvent::Key(KeyInput{code:uzor::input::KeyCode::Unknown,mods:ModifierKeys::default(),
                    text:(state==KeyState::Down).then(||ch.to_string()),state})
            })).collect();
            match self.call(AutoCmd::Input{win:Some(win),events})?{
                AutoReply::InputDone{window,..} if window==win=>{
                    self.events.push(json!({"window":win.0,"kind":"type","text":text}));
                }
                _=>return Err("text delivery failed".into())
            }
        }else if s.action!=Action::Inspect{
            if self.held.as_ref().is_some_and(|(w,_)|*w!=win){return Err("drag belongs to a different window".into())}
            let p=self.destination(s)?;
            match s.action{
                Action::Tap|Action::DoubleTap|Action::Grab=>{
                    if self.held.is_some(){return Err("finish the active drag first".into())}
                    self.pointer(win,"moved",p)?;
                    self.pointer(win,"down",p)?;
                    if s.action==Action::Grab{self.held=Some((win,s.target.clone().unwrap_or_default()));}
                    else{self.pointer(win,"up",p)?;}
                    if s.action==Action::DoubleTap{
                        // A second real pointer cycle at the original position. Do
                        // not retarget after the first click changes the layout.
                        self.pointer(win,"down",p)?;
                        self.pointer(win,"up",p)?;
                    }
                }
                Action::Move|Action::Release=>{
                    if self.held.is_none(){return Err("grab before moving or releasing".into())}
                    self.pointer(win,"moved",p)?;
                    if s.action==Action::Release{self.pointer(win,"up",p)?;self.held=None;}
                }
                Action::Hover=>self.pointer(win,"moved",p)?,
                Action::Wheel=>{
                    use uzor_framework::{WheelInput,WheelDelta};
                    if self.held.is_some(){return Err("finish the active drag first".into())}
                    self.pointer(win,"moved",p)?;
                    let delta=s.pixels.ok_or("missing wheel distance")?;
                    let ev=WheelInput{pos:Point::new(p[0],p[1]),mods:ModifierKeys::default(),
                        delta:WheelDelta::Pixels{x:0.,y:-f64::from(delta)}};
                    match self.call(AutoCmd::Input{win:Some(win),events:vec![InputEvent::Wheel(ev)]})?{
                        AutoReply::InputDone{window,..} if window==win=>{
                            self.events.push(json!({"window":win.0,"kind":"wheel","pixels":delta,"point":p}));
                        }
                        _=>return Err("wheel delivery failed".into())
                    }
                }
                Action::Inspect|Action::Type|Action::Paste|Action::FileHover|Action::FileDrop|Action::FileLeave=>unreachable!()
            }
        }
        // Give animations and pending close commands their normal tick sequence.
        for _ in 0..2+s.wait_ms/20{self.host.advance(0.02);}
        if s.wait_ms%20!=0{self.host.advance(f64::from(s.wait_ms%20)/1000.);}
        Ok(())
    }
}

fn render_case(c:&Case,dir:&Path,root:&Path,seq:&mut usize,rows:&mut Vec<Value>)->Result<(),String>{
    let mut session=Session::open(c)?;
    // Populate the measured hit map using the CPU font metrics, before parameter lookup.
    if !c.steps[0].child{session.layout(session.main)?;}
    let study=c.study.as_ref().and_then(|k|atlas::CASES.iter().find(|row|row.key==k));
    for (index,s) in c.steps.iter().enumerate(){
        let win=if s.child{session.page().story.child.ok_or("no child surface")?}else{session.main};
        session.enable(win)?;
        if s.child&&s.target.is_some()&&(!session.page().story.detached||index==0||!c.steps[index-1].child){session.layout(win)?;}
        session.act(win,s,root).map_err(|why|format!("{} · {why}",s.id))?;
        // Wait for this interaction's browser response before measuring its pixels.
        // This pump belongs to the headless harness, never the interactive paint path.
        let start=std::time::Instant::now();
        session.page().story.blocks.settling.set(true);
        while session.page().story.blocks.media_pending(){
            if start.elapsed()>Duration::from_secs(25){return Err(format!("{} · browser response timed out",s.id))}
            std::thread::sleep(Duration::from_millis(12));
            session.host.advance(0.012);
        }
        session.page().story.blocks.settling.set(false);
        let child=s.child&&session.page().story.detached;
        let output=if child{win}else{session.main};
        let pixels=session.shot(output)?;
        let p=session.page();
        let mut frame=p.meter.get(child)?;
        frame["image"]=raster::analyze(&bundle::decode(&pixels)?);
        frame["window"]=json!(output.0);
        frame["windows"]=json!(session.host.snapshot().windows.iter().map(|w|w.id.0).collect::<Vec<_>>());
        frame["canvas"]=p.canvas_state();
        frame["thread"]=p.thread_state();
        frame["surfaces"]=p.surface_state();
        frame["state"]=p.state();
        frame["name"]=json!(c.name);
        frame["step"]=json!(s.id);
        frame["events"]=json!(session.events);
        frame["action"]=json!(s.action);
        frame["input_target"]=json!(s.target);
        frame["reference"]=Value::Null;
        let stem=format!("frame-{:03}",*seq);
        *seq+=1;
        let mut missing=Vec::new();
        let mut reference=Value::Null;
        if let Some(filename)=&s.reference{
            match bundle::read_image(root,filename){
                Ok(image)=>{
                    let name=format!("{stem}-ref.png");
                    let data=automation::encode_rgba_png(&image.0,image.1,image.2).ok_or("cannot encode reference")?;
                    fs::write(dir.join(&name),data).map_err(err)?;
                    reference=json!(name);
                    frame["reference"]=raster::analyze(&image);
                    if frame["reference"]["size"]!=frame["image"]["size"]{
                        missing.push("Reference and output have different sizes. Coordinate comparisons are disabled.".to_owned());
                    }else{
                        frame["comparison"]=raster::compare(&frame["reference"],&frame["image"]);
                    }
                }
                Err(e)=>missing.push(format!("reference unavailable: {e}"))
            }
        }
        if s.action==Action::Grab&&frame["pointer"]["down"]!=true{missing.push("pointer down was not delivered".into());}
        if s.action==Action::Grab&&s.target.is_some()&&frame["pointer"]["capture"]!=frame["input_target"]{
            missing.push("requested handle did not capture the pointer".into());
        }
        if index+1==c.steps.len()&&session.held.is_some(){missing.push("unfinished gesture".into());}
        let results=s.checks.iter().map(|r|r.evaluate(&frame)).collect::<Vec<_>>();
        let mut state=if results.is_empty(){"observed"}else{"pass"};
        if !missing.is_empty()||results.iter().any(|r|r["status"]=="incomplete"){state="incomplete";}
        if results.iter().any(|r|r["status"]=="fail"){state="fail";}
        frame["status"]=json!(state);
        frame["missing"]=json!(missing);
        frame["checks"]=json!(results);
        fs::write(dir.join(format!("{stem}.png")),pixels).map_err(err)?;
        bundle::write(&dir.join(format!("{stem}.json")),&frame)?;
        let composition=if index==0&&study.is_some(){
            let w=&frame["state"]["work"];
            let parts=array(&w["panels"]).iter().map(|p|json!([p["kind"],p["zone"],p["plane"]])).collect::<Vec<_>>();
            if parts.is_empty(){Value::Null}else{json!([w["layout"],parts])}
        }else{Value::Null};
        rows.push(json!({"name":c.name,"composition":composition,"id":s.id,"status":state,"missing":missing,"reference":reference,
            "comparison":frame["comparison"],"study":c.study,"template":c.template,"gap":study.map(|v|v.gap),"frame":stem,
            "checks":results,"warnings":array(&frame["warnings"]).len(),"size":frame["image"]["size"]}));
        session.events.clear();
    }
    Ok(())
}
// Compare arrangements, ignoring sample titles, content and viewport.
// An equal tuple is a review candidate, never a claim of visual identity.
fn related(rows:&mut [Value])->Vec<Vec<usize>>{
    let mut groups=std::collections::BTreeMap::<String,Vec<usize>>::new();
    for (i,r) in rows.iter().enumerate(){
        if !r["composition"].is_null(){groups.entry(r["composition"].to_string()).or_default().push(i);}
    }
    let mut repeated=vec![];
    for group in groups.into_values(){
        if group.iter().filter_map(|&i|rows[i]["study"].as_str()).collect::<BTreeSet<_>>().len()<2{continue}
        for &i in &group{
            rows[i]["related"]=json!(group.iter().filter(|&&j|rows[j]["study"]!=rows[i]["study"]).collect::<Vec<_>>());
        }
        repeated.push(group);
    }
    repeated
}

pub(super) fn launch(mut args:impl Iterator<Item=String>)->Result<(),String>{
    let file=args.next().ok_or("use --calibrate PLAN.json | collection | gestures --out NEW_DIR")?;
    if args.next().as_deref()!=Some("--out"){return Err("expected --out NEW_DIR".into())}
    let dir=PathBuf::from(args.next().ok_or("missing output folder")?);
    if args.next().is_some(){return Err("unexpected extra option".into())}
    let input=Path::new(&file);
    let mut doc=match file.as_str(){
        "collection"=>collection_plan(),
        "gestures"=>serde_json::from_str(include_str!("calibrate/gestures.json")).map_err(err)?,
        _=>bundle::read(input)?,
    };
    let plan:Plan=serde_json::from_value(doc.clone()).map_err(err)?;
    plan.validate()?;
    let root=input.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir(&dir).map_err(err)?;
    let mut rows=vec![];let mut seq=1;
    for c in &plan.cases{
        if let Err(e)=render_case(c,&dir,root,&mut seq,&mut rows){
            rows.push(json!({"name":c.name,"status":"incomplete","id":"interrupted","missing":[e],
                "size":c.viewport,"warnings":0,"checks":[]}));
        }
    }
    // Make the successful reference reads portable with the resulting evidence.
    for (i,c) in plan.cases.iter().enumerate(){
        for (j,s) in c.steps.iter().enumerate(){
            if s.reference.is_none(){continue}
            if let Some(row)=rows.iter().find(|r|r["name"]==c.name&&r["id"]==s.id&&r["reference"].is_string()){
                doc["cases"][i]["steps"][j]["reference"]=row["reference"].clone();
            }
        }
    }
    bundle::write(&dir.join("plan.json"),&doc)?;
    let repeated=related(&mut rows);
    let count=|key:&str|rows.iter().filter(|v|v["status"]==key).count();
    let status=if count("fail")>0{"fail"}else if count("incomplete")>0{"incomplete"}
        else if count("observed")>0{"observed"}else{"pass"};
    let summary=json!({"status":status,"shared_layouts":repeated.len(),"cases":plan.cases.len(),"frames":seq-1,"pass":count("pass"),
        "observed":count("observed"),"fail":count("fail"),"incomplete":count("incomplete"),
        "references":rows.iter().filter(|v|v["reference"].is_string()).count(),
        "checks":rows.iter().map(|r|array(&r["checks"]).len()).sum::<usize>()});
    let result=json!({"format":"uzor.bs.calibration/1","summary":summary,"frames":rows,"shared_layouts":repeated});
    bundle::write(&dir.join("index.json"),&result)?;
    report::write(&dir,&result)?;
    println!("{summary}");
    std::process::exit(if status=="observed"{0}else{exit(&summary)})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn built_in_plans_have_a_target_for_each_sample_and_checks_for_every_step(){
        for doc in [collection_plan(),serde_json::from_str(include_str!("calibrate/gestures.json")).unwrap()]{
            let plan:Plan=serde_json::from_value(doc).unwrap();
            plan.validate().unwrap();
            for c in plan.cases{
                assert!(collection::sample(c.template.as_ref().unwrap()).is_some());
                for s in c.steps{
                    assert!(!s.checks.is_empty());
                    assert!(s.target.is_none_or(|v|!v.contains("unassigned")));
                }
            }
        }
    }
    #[test]
    fn matching_layouts_only_group_distinct_studies(){
        let mut rows=vec![json!({"study":"a","composition":[1]}),json!({"study":"a","composition":[1]}),
            json!({"study":"b","composition":[2]}),json!({"study":"c","composition":[2]}),json!({})];
        assert_eq!(related(&mut rows),vec![vec![2,3]]);
        assert_eq!(rows[2]["related"],json!([3]));
        assert!(rows[0]["related"].is_null());
    }
}
