//! SVG path data for vector shapes: the commands a shape may use.
//!
//! Straight lines, quadratic and cubic curves, in absolute or relative
//! form. An arc is refused rather than drawn wrong: a tool that writes the
//! path can give the arc as cubic curves.

use super::error::Error;

/// One command of a path, in the shape's own coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Move(f64, f64),
    Line(f64, f64),
    Quad { cx: f64, cy: f64, x: f64, y: f64 },
    Cubic { c1x: f64, c1y: f64, c2x: f64, c2y: f64, x: f64, y: f64 },
    Close,
}

fn separator(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | b',')
}

/// Reads the number at `i`, past any separators. `None` at a command letter
/// or the end of the data.
fn number(bytes: &[u8], i: &mut usize) -> Option<f64> {
    while *i < bytes.len() && separator(bytes[*i]) {
        *i += 1;
    }
    let start = *i;
    if *i < bytes.len() && (bytes[*i] == b'+' || bytes[*i] == b'-') {
        *i += 1;
    }
    let mut digits = 0;
    while *i < bytes.len() && bytes[*i].is_ascii_digit() {
        *i += 1;
        digits += 1;
    }
    if *i < bytes.len() && bytes[*i] == b'.' {
        *i += 1;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        *i = start;
        return None;
    }
    if *i < bytes.len() && (bytes[*i] | 0x20) == b'e' {
        let mut j = *i + 1;
        if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
            j += 1;
        }
        let mut exponent = 0;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
            exponent += 1;
        }
        if exponent > 0 {
            *i = j;
        }
    }
    std::str::from_utf8(&bytes[start..*i]).ok()?.parse().ok()
}

fn need(bytes: &[u8], i: &mut usize, cmd: u8) -> Result<f64, Error> {
    number(bytes, i).ok_or_else(|| Error::Path(format!("command `{}` is missing a number", cmd as char)))
}

fn at(relative: bool, x: f64, y: f64, nx: f64, ny: f64) -> (f64, f64) {
    if relative { (x + nx, y + ny) } else { (nx, ny) }
}

/// Reads path data into its commands. The pairs after a `M` are lines, as in
/// SVG; `S` and `T` reflect the control point of the curve before them.
pub fn parse(data: &str) -> Result<Vec<Segment>, Error> {
    let bytes = data.as_bytes();
    let (mut i, mut cmd) = (0, b' ');
    let (mut x, mut y) = (0.0, 0.0);
    let (mut start_x, mut start_y) = (0.0, 0.0);
    let (mut c2x, mut c2y) = (0.0, 0.0);
    let (mut qx, mut qy) = (0.0, 0.0);
    let (mut was_cubic, mut was_quad) = (false, false);
    let mut out = Vec::new();
    while i < bytes.len() {
        if separator(bytes[i]) {
            i += 1;
            continue;
        }
        if bytes[i].is_ascii_alphabetic() {
            cmd = bytes[i];
            i += 1;
        } else if cmd == b' ' {
            return Err(Error::Path("the data starts with a number, not a command".into()));
        }
        let relative = cmd.is_ascii_lowercase();
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let nx = need(bytes, &mut i, cmd)?;
                let ny = need(bytes, &mut i, cmd)?;
                (x, y) = at(relative, x, y, nx, ny);
                (start_x, start_y) = (x, y);
                out.push(Segment::Move(x, y));
                cmd = if relative { b'l' } else { b'L' };
                (was_cubic, was_quad) = (false, false);
            }
            b'L' => {
                let nx = need(bytes, &mut i, cmd)?;
                let ny = need(bytes, &mut i, cmd)?;
                (x, y) = at(relative, x, y, nx, ny);
                out.push(Segment::Line(x, y));
                (was_cubic, was_quad) = (false, false);
            }
            b'H' => {
                let n = need(bytes, &mut i, cmd)?;
                x = if relative { x + n } else { n };
                out.push(Segment::Line(x, y));
                (was_cubic, was_quad) = (false, false);
            }
            b'V' => {
                let n = need(bytes, &mut i, cmd)?;
                y = if relative { y + n } else { n };
                out.push(Segment::Line(x, y));
                (was_cubic, was_quad) = (false, false);
            }
            b'C' => {
                let n1 = need(bytes, &mut i, cmd)?;
                let n2 = need(bytes, &mut i, cmd)?;
                let n3 = need(bytes, &mut i, cmd)?;
                let n4 = need(bytes, &mut i, cmd)?;
                let n5 = need(bytes, &mut i, cmd)?;
                let n6 = need(bytes, &mut i, cmd)?;
                let (c1x, c1y) = at(relative, x, y, n1, n2);
                (c2x, c2y) = at(relative, x, y, n3, n4);
                (x, y) = at(relative, x, y, n5, n6);
                out.push(Segment::Cubic { c1x, c1y, c2x, c2y, x, y });
                (was_cubic, was_quad) = (true, false);
            }
            b'S' => {
                let n1 = need(bytes, &mut i, cmd)?;
                let n2 = need(bytes, &mut i, cmd)?;
                let n3 = need(bytes, &mut i, cmd)?;
                let n4 = need(bytes, &mut i, cmd)?;
                let (c1x, c1y) = if was_cubic { (2.0 * x - c2x, 2.0 * y - c2y) } else { (x, y) };
                (c2x, c2y) = at(relative, x, y, n1, n2);
                (x, y) = at(relative, x, y, n3, n4);
                out.push(Segment::Cubic { c1x, c1y, c2x, c2y, x, y });
                (was_cubic, was_quad) = (true, false);
            }
            b'Q' => {
                let n1 = need(bytes, &mut i, cmd)?;
                let n2 = need(bytes, &mut i, cmd)?;
                let n3 = need(bytes, &mut i, cmd)?;
                let n4 = need(bytes, &mut i, cmd)?;
                (qx, qy) = at(relative, x, y, n1, n2);
                (x, y) = at(relative, x, y, n3, n4);
                out.push(Segment::Quad { cx: qx, cy: qy, x, y });
                (was_cubic, was_quad) = (false, true);
            }
            b'T' => {
                let n1 = need(bytes, &mut i, cmd)?;
                let n2 = need(bytes, &mut i, cmd)?;
                (qx, qy) = if was_quad { (2.0 * x - qx, 2.0 * y - qy) } else { (x, y) };
                (x, y) = at(relative, x, y, n1, n2);
                out.push(Segment::Quad { cx: qx, cy: qy, x, y });
                (was_cubic, was_quad) = (false, true);
            }
            b'Z' => {
                out.push(Segment::Close);
                (x, y) = (start_x, start_y);
                (was_cubic, was_quad) = (false, false);
            }
            b'A' => {
                return Err(Error::Path("arc commands are not supported; give the arc as cubic curves".into()));
            }
            other => return Err(Error::Path(format!("unknown command `{}`", other as char))),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1.0e-9
    }

    #[test]
    fn absolute_and_relative_commands_land_on_the_same_points() {
        let absolute = parse("M 10 20 L 30 20 L 30 40 H 10 V 20 Z").unwrap();
        let relative = parse("m10 20l20 0 0 20h-20v-20z").unwrap();
        assert_eq!(absolute, relative);
        assert!(matches!(absolute[0], Segment::Move(x, y) if x == 10.0 && y == 20.0));
        assert_eq!(absolute.last(), Some(&Segment::Close));
    }

    #[test]
    fn curves_reflect_the_control_point_of_the_curve_before() {
        let segs = parse("M0 0 C 0 10, 10 20, 20 20 S 40 0, 40 20 T 60 20").unwrap();
        assert!(matches!(
            segs[1],
            Segment::Cubic { c1x, c1y, c2x, c2y, x, y } if (c1x, c1y, c2x, c2y, x, y) == (0.0, 10.0, 10.0, 20.0, 20.0, 20.0)
        ));
        // `S` mirrors (10, 20) through (20, 20).
        assert!(matches!(
            segs[2],
            Segment::Cubic { c1x, c1y, c2x, c2y, x, y } if (c1x, c1y, c2x, c2y, x, y) == (30.0, 20.0, 40.0, 0.0, 40.0, 20.0)
        ));
        // No quadratic before `T`: the control point is the current point.
        assert!(matches!(segs[3], Segment::Quad { cx, cy, x, y } if (cx, cy, x, y) == (40.0, 20.0, 60.0, 20.0)));
        let quad = parse("M0 0 Q 10 20 20 0 T 40 0").unwrap();
        // `T` mirrors (10, 20) through (20, 0).
        assert!(matches!(quad[2], Segment::Quad { cx, cy, x, y } if close(cx, 30.0) && close(cy, -20.0) && (x, y) == (40.0, 0.0)));
    }

    #[test]
    fn reads_the_compact_number_forms() {
        let segs = parse("M1.5.5L-2+3e0 4E1 5").unwrap();
        assert!(matches!(segs[0], Segment::Move(x, y) if x == 1.5 && y == 0.5));
        assert!(matches!(segs[1], Segment::Line(x, y) if (x, y) == (-2.0, 3.0)));
        assert!(matches!(segs[2], Segment::Line(x, y) if (x, y) == (40.0, 5.0)));
    }

    #[test]
    fn refuses_what_it_cannot_draw() {
        assert!(parse("M0 0 A 5 5 0 0 1 10 10").unwrap_err().to_string().contains("arc"));
        assert!(parse("M0 0 X 1 2").unwrap_err().to_string().contains("unknown command"));
        assert!(parse("10 20").unwrap_err().to_string().contains("starts with a number"));
        assert!(parse("M0").unwrap_err().to_string().contains("missing a number"));
    }
}
