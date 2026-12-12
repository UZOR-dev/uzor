//! CSS hex colours, read where the document needs the bytes and not only a
//! string: a shadow is a copy of an object in another colour.

/// `#rgb`, `#rrggbb` or `#rrggbbaa`, as red, green, blue and alpha.
pub fn rgba(color: &str) -> Result<[u8; 4], String> {
    let not_one = || format!("{color:?} is not a CSS hex colour like #1a2b3c or #1a2b3c80");
    let hex = color.strip_prefix('#').ok_or_else(not_one)?;
    let bytes = hex.as_bytes();
    let wide = matches!(bytes.len(), 6 | 8);
    if !(bytes.len() == 3 || wide) {
        return Err(not_one());
    }
    let pick = |index: usize| -> Result<u8, String> {
        if wide {
            pair(bytes[index * 2], bytes[index * 2 + 1])
        } else {
            pair(bytes[index], bytes[index])
        }
    };
    let alpha = if bytes.len() == 8 { pair(bytes[6], bytes[7])? } else { 255 };
    Ok([pick(0)?, pick(1)?, pick(2)?, alpha])
}

fn digit(b: u8) -> Result<u8, String> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(format!("{} is not a hex digit", b as char)),
    }
}

fn pair(a: u8, b: u8) -> Result<u8, String> {
    Ok(digit(a)? * 16 + digit(b)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_three_shapes() {
        assert_eq!(rgba("#fff").unwrap(), [255, 255, 255, 255]);
        assert_eq!(rgba("#1a2b3c").unwrap(), [26, 43, 60, 255]);
        assert_eq!(rgba("#FFF8F2aa").unwrap(), [255, 248, 242, 0xaa]);
        assert!(rgba("fff").is_err());
        assert!(rgba("#12345").is_err());
        assert!(rgba("#12g456").is_err());
    }
}
