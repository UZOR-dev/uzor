//! The markup of a text frame. `{name}` at the start of a line lays a named
//! style over the frame's own for that line; `<name>` around a stretch of
//! text lays one over it for that stretch. `<b>` and `<i>` are two that need
//! no name. A tag left open, or one that closes another, is an error with
//! the line's text in it, never a guess; and a `<` that does not open a tag
//! is a `<`.

use std::collections::BTreeMap;

use super::super::error::Error;
use super::super::model::{Style, TextStyle};

/// One stretch of a line, set in one style.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub text: String,
    pub style: TextStyle,
}

/// `line` as its pieces. The first is the frame's style with whatever a
/// leading `{name}` laid over it.
pub fn pieces(line: &str, frame_style: &TextStyle, styles: &BTreeMap<String, Style>) -> Result<Vec<Piece>, Error> {
    let mut base = frame_style.clone();
    let mut rest = line;
    if let Some((name, after)) = line.strip_prefix('{').and_then(|after| after.split_once('}')) {
        if let Some(style) = styles.get(name) {
            base = style.over(&base);
            rest = after;
        }
    }
    let named = |name: &str, current: &TextStyle| -> Result<TextStyle, Error> {
        match name {
            "b" => Ok(TextStyle { bold: true, ..current.clone() }),
            "i" => Ok(TextStyle { italic: true, ..current.clone() }),
            other => styles.get(other).map(|style| style.over(current)).ok_or_else(|| Error::Project(format!("the text style {other:?} is not in the project"))),
        }
    };

    let mut open: Vec<(String, TextStyle)> = vec![(String::new(), base)];
    let mut out: Vec<Piece> = Vec::new();
    let mut text = String::new();
    let bytes = rest.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'<' && bytes.get(at + 1).is_some_and(|next| next.is_ascii_alphabetic() || *next == b'/') {
            let close = bytes[at + 1] == b'/';
            let start = at + if close { 2 } else { 1 };
            // A tag is a name, in letters, digits, `-` and `_`, closed at once. Anything else after a `<` is not a tag, and the `<` is a `<`.
            let end = start + bytes[start..].iter().take_while(|b| b.is_ascii_alphanumeric() || **b == b'_' || **b == b'-').count();
            if end == start || !bytes[start].is_ascii_alphabetic() || bytes.get(end) != Some(&b'>') {
                text.push('<');
                at += 1;
                continue;
            }
            let tag = &rest[start..end];
            flush(&mut text, &open.last().unwrap().1, &mut out);
            if close {
                if open.len() < 2 {
                    return Err(Error::Project(format!("the text {:?} closes </{tag}> that nothing opened", line)));
                }
                let (opened, _) = open.pop().unwrap();
                if opened != tag {
                    return Err(Error::Project(format!("the text {:?} closes </{tag}> while <{opened}> is still open", line)));
                }
            } else {
                let style = named(tag, &open.last().unwrap().1)?;
                open.push((tag.to_owned(), style));
            }
            at = end + 1;
        } else {
            let character = rest[at..].chars().next().unwrap();
            text.push(character);
            at += character.len_utf8();
        }
    }
    if open.len() > 1 {
        let opened: Vec<&str> = open[1..].iter().map(|(name, _)| name.as_str()).collect();
        return Err(Error::Project(format!("the text {:?} leaves <{}> open", line, opened.join(">, <"))));
    }
    flush(&mut text, &open[0].1, &mut out);
    Ok(out)
}

/// Adds `text` to `out` under `style` when it is not empty, and empties it.
fn flush(text: &mut String, style: &TextStyle, out: &mut Vec<Piece>) {
    if !text.is_empty() {
        out.push(Piece { text: std::mem::take(text), style: style.clone() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styles() -> BTreeMap<String, Style> {
        let mut styles = BTreeMap::new();
        styles.insert("accent".into(), Style { size: Some(30.0), color: Some("#ff0000".into()), ..Default::default() });
        styles.insert("small".into(), Style { size: Some(8.0), ..Default::default() });
        styles
    }

    fn texts(line: &str) -> Vec<String> {
        pieces(line, &TextStyle::default(), &styles()).unwrap().into_iter().map(|piece| piece.text).collect()
    }

    #[test]
    fn plain_text_is_one_piece_in_the_frames_style() {
        let out = pieces("Просто строка", &TextStyle::default(), &styles()).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].style, TextStyle::default());
        // A `<` that is not a tag is a `<`.
        assert_eq!(texts("2 < 3 и a<b не тег < 5"), ["2 < 3 и a<b не тег < 5"]);
    }

    #[test]
    fn named_styles_lay_over_what_is_there() {
        let out = pieces("{accent}Большой <b>жирный</b> и <i>курсив</i>, снова", &TextStyle::default(), &styles()).unwrap();
        assert_eq!(out.iter().map(|piece| piece.text.as_str()).collect::<Vec<_>>(), ["Большой ", "жирный", " и ", "курсив", ", снова"]);
        assert_eq!((out[0].style.size, out[0].style.color.as_str()), (30.0, "#ff0000"));
        assert!(out[1].style.bold && !out[1].style.italic && out[1].style.bold != out[2].style.bold);
        assert!(out[3].style.italic && !out[3].style.bold);
        // What a tag closed leaves is what was before it.
        assert_eq!(out[4].style, out[0].style);

        // One style over another, and both closed.
        let out = pieces("<accent>А<small>б</small>В</accent> Г", &TextStyle::default(), &styles()).unwrap();
        assert_eq!((out[1].style.size, out[2].style.size), (8.0, 30.0));
        assert_eq!(out[3].style, TextStyle::default());
    }

    #[test]
    fn a_tag_that_does_not_close_is_named() {
        let why = pieces("<b>open", &TextStyle::default(), &styles()).unwrap_err().to_string();
        assert!(why.contains("leaves <b> open"), "{why}");
        let why = pieces("<b>x</i>", &TextStyle::default(), &styles()).unwrap_err().to_string();
        assert!(why.contains("closes </i> while <b> is still open"), "{why}");
        let why = pieces("x</b>", &TextStyle::default(), &styles()).unwrap_err().to_string();
        assert!(why.contains("closes </b> that nothing opened"), "{why}");
        let why = pieces("<nope>x", &TextStyle::default(), &styles()).unwrap_err().to_string();
        assert!(why.contains(r#"the text style "nope" is not in the project"#), "{why}");
        // A brace that names no style is a brace.
        assert_eq!(texts("{not a style} text"), ["{not a style} text"]);
        // A `<` that opens no tag is a `<`: a name that is not closed at once, a digit, a sign.
        assert_eq!(texts("<b x и <3> и <-i> и < b>"), ["<b x и <3> и <-i> и < b>"]);
        // And one that opens a name that is no style says so.
        let why = pieces("<b-x>y", &TextStyle::default(), &styles()).unwrap_err().to_string();
        assert!(why.contains(r#"the text style "b-x" is not in the project"#), "{why}");
    }
}
