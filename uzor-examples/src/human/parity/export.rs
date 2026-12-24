//! Boring and the standalone binary share this one-shot, headless path.
//! Dispatch through Dev just like the native controls, including cursor setup.
use super::{fw, guest, Mount, PageSpec, Source, Viewer};
use fw::{HeadlessHost,automation::{AutoCmd,AutoReply}};
use serde_json::{json, Value};
use std::future::Future;
use std::io::Write;
use std::path::Path;
use std::task::{Context,Poll,Waker};
use std::time::Duration;

type Host = HeadlessHost<PageSpec,Viewer>;

fn call(host:&mut Host, cmd:AutoCmd) -> Result<AutoReply,String> {
    let (client,port) = fw::automation::channel();
    let mut reply = std::pin::pin!(client.call_async(cmd,Duration::from_secs(30)));
    host.serve_automation(&port,0.);
    match reply.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(Ok(r)) => Ok(r),
        _ => Err("missing Dev reply".into()),
    }
}

fn save(dir:&Path, file:&str, data:&[u8]) -> Result<(),String> {
    std::fs::File::create_new(dir.join(file)).and_then(|mut f|f.write_all(data))
        .map_err(|e|format!("{file}: {e}"))
}

fn cells(v:&Value) -> Result<&Value,String> {
    let valid = v.as_array().is_some_and(|rows| (1..=256).contains(&rows.len())
        && rows.iter().all(|row|row.as_str().is_some_and(|s|s.len()<=4096 && !s.contains(['\n','\r']))));
    if valid {Ok(v)} else {Err("missing or invalid terminal cells".into())}
}

struct Bundle<'a> {
    dir:&'a Path,
    frames:Vec<Value>,
    remaining:usize,
    seq:usize,
}

impl Bundle<'_> {
    fn write(&mut self, data:&[u8], name:&str) -> Result<(),String> {
        self.remaining = self.remaining.checked_sub(data.len()).ok_or("frame budget exceeded")?;
        save(self.dir,name,data)
    }

    fn observe(&mut self, app:&Viewer) -> Result<(),String> {
        let s=&app.session;
        let r=&s.report;
        let i=self.frames.len();
        if let Some(reason)=guest::missing_reason(r) {return Err(reason);}
        if s.position()!=i { return Err("guest did not advance one step".into()); }
        if !r["missing"].as_array().is_some_and(Vec::is_empty) || r["truncated"]==true
            || ["a","b"].iter().any(|side| !r[*side]["state"].is_object()
                || !r[*side]["interaction"].is_object() || r[*side]["truncated"]==true
                || r[*side]["missing"].as_array().is_some_and(|v|!v.is_empty())) {
            return Err("guest reported incomplete observations".into());
        }
        let dpr=s.case["viewport"]["dpr"].as_f64().unwrap();
        let size=s.viewport.map(|v|(v*dpr).round() as u32);
        if s.size!=(size[0],size[1]) || r.get("dpr").is_some_and(|v|v.as_f64()!=Some(dpr)) {
            return Err("guest physical size or DPR disagrees with device".into());
        }
        let events=r["events"].as_array().ok_or("missing events")?;
        let step_id=if i==0 { json!("__load__") } else { s.case["steps"][i-1]["id"].clone() };
        if events.len()>512 || (i==0 && !events.is_empty()) || (i>0 && events.len()<=self.seq)
            || events.iter().enumerate().skip(self.seq).any(|(n,e)|e["seq"]!=n+1 || e["step_id"]!=step_id
                || !e["t_ms"].is_u64() || !e["a"].is_object() || !e["b"].is_object()) {
            return Err("missing or inconsistent checkpoint events".into());
        }
        self.seq=events.len();
        let time=events.last().map_or(&s.case["initial_ms"],|e|&e["t_ms"]);
        let mut f=json!({"step_id":step_id,"seq":self.seq,"t_ms":time,"focus":s.focus(),
            "session_id":s.id,"status":r["status"],"identity":r["identity"],
            "hits_changed":r["hits"]["changed"],"pixels_changed":r["pixels"]["changed"]});
        let changed=r["hits"]["changed"].as_u64().unwrap_or(0)>0;
        if changed {
            let hits=&r["hits"];
            let point=hits["examples"].get(0).ok_or("missing first hit difference")?;
            if !hits["sampled"].is_u64() || !point["x"].is_number() || !point["y"].is_number()
                || point.get("a").is_none() || point.get("b").is_none() || app.frame("hits").is_none(){
                return Err("missing changed hit map or sample count".into());
            }
            f["hit_summary"]=json!({"changed":hits["changed"],"sampled":hits["sampled"],"examples":[point]});
        }
        if r.get("cells_a").is_some() || r.get("cells_b").is_some() {
            for key in ["cells_a","cells_b"] { f[key]=cells(&r[key])?.clone(); }
            self.remaining=self.remaining.checked_sub(f.to_string().len()).ok_or("frame budget exceeded")?;
        }
        if app.frame("a").is_some() || app.frame("b").is_some() || !f["cells_a"].is_array() || changed {
            for layer in guest::LAYERS {
                let Some(bytes)=app.frame(layer) else {
                    if matches!(layer,"a"|"b") { return Err(format!("missing guest plane {layer}")); }
                    continue;
                };
                if i!=s.total() && (layer=="pixels" || (layer=="hits" && !changed)) {continue;}
                let name=if i==s.total() {format!("{layer}.png")} else {format!("{i:03}-{layer}.png")};
                self.write(&fw::offscreen::encode_rgba_png(bytes,s.size.0,s.size.1)?,&name)?;
                f[layer]=name.into();
            }
        }
        self.frames.push(f);
        Ok(())
    }

    fn run(&mut self, open:Mount, case:Value, report:&mut Value) -> Result<(),String> {
        let app=Viewer::new(open,vec![Source::Embedded(case)])?;
        let config=app.config();
        let (mut h,_)=Host::new(app,config);
        for _ in 0..4 {h.advance(0.02);}
        let AutoReply::Cursor{window,enabled:true,..}=call(&mut h,AutoCmd::Cursor{win:None,visible:Some(true)})?
            else {return Err("Uzor Dev cursor is disabled".into())};
        let total=h.runtime().app().session.total();
        if !(1..=512).contains(&total) {return Err("expected 1 to 512 steps".into());}
        for i in 0..=total {
            if i!=0 {
                match call(&mut h,AutoCmd::DevRpc{method:"app-command".into(),params:json!({"cmd":{"id":"step"}})})? {
                    AutoReply::DevRpc(Some(Ok(_)))=>{},
                    AutoReply::DevRpc(Some(Err(e)))=>return Err(e),
                    _=>return Err("Dev step unavailable".into()),
                }
            }
            let app=h.runtime().app();
            if app.window!=Some(window) {return Err("Dev window identity changed".into());}
            *report=app.session.report.clone();
            report["hus"]=app.evidence();
            report["hus"]["cursor_enabled"]=true.into();
            report["hus"]["capture"]=json!({"scope":"load-and-step-ends","within_step_frames":false,
                "limit_bytes":128<<20,"host":"framework-headless"});
            self.observe(app)?;
        }
        if report["interactive"]==true {return Err("interactive run".into());}
        match report["status"].as_str() {
            Some("fail") if report["first"].is_object()=>{},
            Some("pass") if report["first"].is_null()=>{
                if report["hus"]["earliest"].is_object() {
                    report["first"]=report["hus"]["earliest"].clone();
                    report["status"]="fail".into();
                }
            }
            _=>return Err("missing or contradictory guest verdict".into()),
        }
        Ok(())
    }
}

/// Run one portable case. Only the caller supplies the mount and export path.
/// A completed export can carry any v1 verdict, including incomplete.
pub fn replay(open:Mount, source:Source, dir:&Path) -> Result<Value,String> {
    std::fs::create_dir_all(dir).map_err(|e|e.to_string())?;
    if std::fs::read_dir(dir).map_err(|e|e.to_string())?.next().is_some() {
        return Err("export requires a new or empty directory".into());
    }
    let mut report=json!({"version":1,"case_id":null,"position":0,"total":0,"status":"incomplete",
        "first":null,"missing":[],"events":[],"a":null,"b":null,"width":0,"height":0});
    let mut bundle=Bundle{dir,frames:Vec::new(),remaining:128<<20,seq:0};
    let result=source.read().and_then(|case|{
        report["case_id"]=case["id"].clone();
        save(dir,"case.json",&serde_json::to_vec_pretty(&case).map_err(|e|e.to_string())?)?;
        bundle.run(open,case,&mut report)
    });
    if let Err(message)=result {
        report["status"]="incomplete".into();
        if !report["missing"].is_array() {report["missing"]=json!([]);}
        let missing=report["missing"].as_array_mut().unwrap();
        if !missing.iter().any(|m|m==message.as_str()) {missing.push(message.into());}
    }
    report["frames"]=bundle.frames.into();
    save(dir,"report.json",&serde_json::to_vec_pretty(&report).map_err(|e|e.to_string())?)?;
    Ok(report)
}
