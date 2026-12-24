//! Versioned, development-only paired replay. See parity/GUEST_V1.md.
//! The lab owns the clocks and the scenario. Guests own all application state.
use crate::{WindowId, offscreen};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use serde_json::{Value, json};
use uzor::input::MouseButton;
use uzor::render::RenderContext;

mod evidence;
mod inspection;
#[cfg(all(feature="parity-gpu",not(target_arch="wasm32")))]
mod hardware;
pub(crate) mod live;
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
    pointer_edges: Vec<Option<(&'static str, MouseButton)>>,
    /// One entry per kernel input, in delivery order.
    pub events: Vec<Delivery>,
    /// Evidence beyond the bounded batch was lost.
    pub truncated: bool,
}

impl Routing {
    /// Button and phase at the kernel, indexed by original delivery order (zero-based).
    /// Movement, cancellation and non-pointer inputs have no button edge.
    pub fn pointer_edge(&self, index: usize) -> Option<(&'static str, MouseButton)> {
        self.pointer_edges.get(index).copied().flatten()
    }

    pub(crate) fn push(&mut self, window: WindowId, hops: &[&'static str],
                       edge: Option<(&'static str, MouseButton)>) {
        let widget = self.widget.take();
        if self.events.len() >= 512 {
            self.truncated = true;
        } else {
            self.events.push(Delivery { window, hops: hops.to_vec(), widget });
            self.pointer_edges.push(edge);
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

/// Guest opt-in for spatial right clicks with per-edge delivery evidence.
pub const POINTER_RIGHT: &str = "pointer_right";

fn button_name(params: &Value) -> Result<&'static str, String> {
    match params.get("button") {
        None => Ok("left"),
        Some(v) if v == "left" => Ok("left"),
        Some(v) if v == "right" => Ok("right"),
        _ => Err("unsupported button (expected left or right)".into()),
    }
}

/// Decode a resolved v1 pointer event for Guest::input using the DevControl parser.
/// The guest must still dispatch the typed input and report the delivered edge.
pub fn pointer_input(event: &Value) -> Result<crate::PointerInput, String> {
    if event["kind"] != "pointer" || !matches!(event["phase"].as_str(), Some("moved" | "down" | "up"))
        || (button_name(event)? == "right" && event["phase"] == "moved") {
        return Err("invalid v1 pointer event".into());
    }
    match crate::dev_control::parse_input_event(event).map_err(|e| e.message)? {
        crate::InputEvent::Pointer(p) => Ok(p),
        _ => Err("expected pointer input".into()),
    }
}

/// In-process adapter for a product or a remote guest. Use only declared safe
/// fields in observations. No guest receives a reference to its peer.
pub trait Guest {
    /// Explicit inspection and input support. Only advertise POINTER_RIGHT if
    /// observe() reports route.button and route.phase for each delivered right edge.
    fn capabilities(&self) -> &'static [&'static str] { &[] }
    /// Read the composed guest's layout, registrations and effects metadata.
    fn inspection(&self) -> Result<Value,String> { Err("guest has no inspection channel".into()) }
    /// Exact permitted synthetic exploration steps. Empty by default.
    fn allowed_actions(&self) -> Vec<Value> { Vec::new() }
    /// Resolve a guest-declared subcontrol served by another registered widget.
    fn alias(&self,_selector:&str) -> Option<(String,Target)> { None }
    /// Detailed immutable probe, optionally including rejected candidates.
    fn inspect_point(&self,x:f64,y:f64,kind:&str) -> Value { self.probe(x,y,kind) }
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
           "dialog_overlay_shield", "dialog_shifted_hit", "dialog_capture_reset", "dialog_reload",
           "dialog_right_button")
}

const SIDES: [&str; 2] = ["a", "b"];
const PLANES: [&str; 4] = ["a", "b", "hits", "pixels"];

/// Translate a dev-control recording to portable steps. Selectors must map
/// explicitly to stable IDs. Raw input, masked fields and IME are not guessed.
pub fn recorded_steps(events: &Value, selectors: &Value) -> Result<Value, String> {
    let events = crate::dev_control::replay_lines(events, &[]).map_err(|_| "invalid dev-control replay")?;
    let mut previous = 0;
    let mut steps = vec![];
    for (index, (t, method, mut params)) in events.into_iter().enumerate() {
        let t = t.round() as u64;
        if !matches!(method.as_str(), "click" | "hover" | "scroll" | "type" | "key")
            || params["masked"] == true || params["ime"] == true
            || params["text"] == crate::dev_control::MASKED
            || params.get("unit").is_some_and(|v| v != "px" && v != "pixels")
            || ["repeat", "count"].iter().any(|k| params.get(k).is_some_and(|n| n != 1)) {
            return Err(format!("unsupported recorded event {index}"));
        }
        if let Some(into) = params.get("into") {
            let name = string(selectors, into.as_str().ok_or("invalid field ID")?)
                .map_err(|_| format!("unmapped field at event {index}"))?;
            params["focused_target"] = json!(name);
        }
        let mode = if let Some(selector) = params.get("selector") {
            if !matches!(method.as_str(), "click" | "hover" | "scroll") {
                return Err("targeted typing needs an explicit focus step".into());
            }
            let name = string(selectors, selector.as_str().ok_or("invalid selector")?)
                .map_err(|_| format!("unmapped selector at event {index}"))?;
            params["target"] = json!(name);
            "semantic"
        } else if matches!(method.as_str(), "type" | "key") { "semantic" } else { "spatial" };
        let verb = if method == "hover" { "move" } else { method.as_str() };
        steps.push(json!({"id":format!("recorded-{}",index+1),"mode":mode,
            "dt_ms":t-previous,"method":verb,"params":params}));
        previous = t;
    }
    Ok(Value::Array(steps))
}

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
    inspection: Option<inspection::Inspection>,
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
            width: 0, height: 0, dpr: 1., interactive: false, inspection: None,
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
        if let Some(recording) = self.case.get("recording") {
            if self.case.get("steps").is_some() { return Err("choose steps or recording".into()); }
            let steps = recorded_steps(recording, &self.case["selectors"])?;
            self.case.as_object_mut().ok_or("invalid case")?.remove("recording");
            self.case["steps"] = steps;
        }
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
        self.enable_inspection()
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
            let button = button_name(p)?;
            if button == "right" {
                let id = string(step, "id")?;
                if mode != "spatial" || !matches!(method, "click" | "down" | "up") {
                    return Err(format!("{id} right button requires spatial click, down or up"));
                }
                if !self.pair[i].capabilities().contains(&POINTER_RIGHT) {
                    return Err(format!("{id} {} missing capability {POINTER_RIGHT} for right {method}", SIDES[i]));
                }
            }
            let (x, y) = if mode == "semantic" {
                let name = string(p, "target")?;
                let list = self.pair[i].targets();
                let mut found = list.iter().filter(|t| t.name == name);
                let alias = self.pair[i].alias(name);
                let (name,t) = match (found.next(),&alias) {
                    (Some(t),None) => (name,t),
                    (None,Some((owner,t))) => (owner.as_str(),t),
                    (Some(_),Some(_)) => return Err(format!("ambiguous target {name}")),
                    _ => return Err(format!("{} missing target {name}", SIDES[i])),
                };
                let [x, y, w, h] = t.clipped;
                if found.next().is_some() || list.iter().filter(|item| item.widget == t.widget).count() != 1
                    || !t.clipped.iter().all(|v| v.is_finite()) || w <= 0. || h <= 0. {
                    return Err(format!("ambiguous or clipped target {name}"));
                }
                let (x,y) = (x + w / 2., y + h / 2.);
                let kind = match method { "move" => "hover", "scroll" => "wheel", _ => "click" };
                let hit = self.pair[i].probe(x,y,kind);
                if hit["target"] != name || hit["widget"] != t.widget || hit["result"] == "unresolved" {
                    return Err(format!("{} target {name} is occluded or unresolved", SIDES[i]));
                }
                (x,y)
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
            return Ok(phases.iter().map(|&phase| {
                let mut event = json!({"kind":"pointer","phase":phase,"x":x,"y":y});
                // Keep the historical moved payload for left-button recordings.
                if phase != "moved" || button == "left" { event["button"] = json!(button); }
                event
            }).collect());
        }
        match method {
            "key" | "type" => {
                if let Some(name) = p.get("focused_target") {
                    if self.pair[i].observe()["interaction"]["focus"] != *name {
                        return Err("recorded field is not focused".into());
                    }
                }
                let mut events = Vec::new();
                if method == "type" && p["clear"] == true {
                    for key in ["Ctrl+A","Backspace"] {
                        for phase in ["down","up"] {
                            events.push(json!({"kind":"key","phase":phase,"key":key,"typed":false}));
                        }
                    }
                }
                let keys = if method == "key" {
                    vec![string(p, "key")?.to_owned()]
                } else {
                    let text = string(p,"text")?;
                    if text.len() > 512 || p["masked"] == true || text == crate::dev_control::MASKED {
                        return Err("unsupported or masked text".into());
                    }
                    text.chars().map(|c| c.to_string()).collect()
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
            "advance" if self.inspection.is_some() => {
                let dt=step["dt_ms"].as_u64().ok_or("missing duration")?;
                let tick=match p.get("tick_ms") {
                    None=>16,Some(v)=>v.as_u64().filter(|v|*v>0 && *v<=1000).ok_or("invalid tick_ms")?,
                };
                if dt.div_ceil(tick)>512 {return Err("truncated clock sequence".into());}
                let mut left=dt;
                let mut out=vec![];
                loop {
                    out.push(json!({"kind":"advance","dt_ms":left.min(tick)}));
                    left=left.saturating_sub(tick);
                    if left==0 {break;}
                }
                Ok(out)
            }
            "slot" if self.inspection.is_some() => Ok(vec![json!({"kind":"slot","selector":p["selector"],
                "operation":p["operation"],"value":p["value"]})]),
            _ => Err("unsupported method".into()),
        }
    }

    fn advance(&mut self, selected: [bool;2], dt: u64) -> Result<(),String> {
        for (i, active) in selected.into_iter().enumerate() {
            if active {
                self.clocks[i] = self.clocks[i].checked_add(dt).ok_or("clock overflow")?;
                self.pair[i].advance(dt)?;
            }
        }
        Ok(())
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
        if step["method"]!="advance" { self.advance(selected,dt)?; }
        if step["method"] == "wait" {
            let p = &step["params"];
            let path = string(p,"field")?;
            let expected = p.get("equals").ok_or("missing wait value")?;
            let mut left = p["timeout_ms"].as_u64().filter(|n| *n <= 60_000).ok_or("invalid timeout")?;
            while let Some(i) = (0..2).find(|&i| selected[i] && field(&self.pair[i].observe(),path) != Some(expected)) {
                if left == 0 { return Err(format!("{id} {} timeout waiting for {path}", SIDES[i])); }
                let tick = left.min(16);
                self.advance(selected,tick)?;
                left -= tick;
            }
        }
        for index in 0..n {
            let before = self.inspection.as_ref().map(|_| [self.pair[0].observe(),self.pair[1].observe()]);
            if step["method"]=="advance" {
                let tick=inputs[usize::from(!selected[0])][index]["dt_ms"].as_u64().ok_or("bad tick")?;
                self.advance(selected,tick)?;
            }
            for i in 0..2 {
                if selected[i] && !matches!(step["method"].as_str(),Some("wait"|"advance")) {
                    self.pair[i].input(&inputs[i][index]).map_err(|e| format!("{id} {} {e}", SIDES[i]))?;
                }
            }
            let safe = |i: usize| {
                let Some(event) = inputs[i].get(index) else { return Value::Null };
                match event["kind"].as_str() {
                    Some("key") if !matches!(event["key"].as_str(), Some("Enter" | "Escape" | "Tab" | "Ctrl+A" | "Backspace")) =>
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
            let t_ms = if side == "b" { self.clocks[1] } else { self.clocks[0] };
            let event = json!({"case_id":self.case["id"],"seq":seq,"step_id":id,"t_ms":t_ms,
                "clocks":self.clocks,"mode":step["mode"],"input":input,"a":a,"b":b});
            self.events.push(event);
            // The request alone cannot distinguish delivery from a guest silently
            // substituting a primary press. Keep the failed edge in the trace.
            for (key, observation) in [("a", &a), ("b", &b)] {
                let sent = &input[key];
                if sent["button"] == "right" {
                    let route = &observation["route"];
                    if route["button"] != "right" || route["phase"] != sent["phase"] {
                        return Err(format!("{id} {key} missing or mismatched right {} delivery (route.button/phase)",
                            sent["phase"].as_str().unwrap_or_default()));
                    }
                }
            }
            if side == "both" {
                // A step's expectation can explain an early mismatch (Enter
                // down), but only becomes an assertion at the final transition.
                let diff = evidence::difference(&a,&b,step, index+1 == n, seq, &input)?;
                if let Some(i)=&mut self.inspection {
                    if i.first_delivery.is_null() && !diff.is_null() {i.first_delivery=diff.clone();}
                }
                if self.first.is_null() { self.first = diff; }
            }
            if let Some(before)=before {
                self.sample(id,Some(before))?;
            }
        }
        Ok(())
    }

    fn execute(&mut self, req: &Value) -> Result<Value, String> {
        if req["version"] != 1 { return Err("unsupported request version".into()); }
        let op = string(req, "op")?;
        if op == "load" {
            let mut case=req["case"].clone();
            if let Some(option)=req.get("inspection") {
                if !case.is_object() {return Err("missing case".into());}
                case["inspection"]=option.clone();
            }
            self.load(case)?;
        } else if matches!(op, "reset" | "replay") {
            // A reset starts a new session. Old frame and event IDs cannot be reused.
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
            "action" => {
                let (step,side)=self.authorize(req)?;
                self.interactive=true;
                self.step(&step,&side)?;
            }
            "input" => {
                self.interactive = true;
                self.step(&req["step"], string(req, "side")?)?;
            }
            "probe" => {
                let points = req["points"].as_array().filter(|p| p.len() <= 4096).ok_or("invalid points")?;
                let before = [self.pair[0].observe(), self.pair[1].observe()];
                let mut probes = vec![];
                for p in points {
                    let kind = string(p, "kind")?;
                    let x = number(p, "x")?;
                    let y = number(p, "y")?;
                    probes.push(json!({"point":{"x":p["x"],"y":p["y"],"kind":kind},
                        "a":self.pair[0].inspect_point(x,y,kind),"b":self.pair[1].inspect_point(x,y,kind)}));
                }
                for (i,prev) in before.iter().enumerate() {
                    if self.pair[i].observe() != *prev { return Err("probe mutated guest".into()); }
                }
                if probes.iter().any(|p| SIDES.iter().any(|s| p[s]["result"] == "unresolved")) {
                    self.missing.push("unsupported probe".into());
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
        if request["version"]==1 && request["op"]=="capabilities" { return self.capabilities(); }
        let mut error=None;
        let probes = self.execute(&request).unwrap_or_else(|e| {
            if request["op"]=="action" && e.starts_with("denied") {
                error=Some(e);
                return Value::Null;
            }
            if self.missing.len() < 32 { self.missing.push(e); }
            Value::Null
        });
        let variant = |k: &str| {
            let v = &self.case[k];
            json!({"implementation":v["implementation"],"revision":v["revision"],"defect":v["defect"]})
        };
        let mut report = json!({"version":1,"case_id":self.case["id"],"position":self.position,
            "total":self.case["steps"].as_array().map_or(0,Vec::len),"width":self.width,"height":self.height,
            "dpr":self.dpr,"events":self.events,"first":self.first,"probes":probes,
            "clocks":self.clocks,"component":self.case["component"],"seed":self.case["seed"],
            "fixture_revision":self.case["fixture"]["revision"],"locale":self.case["locale"],
            "viewport":{"width":self.case["viewport"]["width"],"height":self.case["viewport"]["height"],
                "dpr":self.case["viewport"]["dpr"]},"interactive":self.interactive,
            "variants":{"a":variant("a"),"b":variant("b")}});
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
        self.inspection_report(&mut report);
        if self.first.is_null() && self.missing.is_empty() && !self.interactive
            && self.position > 0 && report["position"] == report["total"] {
            let difference = if report["hits"]["changed"] != 0 {
                let example = &report["hits"]["examples"][0];
                Some(("hits", example["a"].clone(), example["b"].clone()))
            } else if report["pixels"]["changed"] != 0 {
                Some(("pixels", report["pixels"]["frame_ids"][0].clone(), report["pixels"]["frame_ids"][1].clone()))
            } else { None };
            if let Some((field,a,b)) = difference {
                let last = &self.events[self.events.len()-1];
                self.first = json!({"step_id":last["step_id"],"seq":last["seq"],"field":field,
                    "expected":"equal","a":a,"b":b,"input":last["input"],"at":"final_capture"});
                report["first"] = self.first.clone();
            }
        }
        report["status"] = json!(if !self.missing.is_empty() { "incomplete" }
            else if !self.first.is_null() { "fail" }
            else if self.interactive || report["position"] != report["total"] { "incomplete" }
            else { "pass" });
        report["missing"] = json!(self.missing);
        if let Some(reason)=error {
            report["status"]=json!("incomplete");
            report["missing"]=json!([reason]);
        }
        if let Some(seq) = self.first["seq"].as_u64() {
            let at = seq.saturating_sub(1) as usize;
            report["trace"] = json!(&self.events[at.saturating_sub(3)..self.events.len().min(at+4)]);
        }
        report
    }
}

#[cfg(test)]
mod tests;
