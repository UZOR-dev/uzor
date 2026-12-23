//! Guest-owned metadata for the synthetic settings scene.
use super::{Guest,Instance,InputEvent,Value,json};
use crate::PointerInput;

impl Instance {
    pub(super) fn detail(&self,x:f64,y:f64,kind:&str) -> Value {
        let d=self.host.runtime().app();
        let mut answer=self.probe(x,y,kind);
        let mut candidates=vec![];
        for part in &d.parts {
            let Some([l,t,w,h])=part.hit else {continue};
            let [rx,ry,rw,rh]=part.rect;
            let inside=uzor::Rect::new(l,t,w,h).contains(x,y);
            let captured=d.capture.as_deref()==Some(&part.name);
            if !inside && !captured && !uzor::Rect::new(rx,ry,rw,rh).contains(x,y) {continue;}
            let rejected = if captured {None}
                else if !inside {Some("clipped")}
                else if d.capture.is_some() {Some("captured")}
                else if let Some(blocker)=part.blocked {Some(blocker)}
                else if kind=="wheel" && d.defect=="wheel_leak" && part.name=="shield" {Some("wheel disabled")}
                else if answer["target"]!=part.name {Some("covered")}
                else {None};
            candidates.push(json!({"selector":part.name,"id":d.widget(&part.name),
                "layer":part.layer,"hit":[l,t,w,h],"rejection":rejected}));
        }
        answer["candidates"]=Value::Array(candidates);
        answer["blocked"]=json!(!answer["blocker"].is_null());
        answer
    }

    pub(super) fn preview(&self,input:&InputEvent) -> Value {
        match input {
            InputEvent::Pointer(PointerInput::Moved{pos,..})=>self.detail(pos.x,pos.y,"hover"),
            InputEvent::Pointer(PointerInput::Down{pos,..}|PointerInput::Up{pos,..})=>self.detail(pos.x,pos.y,"click"),
            InputEvent::Wheel(w)=>self.detail(w.pos.x,w.pos.y,"wheel"),
            InputEvent::Key(_)=>json!({"target":self.host.runtime().app().focus,"candidates":[]}),
            _=>json!({"candidates":[]}),
        }
    }

    pub(super) fn edit_slot(&mut self, e:&Value) -> Result<(),String> {
        let d=self.host.runtime_mut().app_mut();
        if e["selector"]!="value" || d.popup || d.capture.is_some() || d.pressed.is_some() {
            return Err("unavailable slot or active gesture".into());
        }
        match e["operation"].as_str() {
            Some("isolate")=>d.isolated=true,
            Some("reinsert")=>d.isolated=false,
            Some("bind")=>{
                let value=e["value"].as_u64().filter(|v|*v<=9999).ok_or("invalid synthetic binding")?;
                d.value=value;
                if d.focus.as_deref()!=Some("value") { d.draft=value.to_string(); }
            }
            _=>return Err("unknown slot operation".into()),
        }
        self.route=d.route(None,None);
        self.repaint()
    }

    pub(super) fn actions(&self) -> Vec<Value> {
        let d=self.host.runtime().app();
        let mut actions=vec![];
        for part in &d.parts {
            let name=&part.name;
            if (part.hit.is_none() && part.row.is_none()) || name=="shield" {continue;}
            let [x,y,w,h]=part.hit.unwrap_or(part.visible);
            let target=if part.row.is_some() {"list"} else {name.as_str()};
            let reason=if d.parts.iter().filter(|p|p.name==*name).count()>1 {Some("duplicate selector")}
                else if part.blocked.is_some() {part.blocked}
                else if w<=0. || h<=0. {Some("clipped")}
                else if self.probe(x+w/2.,y+h/2.,"click")["target"]!=target {Some("covered or captured")}
                else {None};
            let mut add=|method:&str,params:Value,effect:Option<&str>,why:Option<&str>| {
                let reason=reason.or(why);
                actions.push(json!({"selector":name,"method":method,"params":params,"effect":effect,
                    "allowed":reason.is_none(),"reason":reason,"synthetic":true,
                    "family":part.row.map(|_|"list.row"),"instance":part.row}));
            };
            add("click",json!({}),(name=="save").then_some("save"),None);
            match name.as_str() {
                "value"=>{
                    let inactive=(d.focus.as_deref()!=Some("value")).then_some("focus required");
                    add("type",json!({"text":"25"}),None,inactive);
                    add("key",json!({"key":"Enter"}),None,inactive);
                    add("move",json!({}),None,None);
                }
                "option"=>add("key",json!({"key":"Escape"}),None,None),
                "list"|"background"=>for dy in [22,-22] { add("scroll",json!({"dx":0,"dy":dy}),None,None); },
                "drag"=>{
                    add("down",json!({}),None,d.pressed.is_some().then_some("press active"));
                    add("up",json!({}),None,(d.pressed.as_deref()!=Some("drag")).then_some("press required"));
                }
                _=>{}
            }
        }
        actions
    }

    pub(super) fn read_scene(&self) -> Result<Value,String> {
        let rt=self.host.runtime();
        let d=rt.app();
        let mut host=rt.inspection(self.win,self.host.dpr,&json!({}))?;
        let registry=if d.legacy {
            d.scene.iter().map(|t|json!({"id":t.widget,"rect":t.clipped,"flat":true,
                "input_parent":null,"source":"canvas"})).collect::<Vec<_>>()
        } else {
            host["registrations"].as_array().cloned().ok_or("no coordinator snapshot")?
        };
        let mut nodes=vec![];
        for part in &d.parts {
            let id=d.widget(&part.name);
            let reg=registry.iter().find(|r|r["id"]==id && part.hit.is_some_and(|h|r["rect"]==json!(h)));
            let mut node=part.json(d,self.host.dpr,reg);
            if node["registered"]==true && reg.is_none() {
                return Err(format!("unverified registration {id}"));
            }
            if let Some([x,y,w,h])=part.hit {
                let top=self.probe(x+w/2.,y+h/2.,"click");
                let half=0.5/self.host.dpr;
                let mut edges=Vec::new();
                for (u,v) in [(x-half,y+h/2.),(x+half,y+h/2.),(x+w-half,y+h/2.),(x+w+half,y+h/2.),
                              (x+w/2.,y-half),(x+w/2.,y+half),(x+w/2.,y+h-half),(x+w/2.,y+h+half)] {
                    let p=self.probe(u,v,"click");
                    edges.push(json!({"x":u,"y":v,"target":p["target"],"blocker":p["blocker"]}));
                }
                node["boundaries"]=json!(edges);
                node["center"]=json!({"target":top["target"],"blocker":top["blocker"],"capture":top["capture"]});
            }
            nodes.push(node);
        }
        let overlays=if d.popup {
            let picker=d.parts.iter().find(|p|p.name=="picker").ok_or("missing popup layout")?;
            vec![json!({"id":"popup","owner":"popup","slot":"picker","rect":picker.rect,
                "policy":"modal","shield":"shield","source":"panel"})]
        } else {vec![]};
        let geometry=nodes.iter().map(|n|[&n["selector"],&n["layout_parent"],&n["rect"],&n["visible"],
            &n["hit"],&n["paint_order"],&n["clip_chain"]]).collect::<Vec<_>>();
        let revision=crate::parity::inspection::digest(&serde_json::to_vec(&geometry).map_err(|e|e.to_string())?);
        let history=host["events"].take();
        Ok(json!({"nodes":nodes,"registrations":registry,"overlays":overlays,"layout":host["layout"],
            "layout_revision":revision,"window":self.win.get(),"framework_revision":host["revision"],
            "composition_id":host["frame_id"],"framework_events":history,"events_lost":host["dropped_events"],"actions":self.actions(),
            "clock_ms":d.now,"idle":d.motion_since.is_none(),"source":if d.legacy {"canvas"}else{"coordinator"},
            "resources":{"font":"sans-serif","images":[],"theme":d.theme,"accent":d.accent},
            "unavailable":{"physical_font_file":"font fallback has no stable file identity",
                "system_pointer":"virtual input only","wall_time":"logical clock only"}}))
    }
}
