//! Single-file delivery of an application built with wasm-bindgen.
//! Inputs are trusted build products, never values from imported documents.

fn append_base64(out: &mut String, bytes: &[u8]) {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for block in bytes.chunks(3) {
        let bits = (u32::from(block[0]) << 16)
            | (u32::from(*block.get(1).unwrap_or(&0)) << 8)
            | u32::from(*block.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i > block.len() {
                out.push('=');
            } else {
                out.push(DIGITS[((bits >> (18 - i * 6)) & 63) as usize] as char);
            }
        }
    }
}

/// Fill one @BINDINGS@ script slot with no-modules bindings, one @WASM@
/// base64 slot and one @NAME@ slot per asset. The supplied HTML owns boot
/// and layout. Substitutions never scan the inserted data.
pub fn standalone(template: &str, bindings: &str, wasm: &[u8], assets: &[(&str, &[u8])])
    -> Result<String, &'static str>
{
    if !wasm.starts_with(b"\0asm\x01\0\0\0") { return Err("invalid wasm header"); }
    if bindings.trim().is_empty() || bindings.to_ascii_lowercase().contains("</script") {
        return Err("invalid inline bindings");
    }
    let mut slots = Vec::new();
    for (name, data) in [("BINDINGS", &[][..]), ("WASM", wasm)].into_iter().chain(assets.iter().copied()) {
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_uppercase() || b == b'_') {
            return Err("invalid asset name");
        }
        let marker = format!("@{name}@");
        let mut positions = template.match_indices(&marker);
        let (offset, _) = positions.next().ok_or("missing slot")?;
        if positions.next().is_some() { return Err("repeated slot"); }
        slots.push((offset, marker.len(), name, data));
    }
    slots.sort_by_key(|s| s.0);
    let mut out = String::with_capacity(template.len() + bindings.len() + wasm.len().div_ceil(3) * 4);
    let mut start = 0;
    for (offset, len, name, data) in slots {
        if offset < start { return Err("overlapping slots"); }
        out.push_str(&template[start..offset]);
        if name == "BINDINGS" { out.push_str(bindings); } else { append_base64(&mut out, data); }
        start = offset + len;
    }
    out.push_str(&template[start..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitutions_are_literal_and_unique() {
        let wasm = b"\0asm\x01\0\0\0";
        let template = "@FONT@/@BINDINGS@/@WASM@";
        assert_eq!(standalone(template, "/*@WASM@*/", wasm, &[("FONT", b"font")]).unwrap(),
            "Zm9udA==//*@WASM@*//AGFzbQEAAAA=");
        assert!(standalone(template, "</ScRiPt>", wasm, &[]).is_err());
        assert!(standalone("@WASM@", "ok", wasm, &[]).is_err());
        assert!(standalone(template, "ok", wasm, &[("FONT", b"x"), ("FONT", b"y")]).is_err());
    }
}
