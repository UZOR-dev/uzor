//! Small, portable one-shot banks. Only explicit WAV data is loaded. A
//! project or a command can select an ID, never a filesystem location.
use super::model::TRACKS;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use uzor_framework::production::RATE;

const MAX_ITEMS: usize = 64;
const MAX_ENCODED: usize = 6 * 1024 * 1024;
const MAX_SECONDS: usize = 8;
type Stereo = [f32; 2];

fn entries(score: &Value) -> Result<&[Value], String> {
    let list = match score.get("bank") {
        None => &[][..],
        Some(v) => v.as_array().filter(|a| a.len() <= MAX_ITEMS)
            .ok_or("expected an array of up to 64 samples")?.as_slice(),
    };
    let mut ids = std::collections::BTreeSet::new();
    let mut bytes = 0;
    for row in list {
        let id = row["id"].as_str().ok_or("missing sample ID")?;
        if id.is_empty() || id.len() > 40 || id == "synth"
            || !id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            || !ids.insert(id)
        {
            return Err("invalid or duplicate sample ID".into());
        }
        let label = row["label"].as_str().ok_or("missing sample label")?;
        if label.trim().is_empty() || label.chars().count() > 64 || label.chars().any(char::is_control) {
            return Err(format!("invalid label for sample {id}"));
        }
        bytes += row["wav"].as_str().ok_or("missing WAV")?.len();
        if bytes > MAX_ENCODED { return Err("encoded bank exceeds 6 MiB".into()); }
    }
    if let Some(kit) = score.get("kit") {
        for (voice, id) in kit.as_object().ok_or("expected drum kit map")? {
            if !TRACKS.contains(&voice.as_str()) || !id.as_str().is_some_and(|s| ids.contains(s)) {
                return Err(format!("unknown drum assignment for {voice}"));
            }
        }
    }
    Ok(list)
}

pub(super) fn validate(score: &Value) -> Result<(), String> {
    for row in entries(score)? {
        // Validate even unassigned assets at the project load boundary.
        clip(row)?;
    }
    Ok(())
}

pub(super) fn voices(score: &Value) -> Result<[Option<Vec<Stereo>>; 4], String> {
    let mut out: [Option<Vec<Stereo>>; 4] = std::array::from_fn(|_| None);
    for row in entries(score)? {
        let mut rendered = None;
        for (k, voice) in TRACKS.iter().enumerate() {
            if score["kit"][*voice] == row["id"] {
                if rendered.is_none() {
                    let (rate, data) = clip(row)?;
                    rendered = Some(resample(rate, data));
                }
                out[k] = rendered.clone();
            }
        }
    }
    Ok(out)
}

pub(super) fn label(score: &Value, k: usize) -> String {
    let id = &score["kit"][TRACKS[k]];
    score["bank"].as_array().and_then(|list| list.iter().find(|r| r["id"] == *id))
        .and_then(|r| r["label"].as_str()).unwrap_or("Synth").to_owned()
}

/// Omission steps through the bank in score order, then back to the synth.
/// An explicit sample ID is idempotent. Validate before mutating the score.
pub(super) fn assign(score: &mut Value, k: usize, v: Option<&Value>) -> Result<(), String> {
    let voice = *TRACKS.get(k).ok_or("unknown drum voice")?;
    let list = entries(score)?;
    let next = match v {
        None => {
            if list.is_empty() { return Err("empty sample bank".into()); }
            let at = list.iter().position(|row| row["id"] == score["kit"][voice]);
            list.get(at.map_or(0, |i| i + 1)).map(|r| r["id"].clone())
        }
        Some(value) if value.is_null() || value == "synth" => None,
        Some(value) if list.iter().any(|r| r["id"] == *value) => Some(value.clone()),
        _ => return Err("unknown sample ID".into()),
    };
    if let Some(id) = next {
        score["kit"][voice] = id;
    } else if let Some(kit) = score.get_mut("kit").and_then(Value::as_object_mut) {
        kit.remove(voice);
        if kit.is_empty() { score.as_object_mut().unwrap().remove("kit"); }
    }
    Ok(())
}

/// Decode a project-bound one-shot on the common sample clock.
pub(super) fn one_shot(entry:&Value)->Result<Vec<Stereo>,String>{
    let (rate,data)=clip(entry)?;
    Ok(resample(rate,data))
}

fn clip(entry: &Value) -> Result<(u32, Vec<Stereo>), String> {
    let bytes = STANDARD.decode(entry["wav"].as_str().ok_or("missing WAV")?)
        .map_err(|_| "invalid sample base64")?;
    decode(&bytes).map_err(|why| format!("sample {}: {why}", entry["id"]))
}

fn u16le(b: &[u8]) -> u16 { u16::from_le_bytes([b[0], b[1]]) }
fn u32le(b: &[u8]) -> u32 { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) }

fn decode(b: &[u8]) -> Result<(u32, Vec<Stereo>), &'static str> {
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("expected RIFF/WAVE");
    }
    let len = (u32le(&b[4..]) as usize).checked_add(8).ok_or("invalid RIFF size")?;
    if !(12..=b.len()).contains(&len) { return Err("truncated RIFF"); }
    let mut chunks = &b[12..];
    let mut sampler_metadata = false;
    let (mut fmt, mut audio) = (None, None);
    while b.len() - chunks.len() < len {
        let remaining = len - (b.len() - chunks.len());
        if remaining < 8 { return Err("partial WAV chunk"); }
        let size = u32le(&chunks[4..]) as usize;
        // Some sampler exports add 'atem' metadata before the audio without
        // increasing the outer RIFF size. Only accept that layout if the
        // final data chunk ends exactly at the physical file boundary.
        if size > remaining - 8 && !(sampler_metadata && &chunks[..4] == b"data" && size == chunks.len() - 8) {
            return Err("chunk crosses RIFF boundary");
        }
        let body = chunks[8..].get(..size).ok_or("truncated WAV chunk")?;
        match &chunks[..4] {
            b"atem" => sampler_metadata = true,
            b"fmt " if fmt.is_none() => fmt = Some(body),
            b"data" if audio.is_none() => audio = Some(body),
            b"fmt " | b"data" => return Err("duplicate WAV chunk"),
            _ => {}
        }
        chunks = &chunks[8 + size..];
        if size % 2 != 0 && !chunks.is_empty() { chunks = &chunks[1..]; }
    }
    let f = fmt.filter(|v| v.len() >= 16).ok_or("missing WAV format")?;
    let data = audio.filter(|v| !v.is_empty()).ok_or("missing WAV samples")?;
    let mut tag = u16le(f);
    let channels = u16le(&f[2..]) as usize;
    let rate = u32le(&f[4..]);
    let bits = u16le(&f[14..]);
    if !(1..=2).contains(&channels) || !(8000..=192000).contains(&rate) {
        return Err("expected mono or stereo WAV at 8 to 192 kHz");
    }
    if tag == 0xfffe {
        // WAVE_FORMAT_EXTENSIBLE, including the full subtype GUID.
        if f.len() < 40 || u16le(&f[16..]) < 22 || 18 + u16le(&f[16..]) as usize > f.len()
            || f[26..40] != [0,0,0,0,16,0,128,0,0,170,0,56,155,113]
        {
            return Err("invalid extensible WAV format");
        }
        let mask = u32le(&f[20..]);
        if mask != 0 && mask != (if channels == 1 { 4 } else { 3 }) {
            return Err("unsupported WAV channel layout");
        }
        tag = u16le(&f[24..]);
        let valid = u16le(&f[18..]);
        if valid > bits || (tag == 3 && valid != 0 && valid != bits) {
            return Err("unsupported WAV bit precision");
        }
    }
    if !matches!((tag, bits), (1, 8 | 16 | 24 | 32) | (3, 32 | 64)) {
        return Err("expected PCM8/16/24/32 or float32/64");
    }
    let width = bits as usize / 8;
    let stride = width * channels;
    if u16le(&f[12..]) as usize != stride || u32le(&f[8..]) != stride as u32 * rate
        || data.len() % stride != 0
    {
        return Err("inconsistent WAV sample alignment");
    }
    if data.len() / stride > MAX_SECONDS * rate as usize {
        return Err("one-shot exceeds eight seconds");
    }
    let scalar = |p: &[u8]| match (tag, bits) {
        (1, 8) => (p[0] as f32 - 128.) / 128.,
        (1, 16) => u16le(p) as i16 as f32 / 32768.,
        (1, 24) => i32::from_le_bytes([0, p[0], p[1], p[2]]) as f32 / 2147483648.,
        (1, 32) => u32le(p) as i32 as f32 / 2147483648.,
        (3, 32) => f32::from_bits(u32le(p)),
        (3, 64) => f64::from_le_bytes(p[..8].try_into().unwrap()) as f32,
        _ => unreachable!(),
    };
    let mut out = Vec::with_capacity(data.len() / stride);
    for frame in data.chunks_exact(stride) {
        let left = scalar(frame);
        let right = if channels == 1 { left } else { scalar(&frame[width..]) };
        if !left.is_finite() || !right.is_finite() || left.abs().max(right.abs()) > 32. {
            return Err("invalid sample amplitude");
        }
        out.push([left, right]);
    }
    Ok((rate, out))
}

/// A zero-phase windowed sinc table. Source positions are derived from the
/// absolute output sample, so a rounded rate ratio never accumulates error.
fn resample(rate: u32, input: Vec<Stereo>) -> Vec<Stereo> {
    if rate == RATE { return input; }
    let count = ((input.len() as u64 * RATE as u64 + rate as u64 / 2) / rate as u64).max(1);
    let mut gcd = rate;
    let mut rem = RATE;
    while rem != 0 { (gcd, rem) = (rem, gcd % rem); }
    let phases = (RATE / gcd).min(1024);
    let scale = (RATE as f64 / rate as f64).min(1.);
    let radius = (16. / scale).ceil() as usize;
    let cutoff = scale * 0.94;
    let mut taps = Vec::with_capacity((phases as usize + 1) * radius * 2);
    for phase in 0..=phases {
        for j in 0..2 * radius {
            let distance = j as f64 + 1. - radius as f64 - phase as f64 / phases as f64;
            let x = std::f64::consts::PI * distance;
            let sinc = if x == 0. { cutoff } else { (x * cutoff).sin() / x };
            let window = 0.5 + 0.5 * (x / radius as f64).cos();
            taps.push((window * sinc) as f32);
        }
    }
    let mut output = Vec::with_capacity(count as usize);
    for i in 0..count {
        let pos = i * rate as u64;
        let center = (pos / RATE as u64) as usize;
        let phase = ((pos % RATE as u64) as u32 * phases + RATE / 2) / RATE;
        let first = center.saturating_sub(radius - 1);
        let last = (center + radius + 1).min(input.len());
        let offset = phase as usize * 2 * radius + first + radius - 1 - center;
        let mut sum = [0.; 2];
        let mut norm = 0.;
        for (frame, &gain) in input[first..last].iter().zip(&taps[offset..]) {
            norm += gain;
            sum[0] += frame[0] * gain;
            sum[1] += frame[1] * gain;
        }
        output.push([sum[0] / norm, sum[1] / norm]);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn chunk(wav: &mut Vec<u8>, id: &[u8; 4], bytes: &[u8]) {
        wav.extend(id);
        wav.extend((bytes.len() as u32).to_le_bytes());
        wav.extend(bytes);
        if bytes.len() % 2 == 1 { wav.push(0); }
    }

    fn wave(channels: u16, rate: u32, bits: u16, tag: u16, data: &[u8]) -> Vec<u8> {
        let stride = channels * (bits / 8);
        let mut b = b"RIFF\0\0\0\0WAVE".to_vec();
        let mut f = tag.to_le_bytes().to_vec();
        f.extend(channels.to_le_bytes());
        f.extend(rate.to_le_bytes());
        f.extend((rate * stride as u32).to_le_bytes());
        f.extend(stride.to_le_bytes());
        f.extend(bits.to_le_bytes());
        if tag == 0xfffe {
            f.extend(22u16.to_le_bytes());
            f.extend(bits.to_le_bytes());
            f.extend(4u32.to_le_bytes());
            f.extend([3,0,0,0,0,0,16,0,128,0,0,170,0,56,155,113]);
        }
        chunk(&mut b, b"fmt ", &f);
        chunk(&mut b, b"JUNK", &[7,8,9]);
        chunk(&mut b, b"data", data);
        let size = (b.len() - 8) as u32;
        b[4..8].copy_from_slice(&size.to_le_bytes());
        b
    }

    #[test]
    fn wav_chunks_keep_layout_float_headroom_and_signed_24_bit() {
        let mut data = wave(2, RATE, 24, 1, &[0,0,128, 0,0,64, 0,0,32, 0,0,192]);
        data.extend(b"extra metadata after RIFF");
        assert_eq!(decode(&data).unwrap().1, [[-1., 0.5], [0.25, -0.5]]);
        let mut f = wave(1, 192000, 64, 0xfffe, &1.5f64.to_le_bytes());
        assert_eq!(decode(&f).unwrap(), (192000, vec![[1.5, 1.5]]));
        f[40] = 3;
        assert!(decode(&f).is_err());
        let mut bad = wave(1, RATE, 16, 1, &[0,1]);
        bad.pop();
        assert!(decode(&bad).is_err());
        assert!(decode(&wave(1, RATE, 32, 3, &f32::NAN.to_le_bytes())).is_err());
        assert!(decode(&wave(1, RATE, 24, 1, &[0,1])).is_err());
    }

    #[test]
    fn late_sampler_metadata_must_not_hide_the_end_of_a_complete_take() {
        let mut b = wave(1, RATE, 16, 1, &[0,64,0,192]);
        let n = (b.len() - 8 - 2) as u32;
        b[4..8].copy_from_slice(&n.to_le_bytes());
        assert!(decode(&b).is_err());
        b[36..40].copy_from_slice(b"atem");
        assert_eq!(decode(&b).unwrap().1, [[0.5;2],[-0.5;2]]);
        b.pop();
        assert!(decode(&b).is_err());
    }

    #[test]
    fn conversion_preserves_clock_and_filters_above_project_nyquist() {
        let dc = resample(44100, vec![[0.8,-0.5]; 441]);
        assert_eq!(dc.len(), 480);
        assert!(dc.iter().all(|v| (v[0]-0.8).abs() < 1e-5 && (v[1]+0.5).abs() < 1e-5));
        let input = (0..1920).map(|i| {
            let phase = std::f32::consts::TAU * i as f32 / 192.;
            [(phase * 2.).sin(), (phase * 40.).sin()]
        }).collect();
        let out = resample(192000, input);
        assert_eq!(out.len(), 480);
        let mid = &out[32..448];
        assert!(mid.iter().any(|v| v[0] > 0.95));
        assert!(mid.iter().all(|v| v[1].abs() < 0.001));
    }

    #[test]
    fn kit_assignment_is_atomic_and_round_trips_with_the_score() {
        let a = STANDARD.encode(wave(1, RATE, 16, 1, &[0,64,0,192]));
        let b = STANDARD.encode(wave(1, RATE, 8, 1, &[128,0]));
        let mut s = json!({"bank":[{"id":"a","label":"Thump","wav":a},{"id":"b","label":"Tick","wav":b}]});
        validate(&s).unwrap();
        assert!(voices(&s).unwrap().iter().all(Option::is_none));
        assign(&mut s, 0, None).unwrap();
        assert_eq!(label(&s, 0), "Thump");
        assign(&mut s, 2, Some(&json!("b"))).unwrap();
        let saved: Value = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        let kit = voices(&saved).unwrap();
        assert_eq!(kit[0].as_ref().unwrap(), &vec![[0.5;2],[-0.5;2]]);
        assert_eq!(kit[2].as_ref().unwrap(), &vec![[0.;2],[-1.;2]]);
        assert!(assign(&mut s, 0, Some(&json!("missing"))).is_err());
        assert_eq!(s, saved);
        assign(&mut s, 0, None).unwrap();
        assert_eq!(label(&s, 0), "Tick");
        assign(&mut s, 0, None).unwrap();
        assert_eq!(label(&s, 0), "Synth");
        assign(&mut s, 2, Some(&json!("synth"))).unwrap();
        assert!(s.get("kit").is_none());
        s["bank"][1]["wav"] = json!("broken");
        assert!(validate(&s).is_err());
    }
}
