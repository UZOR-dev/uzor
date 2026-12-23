//! Offline HQ web shell plus the same companion DOM as the Windows host.
#![cfg(target_arch="wasm32")]
use wasm_bindgen::prelude::*;
use uzor::{Rect,render::RenderContext};
use uzor_examples::human::{Product,Workspace,WorkspaceInput,WorkspaceOutput,WorkspaceTarget};
use hq_app::surfaces;
mod flyout;
mod chat;
#[allow(dead_code)]
#[path="../../../../../haddock/hatchery/crates/hq-uzor/app/src/companion/mod.rs"]
mod companion;
#[allow(dead_code)]
#[path="../../../../../haddock/hatchery/crates/hq-uzor/app/src/theme.rs"]
mod theme;
#[allow(dead_code)]
#[path="../../../../../haddock/hatchery/crates/hq-uzor/shell-web/examples/fixtures/marks.rs"]
mod marks;

// The native tray module takes two style sheets and a stationary logo from its shell.
mod style{
    pub fn packed(i:usize)->&'static str{
        match i{4=>uzor::ui::domkit::KIT_CSS,5=>uzor::ui::dash::DASH_CSS,_=>unreachable!()}
    }
}
mod anim{
    use super::*;
    use uzor::ui::widgets::atomic::ring_mark::{draw_ring_mark,RingMarkStyle,RingMarkPose};
    pub fn logo_button(rect:Rect,_:f64,_:&(),_:bool,_:&str)->Rect{rect}
    pub fn paint_node(c:&mut dyn RenderContext,_:&Rect,r:Rect){
        let mark=RingMarkStyle{sides:6,radius:27.,width:7.5,points:4,star_outer:16.5,star_inner:5.94,
            ring_color:"#f4f2ee",star_color:"#f5a524",background:"#101010",camera:150.};
        draw_ring_mark(c,r,&mark,&RingMarkPose::REST);
    }
}
#[wasm_bindgen]
extern "C"{
    #[wasm_bindgen(js_name=uzorHumanUnderlay)]
    fn underlay(w:f64,h:f64,desktop:bool);
    #[wasm_bindgen(js_name=uzorHumanSelect)]
    fn choose(key:&str,beside:bool);
    #[wasm_bindgen(js_name=uzorHumanInput)]
    fn pointer(x:f64,y:f64,inside:bool,down:bool,dx:f64,dy:f64,context:bool);
    #[wasm_bindgen(js_name=uzorHumanKey)]
    fn key_event(phase:&str,key:&str);
    #[wasm_bindgen(js_name=uzorHumanDev)]
    fn dev_enabled()->bool;
    #[wasm_bindgen(js_name=uzorHumanPrototype)]
    fn prototype(key:&str)->bool;
    #[wasm_bindgen(js_name=uzorHumanDocument)]
    fn dev_document(key:&str)->Option<web_sys::Document>;
    #[wasm_bindgen(js_name=uzorHumanCursor)]
    fn dev_cursor()->String;
}

// Accessibility nodes belong to the embedded document. Limit the Dev map to
// the visible part of each control before the host projects it into the device.
fn surface_targets(doc:&web_sys::Document,product:Product)->Vec<WorkspaceTarget>{
    let mut targets=Vec::new();
    let Some(root)=doc.document_element() else{return targets;};
    let (w,h)=(root.client_width() as f64,root.client_height() as f64);
    if product.peer(){
        targets.push(WorkspaceTarget{id:format!("peer:{}",product.key()),name:product.name().into(),rect:Rect::new(0.,0.,w,h)});
    }
    let Ok(nodes)=doc.query_selector_all("#uzor-a11y [role]") else{return targets;};
    for i in 0..nodes.length(){
        let Some(node)=nodes.item(i) else{continue;};
        // querySelectorAll returns elements in a different JS realm.
        let el:web_sys::Element=node.unchecked_into();
        if el.get_attribute("aria-disabled").as_deref()==Some("true")||el.get_attribute("aria-hidden").as_deref()==Some("true"){continue;}
        let r=el.get_bounding_client_rect();
        let (x,y)=(r.left().max(0.),r.top().max(0.));
        let (right,bottom)=(r.right().min(w),r.bottom().min(h));
        if x<right&&y<bottom{
            targets.push(WorkspaceTarget{id:el.id(),name:el.get_attribute("aria-label").unwrap_or_default(),
                rect:Rect::new(x,y,right-x,bottom-y)});
        }
    }
    targets
}

struct Web{
    companion:companion::Companion,
    widgets:companion::Companion,
    chat:Option<chat::Chat>,
    product:Product,
    tray:flyout::Flyout,
    point:Option<(f64,f64)>,
    held:bool,
}
impl Workspace for Web{
    fn paint(&mut self,c:&mut dyn RenderContext,i:WorkspaceInput)->WorkspaceOutput{
        self.product=i.product;
        if i.product==Product::Hatchery{
            if self.chat.is_none(){self.chat=chat::Chat::new(None).ok();}
            return self.chat.as_mut().map(|app|app.paint(c,i)).unwrap_or_default();
        }
        if !prototype(i.product.key()){return WorkspaceOutput::default();}
        let peer=serde_json::json!({"kind":"html-prototype","renderer":"browser","document":i.product.key()});
        use uzor::CursorIcon as Icon;
        if i.overlay{underlay(i.viewport.width,i.viewport.height,i.desktop);}
        if self.point!=i.point||self.held!=i.down||i.context||i.wheel!=(0.,0.){
            let (x,y)=i.point.or(self.point).unwrap_or_default();
            pointer(x,y,i.point.is_some(),i.down,i.wheel.0,i.wheel.1,i.context);
            self.point=i.point;
            self.held=i.down;
        }
        if !dev_enabled(){return WorkspaceOutput{state:serde_json::json!({"peer":peer}),..Default::default()};}
        let Some(doc)=dev_document(i.product.key()) else{
            return WorkspaceOutput{state:serde_json::json!({"dev":true,"peer":peer}),..Default::default()};
        };
        let attr=|name:&str|doc.body().and_then(|b|b.get_attribute(name));
        let app=if i.product==Product::Multi{attr("data-app").unwrap_or_else(||"hq".into())}else{i.product.key().into()};
        let paired=i.product==Product::Multi&&attr("data-layout").as_deref()==Some("side");
        let cursor=match dev_cursor().as_str(){
            "pointer"=>Icon::PointingHand,"text"=>Icon::Text,"move"=>Icon::Move,
            "grab"=>Icon::Grab,"grabbing"=>Icon::Grabbing,"crosshair"=>Icon::Crosshair,
            "ew-resize"=>Icon::ResizeHorizontal,"ns-resize"=>Icon::ResizeVertical,_=>Icon::Default,
        };
        let targets=surface_targets(&doc,i.product);
        WorkspaceOutput{state:serde_json::json!({"app":app,"paired":paired,"dev":true,"peer":peer}),cursor,targets,command:None}
    }
    fn flyout(&mut self,c:&mut dyn RenderContext,i:WorkspaceInput)->Vec<WorkspaceTarget>{
        self.tray.paint(if i.widget==Product::Multi{&self.companion}else{&self.widgets},c,i)
    }
    fn activate(&mut self,id:&str)->bool{
        if self.tray.widget!=Product::Multi{self.widgets.activate(id);return false;}
        if matches!(id,"ws:open"|"ws:beside"){
            choose(self.companion.active(),id=="ws:beside");
            return true;
        }
        if id.starts_with("ws:choose:"){self.tray.scroll=0.;}
        self.companion.activate(id);
        false
    }
    fn key(&mut self,key:&uzor_framework::KeyInput,flyout:bool){
        if flyout{self.tray.key(if self.tray.widget==Product::Multi{&self.companion}else{&self.widgets},key);return;}
        if self.product==Product::Hatchery{
            if let Some(chat)=&mut self.chat{chat.key(key);}
            return;
        }
        let name=key.text.as_ref().filter(|v|!v.is_empty()).cloned().unwrap_or_else(||format!("{:?}",key.code));
        key_event(if key.state==uzor_framework::KeyState::Down{"keydown"}else{"keyup"},&name);
    }
    fn icon(&self,c:&mut dyn RenderContext,r:Rect,product:Product){
        if let Some(a)=marks::APPS.iter().find(|a|a.key==product.key()){(a.paint)(c,r,2.);}
        else{anim::paint_node(c,&r,r);}
    }
    fn suspend(&mut self){
        if let Some(chat)=&mut self.chat{chat.leave();}
        if let Some((x,y))=self.point.take(){pointer(x,y,false,false,0.,0.,false);}
        self.held=false;
    }
    fn spawn(&mut self,_:&str)->Option<Box<dyn Workspace>>{None}
    fn multiple(&mut self,_:bool){}
}

#[wasm_bindgen]
pub fn open_human(source:&str,example:bool,play:bool,route:&str,hat:&[u8],palm:&[u8])->Result<(),JsValue>{
    use uzor_examples::{page_app::{Page,PageApp},human::Human};
    use uzor_framework::host::{run_web_with,WebDevControl,WebOptions};
    let mut page=Human::open((!source.is_empty()).then_some(source))
        .map_err(|why|JsValue::from_str(&why))?;
    marks::install(hat.to_vec(),palm.to_vec()).map_err(JsValue::from_str)?;
    page.install_workspace(Box::new(Web{widgets:companion::Companion::new(marks::APPS),chat:None,
        product:Product::Multi,companion:companion::Companion::new(marks::APPS),tray:Default::default(),point:None,held:false}));
    if example||play||route=="boring"{page.open_boring();}
    if source.is_empty()&&example{page.example();}
    if play{page.play();}
    page.open_product(route);
    let app=PageApp::new(page);
    let config=app.runtime_config();
    let options=WebOptions::default().reserve_shortcuts(app.page.local_shortcuts())
        .dev_control(WebDevControl::new("uzor-human"));
    run_web_with("boring",app,config,options).map_err(|why|JsValue::from_str(&why.to_string()))
}

#[path="../boring/bundle.rs"]
mod bundle;
