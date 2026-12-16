//! A CLI-only hover assertion over protocol 1. No OS pointer or click events.
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{json, Value};
use uzor_devtools::compare::{compare_hover, Region};

pub(super) const USAGE: &str = "\
uzor-dev check-hover (id=ID | SELECTOR | x=X y=Y) [window=N] [-o stages.png]
  hold_ms=500 leave_ms=300 source=offscreen tol=8 min_changed=1 max_residual=0
  region=X,Y,W,H overrides the widget crop in screenshot pixels";

enum Target {
    Id(String),
    Selector(String),
    Point(f64, f64),
}

pub(super) struct Options {
    target: Target,
    window: Option<u32>,
    hold: Duration,
    leave: Duration,
    source: String,
    region: Option<Region>,
    tol: u8,
    min_changed: u64,
    max_residual: u64,
}

impl Options {
    pub(super) fn parse(p: Value) -> Result<Self, String> {
        for key in p.as_object().ok_or("expected an object")?.keys() {
            if !matches!(key.as_str(), "id" | "selector" | "x" | "y" | "window" | "hold_ms" | "leave_ms"
                | "source" | "region" | "tol" | "min_changed" | "max_residual") {
                return Err(format!("unknown check-hover argument {key}"));
            }
        }
        let number = |name: &str, default| match p.get(name) {
            None => Ok(default),
            Some(v) => v.as_u64().ok_or_else(|| format!("{name} must be a non-negative integer")),
        };
        let target = match (p.get("id"), p.get("selector"), p.get("x"), p.get("y")) {
            (Some(Value::String(id)), None, None, None) if !id.is_empty() => Target::Id(id.clone()),
            (None, Some(Value::String(s)), None, None) if !s.is_empty() => Target::Selector(s.clone()),
            (None, None, Some(x), Some(y)) => Target::Point(
                x.as_f64().ok_or("x must be a number")?, y.as_f64().ok_or("y must be a number")?,
            ),
            _ => return Err("give exactly one target: id, selector, or x and y".into()),
        };
        let source = match p.get("source") {
            None => "offscreen",
            Some(Value::String(s)) if matches!(s.as_str(), "offscreen" | "window" | "auto") => s,
            _ => return Err("source must be offscreen, window or auto".into()),
        };
        let region = match p.get("region") {
            None => None,
            Some(Value::String(s)) => {
                let r = Region::parse(&format!("hover:{s}")).map_err(|e| e.to_string())?;
                if r.w == 0 || r.h == 0 {
                    return Err("region needs a positive width and height".into());
                }
                Some(r)
            }
            _ => return Err("region must be x,y,w,h in screenshot pixels".into()),
        };
        Ok(Self {
            target, region, source: source.into(),
            window: if p.get("window").is_some() {
                Some(u32::try_from(number("window", 0)?).map_err(|_| "invalid window")?)
            } else { None },
            hold: Duration::from_millis(number("hold_ms", 500)?),
            leave: Duration::from_millis(number("leave_ms", 300)?),
            tol: u8::try_from(number("tol", 8)?).map_err(|_| "tol must be between 0 and 255")?,
            min_changed: number("min_changed", 1)?,
            max_residual: number("max_residual", 0)?,
        })
    }
}

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn parse(v: &Value) -> Result<Self, String> {
        let field = |key: &str| v[key].as_f64().ok_or_else(|| format!("missing rectangle field {key}"));
        let rect = Self { x: field("x")?, y: field("y")?, w: field("w")?, h: field("h")? };
        if rect.w <= 0. || rect.h <= 0. {
            return Err("empty viewport or widget bounds".into());
        }
        Ok(rect)
    }

    fn widget(tree: &Value, id: &str) -> Result<Self, String> {
        for (collection, bounds) in [("widgets", "rect"), ("nodes", "bounds")] {
            if let Some(node) = tree[collection].as_array().and_then(|a| a.iter().find(|n| n["id"] == id)) {
                return Self::parse(&node[bounds]);
            }
        }
        Err(format!("widget not found: {id}"))
    }

    // Use the actual screenshot dimensions. Window and offscreen captures
    // need not have the same scale, especially on mixed-DPI systems.
    fn crop(self, viewport: Self, shot: &Value) -> Result<Region, String> {
        let axis = |key: &str, pos: f64, length: f64, origin: f64, span: f64| {
            let pixels = shot[key].as_f64().ok_or("missing screenshot size")?;
            let a = ((pos - origin) * pixels / span).floor().max(0.) as u32;
            let b = ((pos + length - origin) * pixels / span).ceil().min(pixels) as u32;
            if a >= b { return Err("target is outside the viewport"); }
            Ok((a, b - a))
        };
        let (x, w) = axis("width", self.x, self.w, viewport.x, viewport.w)?;
        let (y, h) = axis("height", self.y, self.h, viewport.y, viewport.h)?;
        Ok(Region { name: "hover".into(), x, y, w, h })
    }
}

type Rpc<'a> = dyn Fn(&str, Value) -> Result<Value, String> + 'a;

fn check(opts: Options, out: Option<&Path>, rpc: &Rpc<'_>) -> Result<Value, String> {
    let windows = rpc("windows", json!({}))?;
    let list = windows.as_array().ok_or("missing windows")?;
    let selected = match opts.window {
        Some(id) => list.iter().find(|w| w["id"] == id),
        None => list.iter().find(|w| w["focused"] == true).or_else(|| list.first()),
    }.ok_or("no matching window")?;
    let window = selected["id"].as_u64().ok_or("missing window id")?;
    let viewport = Rect::parse(&selected["viewport"])?;
    let tree = |widgets| rpc("dump-tree", json!({"window": window, "widgets": widgets}));
    let leave = || rpc("input", json!({"window": window, "events": [{"kind":"pointer", "phase":"left"}]}));
    let shot = || rpc("screenshot", json!({"window": window, "source": opts.source}));

    // Clear a previous hover first, including its reverse animation.
    leave()?;
    std::thread::sleep(opts.leave);
    let initial = tree(true)?;
    let mut target = match &opts.target {
        Target::Id(id) => {
            let r = Rect::widget(&initial, id)?;
            json!({"x": r.x + r.w * 0.5, "y": r.y + r.h * 0.5})
        }
        Target::Selector(s) => json!({"selector": s}),
        Target::Point(x, y) => json!({"x": x, "y": y}),
    };
    target["window"] = json!(window);
    let before = shot()?;
    let held = (|| -> Result<_, String> {
        let point = rpc("hover", target)?;
        let entered = tree(false)?["hovered"].take();
        let start = Instant::now();
        let id = match &opts.target {
            Target::Id(id) => id.as_str(),
            Target::Selector(_) => point["id"].as_str().ok_or("hover did not resolve the selector")?,
            Target::Point(..) => entered.as_str().ok_or("no widget hovered at that point")?,
        };
        let mut current = entered.clone();
        let mut mismatch = (entered != id).then(|| json!({"after_ms":0,"id":entered}));
        let mut checks = 1;
        while start.elapsed() < opts.hold {
            std::thread::sleep(opts.hold.saturating_sub(start.elapsed()).min(Duration::from_millis(200)));
            current = tree(false)?["hovered"].take();
            if current != id && mismatch.is_none() {
                mismatch = Some(json!({"after_ms":start.elapsed().as_millis(),"id":current}));
            }
            checks += 1;
        }
        let result = json!({"id": id, "x": point["x"], "y": point["y"], "entered": entered,
            "held": current, "stayed": mismatch.is_none(), "first_mismatch": mismatch,
            "checks": checks, "held_ms": start.elapsed().as_millis()});
        Ok((result, shot()?))
    })();
    // Even a failed hover or screenshot must not leave the target hot.
    let released = leave();
    let (mut result, during) = held?;
    released?;
    std::thread::sleep(opts.leave);
    let after_tree = tree(false)?;
    let after = shot()?;
    if before["source"] != during["source"] || before["source"] != after["source"] {
        return Err("screenshot source changed during check".into());
    }
    let region = match opts.region {
        Some(r) => r,
        None => Rect::widget(&initial, result["id"].as_str().ok_or("missing target id")?)?.crop(viewport, &before)?,
    };
    let decode = |shot: &Value| {
        let data = shot["png_base64"].as_str().ok_or("missing screenshot data")?;
        base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| e.to_string())
    };
    let [held_diff, residual] = compare_hover(
        [&decode(&before)?, &decode(&during)?, &decode(&after)?], &region, opts.tol, out,
    ).map_err(|e| e.to_string())?;
    let mut failures = Vec::new();
    if !initial["hovered"].is_null() { failures.push("initial_hover"); }
    if result["stayed"] != true { failures.push("hover_mismatch"); }
    if !after_tree["hovered"].is_null() { failures.push("still_hovered"); }
    if held_diff.changed < opts.min_changed { failures.push("insufficient_change"); }
    if residual.changed > opts.max_residual { failures.push("residual_change"); }
    result["window"] = json!(window);
    result["source"] = before["source"].clone();
    result["region"] = json!({"x":region.x, "y":region.y, "w":region.w, "h":region.h});
    result["initial"] = initial["hovered"].clone();
    result["after"] = after_tree["hovered"].clone();
    result["held_diff"] = super::stats_json(held_diff);
    result["residual"] = super::stats_json(residual);
    result["tol"] = json!(opts.tol);
    result["leave_ms"] = json!(opts.leave.as_millis());
    result["min_changed"] = json!(opts.min_changed);
    result["max_residual"] = json!(opts.max_residual);
    result["out"] = json!(out);
    Ok(json!({"ok": failures.is_empty(), "failures": failures, "result": result}))
}

pub(super) fn run(options: Options, out: Option<&Path>, rpc: impl Fn(&str, Value) -> Result<Value, String>) -> ExitCode {
    match check(options, out, &rpc) {
        Ok(v) => {
            println!("{v}");
            if v["ok"] == true { ExitCode::SUCCESS } else { ExitCode::from(4) }
        }
        Err(message) => {
            println!("{}", json!({"ok": false, "error": {"code": "check_failed", "message": message}}));
            ExitCode::from(1)
        }
    }
}
