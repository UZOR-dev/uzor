//! One isolated offline chat. Only the multi-app supplies a SurfacePort.
#[path="../../../../../haddock/hatchery/crates/hq-uzor/shell-web/examples/fixtures/mod.rs"]
mod fixtures;
use hq_app::{HqApp,HqSpec,surfaces::SurfacePort};
use hq_client_core::{Client,Chan,Credential,Done,Io,Req,Resp,WsSink,config::Config,storage::{MemStorage,NoVault}};
use std::sync::Arc;
#[cfg(windows)]
use serde_json::Value;
use uzor::{CursorIcon,render::RenderContext,input::MouseButton};
use uzor_examples::human::{WorkspaceInput,WorkspaceOutput,WorkspaceTarget,WindowRequest};
use uzor_framework::{App,HeadlessHost,WindowId,WindowCommand,WindowInput,InputEnvelope,InputEvent,KeyInput,
    Point,PointerInput,Seconds,SizePx,WheelInput,WheelDelta,
    ChromeModel,InitCx,Intent,IntentCx,OverlayCx,OverlayModel,PanelCx,Spec};

#[cfg(target_arch="wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch="wasm32")]
#[wasm_bindgen]
extern "C"{
    #[wasm_bindgen(js_name=queueMicrotask)]
    fn defer(callback:JsValue);
    #[wasm_bindgen(js_namespace=Date,js_name=now)]
    fn millis()->f64;
}

struct Offline;
impl Io for Offline{
    fn request(&self,r:Req,done:Done){
        let body=fixtures::respond(&r).to_string();
        #[cfg(target_arch="wasm32")]
        defer(Closure::once_into_js(move||done(Ok(Resp{body,cookies:vec![]}))));
        #[cfg(windows)]
        std::thread::spawn(move||done(Ok(Resp{body,cookies:vec![]})));
    }
    fn ws_open(&self,_:Chan,_:&str,_:Option<&str>,_:WsSink){}
    fn ws_close(&self,_:Chan){}
    fn ws_send(&self,_:Chan,_:String){}
    fn after(&self,_:u32,_:Box<dyn FnOnce()+Send>){}
    #[cfg(target_arch="wasm32")]
    fn now_ms(&self)->u64{millis() as u64}
    #[cfg(windows)]
    fn now_ms(&self)->u64{std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as u64}
    fn set_credential(&self,_:Credential){}
    fn sign_in(&self,_:&str,done:Box<dyn FnOnce(Result<Credential,String>)+Send>){done(Err("Offline".into()));}
}

// The same application in a browser tab or a phone has no desktop controls.
struct Hosted{app:HqApp,desktop:bool}
impl App for Hosted{
    type Spec=HqSpec;
    fn init(&mut self,cx:&mut InitCx<'_,HqSpec>){self.app.init(cx);}
    fn chrome_model(&self,win:WindowId)->ChromeModel{
        if self.desktop{self.app.chrome_model(win)}else{ChromeModel::default()}
    }
    fn overlay_model(&self,win:WindowId,id:<HqSpec as Spec>::Overlay)->OverlayModel{self.app.overlay_model(win,id)}
    fn panel(&mut self,cx:&mut PanelCx<'_,HqSpec>){self.app.panel(cx);}
    fn overlay_body(&mut self,cx:&mut OverlayCx<'_,HqSpec>){self.app.overlay_body(cx);}
    fn intent(&mut self,intent:Intent<HqSpec>,cx:&mut IntentCx<'_,HqSpec>){self.app.intent(intent,cx);}
    fn shutdown(&mut self){self.app.shutdown();}
}

pub(super) struct Chat{
    host:HeadlessHost<HqSpec,Hosted>,
    win:WindowId,
    size:(u32,u32),
    max:bool,
    held:bool,
    point:Option<(f64,f64)>,
    cursor:CursorIcon,
    now:Seconds,
}
impl Chat{
    pub fn new(port:Option<Arc<SurfacePort>>)->Result<Self,String>{
        hq_client_core::i18n::set(hq_client_core::i18n::from_tag("ru"));
        let client=Client::new(Arc::new(Offline));
        client.start();
        let app=HqApp::new(client,Config::default(),Arc::new(MemStorage::default()),Arc::new(NoVault));
        let app=if let Some(port)=port{app.with_surface_port(port)}else{app};
        let (mut host,_)=HeadlessHost::new(Hosted{app,desktop:true},HqApp::runtime_config_sized(1100,740));
        // Bootstrap without HeadlessHost::advance. Its test recorder measures text at
        // zero width. The first layout must already see the outer renderer's fonts.
        let win=host.runtime_mut().tick(Seconds(0.)).window_commands.into_iter()
            .find_map(|(id,cmd)|matches!(cmd,WindowCommand::Spawn(_)).then_some(id)).ok_or("HQ did not initialize")?;
        host.input(win,InputEvent::Window(WindowInput::Created{size:SizePx::new(1100,740),
            dpr:1.,position:Some((0,0)),caps:host.caps}));
        host.runtime_mut().tick(Seconds(0.));
        Ok(Self{host,win,size:(1100,740),max:false,held:false,point:None,cursor:CursorIcon::default(),now:Seconds(0.)})
    }
    pub fn key(&mut self,key:&KeyInput){self.input(InputEvent::Key(key.clone()));}
    fn input(&mut self,e:InputEvent){
        self.host.runtime_mut().push_input(InputEnvelope::new(self.win,self.now,e));
    }
    fn pointer(&mut self,i:WorkspaceInput){
        let mods=Default::default();
        if let Some((x,y))=i.point{
            let pos=Point::new(x,y);
            if self.point!=i.point{self.input(InputEvent::Pointer(PointerInput::Moved{pos,mods}));}
            if i.down!=self.held{
                let button=MouseButton::Left;
                self.input(InputEvent::Pointer(if i.down{PointerInput::Down{pos,button,mods}}else{PointerInput::Up{pos,button,mods}}));
            }
            if i.wheel!=(0.,0.){
                self.input(InputEvent::Wheel(WheelInput{pos,mods,delta:WheelDelta::Lines{x:i.wheel.0,y:i.wheel.1}}));
            }
            if i.context{
                let button=MouseButton::Right;
                self.input(InputEvent::Pointer(PointerInput::Down{pos,button,mods}));
                self.input(InputEvent::Pointer(PointerInput::Up{pos,button,mods}));
            }
        }else if self.point.is_some(){self.leave();}
        self.held=i.down;
        self.point=i.point;
    }
    pub fn leave(&mut self){
        if self.held{self.input(InputEvent::Pointer(PointerInput::Cancelled));}
        self.input(InputEvent::Pointer(PointerInput::Left));
        self.held=false;self.point=None;
    }
    pub fn paint(&mut self,c:&mut dyn RenderContext,i:WorkspaceInput)->WorkspaceOutput{
        let r=i.viewport;
        self.host.runtime_mut().app_mut().desktop=i.desktop;
        self.now=Seconds(i.seconds);
        let size=(r.width.round().max(1.) as u32,r.height.round().max(1.) as u32);
        if self.size!=size{
            self.size=size;
            self.input(InputEvent::Window(WindowInput::Resized{size:SizePx::new(size.0,size.1),dpr:1.}));
        }
        if i.maximized!=self.max{
            self.max=i.maximized;
            self.input(InputEvent::Window(WindowInput::Maximized(i.maximized)));
        }
        self.pointer(i);
        // Tick without a native command executor. Only the simulated window consumes these.
        let mut command=None;
        for (_,cmd) in self.host.runtime_mut().tick(self.now).window_commands{
            match cmd{
                WindowCommand::DragWindow=>command=Some(WindowRequest::Drag),
                WindowCommand::SetVisible(false)|WindowCommand::SetMinimized(true)|WindowCommand::Close=>command=Some(WindowRequest::Hide),
                WindowCommand::SetMaximized(v)=>command=Some(WindowRequest::Maximize(v)),
                WindowCommand::SetCursor(icon)=>self.cursor=icon,
                _=>{}
            }
        }
        self.host.paint_window(self.win,1.,c);
        let rt=self.host.runtime();
        let tree=rt.a11y_tree(self.win);
        let targets:Vec<_>=tree.nodes().iter().filter(|n|!n.masked&&!n.disabled&&n.bounds.width>0.&&n.bounds.height>0.)
            .map(|n|WorkspaceTarget{id:n.id.as_str().into(),name:n.name.clone(),rect:n.bounds}).collect();
        #[cfg(windows)]
        let state=rt.app().app.automation_fields(&["/workspace/app".into(),"/workspace/mark".into(),
            "/workspace/paired".into(),"/workspace/menu".into(),"/workspace/theme".into()]).ok()
            .map(|v|Value::Object(v.as_object().into_iter().flatten().map(|(k,v)|
                (k.trim_start_matches("/workspace/").into(),v.clone())).collect())).unwrap_or_default();
        #[cfg(target_arch="wasm32")]
        let state=serde_json::json!({"app":"hq","paired":false});
        WorkspaceOutput{state,cursor:self.cursor,targets,command}
    }
}
