//! The document owns the lifetime of a browser, independent of its layout.
//! One outstanding render per guest. UI updates only exchange messages.
use super::*;
use std::io::{BufRead,BufReader,Write};
use std::process::{Command,Stdio};
use std::sync::mpsc::{sync_channel,SyncSender,Receiver,TryRecvError};
use std::time::{Duration,Instant};

struct Worker{
    send:SyncSender<Value>,recv:Receiver<Result<Value,String>>,
}
impl Worker{
    fn start()->Result<Self,String>{
        let file=std::env::current_exe().map_err(|e|e.to_string())?
            .with_file_name(if cfg!(windows){"uzor-boring-dig2-dev.exe"}else{"uzor-boring-dig2-dev"});
        let dir=std::env::var_os("UZOR_BORING_MEDIA_DIR").ok_or("media directory unavailable")?;
        let mut cmd=Command::new(file);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child=cmd.current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped())
            .stderr(Stdio::null()).spawn().map_err(|e|e.to_string())?;
        let mut input=child.stdin.take().ok_or("stdin")?;
        let mut out=BufReader::new(child.stdout.take().ok_or("stdout")?);
        let (send,requests)=sync_channel::<Value>(1);
        let (responses,recv)=sync_channel(1);
        std::thread::spawn(move||{
            for request in requests{
                let mut line=String::new();
                let result=(||->Result<Value,String>{
                    writeln!(input,"{request}").and_then(|_|input.flush()).map_err(|e|e.to_string())?;
                    if out.read_line(&mut line).map_err(|e|e.to_string())?==0{return Err("renderer closed".into())}
                    serde_json::from_str(&line).map_err(|e|e.to_string())
                })();
                let failed=result.is_err();
                if responses.send(result).is_err()||failed{break}
            }
            drop(input);
            let _=child.wait();
        });
        Ok(Self{send,recv})
    }
}
#[derive(Default)]
pub(super) struct Media{
    pub(super) file:Option<archive::Source>,
    pub(super) resume:Option<Value>,
    pub(super) seek_on_start:Option<u64>,
    worker:Option<Worker>,events:Vec<Value>,busy:bool,failed:bool,extent:[u32;2],
    last:Option<Instant>,id:u64,painted:[u32;2],
}
fn extent(rect:&Value)->[u32;2]{
    // Keep layout and input in logical pixels. Only the renderer scales the raster.
    [rect[2].as_f64().unwrap_or(1.).round().clamp(1.,4096.) as u32,
        rect[3].as_f64().unwrap_or(1.).round().clamp(1.,4096.) as u32]
}
impl Media{
    pub fn enabled()->bool{
        std::env::var_os("UZOR_BORING_MEDIA_SHELL").is_some()&&std::env::var_os("UZOR_BORING_MEDIA_DIR").is_some()
    }
    pub fn push(&mut self,ev:Value){
        if ev[0]=="text"{
            if let Some(last)=self.events.last_mut().filter(|v|v[0]=="text"){
                let text=format!("{}{}",last[1].as_str().unwrap_or_default(),ev[1].as_str().unwrap_or_default());
                if text.len()<=1024{last[1]=json!(text);return}
            }
        }
        if ev[0]=="move"&&self.events.last().is_some_and(|v|v[0]=="move"){self.events.pop();}
        if self.events.len()<128{self.events.push(ev);}
    }
    pub fn pending(&self)->bool{self.busy||!self.events.is_empty()}
    pub fn live(&self)->bool{self.worker.is_some()}
    pub fn identity(&self)->u64{self.id}
    fn update(&mut self,content:&Content,rect:Option<&Value>,playing:bool,settling:bool)->Result<Option<Value>,String>{
        if self.failed{return Ok(None)}
        let mut reply=None;
        if let Some(worker)=&self.worker{
            match worker.recv.try_recv(){
                Ok(row)=>{self.busy=false;self.painted=self.extent;self.last=Some(Instant::now());reply=Some(row?);}
                Err(TryRecvError::Disconnected)=>return Err("disconnected".into()),
                Err(TryRecvError::Empty)=>{}
            }
        }
        if self.busy{return Ok(reply)}
        // A completed gesture may have hidden the block while an earlier
        // snapshot was in flight. Deliver queued events at its last live size.
        let size=match rect{
            Some(r)=>extent(r),
            None if !self.events.is_empty()&&self.worker.is_some()=>self.painted,
            None=>return Ok(reply),
        };
        let elapsed=if playing{42}else{260};
        // A paused decoder keeps its pixels. While settling a batch drain all
        // queued input and resizes, without starting unrelated refreshes.
        let idle=!playing&&!matches!(content,Content::Web{..});
        if self.events.is_empty()&&self.extent==size&&(settling||idle||reply.is_some()||self.last.is_some_and(|t|t.elapsed()<Duration::from_millis(elapsed))){
            return Ok(reply)
        }
        let mut msg=json!({"w":size[0],"h":size[1],"events":std::mem::take(&mut self.events)});
        if self.worker.is_none(){
            static SERIAL:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(1);
            let mut source=json!(content);
            source["bridge"]=json!(include_str!("guest.js"));
            msg["source"]=source;
            if let Some(source)=&self.file{
                msg["file"]=json!(source.path);
                msg["slice"]=source.slice();
            }
            if let Some(ms)=self.seek_on_start.take(){msg["events"].as_array_mut().unwrap().insert(0,json!(["seek",ms]));}
            if let Some(resume)=self.resume.take(){
                msg["source"]["url"]=resume["url"].clone();
                msg["resume"]=resume;
            }
            self.worker=Some(Worker::start()?);
            self.id=SERIAL.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
        }
        self.worker.as_ref().unwrap().send.try_send(msg).map_err(|e|e.to_string())?;
        self.busy=true;self.extent=size;self.last=Some(Instant::now());
        Ok(reply)
    }
}
impl Runtime{
    pub(in crate::boring) fn media_pending(&self)->bool{
        self.library.busy()||self.controls.values().any(|c|c.media.pending())
    }
    pub(super) fn sync_native(&mut self,now:u64)->bool{
        if !Media::enabled(){return false}
        let mut changed=false;
        let mut live=self.controls.values().filter(|v|v.media.live()).count();
        for b in &self.model{
            let Some(c)=self.controls.get_mut(&b.id)else{continue};
            match &b.content{
                Content::Video{src,..}|Content::Audio{src,..}|Content::Image{src,..}
                    if src=="local"&&c.media.file.is_some()=>{},
                Content::Video{src,..} if src.starts_with("data:video/")=>{},
                Content::Audio{src,..} if src.starts_with("data:audio/")=>{},
                Content::Web{..} if c.active&&c.status!="uzor"=>{},
                _=>continue,
            }
            if matches!(b.content,Content::Image{..})&&c.status=="ready"{continue}
            if !c.media.live()&&live>=4+usize::from(matches!(b.content,Content::Image{..})){
                c.status="renderer-limit".into();continue
            }
            let slots=self.placements.borrow();
            let image=matches!(b.content,Content::Image{..});
            let bounds=json!([0,0,320,180]);
            let rect=if image{Some(&bounds)}else{
                slots.iter().find(|row|row["id"]==b.id&&row["ghost"]!=true).map(|row|&row["rect"])
            };
            let start=!c.media.live();
            match c.media.update(&b.content,rect,c.started.is_some(),self.settling.get()||self.library.busy()){
                Ok(Some(row))=>{
                    let im=row["png"].as_str().and_then(|v|decode(&format!("data:image/png;base64,{v}")));
                    if im.is_some()||matches!(b.content,Content::Audio{..}){
                        if let Some(im)=im{self.images.borrow_mut().insert(b.id,im);}
                        c.status="ready".into();
                        c.targets=serde_json::from_value(row["targets"].clone()).unwrap_or_default();
                        c.guest=row["state"].clone();
                        c.trail.observe(&row,&mut c.guest);
                        if image{
                            c.media=Media{file:c.media.file.take(),..Default::default()};
                            live=live.saturating_sub(1);
                        }
                        c.duration=row["duration"].as_u64().unwrap_or(0);
                        c.offset=row["at"].as_u64().unwrap_or(0);
                        c.started=(row["running"]==true).then_some(now);
                    }else{c.status="decode-error".into();}
                    changed=true;
                }
                Ok(None)=>{}
                Err(_)=>{c.media.failed=true;c.media.busy=false;c.media.events.clear();c.media.worker=None;
                    c.status="renderer-error".into();c.started=None;changed=true;}
            }
            if start&&c.media.live(){live+=1;}
            if rect.map(extent)!=Some(c.media.painted){c.targets.clear();}
            if rect.is_none(){c.media.extent=[0;2];}
            changed|=c.media.pending();
        }
        changed
    }
}
