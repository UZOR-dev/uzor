//! Explicit prototype launcher. A parked document and its in-flight capture
//! belong to one worker. Neither can publish into a later mount.
use crate::preview::{self,Page};
use serde_json::{json,Value};
use std::sync::{Arc,Mutex,mpsc};
use std::time::{Duration,Instant};
use uzor::{Rect,render::RenderContext};
use uzor_examples::human::{Product,Workspace,WorkspaceInput,WorkspaceOutput,WorkspaceTarget};
use uzor_export::RgbaImage;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn selected()->Result<Option<Prototype>,String>{
    let Some(slot)=std::env::var_os("UZOR_HUS_PROTOTYPE") else{return Ok(None)};
    let slot=slot.into_string().map_err(|_|"invalid prototype selection")?;
    let file=match slot.as_str(){
        "mirage"=>"oasis-surface.html",
        "mylittlechart"=>"mlc-desktop.html",
        "journal"=>"mlc-journal.html",
        _=>return Err("unknown prototype slot".into()),
    };
    Ok(Some(Prototype{slot,file,session:None,image:None,point:None,down:false}))
}

#[derive(Default)]
struct Capture{
    frame:Option<RgbaImage>,total:u64,pending:bool,error:Option<String>,
}
struct Session{
    input:mpsc::SyncSender<String>,shared:Arc<Mutex<Capture>>,size:(u32,u32),
}
pub struct Prototype{
    slot:String,file:&'static str,session:Option<Session>,image:Option<preview::Frame>,
    point:Option<(f64,f64)>,down:bool,
}

fn worker(file:&str,size:(u32,u32),shared:Arc<Mutex<Capture>>,rx:mpsc::Receiver<String>)->Result<(),String>{
    let path=std::env::current_exe().map_err(|e|e.to_string())?.with_file_name(file);
    let page=Page::create(&path,include_str!("../peer.js"),|_|{})?;
    let bounds=wry::dpi::PhysicalSize::new(size.0,size.1);
    page.web.set_bounds(wry::Rect{position:wry::dpi::PhysicalPosition::new(0,0).into(),
        size:bounds.into()}).map_err(|e|e.to_string())?;
    let start=Instant::now();
    let mut last=start;
    loop{
        let mut msg=MSG::default();
        unsafe{
            while PeekMessageW(&mut msg,None,0,0,PM_REMOVE).as_bool(){
                let _=TranslateMessage(&msg);DispatchMessageW(&msg);
            }
        }
        match rx.recv_timeout(Duration::from_millis(8)){
            Ok(js)=>page.web.evaluate_script(&js).map_err(|e|e.to_string())?,
            Err(mpsc::RecvTimeoutError::Disconnected)=>return Ok(()),
            Err(mpsc::RecvTimeoutError::Timeout)=>{}
        }
        if last.elapsed()<Duration::from_millis(100){continue;}
        last=Instant::now();
        {
            let frame=shared.lock().unwrap();
            if frame.error.is_some(){return Ok(());}
            if frame.total==0 && start.elapsed()>Duration::from_secs(30){return Err("preview timeout".into());}
            if frame.frame.is_some() || page.pending(){continue;}
        }
        let output=shared.clone();
        page.capture(move|image|{
            let mut slot=output.lock().unwrap();
            slot.pending=false;
            slot.total+=1;
            slot.frame=Some(image);
        });
        shared.lock().unwrap().pending=page.pending();
    }
}

impl Prototype{
    fn send(&self,js:String){
        if let Some(s)=&self.session{
            if s.input.try_send(js).is_err(){s.shared.lock().unwrap().error=Some("prototype input unavailable".into());}
        }
    }
}

impl Workspace for Prototype {
    fn project(&self,c:&mut dyn RenderContext,view:Rect)->bool{
        if let Some(frame)=&self.image{frame.paint(c,view);}
        true
    }
    fn paint(&mut self,c:&mut dyn RenderContext,i:WorkspaceInput)->WorkspaceOutput{
        let mut out=WorkspaceOutput::default();
        if self.slot!=i.product.id() {return out;}
        let size=(i.viewport.width.round() as u32,i.viewport.height.round() as u32);
        if self.session.as_ref().map(|s|s.size)!=Some(size){
            self.suspend();
            let (tx,rx)=mpsc::sync_channel(16);
            let capture=Arc::new(Mutex::new(Capture::default()));
            let shared=capture.clone();
            let file=self.file;
            std::thread::spawn(move||{
                if let Err(e)=worker(file,size,shared.clone(),rx){shared.lock().unwrap().error=Some(e);}
            });
            self.session=Some(Session{input:tx,shared:capture,size});
        }
        if self.point!=i.point||self.down!=i.down||i.wheel!=(0.,0.)||i.context{
            let (x,y)=i.point.or(self.point).unwrap_or_default();
            let input=json!([x,y,i.point.is_some(),i.down,i.wheel.0,i.wheel.1,i.context]);
            self.send(format!("window.uzorPeerPointer?.(...{input})"));
            self.point=i.point;self.down=i.down;
        }
        let session=self.session.as_ref().unwrap();
        let mut capture=session.shared.lock().unwrap();
        if let Some(image)=capture.frame.take(){
            if let Err(e)=preview::Frame::replace(&mut self.image,image){capture.error=Some(e);}
        }
        if capture.error.is_some(){self.image=None;}
        let b=Rect::new(0.,0.,i.viewport.width,i.viewport.height);
        if let Some(image)=&self.image{
            image.paint(c,b);
            out.targets.push(WorkspaceTarget{id:format!("prototype:{}",self.slot),name:self.slot.clone(),rect:b});
        }
        out.state=json!({"peer":{"kind":"html-prototype","renderer":"WebView2","document":self.file,
            "ready":self.image.is_some(),"failed":capture.error.is_some(),"reason":capture.error,
            "captures":capture.total,"pending":u8::from(capture.pending),
            "retained_tiles":self.image.as_ref().map_or(0,preview::Frame::count),
            "retained_frames":usize::from(self.image.is_some()),"presented_bytes":preview::used(),
            "limit_bytes":preview::BUDGET,"inner_targets":false}});
        out
    }
    fn suspend(&mut self){self.session=None;self.image=None;self.point=None;self.down=false;}
    fn flyout(&mut self,_:&mut dyn RenderContext,_:WorkspaceInput)->Vec<WorkspaceTarget>{vec![]}
    fn activate(&mut self,_:&str)->bool{false}
    fn key(&mut self,k:&uzor_framework::KeyInput,_:bool){
        let key=Value::String(format!("{:?}",k.code));
        let phase=if k.state==uzor_framework::KeyState::Down{"keydown"}else{"keyup"};
        self.send(format!("window.uzorPeerKey?.('{phase}',{key})"));
    }
    fn icon(&self,c:&mut dyn RenderContext,r:Rect,_:Product){
        c.set_fill_color("#9fdfff");c.fill_rect(r.x,r.y,r.width,r.height);
    }
    fn spawn(&mut self,_:&str)->Option<Box<dyn Workspace>>{None}
    fn multiple(&mut self,_:bool){}
}
