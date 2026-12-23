//! Boring's offline inspector and v1 guest driver. No application or window dependencies.
mod evidence;
mod audit;
mod raster;
mod wire;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use serde_json::{json, Value as V};
use evidence::Bundle;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const USAGE: &str = "uzor-inspect (--input DIR_OR_REPORT | --guest EXE --case FILE | --explore EXE [--guest EXE] [--case FILE]) --out NEW_DIR [--baseline DIR] [--threshold 0..255] [--require-gpu]";
fn rows(v: &V) -> &[V] { v.as_array().map(Vec::as_slice).unwrap_or_default() }
fn name(v: &V) -> &str { v.as_str().unwrap_or("") }
fn num(v: &V) -> u64 { v.as_u64().unwrap_or(0) }
fn read(path: &Path) -> Result<V> {
    if !path.is_file() || path.metadata()?.len() > 64 << 20 {
        return Err(format!("Missing or oversized JSON file {}", path.display()).into());
    }
    let bytes = fs::read(path)?;
    Ok(serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))?)
}
fn write(path: &Path, v: &V) -> Result<()> {
    fs::write(path, serde_json::to_vec_pretty(v)?)?;
    Ok(())
}

#[derive(Default)]
struct Options {
    out: PathBuf,
    input: Option<PathBuf>,
    guest: Option<PathBuf>,
    case: Option<PathBuf>,
    explorer: Option<PathBuf>,
    baseline: Option<PathBuf>,
    threshold: u8,
    gpu: bool,
}
impl Options {
    fn parse() -> Result<Self> {
        let mut args = std::env::args_os().skip(1);
        let mut opt = Options::default();
        let mut flags = BTreeSet::new();
        while let Some(flag) = args.next() {
            if !flags.insert(flag.clone()) { return Err("Repeated option".into()); }
            let mut path = || args.next().map(PathBuf::from).ok_or("Expected a value");
            match flag.to_str() {
                Some("--out") => opt.out = path()?,
                Some("--input") => opt.input = Some(path()?),
                Some("--guest") => opt.guest = Some(path()?),
                Some("--case") => opt.case = Some(path()?),
                Some("--explore") => opt.explorer = Some(path()?),
                Some("--baseline") => opt.baseline = Some(path()?),
                Some("--threshold") => opt.threshold = path()?.to_str().ok_or("Invalid threshold")?.parse()?,
                Some("--require-gpu") => opt.gpu = true,
                Some("--help" | "-h") => { println!("{USAGE}"); std::process::exit(0) }
                _ => return Err(USAGE.into()),
            }
        }
        let live = opt.guest.is_some() && opt.case.is_some();
        if opt.out.as_os_str().is_empty()
            || (opt.input.is_some() && (opt.guest.is_some() || opt.case.is_some() || opt.explorer.is_some()))
            || (opt.input.is_none() && opt.explorer.is_none() && !live)
        { return Err(USAGE.into()); }
        Ok(opt)
    }
}

fn save(out: &Path, report: &V) -> Result<i32> {
    write(&out.join("report.json"), report)?;
    // Embed inert JSON so offline file URLs need no server or fetch privileges.
    let data = serde_json::to_string(report)?.replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026");
    fs::write(out.join("review.html"), include_str!("review.html").replace("/*REPORT*/", &data))?;
    println!("{}", json!({"status":report["status"],"summary":report["summary"],"report":out.join("report.json")}));
    Ok(match name(&report["status"]) { "pass"=>0,"fail"=>1,_=>2 })
}

fn inspect(opt: &Options) -> Result<V> {
    let mut missing = Vec::new();
    let mut launch = None;
    let input = if let Some(dir) = &opt.input {
        dir.clone()
    } else {
        let dir = opt.out.join("capture");
        if let Some(exe) = &opt.explorer {
            let code = wire::explore(exe, &dir, opt)?;
            launch = Some(code);
            if code != 0 && code != 1 { missing.push(format!("Explorer exited {code}")); }
        } else {
            wire::record(opt.guest.as_ref().unwrap(), opt.case.as_ref().unwrap(), &dir)?;
        }
        dir
    };
    let mut old = if let Some(root) = &opt.baseline { evidence::catalog(root)? } else { BTreeMap::new() };
    let prior_root=opt.baseline.as_deref().map(|p|if p.is_dir(){p}else{p.parent().unwrap_or(Path::new("."))});
    let prior_adapter=prior_root.map(|p|evidence::optional(p,"acceptance.json")).transpose()?
        .unwrap_or_default()["gpu"].clone();
    let prior_graph=prior_root.map(|p|evidence::optional(p,"exploration.json")).transpose()?.unwrap_or_default();
    let sources = evidence::catalog(&input)?;
    let root = if input.is_dir() { input.as_path() } else { input.parent().unwrap_or(Path::new(".")) };
    let graph = evidence::optional(root, "exploration.json")?;
    let adapter = evidence::optional(root, "acceptance.json")?["gpu"].clone();
    let mut cases = Vec::new();
    let mut cards = Vec::new();
    let mut groups = BTreeMap::<String,Vec<usize>>::new();
    // Bound the number of decoded timelines. Join in source order for a reproducible index.
    let mut inputs = sources.into_iter().enumerate();
    loop {
        let batch = inputs.by_ref().take(3).collect::<Vec<_>>();
        if batch.is_empty(){break;}
        let outcomes = std::thread::scope(|scope| {
            let mut workers = Vec::new();
            for (index,(key,source)) in batch {
                let prior=old.remove(&key);
                let adapter=&adapter;
                let prior_adapter=&prior_adapter;
                workers.push(scope.spawn(move || {
                    let dir = format!("case-{index:04}");
                    let dest = opt.out.join(&dir);
                    let mut cards=Vec::new();
                    let result = (|| -> Result<V> {
                        fs::create_dir(&dest)?;
                        let b = source.load()?;
                        let past = prior.map(|p| p.load()).transpose()?;
                        let mut audit = audit::Audit::new(&b, past.as_ref(), opt);
                        let mut views = raster::compare(&b, past.as_ref(), &mut audit, opt, adapter, prior_adapter)?;
                        if !views.is_empty() {
                            let picks = raster::select(&views, &audit.first());
                            for &j in &picks {
                                let prefix = format!("{dir}/frame-{j:04}");
                                let shot = raster::export(&b, j, &opt.out, &prefix, opt.threshold, past.as_ref(), &views[j])?;
                                if let Some(card) = shot {
                                    for side in ["a","b"]{
                                        let key=format!("gpu_{side}");
                                        if views[j]["baseline"][&key].is_object(){
                                            views[j]["baseline"][&key]["map"]=json!(format!("{prefix}-regression-gpu-{side}.png"));
                                            views[j]["baseline"][&key]["reference"]=json!(format!("{prefix}-baseline-gpu-{side}.png"));
                                        }
                                    }
                                    cards.push((index, j, card));
                                }
                            }
                            audit.selection = picks;
                        }
                        audit.finish(&b, &dest, &dir, views)
                    })();
                    let item = result.unwrap_or_else(|e|json!({"id":key,"status":"incomplete","missing":[e.to_string()],"views":[],"events":0}));
                    (index,item,cards)
                }));
            }
            workers.into_iter().map(|t|t.join()).collect::<Vec<_>>()
        });
        for outcome in outcomes {
            let (index,item,images)=outcome.map_err(|_|"Evidence analysis did not complete")?;
            if !rows(&item["views"]).is_empty() && (cards.len()<64 || (cards.len()<128 && item["status"]!="pass")){
                cards.extend(images);
            }
            let field = name(&item["first"]["field"]);
            let group = format!("{}|{}|{}",name(&item["status"]),field,name(&item["first"]["target"]));
            groups.entry(group).or_default().push(index);
            cases.push(item);
        }
    }
    for key in old.keys() { missing.push(format!("Missing current case for baseline {key}")); }
    if cases.is_empty() { missing.push("No comparable cases".to_string()); }
    if graph["status"]=="incomplete" { missing.push("Incomplete exploration".into()); }
    let count = |s: &str| cases.iter().filter(|c| c["status"]==s).count();
    let total = |s: &str| cases.iter().map(|c| num(&c[s])).sum::<u64>();
    let verdict = if !missing.is_empty() || count("incomplete")>0 { "incomplete" }
        else if count("fail")>0 || launch==Some(1) || graph["status"]=="fail" { "fail" } else { "pass" };
    let mut chosen = Vec::new();
    // Round robin by defect and action. Preserve every individual result in the index.
    let mut seen = BTreeSet::new();
    cards.sort_by_key(|(i,j,_)|(cases[*i]["status"]=="pass", cases[*i]["views"][*j]["step_id"]!=cases[*i]["first"]["step_id"], *i));
    for (i,j,card) in &cards {
        let c=&cases[*i];
        let f=&c["views"][*j];
        let signature = format!("{}|{}|{}|{}", c["first"]["field"],f["action"],f["target"],c["status"]);
        if seen.insert(signature) && chosen.len()<8 { chosen.push((*i,*j,card)); }
    }
    if !chosen.is_empty() { raster::sheet(&chosen, &cases, &opt.out)?; }
    let baseline_gpu=|key:&str|cases.iter().flat_map(|c|rows(&c["views"]))
        .filter_map(|v|v["baseline"][key]["changed"].as_u64()).reduce(|a,b|a+b);
    let summary = json!({"cases":cases.len(),"pass":count("pass"),"fail":count("fail"),"incomplete":count("incomplete"),
        "baseline_gpu_a_changed":baseline_gpu("gpu_a"),"baseline_gpu_b_changed":baseline_gpu("gpu_b"),
        "events":total("events"),"frames":total("frames"),"gpu_pairs":total("gpu_pairs"),"probes":total("probes"),
        "hit_samples":total("hit_samples"),"pixel_pairs":total("pixel_pairs"),"cell_pairs":total("cell_pairs"),
        "cpu_gpu_b_changed":cases.iter().flat_map(|c|rows(&c["views"])).filter(|v|v["gpu"]["cpu_gpu_b"].is_object())
            .map(|v|num(&v["gpu"]["cpu_gpu_b"]["changed"])).reduce(|a,b|a+b)});
    let graph_summary = ["status","guest_sha256","coverage","states","nodes","actions","edges","skipped","skips","missing","findings","remaining","frontier","budget","depth"]
        .into_iter().filter_map(|k| graph.get(k).map(|v| (k,if let Some(a)=v.as_array(){json!(a.len())}else{v.clone()}))).collect::<BTreeMap<_,_>>();
    if !graph.is_null() { write(&opt.out.join("exploration.json"), &graph)?; }
    Ok(json!({"schema":"uzor-inspect/1","status":verdict,"summary":summary,"missing":missing,
        "exploration":graph_summary,"threshold":opt.threshold,"require_gpu":opt.gpu,"baseline":opt.baseline,
        "scope":"Recorded evidence only. A/B within each renderer and each side against its own renderer baseline. Cross-renderer deltas are diagnostic.",
        "provenance":{"guest_sha256":graph["guest_sha256"].as_str(),"baseline_guest_sha256":prior_graph["guest_sha256"].as_str(),
            "source":"declared in exploration.json"},
        "adapter_declared":adapter,"groups":groups,"overview":chosen.iter().map(|(i,j,_)|[i,j]).collect::<Vec<_>>(),
        "cases":cases}))
}

fn run() -> Result<i32> {
    let mut opt = Options::parse()?;
    if let Some(p) = opt.out.parent().filter(|p|!p.as_os_str().is_empty()) { fs::create_dir_all(p)?; }
    fs::create_dir(&opt.out).map_err(|e|format!("Choose a new output directory ({e})"))?;
    opt.out = opt.out.canonicalize()?;
    let report = inspect(&opt).unwrap_or_else(|e|json!({"schema":"uzor-inspect/1","status":"incomplete","missing":[e.to_string()],"summary":{"cases":0},"cases":[]}));
    save(&opt.out,&report)
}
fn main() {
    std::process::exit(run().unwrap_or_else(|e| { eprintln!("{e}"); 2 }));
}
