//! Run either print workshop on the native host.
use uzor_examples::{atelier::{Atelier,Scene}, page_app::PageApp};
use uzor_framework::host::native::{NativeOptions, run_native};

fn main() -> Result<(), uzor_framework::FrameworkError> {
    let scene = match std::env::args().nth(1).as_deref() {
        Some("budget") => Scene::Budget,
        Some("poster") | None => Scene::Poster,
        _ => { eprintln!("Usage: atelier [poster|budget]"); return Ok(()); }
    };
    let app = PageApp::new(Atelier::new(scene));
    let cfg = app.runtime_config();
    run_native(app, cfg, NativeOptions::default())
}
