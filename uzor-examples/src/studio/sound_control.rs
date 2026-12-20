//! Stateless Uzor Dev access to a project bank and caller-owned PCM layers.
//! No file, device, pointer or transport access. Packets use the source clock.
use super::{json, Value};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::collections::BTreeSet;
use uzor_framework::production::RATE;

const MAX_FRAMES: usize = 5760;
const MAX_LAYERS: usize = 8;

fn stereo(data: &Value, frames: usize) -> Result<Vec<i16>, String> {
    let encoded = data.as_str().filter(|s| s.len() == (4 * frames).div_ceil(3) * 4)
        .ok_or("expected base64 stereo s16le")?;
    let raw = STANDARD.decode(encoded).map_err(|_| "invalid base64")?;
    if raw.len() != 4 * frames {
        return Err("misaligned stereo packet".into());
    }
    Ok(raw.chunks_exact(2).map(|p| i16::from_le_bytes([p[0], p[1]])).collect())
}

fn flag(p: &Value, key: &str) -> Result<bool, String> {
    match p.get(key) {
        Some(v) => v.as_bool().ok_or_else(|| format!("invalid {key}")),
        None => Ok(false),
    }
}

pub(super) fn query(score: &Value, p: &Value) -> Result<Value, String> {
    match p["kind"].as_str() {
        Some("catalog") => {
            let entries: Vec<_> = super::model::list(&score["bank"]).iter()
                .map(|r| json!({"id": r["id"], "label": r["label"]})).collect();
            Ok(json!({"items": entries, "assigned": score["kit"], "rate": RATE}))
        }
        Some("packet") => packet(p),
        _ => Err("expected catalog or packet".into()),
    }
}

fn packet(p: &Value) -> Result<Value, String> {
    let first = p["sourceSample"].as_u64().ok_or("expected first source sample")?;
    let frames = p["frames"].as_u64().filter(|n| (1..=MAX_FRAMES as u64).contains(n))
        .ok_or("expected 1..5760 frames")? as usize;
    let end = first.checked_add(frames as u64).ok_or("source range overflow")?;
    if p["rate"].as_u64() != Some(u64::from(RATE)) {
        return Err("expected 48 kHz".into());
    }
    let dry = stereo(&p["original"], frames)?;
    let layers = p["layers"].as_array().filter(|v| (1..=MAX_LAYERS).contains(&v.len()))
        .ok_or("expected 1..8 layers including the remainder")?;
    let bypass = flag(p, "bypass")?;
    let solo = layers.iter().any(|r| r["solo"] == true);
    let mut ids = BTreeSet::new();
    let mut check = vec![0i32; dry.len()];
    let mut mix = vec![0f64; dry.len()];
    let mut meters = vec![];
    for row in layers {
        let id = row["id"].as_str().filter(|s| !s.is_empty() && s.len() <= 64)
            .ok_or("invalid layer ID")?;
        if !ids.insert(id) {
            return Err("duplicate layer ID".into());
        }
        let muted = flag(row, "mute")?;
        let enabled = (flag(row, "solo")? || !solo) && !muted;
        let db = match row.get("gainDb") {
            Some(v) => v.as_f64().filter(|x| (-90.0..=12.0).contains(x)).ok_or("invalid gain")?,
            None => 0.0,
        };
        let gain = if enabled { 10_f64.powf(db / 20.) } else { 0. };
        let mut peak = 0u16;
        for (i, sample) in stereo(&row["pcm"], frames)?.into_iter().enumerate() {
            check[i] += i32::from(sample);
            mix[i] += f64::from(sample) * gain;
            peak = peak.max(sample.unsigned_abs());
        }
        meters.push(json!({"id": id, "inputPeak": peak, "enabled": enabled, "gainDb": db}));
    }
    if check.iter().zip(&dry).any(|(&sum, &x)| sum != i32::from(x)) {
        return Err("layer sum differs from original PCM".into());
    }
    let mut clipped = 0;
    let mut raw = Vec::with_capacity(4 * frames);
    for (&value, original) in mix.iter().zip(dry) {
        let output = if bypass { f64::from(original) } else { value.round() };
        if !(-32768.0..=32767.0).contains(&output) {
            clipped += 1;
        }
        raw.extend_from_slice(&(output as i16).to_le_bytes());
    }
    Ok(json!({"sourceSample": first, "endSample": end, "rate": RATE, "frames": frames,
        "bypass": bypass, "layers": meters, "clippedSamples": clipped, "pcm": STANDARD.encode(raw)}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_sum_solo_mute_gain_and_bypass() {
        let encode = |x: i16| STANDARD.encode([x.to_le_bytes(), (-x).to_le_bytes()].concat());
        let mut p = json!({"sourceSample":392736000, "rate":48000, "frames":1,
            "original":encode(8000), "layers":[
            {"id":"a", "pcm":encode(16000)}, {"id":"b", "pcm":encode(-8000)}]});
        assert_eq!(packet(&p).unwrap()["pcm"], encode(8000));
        p["layers"][0]["solo"] = json!(true);
        assert_eq!(packet(&p).unwrap()["pcm"], encode(16000));
        p["layers"][0]["gainDb"] = json!(12);
        assert_eq!(packet(&p).unwrap()["clippedSamples"], 2);
        p["layers"][0]["mute"] = json!(true);
        assert_eq!(packet(&p).unwrap()["pcm"], encode(0));
        p["bypass"] = json!(true);
        assert_eq!(packet(&p).unwrap()["pcm"], encode(8000));
        p["layers"][1]["pcm"] = json!(encode(0));
        assert!(packet(&p).is_err());
    }
}
