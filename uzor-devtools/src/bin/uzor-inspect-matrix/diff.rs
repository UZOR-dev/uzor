//! Compare like-for-like archived runs independently of the guest's A/B verdict.
use crate::evidence::{audit, earlier, finding, named_difference, observation};
use crate::{options::{dimensions, Options}, perf, pixels, Bundle};
use serde_json::{json, Value};

fn change(a: &Value, b: &Value) -> Value {
    match (a.as_f64(),b.as_f64()) {
        (Some(x),Some(y)) => perf::difference(x,y),
        _ => Value::Null,
    }
}

fn first_event(a: &Value, b: &Value) -> Value {
    if a["seq"] != b["seq"] {
        let earlier = if a["seq"].as_u64() < b["seq"].as_u64() { a } else { b };
        return finding(earlier,"baseline","events.seq",&a["seq"],&b["seq"]);
    }
    for k in ["step_id","t_ms","clocks","mode","input"] {
        if let Some((path,x,y)) = named_difference(&a[k],&b[k],k) {
            return finding(b,"baseline",&path,&x,&y);
        }
    }
    for side in ["a","b"] {
        let v = observation(b,&a[side],&b[side],&format!("baseline.{side}"));
        if !v.is_null() { return v; }
    }
    Value::Null
}

fn scenario(b: &Bundle) -> Value {
    let mut recipe = b.case.clone();
    if let Some(obj) = recipe.as_object_mut() {
        // Both guest revisions may change. The input recipe must stay fixed.
        for k in ["a","b","theme","locale"] { obj.remove(k); }
        if let Some(viewport) = obj.get_mut("viewport").and_then(Value::as_object_mut) {
            for k in ["width","height","dpr"] { viewport.remove(k); }
        }
    }
    recipe
}

pub fn compare(old: &Bundle, new: &Bundle, opts: &Options, missing: &mut Vec<String>) -> Value {
    let prev = audit(old);
    if prev["status"]=="incomplete" { missing.push("incomplete reference evidence".into()); }
    let mut first = Value::Null;
    let mut changed = Vec::new();
    let mut samples = Vec::new();
    let mut pairs = 0;
    let before = &old.report;
    let after = &new.report;
    let metrics = perf::compare(&perf::collect(before),&perf::collect(after),&opts.budgets,missing);
    let time = json!({
        "wall_ms":change(&before["matrix"]["wall_ms"],&after["matrix"]["wall_ms"]),
        "request_wall_ms":change(&before["matrix"]["request_wall_ms"],&after["matrix"]["request_wall_ms"]),
        "simulated_clocks_ms":{"baseline":before["clocks"],"candidate":after["clocks"]}});
    if scenario(old)!=scenario(new) {
        missing.push("different input scenario".into());
    } else {
        for (a,b) in old.events().iter().zip(new.events()) {
            let v = first_event(a,b);
            if !v.is_null() { earlier(&mut first,v); }
        }
        if old.events().len()!=new.events().len() {
            let n = old.events().len().min(new.events().len());
            let at = if old.events().len()>n { &old.events()[n] } else { &new.events()[n] };
            earlier(&mut first, finding(at,"baseline","events.length",
                &json!(old.events().len()),&json!(new.events().len())));
        }
        if old.frames().len()!=new.frames().len() { missing.push("checkpoint coverage differs".into()); }
        let (w,h,_) = dimensions(&new.case).unwrap();
        for (a,b) in old.frames().iter().zip(new.frames()) {
            if a["position"] != b["position"] || a["step_id"] != b["step_id"] {
                missing.push(format!("unaligned checkpoint {}", b["position"]));
                let at = if a["position"].as_u64() < b["position"].as_u64() { a } else { b };
                earlier(&mut first,finding(at,"baseline","frames.position",&a["position"],&b["position"]));
                break;
            }
            pairs += 1;
            let mut record = json!({"position":b["position"],"step_id":b["step_id"],
                "seq":b["seq"],"t_ms":b["t_ms"],"planes":{}});
            for s in ["a","b"] {
                let v = observation(b,&a["observed"][s],&b["observed"][s],&format!("baseline.{s}"));
                earlier(&mut first,v);
            }
            for key in ["sampled","changed","by_kind","pairs"] {
                let (x,y) = (&a["hit_summary"][key],&b["hit_summary"][key]);
                if x!=y { earlier(&mut first, finding(b,"baseline",&format!("hits.{key}"),x,y)); }
            }
            for plane in pixels::PLANES {
                let read = |r:&Bundle,f:&Value| pixels::load(&r.dir,f,plane,(w,h));
                let (x,y) = match (read(old,a),read(new,b)) {
                    (Ok(x),Ok(y)) => (x,y),
                    _ => {
                        missing.push(format!("unreadable {plane} at checkpoint {}",b["position"]));
                        break;
                    }
                };
                if x!=y {
                    let delta = pixels::delta(&x,&y,w);
                    let mut v = finding(b,"baseline",&format!("rgba.{plane}"),&a[plane],&b[plane]);
                    v["rgba"] = delta.clone();
                    earlier(&mut first,v);
                    record["planes"][plane] = delta;
                }
            }
            if record["planes"] != json!({}) { changed.push(record); }
            if a["metrics"].as_object().is_some_and(|v| !v.is_empty())
                || b["metrics"].as_object().is_some_and(|v| !v.is_empty()) {
                samples.push(json!({"step_id":b["step_id"],"seq":b["seq"],"t_ms":b["t_ms"],
                    "metrics":perf::compare(&a["metrics"],&b["metrics"],&Default::default(),missing)}));
            }
        }
    }
    if let Some(v) = metrics["exceeded"].as_array().and_then(|v| v.first()) {
        let mut d = v.clone();
        d["scope"] = json!("performance");
        d["phase"] = json!("final");
        if let Some(f) = new.frames().last() {
            for k in ["step_id","seq","t_ms"] { d[k] = f[k].clone(); }
        }
        earlier(&mut first,d);
    }
    json!({"baseline":old.dir,"baseline_evidence":prev,"first":first,"compared_frames":pairs,
        "changed_frames":changed,"metrics":metrics,"checkpoint_metrics":samples,"timing":time})
}
