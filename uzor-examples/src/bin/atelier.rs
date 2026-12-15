//! Workshop examples on the native host.
use uzor_examples::{atelier::{Atelier,Scene}, page_app::PageApp};
use uzor_framework::host::native::{NativeOptions, run_native};

fn main() -> Result<(), uzor_framework::FrameworkError> {
    let name=std::env::args().nth(1);
    if name.as_deref() == Some("calc") {
        let app=PageApp::new(uzor_examples::pocket::Pocket::default());
        let cfg=app.runtime_config();
        return run_native(app, cfg, NativeOptions::default());
    }
    if name.as_deref() == Some("line") {
        let app = PageApp::new(uzor_examples::line_show::Show::default());
        let cfg = app.runtime_config();
        return run_native(app, cfg, NativeOptions::default());
    }
    let scene = match name.as_deref() {
        Some("budget") => Scene::Budget,
        Some("poster") | None => Scene::Poster,
        _ => { eprintln!("Usage: atelier [poster|budget|line|calc]"); return Ok(()); }
    };
    let app = PageApp::new(Atelier::new(scene));
    let cfg = app.runtime_config();
    run_native(app, cfg, NativeOptions::default())
}
