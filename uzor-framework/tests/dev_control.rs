//! Dev control end to end over loopback (feature `dev-control`): a headless
//! app, the real server, HTTP calls.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Value};
use uzor::layout::docking::DockPanel;
use uzor::types::Rect;
use uzor_framework::dev_control::devtools::server::{http_call, Server};
use uzor_framework::dev_control::devtools::token::Token;
use uzor_framework::dev_control::Dispatcher;
use uzor_framework::automation::{channel, AutoCmd, AutomationClient, AutomationPort};
use uzor_framework::types::bus::{InputEvent, TouchInput, WindowInput};
use uzor_framework::handle::{App, InitCx, IntentCx, OverlayCx, PanelCx};
use uzor_framework::Handle;
use uzor_framework::types::command::{AppCommand, DockTarget, LayoutCmd};
use uzor_framework::types::intent::Intent;
use uzor_framework::types::overlay_model::OverlayModel;
use uzor_framework::types::spec::{PanelHome, Spec};
use uzor_framework::types::ids::WindowId;
use uzor_framework::types::window::{Insets, Point, SizePx, WindowCommand};
use uzor_framework::{HeadlessHost, RuntimeConfig};

#[derive(Clone, Debug)]
struct P;
impl DockPanel for P {
    fn title(&self) -> &str {
        "rpc"
    }
    fn type_id(&self) -> &'static str {
        "rpc"
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Ov {}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Act {}
struct TS;
impl Spec for TS {
    type Panel = P;
    type Overlay = Ov;
    type Action = Act;
    fn decode_panel(_h: PanelHome, _t: &str) -> Option<P> {
        Some(P)
    }
}

#[derive(Default)]
struct Form {
    clicks: u32,
    /// The app handle, for tests that run the app on another thread.
    handle_out: Arc<Mutex<Option<Handle<TS>>>>,
}
impl App for Form {
    type Spec = TS;
    fn init(&mut self, cx: &mut InitCx<'_, TS>) {
        *self.handle_out.lock().unwrap() = Some(cx.handle());
    }
    fn overlay_model(&self, _w: WindowId, id: Ov) -> OverlayModel {
        match id {}
    }
    fn panel(&mut self, cx: &mut PanelCx<'_, TS>) {
        use uzor_framework::widgets::{kit, lm};
        lm::button("go", Rect::new(20.0, 20.0, 120.0, 32.0)).text("Go").bind_count(&mut self.clicks).build(cx);
        kit::field("nick", Rect::new(20.0, 70.0, 200.0, 28.0)).name("Nick").build(cx);
        kit::field("token", Rect::new(20.0, 110.0, 200.0, 28.0)).name("Token").masked(true).build(cx);
    }
    fn overlay_body(&mut self, _cx: &mut OverlayCx<'_, TS>) {}
    fn intent(&mut self, _i: Intent<TS>, _cx: &mut IntentCx<'_, TS>) {}
    fn automation_state(&self) -> Option<String> {
        Some(format!("{{\"clicks\":{}}}", self.clicks))
    }
}

const TOKEN: [u8; 32] = [7; 32];

/// Serve a headless app on this thread while `body` runs on another.
fn with_app(body: impl FnOnce(u16) + Send + 'static) {
    serve_form(Form::default(), body);
}

fn serve_form<A: App<Spec = TS>>(form: A, body: impl FnOnce(u16) + Send + 'static) -> HeadlessHost<TS, A> {
    let (mut host, handle) = HeadlessHost::new(form, RuntimeConfig::default());
    let win = host.open_window(SizePx::new(400, 300), 1.0);
    handle.dispatch(AppCommand::Layout(LayoutCmd::OpenPanel { win, panel: P, at: DockTarget::Root })).unwrap();
    host.advance(0.017);
    host.advance(0.017);
    let (client, port): (_, AutomationPort) = channel();
    let server = Server::start(Arc::new(Dispatcher::new("test", client)), Token::from_bytes(TOKEN)).unwrap();
    let p = server.port();
    let t = std::thread::spawn(move || body(p));
    while !t.is_finished() {
        host.serve_automation(&port, 0.017);
        std::thread::sleep(Duration::from_millis(1));
    }
    t.join().unwrap();
    host
}

fn hex() -> String {
    Token::from_bytes(TOKEN).to_hex()
}

fn rpc(port: u16, method: &str, params: Value) -> Value {
    let auth = format!("Bearer {}", hex());
    let host = format!("127.0.0.1:{port}");
    let body = json!({"id": 9, "method": method, "params": params}).to_string();
    let (status, text) = http_call(port, "POST", "/rpc", &[("Host", &host), ("Authorization", &auth)], &body).unwrap();
    assert_eq!(status, 200, "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["id"], 9);
    v
}

/// A soft keyboard overlaps the bottom inset. Its dismissal moves the action
/// away and exposes a second button at the original tap position.
#[derive(Default)]
struct KeyboardForm {
    actions: u32,
    behind: u32,
    center: f64,
}

impl App for KeyboardForm {
    type Spec = TS;
    fn overlay_model(&self, _w: WindowId, id: Ov) -> OverlayModel { match id {} }
    fn overlay_body(&mut self, _cx: &mut OverlayCx<'_, TS>) {}
    fn intent(&mut self, _i: Intent<TS>, _cx: &mut IntentCx<'_, TS>) {}
    fn panel(&mut self, cx: &mut PanelCx<'_, TS>) {
        use uzor_framework::widgets::{kit, lm};
        let keyboard = cx.view.keyboard();
        assert_eq!(uzor::ui::media::current().keyboard, keyboard);
        self.center = 702.0 - (keyboard - cx.view.safe_area().bottom).max(0.0);
        kit::field("field", Rect::new(20., 100., 200., 28.)).name("Field").build(cx);
        if keyboard == 0.0 {
            lm::button("behind", Rect::new(20., 419., 120., 32.)).bind_count(&mut self.behind).build(cx);
        }
        lm::button("action", Rect::new(20., self.center - 16., 120., 32.)).bind_count(&mut self.actions).build(cx);
    }
}

fn keyboard_press(drive: impl FnOnce(u16, AutomationClient) + Send + 'static, expected: u32) {
    let (mut host, handle) = HeadlessHost::new(KeyboardForm::default(), RuntimeConfig::default());
    let win = host.open_window(SizePx::new(1170, 2532), 3.0);
    let insets = |keyboard| InputEvent::Window(WindowInput::Insets {
        safe: Insets::new(47., 0., 34., 0.), keyboard,
    });
    host.input(win, insets(0.));
    handle.dispatch(AppCommand::Layout(LayoutCmd::OpenPanel { win, panel: P, at: DockTarget::Root })).unwrap();
    host.advance(0.017);
    let (client, port) = channel();
    let server = Server::start(Arc::new(Dispatcher::new("keyboard", client.clone())), Token::from_bytes(TOKEN)).unwrap();
    let p = server.port();
    let t = std::thread::spawn(move || {
        assert_eq!(rpc(p, "cursor", json!({"visible":true}))["result"]["enabled"], true);
        assert_eq!(rpc(p, "click", json!({"selector":"#field"}))["ok"], true);
        drive(p, client);
    });
    let mut ime = Vec::new();
    while !t.is_finished() {
        let start = host.command_log().len();
        host.serve_automation(&port, 0.017);
        // Paint queues IME commands for the next tick. Model a host that
        // flushes those commands before the next DevControl input job.
        host.advance(0.0);
        for i in start..host.command_log().len() {
            if let (w, WindowCommand::SetImeAllowed(allowed)) = &host.command_log()[i] {
                assert_eq!(*w, win);
                ime.push(*allowed);
                host.input(win, insets(if *allowed { 301. } else { 0. }));
                host.advance(0.017);
                assert_eq!(host.runtime().app().center, 435.0);
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    t.join().unwrap();
    host.advance(0.017);
    assert_eq!(ime, [true, false]);
    let form = host.runtime().app();
    assert_eq!((form.actions, form.behind, form.center), (expected, 0, 702.0));
}

#[test]
fn keyboard_dismissal_preserves_one_dev_control_click() {
    keyboard_press(|p, _| {
        let click = rpc(p, "click", json!({"selector":"#action"}));
        assert_eq!(click["result"]["y"], 435.0, "{click}");
    }, 1);
}

#[test]
fn keyboard_dismissal_preserves_a_tap_but_not_cancel_or_release_elsewhere() {
    let pos = Point::new(80., 435.);
    for (finish, expected) in [
        (TouchInput::End { id: 1, pos }, 1),
        (TouchInput::Cancel { id: 1 }, 0),
        (TouchInput::End { id: 1, pos: Point::new(300., 435.) }, 0),
    ] {
        keyboard_press(move |_, client| {
            for input in [TouchInput::Start { id: 1, pos }, finish] {
                let cmd = AutoCmd::Input { win: None, events: vec![InputEvent::Touch(input)] };
                client.call(cmd, Duration::from_secs(5)).unwrap();
            }
        }, expected);
    }
}

/// A successful RPC reports delivery. Count activations in the app.
#[derive(Default)]
struct PressForm {
    replaced: bool,
    covered: bool,
    touch_replaced: bool,
    clicks: Vec<(String, u8)>,
    edge: f64,
    captured_outside: bool,
    dragging: bool,
    captured: bool,
}

impl App for PressForm {
    type Spec = TS;
    fn overlay_model(&self, _w: WindowId, id: Ov) -> OverlayModel { match id {} }
    fn overlay_body(&mut self, _cx: &mut OverlayCx<'_, TS>) {}
    fn intent(&mut self, _i: Intent<TS>, _cx: &mut IntentCx<'_, TS>) {}
    fn panel(&mut self, cx: &mut PanelCx<'_, TS>) {
        use uzor::input::{LayerId, Sense};
        use uzor_framework::widgets::{kit, lm};
        self.replaced |= cx.view.pressed().is_some_and(|id| id.as_str() == "old");
        let name = if self.replaced { "new" } else { "old" };
        lm::button("first", Rect::new(20., 20., 100., 32.)).build(cx);
        lm::button("next", Rect::new(220., 20., 100., 32.)).build(cx);
        lm::button(name, Rect::new(20., 70., 100., 32.)).build(cx);
        let area = Rect::new(220., 70., 100., 32.);
        lm::button("under", area).build(cx);
        self.covered |= cx.view.pressed().is_some_and(|id| id.as_str() == "under");
        if self.covered {
            let layer = LayerId::new("popup");
            cx.widgets.coord.push_layer_ex(layer.clone(), 50, true, false);
            cx.widgets.coord.register_on_layer("over", area, Sense::CLICK, &layer);
        }
        // A touch-capturing canvas synthesizes ordinary tap edges on lift.
        // Change the target after contact begins but before that tap.
        let canvas = Rect::new(20., 210., 100., 40.);
        self.touch_replaced |= cx.view.coarse_pointer()
            && cx.view.raw_pointer().is_some_and(|(x, y)| canvas.contains(x, y));
        let touch = if self.touch_replaced { "second-canvas" } else { "canvas" };
        cx.widgets.coord.register_on_layer(touch, canvas, Sense::CLICK.with_touch(), &cx.widgets.layer);
        lm::button("below", Rect::new(220., 140., 100., 32.)).build(cx);
        let edge = kit::splitter("edge", kit::Axis::X, Rect::new(20., 130., 340., 60.), &mut self.edge)
            .range(35., 145.).build(cx);
        self.dragging = edge.pressed;
        self.captured = cx.view.captured();
        self.captured_outside |= self.captured && self.dragging
            && cx.view.raw_pointer().is_some_and(|(x, _)| x > 220.);
        self.clicks.extend(cx.view.clicks().iter().map(|(id, n)| (id.as_str().to_owned(), *n)));
    }
    fn automation_state(&self) -> Option<String> {
        Some(json!({"clicks":self.clicks,"held":self.captured || self.dragging}).to_string())
    }
}

fn press_form(drive: impl FnOnce(u16) + Send + 'static) -> HeadlessHost<TS, PressForm> {
    serve_form(PressForm { edge: 70., ..Default::default() }, move |p| {
        assert_eq!(rpc(p, "cursor", json!({"visible":true}))["result"]["enabled"], true);
        drive(p);
    })
}

fn inject(p: u16, events: Value) {
    let count = events.as_array().unwrap().len();
    let reply = rpc(p, "input", json!({"events":events}));
    assert_eq!(reply["result"]["sent"], count, "{reply}");
}

fn assert_no_activation(p: u16) {
    let reply = rpc(p, "state", json!({}));
    assert_eq!(reply["result"], json!({"clicks":[],"held":false}));
}

#[derive(Default)]
struct ClipForm(Vec<String>);

impl App for ClipForm {
    type Spec = TS;
    fn overlay_model(&self, _w: WindowId, id: Ov) -> OverlayModel { match id {} }
    fn overlay_body(&mut self, _cx: &mut OverlayCx<'_, TS>) {}
    fn intent(&mut self, _i: Intent<TS>, _cx: &mut IntentCx<'_, TS>) {}
    fn panel(&mut self, cx: &mut PanelCx<'_, TS>) {
        use uzor::input::Sense;
        let layer = &cx.widgets.layer;
        cx.widgets.coord.register_on_layer("header", Rect::new(0., 40., 300., 60.), Sense::CLICK, layer);
        // Both logical centres overlap the header. Only a narrow corner of
        // the first button is visible within both scroll viewports.
        cx.widgets.coord.with_clip(Rect::new(0., 100., 300., 120.), |c| {
            c.with_clip(Rect::new(120., 40., 200., 180.), |c| {
                c.register_on_layer("partial", Rect::new(20., 60., 120., 52.), Sense::CLICK, layer);
                c.register_on_layer("hidden", Rect::new(180., 60., 80., 30.), Sense::CLICK, layer);
            });
        });
        self.0.extend(cx.view.clicks().iter().map(|(id, _)| id.as_str().to_owned()));
    }
}

#[test]
fn clipped_controls_resolve_only_visible_pixels_by_id_and_selector() {
    let host = serve_form(ClipForm::default(), |p| {
        assert_eq!(rpc(p, "cursor", json!({"visible":true}))["result"]["enabled"], true);
        let tree = rpc(p, "dump-tree", json!({"widgets":true}))["result"].to_string();
        assert!(tree.contains("partial") && !tree.contains("hidden"), "{tree}");
        for target in [json!({"id":"hidden"}), json!({"selector":"#hidden"})] {
            assert_eq!(err_code(p, "click", target.clone()), "not_found");
            assert_eq!(err_code(p, "hover", target), "not_found");
        }
        for target in [json!({"id":"partial"}), json!({"selector":"#partial"}), json!({"x":80,"y":86})] {
            let reply = rpc(p, "click", target);
            assert_eq!(reply["ok"], true, "{reply}");
        }
    });
    assert_eq!(host.runtime().app().0, ["partial", "partial", "header"]);
}

#[test]
fn click_owner_replaced_at_the_same_position_requires_a_fresh_press() {
    let h = press_form(|p| {
        for selector in ["#old", "#new"] {
            let r = rpc(p, "click", json!({"selector":selector}));
            assert_eq!(r["result"]["y"], 86.0, "{r}");
            if selector == "#old" { assert_no_activation(p); }
        }
    });
    let form = h.runtime().app();
    assert!(form.replaced);
    assert_eq!(form.clicks, [("new".to_owned(), 1)]);
}

#[test]
fn click_owner_release_cannot_open_an_action_on_a_new_modal_layer() {
    let h = press_form(|p| {
        assert_eq!(rpc(p, "click", json!({"selector":"#under"}))["ok"], true);
        assert_no_activation(p);
        assert_eq!(rpc(p, "click", json!({"x":270,"y":86}))["ok"], true);
    });
    let form = h.runtime().app();
    assert!(form.covered);
    assert_eq!(form.clicks, [("over".to_owned(), 1)]);
}

#[test]
fn click_owner_captured_tap_cannot_activate_a_replacement_canvas() {
    let h = press_form(|p| {
        for id in 1..=2 {
            for phase in ["start", "end"] {
                inject(p, json!([{"kind":"touch","phase":phase,"id":id,"x":70,"y":230}]));
            }
            if id == 1 { assert_no_activation(p); }
        }
    });
    let form = h.runtime().app();
    assert!(form.touch_replaced);
    assert_eq!(form.clicks, [("second-canvas".to_owned(), 1)]);
}

#[test]
fn click_owner_survives_batching_and_never_moves_to_another_button() {
    let h = press_form(|p| {
        let down = json!({"kind":"pointer","phase":"down","x":70,"y":36});
        let up = json!({"kind":"pointer","phase":"up","x":270,"y":36});
        inject(p, json!([down, up]));
        inject(p, json!([down]));
        inject(p, json!([up]));
        inject(p, json!([{"kind":"pointer","phase":"down","x":370,"y":250}, up]));
        inject(p, json!([down, {"kind":"pointer","phase":"cancelled"}, up]));
        inject(p, json!([{"kind":"touch","phase":"start","x":70,"y":36},
                        {"kind":"touch","phase":"end","x":270,"y":36}]));
        assert_no_activation(p);
        // A valid batched tap still targets the release, even if hover then moves.
        inject(p, json!([down, {"kind":"pointer","phase":"up","x":70,"y":36},
                        {"kind":"pointer","phase":"moved","x":270,"y":36}]));
    });
    assert_eq!(h.runtime().app().clicks, [("first".to_owned(), 1)]);
}

#[test]
fn click_owner_splitter_keeps_capture_and_releases_without_activating_the_drop_target() {
    let h = press_form(|p| {
        let r = rpc(p, "drag", json!({"x":70,"y":156,"to":"#below","steps":6}));
        assert_eq!(r["result"]["to"]["x"], 270.0, "{r}");
        assert_no_activation(p);
        assert_eq!(rpc(p, "click", json!({"selector":"#below"}))["ok"], true);
    });
    let form = h.runtime().app();
    assert!(form.captured_outside);
    assert_eq!(form.edge, 145.);
    assert!(!form.captured && !form.dragging);
    assert_eq!(form.clicks, [("below".to_owned(), 1)]);
}

#[test]
fn click_owner_touch_drag_finishes_outside_the_splitter_without_a_click() {
    let h = press_form(|p| {
        for (phase, x) in [("start", 70), ("move", 105), ("move", 270), ("end", 270)] {
            inject(p, json!([{"kind":"touch","phase":phase,"x":x,"y":156}]));
        }
    });
    let form = h.runtime().app();
    assert!(form.captured_outside);
    assert_eq!(form.edge, 145.);
    assert!(!form.captured && !form.dragging);
    assert!(form.clicks.is_empty(), "{:?}", form.clicks);
}

#[test]
fn access_checks() {
    with_app(|port| {
        let host = format!("127.0.0.1:{port}");
        let good = format!("Bearer {}", hex());
        let bad = format!("Bearer {}", "00".repeat(32));
        let body = r#"{"method":"ping"}"#;
        let call = |h: &[(&str, &str)]| http_call(port, "POST", "/rpc", h, body).unwrap().0;
        assert_eq!(call(&[("Host", &host)]), 401, "no bearer");
        assert_eq!(call(&[("Host", &host), ("Authorization", &bad)]), 401, "wrong bearer");
        assert_eq!(call(&[("Host", &host), ("Authorization", &hex())]), 401, "not bearer scheme");
        assert_eq!(call(&[("Host", &host), ("Authorization", &good), ("Origin", "http://evil.example")]), 403, "origin");
        assert_eq!(call(&[("Host", &host), ("Origin", "null")]), 403, "origin before auth");
        assert_eq!(call(&[("Host", "evil.example"), ("Authorization", &good)]), 421, "rebinding host");
        assert_eq!(call(&[("Authorization", &good)]), 421, "no host");
        let local = format!("localhost:{port}");
        assert_eq!(call(&[("Host", &local), ("Authorization", &good)]), 200);
        assert_eq!(http_call(port, "GET", "/nope", &[("Host", &host), ("Authorization", &good)], "").unwrap().0, 404);
        assert_eq!(http_call(port, "GET", "/rpc", &[("Host", &host), ("Authorization", &good)], "").unwrap().0, 405);
        // A 401 body says nothing about the token.
        let (_, text) = http_call(port, "POST", "/rpc", &[("Host", &host), ("Authorization", &bad)], body).unwrap();
        assert!(!text.contains(&hex()));
    });
}

#[test]
fn drive_the_app() {
    with_app(|port| {
        let ping = rpc(port, "ping", json!({}));
        assert_eq!(ping["result"]["protocol"], 1);

        let wins = rpc(port, "windows", json!({}));
        assert_eq!(wins["result"].as_array().unwrap().len(), 1);

        let tree = rpc(port, "dump-tree", json!({}));
        let nodes = tree["result"]["nodes"].as_array().unwrap();
        assert!(nodes.iter().any(|n| n["id"] == "go" && n["role"] == "button"), "{tree}");

        let c = rpc(port, "click", json!({"selector": "#go"}));
        assert_eq!(c["ok"], true, "{c}");
        assert_eq!(rpc(port, "state", json!({}))["result"]["clicks"], 1);
        let c = rpc(port, "click", json!({"selector": "button[id^=g]"}));
        assert_eq!(c["ok"], true, "{c} {}", rpc(port, "dump-tree", json!({})));
        assert_eq!(rpc(port, "state", json!({}))["result"]["clicks"], 2);

        assert_eq!(rpc(port, "type", json!({"selector": "textinput[name=Nick]", "text": "lavr"}))["ok"], true);
        assert_eq!(rpc(port, "type", json!({"selector": "#token", "text": "s3cret"}))["ok"], true);
        let tree = rpc(port, "dump-tree", json!({})).to_string();
        assert!(tree.contains("\"lavr\""), "{tree}");
        assert!(!tree.contains("s3cret"), "masked value leaked: {tree}");
        assert!(tree.contains("••••••"));

        let f = rpc(port, "focus", json!({"selector": "#nick"}));
        assert_eq!(f["result"]["focused"], true, "{f}");
        assert_eq!(rpc(port, "key", json!({"key": "Ctrl+A"}))["ok"], true);
        assert_eq!(rpc(port, "key", json!({"key": "Backspace"}))["ok"], true);
        assert!(!rpc(port, "dump-tree", json!({})).to_string().contains("\"lavr\""));

        assert_eq!(rpc(port, "hover", json!({"x": 5, "y": 5}))["ok"], true);
        assert_eq!(rpc(port, "scroll", json!({"x": 5, "y": 5, "dy": -40}))["ok"], true);

        let shot = rpc(port, "screenshot", json!({}));
        let png = base64::engine::general_purpose::STANDARD.decode(shot["result"]["png_base64"].as_str().unwrap()).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(shot["result"]["width"], 400);

        // Errors: stable codes.
        let e = |m: &str, p: Value| rpc(port, m, p)["error"]["code"].as_str().unwrap().to_string();
        assert_eq!(e("click", json!({"selector": "#missing"})), "not_found");
        assert_eq!(e("click", json!({"selector": "[["})), "bad_selector");
        assert_eq!(e("click", json!({})), "bad_request");
        assert_eq!(e("nope", json!({})), "unknown_method");
        assert_eq!(e("dump-tree", json!({"window": 99})), "no_window");
        assert_eq!(e("key", json!({"key": "Hyper+Q"})), "bad_request");

        // Events record every call.
        let auth = format!("Bearer {}", hex());
        let host = format!("127.0.0.1:{port}");
        let (s, ev) = http_call(port, "GET", "/events?since=0&wait_ms=10", &[("Host", &host), ("Authorization", &auth)], "").unwrap();
        assert_eq!(s, 200);
        let ev: Value = serde_json::from_str(&ev).unwrap();
        let ev = ev.as_array().unwrap();
        assert!(ev.len() > 10);
        assert_eq!(ev[0]["method"], "ping");
        let last = ev.last().unwrap()["seq"].as_u64().unwrap();
        let (_, none) =
            http_call(port, "GET", &format!("/events?since={last}&wait_ms=20"), &[("Host", &host), ("Authorization", &auth)], "").unwrap();
        assert_eq!(none, "[]");
    });
}

#[test]
fn malformed_requests() {
    let (client, _port) = channel();
    let d = Dispatcher::new("t", client);
    let v: Value = serde_json::from_str(&d.handle_json("not json")).unwrap();
    assert_eq!(v["error"]["code"], "bad_request");
    let v: Value = serde_json::from_str(&d.handle_json(r#"{"id":"x"}"#)).unwrap();
    assert_eq!(v["id"], "x");
    assert_eq!(v["error"]["code"], "bad_request");
    let v: Value = serde_json::from_str(&d.handle_json(r#"{"method":"ping","params":[1]}"#)).unwrap();
    assert_eq!(v["error"]["code"], "bad_request");
}

/// `dev_control::start`: the discovery file (0600 in a 0700 directory) has
/// the port and the token, and goes away with the endpoint.
#[cfg(unix)]
#[test]
fn start_publishes_discovery() {
    use std::os::unix::fs::PermissionsExt;
    let rt = std::env::temp_dir().join(format!("uzor-devctl-test-{}", std::process::id()));
    std::fs::create_dir_all(&rt).unwrap();
    std::env::set_var("XDG_RUNTIME_DIR", &rt);
    let (client, _port) = channel();
    let d = uzor_framework::dev_control::start("uzor-test", "t", client).unwrap();
    let file = d.discovery_path().to_path_buf();
    assert!(file.starts_with(rt.join("uzor-test")));
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(std::fs::metadata(file.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    let info: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(info["port"].as_u64(), Some(u64::from(d.port())));
    let token = info["token"].as_str().unwrap().to_string();
    assert_eq!(token.len(), 64);
    let host = format!("127.0.0.1:{}", d.port());
    let auth = format!("Bearer {token}");
    let (status, text) = http_call(d.port(), "POST", "/rpc", &[("Host", &host), ("Authorization", &auth)], r#"{"id":1,"method":"ping"}"#).unwrap();
    assert_eq!(status, 200, "{text}");
    assert!(text.contains(r#""app":"t""#), "{text}");
    drop(d);
    assert!(!file.exists());
    let _ = std::fs::remove_dir_all(&rt);
}

fn err_code(port: u16, m: &str, p: Value) -> String {
    let v = rpc(port, m, p);
    v["error"]["code"].as_str().unwrap_or_else(|| panic!("{m} did not fail: {v}")).to_string()
}

fn events(port: u16) -> Vec<Value> {
    let auth = format!("Bearer {}", hex());
    let host = format!("127.0.0.1:{port}");
    let (_, ev) = http_call(port, "GET", "/events?since=0&wait_ms=10", &[("Host", &host), ("Authorization", &auth)], "").unwrap();
    serde_json::from_str::<Value>(&ev).unwrap().as_array().unwrap().clone()
}

#[test]
fn watch_projects_deltas_and_keeps_pixels_optional() {
    with_app(|port| {
        let w = rpc(port, "watch", json!({
            "ids":["go","nick"], "region":[20,20,110,30], "paths":["/clicks","/missing"],
            "duration_ms":0,"action":{"method":"click","params":{"id":"go"}}
        }));
        assert_eq!(w["ok"], true, "{w}");
        let report = &w["result"];
        assert_eq!(report["baseline"]["total"],1);
        assert_eq!(report["baseline"]["items"][0][0],"go");
        assert_eq!(report["baseline"]["fields"],json!({"/clicks":0}));
        assert_eq!(report["changes"][0]["fields"],json!({"/clicks":1}));
        assert_eq!(report["samples"],2);
        assert_eq!(report["truncated"],false);
        assert!(report.get("before").is_none() && report.get("after").is_none());
        let idle = rpc(port,"watch",json!({"id":"nick","duration_ms":60}));
        assert_eq!(idle["result"]["changes"],json!([]),"{idle}");
        assert!(!idle.to_string().contains("png_base64"));
        let shots = rpc(port,"watch",json!({"paths":["/clicks"],"duration_ms":0,
            "action":{"method":"click","params":{"id":"go"}},"screenshots":true,"source":"offscreen"}));
        for key in ["before","after"] {
            assert!(shots["result"][key]["png_base64"].as_str().is_some_and(|s|s.starts_with("iVBOR")));
        }
        assert_eq!(shots["result"]["changes"][0]["fields"]["/clicks"],2);
        assert_eq!(shots["result"]["baseline"]["items"],json!([]));
    });
}

#[test]
fn watch_rejects_bad_scopes_and_nested_actions_before_input() {
    with_app(|port| {
        for p in [json!({}), json!({"ids":[]}),json!({"paths":["clicks"]}),
            json!({"paths":["/bad~2"]}),json!({"region":[0,0,-1,20]}),
            json!({"id":"go","action":{"method":"watch"}}),
            json!({"id":"go","action":{"method":"click","params":{"window":999,"id":"go"}}}),
            json!({"id":"go","duration_ms":30001}),json!({"id":"go","interval_ms":0}),
            json!({"id":"go","screenshots":"false"}),json!({"id":"go","max_changes":0})] {
            assert_eq!(err_code(port,"watch",p),"bad_request");
        }
        assert_eq!(err_code(port,"click",json!({"id":"go","selector":"#go"})),"bad_request");
        assert_eq!(err_code(port,"hover",json!({"id":"not:there"})),"not_found");
        assert_eq!(rpc(port,"state",json!({}))["result"]["clicks"],0);
    });
}

#[test]
fn wait_for_and_settle() {
    with_app(|port| {
        let w = rpc(port, "wait-for", json!({"target": "#go"}));
        assert_eq!(w["result"]["id"], "go", "{w}");
        assert_eq!(rpc(port, "wait-for", json!({"target": "#nope", "state": "gone"}))["ok"], true);
        assert_eq!(err_code(port, "wait-for", json!({"target": "#nope", "timeout_ms": 150})), "timeout");
        assert_eq!(err_code(port, "wait-for", json!({"target": "[["})), "bad_selector");
        assert_eq!(err_code(port, "wait-for", json!({})), "bad_request");
        assert_eq!(err_code(port, "wait-for", json!({"target": "#go", "state": "odd"})), "bad_request");
        assert_eq!(rpc(port, "wait-for", json!({"cond": {"clicks": 0}}))["ok"], true);
        assert_eq!(err_code(port, "wait-for", json!({"cond": {"clicks": 5}, "timeout_ms": 100})), "timeout");
        rpc(port, "click", json!({"selector": "#go"}));
        assert_eq!(rpc(port, "wait-for", json!({"cond": {"clicks": 1}}))["ok"], true);
        let s = rpc(port, "settle", json!({"idle_ms": 80}));
        assert_eq!(s["ok"], true, "{s}");
        assert!(s["result"]["waited_ms"].as_u64().unwrap() >= 80);
        assert!(s["result"]["checks"].as_u64().unwrap() >= 2, "{s}");
        assert_eq!(rpc(port, "type", json!({"selector": "#nick", "text": "ab"}))["ok"], true);
        let v = rpc(port, "wait-for", json!({"target": "#nick", "value": "ab", "state": "focused"}));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(err_code(port, "settle", json!({"idle_ms": "x"})), "bad_request");
    });
}

#[test]
fn record_and_replay() {
    with_app(|port| {
        assert_eq!(rpc(port, "record", json!({}))["result"]["recording"], false);
        assert_eq!(rpc(port, "record", json!({"on": true}))["result"]["recording"], true);
        rpc(port, "click", json!({"selector": "#go"}));
        rpc(port, "type", json!({"selector": "#nick", "text": "abc"}));
        rpc(port, "type", json!({"selector": "#token", "text": "s3cret"}));
        rpc(port, "key", json!({"key": "Enter"}));
        rpc(port, "scroll", json!({"selector": "#go", "dy": -40}));
        rpc(port, "click", json!({"x": 390, "y": 290}));
        let off = rpc(port, "record", json!({"on": false}));
        let jsonl = off["result"]["jsonl"].as_str().unwrap().to_string();
        assert!(!jsonl.contains("s3cret"), "secret recorded: {jsonl}");
        let lines: Vec<Value> = jsonl.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let methods: Vec<&str> = lines.iter().map(|l| l["method"].as_str().unwrap()).collect();
        assert_eq!(methods, ["click", "click", "type", "click", "type", "key", "scroll", "click"], "{jsonl}");
        assert_eq!(lines[0]["params"]["selector"], "#go");
        assert_eq!(lines[1]["params"]["selector"], "#nick");
        assert_eq!(lines[2]["params"]["text"], "abc");
        assert_eq!(lines[2]["params"]["into"], "#nick");
        assert_eq!(lines[2]["params"]["clear"], true);
        assert_eq!(lines[4]["params"]["text"], "<masked>");
        assert_eq!(lines[4]["params"]["into"], "#token");
        assert_eq!(lines[5]["params"]["key"], "Enter");
        assert_eq!(lines[6]["params"]["selector"], "#go");
        assert_eq!(lines[6]["params"]["dy"], -40.0);
        assert!(lines[7]["params"]["selector"].is_null() && lines[7]["params"]["x"] == 390.0, "{}", lines[7]);
        let ts: Vec<u64> = lines.iter().map(|l| l["t_ms"].as_u64().unwrap()).collect();
        assert!(ts.windows(2).all(|w| w[0] <= w[1]));

        // The log streams the lines too, never the secret.
        let ev = events(port);
        assert!(ev.iter().any(|e| e["type"] == "record" && e["event"]["method"] == "type"));
        assert!(!Value::Array(ev.clone()).to_string().contains("s3cret"));

        // Replay needs the secret, refuses what it cannot replay.
        assert_eq!(err_code(port, "replay", json!({"events": jsonl.clone(), "speed": 0})), "bad_request");
        assert_eq!(err_code(port, "replay", json!({"events": jsonl.clone(), "speed": 0, "secrets": {"other": "x"}})), "bad_request");
        assert_eq!(err_code(port, "replay", json!({"events": [{"method": "screenshot"}]})), "bad_request");
        assert_eq!(err_code(port, "replay", json!({"events": "not json"})), "bad_request");
        let before = rpc(port, "state", json!({}))["result"]["clicks"].as_u64().unwrap();
        let r = rpc(port, "replay", json!({"events": jsonl.clone(), "speed": 0, "secrets": {"token": "zz"}}));
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["result"]["replayed"], 8);
        assert_eq!(rpc(port, "state", json!({}))["result"]["clicks"].as_u64().unwrap(), before + 1);
        let tree = rpc(port, "dump-tree", json!({})).to_string();
        // Typing replays with `clear`: the field ends up as recorded, not doubled.
        assert!(tree.contains("\"abc\"") && !tree.contains("abcabc"), "{tree}");
        // A list of secrets works in order; a speed replays with pauses.
        let r = rpc(port, "replay", json!({"events": lines, "speed": 4, "secrets": ["q"]}));
        assert_eq!(r["ok"], true, "{r}");
        let ev = events(port);
        assert!(ev.iter().any(|e| e["type"] == "replay" && e["ok"] == true));
        assert!(!Value::Array(ev).to_string().contains("\"zz\""));
        // A step whose selector never shows up fails with its index.
        let bad = json!([{"method": "click", "params": {"selector": "#gone"}}]);
        let v = rpc(port, "replay", json!({"events": bad, "speed": 0}));
        assert_eq!(v["error"]["code"], "timeout", "{v}");
        assert!(v["error"]["message"].as_str().unwrap().contains("event 0"));
    });
}

/// `run_headless`: a live loop with no window, driven over the same RPC.
#[test]
fn live_headless_app() {
    use uzor_framework::types::window::WindowSpec;
    let (client, aport) = channel();
    let slot: Arc<Mutex<Option<Handle<TS>>>> = Arc::default();
    let form = Form { clicks: 0, handle_out: Arc::clone(&slot) };
    let mut cfg = RuntimeConfig::default();
    cfg.windows.push(WindowSpec::new("main", "live", SizePx::new(320, 200)));
    let app = std::thread::spawn(move || uzor_framework::host::run_headless(form, cfg, 1.0, aport));
    let server = Server::start(Arc::new(Dispatcher::new("live", client)), Token::from_bytes(TOKEN)).unwrap();
    let port = server.port();
    let w = rpc(port, "windows", json!({}));
    let win = w["result"][0]["id"].as_u64().unwrap() as u32;
    assert_eq!(w["result"][0]["viewport"]["w"], 320.0);
    let handle = slot.lock().unwrap().clone().unwrap();
    handle.dispatch(AppCommand::Layout(LayoutCmd::OpenPanel { win: WindowId(win), panel: P, at: DockTarget::Root })).unwrap();
    // The dispatch wakes the loop; the panel shows up within frames.
    let v = rpc(port, "wait-for", json!({"target": "#go", "timeout_ms": 3000}));
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(rpc(port, "click", json!({"selector": "#go"}))["ok"], true);
    assert_eq!(rpc(port, "wait-for", json!({"cond": {"clicks": 1}, "timeout_ms": 2000}))["ok"], true);
    let st = rpc(port, "settle", json!({"idle_ms": 100}));
    assert_eq!(st["ok"], true, "{st}");
    let shot = rpc(port, "screenshot", json!({}));
    assert_eq!(shot["result"]["source"], "offscreen");
    assert_eq!(shot["result"]["width"], 320);
    handle.dispatch(AppCommand::Shutdown).unwrap();
    let t0 = std::time::Instant::now();
    while !app.is_finished() {
        assert!(t0.elapsed() < Duration::from_secs(5), "headless loop did not exit");
        std::thread::sleep(Duration::from_millis(10));
    }
    app.join().unwrap();
}

#[test]
fn method_lists_agree_with_the_cli() {
    // The transport lists the base protocol. Only a parity host offers
    // inspection. Check the full advertised list and the actual RPC in both builds.
    let extensions: &[&str] = if cfg!(feature = "parity") { &["inspection"] } else { &[] };
    let expected = [uzor_devtools::METHODS, extensions].concat();
    assert_eq!(uzor_framework::dev_control::METHODS, expected);
    with_app(move |p| {
        assert_eq!(rpc(p, "ping", json!({}))["result"]["methods"], json!(expected));
        assert_eq!(rpc(p, "cursor", json!({"visible":true}))["result"]["enabled"], true);
        let probe = rpc(p, "inspection", json!({"version":1,"op":"probe","points":[{"x":70,"y":36,"kind":"click"}]}));
        if cfg!(feature = "parity") {
            assert_eq!(probe["result"]["probes"][0]["target"], "go", "{probe}");
        } else {
            assert_eq!(probe["error"]["code"], "unknown_method", "{probe}");
        }
        assert_eq!(rpc(p, "state", json!({}))["result"]["clicks"], 0);
    });
}
