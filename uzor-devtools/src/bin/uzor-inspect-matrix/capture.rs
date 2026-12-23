use crate::{guest::Guest, options::Options, perf, pixels, Result};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Instant;

fn cursor_disabled(r: &Value) -> bool {
    ["a","b"].iter().any(|side| {
        let v = &r[*side];
        v["interaction"]["cursor_enabled"] == false
            || v["interaction"]["virtual_cursor_enabled"] == false
            || v["virtual_cursor"]["enabled"] == false
    }) || r["virtual_cursor"]["enabled"] == false
}

fn step_frame(report: &Value, wall: f64) -> Value {
    let events = report["events"].as_array();
    let last = events.and_then(|v| v.last());
    let seq = events.map_or(0, Vec::len);
    json!({
        "position":report["position"], "seq":seq,
        "step_id":last.map_or(json!("load"), |v| v["step_id"].clone()),
        "t_ms":last.map_or_else(||report["clocks"][0].clone(), |v|v["t_ms"].clone()),
        "clocks":report["clocks"], "request_wall_ms":wall, "metrics":perf::collect(report),
        "observed":{"a":report["a"],"b":report["b"]},
        "hit_summary":report["hits"], "render":report["pixels"],
        "inspection":report["inspection"]["findings"]
    })
}

pub fn capture(opts: &Options, exe: &Path, identity: &Value, case: &Value, dir: &Path,
               bytes_left: &mut u64) -> Value {
    let mut report = json!({"version":1,"case_id":case["id"],"first":null,
        "status":"incomplete","missing":[],"events":[],"position":0});
    let mut frames = Vec::new();
    let start = Instant::now();
    let mut process_id = None;
    let mut wire_ms = 0.;
    let result = (|| -> Result<()> {
        let guest = Guest::spawn(exe,dir,opts.timeout)?;
        process_id = Some(guest.pid());
        let mut count = 0;
        for pos in 0..=512 {
            let req = if pos == 0 { json!({"version":1,"op":"load","images":true,"case":case}) }
                else { json!({"version":1,"op":"step","images":true}) };
            let (mut current,wall) = guest.request(&req)?;
            wire_ms += wall;
            let images = current["images"].take();
            current.as_object_mut().unwrap().remove("images");
            let previous = std::mem::replace(&mut report, current);
            if report["case_id"] != case["id"] { return Err("wrong case_id in reply".into()); }
            if report["missing"].as_array().is_none_or(|v| !v.is_empty()) {
                return Err(format!("guest missing evidence at position {pos}"));
            }
            if cursor_disabled(&report) { return Err("guest virtual cursor disabled".into()); }
            if pos == 0 {
                count = report["total"].as_u64().filter(|v| (1..=512).contains(v))
                    .ok_or("invalid step count")?;
            }
            if report["total"] != count || report["position"] != pos {
                return Err(format!("unexpected step position at {pos}"));
            }
            let events = report["events"].as_array().filter(|v| v.len() <= 512).ok_or("invalid events")?;
            let old = previous["events"].as_array().ok_or("missing trace")?;
            if !events.starts_with(old) || (pos > 0 && events.len() == old.len()) {
                return Err("lost or rewritten event history".into());
            }
            let mut frame = step_frame(&report, wall);
            pixels::save(dir, pos as usize, pos == count, &images, &mut frame, bytes_left)?;
            frames.push(frame);
            if pos == count { return guest.close(&report["status"]); }
        }
        Err("step limit exceeded".into())
    })();
    let guest_status = report["status"].clone();
    if let Err(why) = result {
        report["status"] = json!("incomplete");
        if !report["missing"].is_array() { report["missing"] = json!([]); }
        report["missing"].as_array_mut().unwrap().push(json!(why));
    }
    report["frames"] = Value::Array(frames);
    report["matrix"] = json!({
        "version":1,"guest":identity,"pid":process_id,"guest_status":guest_status,
        "guest_first":report["first"],"explicit":opts.explicit(),
        "wall_ms":start.elapsed().as_secs_f64()*1000.,"request_wall_ms":wire_ms
    });
    report
}
