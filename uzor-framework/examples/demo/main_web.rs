//! Web entry. Enable `web-urx` for URX CPU and `dev-control` for the
//! optional `?dev=1` browser bridge. Plain `web` keeps Canvas2D.
//!
//! `cdylib` for `wasm32-unknown-unknown`. The page provides
//! `<canvas id="uzor-demo">`.
//!
//! ```text
//! cargo check -p uzor-framework --release --example demo_web \
//!     --target wasm32-unknown-unknown --features web
//! ```

#[path = "mod.rs"]
mod demo;

use demo::{DemoApp, CANVAS_ID};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

/// Start the same demo with the selected host options.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen(start))]
pub fn start_web() {
    use uzor_framework::host::{run_web_with, WebOptions};
    let opts = WebOptions::default();
    #[cfg(feature = "web-urx")]
    let opts = opts.urx_cpu();
    #[cfg(feature = "dev-control")]
    let opts = opts.dev_control(uzor_framework::host::WebDevControl::new("uzor-demo"));
    // Keep this example event-driven. A display scale change must wake an idle host.
    let mut config = DemoApp::runtime_config();
    config.tick = uzor::render::TickRate::Dirty;
    run_web_with(CANVAS_ID, DemoApp::new(), config, opts).expect("start demo web host");
}
