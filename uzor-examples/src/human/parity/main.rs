//! Native development entry for the HUS pair surface.
use uzor_examples::human_parity::{guest,Source,Viewer,replay};
use uzor_framework::host::native::{DevControlConfig,NativeOptions,run_native};

const HELP:&str = "uzor-hus-parity [--dev --headless] [--connect PORT] [--case FILE_OR_ID ...] [--out NEW_DIR]";

fn main() -> std::process::ExitCode {
    match run() {
        Ok(code)=>code.into(),
        Err(message)=>{eprintln!("{message}"); 2.into()}
    }
}

fn run() -> Result<u8,String> {
    let mut args = std::env::args_os().skip(1);
    let mut sources = Vec::new();
    let mut port = None;
    let mut out = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--dev"|"--headless") => {}
            Some("--help"|"-h") => { println!("{HELP}"); return Ok(0); }
            Some("--case") if sources.len()<8 => {
                let path=args.next().ok_or("missing case file")?;
                let builtin=path.to_str().and_then(uzor_framework::parity::builtin);
                sources.push(builtin.map(Source::Embedded).unwrap_or_else(||Source::File(path.into())));
            }
            Some("--out") if out.is_none() =>
                out=Some(std::path::PathBuf::from(args.next().ok_or("missing output directory")?)),
            Some("--connect") => port = Some(args.next().and_then(|s| s.to_str()?.parse::<u16>().ok())
                .filter(|&p|p>0).ok_or("missing loopback port")?),
            _ => return Err(HELP.into()),
        }
    }
    let open = port.map(guest::loopback).unwrap_or_else(guest::local);
    if let Some(dir) = out {
        if sources.len()!=1 {return Err("--out requires exactly one --case".into());}
        let report=replay(open,sources.remove(0),&dir)?;
        println!("{}",serde_json::json!({"version":1,"case_id":report["case_id"],"status":report["status"],
            "report":dir.join("report.json"),"missing":report["missing"],"first":report["first"]["step_id"],
            "earliest":report["hus"]["earliest"]["step_id"]}));
        return Ok(match report["status"].as_str(){Some("pass")=>0,Some("fail")=>1,_=>2});
    }
    if sources.is_empty() { sources = guest::samples()?; }
    let viewer = Viewer::new(open,sources)?;
    let config = viewer.config();
    let options = NativeOptions {
        dev_control:DevControlConfig::from_args_env("uzor-hus-parity","Uzor HUS Parity","UZOR_HUS_PARITY_DEV")
            .map(|mut c| {c.headless=true;c}),
        ..Default::default()
    };
    run_native(viewer,config,options).map_err(|e|e.to_string())?;
    Ok(0)
}
