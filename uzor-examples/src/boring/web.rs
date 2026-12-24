//! Same framework page, commands and input as the native host.
#[cfg(target_arch="wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch="wasm32")]
#[wasm_bindgen]
pub fn chat_crc(previous:u32,chunk:&[u8])->u32{
    let mut crc=crc32fast::Hasher::new_with_initial(previous);
    crc.update(chunk);
    crc.finalize()
}

#[cfg(target_arch="wasm32")]
#[wasm_bindgen]
pub fn open_boring(source:&str,example:bool,play:bool)->Result<(),JsValue>{
    open_boring_template(source,example,play,"")
}

#[cfg(target_arch="wasm32")]
#[wasm_bindgen]
pub fn open_boring_template(source:&str,example:bool,play:bool,template:&str)->Result<(),JsValue>{
    use uzor_examples::{page_app::{Page,PageApp},boring::Boring};
    use uzor_framework::host::{run_web_with,WebDevControl,WebOptions};
    let mut page=Boring::open((!source.is_empty()).then_some(source))
        .map_err(|why|JsValue::from_str(&why))?;
    if source.is_empty()&&!example&&!play{
        if template=="blank"{page.blank();}
        else if let Some(key)=template.strip_prefix("study/"){page.open_study(key).map_err(|why|JsValue::from_str(&why))?;}
        else{page.browse(template).map_err(|why|JsValue::from_str(&why))?;}
    }
    if source.is_empty()&&example{page.example();}
    if play{page.play();}
    let app=PageApp::new(page);
    let config=app.runtime_config();
    let options=WebOptions::default().reserve_shortcuts(app.page.local_shortcuts())
        .dev_control(WebDevControl::new("uzor-boring"));
    run_web_with("boring",surface::Host(app),config,options).map_err(|why|JsValue::from_str(&why.to_string()))
}

// Keep the single-page contract intact. The browser only gets a repaint hook
// for asynchronous file selection, decoder metadata and guest resize events.
#[cfg(target_arch="wasm32")]
mod surface{
    use super::*;
    use serde_json::Value;
    use uzor_examples::{page_app::{PageApp,PageSpec,PageOverlay},boring::Boring};
    use uzor_framework::{App,Handle,InitCx,PanelCx,OverlayCx,Intent,IntentCx,WindowId,
        ChromeModel,OverlayModel,automation::CursorFrame};
    thread_local! {
        static HANDLE:std::cell::RefCell<Option<Handle<PageSpec>>> = const{std::cell::RefCell::new(None)};
    }
    #[wasm_bindgen]
    pub fn ade_repaint(){
        HANDLE.with(|slot|if let Some(h)=slot.borrow().as_ref(){
            if let Some(win)=h.snapshot().windows.first(){let _=h.request_repaint(win.id);}
        });
    }
    pub(super) struct Host(pub PageApp<Boring>);
    impl App for Host{
        type Spec=PageSpec;
        fn init(&mut self,cx:&mut InitCx<'_,PageSpec>){
            HANDLE.with(|slot|slot.replace(Some(cx.handle())));
            self.0.init(cx);
        }
        fn shutdown(&mut self){HANDLE.with(|slot|slot.take());self.0.shutdown();}
        fn chrome_model(&self,w:WindowId)->ChromeModel{self.0.chrome_model(w)}
        fn overlay_model(&self,w:WindowId,id:PageOverlay)->OverlayModel{self.0.overlay_model(w,id)}
        fn panel(&mut self,cx:&mut PanelCx<'_,PageSpec>){self.0.panel(cx)}
        fn overlay_body(&mut self,cx:&mut OverlayCx<'_,PageSpec>){self.0.overlay_body(cx)}
        fn intent(&mut self,i:Intent<PageSpec>,cx:&mut IntentCx<'_,PageSpec>){self.0.intent(i,cx)}
        fn automation_cursor(&self,w:WindowId,f:Option<CursorFrame>){self.0.automation_cursor(w,f)}
        fn automation_state(&self)->Option<String>{self.0.automation_state()}
        fn dev_methods(&self)->Vec<(String,bool)>{self.0.dev_methods()}
        fn dev_rpc(&self,m:&str,p:&Value)->Option<Result<Value,String>>{self.0.dev_rpc(m,p)}
        fn automation_command(&mut self,v:&Value)->Option<Result<Value,String>>{self.0.automation_command(v)}
    }
}

mod bundle;
