//! A neutral, editable component. Paint, registration and inspection share the same slots.
//! Effects are appended to a private per-instance recorder. No persistence or product hooks.
use super::*;
use crate::{page_app::{Page, PageApp, PageSpec}, surface::Surface};
use std::{future::Future, task::{Context, Poll, Waker}, time::Duration};
use uzor::{Rect, WidgetId, input::{MouseButton, Sense}, render::RenderContext};
use uzor_framework as fw;
use fw::{HeadlessHost, InputEvent, Point, PointerInput, automation::{AutoCmd, AutoReply},
         parity::{Guest, Target}};

pub(super) const COMPONENT:&str = "boring.rows";
pub(super) fn example(double:bool) -> Value {
    let rows = [("north","North",12),("south","South",17),("west","West",24)];
    let mut slots = vec![
        json!({"key":"list","slot":"navigation","role":"tab","label":"Channels","binding":"list"}),
        json!({"key":"info","slot":"navigation","role":"tab","label":"Details","binding":"info"}),
    ];
    for (key,label,_) in rows {
        slots.push(json!({"key":key,"slot":"rows","role":"row","family":"channel","label":label,
            "binding":key,"disabled":key=="west"}));
    }
    slots.extend([
        json!({"key":"editor","slot":"footer","role":"spinbutton","label":"Draft +1","binding":"draft"}),
        json!({"key":"save","slot":"footer","role":"button","label":"Save","binding":"save"})
    ]);
    let mut steps = Vec::new();
    for key in ["info","list","south","editor","save"] {
        steps.push(click(key));
    }
    steps[4]["expect"] = json!({"effects.counts.save":1});
    json!({"version":1,"id":"channels","component":COMPONENT,"fixture":{
        "revision":"rows-1","slots":slots,"model":{"north":12,"south":17,"west":24},
        "sample":{"north":42,"south":56,"west":72}},
        "seed":17,"viewport":{"width":368,"height":312,"dpr":1},"locale":"en",
        "fonts":"uzor-default","theme":"light","renderer":"urx-cpu","initial_ms":0,
        "a":{"implementation":"direct","revision":"rows-1","defect":"none"},
        "b":{"implementation":"bound","revision":"rows-1","defect":if double{"double_save"}else{"none"}},
        "steps":steps})
}

fn click(key:&str) -> Value {
    json!({"id":key,"dt_ms":20,"mode":"semantic","method":"click","params":{"target":key}})
}

#[derive(Clone)]
struct Part {
    node:Value,
    target:Target,
    enabled:bool,
}
struct Panel {
    parts:Vec<Part>,
    fixture:Value,
    state:Value,
    focus:Value,
    effects:Vec<Value>,
    double:bool,
    compiled:Option<BTreeMap<String,String>>,
    size:[f64;2],
    dpr:f64,
}

fn validate(f:&Value) -> Result<BTreeMap<String,String>,String> {
    let mut links=BTreeMap::new();
    if f["revision"]!="rows-1" {return Err("unknown panel revision".into())}
    let mut counts=[0usize;3];
    for slot in f["slots"].as_array().filter(|a| a.len()<=10).ok_or("missing slots")? {
        let key=slot["key"].as_str().filter(|s| !s.is_empty() && s.len()<=48).ok_or("invalid key")?;
        let binding=slot["binding"].as_str().ok_or("missing binding")?;
        match (slot["slot"].as_str(),slot["role"].as_str(),binding) {
            (Some("navigation"),Some("tab"),"list"|"info")=>counts[0]+=1,
            (Some("footer"),Some("button"),"save") |
            (Some("footer"),Some("spinbutton"),"draft")=>counts[2]+=1,
            (Some("rows"),Some("row"),b) if f["model"][b].as_u64().is_some_and(|n| n<1000)=>counts[1]+=1,
            _=>return Err(format!("invalid slot binding for {key}")),
        }
        if links.insert(key.to_owned(),binding.into()).is_some() {return Err(format!("duplicate key {key}"))}
    }
    if counts[0]>2 || counts[1]>4 || counts[2]>2 || counts[1]==0 {return Err("invalid slot capacity".into())}
    if let Some(key)=f["isolated"].as_str() {
        if !links.contains_key(key){return Err("unknown isolated slot".into())}
    }
    Ok(links)
}

impl Panel {
    fn layout(&mut self) {
        self.parts.clear();
        let [w,h]=self.size;
        let mut lane=[0;3];
        let isolate=self.fixture["isolated"].as_str();
        for s in array(&self.fixture["slots"]) {
            let key=s["key"].as_str().unwrap();
            let slot=s["slot"].as_str().unwrap();
            let i=match slot {"navigation"=>0,"rows"=>1,_=>2};
            let pos=lane[i] as f64;
            lane[i]+=1;
            if let Some(only)=isolate {
                if key!=only {continue}
            } else if i==1 && self.state["tab"]=="info" {continue}
            let half=(w-44.)/2.;
            let rect=match i {
                0=>[18.+pos*(half+8.),42.,half,32.],
                1=>[18.,86.+pos*37.,w-36.,32.],
                _=>[18.+pos*(half+8.),h-56.,half,38.],
            };
            let enabled=s["disabled"]!=true;
            let widget=format!("row:{key}");
            let node=json!({"component":COMPONENT,"id":widget,"selector":key,"slot":slot,
                "role":s["role"],"binding":s["binding"],"family":s["family"],"label":s["label"],
                "registered":enabled,"enabled":enabled,"layer":"panel","layout_parent":"panel",
                "input_parent":null,"overlay_owner":null,"rect":rect,"visible":rect,
                "hit":if enabled{Some(rect)}else{None},"dpr":self.dpr,
                "gestures":if enabled{vec!["click"]}else{vec![]},"cursor":if enabled{"pointer"}else{"default"}});
            self.parts.push(Part{node,enabled,target:Target{name:key.into(),widget,
                layer:"panel".into(),bounds:rect,clipped:rect}});
        }
    }

    fn activate(&mut self,key:&str) -> Result<(),String> {
        let part=self.parts.iter().find(|p| p.target.name==key && p.enabled).ok_or("invalid recipient")?;
        let b=match &self.compiled {
            Some(links)=>links[key].as_str(),
            None=>part.node["binding"].as_str().unwrap(),
        };
        self.focus=json!(key);
        match b {
            "info"|"list"=>self.state["tab"]=json!(b),
            "draft"=>self.state["draft"]=json!((self.state["draft"].as_u64().ok_or("bad draft")?+1)%1000),
            "save"=>for _ in 0..if self.double{2}else{1} {
                self.effects.push(json!({"kind":"save","key":self.state["selected"],"value":self.state["draft"]}));
            },
            _=>{
                self.state["selected"]=json!(key);
                self.state["draft"]=self.fixture["model"][b].clone();
            }
        }
        self.layout();
        Ok(())
    }

    fn draw(&self,c:&mut dyn RenderContext) {
        let [w,h]=self.size;
        let mut d:Surface<'_,u8>=Surface{c,x:0.,y:0.,scale:1.,hot:None,hits:vec![],geometry:None};
        d.rect("#f5f7fb",0.,0.,w,h,0.);
        d.label("Routing",18.,22.,17,"#182542");
        d.end("SYNTHETIC",w-18.,22.,10,"#67748c");
        if self.state["tab"]=="info" && self.fixture["isolated"].is_null() {
            d.label("Recorded model",24.,115.,17,"#233457");
            d.label("Save appends one local event.",24.,143.,14,"#566987");
        }
        for p in &self.parts {
            let n=&p.node;
            let [x,y,a,b]=p.target.bounds;
            let bind=n["binding"].as_str().unwrap();
            let active=self.state["tab"]==bind || self.state["selected"]==n["selector"];
            let (bg,ink)=if !p.enabled {("#e9edf3","#8894a8")}
                else if bind=="save" {("#18594f","#ffffff")}
                else if active {("#d6e5fe","#1a4485")}else {("#ffffff","#243553")};
            if self.focus==n["selector"] {d.rect("#548afb",x-2.,y-2.,a+4.,b+4.,8.);}
            d.rect(bg,x,y,a,b,6.);
            d.label(n["label"].as_str().unwrap_or("?"),x+12.,y+b/2.,14,ink);
            if n["role"]=="row" {
                let v=if p.enabled {self.fixture["model"][bind].to_string()}else{"Locked".into()};
                d.end(&v,x+a-12.,y+b/2.,13,ink);
            } else if bind=="draft" {d.end(&self.state["draft"].to_string(),x+a-10.,y+b/2.,14,ink);}
        }
    }
}

impl Page for Panel {
    fn title(&self)->&str {"Routing"}
    fn show_chrome(&self)->bool {false}
    fn paint(&mut self,cx:&mut fw::PanelCx<'_,PageSpec>,_:u64) {
        for p in self.parts.iter().filter(|p|p.enabled) {
            let [x,y,w,h]=p.target.bounds;
            let id=WidgetId::from(p.target.widget.clone());
            cx.widgets.coord.register(id.clone(),Rect::new(x,y,w,h),Sense::click());
            cx.widgets.coord.set_widget_cursor(&id,uzor::CursorIcon::PointingHand);
        }
        self.draw(cx.render);
    }
}

type Host=HeadlessHost<PageSpec,PageApp<Panel>>;
fn dispatch(host:&mut Host,cmd:AutoCmd)->Result<AutoReply,String>{
    let (client,port)=fw::automation::channel();
    let mut reply=std::pin::pin!(client.call_async(cmd,Duration::from_secs(5)));
    host.serve_automation(&port,0.);
    match reply.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(Ok(r))=>Ok(r),
        _=>Err("missing Uzor Dev reply".into()),
    }
}

struct Instance {
    host:Host,win:fw::WindowId,hover:Option<String>,pressed:Option<String>,route:Value,now:u64,
}

pub(super) fn factory(c:&Value,side:&str)->Result<Box<dyn Guest>,String>{
    let f=&c["fixture"];
    let links=validate(f)?;
    let v=&c["viewport"];
    let w=v["width"].as_f64().unwrap_or_default();
    let h=v["height"].as_f64().unwrap_or_default();
    if c["component"]!=COMPONENT || c[side]["revision"]!="rows-1" || w<320. || h<300. ||
        c["theme"]!="light" || c["fonts"]!="uzor-default" || c["locale"]!="en" ||
        !matches!(c[side]["defect"].as_str(),Some("none"|"double_save")) {return Err("unsupported panel variant".into())}
    let dpr=v["dpr"].as_f64().ok_or("missing dpr")?;
    let compiled=match c[side]["implementation"].as_str(){
        Some("direct")=>None,Some("bound")=>Some(links),_=>return Err("unsupported panel adapter".into())
    };
    let mut state=json!({"selected":null,"tab":"list","draft":0});
    let resume=&f["resume"];
    if !resume.is_null(){
        if !resume["draft"].as_u64().is_some_and(|n|n<1000) || !matches!(resume["tab"].as_str(),Some("list"|"info")) {
            return Err("invalid draft or tab".into())
        }
        state=resume.clone();
    }
    let mut panel=Panel{parts:vec![],fixture:f.clone(),state,focus:f["focus"].clone(),
        effects:vec![],double:c[side]["defect"]=="double_save",compiled,size:[w,h],dpr};
    panel.layout();
    let (mut host,_)=Host::new(PageApp::new(panel),fw::RuntimeConfig::default());
    let win=host.open_window(fw::SizePx::new((w*dpr).round() as u32,(h*dpr).round() as u32),dpr);
    let now=c["initial_ms"].as_u64().unwrap_or_default();
    host.advance(now as f64/1000.);
    if !matches!(dispatch(&mut host,AutoCmd::Cursor{win:Some(win),visible:Some(true)})?,AutoReply::Cursor{enabled:true,..}) {
        return Err("Uzor Dev cursor is disabled".into())
    }
    host.runtime_mut().record_routes();
    Ok(Box::new(Instance{host,win,hover:None,pressed:None,route:route(None),now}))
}
fn route(id:Option<&str>)->Value {
    json!({"target":id,"widget":id.map(|k|format!("row:{k}")),"layer":"panel",
        "result":if id.is_some(){"target"}else{"miss"},"blocker":null,"capture":null,"consumed":id.is_some()})
}
impl Instance {
    fn panel(&self)->&Panel {&self.host.runtime().app().page}
}
impl Guest for Instance {
    fn targets(&self)->Vec<Target>{
        self.panel().parts.iter().filter(|p|p.enabled).map(|p|p.target.clone()).collect()
    }
    fn probe(&self,x:f64,y:f64,_:&str)->Value{
        let id=self.host.runtime().content_hit(self.win,x,y);
        route(id.as_deref().and_then(|v|v.strip_prefix("row:")))
    }
    fn advance(&mut self,dt:u64)->Result<(),String>{
        self.now=self.now.checked_add(dt).ok_or("clock overflow")?;
        self.host.advance(dt as f64/1000.);
        Ok(())
    }
    fn input(&mut self,e:&Value)->Result<(),String>{
        if e["kind"]!="pointer" {return Err("rows accept synthetic pointer gestures only".into())}
        let pos=Point::new(e["x"].as_f64().ok_or("missing x")?,e["y"].as_f64().ok_or("missing y")?);
        let button=MouseButton::Left;
        let mods=Default::default();
        let ev=match e["phase"].as_str(){
            Some("moved")=>PointerInput::Moved{pos,mods},
            Some("down")=>PointerInput::Down{pos,mods,button},
            Some("up")=>PointerInput::Up{pos,mods,button},
            _=>return Err("unsupported pointer phase".into())
        };
        let cmd=AutoCmd::Input{win:Some(self.win),events:vec![InputEvent::Pointer(ev)]};
        if !matches!(dispatch(&mut self.host,cmd)?,AutoReply::InputDone{..}){return Err("input rejected".into())}
        let r=self.host.runtime_mut().record_routes();
        if r.truncated || r.events.len()!=1 {return Err("unavailable input route".into())}
        let id=r.events[0].widget.as_deref().and_then(|s|s.strip_prefix("row:"));
        self.route=route(id);
        self.hover=id.map(String::from);
        match ev {
            PointerInput::Down{..}=>self.pressed=self.hover.clone(),
            PointerInput::Up{..}=>{
                if let Some(key)=self.pressed.take().filter(|p|Some(p.as_str())==id){
                    self.host.runtime_mut().app_mut().page.activate(&key)?;
                    // Immediately register the new composition at this same synthetic instant.
                    let dpr=self.panel().dpr;
                    fw::offscreen::render(1,1,dpr,[0;4],|ctx| {self.host.paint_window(self.win,dpr,ctx);})?;
                }
            }
            _=>{}
        }
        Ok(())
    }
    fn observe(&self)->Value{
        let p=self.panel();
        let mut nodes=vec![json!({"selector":"panel","role":"group","component":COMPONENT,
            "id":"panel","registered":false,"layout_parent":null,"rect":[0,0,p.size[0],p.size[1]]})];
        let mut actions=vec![];
        for part in &p.parts {
            nodes.push(part.node.clone());
            let n=&part.node;
            actions.push(json!({"selector":n["selector"],"family":n["family"],"synthetic":true,"method":"click","params":{},
                "effect":if n["binding"]=="save"{"save"}else{"none"},"allowed":part.enabled,
                "reason":if part.enabled{None}else{Some("disabled by fixture")}}));
        }
        json!({"window":"routing","t_ms":self.now,"route":self.route,"nodes":nodes,"actions":actions,
            "interaction":{"focus":p.focus,"hover":self.hover,"press":self.pressed,"capture":null,
                "cursor":if self.hover.is_some(){"pointer"}else{"default"},"overlays":[],"scroll":0,"bounds":p.size},
            "state":p.state,"effects":{"items":p.effects,"counts":{"save":p.effects.len()}}})
    }
    fn paint(&self,c:&mut dyn RenderContext){self.panel().draw(c);}
}
