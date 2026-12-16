//! Runs the example script through embedded QuickJS and paints it
//! with the tiny-skia backend. `UZOR_ANIM_OUT=dir` also writes PNG frames.
#![cfg(feature = "quickjs")]

use uzor_anim_js::{AnimParams, AnimScript, JsAnimHost, ORBIT_JS};
use uzor_render_tiny_skia::TinySkiaCpuRenderContext;

fn params() -> AnimParams {
    AnimParams { w: 128.0, h: 128.0, seed: 7, ..Default::default() }
}

#[test]
fn instruments_follow_audio_and_seek_inside_device_surfaces() {
    use uzor::ui::widgets::universal::frame_view::device::{Camera, Device, Simulator, Skin};
    use uzor::Rect;
    let host = JsAnimHost::new().unwrap();
    host.load(uzor_anim_js::INSTRUMENTS_JS).unwrap();
    let mut p = params();
    p.args = [0.0, 0.0, 0.0, 0.0, 0xff8040 as f64, 0xffdf96 as f64, 1.0, 0.0];
    let mut ctx = TinySkiaCpuRenderContext::new(1200, 720, 1.0);
    ctx.clear(tiny_skia::Color::from_rgba8(21, 21, 27, 255));
    let mut buf = Vec::new();
    for name in ["coil", "weave", "lattice", "meter", "dial", "pads", "fader"] {
        let mut anim = host.anim(name);
        anim.frame(1.0, &p, &mut buf).unwrap();
        let quiet = buf.clone();
        p.args[..4].copy_from_slice(&[0.84, 0.64, 0.4, 0.95]);
        anim.frame(1.0, &p, &mut buf).unwrap();
        assert_ne!(quiet, buf, "{name} must respond at fixed time");
        assert!(buf.iter().all(|n| n.is_finite()));
        anim.frame(4.0, &p, &mut buf).unwrap();
        p.args[..4].fill(0.0);
        anim.frame(1.0, &p, &mut buf).unwrap();
        assert_eq!(quiet, buf, "seek to an earlier frame");
    }
    let skin = Skin { frame: "#888891", chrome: "#2b2c35", ink: "#eeeeee",
        accent: "#fc9160", glass: "#0f1018", title: "Signal" };
    for (device, area) in [
        (Device::Desktop { controls_left: false }, Rect::new(44.0, 98.0, 764.0, 524.0)),
        (Device::Phone { camera: Camera::Island }, Rect::new(850.0, 40.0, 306.0, 640.0)),
    ] {
        let sim = Simulator::new(device, area.width as u32, area.height as u32);
        sim.paint(&mut ctx, area, &skin, |ctx, l| {
            let r = l.screen;
            ctx.translate(r.x, r.y);
            p.w = r.width;
            p.h = r.height;
            p.args[..4].copy_from_slice(&[0.64, 0.46, 0.3, 0.62]);
            for (name, opacity) in [("lattice", 0.4), ("coil", 1.0)] {
                p.args[6] = opacity;
                host.anim(name).paint(ctx, 1.0, &p, &mut buf).unwrap();
            }
        });
        let count = ctx.pixels().chunks_exact(4).enumerate().filter(|(i, px)| {
            area.contains((i % 1200) as f64, (i / 1200) as f64) && px[0] > 170 && px[2] < 145
        }).count();
        assert!(count > 300, "missing signal in {device:?}");
    }
    if let Some(dir) = std::env::var_os("UZOR_ANIM_OUT") {
        ctx.pixmap().save_png(std::path::Path::new(&dir).join("devices.png")).unwrap();
    }
}

#[test]
fn orbit_is_deterministic_and_paints() {
    let host = JsAnimHost::new().unwrap();
    host.load(ORBIT_JS).unwrap();
    let mut anim = host.anim("orbit");
    let (mut a, mut b) = (Vec::new(), Vec::new());
    anim.frame(1.25, &params(), &mut a).unwrap();
    anim.frame(1.25, &params(), &mut b).unwrap();
    assert_eq!(a, b, "same (t, params) must give the same ops");
    anim.frame(1.30, &params(), &mut b).unwrap();
    assert_ne!(a, b, "the animation must move");

    let out = std::env::var_os("UZOR_ANIM_OUT");
    let mut scratch = Vec::new();
    for i in 0..8 {
        let mut ctx = TinySkiaCpuRenderContext::new(128, 128, 1.0);
        ctx.clear(tiny_skia::Color::from_rgba8(14, 18, 26, 255));
        anim.paint(&mut ctx, i as f64 * 0.35, &params(), &mut scratch).unwrap();
        let lit = ctx.pixels().chunks_exact(4).filter(|p| p[0] > 200 && p[1] > 150).count();
        assert!(lit > 200, "frame {i}: centre and ring should be visible ({lit} px)");
        if let Some(dir) = &out {
            let p = std::path::Path::new(dir).join(format!("orbit-{i}.png"));
            ctx.pixmap().save_png(p).unwrap();
        }
    }
}

#[test]
fn script_errors_surface() {
    let host = JsAnimHost::new().unwrap();
    let mut missing = host.anim("nope");
    let e = missing.frame(0.0, &params(), &mut Vec::new()).unwrap_err();
    assert!(e.to_string().contains("not registered"), "{e}");
    assert!(host.load("throw new Error('boom')").unwrap_err().to_string().contains("boom"));
}

/// Web parity: node (V8, i.e. what the page runs) must emit the very same
/// op stream as embedded QuickJS. Skipped when node is not installed.
#[test]
fn matches_v8_when_node_available() {
    // A file URL: the manifest dir has backslashes on Windows, and the `\u` of
    // `\uzor-anim-js` would be an escape inside the JS string.
    let dir = format!("file:///{}", env!("CARGO_MANIFEST_DIR").replace('\\', "/"));
    let js = format!(
        "import('{dir}/js/prelude.js').then(async m=>{{await import('{dir}/js/orbit.js');\
         process.stdout.write(JSON.stringify(Array.from(m.uzor_anim_run('orbit',3.7,[128,128,7,40,50,1,0,0,0,0]))))}})"
    );
    let Ok(o) = std::process::Command::new("node").args(["--input-type=module", "-e", &js]).output() else {
        eprintln!("node not found; skipping");
        return;
    };
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v8: Vec<f64> = String::from_utf8(o.stdout).unwrap().trim_matches(|c| c == '[' || c == ']')
        .split(',').map(|s| s.parse().unwrap()).collect();
    let host = JsAnimHost::new().unwrap();
    host.load(ORBIT_JS).unwrap();
    let mut q = Vec::new();
    let p = AnimParams { mouse: Some((40.0, 50.0)), ..params() };
    host.anim("orbit").frame(3.7, &p, &mut q).unwrap();
    assert_eq!(q.len(), v8.len());
    let max = q.iter().zip(&v8).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(max < 1e-9, "quickjs vs v8 max diff {max}");
}

/// A script registered by name runs as the primary of a DOM animation node: laid out by
/// flex, clipped to its box, with its args, and it asks for the next frame.
#[test]
fn script_runs_in_a_dom_node() {
    use uzor::ui::dom::{lay_out, paint_with, AnimFrame, AnimNode, El};
    use uzor::ui::style::{Sheet, State};
    let mut reg = uzor_anim_js::AnimRegistry::new();
    reg.fallback("orbit", Box::new(uzor::render::FnAnim(|_: &mut dyn uzor::render::RenderContext, _: f64, _: &AnimParams| {})));
    let host = JsAnimHost::install(&mut reg, &["orbit"]).unwrap();
    host.load(ORBIT_JS).unwrap();
    assert!(host.has("orbit") && !host.has("nope"));
    let sh = Sheet::parse("div.row { display: flex; padding: 8px } div.av { width: 48px; height: 48px }").unwrap();
    let root = El::new("div.row").child(El::new("div.av").id("av").anim(AnimNode::new("orbit").seed(7).args([1.0])));
    let mut ctx = TinySkiaCpuRenderContext::new(64, 64, 1.0);
    let d = lay_out(&mut ctx, &sh, &root, 0.0, 0.0, 64.0, &|_| State::NONE);
    let r = paint_with(&mut ctx, &d, &mut reg, &AnimFrame::new(1.0, uzor::Rect::new(0.0, 0.0, 64.0, 64.0)));
    assert_eq!((r.painted, r.next), (1, Some(1.0 / 30.0)));
    assert!(reg.last_error("orbit").is_none(), "the JS primary painted");
    let px = ctx.pixels();
    let inside = |x: usize, y: usize| px[(y * 64 + x) * 4 + 3] > 0;
    assert!((0..64).flat_map(|y| (0..64).map(move |x| (x, y))).filter(|&(x, y)| inside(x, y)).count() > 200, "painted");
    assert!((0..64).all(|i| !inside(i, 2) && !inside(2, i) && !inside(i, 61) && !inside(61, i)), "clipped to the 48px box");
}
