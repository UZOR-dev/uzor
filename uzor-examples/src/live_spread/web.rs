//! Run the same editor in the browser, with no development transport.
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    let app = uzor_examples::page_app::PageApp::new(uzor_examples::live_spread::Garden::default());
    let cfg = app.runtime_config();
    uzor_framework::host::start_web("garden", app, cfg).map_err(|e| JsValue::from_str(&e.to_string()))
}
