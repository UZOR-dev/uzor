//! Optional single-window Uzor Framework canvas for inspecting and repairing
//! shaft spacing. The same Editor receives pointer commits and app-command.
//! The URX camera projects drawing guides and resolves their hit targets.

use crate::editor::{Command, Editor, Proposal};
use crate::urx::Viewport;
use crate::{Edit, MeshId, Revision};
use serde::Deserialize;
use serde_json::{json, Value};
use uzor::a11y::{A11yNode, A11yRole, A11yTree};
use uzor::input::{KeyCode, MouseButton};
use uzor::layout::docking::DockPanel;
use uzor::Rect;
use uzor_framework::handle::{App, IntentCx, OverlayCx, PanelCx};
use uzor_framework::types::bus::{KeyInput, KeyState, PointerInput};
use uzor_framework::types::intent::{Intent, UnhandledInput, WindowIntent};
use uzor_framework::types::overlay_model::OverlayModel;
use uzor_framework::types::spec::{PanelHome, Spec};
use uzor_framework::types::window::Point;
use uzor_framework::WindowId;

#[derive(Clone, Debug)]
pub struct Axes;
impl DockPanel for Axes {
    fn title(&self) -> &str { "Shaft spacing" }
    fn type_id(&self) -> &'static str { "shaft-spacing" }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Empty {}

impl Spec for Axes {
    type Panel = Self;
    type Action = Empty;
    type Overlay = Empty;
    fn decode_panel(_: PanelHome, key: &str) -> Option<Axes> {
        (key == "shaft-spacing").then_some(Axes)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    base: Revision,
    command: Command,
}

struct Drag {
    base: Revision,
    proposal: Proposal,
    origin: [f32; 2],
    armed: bool,
}

pub struct Inspector {
    editor: Editor,
    view: Viewport,
    bounds: Rect,
    window: Option<WindowId>,
    drag: Option<Drag>,
    radius_px: f32,
}

impl Inspector {
    pub fn new(editor: Editor, view: Viewport, radius_px: f32) -> Self {
        Self { editor, view, bounds: Rect::default(), window: None, drag: None, radius_px }
    }

    pub fn editor(&self) -> &Editor { &self.editor }
    pub fn viewport(&self) -> Viewport { self.view }

    fn position(&self, mm: [f64;2]) -> Option<Point> {
        let [x,y] = self.view.project(mm)?;
        Some(Point::new(self.bounds.x + f64::from(x), self.bounds.y + f64::from(y)))
    }

    fn handles(&self) -> Vec<(Proposal, Point)> {
        let model = self.editor.model();
        model.revision().design.meshes.iter().filter_map(|m| {
            let p = model.proposal(m.id).ok()?;
            Some((p,self.position(p.current_mm)?))
        }).collect()
    }

    fn hit(&self, local: [f32;2]) -> Option<Proposal> {
        let model = self.editor.model();
        let id = self.view.pick(model.revision(), local, self.radius_px)?;
        let mut items = model.revision().design.meshes.iter().filter(|m| m.driven == id);
        let first = items.next()?;
        let mesh = if items.next().is_some() {
            let selected = self.editor.selection()?;
            if model.mesh(selected).ok()?.0.driven != id { return None; }
            selected
        } else { first.id };
        model.proposal(mesh).ok()
    }

    fn local(&self, pos: Point) -> [f32; 2] {
        [(pos.x - self.bounds.x) as f32, (pos.y - self.bounds.y) as f32]
    }

    fn pointer(&mut self, input: PointerInput) {
        match input {
            PointerInput::Down { pos, button: MouseButton::Left, .. } => {
                let origin = self.local(pos);
                self.drag = self.hit(origin).map(|proposal| Drag {
                    proposal, origin, base: self.editor.model().revision().clone(), armed: false,
                });
            }
            PointerInput::Moved { pos, .. } => {
                let [x,y] = self.local(pos);
                if let Some(d) = &mut self.drag {
                    d.armed |= (x-d.origin[0]).hypot(y-d.origin[1]) > 1.0;
                }
            }
            PointerInput::Up { pos, button: MouseButton::Left, .. } => {
                let Some(d) = self.drag.take() else { return };
                let point = self.local(pos);
                let p = d.proposal;
                let mesh = p.mesh;
                let Some(target) = self.view.project(p.proposed_mm) else { return };
                let action = if d.armed {
                    if self.hit(point).is_some_and(|h| h.occurrence != p.occurrence)
                        || (point[0]-target[0]).hypot(point[1]-target[1]) > self.radius_px {
                        return;
                    }
                    Command::Align { mesh }
                } else if self.hit(point).is_some_and(|h| h.mesh == mesh) {
                    Command::Select { mesh }
                } else { return };
                // Any failure is atomic, including a revision change during capture.
                let _ = self.editor.execute(&d.base, action);
            }
            PointerInput::Left | PointerInput::Cancelled => self.drag = None,
            _ => {}
        }
    }

    fn proposal(&self) -> Option<Proposal> {
        if let Some(drag) = &self.drag { return Some(drag.proposal); }
        self.editor.model().proposal(self.editor.selection()?).ok()
    }

    // The selected mate identifies its driver definition, including all
    // repeated occurrences of that part. A held key cannot repeat an edit.
    fn key(&mut self, key: KeyInput) {
        if key.state != KeyState::Down { return; }
        let model = self.editor.model();
        let command = match key.code {
            KeyCode::Escape => { self.drag = None; return; }
            KeyCode::Z if key.mods.ctrl || key.mods.meta => Command::Undo,
            KeyCode::Plus | KeyCode::Minus if self.drag.is_none() => {
                let Some(mesh) = self.editor.selection() else { return };
                let Ok((link,_)) = model.mesh(mesh) else { return };
                let Ok((_, gear)) = model.axis(link.driver) else { return };
                let delta = if key.code == KeyCode::Plus { 1 } else { -1 };
                let Some(teeth) = gear.teeth.checked_add_signed(delta) else { return };
                Command::Edit { changes: vec![Edit::SetTeeth { part: gear.id, teeth }] }
            }
            _ => return,
        };
        let base = model.revision().clone();
        self.drag = None;
        let _ = self.editor.execute(&base, command);
    }

    fn state(&self) -> Value {
        let model = self.editor.model();
        json!({
            "revision":model.revision().number, "conflicts":model.report().conflicts,
            "selection":self.editor.selection(), "dragging":self.drag.is_some(),
            "proposal":self.proposal(), "commands":self.editor.journal().commands.len()
        })
    }

    fn label(mesh: MeshId) -> String { format!("mesh-{}-{}", mesh.assembly.0,mesh.mesh) }
}

impl App for Inspector {
    type Spec = Axes;

    fn overlay_model(&self, _: WindowId, id: Empty) -> OverlayModel { match id {} }
    fn overlay_body(&mut self, _: &mut OverlayCx<'_, Axes>) {}

    fn intent(&mut self, intent: Intent<Axes>, cx: &mut IntentCx<'_, Axes>) {
        match intent {
            Intent::Window(WindowIntent::Opened { win, .. }) if self.window.is_none() => {
                self.window = Some(win);
                uzor_framework::host::mount_canvas(cx, win, Axes);
            }
            Intent::Window(WindowIntent::FocusChanged { win, focused:false })
                if Some(win) == self.window => self.drag = None,
            Intent::Unhandled(UnhandledInput::Pointer { win, pointer })
                if Some(win) == self.window => self.pointer(pointer),
            Intent::Unhandled(UnhandledInput::Key { win, key })
                if Some(win) == self.window => self.key(key),
            _ => {}
        }
    }

    fn panel(&mut self, cx: &mut PanelCx<'_, Axes>) {
        if Some(cx.window) != self.window || cx.rect.height <= 0.0 { return; }
        if cx.rect != self.bounds { self.drag = None; }
        self.bounds = cx.rect;
        self.view.size_px = [cx.rect.width as f32, cx.rect.height as f32];
        self.view.camera.aspect = (cx.rect.width / cx.rect.height) as f32;
        let theme = &cx.tokens.semantic;
        let r = &mut *cx.render;
        r.save();
        r.set_font("13px sans-serif");
        r.set_stroke_width(1.5);
        let model = self.editor.model();
        for axis in &model.revision().design.occurrences {
            let Ok((_, part)) = model.axis(axis.id) else { continue };
            let radius = part.module_mm * f64::from(part.teeth) * 0.5;
            r.set_stroke_color(&theme.border_strong.to_css());
            r.begin_path();
            let mut start = true;
            for k in 0..=96 {
                let t = std::f64::consts::TAU * f64::from(k) / 96.0;
                if let Some(p) = self.position([
                    axis.center_mm[0] + radius*t.cos(), axis.center_mm[1] + radius*t.sin(),
                ]) {
                    if start { r.move_to(p.x,p.y); } else { r.line_to(p.x,p.y); }
                    start = false;
                } else { start = true; }
            }
            r.stroke();
            if let Some(p) = self.position(axis.center_mm) {
                r.set_fill_color(&theme.text_primary.to_css());
                r.fill_text(&format!("{}T",part.teeth), p.x+12.0, p.y-12.0);
            }
        }
        let radius = f64::from(self.radius_px);
        for (p, point) in self.handles() {
            let active = self.proposal().is_some_and(|s| s.mesh == p.mesh);
            let tint = if active { &theme.accent_default } else { &theme.text_secondary };
            r.set_fill_color(&tint.to_css());
            r.begin_path();
            r.arc(point.x,point.y,radius,0.0,std::f64::consts::TAU);
            r.fill();
            if active {
                if let Some(target) = self.position(p.proposed_mm) {
                    r.set_stroke_color(&theme.accent_default.to_css());
                    r.begin_path();
                    r.move_to(point.x,point.y);
                    r.line_to(target.x,target.y);
                    r.stroke();
                    r.begin_path();
                    r.arc(target.x,target.y,radius+2.0,0.0,std::f64::consts::TAU);
                    r.stroke();
                    r.fill_text(&format!("{:+.4} mm",p.residual_mm),target.x+8.0,target.y+26.0);
                }
            }
        }
        if let Some(p) = self.proposal() {
            if let Ok((_, row)) = model.mesh(p.mesh) {
                r.set_fill_color(&theme.text_primary.to_css());
                r.fill_text(&format!(
                    "Mesh {}   {:.4} mm / {:.4} mm    + / − driver teeth    Ctrl+Z undo",
                    p.mesh.mesh, row.actual_mm, row.required_mm,
                ),cx.rect.x+12.0,cx.rect.y+24.0);
            }
        }
        r.restore();
    }

    fn automation_state(&self) -> Option<String> { Some(self.state().to_string()) }

    fn automation_nodes(&self, win: WindowId, tree: &mut A11yTree) {
        if Some(win) != self.window { return; }
        let r = f64::from(self.radius_px);
        for (p, point) in self.handles() {
            let bounds = Rect::new(point.x-r,point.y-r,2.0*r,2.0*r);
            tree.push(A11yNode::new(Self::label(p.mesh), A11yRole::Slider,
                format!("Axis {}", p.occurrence.occurrence), bounds)
                .with_value(format!("{} mm",p.residual_mm)));
        }
    }

    fn dev_methods(&self) -> Vec<(String, bool)> {
        vec![("mesh-report".into(), true), ("edit-log".into(), true), ("app-command".into(), false)]
    }

    fn dev_rpc(&self, method: &str, _: &Value) -> Option<Result<Value,String>> {
        let data = match method {
            "mesh-report" => serde_json::to_value(self.editor.model().report()),
            "edit-log" => serde_json::to_value(self.editor.journal()),
            _ => return None,
        };
        Some(data.map_err(|e| e.to_string()))
    }

    fn automation_command(&mut self, cmd: &Value) -> Option<Result<Value,String>> {
        Some(serde_json::from_value::<Request>(cmd.clone()).map_err(|e| e.to_string()).and_then(|op| {
            self.editor.execute(&op.base, op.command).map_err(|e| json!(e).to_string())?;
            self.drag = None;
            Ok(self.state())
        }))
    }
}
