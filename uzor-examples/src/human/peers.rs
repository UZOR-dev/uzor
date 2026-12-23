//! The same fixed documents as the HQ native host, with a windowless presentation
//! inside the scene. The disabled, never-shown owner cannot focus or take input.
//! All input comes from Uzor and stays local to the selected offline document.
use super::*;
use serde_json::Value;
use uzor::CursorIcon;
use std::{path::PathBuf,sync::{Mutex,mpsc},time::{Duration,Instant}};
use windows::Win32::UI::WindowsAndMessaging::*;
use uzor_export::RgbaImage;
use crate::preview;

fn slot(s:Surface)->i32{s.dock.map_or(0,|r|r.width.round() as i32)}
#[derive(Clone,Copy,PartialEq)]
struct Mount{surface:Surface,standalone:bool,phone:bool}
fn document(mount:Mount)->&'static str{
    let s=mount.surface;
    match s.key{
        "market" if mount.phone||slot(s)==48=>"mlc-chart.html",
        "market"=>"mlc-desktop.html",
        "office"=>"mlc-journal.html",
        "oasis"=>"oasis-surface.html",
        _=>"",
    }
}
fn holes(s:Surface)->impl Iterator<Item=Rect>{
    let dock=s.dock.filter(|_|slot(s)!=48||!matches!(s.key,"market"|"oasis"));
    [dock,s.popup,s.chrome].into_iter().flatten()
}
fn inside(r:Rect,(x,y):(f64,f64))->bool{x>=r.x&&x<r.right()&&y>=r.y&&y<r.bottom()}
fn owned(s:Surface,p:(f64,f64))->bool{inside(s.bounds,p)&&!holes(s).any(|r|inside(r,p))}

enum Task{Mount(Option<Mount>),Script(String)}
#[derive(Default)]
struct Output{
    frame:Option<(&'static str,RgbaImage)>,
    cursor:CursorIcon,
    drag:bool,
    window:Option<WindowRequest>,
    failed:bool,
}
pub(super) struct Pages{
    root:PathBuf,
    port:Arc<SurfacePort>,
    tx:Option<mpsc::Sender<Task>>,
    shared:Arc<Mutex<Output>>,
    current:Option<Mount>,
    last:Option<(f64,f64)>,
    held:bool,
    multiple:bool,
    image:Option<RgbaImage>,
}
impl Pages{
    pub fn new(root:PathBuf,port:Arc<SurfacePort>)->Self{
        Self{root,port,tx:None,shared:Default::default(),current:None,last:None,held:false,multiple:false,image:None}
    }
    fn send(&self,t:Task){if let Some(tx)=&self.tx{let _=tx.send(t);}}
    pub fn park(&mut self){
        if self.current.take().is_some(){
            self.send(Task::Mount(None));
            self.held=false;self.last=None;self.image=None;
        }
    }
    pub fn owns(&self,s:Option<Surface>,p:Option<(f64,f64)>)->bool{
        self.held||s.zip(p).is_some_and(|(s,p)|owned(s,p))
    }
    pub fn key(&self,k:&KeyInput)->bool{
        if self.current.is_none(){return false;}
        let name=k.text.as_ref().filter(|v|!v.is_empty()).cloned().unwrap_or_else(||format!("{:?}",k.code));
        let phase=if k.state==uzor_framework::KeyState::Down{"keydown"}else{"keyup"};
        self.send(Task::Script(format!("window.uzorPeerKey?.('{}',{})",phase,Value::String(name))));
        true
    }
    fn mount(&mut self,s:Mount){
        if self.tx.is_none(){
            let (tx,rx)=mpsc::channel();
            let (root,port,shared)=(self.root.clone(),self.port.clone(),self.shared.clone());
            self.tx=Some(tx);
            std::thread::spawn(move||worker(rx,root,port,shared));
        }
        if self.current.map(document)!=Some(document(s)){
            self.image=None;self.last=None;self.held=false;
            *self.shared.lock().unwrap()=Output::default();
        }
        if self.current!=Some(s){
            self.current=Some(s);
            self.send(Task::Mount(Some(s)));
        }
    }
    fn route(&mut self,s:Surface,i:WorkspaceInput){
        let p=i.point.filter(|&p|self.held||owned(s,p));
        let down=p.is_some()&&i.down;
        if self.last!=p||self.held!=down||i.context||i.wheel!=(0.,0.){
            let (x,y)=p.or(self.last).unwrap_or_default();
            let args=serde_json::json!([x-s.bounds.x,y-s.bounds.y,p.is_some(),down,i.wheel.0,i.wheel.1,i.context]);
            self.send(Task::Script(format!("window.uzorPeerPointer?.(...{args})")));
            self.last=p;self.held=down;
        }
    }
    pub fn standalone(&mut self,c:&mut dyn RenderContext,i:WorkspaceInput,out:&mut WorkspaceOutput){
        let bounds=Rect::new(0.,0.,i.viewport.width,i.viewport.height);
        let s=Surface{key:i.product.key(),bounds,anchor:Rect::default(),beside:false,menu:false,
            menu_serial:0,picker:None,dock:None,popup:None,theme:"system",
            chrome:i.desktop.then_some(Rect::new(bounds.width-214.,0.,214.,32.))};
        self.paint(c,Some(s),i,&mut out.state,&mut out.targets,&mut out.cursor,&mut out.command);
    }
    pub fn paint(&mut self,c:&mut dyn RenderContext,s:Option<Surface>,i:WorkspaceInput,
        state:&mut Value,targets:&mut Vec<WorkspaceTarget>,cursor:&mut CursorIcon,command:&mut Option<WindowRequest>){
        let Some(s)=s else{self.park();return;};
        let mount=Mount{surface:s,standalone:i.product.peer(),phone:i.product.peer()&&i.phone};
        // Multi-app previews are also prototypes. Never infer consent from
        // the presence of a similarly named file in the run directory.
        if std::env::var("UZOR_HUS_PROTOTYPE").as_deref()!=Ok(s.key) {
            self.park();
            state["peer"]=serde_json::json!({"kind":"unavailable","ready":false,"failed":true,
                "reason":"No isolated build selected. HTML requires explicit prototype mode."});
            return;
        }
        self.mount(mount);
        if self.multiple!=self.port.multiple(){
            self.multiple=self.port.multiple();
            self.send(Task::Script(format!("window.hqMultipleWindows={};dispatchEvent(new Event('resize'));",self.multiple)));
        }
        self.route(s,i);
        let b=s.bounds;
        let mut output=self.shared.lock().unwrap();
        if self.last.is_some(){*cursor=output.cursor;}
        if std::mem::take(&mut output.drag){*command=Some(WindowRequest::Drag);}
        if let Some(action)=output.window.take(){*command=Some(action);}
        if let Some((_,mut image))=output.frame.take().filter(|(key,_)|*key==document(mount)){
            // Cut the three HQ-owned regions out of the peer texture, in its pixel grid.
            let (w,h)=(image.width as usize,image.height as usize);
            let col=|x:f64|((x-b.x)/b.width*w as f64).round().clamp(0.,w as f64) as usize;
            let row=|y:f64|((y-b.y)/b.height*h as f64).round().clamp(0.,h as f64) as usize;
            // A standalone title bar supplies its own background under the controls.
            for r in holes(s).filter(|_|!mount.standalone){
                for y in row(r.y)..row(r.bottom()){
                    image.rgba[4*(y*w+col(r.x))..4*(y*w+col(r.right()))].fill(0);
                }
            }
            if preview::replace(&mut self.image,image).is_err(){output.failed=true;self.image=None;}
        }
        state["peer"]=serde_json::json!({"kind":"html-prototype","renderer":"WebView2","document":document(mount),"standalone":mount.standalone,"ready":self.image.is_some(),
            "failed":output.failed,"rect":[b.x,b.y,b.width,b.height]});
        let failed=output.failed;
        drop(output);
        if self.image.is_none(){
            if let Some(app)=marks::APPS.iter().find(|app|app.key==s.key){
                let (x,y)=(b.center_x(),b.center_y());
                (app.paint)(c,Rect::new(x-20.,y-28.,40.,40.),i.seconds.fract());
                c.set_fill_color(if failed{"#ff9b88"}else{app.accent});
                if failed{c.fill_rect(x-20.,y+22.,40.,3.);}
                else{
                    let t=0.5+0.5*(i.seconds*4.).sin();
                    c.fill_rect(x-24.+t*32.,y+22.,16.,2.);
                }
            }
        }
        if let Some(image)=&self.image{
            if let Some(painter)=c.image_painter(){
                painter.draw_image_rgba(&image.rgba,image.width,image.height,b.x,b.y,b.width,b.height);
            }
        }
        targets.push(WorkspaceTarget{id:format!("peer:{}",s.key),name:s.key.into(),rect:b});
    }
}

struct Page{inner:preview::Page,menu:u32}
fn init(s:Surface)->String{
    let (right,height)=s.chrome.map_or((0.,0.),|r|(r.width,r.height));
    format!("window.hqMounted=true;window.hqChrome={{right:{right},height:{height}}};window.hqDockWidth={};window.hqOwnMark={};",slot(s),slot(s)==48)
}
fn standalone_chrome(s:Surface)->String{
    let (right,height)=s.chrome.map_or((0.,0.),|r|(r.width,r.height));
    format!("window.hqChrome={{right:{right},height:{height}}};")
}
impl Page{
    fn create(path:PathBuf,mount:Mount,port:Arc<SurfacePort>,shared:Arc<Mutex<Output>>)->Result<Self,String>{
        let s=mount.surface;
        let key=s.key;
        let host=if mount.standalone{standalone_chrome(s)}else{format!("window.hqMultipleWindows={};",port.multiple())+&init(s)};
        let boot=host+include_str!("peer.js");
        let inner=preview::Page::create(&path,&boot,move|msg|{
            if !mount.standalone||msg.starts_with("cursor:")||msg=="drag-chart"{
                receive(key,msg,&port,&shared);
            }
        })?;
        Ok(Self{inner,menu:0})
    }
    fn update(&mut self,mount:Mount){
        let s=mount.surface;
        let b=s.bounds;
        let size=wry::dpi::PhysicalSize::new(b.width.round().max(1.) as u32,b.height.round().max(1.) as u32);
        let _=self.inner.web.set_bounds(wry::Rect{position:wry::dpi::PhysicalPosition::new(0,0).into(),size:size.into()});
        if mount.standalone{
            let js=standalone_chrome(s)+"window.hqParked=false;dispatchEvent(new Event('hq-chrome'));dispatchEvent(new Event('resize'));";
            let _=self.inner.web.evaluate_script(&js);
            return;
        }
        let mut js=init(s);
        js+=&format!("window.hqMenu={};window.hqPicker={:?};window.hqParked=false;",s.menu,marks::picker(s));
        js+="for(const k of ['hq-show','hq-chrome','hq-picker','resize'])dispatchEvent(new Event(k));";
        if self.menu!=s.menu_serial{self.menu=s.menu_serial;js+="dispatchEvent(new Event('hq-app-menu'));";}
        let _=self.inner.web.evaluate_script(&js);
    }
}

fn receive(key:&str,msg:&str,port:&SurfacePort,shared:&Mutex<Output>){
    match msg{
        "choose"=>port.send(SurfaceCommand::Picker),
        "dismiss"=>port.send(SurfaceCommand::Dismiss),
        "go1"|"go2"|"go3"=>port.send(SurfaceCommand::Switch(msg.as_bytes()[2]-b'0')),
        "slide0"|"slide1"|"slide2"|"slide3"=>port.send(SurfaceCommand::Slide(msg.as_bytes()[5]-b'0')),
        "new-window" if matches!(key,"office"|"market")=>{
            shared.lock().unwrap().window=Some(WindowRequest::New(if key=="office"{"office"}else{"market"}));
        }
        "close-window" if port.multiple()=>shared.lock().unwrap().window=Some(WindowRequest::Close),
        "drag-chart" if key=="market"=>shared.lock().unwrap().drag=true,
        s if s.starts_with("cursor:")=>shared.lock().unwrap().cursor=match &s[7..]{
            "pointer"=>CursorIcon::PointingHand,"text"=>CursorIcon::Text,"move"=>CursorIcon::Move,
            "grab"=>CursorIcon::Grab,"grabbing"=>CursorIcon::Grabbing,"crosshair"=>CursorIcon::Crosshair,
            "ew-resize"=>CursorIcon::ResizeHorizontal,"ns-resize"=>CursorIcon::ResizeVertical,_=>CursorIcon::Default,
        },
        s if key=="market"&&s.starts_with("footer:")&&s.len()<96=>{
            if let Ok([left,height,rule])=serde_json::from_str::<[f64;3]>(&s[7..]){
                port.report_footer("market",hq_app::surfaces::Footer{left,height,rule});
            }
        }
        s if key=="office"&&s.starts_with("header:")&&s.len()<96=>{
            if let Ok((rail,a,b,c))=serde_json::from_str::<(f64,&str,&str,&str)>(&s[7..]){
                port.report_header("office",rail,[a,b,c]);
            }
        }
        s if key=="oasis"&&s.starts_with("light:")&&s.len()<81000=>{
            use base64::Engine;
            if let Ok(bytes)=base64::engine::general_purpose::STANDARD.decode(&s[6..]){port.scene_colors(&bytes);}
        }
        _=>{}
    }
}
fn worker(rx:mpsc::Receiver<Task>,root:PathBuf,port:Arc<SurfacePort>,output:Arc<Mutex<Output>>){
    let mut page:Option<Page>=None;
    let mut active=None;
    let mut last=Instant::now();
    loop{
        let mut msg=MSG::default();
        unsafe{
            while PeekMessageW(&mut msg,None,0,0,PM_REMOVE).as_bool(){
                let _=TranslateMessage(&msg);DispatchMessageW(&msg);
            }
        }
        match rx.recv_timeout(Duration::from_millis(8)){
            Ok(Task::Mount(s))=>{
                if active!=s.map(document){page=None;}
                active=s.map(document);
                if let Some(s)=s{
                    let key=document(s);
                    if page.is_none(){
                        match Page::create(root.join(key),s,port.clone(),output.clone()){
                            Ok(p)=>page=Some(p),
                            Err(err)=>{eprintln!("Offline {key}: {err}");output.lock().unwrap().failed=true;continue;}
                        }
                    }
                    page.as_mut().unwrap().update(s);
                }
            }
            Ok(Task::Script(js))=>if let Some(p)=&page{let _=p.inner.web.evaluate_script(&js);},
            Err(mpsc::RecvTimeoutError::Disconnected)=>break,
            Err(mpsc::RecvTimeoutError::Timeout)=>{}
        }
        if last.elapsed()>=Duration::from_millis(50){
            if let (Some(key),Some(p))=(active,&page){
                let shared=output.clone();
                if !shared.lock().unwrap().failed {
                    p.inner.capture(move|frame|shared.lock().unwrap().frame=Some((key,frame)));
                }
            }
            last=Instant::now();
        }
    }
}
