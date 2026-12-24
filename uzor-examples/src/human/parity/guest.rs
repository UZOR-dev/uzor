//! The only boundary between the viewer and a guest pair. The guest owns both
//! clocks, all input dispatch, assertions, comparison and rasterization.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;
use uzor_framework::parity::{Lab, builtin};

/// Ordering for the case picker only. The Framework owns all inputs,
/// expected values and guest variants.
pub const CASES: [&str; 7] = [
    "dialog_equal", "dialog_value_diverges", "dialog_double_effect",
    "dialog_overlay_shield", "dialog_shifted_hit", "dialog_capture_reset", "dialog_reload",
];

pub fn samples() -> Result<Vec<super::Source>,String> {
    CASES.iter().map(|id| builtin(id).map(super::Source::Embedded)
        .ok_or_else(|| format!("unknown guest case {id}"))).collect()
}

pub const LAYERS: [&str; 4] = ["a", "b", "hits", "pixels"];

/// A fresh session is opened on reload. Products can implement the same
/// interface in their own application or expose GUEST_V1 on loopback.
pub trait Guest {
    fn request(&mut self, command: Value) -> Result<Value, String>;
    fn rgba(&self, layer: &str) -> Option<&[u8]>;
    fn transport(&self) -> &'static str { "adapter" }
}

pub type Mount = Box<dyn Fn() -> Result<Box<dyn Guest>, String>>;

impl Guest for Lab {
    fn transport(&self) -> &'static str { "framework-lab" }
    fn request(&mut self, command:Value) -> Result<Value,String> { Ok(self.command(command)) }
    fn rgba(&self, layer:&str) -> Option<&[u8]> { Lab::rgba(self,layer) }
}

pub fn local() -> Mount { Box::new(|| Ok(Box::new(Lab::default()))) }

// Unsupported input can stop before the requested position or even before
// a frame exists. Prefer the guest's reason to those secondary symptoms.
pub(super) fn missing_reason(report:&Value)->Option<String> {
    for (prefix,part) in [("",report),("a ",&report["a"]),("b ",&report["b"])] {
        if let Some(reason)=part["missing"].as_array().and_then(|v|v.first()) {
            let text=reason.as_str().map(str::to_owned).unwrap_or_else(||reason.to_string());
            if !text.is_empty() {return Some(format!("{prefix}{text}"));}
        }
    }
    None
}

pub fn dimensions(report: &Value) -> Result<(u32, u32), String> {
    let side = |key: &str| report[key].as_u64().filter(|n| (1..=8192).contains(n))
        .map(|n| n as u32).ok_or_else(|| format!("invalid {key}"));
    let (w,h) = (side("width")?, side("height")?);
    if w*h > 8_388_608 { return Err("guest frame exceeds 8 MP".into()); }
    Ok((w,h))
}

/// External adapters own their executable, lifecycle and dependencies. Only
/// the operator selects a port. A case or an RPC cannot start a process.
pub fn loopback(port: u16) -> Mount {
    // The first load runs before the viewer loop. Subsequent interactive
    // reloads retain the short timeout, including after a broken connection.
    let cold = std::cell::Cell::new(true);
    Box::new(move || {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let timeout = Duration::from_secs(3);
        let wire = TcpStream::connect_timeout(&address, timeout).map_err(|e| e.to_string())?;
        wire.set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
        wire.set_write_timeout(Some(timeout)).map_err(|e| e.to_string())?;
        Ok(Box::new(Wire { stream: BufReader::new(wire), frames: Default::default(), cold:cold.replace(false) }))
    })
}

struct Wire {
    stream: BufReader<TcpStream>,
    frames: [Option<Vec<u8>>; 4],
    cold: bool,
}

impl Guest for Wire {
    fn transport(&self) -> &'static str { "loopback-v1" }
    fn request(&mut self, mut command: Value) -> Result<Value,String> {
        let capabilities=command["op"]=="capabilities";
        if !capabilities && command.get("images").is_none(){command["images"] = true.into();}
        let stream = self.stream.get_mut();
        let warm = std::mem::take(&mut self.cold) && command["op"]=="load";
        if warm {
            eprintln!("HUS: waiting for the initial guest frame (clock stopped)");
            stream.set_read_timeout(Some(Duration::from_secs(60))).map_err(|e|e.to_string())?;
        }
        writeln!(stream, "{command}").map_err(|e| e.to_string())?;
        let mut line = Vec::new();
        (&mut self.stream).take(64 << 20).read_until(b'\n', &mut line).map_err(|e| e.to_string())?;
        if line.last() != Some(&b'\n') { return Err("truncated or oversized guest response".into()); }
        let mut report: Value = serde_json::from_slice(&line).map_err(|e| e.to_string())?;
        if warm {
            self.stream.get_ref().set_read_timeout(Some(Duration::from_secs(3))).map_err(|e|e.to_string())?;
        }
        if report["ready"]==false { return Err(missing_reason(&report).unwrap_or_else(||"guest is not ready".into())); }
        // A capabilities reply has no dimensions or PNGs. Keep the last frame.
        if capabilities {return Ok(report);}
        let size = dimensions(&report).map_err(|why|missing_reason(&report).unwrap_or(why))?;
        let images = report.as_object_mut().and_then(|r| r.remove("images")).unwrap_or_default();
        let mut frames: [Option<Vec<u8>>;4] = Default::default();
        for (frame, layer) in frames.iter_mut().zip(LAYERS) {
            *frame = images[layer].as_str().map(|b64| decode(b64, size)).transpose()?;
        }
        self.frames = frames;
        if warm { eprintln!("HUS: initial guest response decoded"); }
        Ok(report)
    }

    fn rgba(&self, layer: &str) -> Option<&[u8]> {
        self.frames[LAYERS.iter().position(|&s| s == layer)?].as_deref()
    }
}

fn decode(data: &str, size: (u32,u32)) -> Result<Vec<u8>,String> {
    let bytes = STANDARD.decode(data).map_err(|e| e.to_string())?;
    let mut reader = png::Decoder::new(bytes.as_slice()).read_info().map_err(|e| e.to_string())?;
    let info = reader.info();
    if (info.width,info.height) != size || info.bit_depth != png::BitDepth::Eight
        || info.color_type != png::ColorType::Rgba {
        return Err("expected RGBA8 PNG matching guest dimensions".into());
    }
    let mut pixels = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    Ok(pixels)
}
