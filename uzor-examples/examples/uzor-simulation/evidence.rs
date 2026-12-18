//! Export uses the same operations, geometry and painters as the window.
use std::{fs, path::Path};
use serde_json::{json, Value};
use uzor::Rect;
use uzor_render_tiny_skia::TinySkiaCpuRenderContext;

use crate::contact::P;
use crate::lab::Edit;
use crate::replay::{END, HZ};
use crate::sketch::View;
use crate::ui::{Desk, H, W};

fn image(desk: &Desk, path: &Path) -> Result<(), String> {
    let mut cpu = TinySkiaCpuRenderContext::new(W as u32, H as u32, 1.);
    desk.draw(&mut cpu, Rect::new(0., 0., W, H));
    let bytes = cpu.pixmap().encode_png().map_err(|e| e.to_string())?;
    fs::write(path, bytes).map_err(|e| e.to_string())
}

fn log(dir: &Path, name: &str, data: &Value) -> Result<(), String> {
    fs::write(dir.join(name), serde_json::to_vec_pretty(data).unwrap()).map_err(|e| e.to_string())
}

fn edit(desk: &mut Desk, op: Edit) -> Result<(), String> {
    desk.lab.apply(desk.lab.revision.get(), op).map_err(String::from)
}

pub fn preview(desk: &mut Desk) -> Result<(), String> {
    edit(desk, Edit::Sample)?;
    let v = View::Perspective;
    let middle = desk.lab.wall().unwrap().points[1];
    edit(desk, Edit::Select(v, v.project(middle, 0.)))?;
    edit(desk, Edit::Move(v, 1, v.project(P(-0.6, -0.5), 0.)))
}

pub fn export(dir: &Path, reel: bool) -> Result<(), String> {
    fs::create_dir(dir).map_err(|e| e.to_string())?;
    let mut desk = Desk::default();
    let mut frame = 0;
    let mut capture = |d: &mut Desk, from: usize, to: usize, step: usize| -> Result<(), String> {
        if reel {
            for t in (from..=to).step_by(step) {
                edit(d, Edit::Seek(t))?;
                image(d, &dir.join(format!("{frame:04}.png")))?;
                frame += 1;
            }
        }
        Ok(())
    };
    let matched = 390;
    let original = desk.lab.trace_json();
    capture(&mut desk, 0, matched, HZ / 24)?;
    edit(&mut desk, Edit::Seek(matched))?;
    image(&desk, &dir.join("before.png"))?;
    preview(&mut desk)?;
    image(&desk, &dir.join("preview.png"))?;
    for _ in 0..18 { capture(&mut desk, matched, matched, 1)?; }
    edit(&mut desk, Edit::Apply)?;
    let t = desk.lab.trace.divergence(&desk.lab.baseline).ok_or("example missed wall")?;
    let edited = desk.lab.trace_json();
    let poses: Vec<_> = [0, t - 1, t, t + 1, matched, END].into_iter().map(|tick| {
        desk.lab.inspect("sim-pose", &json!({"tick":tick})).unwrap().unwrap()
    }).collect();
    edit(&mut desk, Edit::Seek(t))?;
    image(&desk, &dir.join("contact.png"))?;
    capture(&mut desk, 0, t - 1, HZ / 24)?;
    capture(&mut desk, t, t + 23, 1)?;
    capture(&mut desk, t + 24, matched, HZ / 24)?;
    edit(&mut desk, Edit::Seek(matched))?;
    image(&desk, &dir.join("after.png"))?;
    log(dir, "trace.json", &edited)?;
    edit(&mut desk, Edit::Undo)?;
    if desk.lab.trace != desk.lab.baseline { return Err("undo mismatch".into()); }
    image(&desk, &dir.join("reverted.png"))?;
    capture(&mut desk, t - 60, matched, HZ / 24)?;
    let reverted = desk.lab.trace_json();
    log(dir, "replay.json", &json!({"before":original, "after":edited, "reverted":reverted,
        "matched":matched, "poses":poses, "frames":frame, "fps":24}))
}
