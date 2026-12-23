use crate::{err, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

pub const HELP: &str = "\
uzor-inspect-matrix run --guest EXE --case FILE --out NEW_DIR [--baseline DIR]
    [--viewport 400x320,480x360] [--dpr 1,1.25,2 | --dpi 96,120,192]
    [--theme light,dark] [--locale en,fr] [--timeout-ms 90000]
uzor-inspect-matrix diff --baseline DIR --candidate DIR --out NEW_DIR
Both modes accept --json. Compare guest metrics with --max-increase frame_ms=2,redraws=1.
Use only trusted isolated v1 synthetic guests with an enabled Uzor Dev cursor.
Exit 0 verified in requested scope, 1 observed difference, 2 incomplete.";

pub const MAX_VARIANTS: usize = 64;

pub struct Options {
    pub out: PathBuf,
    pub baseline: Option<PathBuf>,
    pub candidate: Option<PathBuf>,
    pub guest: Option<PathBuf>,
    pub case: Option<PathBuf>,
    pub timeout: Duration,
    pub json: bool,
    pub budgets: BTreeMap<String, f64>,
    axes: BTreeMap<String, String>,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Self> {
        let diff = match args.first().map(String::as_str) {
            Some("diff") => true,
            Some("run") => false,
            _ => return Err(HELP.into()),
        };
        let mut flags = BTreeMap::new();
        let mut iter = args[1..].iter();
        let mut json = false;
        while let Some(flag) = iter.next() {
            if flag == "--json" { json = true; continue; }
            let key = flag.strip_prefix("--").ok_or_else(|| format!("unknown argument {flag}"))?;
            let value = iter.next().filter(|v| !v.starts_with("--") && !v.is_empty())
                .ok_or_else(|| format!("expected value for {flag}"))?;
            if flags.insert(key.to_owned(), value.clone()).is_some() {
                return Err(format!("duplicate flag {flag}"));
            }
        }
        let out = flags.remove("out").ok_or("missing --out")?.into();
        let baseline = flags.remove("baseline").map(PathBuf::from);
        let candidate = flags.remove("candidate").map(PathBuf::from);
        let guest = flags.remove("guest").map(PathBuf::from);
        let case = flags.remove("case").map(PathBuf::from);
        if diff {
            if baseline.is_none() || candidate.is_none() || guest.is_some() || case.is_some() {
                return Err("diff requires --baseline and --candidate, with no executable or case".into());
            }
        } else if guest.is_none() || case.is_none() || candidate.is_some() {
            return Err("run requires --guest and --case".into());
        }
        let mut budgets = BTreeMap::new();
        if let Some(spec) = flags.remove("max-increase") {
            if baseline.is_none() { return Err("--max-increase needs a baseline".into()); }
            for item in spec.split(',') {
                let (name, value) = item.split_once('=').ok_or("expected metric=number")?;
                let limit: f64 = value.parse().map_err(err)?;
                if !crate::perf::known(name) || !limit.is_finite() || limit < 0.
                    || budgets.insert(name.into(), limit).is_some() {
                    return Err(format!("invalid budget {item}"));
                }
            }
        }
        let timeout = if !diff { flags.remove("timeout-ms") } else { None };
        let ms = timeout.as_deref().unwrap_or("90000").parse().map_err(err)?;
        if !(1..=600_000).contains(&ms) { return Err("invalid --timeout-ms".into()); }
        for k in flags.keys() {
            if diff || !matches!(k.as_str(), "viewport" | "dpr" | "dpi" | "locale" | "theme") {
                return Err(format!("unexpected option --{k}"));
            }
        }
        if flags.contains_key("dpr") && flags.contains_key("dpi") {
            return Err("choose --dpi or --dpr".into());
        }
        Ok(Self { out, baseline, candidate, guest, case, timeout:Duration::from_millis(ms),
            json, budgets, axes:flags })
    }

    pub fn explicit(&self) -> Vec<String> { self.axes.keys().cloned().collect() }

    pub fn variants(&self, case: &Value) -> Result<Vec<(String, Value)>> {
        let vp = &case["viewport"];
        if case["version"] != 1 || !vp.is_object() || case["id"].as_str().is_none()
            || case.get("steps").is_some() == case.get("recording").is_some() {
            return Err("expected one v1 scenario with viewport and steps or recording".into());
        }
        if let Some(source) = case.pointer("/device/input_source") {
            if source != "uzor-dev" { return Err("only uzor-dev input is allowed".into()); }
        }
        let list = |k: &str, fallback: String| -> Vec<String> {
            self.axes.get(k).unwrap_or(&fallback).split(',').map(str::to_owned).collect()
        };
        let sizes = list("viewport", format!("{}x{}", vp["width"], vp["height"]));
        let dpi = self.axes.contains_key("dpi");
        let scales = list(if dpi { "dpi" } else { "dpr" }, vp["dpr"].to_string());
        let tags = |k: &str| -> Result<Vec<String>> {
            let v = case[k].as_str().ok_or_else(|| format!("missing {k}"))?;
            Ok(if self.axes.contains_key(k) { list(k, String::new()) } else { vec![v.into()] })
        };
        let locales = tags("locale")?;
        let themes = tags("theme")?;
        let count = [sizes.len(), scales.len(), locales.len(), themes.len()]
            .into_iter().fold(1usize, usize::saturating_mul);
        if count > MAX_VARIANTS { return Err(format!("matrix exceeds {MAX_VARIANTS} variants")); }

        let mut unique = BTreeSet::new();
        let mut rows = Vec::new();
        for size in &sizes {
            let (w,h) = size.split_once('x').ok_or("expected WIDTHxHEIGHT")?;
            let w: f64 = w.parse().map_err(err)?;
            let h: f64 = h.parse().map_err(err)?;
            for d in &scales {
                let dpr = d.parse::<f64>().map_err(err)? / if dpi { 96. } else { 1. };
                for locale in &locales {
                    for theme in &themes {
                        let mut v = case.clone();
                        // Preserve the original JSON numeric types for inherited axes.
                        if self.axes.contains_key("viewport") {
                            v["viewport"]["width"] = number(w);
                            v["viewport"]["height"] = number(h);
                        }
                        if dpi || self.axes.contains_key("dpr") { v["viewport"]["dpr"] = number(dpr); }
                        v["theme"] = json!(theme);
                        v["locale"] = json!(locale);
                        let id = variant_id(&v)?;
                        if !unique.insert(id.to_ascii_lowercase()) {
                            return Err(format!("duplicate or colliding variant {id}"));
                        }
                        rows.push((id, v));
                    }
                }
            }
        }
        Ok(rows)
    }
}

fn number(n: f64) -> Value {
    if n.fract() == 0. && n > 0. { json!(n as u64) } else { json!(n) }
}

pub fn dimensions(case: &Value) -> Result<(u32,u32,f64)> {
    let v = &case["viewport"];
    let d = v["dpr"].as_f64().ok_or("invalid dpr")?;
    let pixels = |k: &str| -> Result<u32> {
        let p = (v[k].as_f64().ok_or("invalid viewport")? * d).round();
        if !(1.0..=4096.0).contains(&p) { return Err("physical dimension outside 1..4096".into()); }
        Ok(p as u32)
    };
    let (w,h) = (pixels("width")?, pixels("height")?);
    if !(0.5..=4.).contains(&d) || w*h > 8_388_608 {
        return Err("viewport exceeds v1 DPR or pixel limits".into());
    }
    Ok((w,h,d))
}

pub fn variant_id(case: &Value) -> Result<String> {
    let (_,_,d) = dimensions(case)?;
    let v = &case["viewport"];
    let tag = |key: &str| -> Result<String> {
        case[key].as_str().filter(|s| !s.is_empty() && s.len() <= 48
            && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c)))
            .map(|s| s.replace('_', "~5f")).ok_or_else(|| format!("invalid {key} tag"))
    };
    Ok(format!("{}x{}-d{d}_{}_{}", v["width"].as_f64().unwrap(), v["height"].as_f64().unwrap(),
        tag("locale")?, tag("theme")?))
}
