//! Only guest measurements with explicit units participate in performance budgets.
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const FIELDS: &[(&str, &[&str])] = &[
    ("frame_ms", &["frame_ms","frame_time_ms"]),
    ("redraws", &["redraws","redraw_count"]),
    ("cpu_pct", &["cpu_pct","cpu_percent","cpu_load_pct"]),
    ("gpu_pct", &["gpu_pct","gpu_percent","gpu_load_pct"]),
    ("cpu_ms", &["cpu_ms","cpu_time_ms"]),
    ("gpu_ms", &["gpu_ms","gpu_time_ms"]),
    ("texture_count", &["texture_count","textures","textures/count"]),
    ("texture_bytes", &["texture_bytes","textures/bytes"]),
];

pub fn known(key: &str) -> bool {
    FIELDS.iter().any(|(name,_)| name == &key)
}

fn scopes(v: &Value, scope: &str) -> Vec<String> {
    let mut result = Vec::new();
    for name in ["metrics","performance","render_info"] {
        if scope == "guest" { result.push(format!("/{name}")); }
        else {
            result.push(format!("/{scope}/{name}"));
            result.push(format!("/{name}/{scope}"));
        }
    }
    result.retain(|p| v.pointer(p).is_some());
    result
}

/// A paired run can report a single renderer timing or one per implementation.
pub fn collect(report: &Value) -> Value {
    let mut readings = json!({});
    for side in ["guest","a","b"] {
        let paths = scopes(report, side);
        for (name, aliases) in FIELDS {
            'search: for parent in &paths {
                for alias in *aliases {
                    let path = format!("{parent}/{alias}");
                    if let Some(x) = report.pointer(&path).and_then(Value::as_f64).filter(|x| *x >= 0.) {
                        readings[side][*name] = json!({"value":x,"path":path});
                        break 'search;
                    }
                }
            }
        }
    }
    readings
}

pub fn difference(base: f64, candidate: f64) -> Value {
    let d = candidate-base;
    json!({"baseline":base,"candidate":candidate,"delta":d,
        "change_pct":if base == 0. { None } else { Some((d / base)*100.) }})
}

pub fn compare(base: &Value, current: &Value, budgets: &BTreeMap<String,f64>,
               missing: &mut Vec<String>) -> Value {
    let mut values = json!({});
    let mut exceeded = Vec::new();
    let mut available = BTreeSet::new();
    let mut unavailable = vec![];
    for (name,_) in FIELDS {
        for scope in ["guest","a","b"] {
            let from = base[scope][*name]["value"].as_f64();
            let to = current[scope][*name]["value"].as_f64();
            if let (Some(a),Some(b)) = (from,to) {
                let mut d = difference(a,b);
                available.insert(*name);
                if let Some(limit) = budgets.get(*name) {
                    d["max_increase"] = json!(limit);
                    if b-a > *limit {
                        exceeded.push(json!({"field":format!("metrics.{scope}.{name}"),
                            "a":a,"b":b,"max_increase":limit}));
                    }
                }
                values[scope][*name] = d;
            } else if from.is_some() || to.is_some() {
                unavailable.push(json!({"scope":scope,"name":name,"baseline":from,"candidate":to}));
                if budgets.contains_key(*name) { missing.push(format!("missing metric {scope}.{name} on one side")); }
            }
        }
    }
    for k in budgets.keys() {
        if !available.contains(k.as_str()) { missing.push(format!("no paired samples for {k}")); }
    }
    json!({"paired":values,"unpaired":unavailable,"exceeded":exceeded,
        "unavailable":FIELDS.iter().map(|(k,_)| *k).filter(|k| !available.contains(*k)).collect::<Vec<_>>()})
}
