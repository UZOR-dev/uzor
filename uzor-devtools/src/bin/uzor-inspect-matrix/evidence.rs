//! Validate the requested conditions at load, before any reload step changes state.
use crate::{options::dimensions, perf, pixels, Bundle, Result};
use serde_json::{json, Value};

pub fn status(missing: &[String], first: &Value) -> &'static str {
    if !missing.is_empty() { "incomplete" }
    else if !first.is_null() { "fail" }
    else { "pass" }
}

pub fn earlier(first: &mut Value, next: Value) {
    fn order(v: &Value) -> (u64, bool) {
        (v["seq"].as_u64().unwrap_or(u64::MAX), v["phase"] != "event")
    }
    if !next.is_null() && (first.is_null() || order(&next) < order(first)) { *first = next; }
}

pub fn finding(at: &Value, scope: &str, field: &str, a: &Value, b: &Value) -> Value {
    let event = at.get("input").is_some();
    let mut v = json!({"seq":at["seq"],"step_id":at["step_id"],"t_ms":at["t_ms"],
        "phase":if event {"event"} else if at["seq"]==0 {"load"} else {"frame"},
        "scope":scope,"field":field,"a":a,"b":b,"input":at["input"]});
    if !event { v["position"] = at["position"].clone(); }
    v
}

fn confirmation(observed: &Value, key: &str) -> Value {
    let mut result = json!({});
    for side in ["a","b"] {
        let v = &observed[side];
        for source in ["environment","state"] {
            if let Some(value) = v[source][key].as_str() {
                result[side] = json!({"value":value,"source":format!("{side}.{source}.{key}")});
                break;
            }
        }
    }
    result
}

fn axes(bundle: &Bundle, missing: &mut Vec<String>) -> Value {
    let (case, r) = (&bundle.case, &bundle.report);
    let initial = &r["frames"][0];
    let requested = &r["matrix"]["explicit"];
    let mut axes = json!({});
    for key in ["locale","theme"] {
        let proof = confirmation(&initial["observed"], key);
        let explicit = requested.as_array().is_some_and(|a| a.iter().any(|k| k == key));
        let confirmed = ["a","b"].iter().all(|s| proof[*s]["value"] == case[key]);
        let contradicted = ["a","b"].iter().any(|s| {
            let v = &proof[*s]["value"];
            !v.is_null() && v != &case[key]
        });
        axes[key] = json!({"requested":case[key],"required":explicit,"observed":proof,
            "verified":confirmed,"echo":r[key]});
        if !confirmed {
            axes[key]["reason"] = json!("both guest observations must attest the initial value");
            if explicit || contradicted { missing.push(format!("unverified {key}")); }
        }
    }
    let (w,h,dpr) = dimensions(case).unwrap();
    let size = r["width"] == w && r["height"] == h
        && initial["render"]["region"] == json!([0,0,w,h]);
    let scale = r["dpr"].as_f64() == Some(dpr)
        && initial["render"]["dpr"].as_f64() == Some(dpr);
    axes["viewport"] = json!({"requested":case["viewport"],"expected_px":[w,h],
        "reported_px":[r["width"],r["height"]],"verified":size && scale,
        "scope":"physical raster at requested scale"});
    axes["dpr"] = json!({"requested":dpr,"reported":r["dpr"],"verified":scale,
        "dpi_96_basis":dpr*96.,"source":"guest pixels.dpr"});
    if !size || !scale { missing.push("unverified viewport or DPR".into()); }
    axes
}

pub fn named_difference(a: &Value, b: &Value, path: &str) -> Option<(String,Value,Value)> {
    if a == b { return None; }
    match (a,b) {
        (Value::Object(l),Value::Object(r)) => {
            for k in l.keys().chain(r.keys()) {
                let field = format!("{path}.{k}");
                if l.contains_key(k) != r.contains_key(k) {
                    return Some((field,a[k].clone(),b[k].clone()));
                }
                if let Some(diff) = named_difference(&a[k],&b[k],&field) { return Some(diff); }
            }
        }
        (Value::Array(l),Value::Array(r)) if l.len() == r.len() => {
            for (i,(x,y)) in l.iter().zip(r).enumerate() {
                if let Some(diff) = named_difference(x,y,&format!("{path}[{i}]")) { return Some(diff); }
            }
        }
        _ => {}
    }
    Some((path.into(),a.clone(),b.clone()))
}

/// Widget handles, window handles and process IDs are local to an instance.
pub fn observation(at: &Value, a: &Value, b: &Value, scope: &str) -> Value {
    for k in ["route.target","route.blocker","route.layer","route.consumed","route.capture",
              "route.result","interaction.capture","interaction.press","interaction.focus",
              "interaction.hover","interaction.overlays","interaction.scroll","interaction.cursor_icon",
              "interaction.cursor_pressed","interaction.cursor","state","effects.counts","effects.items"] {
        let field = format!("/{}",k.replace('.',"/"));
        let x = a.pointer(&field).unwrap_or(&Value::Null);
        let y = b.pointer(&field).unwrap_or(&Value::Null);
        if let Some((name,left,right)) = named_difference(x,y,k) {
            return finding(at,scope,&name,&left,&right);
        }
    }
    let geometry = |obj: &Value| {
        let mut rows = obj["interaction"]["bounds"].clone();
        if let Some(list) = rows.as_array_mut() {
            for v in list {
                if let Some(m) = v.as_object_mut() { m.remove("widget"); }
            }
        }
        rows
    };
    let (left,right) = (geometry(a),geometry(b));
    if let Some((name,x,y)) = named_difference(&left,&right,"interaction.bounds") {
        let mut v = finding(at,scope,&name,&x,&y);
        if let (Some(l),Some(r)) = (left.as_array(),right.as_array()) {
            if let Some((a,b)) = l.iter().zip(r).find(|(a,b)| a!=b) {
                v["targets"] = json!([a["name"],b["name"]]);
            }
        }
        return v;
    }
    Value::Null
}

fn validate_observation(v: &Value) -> bool {
    v["interaction"]["bounds"].is_array() && v["effects"]["counts"].is_object()
        && v["effects"]["items"].is_array() && v["state"].is_object()
        && v["route"].get("target").is_some() && v["route"]["consumed"].is_boolean()
        && v["route"]["result"] != "unresolved" && v["truncated"] != true
        && !v["missing"].as_array().is_some_and(|m| !m.is_empty())
}

fn check_frame(b: &Bundle, f: &Value, size: (u32,u32), first: &mut Value) -> Result<()> {
    let hits = &f["hit_summary"];
    let paint = &f["render"];
    if hits["unresolved"] != 0 || !hits["sampled"].as_u64().is_some_and(|v| v>0)
        || !hits["changed"].is_u64() {
        return Err("unavailable hit probes".into());
    }
    if paint["dpr"].as_f64() != b.case["viewport"]["dpr"].as_f64()
        || paint["region"] != json!([0,0,size.0,size.1]) || paint["backend"] != b.case["renderer"]
        || !paint["fallback"].is_null() || paint["seq"] != f["seq"] {
        return Err("renderer, DPR, sequence or raster mismatch".into());
    }
    if hits["changed"] != 0 {
        let ex = &hits["examples"][0];
        let mut v = finding(f,"pair","hits",&ex["a"],&ex["b"]);
        v["point"] = json!({"x":ex["x"],"y":ex["y"],"kind":ex["kind"]});
        v["changed"] = hits["changed"].clone();
        earlier(first,v);
    }
    let a = pixels::load(&b.dir,f,"a",size)?;
    let other = pixels::load(&b.dir,f,"b",size)?;
    let delta = pixels::delta(&a,&other,size.0);
    if delta["changed"] != 0 {
        let mut v = finding(f,"pair","pixels",&paint["frame_ids"][0],&paint["frame_ids"][1]);
        v["rgba"] = delta.clone();
        earlier(first,v);
    }
    if delta["changed"] != paint["changed"] || delta["max_delta"] != paint["max_delta"] {
        return Err("PNG pixels disagree with guest counts".into());
    }
    for k in ["hits","pixels"] { pixels::load(&b.dir,f,k,size)?; }
    Ok(())
}

// Shared clipping can be invisible in an A/B comparison. These are observations,
// not assertions about whether a particular scroll clip is intentional.
pub fn layout(frames: &[Value]) -> Value {
    let mut result = json!({});
    for side in ["a","b"] {
        let mut names = std::collections::BTreeSet::new();
        let mut examples = Vec::new();
        let (mut measured,mut unknown) = (0,0);
        for f in frames {
            let Some(nodes) = f["observed"][side]["interaction"]["bounds"].as_array() else { continue };
            for node in nodes {
                let rect = |k:&str| serde_json::from_value::<[f64;4]>(node[k].clone()).ok();
                let (Some(full),Some(visible),Some(name)) =
                    (rect("bounds"),rect("clipped"),node["name"].as_str()) else {
                    unknown += 1;
                    continue;
                };
                measured += 1;
                if full == visible || !names.insert(name) || examples.len()>=24 { continue; }
                examples.push(json!({"name":name,"layer":node["layer"],"position":f["position"],
                    "step_id":f["step_id"],"seq":f["seq"],"image":f[side],"bounds":full,
                    "clipped":visible,"empty":visible[2]<=0. || visible[3]<=0.}));
            }
        }
        result[side] = json!({"measured":measured,"unknown":unknown,"clipped_targets":names.len(),
            "examples":examples,"truncated":names.len()>examples.len()});
    }
    result
}

pub fn audit(b: &Bundle) -> Value {
    let r = &b.report;
    let mut missing = vec![];
    if let Some(list) = r["missing"].as_array() {
        missing.extend(list.iter().map(|x| x.as_str().unwrap_or("guest missing evidence").to_string()));
    } else { missing.push("no guest missing list".into()); }
    let mut first = r["first"].clone();
    if !first.is_null() && (!first["seq"].is_u64() || !first["field"].is_string()) {
        missing.push("invalid first finding".into());
        first = Value::Null;
    }
    let frames = b.frames();
    let events = b.events();
    let total = r["total"].as_u64().unwrap_or(0);
    let complete = (1..=512).contains(&total) && frames.len()==total as usize+1
        && r["position"] == total && !events.is_empty() && events.len()<=512
        && r["version"]==1 && r["case_id"]==b.case["id"] && b.case["version"]==1
        && matches!(r["status"].as_str(),Some("pass"|"fail")) && r["interactive"] != true
        && r["truncated"] != true && r["inspection"]["truncated"] != true
        && !r["inspection"]["dropped_frames"].as_u64().is_some_and(|n| n>0);
    if !complete { missing.push("incomplete v1 run or checkpoint coverage".into()); }
    if complete {
        let last = &frames[frames.len()-1];
        if last["clocks"]!=r["clocks"] || last["observed"]["a"]!=r["a"]
            || last["observed"]["b"]!=r["b"] || last["render"]!=r["pixels"]
            || last["hit_summary"]!=r["hits"] {
            missing.push("last frame and final v1 observation disagree".into());
        }
    }
    if let Some(steps) = b.case["steps"].as_array() {
        if steps.len() as u64 != total { missing.push("step count disagrees with case".into()); }
    }
    if !first.is_null() && first.is_object() {
        if let Some(i) = first["seq"].as_u64().and_then(|n| n.checked_sub(1)) {
            if let Some(e) = events.get(i as usize) {
                first["t_ms"] = e["t_ms"].clone();
                first["phase"] = json!(if first["at"]=="final_capture" {"frame"} else {"event"});
                first["scope"] = json!("pair");
            }
        }
    }
    let mut time = b.case["initial_ms"].as_u64().unwrap_or(0);
    for (i,e) in events.iter().enumerate() {
        if e["seq"] != i+1 || e["t_ms"].as_u64().is_none_or(|t| t < time)
            || e["clocks"] != json!([e["t_ms"],e["t_ms"]])
            || !e["input"].is_object() || !e["step_id"].is_string()
            || !validate_observation(&e["a"]) || !validate_observation(&e["b"]) {
            missing.push(format!("invalid transition {}",i+1));
            break;
        }
        time = e["t_ms"].as_u64().unwrap();
        earlier(&mut first,observation(e,&e["a"],&e["b"],"pair"));
    }
    let mut axes = axes(b,&mut missing);
    let (w,h,_) = dimensions(&b.case).unwrap();
    let mut seq = 0;
    for (i,f) in frames.iter().enumerate() {
        let next = f["seq"].as_u64().unwrap_or(u64::MAX);
        let steps = b.case["steps"].as_array();
        let correct = if i==0 {
            next==0 && f["step_id"]=="load" && f["t_ms"]==b.case["initial_ms"]
        } else {
            next > seq && next<=events.len() as u64
                && events[seq as usize..next as usize].iter().all(|e| e["step_id"]==f["step_id"])
                && f["t_ms"]==events[next as usize-1]["t_ms"]
                && steps.is_none_or(|v| v.get(i-1).is_some_and(|s| s["id"]==f["step_id"]))
        };
        if !correct || f["position"] != i || f["clocks"] != json!([f["t_ms"],f["t_ms"]])
            || !f["t_ms"].is_u64() || !["a","b"].iter().all(|k| validate_observation(&f["observed"][*k])) {
            missing.push(format!("invalid checkpoint {i}"));
            break;
        }
        seq = next;
        if let Err(why) = check_frame(b,f,(w,h),&mut first) {
            missing.push(format!("frame {i}: {why}"));
            axes["viewport"]["verified"] = json!(false);
            axes["viewport"]["reason"] = json!("incomplete raster evidence");
            break;
        }
        earlier(&mut first,observation(f,&f["observed"]["a"],&f["observed"]["b"],"pair"));
    }
    if seq != events.len() as u64 { missing.push("missing final event checkpoint".into()); }
    if r["status"]=="fail" && first.is_null() { missing.push("guest failure without a finding".into()); }
    json!({"status":status(&missing,&first),"first":first,"missing":missing,"conditions":axes,
        "guest":r["matrix"]["guest"],"pid":r["matrix"]["pid"],"variants":r["variants"],
        "wall_ms":r["matrix"]["wall_ms"],"request_wall_ms":r["matrix"]["request_wall_ms"],
        "initial_ms":b.case["initial_ms"],"clocks":r["clocks"],"frames":frames.len(),
        "transitions":events.len(),"renderer":r["pixels"]["backend"],"metrics":perf::collect(r),
        "layout":layout(frames)})
}
