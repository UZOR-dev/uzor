//! Responsive Matrix and Performance Diff for Boring. The transport is parity v1.
mod capture;
mod diff;
mod evidence;
mod guest;
mod options;
mod perf;
mod pixels;
#[cfg(test)]
mod tests;

use options::{variant_id, Options, MAX_VARIANTS};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

type Result<T> = std::result::Result<T,String>;

fn err(e: impl std::fmt::Display) -> String { e.to_string() }

fn read_bounded(path: &Path, max: u64) -> Result<Vec<u8>> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}",path.display()))?;
    if !file.metadata().map_err(err)?.is_file() { return Err("expected regular file".into()); }
    let mut bytes = vec![];
    file.take(max+1).read_to_end(&mut bytes).map_err(err)?;
    if bytes.len() as u64 > max { return Err(format!("{} exceeds byte limit",path.display())); }
    Ok(bytes)
}

fn read_json(path: &Path, mib: u64) -> Result<Value> {
    let bytes = read_bounded(path,mib*1024*1024)?;
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).map_err(err)
}

fn write_json(path: &Path, data: &Value) -> Result<()> {
    let mut f = fs::File::create_new(path).map_err(err)?;
    serde_json::to_writer(&mut f,data).map_err(err)
}

// Evidence paths are never used as process arguments or followed outside their bundle.
fn local_file(dir: &Path, name: &str) -> Result<PathBuf> {
    let p = Path::new(name);
    if name.is_empty() || name.contains(':') || !p.components().all(|c| matches!(c,Component::Normal(_))) {
        return Err("invalid relative evidence name".into());
    }
    let target = dir.join(p).canonicalize().map_err(|e| format!("{name}: {e}"))?;
    if !target.starts_with(dir.canonicalize().map_err(err)?) {
        return Err("evidence path escapes input".into());
    }
    Ok(target)
}

struct Bundle {
    dir: PathBuf,
    case: Value,
    report: Value,
}

impl Bundle {
    fn open(dir: &Path, id: &str) -> Result<Self> {
        let case = read_json(&local_file(dir,"case.json")?,4)?;
        if variant_id(&case)? != id { return Err("variant and case do not match".into()); }
        let mut report = read_json(&local_file(dir,"report.json")?,128)?;
        if !report.is_object() || report["frames"].as_array().is_some_and(|v| v.len()>513)
            || report["events"].as_array().is_some_and(|v| v.len()>512) {
            return Err("invalid or oversized report".into());
        }
        // The pilot used longer names before Boring settled its frame fields.
        if let Some(frames) = report.get_mut("frames").and_then(Value::as_array_mut) {
            for f in frames.iter_mut().filter_map(Value::as_object_mut) {
                for (prev,key) in [("hit_evidence","hit_summary"),("pixel_evidence","render")] {
                    if let Some(v) = f.remove(prev) {
                        if f.get(key).is_some_and(|other| other!=&v) {
                            return Err(format!("conflicting frame metadata for {key}"));
                        }
                        f.insert(key.into(),v);
                    }
                }
            }
        }
        Ok(Self { dir:dir.into(), case, report })
    }

    fn frames(&self) -> &[Value] { self.report["frames"].as_array().map_or(&[], Vec::as_slice) }
    fn events(&self) -> &[Value] { self.report["events"].as_array().map_or(&[], Vec::as_slice) }
}

fn index(root: &Path) -> Result<BTreeMap<String,PathBuf>> {
    if root.join("case.json").is_file() {
        let id = variant_id(&read_json(&local_file(root,"case.json")?,4)?)?;
        return Ok(BTreeMap::from([(id,root.into())]));
    }
    let matrix = read_json(&local_file(root,"matrix.json")?,16)?;
    let rows = matrix["variants"].as_array().filter(|v| !v.is_empty() && v.len()<=MAX_VARIANTS)
        .ok_or("missing or oversized variant list")?;
    let mut result = BTreeMap::new();
    for row in rows {
        let name = row["id"].as_str().filter(|s| !s.is_empty() && s.len()<=180
            && s.starts_with(|c: char| c.is_ascii_digit())
            && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.~".contains(&c)))
            .ok_or("unsafe variant ID")?;
        let path = root.join(name);
        if path.exists() { local_file(root,name)?; }
        if result.insert(name.to_owned(),path).is_some() { return Err("duplicate saved variant".into()); }
    }
    Ok(result)
}

// A click can deliver three transitions but v1 only paints once at step end.
// Link the actual checkpoints on either side of that transition.
fn nearby(bundle: &Bundle, first: &Value) -> Value {
    let Some(seq) = first["seq"].as_u64() else { return Value::Null };
    let link = |f:&Value| json!({"seq":f["seq"],"step_id":f["step_id"],"t_ms":f["t_ms"],
        "a":f["a"],"b":f["b"],"hits":f["hits"],"pixels":f["pixels"]});
    let mut before = Value::Null;
    for frame in bundle.frames() {
        if frame["seq"].as_u64().is_some_and(|s| s >= seq) {
            return json!({"before":before,"at_or_after":link(frame)});
        }
        before = link(frame);
    }
    Value::Null
}

fn variant(opts: &Options, id: &str, dir: &Path, bundle: &mut Bundle,
           reference: Option<&PathBuf>) -> Result<Value> {
    let mut detail = evidence::audit(bundle);
    if opts.candidate.is_none() {
        // Keep the raw v1 verdict in matrix.guest_* and expose the earliest observed finding.
        bundle.report["first"] = detail["first"].clone();
        bundle.report["status"] = detail["status"].clone();
        bundle.report["missing"] = detail["missing"].clone();
        write_json(&dir.join("report.json"),&bundle.report)?;
    }
    detail["id"] = json!(id);
    detail["path"] = json!(bundle.dir);
    let mut gaps = vec![];
    if opts.baseline.is_some() {
        match reference.ok_or_else(|| "variant missing in baseline".to_string())
            .and_then(|path| Bundle::open(path,id)) {
            Ok(base) => {
                let comparison = diff::compare(&base,bundle,opts,&mut gaps);
                evidence::earlier(&mut detail["first"],comparison["first"].clone());
                detail["comparison"] = comparison;
            }
            Err(e) => gaps.push(format!("baseline: {e}")),
        }
    }
    if !gaps.is_empty() {
        detail["missing"].as_array_mut().unwrap().extend(gaps.into_iter().map(Value::String));
        detail["status"] = json!("incomplete");
    } else if detail["status"]=="pass" && !detail["first"].is_null() {
        detail["status"] = json!("fail");
    }
    detail["checkpoints"] = nearby(bundle,&detail["first"]);
    Ok(detail)
}

fn emit(dir: &Path, id: &str, outcome: Result<Value>) -> Result<Value> {
    let d = outcome.unwrap_or_else(|e| json!({"id":id,"status":"incomplete","first":null,"missing":[e]}));
    write_json(&dir.join("detail.json"),&d)?;
    let unverified: Vec<_> = ["viewport","dpr","locale","theme"].into_iter()
        .filter(|key| d["conditions"][*key]["verified"]!=true).collect();
    let mut first = d["first"].clone();
    if let Some(fields) = first.as_object_mut() {
        fields.remove("observations");
        fields.remove("step_expectations");
    }
    Ok(json!({"id":id,"status":d["status"],"first":first,"missing":d["missing"],
        "detail":format!("{id}/detail.json"),"frames":d["frames"],"transitions":d["transitions"],
        "clipped":{"a":d["layout"]["a"]["clipped_targets"],"b":d["layout"]["b"]["clipped_targets"]},
        "unverified":unverified,"wall_ms":d["wall_ms"],"initial_ms":d["initial_ms"],"clocks":d["clocks"],
        "metrics":d["metrics"],"performance_diff":d["comparison"]["metrics"]["paired"],
        "wall_diff_ms":d["comparison"]["timing"]["wall_ms"]["delta"]}))
}

fn execute(opts: &Options) -> Result<Value> {
    let mut reference = opts.baseline.as_deref().map(index).transpose()?.unwrap_or_default();
    let mut rows = vec![];
    let mut guest_id = Value::Null;
    if let Some(input) = &opts.candidate {
        for (id,path) in index(input)? {
            let dir = opts.out.join(&id);
            fs::create_dir(&dir).map_err(err)?;
            let baseline = reference.remove(&id);
            let result = Bundle::open(&path,&id).and_then(|mut b|
                variant(opts,&id,&dir,&mut b,baseline.as_ref()));
            rows.push(emit(&dir,&id,result)?);
        }
    } else {
        let (exe,identity) = guest::identity(opts.guest.as_ref().unwrap())?;
        guest_id = identity;
        let case = read_json(opts.case.as_ref().unwrap(),4)?;
        let mut bytes_left = 1024 * 1024 * 1024;
        for (id,case) in opts.variants(&case)? {
            let dir = opts.out.join(&id);
            fs::create_dir(&dir).map_err(err)?;
            write_json(&dir.join("case.json"),&case)?;
            let report = capture::capture(opts,&exe,&guest_id,&case,&dir,&mut bytes_left);
            let mut bundle = Bundle { dir:dir.clone(),case,report };
            let baseline = reference.remove(&id);
            let result = variant(opts,&id,&dir,&mut bundle,baseline.as_ref());
            rows.push(emit(&dir,&id,result)?);
        }
        if guest::identity(&exe)?.1 != guest_id { return Err("guest executable changed during run".into()); }
    }
    for id in reference.keys() {
        let dir = opts.out.join(id);
        fs::create_dir(&dir).map_err(err)?;
        rows.push(emit(&dir,id,Err("variant missing in candidate".into()))?);
    }
    let mut first = Value::Null;
    let mut counts = json!({"pass":0,"fail":0,"incomplete":0});
    for row in &rows {
        let verdict = row["status"].as_str().unwrap();
        counts[verdict] = json!(counts[verdict].as_u64().unwrap()+1);
        if first.is_null() && row["first"].is_object() {
            first = row["first"].clone();
            first["variant"] = row["id"].clone();
        }
    }
    let status = if counts["incomplete"]!=0 {"incomplete"} else if counts["fail"]!=0 {"fail"} else {"pass"};
    Ok(json!({"version":1,"kind":"uzor-inspect-matrix","status":status,"first":first,
        "mode":if opts.candidate.is_some() {"diff"} else {"run"},
        "guest":guest_id,"case":opts.case,"baseline":opts.baseline,"candidate":opts.candidate,
        "counts":counts,"max_increase":opts.budgets,"variants":rows}))
}

fn summary(m: &Value) -> String {
    let label = |s: &Value| s.as_str().unwrap_or("-").to_owned();
    let mut text = format!("{}  {}\n",label(&m["status"]),m["counts"]);
    if let Some(rows) = m["variants"].as_array() {
        for r in rows {
            let f = &r["first"];
            let mut line = format!("{} {}  {} frames  clock={}→{}ms",label(&r["status"]),label(&r["id"]),
                r["frames"],r["initial_ms"],r["clocks"]);
            if let Some(ms) = r["wall_ms"].as_f64() { line += &format!("  wall={ms:.1}ms"); }
            if let Some(ms) = r["wall_diff_ms"].as_f64() { line += &format!(" ({ms:+.1}ms)"); }
            if r["unverified"]!=json!([]) { line += &format!("  unverified={}",r["unverified"]); }
            if ["a","b"].iter().any(|k| r["clipped"][*k].as_u64().is_some_and(|n| n>0)) {
                line += &format!("  clipped={}",r["clipped"]);
            }
            if !f.is_null() { line += &format!("  {} #{} {} {}",label(&f["step_id"]),f["seq"],
                label(&f["scope"]),label(&f["field"])); }
            if let Some(why) = r["missing"][0].as_str() { line += &format!("  {why:?}"); }
            if r["metrics"]==json!({}) { line += "  guest metrics unavailable"; }
            for scope in ["guest","a","b"] {
                if let Some(values) = r["performance_diff"][scope].as_object() {
                    for (key,sample) in values {
                        if let Some(d) = sample["delta"].as_f64() {
                            line += &format!("  {scope}.{key}={d:+}");
                        }
                    }
                }
            }
            text.push_str(&line);
            text.push('\n');
        }
    } else { text += &format!("{}\n",m["missing"]); }
    text
}

fn start(opts: Options) -> Result<u8> {
    fs::create_dir_all(opts.out.parent().unwrap_or(Path::new("."))).map_err(err)?;
    fs::create_dir(&opts.out).map_err(|e| format!("use a fresh --out directory: {e}"))?;
    let m = execute(&opts).unwrap_or_else(|e| json!({"version":1,"kind":"uzor-inspect-matrix",
        "status":"incomplete","first":null,"missing":[e]}));
    let text = summary(&m);
    write_json(&opts.out.join("matrix.json"),&m)?;
    fs::write(opts.out.join("summary.txt"),&text).map_err(err)?;
    if opts.json { println!("{m}"); } else { print!("{text}"); }
    Ok(match m["status"].as_str() { Some("pass") => 0, Some("fail") => 1, _ => 2 })
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a=="--help" || a=="-h") {
        println!("{}",options::HELP);
        return ExitCode::SUCCESS;
    }
    match Options::parse(&args).and_then(start) {
        Ok(code) => ExitCode::from(code),
        Err(e) => { eprintln!("{e}"); ExitCode::from(2) }
    }
}
