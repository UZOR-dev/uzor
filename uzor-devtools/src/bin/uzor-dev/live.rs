//! Interactive JSONL pointer session over a single app's dev-control port.
//! Consume one line, validate against a new scoped sample, return one answer.
//! No desktop input, expression evaluator, background listener or stored keys.
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[path = "shoot.rs"]
pub(super) mod shoot;

pub(super) const USAGE: &str = r#"uzor-dev --app DIR --pid PID live [window=N] [visible=true] [prefix=ID_PREFIX] [paths='["/field"]'] [-o pointer.jsonl]
Send one JSON object per line. End with EOF. Only move, click and scroll send input.
  {"op":"observe"}
  {"op":"cursor","visible":true}
  {"op":"click","id":"toolbar:menu","revision":1,"move_ms":650,"hold_ms":250,"after_ms":350}
  {"op":"move","x":254,"y":40,"move_ms":800}
  {"op":"scroll","x":256,"y":200,"dy":-120}
The optional trace contains numeric pointer samples for editing a recording."#;

type Rpc<'a> = dyn FnMut(&str, Value) -> Result<Value, String> + 'a;

fn number(v: &Value, k: &str) -> Result<f64, String> {
    v[k].as_f64().filter(|x| x.is_finite()).ok_or_else(|| format!("invalid {k}"))
}

fn millis(v: &Value, k: &str, fallback: u64) -> Result<u64, String> {
    match v.get(k) {
        None => Ok(fallback),
        Some(t) => t.as_u64().filter(|&n| n <= 10_000).ok_or_else(|| format!("invalid {k}")),
    }
}

fn target(request: &Value, map: &Value) -> Result<[f64;2], String> {
    let point = if let Some(id) = request.get("id") {
        if id.as_str().is_none_or(str::is_empty) || request.get("x").is_some() || request.get("y").is_some() {
            return Err("give an id or coordinates, not both".into());
        }
        let mut hits = map["items"].as_array().ok_or("no map")?.iter().filter(|w| w[0] == *id);
        let hit = hits.next().ok_or("target missing, observe again")?;
        if hits.next().is_some() { return Err("ambiguous widget id".into()) }
        let [x,y,w,h] = rect(hit)?;
        [x+w/2.,y+h/2.]
    } else {
        [number(request,"x")?, number(request,"y")?]
    };
    let [x,y,w,h] = serde_json::from_value::<[f64;4]>(map["viewport"].clone()).map_err(|e| e.to_string())?;
    if point[0] < x || point[0] >= x+w || point[1] < y || point[1] >= y+h {
        return Err("outside the bound window".into());
    }
    Ok(point)
}

fn rect(item: &Value) -> Result<[f64;4], String> {
    let row = item.as_array().filter(|r| r.len() >= 5).ok_or("invalid widget row")?;
    let bounds: [f64;4] = serde_json::from_value(json!(&row[1..5])).map_err(|e| e.to_string())?;
    if bounds[2] <= 0. || bounds[3] <= 0. { return Err("empty widget bounds".into()) }
    Ok(bounds)
}

fn map(rpc: &mut Rpc<'_>, window: u64, prefix: &str, paths: &Value) -> Result<Value,String> {
    let windows = rpc("windows",json!({}))?;
    let win = windows.as_array().ok_or("missing windows")?.iter()
        .find(|w| w["id"] == window).ok_or("bound window no longer exists")?;
    let r = &win["viewport"];
    let region = json!([r["x"], r["y"], r["w"], r["h"]]);
    let sample = rpc("watch", json!({"window":window,"region":region,"paths":paths,"duration_ms":0}))?;
    if sample["window"] != window { return Err("window changed".into()) }
    let mut items = sample["baseline"]["items"].as_array().ok_or("no widget map")?.clone();
    let truncated = sample["baseline"]["total"].as_u64().unwrap_or_default() > items.len() as u64;
    items.retain(|row| row[0].as_str().is_some_and(|s| s.starts_with(prefix)));
    items.sort_by(|a,b| a[0].as_str().cmp(&b[0].as_str()));
    Ok(json!({"window":window,"viewport":region,"dpr":win["dpr"],"items":items,
        "truncated":truncated,"fields":sample["baseline"]["fields"]}))
}

fn same_layout(a: &Value, b: &Value) -> bool {
    if a["viewport"] != b["viewport"] || a["dpr"] != b["dpr"] || a["fields"] != b["fields"] { return false }
    let (Some(a), Some(b)) = (a["items"].as_array(), b["items"].as_array()) else { return false };
    a.len()==b.len() && a.iter().zip(b).all(|(l,r)| (0..5).all(|i| l[i] == r[i]))
}

struct Session {
    window: u64,
    prefix: String,
    paths: Value,
    revision: u64,
    previous: Value,
    cursor: Option<[f64;2]>,
    trace: Option<std::fs::File>,
}

impl Session {
    fn sample(&mut self, rpc: &mut Rpc<'_>) -> Result<Value,String> {
        let next = map(rpc,self.window,&self.prefix,&self.paths)?;
        if !same_layout(&self.previous,&next) { self.revision += 1; }
        self.previous = next.clone();
        Ok(next)
    }

    fn note(&mut self, point: [f64;2], click: bool) -> Result<(), String> {
        self.cursor = Some(point);
        if let Some(trace) = &mut self.trace {
            let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
            // The trace never carries widget names, text or application data.
            writeln!(trace, "{}", json!([time,point[0],point[1],click,self.previous["dpr"]]))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn step(&mut self, rpc: &mut Rpc<'_>, req: Value) -> Result<Value,String> {
        let op = req["op"].as_str().ok_or("missing op")?;
        if !matches!(op, "observe"|"move"|"click"|"scroll") { return Err("unsupported operation".into()) }
        let before = self.sample(rpc)?;
        if op == "observe" { return Ok(json!({"revision":self.revision,"map":before,"cursor":self.cursor})) }
        if req.get("revision").is_some_and(|rev| *rev != self.revision) {
            return Err("stale revision, observe again".into());
        }
        let point = target(&req,&before)?;
        let duration = millis(&req,"move_ms",0)?;
        let hold = millis(&req,"hold_ms",0)?;
        let after = millis(&req,"after_ms",0)?;
        let dy = if op == "scroll" { number(&req,"dy")? } else { 0. };
        let start = self.cursor.unwrap_or(point);
        let now = Instant::now();
        loop {
            let t = if duration == 0 || start == point { 1. } else {
                (now.elapsed().as_secs_f64()*1000./duration as f64).min(1.)
            };
            let u = t*t*(3.-2.*t);
            let at = if t >= 1. { point } else {
                [start[0]+(point[0]-start[0])*u, start[1]+(point[1]-start[1])*u]
            };
            self.note(at,false)?;
            rpc("hover",json!({"window":self.window,"x":at[0],"y":at[1],"settle":t>=1.}))?;
            if t >= 1. { break }
            let deadline = Duration::from_secs_f64((t * duration as f64 + 16.)/1000.);
            std::thread::sleep(deadline.saturating_sub(now.elapsed()));
        }
        std::thread::sleep(Duration::from_millis(hold));
        if op != "move" {
            let check = self.sample(rpc)?;
            if !same_layout(&before,&check) || target(&req,&check)? != point {
                return Err("layout changed during motion, no click or scroll sent".into());
            }
            let mut action = json!({"window":self.window});
            if let Some(id) = req.get("id") { action["id"] = id.clone(); }
            else { action["x"] = json!(point[0]); action["y"] = json!(point[1]); }
            if op == "scroll" { action["dy"] = json!(dy); }
            self.note(point,op=="click")?;
            rpc(op,action)?;
        }
        std::thread::sleep(Duration::from_millis(after));
        // A successful press can destroy this window. A missing follow-up
        // observation must not turn it into a failed press that gets retried.
        let next = match self.sample(rpc) {
            Ok(next) => next,
            Err(error) => return Ok(json!({
                "sent":true,"observation_error":error,"revision":self.revision,
                "cursor":point,"elapsed_ms":now.elapsed().as_millis(),
            })),
        };
        Ok(json!({"revision":self.revision,"cursor":point,"elapsed_ms":now.elapsed().as_millis(),
            "fields":next["fields"],"changed":next!=before,"map":if same_layout(&before,&next) {Value::Null} else {next}}))
    }
}

pub(super) fn run(pid: u32, p: Value, out: Option<&Path>, rpc: impl FnMut(&str,Value) -> Result<Value,String>) -> Result<(), String> {
    with_window(pid,p,out,rpc,serve)
}

fn with_window(pid: u32, p: Value, out: Option<&Path>, mut rpc: impl FnMut(&str,Value) -> Result<Value,String>,
    drive: impl FnOnce(&mut Session, &mut Rpc<'_>) -> Result<(),String>) -> Result<(), String> {
    if rpc("ping",json!({}))?["pid"] != pid { return Err("dev process does not match --pid".into()) }
    let windows = rpc("windows",json!({}))?;
    let list = windows.as_array().ok_or("no window list")?;
    let window = match p.get("window") {
        Some(id) if list.iter().any(|w| w["id"] == *id) => id.as_u64().ok_or("invalid window")?,
        None if list.len()==1 => list[0]["id"].as_u64().ok_or("invalid window")?,
        _ => return Err("choose one framework window with window=N".into()),
    };
    let trace = out.map(std::fs::File::create_new).transpose().map_err(|e| e.to_string())?;
    let mut session = Session {
        window, prefix: p["prefix"].as_str().unwrap_or("").into(),
        paths: p.get("paths").cloned().unwrap_or_else(|| json!([])),
        revision: 0, previous: Value::Null, cursor: None, trace,
    };
    let visible = p.get("visible").map(|v| v.as_bool().ok_or("visible must be boolean")).transpose()?;
    let previous = if visible.is_some() {
        let state = rpc("cursor",json!({"window":window}))?;
        let previous = state["enabled"].as_bool().ok_or("expected cursor status")?;
        rpc("cursor",json!({"window":window,"visible":visible}))?;
        Some(previous)
    } else { None };
    let result = drive(&mut session, &mut rpc);
    if let Some(previous) = previous {
        let _ = rpc("cursor",json!({"window":window,"visible":previous}));
    }
    result
}

fn serve(session: &mut Session, rpc: &mut Rpc<'_>) -> Result<(), String> {
    let mut stdout = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let result = serde_json::from_str::<Value>(&line).map_err(|e| e.to_string())
            .and_then(|req| {
                if req["op"] == "cursor" {
                    let mut params = json!({"window":session.window});
                    if let Some(v) = req.get("visible") { params["visible"] = v.clone(); }
                    return rpc("cursor",params);
                }
                session.step(rpc,req)
            });
        let reply = match result {
            Ok(value) => json!({"ok":true,"result":value}),
            Err(err) => json!({"ok":false,"error":err,"revision":session.revision}),
        };
        writeln!(stdout,"{reply}").and_then(|_| stdout.flush()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Value {
        json!({"viewport":[0,0,120,80],"items":[["tool",10,21,30,40,false,false]],"fields":{"/view":1}})
    }

    #[test]
    fn exact_ids_and_coordinates_remain_inside_one_viewport() {
        let mut m = sample();
        assert_eq!(target(&json!({"id":"tool"}),&m).unwrap(), [25.,41.]);
        for bad in [json!({"id":"other"}),json!({"x":120,"y":0}),json!({"x":0,"y":-1}),json!({"x":2,"id":"tool"})] {
            assert!(target(&bad,&m).is_err());
        }
        let row = m["items"][0].clone();
        m["items"].as_array_mut().unwrap().push(row);
        assert!(target(&json!({"id":"tool"}),&m).is_err());
    }

    #[test]
    fn last_click_is_acknowledged_if_the_window_closes() {
        let mut session = Session {window:1,prefix:String::new(),paths:json!([]),revision:0,previous:Value::Null,cursor:None,trace:None};
        let mut closed = false;
        let mut rpc = |method:&str, _:Value| match method {
            "windows" if closed => Ok(json!([])),
            "windows" => Ok(json!([{"id":1,"dpr":1,"viewport":{"x":0,"y":0,"w":120,"h":80}}])),
            "watch" => Ok(json!({"window":1,"baseline":sample()})),
            "hover" => Ok(Value::Null),
            "click" => { closed = true; Ok(Value::Null) }
            _ => panic!("unexpected {method}"),
        };
        let reply = session.step(&mut rpc, json!({"op":"click","id":"tool"})).unwrap();
        assert_eq!(reply["sent"], true);
        assert_eq!(reply["observation_error"], "bound window no longer exists");
        assert!(reply.get("map").is_none());
    }

    #[test]
    fn hover_does_not_invalidate_geometry_but_changes_under_pointer_cancel_click() {
        let mut model = sample();
        model["items"][0][5] = json!(true);
        assert!(same_layout(&model,&sample()));
        let mut s = Session {window:1,prefix:String::new(),paths:json!([]),revision:0,previous:Value::Null,cursor:None,trace:None};
        let mut rpc = |method:&str, p:Value| match method {
            "windows" => Ok(json!([{"id":1,"dpr":1,"viewport":{"x":0,"y":0,"w":120,"h":80}}])),
            "watch" => Ok(json!({"window":1,"baseline":model})),
            "hover" => {
                assert_eq!(p["window"],1);
                model["items"][0][1] = json!(30);
                Ok(Value::Null)
            }
            _ => panic!("unexpected {method}"),
        };
        assert!(s.step(&mut rpc,json!({"op":"click","id":"tool"})).unwrap_err().contains("layout changed"));
        assert!(s.step(&mut rpc,json!({"op":"click","id":"tool","revision":1})).unwrap_err().contains("stale"));
        assert!(s.step(&mut rpc,json!({"op":"raw"})).is_err());
    }
}
