//! Adapter for applications that expose a Page feed and revisioned edits.
//! Recipes never supply executable, project or filesystem paths.
use super::*;
use crate::page_app::Page;

pub(super) fn known(app:&str)->bool{matches!(app,"studio")}

/// No path or command is supplied by the saved chat. Only the preconfigured
/// monitor can resume, and only for a matching timeline length and rate.
#[derive(Clone,Copy,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Cue{
    frame:u64,frames:u64,fps:u64,mark:Option<u64>,
}
impl Cue{
    pub(super) fn from_state(s:&Value)->Option<Self>{
        Some(Self{frame:s["frame"].as_u64()?,frames:s["frames"].as_u64()?,fps:s["fps"].as_u64()?,
            mark:s["selection"]["span"][0].as_u64()})
    }
    pub(super) fn valid(self)->bool{
        self.frame<self.frames&&self.frames<=100_000_000&&self.fps>0&&self.fps<=1000&&self.mark.is_none_or(|m|m<self.frames)
    }
}

pub(super) struct Instance{
    pub id:u64,
    page:Box<dyn Page>,
    frame_query:&'static str,
    feed:&'static str,
}

impl Instance{
    fn open(app:&str)->Result<Self,String>{
        #[cfg(all(feature="studio",not(target_arch="wasm32")))]
        if app=="studio"{
            use std::{path::PathBuf,sync::atomic::{AtomicU64,Ordering}};
            static SERIAL:AtomicU64=AtomicU64::new(1);
            let dir=PathBuf::from(std::env::var_os("UZOR_BORING_STUDIO_DIR").ok_or("no studio project")?);
            let path=dir.join("review.json");
            if !dir.is_absolute()||std::fs::metadata(&path).map_err(|e|e.to_string())?.len()>262144{
                return Err("invalid visual project".into())
            }
            let doc:Value=serde_json::from_slice(&std::fs::read(&path).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
            if doc["review"]["audio"]!=false||!doc["film"].is_object()||doc.get("composer").is_some()||doc.get("music").is_some(){
                return Err("a silent review reel is required".into())
            }
            let mut page=crate::studio::Studio::load(Some(&path),Some(&dir),None,None,true)?;
            page.bind_reel(Some(&dir),false)?;
            return Ok(Self{id:SERIAL.fetch_add(1,Ordering::Relaxed),page:Box::new(page),
                frame_query:"studio-frame",feed:"desk/cut/monitor"})
        }
        Err(format!("unavailable guest {app}"))
    }
    fn report(&self)->Result<Value,String>{
        let s=self.page.report().ok_or("no report")?;
        serde_json::from_str(&s).map_err(|e|e.to_string())
    }
    fn resume(&mut self,cue:Cue)->Result<(Value,Bitmap),String>{
        let s=self.report()?;
        if s["frames"]!=cue.frames||s["fps"]!=cue.fps{return Err("different Studio timeline".into())}
        let seek=|frame:u64|frame as f64/(cue.frames-1).max(1) as f64;
        if let Some(frame)=cue.mark{
            self.change(Op::Scrub,seek(frame))?;
            self.change(Op::Mark,0.)?;
        }
        self.change(Op::Scrub,seek(cue.frame))
    }
    fn change(&mut self,op:Op,fraction:f64)->Result<(Value,Bitmap),String>{
        let state=self.report()?;
        let n=state["frames"].as_u64().filter(|n|*n>0).ok_or("empty reel")?;
        let frame=state["frame"].as_u64().unwrap_or(0);
        let fps=state["fps"].as_u64().filter(|f|*f>0).ok_or("missing frame rate")?;
        let seek=|f:u64|("seek",json!(f.min(n-1)*48000/fps));
        let (cmd,value)=match op{
            Op::Scrub=>seek((fraction*(n-1) as f64).round() as u64),
            Op::StepBack=>seek(frame.saturating_sub(1)),
            Op::StepNext=>seek(frame+1),
            Op::Mark=>("select",json!({"lane":"v1","span":[frame,(frame+fps).min(n)]})),
            Op::ClearMark=>("clear",Value::Null),
            Op::AppOpen=>seek(frame),
            _=>return Err("unsupported application input".into()),
        };
        let request=json!({"id":format!("studio/range/{cmd}"),"revision":state["revision"],"value":value});
        self.page.edit(&request).ok_or("missing edit port")??;
        let s=self.report()?;
        let response=self.page.query(self.frame_query,&json!({"feed":self.feed})).ok_or("missing feed")??;
        if s["revision"]!=response["revision"]||s["frame"]!=response["frame"]{return Err("stale frame".into())}
        let buffer=response["base64"].as_str().ok_or("no image")?;
        let image=decode(&format!("data:image/png;base64,{buffer}")).ok_or("invalid frame")?;
        Ok((json!({"revision":s["revision"],"frame":s["frame"],"frames":n,"fps":fps,
            "selection":s["timeline"]["selection"],"feed":self.feed,"command":request["id"]}),image))
    }
}
impl Runtime{
    pub(super) fn app_input(&mut self,id:u16,op:Op,fraction:f64){
        let Some(Content::App{app,..})=self.model.iter().find(|b|b.id==id).map(|b|&b.content)else{return};
        let Some(c)=self.controls.get_mut(&id)else{return};
        let effect=(||{
            if op==Op::AppOpen&&c.application.is_none(){c.application=Some(Instance::open(app)?);}
            let guest=c.application.as_mut().ok_or("open the application first")?;
            if let Some(cue)=c.cue{let frame=guest.resume(cue)?;c.cue=None;return Ok(frame)}
            guest.change(op,fraction)
        })();
        match effect{
            Ok((state,pixels))=>{
                c.active=true;c.status="ready".into();c.guest=state;
                self.images.borrow_mut().insert(id,pixels);
            }
            Err(why)=>{c.status="app-error".into();c.guest["error"]=json!(why);}
        }
    }
}
