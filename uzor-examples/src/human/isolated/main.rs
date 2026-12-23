//! Same Human page, isolated from the optional HQ multi-app and its assets.
#[path="../adapter.rs"]
mod adapter;
#[path="../preview.rs"]
mod preview;
mod prototype;

use uzor_examples::{human::Human,page_app::PageApp};
use uzor_framework::host::native::{DevControlConfig,NativeOptions,run_native};

fn main() -> Result<(),String> {
    let mut page=Human::open(None)?;
    let mut args=std::env::args().skip(1);
    let mut start=None;
    while let Some(arg)=args.next() {
        match arg.as_str() {
            "--dev"|"--headless"=>{},
            "--app"=>start=Some(args.next().ok_or("missing launcher slot")?),
            _=>return Err("uzor-human [--app SLOT] --dev --headless".into()),
        }
    }
    if let Some(native)=adapter::selected()? {
        page.install_workspace(Box::new(native));
    } else if let Some(web)=prototype::selected()? {
        page.install_workspace(Box::new(web));
    }
    if let Some(slot)=start {page.open_product(&slot);}
    let app=PageApp::new(page);
    let config=app.runtime_config();
    let mut dev=DevControlConfig::new("uzor-human","Uzor HUS · Isolated");
    dev.headless=true;
    run_native(app,config,NativeOptions{dev_control:Some(dev),..Default::default()})
        .map_err(|e|e.to_string())
}
