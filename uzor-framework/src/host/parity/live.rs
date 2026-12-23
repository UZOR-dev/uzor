//! Read-only DevControl projection. Keep raw text and clipboard contents out of traces.
use crate::{App, InputEvent, ImeInput, KeyState, PointerInput, Runtime, Spec, TouchInput,
    WindowId, WindowInput};
use serde_json::{Value,json};
use std::sync::atomic::{AtomicUsize, Ordering};

pub(crate) fn session_id() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    #[cfg(not(target_arch = "wasm32"))]
    let process = format!("{}-{}",std::process::id(),std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
    #[cfg(target_arch = "wasm32")]
    let process = "wasm".to_owned();
    format!("{process}-{}",NEXT.fetch_add(1,Ordering::Relaxed))
}

pub(crate) fn safe_event(input: &InputEvent) -> Value {
    let point = |kind, phase, p:crate::Point| json!({"kind":kind,"phase":phase,"x":p.x,"y":p.y});
    match input {
        InputEvent::Pointer(p) => match p {
            PointerInput::Moved{pos,..} => point("pointer","moved",*pos),
            PointerInput::Down{pos,button,..}|PointerInput::Up{pos,button,..} => {
                let mut v=point("pointer",if matches!(p,PointerInput::Down{..}) {"down"} else {"up"},*pos);
                v["button"]=json!(format!("{button:?}"));
                v
            }
            PointerInput::Cancelled => json!({"kind":"pointer","phase":"cancelled"}),
            PointerInput::Left => json!({"kind":"pointer","phase":"left"}),
            PointerInput::Entered => json!({"kind":"pointer","phase":"entered"}),
            PointerInput::RawDelta{dx,dy} => json!({"kind":"pointer","phase":"delta","dx":dx,"dy":dy}),
        },
        InputEvent::Touch(t) => {
            let (id,mut v)=match t {
                TouchInput::Start{pos,id} => (id,point("touch","start",*pos)),
                TouchInput::Move{pos,id} => (id,point("touch","move",*pos)),
                TouchInput::End{pos,id} => (id,point("touch","end",*pos)),
                TouchInput::Cancel{id} => (id,json!({"kind":"touch","phase":"cancel"})),
            };
            v["contact"]=json!(id);
            v
        }
        InputEvent::Wheel(w) => json!({"kind":"wheel","x":w.pos.x,"y":w.pos.y,"delta":format!("{:?}",w.delta)}),
        InputEvent::Key(k) => json!({"kind":if k.text.is_some() {"text"} else {"key"},
            "phase":match k.state { KeyState::Down=>"down",KeyState::Up=>"up",KeyState::Repeat=>"repeat" }}),
        InputEvent::Ime(i) => json!({"kind":"ime","phase":match i {
            ImeInput::Enabled=>"enabled", ImeInput::Disabled=>"disabled",
            ImeInput::Preedit{..}=>"preedit", ImeInput::Commit(_)=>"commit",
        }}),
        InputEvent::Window(WindowInput::Focused(f)) => json!({"kind":"window","phase":"focused","flag":f}),
        InputEvent::Paste(_) => json!({"kind":"paste"}),
        InputEvent::Drop(_) => json!({"kind":"drop"}),
        InputEvent::Clipboard(_) | InputEvent::ClipboardImage(_) => json!({"kind":"clipboard"}),
        _ => Value::Null,
    }
}

pub(crate) fn rect(r: uzor::Rect) -> [f64;4] { [r.x,r.y,r.width,r.height] }

pub(crate) fn snapshot<S:Spec,A:App<Spec=S>>(rt:&Runtime<S,A>, win:WindowId, dpr:f64,
                                            params:&Value) -> Result<Value,String> {
    if params.get("version").is_some_and(|v|v!=1) { return Err("unsupported inspection version".into()); }
    let capabilities = ["nodes","registrations","layout","overlays","routes","probe"];
    let op = params["op"].as_str().unwrap_or("inspect");
    if op == "capabilities" { return Ok(json!({"version":1,"capabilities":capabilities})); }
    if !matches!(op,"inspect"|"probe") { return Err("inspection is read-only".into()); }
    let snap = rt.snapshot();
    let w = snap.window(win).ok_or("missing window")?;
    let tree = crate::automation::tree(rt,win);
    let mut nodes = Vec::new();
    let mut widgets = vec![];
    for widget in &tree.widgets {
        let id = widget.id.as_str();
        let data = tree.a11y.nodes().iter().find(|n| n.id == widget.id);
        let mut item = rt.inspection_widget(win,widget);
        item["role"] = json!(data.map(|n| format!("{:?}",n.role)).unwrap_or_else(|| format!("{:?}",widget.kind)));
        item["label"] = json!(data.filter(|n| !n.masked).map(|n| &n.name));
        item["enabled"] = json!(data.map(|n| !n.disabled));
        item["masked"] = json!(data.map(|n| n.masked));
        item["selector"] = json!(id);
        item["dpr"] = json!(dpr);
        widgets.push(item.clone());
        nodes.push(item);
    }
    for n in tree.a11y.nodes() {
        if tree.widgets.iter().any(|w| w.id == n.id) { continue; }
        nodes.push(json!({"id":n.id.as_str(),"selector":n.id.as_str(),"role":format!("{:?}",n.role),
            "label":(!n.masked).then_some(&n.name),"masked":n.masked,"enabled":!n.disabled,
            "rect":rect(n.bounds),"dpr":dpr,"registered":false,"layout_parent":null,"input_parent":null,
            "accessible_children":n.children.iter().map(|id| id.as_str()).collect::<Vec<_>>()}));
    }
    let leaves = w.dock.leaves.iter().map(|l| json!({"id":format!("{:?}",l.leaf),"rect":rect(l.rect),
        "visible":!l.hidden,"active":l.active_tab,"panels":l.panels.iter().map(|p|
        json!({"slot":p.index,"component":p.type_id})).collect::<Vec<_>>() })).collect::<Vec<_>>();
    let overlays = w.overlays.iter().map(|o| json!({"slot":o.slot.0,"kind":format!("{:?}",o.kind),
        "modal":o.modal,"rect":rect(o.rect),"scope_depth":o.scope_depth})).collect::<Vec<_>>();
    let mut out = rt.inspection_history(win);
    out["version"] = json!(1);
    out["capabilities"] = json!(capabilities);
    out["nodes"] = Value::Array(nodes);
    out["registrations"] = Value::Array(widgets);
    out["overlays"] = Value::Array(overlays);
    out["dock_revision"] = json!(w.dock.dock_rev.get());
    out["revision"] = json!(snap.revision.get());
    out["viewport"] = json!(rect(w.geometry.viewport));
    out["layout"] = json!({"leaves":leaves,"chrome":{"rect":rect(w.chrome.rect),"visible":w.chrome.visible},
        "edges":w.edges.iter().map(|e|json!({"slot":format!("{:?}",e.id),"rect":rect(e.rect),"visible":e.visible})).collect::<Vec<_>>(),
        "separators":w.dock.separators.iter().map(|s|json!({"index":s.index,"rect":rect(s.rect)})).collect::<Vec<_>>(),
        "floating":w.dock.floating.iter().map(|f|json!({"id":format!("{:?}",f.id),"rect":rect(f.rect)})).collect::<Vec<_>>()});
    let geometry=serde_json::to_vec(&[&out["layout"],&out["registrations"],&out["overlays"],&out["viewport"]])
        .map_err(|e|e.to_string())?;
    out["layout_revision"]=json!(super::inspection::digest(&geometry));
    out["interaction"] = json!({"capture":rt.captured_widget(win),"captured":w.input.captured,
        "hover":w.input.hovered.as_ref().map(|id|id.as_str()),"press":w.input.pressed.as_ref().map(|id|id.as_str()),
        "focus":w.input.focused.as_ref().map(|id|id.as_str()),"cursor":format!("{:?}",w.cursor)});
    out["unavailable"] = json!({"binding":"requires guest declaration","layout_parent":"no widget layout ancestry in flat registry",
        "local_rect":"no transform metadata","padding":"requires component layout",
        "margin":"requires component layout","visible":"widget registry stores hit bounds only",
        "paint_order":"not recorded by this app","clip_chain":"requires guest layout metadata",
        "effects":"requires guest recorder","actions":"no guest permission","selectors":"widget IDs are local unless a guest supplies stable keys"});
    if op=="probe" {
        let points = params["points"].as_array().filter(|v|v.len()<=4096).ok_or("bad probe batch")?;
        let mut probes = vec![];
        for p in points {
            probes.push(rt.inspection_probe(win,super::number(p,"x")?,super::number(p,"y")?,super::string(p,"kind")?));
        }
        out["probes"] = Value::Array(probes);
    }
    Ok(out)
}
