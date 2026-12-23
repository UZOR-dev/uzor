//! File runner and persistent v1 JSON-lines transport for paired guests.
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use uzor_framework::parity::{Lab, builtin};

fn incomplete(reason: impl ToString) -> Value {
    json!({"version":1,"status":"incomplete","missing":[reason.to_string()],"first":null,"events":[]})
}

fn failure(report: &mut Value, error: impl ToString) {
    report["status"] = json!("incomplete");
    if let Some(errors) = report["missing"].as_array_mut() { errors.push(json!(error.to_string())); }
}

fn status(report: &Value) -> ExitCode {
    ExitCode::from(match report["status"].as_str() { Some("pass") => 0, Some("fail") => 1, _ => 2 })
}

fn stdio() -> ExitCode {
    let mut lab = Lab::default();
    let mut output = std::io::stdout().lock();
    let mut result = ExitCode::SUCCESS;
    for line in std::io::stdin().lock().lines() {
        let reply = match line {
            Ok(line) => match serde_json::from_str::<Value>(&line) {
                Ok(command) => lab.command(command),
                Err(e) => incomplete(e),
            },
            Err(e) => incomplete(e),
        };
        result = status(&reply);
        if writeln!(output,"{reply}").and_then(|_| output.flush()).is_err() { return ExitCode::from(2); }
    }
    result
}

#[cfg(not(target_arch = "wasm32"))]
fn artifacts(dir: &Path, lab: &Lab, report: &mut Value) -> Result<(),String> {
    use uzor_devtools::compare::{CompareOptions, MapMode, Region, compare_screenshots};
    for k in ["a","b","hits","pixels"] {
        std::fs::write(dir.join(format!("{k}.png")),lab.png(k)?).map_err(|e| e.to_string())?;
    }
    let dpr = report["dpr"].as_f64().ok_or("missing dpr")?;
    let mut regions = Vec::new();
    if let Some(items) = report["a"]["interaction"]["bounds"].as_array() {
        for target in items {
            let [x,y,w,h]: [f64;4] = serde_json::from_value(target["clipped"].clone()).map_err(|e| e.to_string())?;
            let left = (x*dpr).round() as u32;
            let top = (y*dpr).round() as u32;
            let width = (((x+w)*dpr).round() as u32).saturating_sub(left);
            let height = (((y+h)*dpr).round() as u32).saturating_sub(top);
            if width > 0 && height > 0 {
                regions.push(Region { name:target["name"].as_str().unwrap_or("guest").to_owned(),
                    x:left, y:top, w:width, h:height });
            }
        }
    }
    let opts = CompareOptions { tol:0, regions, map:MapMode::Thermal };
    let diff = compare_screenshots(&dir.join("a.png"), &dir.join("b.png"),
        Some(&dir.join("compare.png")), Some(&dir.join("thermal.png")), &opts).map_err(|e| e.to_string())?;
    report["rgb_compare"] = json!({"changed":diff.overall.changed,"max":diff.overall.max,
        "regions":diff.regions.iter().zip(&opts.regions).map(|((name,stats),r)|
            json!({"id":name,"bounds":[r.x,r.y,r.w,r.h],"changed":stats.changed,
                "pixels":stats.pixels,"max":stats.max})).collect::<Vec<_>>()});
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn artifacts(_: &Path, _: &Lab, _: &mut Value) -> Result<(),String> {
    Err("use the in-process frame API on web".into())
}

fn run(name: &str, lab: &mut Lab, source: &mut Value) -> Result<Value,String> {
    let case = match builtin(name) {
        Some(case) => case,
        None => serde_json::from_slice(&std::fs::read(name).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?,
    };
    *source = case.clone();
    let loaded = lab.command(json!({"version":1,"op":"load","case":case}));
    if loaded["missing"] != json!([]) { return Ok(loaded); }
    let mut report = lab.command(json!({"version":1,"op":"run"}));
    report["initial_pixels"] = loaded["pixels"].clone();
    report["initial_hits"] = loaded["hits"].clone();
    Ok(report)
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut name = None;
    let mut dir = None::<PathBuf>;
    let mut save = false;
    let mut bad = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--stdio" => return stdio(),
            "--case" => name = args.next(),
            "--out" => dir = args.next().map(PathBuf::from),
            "--artifacts" => save = true,
            _ => bad = true,
        }
    }
    let mut lab = Lab::default();
    let mut source = Value::Null;
    let mut report = match name {
        Some(name) if !bad && dir.is_some() => run(&name, &mut lab, &mut source).unwrap_or_else(incomplete),
        _ => incomplete("usage: uzor-parity --case NAME_OR_PATH --out DIR [--artifacts] | --stdio"),
    };
    if let Some(dir) = dir {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            failure(&mut report,e);
        } else {
            if source["inspection"].is_object() || source["inspection"]==true {
                if let Err(e) = std::fs::write(dir.join("case.json"),source.to_string()) { failure(&mut report,e); }
            }
            for (file,png) in lab.inspection_files() {
                if let Err(e) = std::fs::write(dir.join(file),png) { failure(&mut report,e); }
            }
            if (save || report["status"] == "fail") && lab.rgba("a").is_some() {
                if let Err(e) = artifacts(&dir, &lab, &mut report) { failure(&mut report,e); }
            }
            if let Err(e) = std::fs::write(dir.join("report.json"),report.to_string()) { failure(&mut report,e); }
        }
    }
    println!("{report}");
    status(&report)
}
