//! The packer selects the page before handing control to the Framework.
#[cfg(target_arch="wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch="wasm32")]
#[wasm_bindgen]
pub fn open_atelier(name:&str) -> Result<(),JsValue> {
    use uzor_examples::{atelier::{Atelier,Scene}, page_app::PageApp};
    if name=="calc" {
        let app=PageApp::new(uzor_examples::pocket::Pocket::default());
        let cfg=app.runtime_config();
        return uzor_framework::host::start_web("garden",app,cfg).map_err(|e|JsValue::from_str(&e.to_string()));
    }
    if name=="line" {
        let app=PageApp::new(uzor_examples::line_show::Show::default());
        let cfg=app.runtime_config();
        return uzor_framework::host::start_web("garden",app,cfg).map_err(|e|JsValue::from_str(&e.to_string()));
    }
    let scene=match name {
        "poster"=>Scene::Poster,
        "budget"=>Scene::Budget,
        _=>return Err(JsValue::from_str("Unknown workshop")),
    };
    let app=PageApp::new(Atelier::new(scene));
    let cfg=app.runtime_config();
    uzor_framework::host::start_web("garden",app,cfg).map_err(|e|JsValue::from_str(&e.to_string()))
}
