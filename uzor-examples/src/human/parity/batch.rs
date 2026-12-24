//! One mutating Dev command on the live Viewer. The same Session owns the
//! reset, checkpoints and independent replay. Only a slow case yields between
//! operations, before Framework's ten-second automation deadline.
use super::{Action,Session,Viewer,device,guest};
use serde_json::{Value,json};
use std::time::{Duration,Instant};

const CHECKPOINT_BYTES:usize=8<<20;
const RESPONSE_BYTES:usize=64<<20;
const SLICE_MS:u64=6000;

pub(super) struct Run {
    token:String,
    info:Value,
    next:usize,
    bytes:usize,
    started:Instant,
    calls:usize,
    phase:&'static str,
}

fn checkpoint(s:&Session,pos:usize)->Value {
    let r=&s.report;
    let events=r["events"].as_array();
    let last=events.and_then(|v|v.last());
    json!({"case_id":r["case_id"],"position":r["position"],"status":r["status"],
        "step_id":if pos==0 {json!("__reset__")}else{s.case["steps"][pos-1]["id"].clone()},
        "seq":events.map(Vec::len),"t_ms":last.map_or(&s.case["initial_ms"],|e|&e["t_ms"]),
        "frame_ids":r["pixels"]["frame_ids"],"backend":r["pixels"]["backend"],
        "hits_changed":r["hits"]["changed"],"pixels_changed":r["pixels"]["changed"],
        "missing":r["missing"],"first":r["first"]})
}

fn validate(s:&Session,pos:usize,previous:usize)->Result<(),String>{
    let r=&s.report;
    let pixels=&r["pixels"];
    if let Some(reason)=guest::missing_reason(r) {return Err(reason);}
    if r["case_id"]!=s.case["id"] || r["position"]!=pos {return Err("unexpected case or position".into());}
    if r["missing"]!=json!([]) || r["interactive"]==true || r["truncated"]==true
        || ["a","b"].iter().any(|side|!r[*side]["state"].is_object() || !r[*side]["interaction"].is_object()
            || r[*side]["truncated"]==true || r[*side]["missing"].as_array().is_some_and(|v|!v.is_empty())) {
        return Err("missing, interactive or truncated guest evidence".into());
    }
    if pixels["backend"]!="urx-cpu" || !pixels["frame_ids"].as_array().is_some_and(|ids|ids.len()==2
        && ids.iter().all(|id|id.as_str().is_some_and(|s|!s.is_empty()) || id.is_u64())) {
        return Err("expected two URX CPU frame IDs".into());
    }
    let events=r["events"].as_array().ok_or("missing events")?;
    if events.len()>512 || (pos==0 && !events.is_empty()) || (pos>0 && events.len()<=previous)
        || pixels.get("seq").is_some_and(|seq|*seq!=events.len()) {
        return Err("missing or inconsistent event sequence".into());
    }
    if pos>0 && events[previous..].iter().enumerate().any(|(i,e)|
        e["seq"]!=previous+i+1 || e["step_id"]!=s.case["steps"][pos-1]["id"] || !e["t_ms"].is_u64()){
        return Err("event does not belong to this checkpoint".into());
    }
    match r["status"].as_str(){
        Some("incomplete") if pos<s.total() && r["first"].is_null()=>(),
        Some("pass") if pos==s.total() && r["first"].is_null()=>(),
        Some("fail") if r["first"].is_object()=>(),
        _=>return Err("inconsistent or incomplete v1 verdict".into()),
    }
    Ok(())
}

// Report the original differing path without embedding a second timeline or
// duplicating multi-megabyte PNGs. The client can read the replay via hus-report.
fn mismatch(a:&Value,b:&Value,path:String)->Option<String>{
    if a==b {return None;}
    match (a,b){
        (Value::Array(l),Value::Array(r)) if l.len()==r.len()=>{
            for (i,(x,y)) in l.iter().zip(r).enumerate(){
                if x!=y{return mismatch(x,y,format!("{path}[{i}]"));}
            }
        }
        (Value::Object(l),Value::Object(r))=>{
            for (k,x) in l{
                let next=format!("{path}.{k}");
                let Some(y)=r.get(k) else{return Some(next)};
                if x!=y{return mismatch(x,y,next);}
            }
            if let Some(k)=r.keys().find(|k|!l.contains_key(*k)){return Some(format!("{path}.{k}"));}
        }
        _=>()
    }
    Some(path)
}

impl Run {
    fn start(v:&Viewer,index:usize,s:&Session,started:Instant)->Self{
        let info=json!({"version":1,"case_id":s.case["id"],"index":index,"total":s.total(),
            "session_id":s.id,"window_id":v.evidence()["window_id"],"process_id":std::process::id(),
            "checkpoints":[],"first_failure":s.load_failure,"error":null,"missing":[],
            "pending":false,"complete":false,"continuation":null,
            "replay":{"checked":false,"matched":false}});
        Self{token:String::new(),info,next:0,bytes:0,started,calls:0,phase:"load"}
    }

    fn observe(&mut self,s:&Session){
        if self.info["first_failure"].is_null(){
            self.info["first_failure"]=s.failure_at(self.phase);
        }
    }

    fn fail(&mut self,message:&str){
        self.info["complete"]=false.into();
        self.info["pending"]=false.into();
        self.info["continuation"]=Value::Null;
        self.info["missing"]=json!([message]);
        self.info["error"]=json!({"phase":self.phase,"position":self.next.min(self.info["total"].as_u64().unwrap() as usize),
            "message":message});
        if self.info["first_failure"].is_null(){self.info["first_failure"]=self.info["error"].clone();}
    }

    fn advance(&mut self,v:&mut Viewer,start:Instant,slice:Duration)->Result<Option<Value>,String>{
        let total=v.session.total();
        let initial=self.next;
        while self.next<=total {
            if (self.next!=initial || self.calls==1) && start.elapsed()>=slice {return Ok(None);}
            let pos=self.next;
            self.phase=if pos==0 {"reset"}else{"step"};
            // A live v1 checkpoint needs both CPU IDs. Ask the loopback
            // adapter for all four PNGs on the final step and replay only.
            // The same Session still executes each step in order.
            v.session.ids_only=pos<total;
            let advance=v.act(if pos==0 {Action::Reset}else{Action::Step});
            v.session.ids_only=false;
            advance?;
            let s=&v.session;
            self.observe(s);
            let cp=checkpoint(s,pos);
            self.bytes+=cp.to_string().len();
            if self.bytes>CHECKPOINT_BYTES {return Err("checkpoint budget exceeded".into());}
            let points=self.info["checkpoints"].as_array_mut().unwrap();
            let previous=points.last().and_then(|c|c["seq"].as_u64()).unwrap_or(0) as usize;
            points.push(cp);
            validate(s,pos,previous)?;
            self.next+=1;
        }
        if self.next!=initial && start.elapsed()>=slice {return Ok(None);}
        self.phase="capture";
        let mut stepped=v.captured_report(true)?;
        if guest::LAYERS.iter().any(|k|v.frame(k).is_none() || !stepped["images"][*k].is_string()){
            return Err("all four final PNG planes are required".into());
        }
        self.phase="replay";
        // Same encoder and dimensions imply identical PNGs for identical
        // guest RGBA. Avoid a second encode for ordinary-sized inputs.
        // For large planes compare the encoded images instead of copying
        // another full uncompressed set.
        let (w,h)=v.session.size;
        let saved=(u64::from(w)*u64::from(h)*16<=16<<20)
            .then(||guest::LAYERS.map(|layer|v.frame(layer).unwrap().to_vec()));
        let earliest=v.session.earliest.clone();
        let prior=self.info["checkpoints"][total-1]["seq"].as_u64().unwrap() as usize;
        let compared=(||->Result<(),String>{
            v.act(Action::Replay)?;
            validate(&v.session,total,prior)?;
            let different=if let Some(saved)=saved {
                let planes=stepped.as_object_mut().unwrap().remove("images").unwrap();
                let difference=mismatch(&stepped,&v.session.report,"report".into());
                stepped["images"]=planes;
                difference.or_else(||{
                    guest::LAYERS.into_iter().zip(saved).find_map(|(layer,bytes)|{
                        (v.frame(layer)!=Some(bytes.as_slice())).then(||format!("report.images.{layer}"))
                    })
                })
            }else{
                mismatch(&stepped,&v.captured_report(true)?,"report".into())
            };
            let replay=&v.session.report;
            self.info["replay"]=json!({"checked":true,"matched":different.is_none(),
                "frame_ids":replay["pixels"]["frame_ids"],"case_id":replay["case_id"],
                "position":replay["position"],"mismatch":different});
            if let Some(path)=different{return Err(format!("replay differs at {path}"));}
            Ok(())
        })();
        if earliest.is_object(){v.session.earliest=earliest;}
        if let Err(message)=compared{self.fail(&message);}else{self.info["complete"]=true.into();}
        Ok(Some(stepped))
    }
}

impl Viewer{
    fn batch_source(&self,cmd:&Value,name:&str)->Result<(usize,Value),String>{
        if let Some(index)=cmd.get("index"){
            let i=index.as_u64().and_then(|n|usize::try_from(n).ok()).ok_or("invalid case index")?;
            let case=self.sources.get(i).ok_or("case index out of range")?.read()?;
            if case["id"]!=name{return Err("case_id does not match selected source".into());}
            return Ok((i,case));
        }
        let mut selected=None;
        for (i,source) in self.sources.iter().enumerate(){
            let case=source.read()?;
            if case["id"]==name{
                if selected.is_some(){return Err("ambiguous case_id, supply index".into());}
                selected=Some((i,case));
            }
        }
        selected.ok_or_else(||"unknown case_id".into())
    }

    pub(super) fn interrupt_batch(&mut self,reason:&str){
        if let Some(mut run)=self.batch.take(){
            run.phase="interrupted";
            run.fail(reason);
            self.last_batch=run.info;
            self.problem=Some(reason.into());
        }
    }

    pub(super) fn run_case(&mut self,cmd:&Value)->Result<Value,String>{
        let start=Instant::now();
        if self.window.is_none() || self.pointer.down || self.pointer.owner.is_some(){
            return Err("wait for the viewer window and finish any gesture".into());
        }
        let name=cmd["case_id"].as_str().filter(|s|!s.is_empty()).ok_or("case_id is required")?;
        let fields=cmd.as_object().ok_or("expected an object")?;
        if fields.keys().any(|k|!matches!(k.as_str(),"id"|"case_id"|"index"|"images"|"continuation"|"slice_ms"|"cancel"))
            || cmd.get("images").is_some_and(|v|v!=true) {
            return Err("unexpected parameter or images disabled".into());
        }
        let slice=match cmd.get("slice_ms"){
            Some(ms)=>ms.as_u64().filter(|n|(1..=SLICE_MS).contains(n)).ok_or("invalid slice_ms")?,
            None if self.session.guest.transport()=="framework-lab"=>7600,
            None=>SLICE_MS,
        };
        let mut run=if let Some(token)=cmd.get("continuation"){
            let prior=self.batch.as_ref().ok_or("no pending run")?;
            if token!=prior.token.as_str() || prior.info["case_id"]!=name || cmd.get("index").is_some(){
                return Err("stale continuation or different case".into());
            }
            if cmd["cancel"]==true{
                self.interrupt_batch("client cancelled pending run");
                return Ok(self.last_batch.clone());
            }
            self.batch.take().unwrap()
        }else{
            if self.batch.is_some(){return Err("resume or cancel the pending run first".into());}
            if cmd.get("cancel").is_some(){return Err("cancel requires continuation".into());}
            let (index,case)=self.batch_source(cmd,name)?;
            // Read exactly once. Validate the selected file and its loaded v1
            // identity before replacing the inspectable session.
            let reuse=index==self.index && self.problem.is_none() && self.session.source==case
                && self.session.report["case_id"]==name && self.session.report["missing"]==json!([])
                && (1..=512).contains(&self.session.total());
            if reuse {
                // The initial --case is already mounted. Never rewind by
                // copying its report. The live reset below is still mandatory.
                self.playing=false;
                self.offset=0;
                self.pointer=Default::default();
                self.session.id=device::identity();
                // Discard manual and prior run observations, including any
                // at position zero. Only the original load belongs here.
                self.session.earliest=self.session.load_failure["first"].clone();
                self.generation+=1;
            }else{
                let staged=Session::mount(&self.open,case,true)?;
                if let Some(reason)=guest::missing_reason(&staged.report) {
                    // Report the rejected mount without replacing the live pair.
                    let mut r=Run::start(self,index,&staged,start);
                    r.fail(&reason);
                    r.info["calls"]=1.into();
                    r.info["elapsed_ms"]=json!(start.elapsed().as_millis());
                    r.info["reused_mount"]=false.into();
                    self.last_batch=r.info;
                    return Ok(self.last_batch.clone());
                }
                if !(1..=512).contains(&staged.total()) || staged.report["missing"]!=json!([]){
                    return Err("invalid case length or missing load evidence".into());
                }
                self.install(index,staged);
            }
            let mut r=Run::start(self,index,&self.session,start);
            r.info["reused_mount"]=reuse.into();
            r
        };
        run.calls+=1;
        run.info["pending"]=false.into();
        run.info["continuation"]=Value::Null;
        let result=run.advance(self,start,Duration::from_millis(slice));
        run.info["calls"]=run.calls.into();
        run.info["elapsed_ms"]=json!(run.started.elapsed().as_millis());
        let final_report=match result{
            Ok(None)=>{
                run.token=device::identity();
                run.info["pending"]=true.into();
                run.info["continuation"]=run.token.clone().into();
                self.last_batch=run.info.clone();
                self.batch=Some(run);
                return Ok(self.last_batch.clone());
            }
            Ok(Some(report))=>report,
            Err(e)=>{run.fail(&e);Value::Null}
        };
        if run.info.to_string().len()+final_report.to_string().len()+16>RESPONSE_BYTES{
            run.phase="response";
            run.fail("batch response exceeds 64 MiB");
            self.last_batch=run.info;
            self.problem=Some("batch response exceeds 64 MiB".into());
            return Ok(self.last_batch.clone());
        }
        self.problem=run.info["error"]["message"].as_str().map(str::to_owned);
        self.last_batch=run.info.clone();
        run.info["final"]=final_report;
        Ok(run.info)
    }
}
