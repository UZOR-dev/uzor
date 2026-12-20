//! Native development entry for the HUS pair surface.
use uzor_examples::human_parity::{guest,Source,Viewer};
use uzor_framework::host::native::{DevControlConfig,NativeOptions,run_native};

fn main() -> Result<(),String> {
    let mut args = std::env::args_os().skip(1);
    let mut sources = Vec::new();
    let mut port = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--dev"|"--headless") => {}
            Some("--case") if sources.len()<8 =>
                sources.push(Source::File(args.next().ok_or("missing case file")?.into())),
            Some("--connect") => port = Some(args.next().and_then(|s| s.to_str()?.parse::<u16>().ok())
                .filter(|&p|p>0).ok_or("missing loopback port")?),
            _ => return Err("uzor-hus-parity [--dev --headless] [--connect PORT] [--case FILE ...]".into()),
        }
    }
    if sources.is_empty() { sources = guest::samples()?; }
    let open = port.map(guest::loopback).unwrap_or_else(guest::local);
    let viewer = Viewer::new(open,sources)?;
    let config = viewer.config();
    let options = NativeOptions {
        dev_control:DevControlConfig::from_args_env("uzor-hus-parity","Uzor HUS Parity","UZOR_HUS_PARITY_DEV")
            .map(|mut c| {c.headless=true;c}),
        ..Default::default()
    };
    run_native(viewer,config,options).map_err(|e|e.to_string())
}
