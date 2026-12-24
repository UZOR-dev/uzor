//! Attach identity to the exact Human frame. The Boring take format stays
//! unchanged on disk. A matching sidecar also covers single F10 snapshots.
use super::{Human,HQ,json,Value};

#[derive(Default)]
pub(super) struct Tags {
    pub frames:Vec<Value>,
    pub snapshot:Value,
    staged:Option<Value>,
}

impl Human {
    // All capture projections between this draw and the next use the same
    // guest image, even if a newer reply arrives during PNG encoding.
    pub(super) fn stage_capture(&mut self) {
        if self.app.take.active || self.app.take.shot {
            self.tags.staged=Some(if self.screen==HQ {self.guest.tag()} else {Value::Null});
        }
    }

    pub(super) fn tag_captures(&mut self) {
        let Some(tag)=self.tags.staged.take() else{return};
        let info=self.app.take.info();
        let count=info["frames"].as_u64().unwrap_or_default() as usize;
        if count==0 && self.app.take.active { self.tags.frames.clear(); }
        #[cfg(not(target_arch="wasm32"))]
        {
            let path=std::path::Path::new(&self.app.take.output);
            if path.file_name().is_some_and(|name|name=="screen.png") && !self.app.take.active {
                if self.tags.snapshot["path"]!=self.app.take.output {
                    let result=sidecar(path,&tag);
                    self.tags.snapshot=json!({"path":self.app.take.output,"guest":tag,"error":result.err()});
                }
            } else if count>0 && count<=180 {
                let index=count-1;
                let file=path.join(format!("frame-{index:04}.png"));
                if self.tags.frames.get(index).is_some_and(|v|v["path"]==file.to_string_lossy().as_ref()) {return;}
                self.tags.frames.truncate(index);
                if self.tags.frames.len()==index {
                    let result=sidecar(&file,&tag);
                    self.tags.frames.push(json!({"path":file,"guest":tag,"error":result.err()}));
                }
            }
        }
        #[cfg(target_arch="wasm32")]
        let _=tag;
    }

    pub(super) fn tagged_take(&self)->Value {
        let mut take=self.app.take.data();
        for (index,frame) in take["images"].as_array_mut().into_iter().flatten().enumerate(){
            if let Some(record)=self.tags.frames.get(index){
                frame["guest"]=record["guest"].clone();
                frame["guest_error"]=record["error"].clone();
            }else{
                frame["guest_error"]="guest frame identity unavailable".into();
            }
        }
        take["snapshot"]=self.tags.snapshot.clone();
        take
    }
}

#[cfg(not(target_arch="wasm32"))]
fn sidecar(path:&std::path::Path,guest:&Value)->Result<(),String>{
    use std::io::Write;
    if guest.is_null(){return Ok(());}
    let file=path.file_name().and_then(|v|v.to_str()).ok_or("invalid capture filename")?;
    let data=json!({"version":1,"file":file,"guest":guest});
    std::fs::File::create_new(path.with_extension("guest.json"))
        .and_then(|mut f| f.write_all(data.to_string().as_bytes())).map_err(|e|e.to_string())
}
