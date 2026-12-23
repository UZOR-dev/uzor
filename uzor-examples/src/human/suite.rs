//! A guest paints into the current Uzor context. No window handle or OS input crosses this port.
use super::*;
use std::cell::{Cell,RefCell};
use uzor::CursorIcon;

fn logical(r:Rect,k:f64)->Rect{Rect::new(r.x/k,r.y/k,r.width/k,r.height/k)}

/// Host entry points. A product key selects the offline app, not a tab in the multi-app.
#[derive(Clone,Copy,Default,PartialEq,Eq,Debug)]
pub enum Product{#[default] Multi,Hatchery,Market,Mirage,Journal}
impl Product{
    pub(super) fn at(i:usize)->Self{
        match i{HATCH=>Self::Hatchery,MARKET=>Self::Market,OASIS=>Self::Mirage,JOURNAL=>Self::Journal,_=>Self::Multi}
    }
    pub(super) fn index(self)->usize{
        match self{Self::Multi=>HQ,Self::Hatchery=>HATCH,Self::Market=>MARKET,Self::Mirage=>OASIS,Self::Journal=>JOURNAL}
    }
    pub fn key(self)->&'static str{
        match self{Self::Multi=>"workspace",Self::Hatchery=>"hq",Self::Market=>"market",Self::Mirage=>"oasis",Self::Journal=>"office"}
    }
    pub fn name(self)->&'static str{APPS[self.index()].1}
    pub fn id(self)->&'static str{if self==Self::Multi{"hq-workspaces"}else{APPS[self.index()].0}}
    pub fn peer(self)->bool{matches!(self,Self::Market|Self::Mirage|Self::Journal)}
}

#[derive(Clone,Copy,Default)]
pub struct WorkspaceInput{
    pub product:Product,
    pub widget:Product,
    pub phone:bool,
    pub palette:Palette,
    /// Composite the host above a child document for glass or a painted cursor.
    pub overlay:bool,
    pub point:Option<(f64,f64)>,
    pub down:bool,
    pub wheel:(f64,f64),
    pub context:bool,
    pub seconds:f64,
    pub maximized:bool,
    pub desktop:bool,
    pub area:Rect,
    pub viewport:Rect,
}
pub struct WorkspaceTarget{pub id:String,pub name:String,pub rect:Rect}
#[derive(Clone,Copy)]
pub enum WindowRequest{Drag,Hide,Maximize(bool),New(&'static str),Close}
#[derive(Default)]
pub struct WorkspaceOutput{
    pub state:Value,
    pub cursor:CursorIcon,
    pub targets:Vec<WorkspaceTarget>,
    pub command:Option<WindowRequest>,
}
pub trait Workspace{
    fn control(&mut self,_:&Value)->Result<(),String>{Err("guest has no scripted controls".into())}
    /// Return true when the last guest frame was projected without new input.
    fn project(&self,_:&mut dyn RenderContext,_:Rect)->bool{false}
    fn paint(&mut self,c:&mut dyn RenderContext,input:WorkspaceInput)->WorkspaceOutput;
    fn flyout(&mut self,c:&mut dyn RenderContext,input:WorkspaceInput)->Vec<WorkspaceTarget>;
    fn activate(&mut self,id:&str)->bool;
    fn key(&mut self,key:&KeyInput,flyout:bool);
    fn suspend(&mut self);
    fn icon(&self,c:&mut dyn RenderContext,r:Rect,product:Product);
    fn spawn(&mut self,key:&str)->Option<Box<dyn Workspace>>;
    fn multiple(&mut self,value:bool);
}
#[derive(Default)]
pub(super) struct Guest{
    pub product:Product,
    pub widget_product:Product,
    frames:[Option<Simulator>;5],
    #[cfg(target_arch="wasm32")]
    mounted:Option<(Product,bool,bool)>,
    pub view:Cell<Option<(Rect,f64)>>,
    pub cover:Cell<Option<Rect>>,
    pub popup:bool,
    pub input:WorkspaceInput,
    pub live:bool,
    pub drag:Option<(f64,f64)>,
    pub failed:bool,
    serial:Cell<u64>,
    last:Option<(Rect,f64)>,
    output:RefCell<WorkspaceOutput>,
    widget:RefCell<Vec<WorkspaceTarget>>,
    native:Option<RefCell<Box<dyn Workspace>>>,
    behind:Vec<(RefCell<Box<dyn Workspace>>,Simulator)>,
}
impl Guest{
    pub fn control(&mut self,cmd:&Value)->Result<(),String>{
        if self.view.get().is_none() || self.popup || self.cover.get().is_some(){
            return Err("guest is not active".into());
        }
        self.native.as_mut().ok_or("no mounted guest")?.get_mut().control(cmd)?;
        if cmd["action"]=="reconnect"{
            self.view.set(None);
            *self.output.get_mut()=Default::default();
        }
        Ok(())
    }

    pub fn peer(&self)->Value{
        let frame=self.output.borrow();
        if let Some(peer)=frame.state.get("peer"){return peer.clone();}
        if self.product.peer(){
            if self.view.get().is_none(){
                return json!({"kind":"parked","ready":false,"failed":false,"pending":0,
                    "retained_tiles":0,"retained_frames":0});
            }
            return json!({"kind":"unavailable","failed":true,"ready":false,
                "reason":"No isolated build selected. HTML requires explicit prototype mode."});
        }
        Value::Null
    }

    pub fn install(&mut self,w:Box<dyn Workspace>){self.native=Some(RefCell::new(w));}
    pub fn linked(&self)->bool{self.native.is_some()}
    pub fn icon(&self,c:&mut dyn RenderContext,r:Rect,product:Product){
        if let Some(n)=&self.native{n.borrow().icon(c,r,product);}
    }
    pub fn reset_frames(&mut self){self.frames=Default::default();}
    pub fn select(&mut self,next:Product,frame:&mut Simulator,recipe:Recipe){
        if self.product==next{return;}
        if let Some(n)=&mut self.native{n.get_mut().suspend();}
        if recipe.device==0{
            let restore=self.frames[next.index()-HQ].take().unwrap_or_else(||recipe.workspace_simulator());
            self.frames[self.product.index()-HQ]=Some(std::mem::replace(frame,restore));
        }
        self.product=next;
        self.failed=false;
        self.drag=None;
        *self.output.get_mut()=Default::default();
    }
    pub fn has_sidebar(&self)->bool{
        if self.product!=Product::Multi{return self.product==Product::Hatchery;}
        let frame=self.output.borrow();
        frame.state["app"].as_str().is_none_or(|s|s=="hq")||frame.state["paired"]==true
    }
    pub fn open_window(&mut self,sim:&mut Simulator,key:&str){
        let Some(n)=&mut self.native else{return;};
        let Some(next)=n.get_mut().spawn(key) else{return;};
        n.get_mut().suspend();
        let other=std::mem::replace(n,RefCell::new(next));
        let next=Recipe::desktop(false,980,660);
        self.behind.push((other,std::mem::replace(sim,next)));
    }
    pub fn raise(&mut self,index:usize,sim:&mut Simulator){
        let Some((other,layout))=self.behind.get_mut(index)else{return;};
        let Some(active)=&mut self.native else{return;};
        active.get_mut().suspend();
        std::mem::swap(active,other);
        std::mem::swap(layout,sim);
    }
    pub fn close_window(&mut self,sim:&mut Simulator){
        if let Some((mut n,previous))=self.behind.pop(){
            n.get_mut().multiple(!self.behind.is_empty());
            self.native=Some(n);*sim=previous;
        }
    }
    pub fn background(&self,d:&mut Draw<'_>,area:Rect){
        if self.product!=Product::Multi{return;}
        for (i,(n,sim)) in self.behind.iter().enumerate(){
            let Some(l)=sim.layout(area) else{continue;};
            let r=l.body;
            let k=l.scale;
            d.hits.push((A::Raise(i),r));
            d.c.save();
            d.c.begin_path();d.c.rounded_rect(r.x,r.y,r.width,r.height,8.*k);d.c.clip();
            d.c.translate(r.x,r.y);d.c.scale(k,k);
            let input=WorkspaceInput{palette:self.input.palette,viewport:logical(r,k),desktop:true,maximized:sim.state()==State::Maximized,
                area:logical(self.input.area,k),seconds:self.input.seconds,..WorkspaceInput::default()};
            n.borrow_mut().paint(d.c,input);
            d.c.restore();
        }
    }
    pub fn cursor(&self)->CursorIcon{self.output.borrow().cursor}
    pub fn key(&mut self,key:&KeyInput,popup:bool)->bool{
        if let Some(n)=&mut self.native{n.get_mut().key(key,popup);true}else{false}
    }
    pub fn item(&self,i:usize)->String{
        self.widget.borrow().get(i).map(|t|t.id.clone()).unwrap_or_default()
    }
    pub fn activate(&mut self,i:usize)->bool{
        let id=self.item(i);
        if self.widget_product!=Product::Multi&&id=="ws:open"{return true;}
        self.native.as_mut().is_some_and(|n|n.get_mut().activate(&id))
    }
    pub fn target(&self,p:(f64,f64))->Option<String>{
        let (r,k)=self.view.get()?;
        let local=((p.0-r.x)/k,(p.1-r.y)/k);
        self.output.borrow().targets.iter().filter(|t|pointer::inside(t.rect,local))
            .min_by(|a,b|(a.rect.width*a.rect.height).total_cmp(&(b.rect.width*b.rect.height))).map(|t|t.id.clone())
    }
    pub fn controls(&self)->Value{
        let mut v=self.status();
        v["serial"]=self.serial.get().into();
        v["pending"]=v["peer"]["pending"].as_u64().unwrap_or(0).into();
        v["items"]=json!([]);
        if let Some((b,k))=self.view.get().filter(|_|!self.popup&&self.cover.get().is_none()){
            let frame=self.output.borrow();
            v["workspace"]=frame.state.clone();
            v["items"]=json!(frame.targets.iter().map(|t|{
                let r=t.rect;
                json!({"id":t.id,"label":t.name,"guest_rect":[r.x,r.y,r.width,r.height],
                    "rect":[b.x+r.x*k,b.y+r.y*k,r.width*k,r.height*k]})
            }).collect::<Vec<_>>());
        }
        v
    }
    pub fn tag(&self)->Value{
        let mut v=self.status();
        if let Some(peer)=v["peer"].as_object_mut(){
            if let Some(frame)=peer.get_mut("frame").and_then(Value::as_object_mut){
                frame.remove("observation");
                frame.remove("capabilities");
                frame.remove("first");
            }
        }
        v
    }
    pub fn status(&self)->Value{
        let r=self.view.get().map(|(r,k)|[r.x,r.y,r.width,r.height,k]);
        let size=self.view.get().map(|(r,k)|[(r.width/k).round() as u32,(r.height/k).round() as u32]);
        let peer=self.peer();
        let outer=if cfg!(target_arch="wasm32"){"web"}else if self.linked(){"uzor"}else{"unlinked"};
        let renderer=peer["identity"]["renderer"].as_str().or_else(||peer["renderer"].as_str())
            .unwrap_or(if peer.is_object(){"unavailable"}else{outer});
        json!({"app":self.product.id(),"widgetApp":self.widget_product.id(),"demo":peer["kind"]!="native",
            "viewport":r,"logicalSize":size,"failed":self.failed||peer["failed"]==true,"mounted":r.is_some(),
            "peer":peer,"identity":peer["identity"],"kind":peer["kind"],"freshness":peer["freshness"],
            "windows":if self.product==Product::Multi{self.behind.len()+1}else{1},"renderer":renderer,"host_renderer":outer,"widget":self.popup})
    }
    pub fn paint(&self,c:&mut dyn RenderContext,view:Rect,k:f64,active:bool){
        if !self.live && self.native.as_ref().is_some_and(|n|n.borrow().project(c,logical(view,k))){return;}
        if active{self.view.set(Some((view,k)));}
        let Some(n)=&self.native else{return;};
        let mut input=self.input;
        input.viewport=logical(view,k);
        input.area=logical(input.area,k);
        input.point=input.point.filter(|&p|active&&!self.popup&&(input.down||pointer::inside(view,p)))
            .map(|(x,y)|((x-view.x)/k,(y-view.y)/k));
        input.down&=input.point.is_some();
        let frame=n.borrow_mut().paint(c,input);
        *self.output.borrow_mut()=frame;
        self.serial.set(self.serial.get()+1);
    }
    pub fn flyout(&self,d:&mut Draw<'_>,area:Rect){
        let Some(n)=&self.native else{return;};
        d.hits.clear();
        d.hits.push((A::WidgetDismiss,area));
        let targets=n.borrow_mut().flyout(d.c,self.input);
        for (i,t) in targets.iter().enumerate(){d.hits.push((A::WidgetItem(i),t.rect));}
        *self.widget.borrow_mut()=targets;
    }
    pub fn command(&mut self)->Option<WindowRequest>{self.output.get_mut().command.take()}
    pub fn sync(&mut self,active:bool)->bool{
        let view=self.view.get();
        if !active{self.failed=false;}
        if self.failed{return false;}
        #[cfg(target_arch="wasm32")]
        let mode=view.map(|_|(self.product,self.input.desktop,self.input.phone));
        #[cfg(target_arch="wasm32")]
        if view!=self.last||mode!=self.mounted||!active&&self.last.is_some(){
            self.mounted=mode;
            let (r,k)=view.unwrap_or((Rect::new(0.,0.,0.,0.),if active{1.}else{0.}));
            self.failed=mount(r.x,r.y,r.width,r.height,k,self.input.desktop,self.product.key(),self.input.phone).is_err();
        }
        #[cfg(target_arch="wasm32")]
        if view.is_some(){
            let r=self.cover.get().or_else(||self.widget.get_mut().first().filter(|_|self.popup).map(|t|t.rect)).unwrap_or_default();
            popup(r.x,r.y,r.width,r.height,self.popup,self.input.overlay);
        }
        if view.is_none()&&self.last.is_some(){
            if let Some(n)=&mut self.native{n.get_mut().suspend();}
            *self.output.get_mut()=Default::default();
            self.drag=None;
        }
        self.last=view;
        self.linked()&&(self.popup||view.is_some()&&(!cfg!(target_arch="wasm32")||self.product==Product::Hatchery||self.output.borrow().state["dev"]==true))
    }
}
#[cfg(target_arch="wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
extern "C"{
    #[wasm_bindgen(js_name=uzorHumanPopup)]
    fn popup(x:f64,y:f64,w:f64,h:f64,widget:bool,overlay:bool);
    #[wasm_bindgen(catch,js_name=uzorHumanWorkspace)]
    fn mount(x:f64,y:f64,w:f64,h:f64,k:f64,desktop:bool,key:&str,phone:bool)->Result<(),wasm_bindgen::JsValue>;
}
