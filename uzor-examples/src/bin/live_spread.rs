//! Interactive composition example on the regular native host.
use uzor_examples::{live_spread::Garden, page_app::PageApp};
use uzor_framework::host::native::{NativeOptions, run_native};

fn main() -> Result<(), uzor_framework::FrameworkError> {
    let app = PageApp::new(Garden::default());
    let cfg = app.runtime_config();
    run_native(app, cfg, NativeOptions::default())
}
