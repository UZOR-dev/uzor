//! Run the real CLI against a synthetic, two-window protocol 1 endpoint.
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Value};
use uzor_devtools::{Discovery, DiscoveryInfo, Rpc, Server, Token, PROTOCOL_VERSION};

#[derive(Default)]
struct State {
    hovered: bool,
    checks: usize,
    shots: usize,
    events: Vec<String>,
}

struct App {
    case: &'static str,
    state: Mutex<State>,
}

fn frame(changed: bool, noise: bool) -> String {
    let mut rgb = [0; 16 * 8 * 3];
    // One change in the button, another outside it on a separate timer.
    if changed { rgb[(2 * 16 + 4) * 3] = 123; }
    if noise { rgb[0] = 255; }
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, 16, 8);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header().unwrap().write_image_data(&rgb).unwrap();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

impl Rpc for App {
    fn handle_json(&self, request: &str) -> String {
        let v: Value = serde_json::from_str(request).unwrap();
        let p = &v["params"];
        let method = v["method"].as_str().unwrap();
        let mut s = self.state.lock().unwrap();
        if method != "windows" { assert_eq!(p["window"], 7); }
        let result = match method {
            "windows" => json!([
                {"id": 2, "focused": false},
                {"id": 7, "focused": true, "viewport": {"x":0,"y":0,"w":8,"h":4}, "dpr":2}
            ]),
            "dump-tree" => {
                if s.hovered { s.checks += 1; }
                let hovered = if !s.hovered { None }
                    else if self.case == "lost" && s.checks == 2 { Some("other") }
                    else { Some("apps:modes") };
                json!({"window":7, "hovered":hovered,
                    "widgets":[{"id":"apps:modes", "rect":{"x":1.5,"y":0.5,"w":2,"h":2}}]})
            }
            "input" => {
                assert_eq!(p["events"], json!([{"kind":"pointer", "phase":"left"}]));
                s.events.push("left".into());
                s.hovered = false;
                json!({"sent":1})
            }
            "hover" => {
                let selector = p["selector"].is_string();
                if selector {
                    assert_eq!(p["selector"], "button[name=Layout]");
                } else {
                    assert_eq!((p["x"].as_f64(), p["y"].as_f64()), (Some(2.5), Some(1.5)));
                }
                s.events.push("hover".into());
                s.hovered = true;
                json!({"id":selector.then_some("apps:modes"), "x":2.5, "y":1.5})
            }
            "screenshot" => {
                assert_eq!(p["source"], "offscreen");
                if self.case == "error" && s.hovered {
                    return json!({"ok":false, "error":{"code":"unsupported"}}).to_string();
                }
                let changed = (s.hovered && self.case != "flat") || (self.case == "stuck" && s.shots == 2);
                let png = frame(changed, s.shots > 0);
                s.shots += 1;
                json!({"window":7, "width":16, "height":8, "source":"offscreen", "png_base64":png})
            }
            other => panic!("unexpected RPC {other}"),
        };
        json!({"ok":true, "result":result}).to_string()
    }
    fn events_since(&self, _: u64, _: Duration) -> Vec<Value> {
        unreachable!()
    }
}

fn run(case: &'static str, args: &[&str], code: i32) -> Value {
    let app = Arc::new(App { case, state: Mutex::default() });
    let token = Token::generate().unwrap();
    let server = Server::start(app.clone(), token.clone()).unwrap();
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("uzor-hover-{pid}-{case}"));
    let file = Discovery::publish_in(&dir, &DiscoveryInfo {
        app: "fixture".into(), pid, port: server.port(), token: token.to_hex(), protocol: PROTOCOL_VERSION,
    }).unwrap();
    let output = dir.join("hover.png");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_uzor-dev"));
    cmd.arg("--file").arg(file.path()).arg("check-hover").args(args).arg("leave_ms=0");
    if !args.iter().any(|a| a.starts_with("hold_ms=")) { cmd.arg("hold_ms=0"); }
    if case == "id" { cmd.arg("-o").arg(&output); }
    let reply = cmd.output().unwrap();
    assert_eq!(reply.status.code(), Some(code), "{reply:?}");
    let v: Value = serde_json::from_slice(&reply.stdout).unwrap();
    assert_eq!(v["ok"], code == 0);
    let s = app.state.lock().unwrap();
    assert_eq!(s.events, ["left", "hover", "left"]);
    assert!(!s.hovered);
    if case == "id" {
        let png = std::fs::read(&output).unwrap();
        let mut reader = png::Decoder::new(png.as_slice()).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut buf).unwrap();
        assert_eq!((frame.width, frame.height), (12, 4));
        assert_eq!([1, 5, 9].map(|x| buf[(12 + x) * 3]), [0, 123, 0]);
        std::fs::remove_file(output).unwrap();
    }
    drop(file);
    std::fs::remove_dir(dir).unwrap();
    v
}

#[test]
fn raw_id_scales_to_the_widget_and_only_writes_the_three_crops() {
    let v = run("id", &["id=apps:modes", "hold_ms=25"], 0);
    let r = &v["result"];
    assert_eq!(r["region"], json!({"x":3, "y":1, "w":4, "h":4}));
    assert_eq!(r["held_diff"]["changed"], 1);
    assert_eq!(r["held_diff"]["bbox"], json!({"x":4,"y":2,"w":1,"h":1}));
    assert_eq!(r["residual"]["changed"], 0);
    assert!(r["checks"].as_u64().unwrap() >= 2 && r["held_ms"].as_u64().unwrap() >= 25);
}

#[test]
fn coordinate_and_selector_inputs_gate_the_right_pixels() {
    let flat = run("flat", &["x=2.5", "y=1.5"], 4);
    assert_eq!(flat["failures"], json!(["insufficient_change"]));
    let stuck = run("stuck", &["button[name=Layout]", "region=4,2,1,1"], 4);
    assert_eq!(stuck["failures"], json!(["residual_change"]));
    assert_eq!(stuck["result"]["residual"]["pixels"], 1);
    run("limits", &["id=apps:modes", "tol=123", "min_changed=0", "window=7"], 0);
}

#[test]
fn loss_during_the_hold_fails_even_when_pixels_change() {
    let v = run("lost", &["id=apps:modes", "hold_ms=450"], 4);
    assert_eq!(v["failures"], json!(["hover_mismatch"]));
    assert_eq!(v["result"]["first_mismatch"]["id"], "other");
}

#[test]
fn a_failed_capture_still_sends_pointer_left() {
    let v = run("error", &["id=apps:modes"], 1);
    assert!(v["error"]["message"].as_str().unwrap().contains("unsupported"));
}

#[test]
fn rejects_bad_options_before_connecting() {
    for args in [["id=apps:modes", "x=4"], ["x=1", "y=null"], ["#mark", "hold_ms=-1"],
        ["#mark", "tol=256"], ["#mark", "region=1,2,0,1"], ["#mark", "clik=true"]] {
        let r = Command::new(env!("CARGO_BIN_EXE_uzor-dev")).args(["check-hover"]).args(args).output().unwrap();
        assert_eq!(r.status.code(), Some(2), "{r:?}");
    }
}
