//! A device profile describes the outer surface. A v1 guest gets the usable
//! viewport. Its coordinates stay local, including recorded spatial input.
use super::{Session, Viewer};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn identity() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    format!("hus-{}-{stamp}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

pub(super) struct Device {
    profile: Value,
    viewport: Value,
    content: [f64;4],
}

fn extent(v: &Value, key: &str) -> Result<f64,String> {
    match v.get(key) {
        None => Ok(0.),
        Some(n) => n.as_f64().filter(|x| x.is_finite() && *x >= 0.)
            .ok_or_else(|| format!("invalid device extent {key}")),
    }
}

impl Device {
    pub fn apply(case: &mut Value) -> Result<Self,String> {
        let v = case["viewport"].clone();
        let (w,h,dpr) = (extent(&v,"width")?, extent(&v,"height")?, extent(&v,"dpr")?);
        if w <= 0. || h <= 0. || !(0.5..=4.).contains(&dpr) {
            return Err("unsupported viewport or DPR".into());
        }
        let d = &case["device"];
        let safe = &d["safe_area"];
        let keyboard = &d["keyboard"];
        if case.get("device").is_some_and(|x| !x.is_object())
            || ["safe_area","keyboard"].iter().any(|k| d.get(k).is_some_and(|x| !x.is_object())) {
            return Err("device, safe_area and keyboard must be objects".into());
        }
        let kind = d.get("kind").map_or(Some("desktop"), Value::as_str);
        if !matches!(kind,Some("desktop"|"browser"|"phone"|"tablet"))
            || d.get("runtime").is_some_and(|v| v!="simulation") {
            return Err("only simulated desktop, browser, phone or tablet is supported".into());
        }
        if d.get("input_source").is_some_and(|v| v!="uzor-dev") {
            return Err("only uzor-dev virtual input is supported".into());
        }
        if d.get("focused").is_some_and(|v| v!=true) {
            return Err("v1 starts focused, use an explicit blur step at dt_ms 0".into());
        }
        let orientation = if w > h { "landscape" } else { "portrait" };
        if d.get("orientation").is_some_and(|v| v!=orientation) {
            return Err("device orientation disagrees with viewport".into());
        }
        let (left,right) = (extent(safe,"left")?,extent(safe,"right")?);
        let (top,bottom) = (extent(safe,"top")?,extent(safe,"bottom")?);
        let height = extent(keyboard,"height")?;
        if keyboard.get("visible").is_some_and(|visible| visible != (height>0.)) {
            return Err("keyboard visibility must agree with height".into());
        }
        // The soft keyboard covers the bottom inset (Framework VisualView).
        let width = w-left-right;
        let available = h-top-bottom.max(height);
        let (pw,ph) = ((width*dpr).round(),(available*dpr).round());
        if !(1.0..=8192.).contains(&pw) || !(1.0..=8192.).contains(&ph) || pw*ph > 8_388_608. {
            return Err("invalid content size after safe area and keyboard".into());
        }
        let profile = json!({
            "kind":kind,"runtime":"simulation","orientation":orientation,
            "safe_area":{"top":top,"right":right,"bottom":bottom,"left":left},
            "keyboard":{"visible":height>0.,"height":height},
            "focused":true,"input_source":"uzor-dev"
        });
        if width != w { case["viewport"]["width"] = width.into(); }
        if available != h { case["viewport"]["height"] = available.into(); }
        Ok(Self { profile, viewport:v, content:[left,top,width,available] })
    }

    pub fn size(&self) -> [f64;2] { [self.content[2],self.content[3]] }
}

impl Session {
    // The local guest window number is scoped by its runtime. Window focus is
    // driven by lifecycle events and is distinct from a focused editor.
    pub(super) fn focus(&self) -> Value {
        let mut result = json!({});
        for side in ["a","b"] {
            let focused = self.report["events"].as_array().into_iter().flatten().rev().find_map(|e| {
                let input = &e["input"][side];
                (input["kind"]=="window" && input["phase"]=="focused")
                    .then(|| input["flag"].as_bool()).flatten()
            }).unwrap_or(true);
            result[side] = json!({"window":focused,"target":self.report[side]["interaction"]["focus"]});
        }
        result
    }
}

impl Viewer {
    pub(super) fn evidence(&self) -> Value {
        let s = &self.session;
        let d = &s.device;
        let win = self.window.map(|w| w.get());
        let r = &s.report;
        let cells = r["cells_a"].is_array() && r["cells_b"].is_array();
        let layers = guest_layers(self);
        json!({
            "version":1,"session_id":s.id,"generation":self.generation,"earliest":s.earliest,
            "process_id":std::process::id(),"window_id":win.map(|n|format!("{}-win-{n}",self.id)),
            "host":{"id":self.id,"name":"uzor-hus-parity","version":env!("CARGO_PKG_VERSION"),
                "os":std::env::consts::OS,"window":win,"transport":s.guest.transport()},
            "guest_windows":{"a":r["a"]["window"],"b":r["b"]["window"]},
            "device":d.profile,"viewport":d.viewport,"dpr":d.viewport["dpr"],
            "content_rect":d.content,"content_viewport":s.case["viewport"],
            "focus":s.focus(),"input_source":"uzor-dev","linked":self.linked,"selected":self.selected.id(),
            "capabilities":{"virtual_input":true,"device_simulation":true,
                "cells":cells,"planes":layers,"guest":r["capabilities"],
                "unavailable":{"native_device":"simulated viewport only","wasm":"no browser engine",
                    "touch":"no v1 touch delivery","ime":"no v1 composition events",
                    "os_keyboard":"inset simulation only","system_pointer":"never used"}},
        })
    }
}

fn guest_layers(viewer: &Viewer) -> Vec<&'static str> {
    super::guest::LAYERS.into_iter().filter(|name| viewer.frame(name).is_some()).collect()
}
