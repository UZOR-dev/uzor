//! ICC profiles: the one the output is in, and the name of the one an asset
//! says it is in.
//!
//! Nothing here converts pixels. A profile is read to name it and written to
//! be named: an asset in another profile is what preflight tells of, and the
//! output's profile is what a PDF/X output intent carries.

use std::sync::OnceLock;

/// The header of a profile, before its tag table.
const HEADER: usize = 128;

fn put(out: &mut [u8], at: usize, value: u32) {
    out[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

/// A number with sixteen bits after the point, the way a profile writes its
/// measurements.
fn fixed(value: f64) -> u32 {
    (value.clamp(-2.0, 2.0) * 65536.0).round() as i32 as u32
}

fn text(what: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"text");
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(what.len() as u32 + 1).to_be_bytes());
    out.extend_from_slice(what.as_bytes());
    out.push(0);
    out
}

fn description(what: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"desc");
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(what.len() as u32 + 1).to_be_bytes());
    out.extend_from_slice(what.as_bytes());
    out.push(0);
    // No name in Unicode and no name in a script: the ASCII one is the name.
    out.extend_from_slice(&[0; 4 + 4 + 2 + 1 + 67]);
    out
}

fn xyz(x: f64, y: f64, z: f64) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"XYZ ");
    out.extend_from_slice(&[0; 4]);
    for value in [x, y, z] {
        out.extend_from_slice(&fixed(value).to_be_bytes());
    }
    out
}

/// sRGB from linear light to what a screen shows: a table of 1024 readings,
/// as the profile of the standard itself has it.
fn curve() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"curv");
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&1024_u32.to_be_bytes());
    for index in 0..1024_u32 {
        let x = f64::from(index) / 1023.0;
        let shown = if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
        out.extend_from_slice(&((shown * 65535.0).round() as u32 as u16).to_be_bytes());
    }
    out
}

fn make() -> Vec<u8> {
    // The primaries and the white point of sRGB as they read on D50, the
    // connection space of a profile.
    let mut tags: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"cprt", text("No copyright, use freely")),
        (b"desc", description("sRGB IEC61966-2.1")),
        (b"wtpt", xyz(0.9642, 1.0, 0.8249)),
        (b"rXYZ", xyz(0.4360, 0.2225, 0.0139)),
        (b"gXYZ", xyz(0.3851, 0.7169, 0.0971)),
        (b"bXYZ", xyz(0.1431, 0.0606, 0.7141)),
    ];
    let curve = curve();
    tags.push((b"rTRC", curve.clone()));
    tags.push((b"gTRC", curve.clone()));
    tags.push((b"bTRC", curve));
    // The table lists its tags by name, ascending.
    tags.sort_by(|a, b| a.0.cmp(b.0));

    let mut out = vec![0u8; HEADER + 4 + 12 * tags.len()];
    let mut entries = Vec::with_capacity(tags.len());
    for (name, data) in &tags {
        entries.push((*name, out.len() as u32, data.len() as u32));
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    let size = out.len() as u32;
    put(&mut out, 0, size);
    out[8..12].copy_from_slice(&[0x02, 0x10, 0x00, 0x00]);
    out[12..16].copy_from_slice(b"mntr");
    out[16..20].copy_from_slice(b"RGB ");
    out[20..24].copy_from_slice(b"XYZ ");
    out[24..36].copy_from_slice(&[0x07, 0xEA, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
    out[36..40].copy_from_slice(b"acsp");
    // Perceptual, and the light the measurements were made in.
    put(&mut out, 64, 0);
    put(&mut out, 68, fixed(0.9642));
    put(&mut out, 72, fixed(1.0));
    put(&mut out, 76, fixed(0.8249));
    put(&mut out, HEADER, tags.len() as u32);
    for (index, (name, offset, size)) in entries.iter().enumerate() {
        let at = HEADER + 4 + index * 12;
        out[at..at + 4].copy_from_slice(*name);

        put(&mut out, at + 4, *offset);
        put(&mut out, at + 8, *size);
    }
    out
}

/// The profile of an sRGB display: a version 2 profile of three curves and
/// a matrix, with the primaries and the white point of sRGB. It is what a
/// PDF/X output intent names when the document is sRGB, which is every
/// document whose assets say nothing else.
pub fn srgb() -> &'static [u8] {
    static PROFILE: OnceLock<Vec<u8>> = OnceLock::new();
    PROFILE.get_or_init(make)
}

fn word(icc: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(icc.get(at..at + 4)?.try_into().ok()?))
}

/// The name a tag gives the profile, from its description tag.
fn described(tag: &[u8]) -> Option<String> {
    let count = word(tag, 8)? as usize;
    match tag.get(..4)? {
        // The name in ASCII, ended by a zero that is counted.
        b"desc" | b"text" => {
            let text = tag.get(12..12 + count)?;
            let end = count.saturating_sub(1).min(text.len());
            Some(String::from_utf8_lossy(&text[..end]).trim().to_owned())
        }
        // The name once for every language it is given in: the first is taken.
        b"mluc" => {
            let records = word(tag, 8)? as usize;
            if records == 0 {
                return None;
            }
            // After the signature, four bytes of nothing, the count and the size of a record: the first record is its language, the length of its name and where the name is.
            let (length, offset) = (word(tag, 20)? as usize, word(tag, 24)? as usize);
            let units: Vec<u16> = tag.get(offset..offset + length)?.chunks_exact(2).filter_map(|unit| Some(u16::from_be_bytes(unit.try_into().ok()?))).collect();
            String::from_utf16(&units).ok().map(|name| name.trim().to_owned())
        }
        _ => None,
    }
}

/// What the profile calls itself, from its description tag: the name an
/// asset records in [`super::model::Asset::profile`].
pub fn name(icc: &[u8]) -> Option<String> {
    if icc.len() < HEADER || &icc[36..40] != b"acsp" {
        return None;
    }
    let count = (word(icc, HEADER)? as usize).min(256);
    for index in 0..count {
        let entry = HEADER + 4 + index * 12;
        if icc.get(entry..entry + 4) != Some(b"desc") {
            continue;
        }
        let (offset, size) = (word(icc, entry + 4)? as usize, word(icc, entry + 8)? as usize);
        return described(icc.get(offset..offset.checked_add(size)?.min(icc.len()))?);
    }
    None
}

/// Whether a profile, by the name it gives itself, is sRGB.
pub fn is_srgb(name: &str) -> bool {
    name.to_ascii_lowercase().contains("srgb")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_srgb_profile_is_a_profile_and_says_its_name() {
        let icc = srgb();
        // Its size is what its header says, and it is a whole number of four-byte words.
        assert_eq!(word(icc, 0).unwrap() as usize, icc.len());
        assert_eq!(icc.len() % 4, 0);
        assert_eq!(&icc[36..40], b"acsp");
        assert_eq!(&icc[16..20], b"RGB ");
        // Every tag sits inside the profile and starts with a type it knows.
        let count = word(icc, HEADER).unwrap() as usize;
        assert_eq!(count, 9);
        let mut names = Vec::new();
        for index in 0..count {
            let entry = HEADER + 4 + index * 12;
            let (offset, size) = (word(icc, entry + 4).unwrap() as usize, word(icc, entry + 8).unwrap() as usize);
            assert!(offset + size <= icc.len() && offset % 4 == 0);
            let tag = &icc[offset..offset + size];
            assert!(matches!(&tag[..4], b"curv" | b"desc" | b"text" | b"XYZ "), "{tag:?}");
            names.push(&icc[entry..entry + 4]);
        }
        assert_eq!(names, [&b"bTRC"[..], b"bXYZ", b"cprt", b"desc", b"gTRC", b"gXYZ", b"rTRC", b"rXYZ", b"wtpt"]);
        assert_eq!(name(icc).as_deref(), Some("sRGB IEC61966-2.1"));
    }

    #[test]
    fn the_curve_of_srgb_runs_from_black_to_white_through_its_knee() {
        let icc = srgb();
        // The first tag is the blue curve; the three share their readings.
        let (offset, size) = (word(icc, HEADER + 4 + 4).unwrap() as usize, word(icc, HEADER + 4 + 8).unwrap() as usize);
        let tag = &icc[offset..offset + size];
        assert_eq!(word(tag, 8).unwrap(), 1024);
        let reading = |index: usize| u16::from_be_bytes([tag[12 + 2 * index], tag[13 + 2 * index]]);
        assert_eq!((reading(0), reading(1023)), (0, 65535));
        // Half the light is shown at 0.46 of the signal's range, the gamma of a screen and not a straight line.
        let half = reading(512) as f64 / 65535.0;
        assert!((half - 0.7354).abs() < 0.002, "{half}");
        assert!(reading(1) > 0);
    }

    #[test]
    fn a_name_is_read_from_the_three_shapes_a_description_takes() {
        // A description in Unicode: `mluc`, four bytes of nothing, how many
        // records, how long each is, a record — the language, the length of
        // its name and where the name is — and the names.
        let called = "Adobe RGB (1998)";
        let units: Vec<u16> = called.encode_utf16().collect();
        let mut mluc = Vec::new();
        mluc.extend_from_slice(b"mluc");
        mluc.extend_from_slice(&[0; 4]);
        mluc.extend_from_slice(&1_u32.to_be_bytes());
        mluc.extend_from_slice(&12_u32.to_be_bytes());
        mluc.extend_from_slice(b"enUS");
        mluc.extend_from_slice(&((units.len() * 2) as u32).to_be_bytes());
        mluc.extend_from_slice(&(4 + 4 + 4 + 4 + 12_u32).to_be_bytes());
        for unit in units {
            mluc.extend_from_slice(&unit.to_be_bytes());
        }
        assert_eq!(described(&mluc).as_deref(), Some("Adobe RGB (1998)"));

        // A description in ASCII, and one as plain text.
        assert_eq!(described(&description("Custom CMYK")).as_deref(), Some("Custom CMYK"));
        assert_eq!(described(&text("Plain")).as_deref(), Some("Plain"));
        // What is not a profile has no name.
        assert_eq!(name(b"not a profile at all, far from it, longer than a header"), None);
        assert_eq!(name(&[]), None);
        assert_eq!(name(&mluc), None);
    }
}
