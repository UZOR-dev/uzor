//! Optional parity v1 extension. A snapshot never injects input or advances time.
use super::{Lab, SIDES, live, offscreen, string};
use serde_json::{Value,json};
use std::collections::{BTreeMap,BTreeSet};
use uzor::render::Painter;

const FEATURES:&[&str]=&["nodes","routes","frames","actions","slots","clock","probe","reset","selectors","effects"];

pub(super) fn digest(bytes:&[u8])->String {
    let n=bytes.iter().fold(0xcbf29ce484222325u64,|acc,&b| (acc ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{n:016x}")
}

pub(super) struct Inspection {
    pub session:String,
    pub first_delivery:Value,
    features:Vec<&'static str>,
    max:usize,
    frames:Vec<Value>,
    files:BTreeMap<String,Vec<u8>>,
    dropped:usize,
    findings:Vec<Value>,
    last_changed:[usize;2],
    last_input:usize,
    gpu:Value,
    #[cfg(all(feature="parity-gpu",not(target_arch="wasm32")))]
    hardware:Option<super::hardware::Hardware>,
}

fn actions(guest:&dyn super::Guest)->Vec<Value> {
    if guest.capabilities().contains(&"actions") {guest.allowed_actions()} else {vec![]}
}

impl Lab {
    fn available(&self)->Vec<&'static str> {
        FEATURES.iter().copied().filter(|n|self.pair.iter().all(|g|g.capabilities().contains(n))).collect()
    }

    pub(super) fn capabilities(&self)->Value {
        let mut reply=json!({"version":1,"op":"capabilities","inspection":{"version":1,
            "capabilities":self.available(),"loaded":self.pair.len()==2,
            "gpu_compiled":cfg!(all(feature="parity-gpu",not(target_arch="wasm32"))),
            "limits":{"events":512,"frames":128,"points":4096},"clock":"logical_ms",
            "policy":"explicit synthetic actions only"}});
        if let Some(i)=&self.inspection {reply["inspection"]["session_id"]=json!(i.session);}
        for (k,g) in SIDES.iter().zip(&self.pair) {
            reply[*k]=json!({"capabilities":g.capabilities(),"actions":actions(g.as_ref())});
        }
        reply
    }

    pub(super) fn enable_inspection(&mut self)->Result<(),String> {
        let opt=&self.case["inspection"];
        if opt.is_null() || opt==false {return Ok(());}
        if opt!=true && (!opt.is_object() || opt["version"]!=1) {return Err("unknown inspection version".into());}
        let mut features=self.available();
        if !features.contains(&"nodes") {return Err("guest layout evidence unavailable".into());}
        let record=opt["frames"]!=false;
        if record && !features.contains(&"frames") {return Err("guest cannot provide frames".into());}
        if !record { features.retain(|f|*f!="frames"); }
        if let Some(required)=opt.get("required") {
            for r in required.as_array().ok_or("invalid required capabilities")? {
                if !features.iter().any(|&v|Some(v)==r.as_str()) {return Err(format!("missing required capability {r}"));}
            }
        }
        let max=match opt.get("max_frames") {
            Some(m)=>m.as_u64().filter(|n|(1..=128).contains(n)).ok_or("invalid frame limit")? as usize,
            None=>64,
        };
        let request=opt["gpu"].as_str().unwrap_or("off");
        if !matches!(request,"off"|"required"|"fallback-only") {return Err("unknown hardware request".into());}
        let mut state=Inspection{session:live::session_id(),first_delivery:Value::Null,features,max:if record {max}else{0},
            frames:vec![],files:BTreeMap::new(),dropped:0,findings:vec![],last_changed:[0;2],last_input:0,
            gpu:json!({"requested":request,"status":"off"}),
            #[cfg(all(feature="parity-gpu",not(target_arch="wasm32")))]
            hardware:None};
        if request!="off" {
            if !record {return Err("GPU verification needs frames".into());}
            #[cfg(all(feature="parity-gpu",not(target_arch="wasm32")))]
            let failure = match super::hardware::Hardware::open(request=="fallback-only") {
                Ok(hw)=>{
                    state.gpu=hw.metadata.clone();
                    state.gpu["requested"]=json!(request);
                    state.hardware=Some(hw);
                    None
                }
                Err(reason)=>Some(reason),
            };
            #[cfg(not(all(feature="parity-gpu",not(target_arch="wasm32"))))]
            let failure=Some("hardware URX capture was not compiled for this worker".to_owned());
            if let Some(reason)=failure {
                state.gpu=json!({"requested":request,"status":"incomplete","reason":reason});
                self.missing.push(reason);
            }
        }
        self.inspection=Some(state);
        self.sample("__initial__",None)
    }

    pub(super) fn authorize(&self,req:&Value)->Result<(Value,String),String> {
        let Some(i)=&self.inspection else {return Err("denied: inspection is disabled".into())};
        let selector=string(req,"selector").map_err(|_|"denied: missing selector")?;
        let method=string(req,"method").map_err(|_|"denied: missing method")?;
        let side=match req.get("side") {
            Some(s)=>s.as_str().ok_or("denied: invalid side")?,None=>"both",
        };
        if !i.features.contains(&"actions") || !matches!(side,"a"|"b"|"both") ||
            !matches!(method,"click"|"move"|"down"|"up"|"key"|"type"|"scroll") {
            return Err("denied: unsupported guest action".into());
        }
        let mut params=req.get("params").cloned().unwrap_or_else(||json!({}));
        if !params.is_object() { return Err("denied: invalid parameters".into()); }
        for (&key,g) in SIDES.iter().zip(&self.pair) {
            if side!=key && side!="both" {continue;}
            let permitted=actions(g.as_ref()).into_iter().filter(|a| a["selector"]==selector &&
                a["method"]==method && a["params"]==params && a["allowed"]==true &&
                a["synthetic"]==true && (a["effect"].is_null() || a["effect"]=="save")).count();
            if permitted!=1 {return Err(format!("denied: {key} has no unique permission for this action"));}
        }
        if method=="type" {params["focused_target"]=json!(selector);}
        params["target"]=json!(selector);
        Ok((json!({"id":format!("action-{}",self.events.len()+1),"method":method,
            "params":params,"mode":"semantic","dt_ms":0}),side.into()))
    }

    /// Recorded relative PNG paths and encoded bytes. The file runner owns output paths.
    pub fn inspection_files(&self)->impl Iterator<Item=(&str,&[u8])> {
        self.inspection.iter().flat_map(|i|i.files.iter().map(|(k,v)|(k.as_str(),v.as_slice())))
    }

    pub(super) fn sample(&mut self,step:&str,before:Option<[Value;2]>)->Result<(),String> {
        let Some(state)=self.inspection.as_mut() else {return Ok(())};
        let seq=self.events.len();
        let event=self.events.last_mut();
        let now=event.as_ref().and_then(|e|e["t_ms"].as_u64()).unwrap_or(self.clocks[0]);
        let phase=event.as_ref().and_then(|e|e["input"]["method"].as_str()).unwrap_or("initial").to_string();
        let timer=matches!(phase.as_str(),"wait"|"advance");
        if !timer {state.last_input=seq;}
        let a=self.pair[0].inspection()?;
        let b=self.pair[1].inspection()?;
        let scene=[&a,&b];
        if scene.iter().any(|side|side["events_lost"].as_u64().unwrap_or(0)>0) {
            return Err("truncated kernel event trace".into());
        }
        let first_new=state.findings.len();
        layout_findings(&a,&b,seq,step,&mut state.findings)?;
        let mut clipped=false;
        if state.max>0 {
            let frame_id=state.frames.len();
            if frame_id>=state.max {
                state.dropped+=1;
                clipped=true;
            } else {
                let mut frame=json!({"step_id":step,"seq":seq,"t_ms":now,"frame_id":frame_id,
                    "phase":phase,"cause_seq":state.last_input,"clock":"logical_ms","clocks":self.clocks,
                    "dpr":self.dpr,"size":[self.width,self.height],"backend":"urx-cpu",
                    "source":"offscreen","presentation":null,"alpha":"straight","color_space":"sRGB",
                    "cursor":"separate","idle":a["idle"]==true && b["idle"]==true});
                let mut images=vec![];
                #[allow(unused_mut)]
                let mut hardware_images:Vec<Vec<u8>>=vec![];
                for (idx,key) in SIDES.iter().enumerate() {
                    let ctx=paint_scene(self.pair[idx].as_ref(),self.width,self.height,self.dpr);
                    let pixels=offscreen::straight_rgba(&offscreen::rasterize(&ctx,[0;4])?);
                    let hash=digest(&pixels);
                    let output=format!("frame-{frame_id:03}-{key}.png");
                    let changed=state.frames.last().is_none_or(|old|old["hash"][key]!=hash);
                    if changed {state.last_changed[idx]=frame_id;}
                    frame["hash"][key]=json!(hash);
                    frame["changed"][key]=json!(changed);
                    frame["layout_revision"][key]=scene[idx]["layout_revision"].clone();
                    frame["cursor_state"][key]=self.pair[idx].observe()["interaction"]["cursor"].clone();
                    frame["scene_id"][key]=json!(format!("{}-{frame_id}-{key}",state.session));
                    frame["commands"][key]=json!(ctx.scene().len());
                    frame[*key]=json!(output);
                    state.files.insert(output,offscreen::encode_rgba_png(&pixels,self.width,self.height)?);
                    #[cfg(all(feature="parity-gpu",not(target_arch="wasm32")))]
                    if let Some(hw)=&mut state.hardware {
                        match hw.draw(&ctx) {
                            Ok(gpu)=>{
                                let path=format!("frame-{frame_id:03}-gpu-{key}.png");
                                frame[format!("gpu_{key}")]=json!(path);
                                frame["cpu_gpu"][key]=delta(&pixels,&gpu);
                                state.files.insert(path,offscreen::encode_rgba_png(&gpu,self.width,self.height)?);
                                hardware_images.push(gpu);
                            }
                            Err(e)=>{
                                state.gpu["status"]=json!("incomplete");
                                state.gpu["reason"]=json!(e);
                                state.hardware=None;
                                self.missing.push(e);
                            }
                        }
                    }
                    images.push(pixels);
                }
                if state.files.values().map(Vec::len).sum::<usize>()>96*1024*1024 {
                    state.dropped+=1;
                    return Err("frame byte budget exceeded".into());
                }
                frame["cpu_pair"]=delta(&images[0],&images[1]);
                if hardware_images.len()==2 { frame["gpu_pair"]=delta(&hardware_images[0],&hardware_images[1]); }
                frame["last_change"]=json!(state.last_changed);
                let mut stable=frame_id.checked_sub(1);
                if let Some(prev)=state.frames.last() {
                    if prev["cause_seq"]==state.last_input {
                        stable=prev["last_stable_frame"].as_u64().map(|n|n as usize);
                    }
                    if timer && prev["idle"]==true && frame["idle"]==true &&
                        (frame["changed"]["a"]==true || frame["changed"]["b"]==true) {
                        state.findings.push(json!({"seq":seq,"step_id":step,"selector":"settings",
                            "kind":"movement_at_rest","prior_frame":frame_id-1,"frame_id":frame_id,
                            "a":frame["changed"]["a"],"b":frame["changed"]["b"]}));
                    }
                }
                frame["last_stable_frame"]=json!(stable);
                for key in SIDES {
                    let first=state.frames.iter().find(|f| f["cause_seq"]==state.last_input && f["changed"][key]==true);
                    frame["first_change"][key]=if let Some(f)=first {f["frame_id"].clone()}
                        else if frame["changed"][key]==true {json!(frame_id)} else {Value::Null};
                }
                let motion=if timer && frame_id>0 && frame["changed"]["a"]!=frame["changed"]["b"] {
                    Some("motion")
                } else if frame["cpu_pair"]["changed"]!=0 {Some("pixels")}
                else if frame["gpu_pair"]["changed"].as_u64().is_some_and(|n|n>0) {Some("gpu_pixels")}
                else {None};
                if let Some(kind)=motion {
                    state.findings.push(json!({"kind":kind,"selector":"settings","step_id":step,
                        "seq":seq,"cause_seq":state.last_input,"frame_id":frame_id,
                        "prior_frame":frame_id.checked_sub(1),"a":frame["hash"]["a"],"b":frame["hash"]["b"]}));
                }
                state.frames.push(frame);
            }
        }
        if let (Some(e),Some(prev))=(event,before) {
            e["event_id"]=json!(format!("{}-{seq}",state.session));
            e["phase_ms"]=json!({"dispatch":now,"composed":now});
            e["frame_id"]=if clipped {Value::Null} else {json!(state.frames.len().checked_sub(1))};
            for (idx,key) in SIDES.iter().enumerate() {
                let old=&prev[idx];
                let cur=&mut e[*key];
                let start=old["effects"]["items"].as_array().map_or(0,Vec::len);
                let effects=cur["effects"]["items"].as_array().and_then(|v|v.get(start..)).ok_or("effect log lost entries")?;
                cur["transition"]=json!({"focus":[old["interaction"]["focus"],cur["interaction"]["focus"]],
                    "capture":[old["interaction"]["capture"],cur["interaction"]["capture"]],
                    "overlays":[old["interaction"]["overlays"],cur["interaction"]["overlays"]],
                    "effects":effects,"layout_revision":scene[idx]["layout_revision"]});
                if timer {cur["route"]=json!({"target":null,"widget":null,"path":["clock"],
                    "layer":"clock","consumed":false,"blocked":false,"blocker":null,"capture":cur["interaction"]["capture"]});}
            }
        }
        if self.first.is_null() && state.findings.len()>first_new && !self.interactive {
            let finding=&state.findings[first_new];
            self.first=json!({"step_id":step,"seq":seq,"field":format!("inspection.{}",finding["kind"].as_str().unwrap_or("layout")),
                "selector":finding["selector"],"expected":finding["expected"],"a":finding["a"],"b":finding["b"],
                "input":self.events.last().map(|e|&e["input"])});
        }
        if self.first["seq"]==seq && !self.first.is_null() {
            self.first["frame_id"]=json!(if clipped {None}else{state.frames.len().checked_sub(1)});
            self.first["prior_frame"]=json!(state.frames.len().checked_sub(2));
            self.first["cause_seq"]=json!(state.last_input);
        }
        Ok(())
    }

    pub(super) fn inspection_report(&mut self,out:&mut Value) {
        let Some(i)=&self.inspection else {return};
        let last=i.frames.last();
        let mut metadata=json!({"version":1,"session_id":i.session,"capabilities":i.features,
            "process_id":process_id(),"findings":i.findings,"first_delivery":i.first_delivery,"truncated":i.dropped!=0,
            "dropped_frames":i.dropped,"max_frames":i.max,"gpu":i.gpu,"clock":"logical_ms",
            "idle_criterion":"no scheduled guest motion","input":"uzor-dev-virtual",
            "effects":"synthetic recorder","cursor":"separate","suppressed":["virtual cursor"],
            "frame_id":last.map(|f|&f["frame_id"]),"seq":self.events.len(),
            "allowed_values":{"value":["25"],"scroll_dy":[22,-22]}});
        if i.dropped>0 && !self.missing.iter().any(|s|s=="truncated frame sequence") {
            self.missing.push("truncated frame sequence".into());
        }
        for (idx,key) in SIDES.iter().enumerate() {
            match self.pair[idx].inspection() {
                Ok(snapshot)=>{
                    if let (Some(dst),Some(src))=(out[*key].as_object_mut(),snapshot.as_object()) {
                        dst.extend(src.clone());
                    }
                    let side=&mut out[*key];
                    side["seq"]=json!(self.events.len());
                    side["t_ms"]=json!(self.clocks[idx]);
                    side["session_id"]=json!(i.session);
                    side["window_id"]=json!(format!("{}-{key}-{}",i.session,side["window"]));
                    side["frame_id"]=metadata["frame_id"].clone();
                    if let Some(frame)=last {
                        if i.dropped==0 && frame["hash"][key]!=out["pixels"]["frame_ids"][idx] &&
                            !self.missing.iter().any(|s|s=="stale frame") { self.missing.push("stale frame".into()); }
                    }
                }
                Err(e)=>if !self.missing.contains(&e) {self.missing.push(e);},
            }
        }
        // Tie each cause to the first visual response, including a delayed one.
        for e in out["events"].as_array_mut().into_iter().flatten() {
            if let Some(end)=i.frames.iter().rev().find(|f|f["cause_seq"]==e["seq"]) {
                e["first_change"]=end["first_change"].clone();
                e["last_stable_frame"]=end["last_stable_frame"].clone();
            }
        }
        metadata["idle"]=json!(out["a"]["idle"]==true && out["b"]["idle"]==true);
        out["inspection"]=metadata;
        out["frames"]=json!(i.frames);
        out["first"]=self.first.clone();
    }
}

fn process_id()->Option<u32> {
    #[cfg(not(target_arch="wasm32"))]
    { Some(std::process::id()) }
    #[cfg(target_arch="wasm32")]
    { None }
}

fn paint_scene(g:&dyn super::Guest,w:u32,h:u32,dpr:f64)->uzor_render_urx::UrxRenderContext {
    let mut ctx=uzor_render_urx::UrxRenderContext::new(dpr);
    ctx.begin_frame(w,h);
    ctx.scale(dpr,dpr);
    g.paint(&mut ctx);
    ctx
}

fn delta(a:&[u8],b:&[u8])->Value {
    let mut changed=0usize;
    let mut max=0;
    for (a,b) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        let d=a.iter().zip(b).map(|(x,y)|x.abs_diff(*y)).max().unwrap_or(0);
        if d>0 {changed+=1;}
        max=max.max(d);
    }
    json!({"changed":changed,"max_delta":max,"pixels":a.len()/4,"threshold":0})
}

// Compare semantic anchors across guests. Widget IDs are only unique within one side.
fn layout_findings(a:&Value,b:&Value,seq:usize,step:&str,out:&mut Vec<Value>)->Result<(),String> {
    let mut add=|kind:&str,sel:&str,x:&Value,y:&Value| {
        if out.last().is_some_and(|f| f["kind"]==kind && f["selector"]==sel &&
            &f["a"]==x && &f["b"]==y) {return;}
        out.push(json!({"seq":seq,"step_id":step,"kind":kind,"selector":sel,"a":x,"b":y}));
    };
    let mut indexes=[BTreeMap::new(),BTreeMap::new()];
    let mut names=BTreeSet::new();
    for (idx,scene) in [a,b].into_iter().enumerate() {
        let nodes=scene["nodes"].as_array().filter(|v| !v.is_empty() && v.len()<=4096)
            .ok_or("missing or oversized node snapshot")?;
        let mut ids=BTreeSet::new();
        let mut regions:Vec<(&str,&Value,[f64;4])>=vec![];
        for node in nodes {
            let name=string(node,"selector")?;
            let id=string(node,"id")?;
            names.insert(name);
            let duplicate=indexes[idx].insert(name,node).is_some();
            if !ids.insert(id) || duplicate {
                let mut pair=[Value::Null,Value::Null];
                pair[idx]=json!(id);
                add("duplicate",name,&pair[0],&pair[1]);
            }
            if node["registered"]!=true || !node["blocker"].is_null() ||
                node["overlay_policy"]=="modal" || !node["center"]["capture"].is_null() {continue;}
            if node["center"].is_object() && node["center"]["target"]!=name {
                let mut pair=[Value::Null,Value::Null];
                pair[idx]=node["center"].clone();
                add("dead_region",name,&pair[0],&pair[1]);
            }
            if let Ok([x,y,w,h])=serde_json::from_value::<[f64;4]>(node["hit"].clone()) {
                for &(other,layer,[l,t,r,b]) in &regions {
                    if layer==&node["layer"] && x<r && x+w>l && y<b && y+h>t {
                        let mut pair=[Value::Null,Value::Null];
                        pair[idx]=json!(other);
                        add("overlap",name,&pair[0],&pair[1]);
                    }
                }
                regions.push((name,&node["layer"],[x,y,x+w,y+h]));
            }
        }
    }
    for name in names {
        match (indexes[0].get(name),indexes[1].get(name)) {
            (Some(x),Some(y))=>{
                for (field,kind) in [("layout_parent","parent"),("role","role"),("binding","binding"),
                    ("rect","geometry"),("clip_chain","clip"),("visible","clip"),("hit","hit"),
                    ("enabled","dead_region"),("paint_order","reordered"),("blocker","blocker"),
                    ("overlay_owner","overlay"),("scroll","scroll")] {
                    if x[field]!=y[field] { add(kind,name,&x[field],&y[field]); break; }
                }
            }
            (x,y)=>add(if x.is_some() {"missing"} else {"added"},name,&json!(x.is_some()),&json!(y.is_some())),
        }
    }
    Ok(())
}
