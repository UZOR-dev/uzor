//! `uzor-dev` — call a running app's dev-control RPC.
//!
//! ```text
//! uzor-dev [--app DIR] [--pid N] [--file PATH] <method> [ARGS...] [--out FILE]
//!
//!   uzor-dev ping
//!   uzor-dev dump-tree [widgets=true]
//!   uzor-dev click '#lh-bind'            (a selector, or x=10 y=20)
//!   uzor-dev check-hover id=apps:modes hold_ms=500 leave_ms=300 -o hover.png
//!   uzor-dev watch id=apps:modes action='{"method":"click","params":{"id":"apps:modes"}}' -o watch.json
//!   uzor-dev type 'hello' [selector='#field']
//!   uzor-dev key Enter
//!   uzor-dev scroll '#list' dy=-120
//!   uzor-dev drag x=78 y=90 dx=0 dy=100 steps=12
//!   uzor-dev input events=@input.json
//!   uzor-dev screenshot --out shot.png
//!   uzor-dev --pid 1234 screenshot source=compositor -o window.png
//!   uzor-dev --pid 1234 video duration_ms=15000 -o demo.mov
//!   uzor-dev --app DIR --pid PID shoot hwnd=N plan=@shots.json -o NEW_DIR
//!   uzor-dev promo control score.json previews
//!   uzor-dev promo desk score.json studio.html
//!   uzor-dev promo render --score score.json --out film --capture demo.mov
//!   uzor-dev --app my-app --pid 1234 live prefix=toolbar:
//!   uzor-dev --app my-app --pid 1234 remember-window hwnd=5678
//!   uzor-dev capture out_dir=frames frames=5 interval_ms=100
//!   uzor-dev state
//!   uzor-dev wait-for '#lh-bind' [state=gone] [timeout_ms=5000]
//!   uzor-dev wait-for cond='{"screen":"main"}'
//!   uzor-dev settle [300]                (idle_ms)
//!   uzor-dev record on    /  uzor-dev record off --out session.jsonl
//!   uzor-dev replay session.jsonl [speed=2] [secrets=@secrets.json]
//!   uzor-dev events [since=0] [wait_ms=5000]
//!   uzor-dev raw '{"method":"ping"}'
//!   uzor-dev compare ref.png port.png [out.png] [--heatmap heat.png] [--tol 8] [--max-changed 0] [--json]
//! ```
//!
//! `compare` is local and can report statistics without writing images.
//!
//! ARGS are `key=value` pairs (a value that parses as JSON is taken as
//! JSON), or one JSON object, or for click/hover/focus/scroll a bare
//! selector, for type the text, for key the chord, for wait-for the target
//! selector, for settle the idle time, for record `on`/`off`, for replay the
//! JSONL file. A value `@PATH` is read from that file (for replay
//! `events=@…` / `secrets=@…`, so secrets stay off the command line).
//! `record off --out FILE` writes the JSONL there. The discovery file is
//! found under `$XDG_RUNTIME_DIR/<app>/` (else `~/.config/<app>/`); `--app`
//! defaults to `hatchery-hq`, or `UZOR_DEV_APP`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use base64::Engine as _;
use serde_json::{json, Map, Value};
use uzor_devtools::compare::{compare_screenshots, CompareError, CompareOptions, MapMode, PixelStats, Region};
use uzor_devtools::discovery::{self, DiscoveryInfo};
use uzor_devtools::server::http_call;

#[path = "uzor-dev/check_hover.rs"]
mod check_hover;
#[path = "uzor-dev/video.rs"]
mod video;
#[path = "uzor-dev/live.rs"]
mod live;
#[path = "uzor-dev/promo.rs"]
mod promo;

const WATCH_USAGE: &str = r#"uzor-dev watch [window=N] [id=ID] [ids='["ID",...]'] [region='[x,y,width,height]']
  [paths='["/state/path",...]'] [action='{"method":"click","params":{"id":"apps:modes"}}']
  [duration_ms=800] [interval_ms=40] [max_changes=64] [screenshots=false] [-o watch.json]
Supply at least one widget ID, region or state path. With screenshots=true and -o,
the CLI writes the two PNGs beside the JSON report."#;

fn usage() -> ExitCode {
    eprintln!("usage: uzor-dev [--app DIR] [--pid N] [--file PATH] <method> [ARGS...] [--out FILE]");
    eprintln!("methods: {} events raw compare check-hover video live shoot", uzor_devtools::METHODS.join(" "));
    eprintln!("{}", live::shoot::USAGE);
    eprintln!("{}", live::USAGE);
    #[cfg(windows)]
    eprintln!("uzor-dev --app DIR --pid PID remember-window hwnd=N");
    eprintln!("{}", video::USAGE);
    eprintln!("{}", promo::USAGE);
    eprintln!("{WATCH_USAGE}");
    eprintln!("{}", check_hover::USAGE);
    eprintln!("{COMPARE_USAGE}");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // Local tools own stdin and their complete option list, including --out.
    if args.first().is_some_and(|s| s == "promo") {
        return promo::run(&args[1..]);
    }
    let mut app = std::env::var("UZOR_DEV_APP").unwrap_or_else(|_| "hatchery-hq".into());
    let mut pid: Option<u32> = None;
    let mut file: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = std::mem::take(&mut args[i]);
        if a == "compare" && rest.is_empty() {
            return compare_cmd(&args[i + 1..], out);
        }
        let mut val = || {
            i += 1;
            args.get_mut(i).map(std::mem::take)
        };
        match a.as_str() {
            "--app" => app = val().unwrap_or_default(),
            "--pid" => pid = val().and_then(|v| v.parse().ok()),
            "--file" => file = val().map(PathBuf::from),
            "--out" | "-o" => {
                let Some(path) = val() else { return usage() };
                out = Some(PathBuf::from(path));
            }
            "-h" | "--help" if rest.first().is_some_and(|s| s == "shoot") => {
                println!("{}", live::shoot::USAGE);
                return ExitCode::SUCCESS;
            }
            "-h" | "--help" if rest.first().is_some_and(|s| s == "live") => {
                println!("{}", live::USAGE);
                return ExitCode::SUCCESS;
            }
            "-h" | "--help" if rest.first().is_some_and(|s| s == "video" || s == "screenshot") => {
                println!("{}", video::USAGE);
                return ExitCode::SUCCESS;
            }
            "-h" | "--help" if rest.first().is_some_and(|s| s == "watch") => {
                println!("{WATCH_USAGE}");
                return ExitCode::SUCCESS;
            }
            "-h" | "--help" if rest.first().is_some_and(|s| s == "check-hover") => {
                println!("{}", check_hover::USAGE);
                return ExitCode::SUCCESS;
            }
            "-h" | "--help" => return usage(),
            _ => rest.push(a),
        }
        i += 1;
    }
    let Some((method, args)) = rest.split_first() else { return usage() };
    let mut params = if method == "raw" {
        Value::Null
    } else {
        match build_params(method, args) {
            Ok(p) => p,
            Err(message) => {
                if method == "watch" || method == "check-hover" {
                    println!("{}", json!({"ok":false, "error":{"code":"bad_request", "message":message}}));
                } else {
                    eprintln!("uzor-dev: {message}");
                }
                return ExitCode::from(2);
            }
        }
    };
    if method == "video" || (method == "screenshot" && params["source"] == "compositor") {
        return video::run(pid, params, out, method == "screenshot");
    }
    let check = if method == "check-hover" {
        match check_hover::Options::parse(params.take()) {
            Ok(opts) => Some(opts),
            Err(message) => {
                println!("{}", json!({"ok":false, "error":{"code":"bad_request", "message":message}}));
                return ExitCode::from(2);
            }
        }
    } else {
        None
    };

    if matches!(method.as_str(),"live"|"shoot") && pid.unwrap_or(0) == 0 {
        eprintln!("{method} needs an explicit --pid PID");
        return ExitCode::from(2);
    }
    #[cfg(windows)]
    if method == "remember-window" && (file.is_some() || pid.unwrap_or(0)==0 ||
        !matches!(Path::new(&app).components().collect::<Vec<_>>().as_slice(), [std::path::Component::Normal(_)])) {
        eprintln!("use --app DIR --pid PID remember-window hwnd=N");
        return ExitCode::from(2);
    }
    let info = match locate(&app, pid, file) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("uzor-dev: {e}");
            return ExitCode::from(3);
        }
    };
    let auth = format!("Bearer {}", info.token);
    let host = format!("127.0.0.1:{}", info.port);
    let headers = [("Host", host.as_str()), ("Authorization", auth.as_str()), ("Content-Type", "application/json")];

    if check.is_some() || matches!(method.as_str(),"live"|"shoot") || (cfg!(windows) && method == "remember-window") {
        let rpc = |method: &str, params: Value| {
            let req = json!({"id": 1, "method": method, "params": params}).to_string();
            let (status, body) = http_call(info.port, "POST", "/rpc", &headers, &req).map_err(|e| e.to_string())?;
            let mut reply: Value = serde_json::from_str(&body).map_err(|e| format!("{method}: {e}"))?;
            if status != 200 || reply["ok"] != true {
                return Err(format!("{method}: {}", reply["error"]));
            }
            Ok(reply["result"].take())
        };
        if let Some(options) = check {
            return check_hover::run(options, out.as_deref(), rpc);
        }
        #[cfg(windows)]
        if method == "remember-window" {
            let save = || -> Result<_,String> {
                let hwnd = params["hwnd"].as_u64().and_then(|n| usize::try_from(n).ok()).ok_or("missing hwnd=N")?;
                if rpc("ping",json!({}))?["pid"] != info.pid { return Err("unexpected dev process".into()) }
                let dir = discovery::dir(&app).ok_or("no dev directory")?;
                uzor_devtools::placement::Placement::remember(&dir,info.pid,hwnd)
            };
            return match save() {
                Ok(p) => {
                    println!("{}", json!({"ok":true,"origin":p.origin,"logical_size":p.size}));
                    ExitCode::SUCCESS
                }
                Err(e) => { eprintln!("uzor-dev: {e}"); ExitCode::FAILURE }
            }
        }
        let run = if method == "shoot" {
            live::shoot::run(pid.unwrap(),params,out.as_deref(),rpc)
        } else {
            live::run(pid.unwrap(),params,out.as_deref(),rpc)
        };
        return match run {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("uzor-dev {method}: {e}");
                ExitCode::FAILURE
            }
        };
    }

    let (status, body) = if method == "events" {
        let since = params.get("since").and_then(Value::as_u64).unwrap_or(0);
        let wait = params.get("wait_ms").and_then(Value::as_u64).unwrap_or(0);
        http_call(info.port, "GET", &format!("/events?since={since}&wait_ms={wait}"), &headers, "")
    } else {
        let req = if method == "raw" {
            args.first().cloned().unwrap_or_default()
        } else {
            json!({"id": 1, "method": method, "params": params}).to_string()
        };
        http_call(info.port, "POST", "/rpc", &headers, &req)
    }
    .unwrap_or_else(|e| (0, json!({"ok": false, "error": {"code": "connect_failed", "message": e.to_string()}}).to_string()));

    let mut v: Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) if method == "watch" => {
            eprintln!("uzor-dev watch: invalid RPC reply: {e}");
            return ExitCode::from(1);
        }
        Err(_) => Value::String(body),
    };
    if method == "watch" && status == 200 && v["ok"] == true {
        if let Err(e) = export_watch(&mut v["result"], out.as_deref()) {
            eprintln!("uzor-dev watch: {e}");
            return ExitCode::from(1);
        }
    }
    if let (Some(path), Some(jsonl)) = (out.as_ref(), v.pointer("/result/jsonl").and_then(Value::as_str).map(str::to_string)) {
        if let Err(e) = std::fs::write(path, &jsonl) {
            eprintln!("uzor-dev: cannot write {}: {e}", path.display());
            return ExitCode::from(1);
        }
        v["result"]["jsonl"] = json!(format!("<written to {}>", path.display()));
    }
    if let (Some(path), Some(b64)) = (out.as_ref(), v.pointer("/result/png_base64").and_then(Value::as_str)) {
        match base64::engine::general_purpose::STANDARD.decode(b64) {
            Ok(png) => {
                if let Err(e) = std::fs::write(path, png) {
                    eprintln!("uzor-dev: cannot write {}: {e}", path.display());
                    return ExitCode::from(1);
                }
                v["result"]["png_base64"] = json!(format!("<written to {}>", path.display()));
            }
            Err(e) => {
                eprintln!("uzor-dev: bad png in reply: {e}");
                return ExitCode::from(1);
            }
        }
    }
    println!("{v:#}");
    let ok = status == 200 && v.get("ok").and_then(Value::as_bool).unwrap_or(v.is_array());
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// Keep image bytes out of both the terminal and the portable JSON report.
fn export_watch(result: &mut Value, out: Option<&Path>) -> Result<(), String> {
    if !result.is_object() {
        return Err("missing watch result".into());
    }
    for phase in ["before", "after"] {
        let Some(shot) = result.get_mut(phase).and_then(Value::as_object_mut) else { continue };
        let Some(encoded) = shot.remove("png_base64") else { continue };
        let Some(path) = out else { continue };
        let stem = path.file_stem().and_then(|s| s.to_str()).ok_or("expected a report file name")?;
        let name = format!("{stem}-{phase}.png");
        let png = base64::engine::general_purpose::STANDARD
            .decode(encoded.as_str().ok_or("expected a base64 screenshot")?)
            .map_err(|e| format!("invalid {phase} screenshot: {e}"))?;
        let image = path.with_file_name(&name);
        std::fs::write(&image, png).map_err(|e| format!("cannot write {}: {e}", image.display()))?;
        shot.insert("path".into(), Value::String(name));
    }
    if let Some(path) = out {
        let report = serde_json::to_vec_pretty(result).map_err(|e| e.to_string())?;
        std::fs::write(path, report).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(())
}

const COMPARE_USAGE: &str = "\
uzor-dev compare <ref.png> <port.png> [out.png] [options]     (offline)
  --tol N              allow RGB channel differences up to N (0..255, default 8)
  --region name:x,y,w,h  measure an image rectangle (repeatable)
  --out FILE           save reference | port | diff composite instead of positional out.png
  --map red|thermal|abs  composite diff style (default red)
  --heatmap FILE       save an input-sized thermal PNG with black background
  --max-changed N      exit 4 when more than N pixels exceed tolerance
  --json               emit one JSON result, including errors";

struct CompareArgs {
    reference: PathBuf,
    port: PathBuf,
    out: Option<PathBuf>,
    heatmap: Option<PathBuf>,
    max_changed: Option<u64>,
    opts: CompareOptions,
}

fn parse_compare(args: &[String], mut out: Option<PathBuf>) -> Result<CompareArgs, String> {
    let mut paths = Vec::new();
    let mut heatmap = None;
    let mut max_changed = None;
    let mut opts = CompareOptions::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let mut value = || iter.next().filter(|v| !v.starts_with('-') && !v.is_empty()).ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--out" | "-o" if out.is_none() => out = Some(PathBuf::from(value()?)),
            "--heatmap" if heatmap.is_none() => heatmap = Some(PathBuf::from(value()?)),
            "--out" | "-o" | "--heatmap" => return Err(format!("duplicate output flag {arg}")),
            "--tol" => opts.tol = value()?.parse().map_err(|_| "--tol needs a number 0-255")?,
            "--max-changed" => max_changed = Some(value()?.parse().map_err(|_| "--max-changed needs a nonnegative integer")?),
            "--region" => {
                let r = Region::parse(value()?).map_err(|e| e.to_string())?;
                if opts.regions.iter().any(|other| other.name == r.name) {
                    return Err(format!("duplicate region name '{}'", r.name));
                }
                opts.regions.push(r);
            }
            "--map" => opts.map = match value()?.as_str() {
                "red" => MapMode::Red,
                "thermal" => MapMode::Thermal,
                "abs" => MapMode::Abs,
                _ => return Err("--map needs red|thermal|abs".into()),
            },
            "--json" => {}
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}")),
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    if paths.len() == 3 && out.is_none() {
        out = paths.pop();
    }
    let [reference, port]: [PathBuf; 2] = paths.try_into().map_err(|_| "expected two input PNGs and at most one composite output")?;
    Ok(CompareArgs { reference, port, out, heatmap, max_changed, opts })
}

fn stats_json(s: PixelStats) -> Value {
    let bbox = s.bbox.map(|(x, y, w, h)| json!({"x": x, "y": y, "w": w, "h": h}));
    json!({"pixels": s.pixels, "changed": s.changed, "max": s.max, "mean": s.mean, "bbox": bbox})
}

fn print_stats(label: &str, s: PixelStats) {
    let bbox = s.bbox.map(|(x, y, w, h)| format!("{x},{y},{w},{h}")).unwrap_or_else(|| "none".into());
    println!("{label}: {}/{} pixels differ ({:.2}%), max {}, mean {:.2}, bbox {bbox}",
        s.changed, s.pixels, s.fraction() * 100.0, s.max, s.mean);
}

fn compare_cmd(args: &[String], out: Option<PathBuf>) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("{COMPARE_USAGE}");
        return ExitCode::SUCCESS;
    }
    let json_out = args.iter().any(|a| a == "--json");
    let cmd = match parse_compare(args, out) {
        Ok(cmd) => cmd,
        Err(message) => {
            if json_out {
                println!("{}", json!({"ok":false, "error":{"code":"bad_request", "message":message}}));
            } else {
                eprintln!("uzor-dev compare: {message}\n{COMPARE_USAGE}");
            }
            return ExitCode::from(2);
        }
    };
    let report = match compare_screenshots(&cmd.reference, &cmd.port, cmd.out.as_deref(), cmd.heatmap.as_deref(), &cmd.opts) {
        Ok(r) => r,
        Err(e) => {
            if json_out {
                let code = match e {
                    CompareError::SizeMismatch { .. } => "size_mismatch",
                    CompareError::BadRegion(_) => "bad_region",
                    CompareError::Io(_) => "io",
                    CompareError::Png(_) => "png",
                };
                let mut error = json!({"code":code, "message":e.to_string()});
                if let CompareError::SizeMismatch { reference, port } = e {
                    error["reference"] = json!(reference);
                    error["port"] = json!(port);
                }
                println!("{}", json!({"ok":false, "error":error}));
            } else {
                eprintln!("uzor-dev compare: {e}");
            }
            return ExitCode::from(1);
        }
    };
    let failed = cmd.max_changed.is_some_and(|limit| report.overall.changed > limit);
    if json_out {
        let regions: Map<_, _> = report.regions.iter().map(|(n, s)| (n.clone(), json!(s.fraction()))).collect();
        let stats: Map<_, _> = report.regions.iter().map(|(n, s)| (n.clone(), stats_json(*s))).collect();
        let mut result = stats_json(report.overall);
        result["ok"] = json!(!failed);
        result["width"] = json!(report.width);
        result["height"] = json!(report.height);
        result["tol"] = json!(cmd.opts.tol);
        result["all"] = json!(report.overall.fraction());
        result["regions"] = json!(regions);
        result["region_stats"] = json!(stats);
        result["max_changed"] = json!(cmd.max_changed);
        result["out"] = json!(cmd.out);
        result["heatmap"] = json!(cmd.heatmap);
        println!("{result}");
    } else {
        print_stats("all", report.overall);
        for (name, stats) in report.regions {
            print_stats(&name, stats);
        }
        if let Some(path) = cmd.out {
            println!("composite: {}", path.display());
        }
        if let Some(path) = cmd.heatmap {
            println!("heatmap: {}", path.display());
        }
        if let Some(limit) = cmd.max_changed.filter(|_| failed) {
            eprintln!("uzor-dev compare: more than {limit} pixels changed");
        }
    }
    if failed { ExitCode::from(4) } else { ExitCode::SUCCESS }
}

fn locate(app: &str, pid: Option<u32>, file: Option<PathBuf>) -> Result<DiscoveryInfo, String> {
    if let Some(f) = file {
        let text = std::fs::read_to_string(&f).map_err(|e| format!("cannot read {}: {e}", f.display()))?;
        return DiscoveryInfo::parse(&text).ok_or_else(|| format!("{} is not a discovery file", f.display()));
    }
    let d = discovery::dir(app).ok_or("no XDG_RUNTIME_DIR or HOME")?;
    let found = discovery::find_in(&d);
    let pick = match pid {
        Some(p) => found.into_iter().find(|(_, i)| i.pid == p),
        None => found.into_iter().next(),
    };
    pick.map(|(_, i)| i).ok_or_else(|| format!("no running app with dev control under {} (started with --dev?)", d.display()))
}

fn build_params(method: &str, args: &[String]) -> Result<Value, String> {
    let mut m = Map::new();
    for (n, a) in args.iter().enumerate() {
        if n == 0 && a.trim_start().starts_with('{') {
            let v: Value = serde_json::from_str(a).map_err(|e| format!("params JSON: {e}"))?;
            match v {
                Value::Object(o) => m.extend(o),
                _ => return Err("params JSON must be an object".into()),
            }
            continue;
        }
        let kv = a.split_once('=').filter(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        match kv {
            Some((k, v)) => {
                let v = match v.strip_prefix('@') {
                    Some(path) => std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?,
                    None => v.to_string(),
                };
                // Pretty-printed input arrays are valid JSON. Multiple JSONL records
                // fail whole-document parsing and are preserved verbatim for replay.
                let literal = (method == "type" && k == "text")
                    || (k == "id" && matches!(method, "watch" | "click" | "hover" | "check-hover"));
                let val = if literal { None } else { serde_json::from_str(&v).ok() };
                m.insert(k.to_string(), val.unwrap_or(Value::String(v)));
            }
            None if n == 0 => {
                let (key, val) = match method {
                    "click" | "hover" | "check-hover" | "focus" | "scroll" | "drag" => ("selector", Value::String(a.clone())),
                    "type" => ("text", Value::String(a.clone())),
                    "key" => ("key", Value::String(a.clone())),
                    "wait-for" => ("target", Value::String(a.clone())),
                    "settle" => ("idle_ms", a.parse::<f64>().map(|n| json!(n)).map_err(|_| format!("settle takes milliseconds, not '{a}'"))?),
                    "record" => match a.as_str() {
                        "on" => ("on", Value::Bool(true)),
                        "off" => ("on", Value::Bool(false)),
                        _ => return Err(format!("record takes on or off, not '{a}'")),
                    },
                    "replay" => ("events", Value::String(std::fs::read_to_string(a).map_err(|e| format!("cannot read {a}: {e}"))?)),
                    _ => return Err(format!("unexpected argument '{a}' (use key=value)")),
                };
                m.insert(key.into(), val);
            }
            None => return Err(format!("unexpected argument '{a}' (use key=value)")),
        }
    }
    if method == "watch" {
        watch_params(&mut m)?;
    }
    Ok(Value::Object(m))
}

fn watch_params(params: &mut Map<String, Value>) -> Result<(), String> {
    if let Some(id) = params.remove("id") {
        let ids = params.entry("ids").or_insert_with(|| json!([]));
        ids.as_array_mut().ok_or("ids must be an array")?.push(id);
    }
    let mut filtered = false;
    for key in ["ids", "paths"] {
        if let Some(value) = params.get(key) {
            let list = value.as_array().ok_or_else(|| format!("{key} must be a JSON array"))?;
            if list.iter().any(|entry| !entry.as_str().is_some_and(|s| !s.is_empty())) {
                return Err(format!("{key} must contain nonempty strings"));
            }
            filtered |= !list.is_empty();
        }
    }
    if let Some(region) = params.get("region") {
        let valid = region.as_array().is_some_and(|r| {
            r.len() == 4 && r.iter().all(Value::is_number)
                && r[2].as_f64().is_some_and(|w| w > 0.0) && r[3].as_f64().is_some_and(|h| h > 0.0)
        });
        if !valid {
            return Err("region must be [x,y,width,height] with positive dimensions".into());
        }
        filtered = true;
    }
    if !filtered {
        return Err("watch needs at least one id, ids, region or paths filter".into());
    }
    if let Some(action) = params.get("action") {
        if !matches!(action["method"].as_str(), Some("click" | "hover" | "focus" | "key" | "scroll" | "drag" | "input" | "app-command")) {
            return Err("unsupported watch action".into());
        }
        if action.get("params").is_some_and(|p| !p.is_object()) {
            return Err("watch action params must be an object".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(method: &str, args: &[&str]) -> Result<Value, String> {
        build_params(method, &args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn rpc_preserves_adjacent_f64_effects() {
        let x = 3.9849367543773164_f64;
        let y = f64::from_bits(x.to_bits() + 1);
        let mut v = p("app-command", &[r#"{"effects":{"items":[{"value":3.9849367543773164},{"value":3.984936754377317}]}}"#]).unwrap();
        for _ in 0..4 {
            let items = &v["effects"]["items"];
            assert_eq!(items[0]["value"].as_f64().unwrap().to_bits(), x.to_bits());
            assert_eq!(items[1]["value"].as_f64().unwrap().to_bits(), y.to_bits());
            v = serde_json::from_slice(&serde_json::to_vec(&v).unwrap()).unwrap();
        }
    }

    #[test]
    fn bare_arguments_of_the_stage_two_methods() {
        assert_eq!(p("wait-for", &["#go", "state=gone"]).unwrap(), json!({"target": "#go", "state": "gone"}));
        assert_eq!(p("wait-for", &[r#"cond={"screen":"main"}"#]).unwrap(), json!({"cond": {"screen": "main"}}));
        assert_eq!(p("settle", &["250"]).unwrap(), json!({"idle_ms": 250.0}));
        assert!(p("settle", &["soon"]).is_err());
        assert_eq!(p("record", &["on"]).unwrap(), json!({"on": true}));
        assert_eq!(p("record", &["off"]).unwrap(), json!({"on": false}));
        assert!(p("record", &["maybe"]).is_err());
    }

    #[test]
    fn input_takes_pretty_json_and_type_keeps_numeric_text() {
        let v = p("input", &["events=[\n  {\"kind\":\"paste\", \"text\":\"=A1+$B$2\"}\n]"]).unwrap();
        assert_eq!(v["events"][0]["text"], "=A1+$B$2");
        assert_eq!(p("type", &["text=123"]).unwrap()["text"], "123");
    }

    #[test]
    fn watch_filters_actions_and_exact_ids() {
        for id in ["apps:modes", "123", "true", "null"] {
            let arg = format!("id={id}");
            assert_eq!(p("watch", &[&arg]).unwrap(), json!({"ids":[id]}));
            for method in ["click", "hover", "check-hover"] {
                assert_eq!(p(method, &[&arg]).unwrap(), json!({"id":id}));
            }
        }
        let args = [
            r#"ids=["apps:modes","ws:compose"]"#, "region=[0,5.5,120,40]", r#"paths=["/workspace/menu"]"#,
            r#"action={"method":"click","params":{"id":"apps:modes"}}"#,
            "duration_ms=800", "interval_ms=40", "max_changes=64", "screenshots=false",
        ];
        assert_eq!(p("watch", &args).unwrap(), json!({
            "ids":["apps:modes","ws:compose"], "region":[0,5.5,120,40], "paths":["/workspace/menu"],
            "action":{"method":"click","params":{"id":"apps:modes"}},
            "duration_ms":800, "interval_ms":40, "max_changes":64, "screenshots":false,
        }));
        assert!(p("watch", &[r#"{"paths":["/workspace/menu"]}"#]).is_ok());
        assert!(p("watch", &["region=[0,0,50,40]"]).is_ok());
        assert!(p("watch", &[]).is_err());
        assert!(p("watch", &["ids=[]", "paths=[]"]).is_err());
        assert!(p("watch", &["region=[0,0,0,5]"]).is_err());
        assert!(p("watch", &["id=x", r#"action={"method":"watch"}"#]).is_err());
    }

    #[test]
    fn compare_handles_optional_outputs_and_rejects_ambiguous_commands() {
        let parse = |s: &str| parse_compare(&s.split_whitespace().map(str::to_owned).collect::<Vec<_>>(), None);
        let cmd = parse("a b --heatmap map.png --tol 0 --max-changed 0 --region sheet:1,3,5,7 --json").unwrap();
        assert_eq!(cmd.heatmap, Some(PathBuf::from("map.png")));
        assert_eq!(cmd.max_changed, Some(0));
        assert_eq!(cmd.opts.tol, 0);
        assert!(cmd.out.is_none());
        assert_eq!(parse("a b out.png").unwrap().out, parse("a b --out out.png").unwrap().out);
        assert!(parse("a b --json").is_ok());
        for bad in ["a b --heatmap", "a b --out --json", "a b --tol 256", "a b --max-changed -1",
                    "a b out --out other", "a b --region x:0,0,1,1 --region x:1,1,1,1", "a b --typo"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn replay_reads_files_and_keeps_jsonl_as_text() {
        let dir = std::env::temp_dir().join(format!("uzor-dev-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ev = dir.join("s.jsonl");
        let lines = "{\"method\":\"click\",\"params\":{\"selector\":\"#go\"}}\n{\"method\":\"key\",\"params\":{\"key\":\"Enter\"}}\n";
        std::fs::write(&ev, lines).unwrap();
        let sec = dir.join("secrets.json");
        std::fs::write(&sec, r#"{"pw":"x"}"#).unwrap();
        let v = p("replay", &[ev.to_str().unwrap(), "speed=0", &format!("secrets=@{}", sec.display())]).unwrap();
        assert_eq!(v["events"], json!(lines));
        assert_eq!(v["speed"], json!(0));
        assert_eq!(v["secrets"], json!({"pw": "x"}));
        let v = p("replay", &[&format!("events=@{}", ev.display())]).unwrap();
        assert_eq!(v["events"], json!(lines));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
