#[cfg(target_arch="wasm32")]
use wasm_bindgen::prelude::*;
/// Keep the canvas recording and the observed input together in one browser download.
#[cfg(target_arch="wasm32")]
#[wasm_bindgen]
pub fn capture_bundle(trace:&str,movie:&[u8])->Result<Vec<u8>,JsValue>{
    use std::io::{Cursor,Write};
    let mut zip=zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opt=zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let take:serde_json::Value=serde_json::from_str(trace).map_err(|e|JsValue::from_str(&e.to_string()))?;
    let project=take["initial"].to_string();
    for (name,data) in [("take.json",trace.as_bytes()),("project.json",project.as_bytes()),("screen.webm",movie)]{
        zip.start_file(name,opt).map_err(|e|JsValue::from_str(&e.to_string()))?;
        zip.write_all(data).map_err(|e|JsValue::from_str(&e.to_string()))?;
    }
    Ok(zip.finish().map_err(|e|JsValue::from_str(&e.to_string()))?.into_inner())
}
