//! Exercise watch output against a local fixture with two distinct screenshots.
use std::{fs, process::Command, sync::Arc, time::Duration};

use base64::Engine as _;
use serde_json::{json, Value};
use uzor_devtools::{Discovery, DiscoveryInfo, Rpc, Server, Token, METHODS, PROTOCOL_VERSION};

fn png(pixel: u8) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.write_header().unwrap().write_image_data(&[pixel]).unwrap();
    bytes
}

struct App;

impl Rpc for App {
    fn handle_json(&self, request: &str) -> String {
        let req: Value = serde_json::from_str(request).unwrap();
        assert_eq!(req["method"], "watch");
        assert_eq!(req["params"]["ids"], json!(["123"]));
        let mut result = json!({
            "window": 2, "baseline": {"items":[["123",1,2,3,4,false,false]], "total":1, "fields":{}},
            "changes":[{"t_ms":40,"removed":["123"]}], "elapsed_ms":80,
            "samples":3, "frames":2, "truncated":false
        });
        if req["params"]["screenshots"] == true {
            for (phase, pixel) in [("before", 0), ("after", 255)] {
                result[phase] = json!({"width":1,"height":1,"source":"offscreen",
                    "png_base64":base64::engine::general_purpose::STANDARD.encode(png(pixel))});
            }
        }
        json!({"ok":true,"result":result}).to_string()
    }

    fn events_since(&self, _: u64, _: Duration) -> Vec<Value> {
        unreachable!()
    }
}

#[test]
fn watch_exports_portable_json_and_optional_pngs_without_printing_base64() {
    assert!(METHODS.contains(&"watch"));
    let token = Token::generate().unwrap();
    let server = Server::start(Arc::new(App), token.clone()).unwrap();
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("uzor-watch-{pid}-{}", server.port()));
    let discovery = Discovery::publish_in(&dir, &DiscoveryInfo {
        app: "fixture".into(), pid, port: server.port(), token: token.to_hex(), protocol: PROTOCOL_VERSION,
    }).unwrap();
    let run = |images: bool, path: Option<&str>| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_uzor-dev"));
        cmd.arg("--file").arg(discovery.path()).args(["watch", "id=123"]).arg(format!("screenshots={images}"));
        if let Some(path) = path {
            cmd.arg("-o").arg(dir.join(path));
        }
        let reply = cmd.output().unwrap();
        assert!(reply.status.success(), "{reply:?}");
        let stdout = String::from_utf8(reply.stdout).unwrap();
        assert!(!stdout.contains("png_base64") && !stdout.contains("iVBOR"));
        let envelope: Value = serde_json::from_str(&stdout).unwrap();
        let result = &envelope["result"];
        assert_eq!(result["changes"], json!([{"t_ms":40,"removed":["123"]}]));
        if let Some(path) = path {
            let file = dir.join(path);
            assert_eq!(serde_json::from_slice::<Value>(&fs::read(&file).unwrap()).unwrap(), *result);
            fs::remove_file(file).unwrap();
        }
        result.clone()
    };
    assert!(run(false, Some("plain.json")).get("before").is_none());
    assert!(run(true, None)["before"].get("path").is_none());
    let report = run(true, Some("menu.toggle.json"));
    for (phase, pixel) in [("before", 0), ("after", 255)] {
        let name = format!("menu.toggle-{phase}.png");
        assert_eq!(report[phase]["path"], name);
        assert_eq!(report[phase]["width"], 1);
        assert_eq!(fs::read(dir.join(&name)).unwrap(), png(pixel));
        fs::remove_file(dir.join(&name)).unwrap();
    }
    drop(discovery);
    fs::remove_dir(dir).unwrap();
}
