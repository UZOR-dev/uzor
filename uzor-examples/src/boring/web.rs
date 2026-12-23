//! Same framework page, commands and input as the native host.
#[cfg(target_arch="wasm32")]
use wasm_bindgen::prelude::*;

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
        else{page.browse(template).map_err(|why|JsValue::from_str(&why))?;}
    }
    if source.is_empty()&&example{page.example();}
    if play{page.play();}
    let app=PageApp::new(page);
    let config=app.runtime_config();
    let options=WebOptions::default().reserve_shortcuts(app.page.local_shortcuts())
        .dev_control(WebDevControl::new("uzor-boring"));
    run_web_with("boring",app,config,options).map_err(|why|JsValue::from_str(&why.to_string()))
}

mod bundle;
