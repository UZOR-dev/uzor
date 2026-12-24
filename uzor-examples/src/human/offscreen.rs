//! Native-only composition root. Each standalone launch has its own offline state.
#[path="../../../../../haddock/hatchery/crates/hq-uzor/shell-web/examples/fixtures/marks.rs"]
mod marks;
use hq_app::surfaces::{SurfacePort,Surface,SurfaceCommand,Desktop};
use std::{cell::Cell,sync::Arc};
use uzor::{Rect,render::RenderContext,input::KeyCode};
use uzor_examples::human::{Product,Workspace,WorkspaceInput,WorkspaceOutput,WorkspaceTarget,WindowRequest};
use uzor_framework::KeyInput;
#[path="chat.rs"]
mod chat;
use chat::Chat;
#[path="peers.rs"]
mod peers;
#[path="flyout.rs"]
mod flyout;

thread_local!{
    static DESKTOP:Cell<Option<Desktop>>=const{Cell::new(None)};
    static PEER:Cell<Option<Surface>>=const{Cell::new(None)};
    static WINDOW:Cell<Option<WindowRequest>>=const{Cell::new(None)};
}

pub struct Local{
    host:Chat,
    solo:Option<Chat>,
    direct:peers::Pages,
    product:Product,
    widgets:Arc<SurfacePort>,
    peer:Option<Surface>,
    port:Arc<SurfacePort>,
    tray:flyout::Flyout,
    peers:peers::Pages,
}
impl Local{
    pub fn new()->Result<Self,String>{
        let exe=std::env::current_exe().map_err(|e|e.to_string())?;
        let root=exe.parent().ok_or("missing run directory")?;
        let asset=|file:&str|std::fs::read(root.join(file)).map_err(|e|format!("{file}: {e}"));
        marks::install(asset("magic_hat.svg")?,asset("palm64.rgba")?)?;
        Self::session("hq")
    }
    fn session(start:&str)->Result<Self,String>{
        let exe=std::env::current_exe().map_err(|e|e.to_string())?;
        let root=exe.parent().ok_or("missing run directory")?;
        let port=SurfacePort::hosted(marks::APPS,|p|PEER.set(p),Some(||DESKTOP.get()),None)
            .with_window_actions(|action|WINDOW.set(Some(match action{
                hq_app::surfaces::WindowAction::New=>WindowRequest::New("hq"),
                hq_app::surfaces::WindowAction::Close=>WindowRequest::Close,
            }))).with_peer_picker();
        if let Some(app)=marks::APPS.iter().find(|a|a.key==start){port.send(SurfaceCommand::Show(app.key));}
        let host=Chat::new(Some(port.clone()))?;
        let widgets=SurfacePort::new(marks::APPS,|_|{});
        let direct=peers::Pages::new(root.to_owned(),widgets.clone());
        let peers=peers::Pages::new(root.to_owned(),port.clone());
        Ok(Self{host,port,peers,peer:None,product:Product::Multi,solo:None,direct,widgets,tray:Default::default()})
    }
    fn companion(&self)->&hq_app::companion::Companion{
        if self.tray.widget==Product::Multi{&self.port.companion}else{&self.widgets.companion}
    }
}

impl Workspace for Local{
    fn paint(&mut self,c:&mut dyn RenderContext,i:WorkspaceInput)->WorkspaceOutput{
        let r=i.viewport;
        self.product=i.product;
        if i.product==Product::Hatchery{
            if self.solo.is_none(){self.solo=Chat::new(None).ok();}
            let Some(chat)=&mut self.solo else{return WorkspaceOutput::default();};
            let mut out=chat.paint(c,i);
            out.state=serde_json::json!({"app":"hq","paired":false});
            return out;
        }
        if i.product.peer(){
            let mut out=WorkspaceOutput{state:serde_json::json!({"app":i.product.key(),"paired":false}),..Default::default()};
            self.direct.standalone(c,i,&mut out);
            return out;
        }
        PEER.set(self.peer);
        WINDOW.set(None);
        DESKTOP.set(i.desktop.then_some(Desktop{window:r,work:i.area,maximized:i.maximized}));
        let mut mouse=i;
        if self.peers.owns(PEER.get(),i.point){mouse.point=None;mouse.down=false;mouse.wheel=(0.,0.);}
        let mut out=self.host.paint(c,mouse);
        self.peer=PEER.get();
        if let Some(action)=WINDOW.take(){out.command=Some(action);}
        self.peers.paint(c,self.peer,i,&mut out.state,&mut out.targets,&mut out.cursor,&mut out.command);
        out
    }
    fn spawn(&mut self,key:&str)->Option<Box<dyn Workspace>>{
        let mut next=Self::session(key).ok()?;
        next.multiple(true);
        self.multiple(true);
        Some(Box::new(next))
    }
    fn multiple(&mut self,value:bool){self.port.set_multiple(value);}
    fn icon(&self,c:&mut dyn RenderContext,r:Rect,product:Product){
        if let Some(a)=marks::APPS.iter().find(|a|a.key==product.key()){(a.paint)(c,r,2.);}
        else{hq_app::draw_tray_mark(c,r);}
    }
    fn suspend(&mut self){
        self.peers.park();
        self.direct.park();
        self.host.leave();
        if let Some(s)=&mut self.solo{s.leave();}
    }
    fn key(&mut self,key:&KeyInput,flyout:bool){
        if flyout{self.tray.key(self.companion(),key);return;}
        if self.product==Product::Hatchery{if let Some(chat)=&mut self.solo{chat.key(key);}return;}
        if self.product.peer(){self.direct.key(key);return;}
        if self.peer.is_some()&&key.code!=KeyCode::Escape&&self.peers.key(key){return;}
        self.host.key(key);
    }
    fn activate(&mut self,id:&str)->bool{
        if self.tray.widget!=Product::Multi{self.widgets.companion.activate(id);return false;}
        self.select(id)
    }
    fn flyout(&mut self,c:&mut dyn RenderContext,i:WorkspaceInput)->Vec<WorkspaceTarget>{
        let view=if i.widget==Product::Multi{&self.port.companion}else{&self.widgets.companion};
        self.tray.paint(view,c,i)
    }
}
impl Local{
    fn select(&mut self,id:&str)->bool{
        let view=&self.port.companion;
        if matches!(id,"ws:open"|"ws:beside"){
            self.port.send(match view.active(){
                "hq"=>SurfaceCommand::Close,
                key if id=="ws:beside"=>SurfaceCommand::Beside(key,0.48),
                key=>SurfaceCommand::Show(key),
            });
            return true;
        }
        if id.starts_with("ws:choose:"){self.tray.scroll=0.;}
        view.activate(id);
        false
    }
}
