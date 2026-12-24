//! Synthetic dialog. The canvas adapter receives unhandled events. The migrated
//! adapter binds to deliveries from the normal Framework widget coordinator.
mod layout;
mod inspection;
use super::{Guest, Target, number, string};
use crate::{self as fw, App, HeadlessHost, InputEvent, Intent, KeyInput, KeyState, PointerInput,
            UnhandledInput, WindowInput, WindowId, WindowIntent, dev_control};
use serde_json::{Value, json};
use uzor::input::{KeyCode, MouseButton, Sense};
use uzor::layout::docking::DockPanel;
use uzor::render::RenderContext;
use uzor::types::{Rect, WidgetId};
use uzor::ui::inspector::{InspectBox, Inspector};
use uzor::CursorIcon;

fn icon(name: Option<&str>) -> CursorIcon {
    match name {
        Some("value") => CursorIcon::Text,
        Some("drag") => CursorIcon::Grab,
        Some("list" | "popup" | "option" | "save" | "background") => CursorIcon::PointingHand,
        _ => CursorIcon::Default,
    }
}

#[derive(Clone, Debug)]
struct Panel;
impl DockPanel for Panel {
    fn title(&self) -> &str { "Settings" }
    fn type_id(&self) -> &'static str { "settings" }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Empty {}
struct Spec;
impl fw::Spec for Spec {
    type Panel = Panel;
    type Overlay = Empty;
    type Action = Empty;
    fn decode_panel(_: fw::PanelHome, _: &str) -> Option<Panel> { Some(Panel) }
}

#[derive(Default)]
struct Dialog {
    legacy: bool,
    defect: String,
    revision: String,
    theme: String,
    accent: String,
    value: u64,
    draft: String,
    replace: bool,
    clipboard: String,
    selected: i64,
    scroll: i64,
    popup: bool,
    background: u64,
    background_scroll: i64,
    slider: i64,
    saves: Vec<Value>,
    hover: Option<String>,
    pressed: Option<String>,
    capture: Option<String>,
    focus: Option<String>,
    origin: [f64; 2],
    size: [f64; 2],
    scene: Vec<Target>,
    parts: Vec<layout::Slot>,
    isolated: bool,
    motion_enabled: bool,
    motion_since: Option<u64>,
    motion: u64,
    now: u64,
    detailed: bool,
    inspector: Inspector,
    canvas_route: Option<Value>,
    canvas_icon: CursorIcon,
    key_received: bool,
}

impl Dialog {
    fn fixture(&mut self, f: &Value, theme: &str) -> Result<(), String> {
        let accent = string(f, "accent")?;
        if !matches!(theme, "light" | "dark") || accent.len() != 7 || !accent.starts_with('#')
            || !accent[1..].bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("unsupported theme or accent".into());
        }
        let value = f["value"].as_u64().filter(|v| *v <= 9999).ok_or("invalid numeric fixture")?;
        self.revision = string(f, "revision")?.to_owned();
        self.theme = theme.to_owned();
        self.accent = accent.to_owned();
        self.value = value;
        self.draft = value.to_string();
        Ok(())
    }

    // Independent canvas routing. The legacy guest has no coordinator widgets.
    // Only the ordinary unhandled intent can reach this adapter.
    fn canvas_input(&mut self, input: UnhandledInput) {
        let owner = self.capture.clone();
        let name = match &input {
            UnhandledInput::Pointer { pointer, .. } => {
                let (PointerInput::Moved { pos, .. } | PointerInput::Down { pos, .. }
                    | PointerInput::Up { pos, .. }) = pointer else { return };
                let hit = self.local_hit(pos.x, pos.y).map(|t| t.name.clone());
                let mut capture = owner.clone();
                if matches!(pointer, PointerInput::Moved { .. }) && self.pressed.as_deref() == Some("drag")
                    && (pos.x-self.origin[0]).hypot(pos.y-self.origin[1]) >= uzor::input::core::cook::DRAG_THRESHOLD_PX {
                    capture = Some("drag".into());
                }
                let name = capture.clone().or_else(|| hit.clone());
                if matches!(pointer, PointerInput::Up { .. }) { capture = None; }
                // The canvas owns its virtual cursor artwork within this guest.
                self.canvas_icon = capture.as_deref().or(hit.as_deref()).map(|n|self.cursor_for(n)).unwrap_or_default();
                self.canvas_route = Some(self.route(name.as_deref(), owner.as_deref()));
                self.pointer(pointer, name, capture);
                return;
            }
            UnhandledInput::Wheel { wheel, .. } => {
                let name = owner.clone().or_else(|| self.canvas_hit(wheel.pos.x, wheel.pos.y, true).map(|t| t.name.clone()));
                self.wheel(wheel,name.as_deref());
                name
            }
            UnhandledInput::Key { key, .. } => {
                self.key_received = true;
                self.canvas_route = Some(self.route(self.focus.as_deref(), None));
                self.key(key);
                return;
            }
            _ => return,
        };
        self.canvas_route = Some(self.route(name.as_deref(),owner.as_deref()));
    }

    fn local_hit(&self, x: f64, y: f64) -> Option<&Target> {
        self.canvas_hit(x,y,false)
    }

    fn canvas_hit(&self,x:f64,y:f64,wheel:bool) -> Option<&Target> {
        self.scene.iter().rev().find(|t| {
            if wheel && t.name=="shield" && self.defect=="wheel_leak" { return false; }
            let [l, top, w, h] = t.clipped;
            Rect::new(l, top, w, h).contains(x, y)
        })
    }

    fn route(&self, name: Option<&str>, capture: Option<&str>) -> Value {
        let target = self.scene.iter().find(|t| Some(t.name.as_str()) == name);
        let blocked = name == Some("shield");
        json!({"target":name,"widget":target.map(|t| &t.widget),
            "layer":target.map_or("unhandled",|t| t.layer.as_str()),"consumed":name.is_some(),
            "blocker":blocked.then_some("popup"),"capture":capture,
            "result":match name {
                Some("shield") => "blocked", Some("background") => "background",
                Some(_) => "hit", None => "unhandled"
            }})
    }

    fn key(&mut self, key: &KeyInput) {
        if key.state != KeyState::Down { return; }
        if key.code == KeyCode::Escape {
            self.popup = false;
            self.focus = None;
            self.hover = None;
        } else if self.focus.as_deref() == Some("value") {
            match key.code {
                KeyCode::Enter => {
                    let parsed = self.draft.parse::<u64>().unwrap_or(self.value);
                    self.value = if self.defect == "clamp20" { parsed.min(20) } else { parsed };
                    self.replace = true;
                }
                KeyCode::A if key.mods.ctrl => self.replace = true,
                KeyCode::Backspace => {
                    if self.replace { self.draft.clear(); } else { self.draft.pop(); }
                    self.replace = false;
                }
                _ => if let Some(text) = &key.text {
                    if self.replace { self.draft.clear(); self.replace = false; }
                    self.draft.extend(text.chars().filter(char::is_ascii_digit)
                        .take(4usize.saturating_sub(self.draft.len())));
                },
            }
        }
    }

    fn activate(&mut self, name: &str, y: f64) {
        match name {
            "value" => self.replace = true,
            "popup" => { self.popup = true; self.focus = Some("option".into()); self.hover = None; }
            "option" => { self.popup = false; self.focus = None; self.hover = None; }
            "save" => {
                let save = json!({"name":"save","value":self.value,"selected":self.selected});
                if self.motion_enabled { self.motion_since=Some(self.now);self.motion=0; }
                self.saves.push(save.clone());
                if self.defect == "double_save" { self.saves.push(save); }
            }
            "list" => {
                let row=((y as i64 - 106 + self.scroll) / 22).clamp(0,99);
                if self.parts.iter().any(|s|s.row==Some(row) && s.enabled) { self.selected=row; }
            }
            "background" => self.background += 1,
            _ => {}
        }
    }

    fn pointer(&mut self, pointer: &PointerInput, name: Option<String>, capture: Option<String>) {
        self.hover = name.clone();
        self.capture = capture;
        match pointer {
            PointerInput::Down { pos, button: MouseButton::Left, .. } => {
                self.origin = [pos.x, pos.y];
                self.pressed = name.clone();
                if name.as_deref() != Some("shield") { self.focus = name; }
            }
            PointerInput::Moved { pos, .. } if self.capture.is_some() => {
                self.slider = ((pos.x - 24.) / 198. * 100.).round().clamp(0., 100.) as i64;
            }
            PointerInput::Up { pos, button: MouseButton::Left, .. } => {
                if self.pressed.take() == name {
                    if let Some(n) = name { self.activate(&n, pos.y); }
                }
            }
            _ => {}
        }
    }

    fn wheel(&mut self, wheel: &fw::WheelInput, name: Option<&str>) {
        if let fw::WheelDelta::Pixels { y, .. } = wheel.delta {
            match name {
                Some("list") => self.scroll = (self.scroll + y.round().clamp(-2200.,2200.) as i64).clamp(0,2092),
                Some("background") => self.background_scroll = (self.background_scroll
                    + y.round().clamp(-1000., 1000.) as i64).clamp(0, 1000),
                _ => {}
            }
        }
    }

    fn clear(&mut self) {
        self.pressed = None;
        self.capture = None;
        self.focus = None;
        self.hover = None;
        self.popup = false;
    }

}

impl App for Dialog {
    type Spec = Spec;
    fn overlay_model(&self, _: WindowId, id: Empty) -> fw::OverlayModel { match id {} }
    fn overlay_body(&mut self, _: &mut fw::OverlayCx<'_, Spec>) {}
    fn intent(&mut self, i: Intent<Spec>, cx: &mut fw::IntentCx<'_, Spec>) {
        match i {
            Intent::Window(WindowIntent::Opened { win, .. }) => fw::host::mount_canvas(cx, win, Panel),
            Intent::Unhandled(event) if self.legacy => self.canvas_input(event),
            Intent::Unhandled(UnhandledInput::Key { key, .. }) => {
                self.key_received = true;
                self.key(&key);
            }
            _ => {}
        }
    }
    fn panel(&mut self, cx: &mut fw::PanelCx<'_, Spec>) {
        self.compose();
        self.inspector.enabled = true;
        self.inspector.begin_frame();
        for target in &self.scene {
            let [x,y,w,h] = target.clipped;
            let rect = Rect::new(x,y,w,h);
            self.inspector.record(InspectBox::new(&target.widget, &target.layer, rect));
            if !self.legacy {
                let sense = if target.name == "drag" { Sense::click_and_drag() } else { Sense::click() };
                let id = WidgetId::from(target.widget.clone());
                let sense = if target.name=="shield" && self.defect=="wheel_leak" { sense } else { sense.with_scroll() };
                cx.widgets.coord.register(id.clone(), rect, sense);
                cx.widgets.coord.set_widget_cursor(&id, self.cursor_for(&target.name));
            }
        }
        self.draw(cx.render);
    }
    fn automation_state(&self) -> Option<String> {
        let mut snapshot=json!({"value":self.value,"draft":self.draft,"selected":self.selected,
            "revision":self.revision,"theme":self.theme,"accent":self.accent,"slider":self.slider,
            "background":self.background,"background_scroll":self.background_scroll,
            "clipboard_empty":self.clipboard.is_empty()});
        if self.detailed {
            snapshot["motion"]=json!(self.motion);
            snapshot["isolated"]=json!(self.isolated);
        }
        Some(snapshot.to_string())
    }
}

struct Instance {
    host: HeadlessHost<Spec, Dialog>,
    composition: uzor_render_urx::UrxRenderContext,
    win: WindowId,
    route: Value,
    cursor: Option<crate::automation::CursorFrame>,
}

pub(super) fn guest(c: &Value, side: &str) -> Result<Box<dyn Guest>, String> {
    if c["component"] != "settings" || c["fonts"] != "uzor-default" || c["locale"] != "en" {
        return Err("unsupported component, font set or locale".into());
    }
    let variant = &c[side];
    let legacy = match string(variant, "implementation")? {
        "legacy" if variant["revision"] == "legacy-1" => true,
        "framework" if variant["revision"] == "framework-1" => false,
        _ => return Err("unknown implementation or revision".into()),
    };
    let defect = string(variant, "defect")?;
    if !matches!(defect, "none" | "clamp20" | "double_save" | "leak" | "shift" |
        "clip_1px" | "shift_1px" | "hit_1px" | "cursor" | "duplicate" | "wheel_leak" |
        "miss_transition" | "dead_row") {
        return Err("unknown defect".into());
    }
    let v = &c["viewport"];
    let size = [number(v, "width")?, number(v, "height")?];
    let dpr = number(v, "dpr")?;
    let mut dialog = Dialog { legacy, defect:defect.into(), size, slider:45,
        motion_enabled:c["fixture"]["motion"]==true, now:c["initial_ms"].as_u64().unwrap_or_default(),
        detailed:c["inspection"].is_object() || c["inspection"]==true, ..Default::default() };
    dialog.fixture(&c["fixture"], string(c, "theme")?)?;
    let route = dialog.route(None, None);
    let (mut host, _) = HeadlessHost::new(dialog, fw::RuntimeConfig::default());
    let win = host.open_window(fw::SizePx::new((size[0]*dpr).round() as u32, (size[1]*dpr).round() as u32), dpr);
    host.advance(c["initial_ms"].as_u64().unwrap_or_default() as f64 / 1000.);
    host.runtime_mut().presentation_cursor(win, Some(true));
    host.automation_input(win, InputEvent::Window(WindowInput::Focused(true)));
    host.advance(0.);
    host.runtime_mut().record_routes();
    let composition = uzor_render_urx::UrxRenderContext::new(dpr);
    let mut guest = Instance { host, composition, win, route, cursor:None };
    guest.repaint()?;
    Ok(Box::new(guest))
}

fn decode(e: &Value) -> Result<InputEvent, String> {
    if e["kind"] == "pointer" {
        return super::pointer_input(e).map(InputEvent::Pointer);
    }
    if e["kind"] != "key" {
        return dev_control::parse_input_event(e).map_err(|e| e.message);
    }
    let key = string(e, "key")?;
    let state = if e["phase"] == "down" { KeyState::Down } else { KeyState::Up };
    let (code, mods, text) = if e["typed"] == true {
        let c = key.chars().next().filter(char::is_ascii_digit).ok_or("numeric keys only")?;
        (dev_control::code_for_char(c), Default::default(), Some(c.to_string()))
    } else {
        let chord = dev_control::parse_key(key).map_err(|_| "unknown key")?;
        (chord.code, chord.mods, chord.text)
    };
    Ok(InputEvent::Key(KeyInput { code, mods, text:if state==KeyState::Down { text } else { None }, state }))
}

impl Instance {
    fn repaint(&mut self) -> Result<(), String> {
        // An event may open a popup and receive another input at the same
        // timestamp. A cadence-limited request alone leaves stale registrations.
        let [w,h] = self.host.runtime().app().size;
        let dpr = self.host.dpr;
        self.composition.begin_frame((w*dpr).round() as u32, (h*dpr).round() as u32);
        self.host.paint_window(self.win, dpr, &mut self.composition).ok_or("lost guest window")?;
        let app = self.host.runtime().app();
        if app.scene.is_empty() { return Err("missing composed dialog".into()); }
        if !app.legacy {
            let widgets = self.host.runtime().widget_snapshot(self.win);
            for t in &app.scene {
                if widgets.iter().filter(|w| w.id.as_str() == t.widget).count() !=
                    app.scene.iter().filter(|s|s.widget==t.widget).count() {
                    return Err(format!("missing or ambiguous coordinator widget {}", t.name));
                }
            }
        }
        Ok(())
    }

    fn send(&mut self, input: InputEvent) -> Result<(), String> {
        let win = self.win;
        if !self.host.runtime_mut().presentation_cursor(win, None).0 {
            return Err("Uzor Dev cursor is disabled".into());
        }
        let pre = if self.host.runtime().app().detailed { self.preview(&input) } else { Value::Null };
        let d = self.host.runtime_mut().app_mut();
        let old_owner = d.capture.clone();
        let key_route = d.route(d.focus.as_deref(), None);
        d.key_received = false;
        d.canvas_route = None;
        self.host.automation_input(win, input.clone());
        self.host.advance(0.);
        let routes = self.host.runtime_mut().record_routes();
        let lifecycle = matches!(input, InputEvent::Window(_));
        if routes.truncated || (!lifecycle && routes.events.len() != 1) {
            return Err(format!("missing or truncated routes ({})", routes.events.len()));
        }
        let event = routes.events.first();
        self.cursor = self.host.runtime_mut().presentation_cursor(win, None).1;
        let captured = self.host.runtime().captured_widget(win);
        if matches!(input, InputEvent::Window(WindowInput::Focused(false))) && captured.is_some() {
            return Err("Framework retained capture after blur".into());
        }
        let d = self.host.runtime_mut().app_mut();
        let widget = event.and_then(|e| e.widget.as_ref());
        if matches!(&input,InputEvent::Key(k) if k.state == KeyState::Down) && !d.key_received {
            return Err("key did not reach guest".into());
        }
        let name = widget.and_then(|id| d.scene.iter().find(|t| t.widget == *id).map(|t| t.name.clone()));
        let capture = captured.and_then(|id| d.scene.iter().find(|t| t.widget == id).map(|t| t.name.clone()));
        let destination = old_owner.clone().or(name);
        self.route = match input {
            InputEvent::Window(WindowInput::Focused(focused)) => {
                if !focused { d.clear(); d.canvas_icon = CursorIcon::Default; }
                d.route(None, old_owner.as_deref())
            }
            InputEvent::Key(k) if k.state == KeyState::Up => d.route(None,None),
            _ if d.legacy => d.canvas_route.take().unwrap_or_else(|| d.route(None,None)),
            InputEvent::Key(_) => key_route,
            InputEvent::Pointer(p) => {
                let route = d.route(destination.as_deref(),old_owner.as_deref());
                d.pointer(&p, destination, capture);
                route
            }
            InputEvent::Wheel(w) => {
                d.wheel(&w,destination.as_deref());
                d.route(destination.as_deref(),old_owner.as_deref())
            }
            _ => return Err("unsupported input".into()),
        };
        if d.legacy {
            if let Some(frame) = &mut self.cursor { frame.icon = d.canvas_icon; }
        }
        if let Some((phase, MouseButton::Right)) = routes.pointer_edge(0) {
            self.route["button"] = json!("right");
            self.route["phase"] = json!(phase);
        }
        self.route["hops"] = json!(event.map(|e| &e.hops));
        self.route["content_widget"] = json!(widget);
        if d.detailed {
            if d.capture.is_some() && self.route["capture"].is_null() {
                self.route["capture"] = json!(d.capture);
            }
            let mut path:Vec<String>=event.into_iter().flat_map(|e|e.hops.iter().map(|s|s.to_string())).collect();
            if let Some(owner)=d.capture.as_deref().filter(|_|old_owner.is_none()) {
                path.push(format!("capture:{}",d.widget(owner)));
            }
            if lifecycle {path.push("window:focus".into());}
            self.route["path"] = json!(path);
            self.route["blocked"] = json!(!self.route["blocker"].is_null());
            self.route["candidates"] = pre["candidates"].clone();
            self.route["prediction"] = pre["target"].clone();
            for candidate in self.route["candidates"].as_array_mut().into_iter().flatten() {
                if d.capture.is_some() && candidate["selector"]!=json!(d.capture) {
                    candidate["rejection"]=json!("captured");
                }
            }
        }
        self.repaint()
    }
}

impl Guest for Instance {
    fn capabilities(&self) -> &'static [&'static str] {
        &["nodes","routes","frames","actions","slots","clock","probe","reset","selectors","effects",
          super::POINTER_RIGHT]
    }

    fn inspection(&self) -> Result<Value,String> { self.read_scene() }

    fn allowed_actions(&self) -> Vec<Value> { self.actions() }

    fn inspect_point(&self,x:f64,y:f64,kind:&str) -> Value { self.detail(x,y,kind) }

    fn alias(&self,name:&str) -> Option<(String,Target)> {
        let d=self.host.runtime().app();
        let slot=d.parts.iter().find(|p|p.row.is_some() && p.name==name && p.enabled && p.blocked.is_none())?;
        let mut t=d.scene.iter().find(|t|t.name=="list")?.clone();
        t.clipped=slot.visible;
        Some((t.name.clone(),t))
    }

    fn targets(&self) -> Vec<Target> { self.host.runtime().app().scene.clone() }

    fn probe(&self, x: f64, y: f64, kind: &str) -> Value {
        let rt = self.host.runtime();
        let d = rt.app();
        if !matches!(kind, "hover" | "click" | "drag" | "wheel") {
            return json!({"result":"unresolved","reason":"unsupported gesture"});
        }
        let hit = if d.legacy {
            d.canvas_hit(x,y,kind=="wheel")
        } else {
            let id=if kind=="wheel" { rt.scroll_hit(self.win,x,y) } else { rt.content_hit(self.win,x,y) };
            id.and_then(|id|d.scene.iter().find(|t|t.widget==id))
        };
        let owner = d.capture.as_deref();
        let mut answer = d.route(owner.or_else(|| hit.map(|t| t.name.as_str())), owner);
        // Geometric ancestry is diagnostic. Input ownership follows actual
        // coordinator z-order and may differ at a shared edge or during capture.
        answer["inspector"] = json!(d.inspector.chain(x,y).iter().map(|b| &b.id).collect::<Vec<_>>());
        answer
    }

    fn advance(&mut self, dt_ms: u64) -> Result<(), String> {
        self.host.advance(dt_ms as f64 / 1000.);
        let d=self.host.runtime_mut().app_mut();
        d.now=d.now.checked_add(dt_ms).ok_or("guest clock overflow")?;
        if let Some(start)=d.motion_since {
            let elapsed=d.now-start;
            d.motion=if elapsed>=32 { d.motion_since=None;64 }
                else if d.defect=="miss_transition" {0} else {elapsed*2};
            self.repaint()?;
        }
        Ok(())
    }

    fn input(&mut self, e: &Value) -> Result<(), String> {
        if e["kind"]=="slot" { return self.edit_slot(e); }
        if e["kind"]=="advance" { return Ok(()); }
        if e["kind"] == "reload" {
            let d = self.host.runtime_mut().app_mut();
            let theme = e["theme"].as_str().unwrap_or(&d.theme).to_owned();
            d.fixture(&e["fixture"], &theme)?;
            self.route = d.route(None, None);
            return self.repaint();
        }
        self.send(decode(e)?)
    }

    fn observe(&self) -> Value {
        let d = self.host.runtime().app();
        let state: Value = d.automation_state().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let overlays = if d.popup { vec!["popup"] } else { vec![] };
        json!({"window":self.win.get(),"route":self.route,"state":state,
            "interaction":{"hover":d.hover,"press":d.pressed,"focus":d.focus,"capture":d.capture,
                "cursor_icon":self.cursor.map(|c| format!("{:?}", c.icon)),
                "cursor_pressed":self.cursor.is_some_and(|c| c.pressed),
                "cursor":self.cursor.map(|c| json!({"x":c.point.x,"y":c.point.y,
                    "pressed":c.pressed,"icon":format!("{:?}", c.icon)})),
                "overlays":overlays,"scroll":d.scroll,"bounds":d.scene},
            "effects":{"items":d.saves,"counts":{"save":d.saves.len()}}})
    }

    fn paint(&self, ctx: &mut dyn RenderContext) { self.host.runtime().app().draw(ctx); }
}
