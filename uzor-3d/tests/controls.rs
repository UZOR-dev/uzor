#![cfg(feature = "controls")]

mod support;
use std::time::Duration;
use serde_json::{json, Value};
use support::*;
use uzor::input::{KeyCode, MouseButton};
use uzor_3d::controls::{Axes, Inspector};
use uzor_3d::editor::{Command, Editor, Journal};
use uzor_3d::urx::Viewport;
use uzor_3d::*;
use uzor_framework::automation::{self, AutoCmd, AutoReply, AutomationClient, AutomationPort};
use uzor_framework::types::bus::{InputEvent, KeyInput, KeyState, PointerInput};
use uzor_framework::types::window::{Point, SizePx};
use uzor_framework::{HeadlessHost, RuntimeConfig};
use uzor_urx_3d::{PerspectiveCamera, Vec3};

struct Session {
    host: HeadlessHost<Axes, Inspector>,
    port: AutomationPort,
    client: AutomationClient,
}

impl Session {
    fn open() -> Self {
        let mut d = build(3, 32.0).revision().design.clone();
        for (i,axis) in d.occurrences.iter_mut().enumerate() {
            axis.part = ID.part(if i == 1 { 12 } else { 20 });
            axis.center_mm = [(i as f64 - 1.0)*32.0, 0.0];
        }
        d.meshes[0].driver = ID.occurrence(75);
        d.meshes[0].driven = ID.occurrence(70);
        let view = Viewport {
            camera: PerspectiveCamera::new(Vec3::new(0.0,0.0,1.35), Vec3::ZERO, 1.6),
            size_px:[960.0,600.0], units_per_mm:0.02,
        };
        let app = Inspector::new(Editor::new(d,MODE).unwrap(),view,8.0);
        let (mut host, _) = HeadlessHost::new(app,RuntimeConfig::default());
        host.open_window(SizePx::new(960,600),1.0);
        host.advance(0.016);
        host.advance(0.016);
        let (client, port) = automation::channel();
        let mut result = Self {host, port, client};
        assert!(matches!(result.send(AutoCmd::Cursor {win:None, visible:Some(true)}),
            AutoReply::Cursor {enabled:true,..}));
        result
    }

    fn send(&mut self, cmd: AutoCmd) -> AutoReply {
        let job = self.client.call_async(cmd,Duration::from_secs(5));
        self.host.serve_automation(&self.port,0.016);
        automation::block_on(job).unwrap()
    }

    fn state(&mut self) -> Value {
        let AutoReply::State(Some(s)) = self.send(AutoCmd::AppState) else { panic!() };
        serde_json::from_str(&s).unwrap()
    }

    fn rpc(&mut self, method: &str, params: Value) -> Result<Value,String> {
        let reply = self.send(AutoCmd::DevRpc { method:method.into(), params });
        let AutoReply::DevRpc(Some(r)) = reply else { panic!("{reply:?}") };
        r
    }

    fn command(&mut self, op: Command) {
        let base = self.rpc("mesh-report", json!({})).unwrap()["revision"].clone();
        self.rpc("app-command", json!({"cmd":{"base":base, "command":op}})).unwrap();
    }

    fn event(&mut self, event: InputEvent) {
        let result = self.send(AutoCmd::Input { win:None, events:vec![event] });
        assert!(matches!(result,AutoReply::InputDone {..}));
    }

    fn down(&mut self, pos: Point) {
        self.event(InputEvent::Pointer(PointerInput::Down {
            pos, button: MouseButton::Left, mods: Default::default(),
        }));
        assert_eq!(self.state()["dragging"],true);
    }

    fn move_to(&mut self, pos: Point) {
        self.event(InputEvent::Pointer(PointerInput::Moved {pos, mods:Default::default()}));
    }

    fn up(&mut self, pos: Point) {
        self.event(InputEvent::Pointer(PointerInput::Up {
            pos, button: MouseButton::Left, mods:Default::default(),
        }));
    }

    fn handles(&mut self) -> [Point;2] {
        let AutoReply::Tree(tree) = self.send(AutoCmd::Tree {win:None}) else { panic!() };
        ["mesh-21-70", "mesh-21-75"].map(|name| {
            let r = tree.a11y.nodes().iter().find(|n| n.id.as_str() == name).unwrap().bounds;
            Point::new(r.x + r.width/2.0, r.y + r.height/2.0)
        })
    }
}

fn sequence() -> Journal {
    let mut s = Session::open();
    let original = s.rpc("mesh-report",json!({})).unwrap();
    let edit = Command::Edit { changes: vec![Edit::SetTeeth {part:ID.part(12),teeth:14}] };
    s.command(edit.clone());
    let stale = json!({"cmd":{"base":original["revision"],"command":edit}});
    assert!(s.rpc("app-command",stale).is_err());
    let [left,right] = s.handles();
    let delta = (right.x - left.x) / 32.0;
    let target = Point::new(left.x-delta,left.y);
    s.down(left);
    s.move_to(right);
    s.event(InputEvent::Key(KeyInput {
        code: KeyCode::Escape, state: KeyState::Down, mods:Default::default(), text:None,
    }));
    assert_eq!(s.state()["dragging"],false);
    s.up(right);
    s.down(left);
    s.move_to(target);
    s.event(InputEvent::Pointer(PointerInput::Cancelled));
    assert_eq!(s.state()["dragging"],false);
    s.up(target);
    s.down(left);
    s.move_to(right);
    s.up(right);
    assert_eq!(s.state()["commands"],1);
    assert_eq!(s.state()["revision"],2);
    s.down(left);
    s.move_to(target);
    s.up(target);
    assert_eq!(s.state()["conflicts"],json!([ID.mesh(75)]));
    s.command(Command::Select {mesh:ID.mesh(75)});
    let state = s.state();
    assert_eq!(state["proposal"]["current_mm"],json!([32.0,0.0]));
    assert_eq!(state["proposal"]["proposed_mm"],json!([34.0,0.0]));
    let right_target = Point::new(right.x+delta, right.y);
    s.down(right);
    s.move_to(right_target);
    s.up(right_target);
    assert_eq!(s.state()["conflicts"],json!([]));
    let before = s.rpc("mesh-report",json!({})).unwrap();
    assert_eq!(s.rpc("mesh-report",json!({})).unwrap(), before);
    s.command(Command::Undo);
    assert_eq!(s.state()["conflicts"],json!([ID.mesh(75)]));
    assert_eq!(s.state()["revision"],5);
    let log: Journal = serde_json::from_value(s.rpc("edit-log",json!({})).unwrap()).unwrap();
    let restored = Editor::replay(log.clone()).unwrap();
    let active = s.host.runtime().app().editor();
    assert_eq!(restored.model().report(), active.model().report());
    assert_eq!(restored.selection(),active.selection());
    assert_eq!(active.selection(),Some(ID.mesh(75)));
    assert_eq!(restored.model().report().checks[1].residual_mm,-2.0);
    log
}

#[test]
fn virtual_drag_escape_capture_loss_undo_and_replay() {
    let first = sequence();
    assert_eq!(first, sequence());
    export("edit-log.json",&first);
}

#[test]
fn keyboard_dimension_and_undo_use_the_same_history() {
    let mut s = Session::open();
    let [_, right] = s.handles();
    s.down(right);
    s.up(right);
    let mut key = KeyInput { code:KeyCode::Plus, state:KeyState::Down, mods:Default::default(), text:None };
    s.event(InputEvent::Key(key.clone()));
    assert_eq!(s.state()["revision"], 2);
    assert_eq!(s.state()["proposal"]["residual_mm"], -1.0);
    key.state = KeyState::Repeat;
    s.event(InputEvent::Key(key.clone()));
    assert_eq!(s.state()["revision"], 2);
    key.code = KeyCode::Z;
    key.state = KeyState::Down;
    key.mods.ctrl = true;
    s.event(InputEvent::Key(key));
    assert_eq!(s.state()["revision"], 3);
    assert_eq!(s.state()["conflicts"],json!([]));
}
