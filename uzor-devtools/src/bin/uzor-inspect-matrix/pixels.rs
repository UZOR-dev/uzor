//! The v1 planes use straight RGBA8. Compare decoded bytes, including alpha.
use crate::{err, read_bounded, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::path::Path;

pub const PLANES: [&str;4] = ["a","b","hits","pixels"];
const MAX_BYTES: u64 = 40 * 1024 * 1024;

pub fn save(dir: &Path, position: usize, last: bool, images: &Value, frame: &mut Value,
            bytes_left: &mut u64) -> Result<()> {
    for k in PLANES {
        let data = images[k].as_str().ok_or_else(|| format!("missing images.{k}"))?;
        if data.len() as u64 > MAX_BYTES*4/3 + 4 { return Err(format!("oversized images.{k}")); }
        let bytes = STANDARD.decode(data).map_err(|e| format!("invalid images.{k}: {e}"))?;
        *bytes_left = bytes_left.checked_sub(bytes.len() as u64).ok_or("matrix PNG budget exceeded")?;
        let name = if last { format!("{k}.png") } else { format!("{position:04}-{k}.png") };
        std::fs::write(dir.join(&name), bytes).map_err(err)?;
        frame[k] = json!(name);
    }
    Ok(())
}

pub fn load(dir: &Path, frame: &Value, k: &str, size: (u32,u32)) -> Result<Vec<u8>> {
    let name = frame[k].as_str().ok_or_else(|| format!("missing {k} plane"))?;
    let path = crate::local_file(dir, name)?;
    let bytes = read_bounded(&path, MAX_BYTES)?;
    let mut image = png::Decoder::new(bytes.as_slice()).read_info().map_err(err)?;
    let i = image.info();
    if (i.width,i.height) != size || i.color_type != png::ColorType::Rgba
        || i.bit_depth != png::BitDepth::Eight || i.animation_control.is_some() {
        return Err(format!("expected static RGBA8 {}x{} at {name}",size.0,size.1));
    }
    let mut rgba = vec![0;image.output_buffer_size()];
    image.next_frame(&mut rgba).map_err(err)?;
    image.finish().map_err(err)?;
    Ok(rgba)
}

pub fn delta(a: &[u8], b: &[u8], w: u32) -> Value {
    let mut first = Value::Null;
    let mut changed = 0u64;
    let mut max = 0;
    for (i,(left,right)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
        if left == right { continue; }
        if changed == 0 {
            first = json!({"x":i as u32%w,"y":i as u32/w,"a":left,"b":right});
        }
        changed += 1;
        for (x,y) in left.iter().zip(right) { max = max.max(x.abs_diff(*y)); }
    }
    json!({"changed":changed,"max_delta":max,"first":first})
}
