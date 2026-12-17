//! Use the same PageApp, widget coordinator and dev dispatcher on the web.
#[cfg(target_arch="wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch="wasm32")]
#[wasm_bindgen]
pub fn open_studio(score:&str, media:Vec<u8>, feed:&str)->Result<(),JsValue>{
    use uzor_examples::{page_app::{Page,PageApp},studio::Studio};
    use uzor_framework::host::{run_web_with,WebDevControl,WebOptions};
    let app=PageApp::new(Studio::web_project(score,media,feed).map_err(|why|JsValue::from_str(&why))?);
    let config=app.runtime_config();
    let options=WebOptions::default().reserve_shortcuts(app.page.local_shortcuts())
        .dev_control(WebDevControl::new("uzor-studio"));
    run_web_with("studio",app,config,options).map_err(|why|JsValue::from_str(&why.to_string()))
}
