//! HUS paired guest surface. It deliberately has no product workspace dependency.
pub mod guest;
mod batch;
mod device;
mod export;
pub use export::replay;
mod input;
mod right;
mod view;
#[cfg(test)]
mod tests;

use guest::{Guest, Mount};
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use uzor::Rect;
use uzor_framework as fw;
use crate::page_app::{PageOverlay, PagePanel, PageSpec};
use input::{Lane, Pointer};

const PLAY_TIMER: u64 = 1;

/// Only the launcher selects file paths. Editing an open file and reloading
/// gives the new session its own copy of the complete versioned case.
pub enum Source {
    File(PathBuf),
    Embedded(Value),
}

impl Source {
    fn read(&self) -> Result<Value, String> {
        match self {
            Self::Embedded(case) => Ok(case.clone()),
            Self::File(path) => {
                let mut bytes = Vec::new();
                std::fs::File::open(path).map_err(|e| e.to_string())?.take(1_048_577)
                    .read_to_end(&mut bytes).map_err(|e| e.to_string())?;
                if bytes.len() > 1_048_576 { return Err("case exceeds 1 MiB".into()); }
                serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).map_err(|e| e.to_string())
            }
        }
    }

    fn label(&self) -> &str {
        match self {
            Self::File(p) => p.file_stem().and_then(|s| s.to_str()).unwrap_or("file"),
            Self::Embedded(case) => case["id"].as_str().unwrap_or("?"),
        }
    }
}

struct Session {
    id: String,
    device: device::Device,
    // Frozen once per mount. The current report and its IDs change on input.
    load_failure: Value,
    earliest: Value,
    guest: Box<dyn Guest>,
    source: Value,
    case: Value,
    viewport: [f64;2],
    report: Value,
    size: (u32,u32),
    manual: u64,
    next_delta_ms: u64,
    ids_only: bool,
    blurred: Option<&'static str>,
}

impl Session {
    fn new(open: &Mount, case: Value) -> Result<Self,String> {
        Self::mount(open,case,false)
    }

    fn mount(open:&Mount,mut case:Value,ids_only:bool)->Result<Self,String>{
        // Only the usable viewport can differ. The guest and viewer use
        // the same Framework translation for recording and seek IDs.
        let source=case.clone();
        let device = device::Device::apply(&mut case)?;
        let load = json!({"op":"load","case":case});
        if let Some(recording) = case.get("recording") {
            if case.get("steps").is_some() { return Err("choose steps or recording".into()); }
            let steps = fw::parity::recorded_steps(recording,&case["selectors"])?;
            case.as_object_mut().unwrap().remove("recording");
            case["steps"] = steps;
        }
        if case["version"] != 1 || !case["id"].is_string() || !case["steps"].is_array() {
            return Err("expected a v1 case with id and steps".into());
        }
        let viewport = device.size();
        let mut session = Self {
            id:device::identity(), device, load_failure:Value::Null, earliest:Value::Null,
            guest:open()?,source,case, viewport, report:Value::Null, size:(0,0),
            manual:0, next_delta_ms:0, ids_only, blurred:None,
        };
        session.execute(load)?;
        session.ids_only=false;
        if session.position()!=0 || !session.report["a"].is_object() || !session.report["b"].is_object() {
            return Err(format!("cannot mount pair: {}",session.report["missing"]));
        }
        session.load_failure=session.failure_at("load");
        Ok(session)
    }

    fn failure_at(&self,phase:&str)->Value {
        if !self.earliest.is_object() {return Value::Null;}
        json!({"phase":phase,"position":self.position(),"first":self.earliest,
            "frame_ids":self.report["pixels"]["frame_ids"]})
    }

    fn execute(&mut self, mut cmd: Value) -> Result<(),String> {
        cmd["version"] = 1.into();
        if self.ids_only { cmd["images"]=false.into(); }
        let reset = matches!(cmd["op"].as_str(),Some("reset"|"replay"));
        if let Err(why)=self.require_right(&cmd) {
            // No dispatch. Keep the previous position and planes inspectable.
            self.report["status"]="incomplete".into();
            self.report["missing"]=json!([why]);
            return Ok(());
        }
        let reply = self.guest.request(cmd)?;
        if reply["status"]=="incomplete" && !reply["a"].is_object() {
            return Err(format!("guest rejected command: {}",reply["missing"]));
        }
        let total = self.case["steps"].as_array().unwrap().len() as u64;
        if reply["version"] != 1 || reply["case_id"] != self.case["id"]
            || !reply["position"].as_u64().is_some_and(|at|at<=total) || reply["total"]!=total {
            return Err(guest::missing_reason(&reply).unwrap_or_else(||"incompatible or rejected v1 report".into()));
        }
        self.size = guest::dimensions(&reply).map_err(|why|guest::missing_reason(&reply).unwrap_or(why))?;
        self.report = reply;
        if guest::missing_reason(&self.report).is_some() {
            self.report["status"]="incomplete".into();
        }else if let Err(why)=right::verify(&self.case["steps"].as_array().unwrap()[..self.position()],
                                              &self.report["events"]) {
            self.report["status"]="incomplete".into();
            self.report["missing"]=json!([why]);
        }
        self.observe_difference(reset);
        if reset { self.manual = 0; self.next_delta_ms = 0; self.blurred = None; }
        Ok(())
    }

    fn position(&self) -> usize { self.report["position"].as_u64().unwrap_or(0) as usize }
    fn total(&self) -> usize { self.report["total"].as_u64().unwrap_or(0) as usize }

    // Framework reports the expectation even when the mismatch precedes
    // the assertion. Keep compatibility with earlier v1 adapters.
    fn step_expectation(&self) -> Option<&Value> {
        let first = &self.report["first"];
        if first["has_expectation"]==true { return first.get("expected"); }
        let step = self.case["steps"].as_array()?.iter().find(|step|step["id"]==first["step_id"])?;
        step["expect"].get(first["field"].as_str()?)
    }

    fn replay_to(&mut self, n: usize) -> Result<(),String> {
        if n == 0 { return self.execute(json!({"op":"reset"})); }
        let id = self.case["steps"][n-1]["id"].as_str().ok_or("missing checkpoint")?;
        self.execute(json!({"op":"replay","until":id}))
    }

    fn observe_difference(&mut self, reset:bool) {
        let r = &self.report;
        if reset && self.earliest["seq"]!=0 { self.earliest = Value::Null; }
        let event = r["events"].as_array().and_then(|v|v.last());
        let seq = event.and_then(|e|e["seq"].as_u64()).unwrap_or(0);
        let initial = self.earliest["seq"].as_u64().unwrap_or(u64::MAX);
        if let Some(first) = r["first"]["seq"].as_u64().filter(|n|*n < initial) {
            self.earliest = r["first"].clone();
            if first < seq { return; }
        }
        if self.earliest["seq"].as_u64().is_some_and(|n| n <= seq) { return; }
        let (field,a,b) = if r["hits"]["changed"].as_u64().unwrap_or(0)>0 {
            let e = &r["hits"]["examples"][0];
            ("hits",&e["a"],&e["b"])
        } else if r["pixels"]["changed"].as_u64().unwrap_or(0)>0 {
            let ids = &r["pixels"]["frame_ids"];
            ("pixels",&ids[0],&ids[1])
        } else if r["cells_a"].is_array() && r["cells_b"].is_array() && r["cells_a"]!=r["cells_b"] {
            ("cells",&r["cells_a"],&r["cells_b"])
        } else { return };
        let step = event.map_or_else(||json!("__load__"),|e|e["step_id"].clone());
        self.earliest = json!({"seq":seq,"step_id":step,"field":field,"a":a,"b":b,
            "t_ms":event.map_or(&self.case["initial_ms"],|e|&e["t_ms"]),
            "at":if seq==0 {"load"} else {"checkpoint"},"expected":"equal",
            "input":event.map(|e|&e["input"]),"point":if field=="hits" {r["hits"]["examples"].get(0)} else {None}});
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab { State, Events, Hits, Pixels }
impl Tab {
    fn id(self) -> &'static str {
        match self { Self::State=>"state", Self::Events=>"events", Self::Hits=>"hits", Self::Pixels=>"pixels" }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Select(usize), Inspect(Lane), Zoom(Lane), Link, Step, Play, Pause, Replay,
    Reset, First, Reload, Align, Seek(usize), Tab(Tab), Back, Next,
}

impl Action {
    fn id(self) -> String {
        match self {
            Self::Select(i) => format!("case/{i}"),
            Self::Inspect(l) => format!("inspect/{}",l.id()),
            Self::Zoom(l) => format!("zoom/{}",l.id()),
            Self::Seek(i) => format!("step/{i}"),
            Self::Tab(tab) => format!("tab/{}",tab.id()),
            Self::Link=>"link".into(), Self::Step=>"step".into(), Self::Play=>"play".into(),
            Self::Pause=>"pause".into(), Self::Replay=>"replay".into(), Self::Reset=>"reset".into(),
            Self::First=>"first".into(), Self::Reload=>"reload".into(),
            Self::Align=>"align".into(),
            Self::Back=>"back".into(), Self::Next=>"next".into(),
        }
    }
}

/// One viewer can be embedded in a HUS host or opened as the development binary.
pub struct Viewer {
    id: String,
    window: Option<fw::WindowId>,
    open: Mount,
    sources: Vec<Source>,
    index: usize,
    session: Session,
    playing: bool,
    armed: bool,
    tab: Tab,
    linked: bool,
    selected: Lane,
    offset: usize,
    zoom: [usize;2],
    panels: [Rect;2],
    controls: Vec<(Action,Rect)>,
    pointer: Pointer,
    problem: Option<String>,
    generation: u64,
    batch: Option<batch::Run>,
    last_batch: Value,
}

impl Viewer {
    pub fn new(open: Mount, sources: Vec<Source>) -> Result<Self,String> {
        let session = Session::new(&open, sources.first().ok_or("no cases")?.read()?)?;
        Ok(Self {
            id:device::identity(),window:None,
            open, sources, index:0, session, playing:false, armed:false, tab:Tab::State,
            linked:true, selected:Lane::A, offset:0, zoom:[0,1], panels:Default::default(),
            controls:vec![], pointer:Default::default(), problem:None, generation:1,
            batch:None, last_batch:Value::Null,
        })
    }

    pub fn config(&self) -> fw::RuntimeConfig {
        fw::RuntimeConfig {
            windows: vec![fw::WindowSpec::new("main", "Uzor HUS · Сравнение", fw::SizePx::new(1320,840))],
            tokens: uzor::tokens::Tokens::builtin(uzor::tokens::BuiltinSet::Dark),
            dark:true, tick:uzor::render::TickRate::Dirty, ..Default::default()
        }
    }

    fn open_case(&mut self, i: usize, restore: bool) -> Result<(),String> {
        // Swap only after a successful load. A half-written file must not
        // discard the last inspectable traces or replace their case identity.
        let mut staged = Session::new(&self.open, self.sources[i].read()?)?;
        if restore {
            let at = self.session.position();
            if at == self.session.total() && at != 0 {
                staged.execute(json!({"op":"replay"}))?;
            } else if at > 0 {
                let id = &self.session.case["steps"][at-1]["id"];
                let idx = staged.case["steps"].as_array().unwrap().iter().position(|s| &s["id"] == id)
                    .ok_or("checkpoint removed, select the case to start again")?;
                staged.replay_to(idx+1)?;
            }
        }
        self.install(i,staged);
        Ok(())
    }

    fn install(&mut self, i:usize, staged:Session) {
        self.playing = false;
        self.session = staged;
        self.generation += 1;
        self.index = i;
        self.pointer = Pointer::default();
        self.offset = 0;
        self.problem = None;
    }

    fn advance(&mut self) -> Result<(),String> {
        let at = self.session.position();
        self.session.execute(json!({"op":"step"}))?;
        self.offset = 0;
        if self.session.position() <= at || self.session.position() >= self.session.total()
            || guest::missing_reason(&self.session.report).is_some() {
            self.playing = false;
        }
        Ok(())
    }

    fn act(&mut self, action: Action) -> Result<(),String> {
        use Action::*;
        match action {
            Inspect(l) => self.selected = l,
            Zoom(l) => self.zoom[l as usize] = (self.zoom[l as usize]+1)%3,
            Align => self.zoom = [self.zoom[self.selected as usize];2],
            Link => self.linked = !self.linked,
            Tab(tab) => { self.tab = tab; self.offset = 0; }
            Back => self.offset = self.offset.saturating_sub(1),
            Next => self.offset = (self.offset+1).min(self.rows().saturating_sub(1)),
            _ => {
                self.playing = false;
                self.offset = 0;
                match action {
                    Select(i) => return self.open_case(i, false),
                    Reload => return self.open_case(self.index, true),
                    Play => {
                        if self.session.position() == self.session.total() {
                            self.session.execute(json!({"op":"reset"}))?;
                        }
                        self.advance()?;
                        self.playing = self.session.position()<self.session.total()
                            && guest::missing_reason(&self.session.report).is_none();
                    }
                    Pause => self.session.execute(json!({"op":"pause"}))?,
                    Replay => self.session.execute(json!({"op":"replay"}))?,
                    Step => self.advance()?,
                    Reset => self.session.execute(json!({"op":"reset"}))?,
                    Seek(n) => self.session.replay_to(n)?,
                    First => {
                        let r = &self.session.report;
                        let id = &r["first"]["step_id"];
                        if id.is_null() { return Ok(()); }
                        if let Some(n) = self.session.case["steps"].as_array().unwrap().iter()
                            .position(|s| &s["id"]==id) {
                            self.session.replay_to(n+1)?;
                        } else {
                            // A manual gesture has no case step to replay.
                            // Keep the live pair and reveal the exact event.
                            self.tab = self::Tab::Events;
                            self.offset = r["events"].as_array().and_then(|events| events.iter().rev()
                                .position(|e|e["seq"]==r["first"]["seq"])).ok_or("event unavailable")?;
                        }
                    }
                    _ => unreachable!(),
                }
                self.problem = None;
            }
        }
        Ok(())
    }

    fn record_error(&mut self, result: Result<(),String>) {
        if let Err(message) = result {
            self.playing = false;
            self.problem = Some(message);
        }
    }

    fn state(&self) -> Value {
        let r = &self.session.report;
        json!({
            "version":1,"case":r["case_id"],"generation":self.generation,
            "hus":self.evidence(),"earliest":self.session.earliest,"aligned":self.zoom[0]==self.zoom[1],
            "position":r["position"],"total":r["total"],"status":r["status"],
            "first":r["first"],"step_expectation":self.session.step_expectation(),
            "problem":self.problem,"playing":self.playing,"linked":self.linked,
            "selected":self.selected.id(),"capture":self.pointer.owner.map(|o|o.lane.id()),
            "tab":self.tab.id(),"manual":self.session.manual,"viewport":self.session.viewport,
            "clocks":r["clocks"],"next_delta_ms":self.session.next_delta_ms,
            "missing":r["missing"],"interactive":r["interactive"],
            "size":self.session.size,"layers":guest::LAYERS.map(|s|self.frame(s).is_some()),
            "panels":self.panels.map(rect),"a":r["a"],"b":r["b"]
        })
    }

    fn frame(&self, layer: &str) -> Option<&[u8]> {
        let (w,h) = self.session.size;
        self.session.guest.rgba(layer).filter(|b| b.len() == (w*h*4) as usize)
    }

    // Expose the guest planes at their original resolution, without the
    // preview transform, selection outlines or a second dispatch to the Lab.
    fn captured_report(&self, images:bool) -> Result<Value,String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let mut report = self.session.report.clone();
        if images {
            let (w,h) = self.session.size;
            let mut size = 0;
            let cells=report["capabilities"]["direct_cells"]==true
                && report["cells_a"].is_array() && report["cells_b"].is_array();
            let rgba=report["capabilities"]["offscreen_rgba"]==true;
            for layer in guest::LAYERS {
                let Some(pixels)=self.frame(layer) else {
                    if layer=="hits" && report["hits"]["changed"].as_u64().unwrap_or(0)>0 {
                        return Err("missing changed hit map".into());
                    }
                    // A declared cell screen has no raster. An RGBA-only
                    // adapter can expose A and B without derived heatmaps.
                    if cells || (rgba && matches!(layer,"hits"|"pixels")) {continue;}
                    return Err(guest::missing_reason(&report).unwrap_or_else(||format!("missing guest plane {layer}")));
                };
                let png = fw::offscreen::encode_rgba_png(pixels,w,h)?;
                size += png.len();
                if size > 45 << 20 { return Err("guest images exceed the v1 transport budget".into()); }
                report["images"][layer] = Value::String(STANDARD.encode(png));
            }
        }
        Ok(report)
    }
}

fn rect(r: Rect) -> [f64;4] { [r.x,r.y,r.width,r.height] }

impl fw::App for Viewer {
    type Spec = PageSpec;
    fn overlay_model(&self,_:fw::WindowId,id:PageOverlay) -> fw::OverlayModel { match id {} }
    fn overlay_body(&mut self,cx:&mut fw::OverlayCx<'_, PageSpec>) { match cx.id {} }

    fn panel(&mut self, cx: &mut fw::PanelCx<'_,PageSpec>) {
        // The timer owns advancement. Screenshots, layout passes and idle
        // repaints cannot dispatch a case step or reproduce a side effect.
        if self.playing != self.armed {
            self.armed = self.playing;
            let timer = if self.playing {
                fw::CadenceCmd::WakeAt {token:PLAY_TIMER, at:fw::Seconds(cx.time.now.0+0.65)}
            } else {
                fw::CadenceCmd::Cancel {token:PLAY_TIMER}
            };
            cx.out.command(fw::AppCommand::Cadence(timer));
        }
        self.draw(cx.rect, cx.render);
    }

    fn intent(&mut self, intent:fw::Intent<PageSpec>, cx:&mut fw::IntentCx<'_,PageSpec>) {
        use fw::{AppCommand, Intent, UnhandledInput, WindowIntent};
        if self.batch.is_some() && matches!(&intent, Intent::Unhandled(_)
            | Intent::Window(WindowIntent::FocusChanged{..})) {
            self.interrupt_batch("live input interrupted a pending run");
        }
        let (win,result) = match intent {
            Intent::Timer(PLAY_TIMER) if self.playing => {
                self.armed = false;
                let Some(window) = cx.view.windows.first() else { return; };
                (window.id,self.advance())
            }
            Intent::Window(WindowIntent::Opened{win,..}) => {
                self.window = Some(win);
                cx.command(AppCommand::Layout(fw::LayoutCmd::SetChrome{win,visible:false,height:0.}));
                cx.command(AppCommand::Layout(fw::LayoutCmd::OpenPanel{win,panel:PagePanel,at:fw::DockTarget::Root}));
                cx.command(AppCommand::Window(fw::WindowCmd::UnhandledPointer{win,all:true}));
                return;
            }
            Intent::Window(WindowIntent::FocusChanged{win,focused:false}) => (win,self.blur()),
            Intent::Window(WindowIntent::FocusChanged{win,focused:true}) => (win,self.refocus()),
            Intent::Unhandled(UnhandledInput::Pointer{win,pointer}) => (win,self.point(pointer)),
            Intent::Unhandled(UnhandledInput::Wheel{win,wheel}) => (win,self.wheel(wheel)),
            Intent::Unhandled(UnhandledInput::Key{win,key}) => (win,self.key(key)),
            Intent::Unhandled(UnhandledInput::Paste{win,text}) => (win,self.typed(&text)),
            _ => return,
        };
        self.record_error(result);
        cx.command(AppCommand::Cadence(fw::CadenceCmd::Invalidate {
            win,region:None,bits:uzor::render::InvalidateBits::ALL
        }));
    }

    fn automation_state(&self) -> Option<String> { Some(self.state().to_string()) }

    fn dev_methods(&self) -> Vec<(String,bool)> {
        vec![("hus-controls".into(),true),("hus-report".into(),true),
            ("hus-run-status".into(),true),("app-command".into(),false)]
    }

    fn dev_rpc(&self, method:&str,params:&Value) -> Option<Result<Value,String>> {
        Some(Ok(match method {
            "hus-run-status" => self.last_batch.clone(),
            "hus-report" => return Some(self.captured_report(params["images"]==true).map(|mut report|{
                if params["hus"]==true { report["hus"] = self.evidence(); }
                report
            })),
            "hus-controls" => json!({
                "panels":self.panels.map(rect),"viewport":self.session.viewport,
                "items":self.controls.iter().map(|(a,r)|json!({"id":a.id(),"rect":rect(*r)})).collect::<Vec<_>>(),
            }),
            _ => return None,
        }))
    }

    fn automation_command(&mut self, cmd:&Value) -> Option<Result<Value,String>> {
        Some((|| {
            let id = cmd["id"].as_str().ok_or("missing control id")?;
            if id=="hus-run-case" {return self.run_case(cmd);}
            if self.batch.is_some() {return Err("finish or cancel the pending hus-run-case first".into());}
            if id == "next-delta" {
                // This arms the next guest input only. It never advances a
                // guest or changes the recorded case by itself.
                self.session.next_delta_ms = cmd["dt_ms"].as_u64().filter(|n|*n<=86_400_000)
                    .ok_or("invalid dt_ms")?;
                return Ok(self.state());
            }
            if self.pointer.owner.is_some() { return Err("finish the active drag first".into()); }
            if id=="hus-load" {
                let case = &cmd["case"];
                if case.to_string().len()>1_048_576 { return Err("case exceeds 1 MiB".into()); }
                let session = Session::new(&self.open,case.clone())?;
                self.sources[self.index] = Source::Embedded(case.clone());
                self.install(self.index,session);
                return Ok(self.state());
            }
            let (action,_) = self.controls.iter().find(|(a,_)|a.id()==id).ok_or("control unavailable")?;
            self.act(*action)?;
            Ok(self.state())
        })())
    }
}
