//! Versioned, development-only paired replay. See parity/GUEST_V1.md.
//! The lab owns the clocks and the scenario. Guests own all application state.
use crate::{WindowId, offscreen};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use serde_json::{Value, json};
use uzor::render::RenderContext;

mod evidence;
mod settings;

/// One ordered delivery through the Framework kernel.
#[derive(Debug)]
pub struct Delivery {
    /// Receiving window.
    pub window: WindowId,
    /// Routing hops, including layout, overlay and capture decisions.
    pub hops: Vec<&'static str>,
    /// Last content widget that received this event.
    pub widget: Option<String>,
}

/// Opt-in recorder drained by Runtime::record_routes.
#[derive(Default)]
pub struct Routing {
    pub(crate) widget: Option<String>,
    /// One entry per kernel input, in delivery order.
    pub events: Vec<Delivery>,
    /// Evidence beyond the bounded batch was lost.
    pub truncated: bool,
}

impl Routing {
    pub(crate) fn push(&mut self, window: WindowId, hops: &[&'static str]) {
        let widget = self.widget.take();
        if self.events.len() >= 512 {
            self.truncated = true;
        } else {
            self.events.push(Delivery { window, hops: hops.to_vec(), widget });
        }
    }
}

/// A semantic mapping for the last composed scene. Coordinates are logical xywh.
#[derive(Clone, Debug, Serialize)]
pub struct Target {
    /// Stable name shared by the two implementations.
    pub name: String,
    /// The local widget identifier.
    pub widget: String,
    /// Owning input layer.
    pub layer: String,
    /// Full hit area before clipping.
    pub bounds: [f64; 4],
    /// Hit area intersected with the guest viewport and ancestor clips.
    pub clipped: [f64; 4],
}

/// In-process adapter for a product or a remote guest. Use only declared safe
/// fields in observations. No guest receives a reference to its peer.
pub trait Guest {
    /// Last composed mappings, in stacking order.
    fn targets(&self) -> Vec<Target>;
    /// Read-only click, hover, wheel or drag-start prediction, including blockers.
    fn probe(&self, x: f64, y: f64, kind: &str) -> Value;
    /// Advance the injected clock by the given milliseconds.
    fn advance(&mut self, dt_ms: u64) -> Result<(), String>;
    /// Dispatch one resolved event through the guest's virtual input channel.
    fn input(&mut self, event: &Value) -> Result<(), String>;
    /// Read a snapshot of route, interaction, state and ordered effects.
    fn observe(&self) -> Value;
    /// Paint the current immutable scene in logical points.
    fn paint(&self, ctx: &mut dyn RenderContext);
}

/// Create one fresh isolated guest from the full case and the side key a or b.
pub type Factory = fn(&Value, &str) -> Result<Box<dyn Guest>, String>;

/// Load an embedded portable case by its stable ID.
pub fn builtin(name: &str) -> Option<Value> {
    macro_rules! cases {
        ($($id:literal),*) => { match name {
            $($id => serde_json::from_str(include_str!(concat!("../../../parity/cases/", $id, ".json"))).ok(),)*
            _ => None,
        } };
    }
    cases!("dialog_equal", "dialog_value_diverges", "dialog_double_effect",
           "dialog_overlay_shield", "dialog_shifted_hit", "dialog_capture_reset", "dialog_reload")
}

const SIDES: [&str; 2] = ["a", "b"];
const PLANES: [&str; 4] = ["a", "b", "hits", "pixels"];

/// A paired host. Keep one instance per viewer session or stdio connection.
pub struct Lab {
    factory: Factory,
    case: Value,
    pair: Vec<Box<dyn Guest>>,
    position: usize,
    clocks: [u64; 2],
    events: Vec<Value>,
    first: Value,
    missing: Vec<String>,
    frames: [Vec<u8>; 4],
    width: u32,
    height: u32,
    dpr: f64,
    interactive: bool,
}

impl Default for Lab {
    fn default() -> Self {
        Self::with_factory(settings::guest)
    }
}

fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key].as_str().filter(|s| !s.is_empty()).ok_or_else(|| format!("missing {key}"))
}

fn number(v: &Value, key: &str) -> Result<f64, String> {
    v[key].as_f64().filter(|n| n.is_finite()).ok_or_else(|| format!("missing number {key}"))
}

fn field<'a>(v: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(v, |v, k| v.get(k))
}

impl Lab {
    /// Use a product-owned factory without linking that product into Framework.
    pub fn with_factory(factory: Factory) -> Self {
        Self {
            factory, case: Value::Null, pair: vec![], position: 0, clocks: [0; 2],
            events: vec![], first: Value::Null, missing: vec![], frames: Default::default(),
            width: 0, height: 0, dpr: 1., interactive: false,
        }
    }

    /// Borrow the most recent straight-alpha RGBA8 plane until the next command.
    pub fn rgba(&self, name: &str) -> Option<&[u8]> {
        let bytes = &self.frames[PLANES.iter().position(|k| *k == name)?];
        (!bytes.is_empty()).then_some(bytes)
    }

    /// Return one encoded PNG for file or wire transport.
    pub fn png(&self, name: &str) -> Result<Vec<u8>, String> {
        offscreen::encode_rgba_png(self.rgba(name).ok_or("missing frame")?, self.width, self.height)
    }

    fn load(&mut self, case: Value) -> Result<(), String> {
        *self = Self::with_factory(self.factory);
        self.case = case;
        let c = &self.case;
        if c["version"] != 1 || c["renderer"] != "urx-cpu" {
            return Err("unsupported case version or renderer".into());
        }
        for k in ["id", "component", "theme", "fonts", "locale"] { string(c, k)?; }
        string(&c["fixture"], "revision")?;
        c["seed"].as_u64().ok_or("missing seed")?;
        for key in SIDES {
            string(&c[key], "implementation")?;
            string(&c[key], "revision")?;
        }
        if c["a"]["implementation"] == c["b"]["implementation"] {
            return Err("identical implementation identities".into());
        }
        let steps = c["steps"].as_array().filter(|s| !s.is_empty()).ok_or("empty case")?;
        let mut ids = std::collections::BTreeSet::new();
        for step in steps {
            if !ids.insert(string(step, "id")?) { return Err("duplicate step ID".into()); }
        }
        self.clocks = [c["initial_ms"].as_u64().ok_or("missing initial_ms")?; 2];
        let viewport = &c["viewport"];
        self.dpr = number(viewport, "dpr")?;
        self.width = (number(viewport, "width")? * self.dpr).round() as u32;
        self.height = (number(viewport, "height")? * self.dpr).round() as u32;
        if !(0.5..=4.).contains(&self.dpr) || !(1..=4096).contains(&self.width)
            || !(1..=4096).contains(&self.height) || self.width * self.height > 8_388_608 {
            return Err("unsupported viewport".into());
        }
        self.pair = vec![(self.factory)(c, "a")?, (self.factory)(c, "b")?];
        Ok(())
    }

    fn resolve(&self, i: usize, step: &Value) -> Result<Vec<Value>, String> {
        let p = &step["params"];
        let method = string(step, "method")?;
        let mode = string(step, "mode")?;
        if !matches!(mode, "semantic" | "spatial") { return Err("unsupported mode".into()); }
        if !p.is_object() || step.get("expect").is_some_and(|v| !v.is_object()) {
            return Err("invalid params or expectations".into());
        }
        if matches!(method, "click" | "move" | "down" | "up" | "scroll") {
            if p.get("button").is_some_and(|b| b != "left") { return Err("unsupported button".into()); }
            let (x, y) = if mode == "semantic" {
                let name = string(p, "target")?;
                let list = self.pair[i].targets();
                let mut found = list.iter().filter(|t| t.name == name);
                let t = found.next().ok_or_else(|| format!("{} missing target {name}", SIDES[i]))?;
                let [x, y, w, h] = t.clipped;
                if found.next().is_some() || w <= 0. || h <= 0. {
                    return Err(format!("ambiguous or clipped target {name}"));
                }
                (x + w / 2., y + h / 2.)
            } else {
                (number(p, "x")?, number(p, "y")?)
            };
            if method == "scroll" {
                return Ok(vec![json!({"kind":"wheel","x":x,"y":y,
                    "delta":{"pixels":{"x":number(p,"dx")?,"y":number(p,"dy")?}}})]);
            }
            let phases: &[&str] = match method {
                "click" => &["moved", "down", "up"][..],
                "move" => &["moved"],
                "down" => &["down"],
                _ => &["up"],
            };
            return Ok(phases.iter().map(|phase| json!({"kind":"pointer","phase":phase,
                "button":"left","x":x,"y":y})).collect());
        }
        match method {
            "key" | "type" => {
                let mut events = Vec::new();
                let keys = if method == "key" {
                    vec![string(p, "key")?.to_owned()]
                } else {
                    string(p, "text")?.chars().map(|c| c.to_string()).collect()
                };
                if keys.len() > 128 { return Err("input too long".into()); }
                for key in keys {
                    for phase in ["down", "up"] {
                        events.push(json!({"kind":"key","phase":phase,"key":key,"typed":method=="type"}));
                    }
                }
                Ok(events)
            }
            "blur" | "focus" => Ok(vec![json!({"kind":"window","phase":"focused","flag":method=="focus"})]),
            "reload" => Ok(vec![json!({"kind":"reload","fixture":p["fixture"],"theme":p["theme"]})]),
            "wait" => Ok(vec![json!({"kind":"wait"})]),
            _ => Err("unsupported method".into()),
        }
    }

    fn step(&mut self, step: &Value, side: &str) -> Result<(), String> {
        let selected = match side {
            "a" => [true, false], "b" => [false, true], "both" => [true, true],
            _ => return Err("invalid side".into()),
        };
        let id = string(step, "id")?;
        let dt = step["dt_ms"].as_u64().filter(|n| *n <= 86_400_000).ok_or("invalid dt_ms")?;
        let mut inputs = [vec![], vec![]];
        for i in 0..2 {
            if selected[i] { inputs[i] = self.resolve(i, step)?; }
        }
        let n = inputs[0].len().max(inputs[1].len());
        if self.events.len() + n > 512 { return Err(format!("{id} truncated event trace")); }
        for index in 0..n {
            for i in 0..2 {
                if !selected[i] { continue; }
                let guest = &mut self.pair[i];
                if index == 0 {
                    self.clocks[i] = self.clocks[i].checked_add(dt).ok_or("clock overflow")?;
                    guest.advance(dt)?;
                }
                let event = &inputs[i][index];
                if event["kind"] == "wait" {
                    let p = &step["params"];
                    let path = string(p, "field")?;
                    let expected = p.get("equals").ok_or("missing wait value")?;
                    let mut left = p["timeout_ms"].as_u64().filter(|n| *n <= 60_000).ok_or("invalid timeout")?;
                    while field(&guest.observe(), path) != Some(expected) {
                        if left == 0 { return Err(format!("{id} {} timeout waiting for {path}", SIDES[i])); }
                        let tick = left.min(16);
                        self.clocks[i] = self.clocks[i].checked_add(tick).ok_or("clock overflow")?;
                        guest.advance(tick)?;
                        left -= tick;
                    }
                } else {
                    guest.input(event).map_err(|e| format!("{id} {} {e}", SIDES[i]))?;
                }
            }
            let safe = |i: usize| {
                let Some(event) = inputs[i].get(index) else { return Value::Null };
                match event["kind"].as_str() {
                    Some("key") if !matches!(event["key"].as_str(), Some("Enter" | "Escape" | "Tab")) =>
                        json!({"kind":"key","phase":event["phase"],"class":"text"}),
                    Some("reload") => json!({"kind":"reload","revision":event["fixture"]["revision"]}),
                    _ => event.clone(),
                }
            };
            let input = json!({"method":step["method"],"target":step["params"]["target"],
                "a":safe(0),"b":safe(1),"side":side});
            let a = self.pair[0].observe();
            let b = self.pair[1].observe();
            evidence::validate(&a)?;
            evidence::validate(&b)?;
            let seq = self.events.len() + 1;
            let event = json!({"case_id":self.case["id"],"seq":seq,"step_id":id,"t_ms":self.clocks[0],
                "clocks":self.clocks,"mode":step["mode"],"input":input,"a":a,"b":b});
            self.events.push(event);
            let expect = (index + 1 == n).then(|| step["expect"].as_object()).flatten();
            if side == "both" && self.first.is_null() {
                self.first = evidence::difference(&a, &b, expect, id, seq, &input)?;
            }
        }
        Ok(())
    }

    fn execute(&mut self, req: &Value) -> Result<Value, String> {
        if req["version"] != 1 { return Err("unsupported request version".into()); }
        let op = string(req, "op")?;
        if op == "load" {
            self.load(req["case"].clone())?;
        } else if matches!(op, "reset" | "replay") {
            self.load(self.case.clone())?;
        }
        if self.pair.len() != 2 { return Err("no active pair".into()); }
        match op {
            "run" | "step" | "replay" => {
                let steps = self.case["steps"].as_array().ok_or("missing steps")?;
                let end = if op == "step" {
                    (self.position + 1).min(steps.len())
                } else if let Some(until) = req.get("until").filter(|v| !v.is_null()) {
                    1 + steps.iter().position(|s| s["id"] == *until).ok_or("unknown checkpoint")?
                } else { steps.len() };
                if end < self.position { return Err("checkpoint already passed, use replay".into()); }
                while self.position < end {
                    let step = self.case["steps"][self.position].clone();
                    self.step(&step, "both")?;
                    self.position += 1;
                }
            }
            "input" => {
                self.interactive = true;
                self.step(&req["step"], string(req, "side")?)?;
            }
            "probe" => {
                let points = req["points"].as_array().filter(|p| p.len() <= 4096).ok_or("invalid points")?;
                let mut probes = vec![];
                for p in points {
                    let kind = string(p, "kind")?;
                    let x = number(p, "x")?;
                    let y = number(p, "y")?;
                    probes.push(json!({"point":p,"a":self.pair[0].probe(x,y,kind),"b":self.pair[1].probe(x,y,kind)}));
                }
                return Ok(Value::Array(probes));
            }
            "load" | "reset" | "inspect" | "pause" | "capture" => {}
            _ => return Err("unknown command".into()),
        }
        Ok(Value::Null)
    }

    /// Run one command. Errors, partial runs and unsupported evidence are explicit.
    pub fn command(&mut self, request: Value) -> Value {
        let probes = self.execute(&request).unwrap_or_else(|e| {
            if self.missing.len() < 32 { self.missing.push(e); }
            Value::Null
        });
        let mut report = json!({"version":1,"case_id":self.case["id"],"position":self.position,
            "total":self.case["steps"].as_array().map_or(0,Vec::len),"width":self.width,"height":self.height,
            "dpr":self.dpr,"events":self.events,"first":self.first,"probes":probes,
            "clocks":self.clocks,"interactive":self.interactive,"variants":{"a":self.case["a"],"b":self.case["b"]}});
        if self.pair.len() == 2 {
            if let Err(e) = self.capture(&mut report) {
                self.frames = Default::default();
                self.missing.push(e);
            } else if request["images"] == true {
                for k in PLANES {
                    match self.png(k) {
                        Ok(data) => report["images"][k] = json!(STANDARD.encode(data)),
                        Err(e) => self.missing.push(e),
                    }
                }
            }
        }
        report["status"] = json!(if !self.missing.is_empty() { "incomplete" }
            else if !self.first.is_null() { "fail" }
            else if self.interactive || report["position"] != report["total"] { "incomplete" }
            else { "pass" });
        report["missing"] = json!(self.missing);
        if let Some(seq) = self.first["seq"].as_u64() {
            let at = seq.saturating_sub(1) as usize;
            report["trace"] = json!(&self.events[at.saturating_sub(3)..self.events.len().min(at+4)]);
        }
        report
    }
}
