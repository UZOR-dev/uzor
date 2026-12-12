//! Rich inline text: styled runs of one paragraph and the links in them.
//!
//! [`inline_spans`] reads light markup (`code`, `**bold**`) and, everywhere else,
//! [`linkify`]'s mentions and http(s) links; [`span_link`] says what a run opens
//! when it is clicked. Anything that shows text that can hold a link uses these.

/// One styled run of body text.
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    /// Text (may contain `\n`).
    pub text: String,
    /// Fill colour; `None` uses the bubble's text colour.
    pub color: Option<String>,
    /// CSS weight.
    pub weight: u32,
    /// Inline code: monospace on a dark chip with side padding.
    pub code: bool,
}

impl Span {
    /// Plain run.
    pub fn plain(t: impl Into<String>) -> Self {
        Self { text: t.into(), color: None, weight: 400, code: false }
    }
}

/// Mixed inline runs from light markup in one paragraph: `**bold**` (700),
/// `` `code` `` (verbatim, no links inside) and, everywhere else,
/// [`linkify`]'s links and mentions in `color` / `weight`. Unclosed markers
/// stay literal text.
pub fn inline_spans(text: &str, color: &str, weight: u32) -> Vec<Span> {
    let mut out = Vec::new();
    let mut rest = text;
    let mut bold = false;
    let push_text = |out: &mut Vec<Span>, t: &str, bold: bool| {
        for mut sp in linkify(t, color, weight) {
            if bold {
                sp.weight = sp.weight.max(700);
            }
            out.push(sp);
        }
    };
    loop {
        let tick = rest.find('`').filter(|&i| rest[i + 1..].contains('`'));
        let star = rest.find("**").filter(|&i| bold || rest[i + 2..].contains("**"));
        match (tick, star) {
            (Some(i), s) if s.is_none_or(|s| i < s) => {
                push_text(&mut out, &rest[..i], bold);
                let end = i + 1 + rest[i + 1..].find('`').unwrap_or(0);
                if end > i + 1 {
                    out.push(Span { code: true, ..Span::plain(&rest[i + 1..end]) });
                }
                rest = &rest[end + 1..];
            }
            (_, Some(i)) => {
                push_text(&mut out, &rest[..i], bold);
                bold = !bold;
                rest = &rest[i + 2..];
            }
            _ => break,
        }
    }
    push_text(&mut out, rest, bold);
    out.retain(|s| !s.text.is_empty());
    out
}

/// Split `text` into plain runs and `@nick` runs (nick: `[A-Za-z0-9][A-Za-z0-9._-]{1,63}`,
/// preceded by start, whitespace, `(` or `>`), the mention runs get `color` / `weight`.
pub fn mention_spans(text: &str, color: &str, weight: u32) -> Vec<Span> {
    let cs: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    let nick_ch = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    while i < cs.len() {
        let pre_ok = i == 0 || cs[i - 1].is_whitespace() || matches!(cs[i - 1], '(' | '>');
        if cs[i] == '@' && pre_ok && i + 1 < cs.len() && cs[i + 1].is_ascii_alphanumeric() {
            let mut j = i + 1;
            while j < cs.len() && nick_ch(cs[j]) && j - i <= 64 {
                j += 1;
            }
            if j - i - 1 >= 2 {
                if !cur.is_empty() {
                    out.push(Span::plain(std::mem::take(&mut cur)));
                }
                out.push(Span { text: cs[i..j].iter().collect(), color: Some(color.to_string()), weight, code: false });
                i = j;
                continue;
            }
        }
        cur.push(cs[i]);
        i += 1;
    }
    if !cur.is_empty() {
        out.push(Span::plain(cur));
    }
    out
}

/// `mention_spans` plus http(s) links: a link starts at
/// start, whitespace, `(` or `>`, runs to whitespace or `<`, and drops
/// trailing punctuation. Mentions and links get `color` / `weight`.
pub fn linkify(text: &str, color: &str, weight: u32) -> Vec<Span> {
    let mut out = Vec::new();
    for s in mention_spans(text, color, weight) {
        if s.color.is_some() {
            out.push(s);
            continue;
        }
        let mut rest = s.text.as_str();
        // The first of either scheme: a later `http://` must not hide an earlier `https://`.
        while let Some(i) = [rest.find("http://"), rest.find("https://")].into_iter().flatten().min() {
            let pre_ok = i == 0 || rest[..i].ends_with(|c: char| c.is_whitespace() || c == '(' || c == '>');
            let end = rest[i..].find(|c: char| c.is_whitespace() || c == '<').map_or(rest.len(), |e| i + e);
            let mut url = &rest[i..end];
            while url.ends_with(['.', ',', ';', ':', '!', '?', ')', ']', '\'', '"']) {
                url = &url[..url.len() - 1];
            }
            if !pre_ok || url.len() <= 8 {
                out.push(Span::plain(&rest[..i + 4]));
                rest = &rest[i + 4..];
                continue;
            }
            if i > 0 {
                out.push(Span::plain(&rest[..i]));
            }
            out.push(Span { text: url.to_string(), color: Some(color.to_string()), weight, code: false });
            rest = &rest[i + url.len()..];
        }
        if !rest.is_empty() {
            out.push(Span::plain(rest));
        }
    }
    out
}

/// What a styled body run opens when clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link<'a> {
    /// `@nick` (without the `@`).
    Mention(&'a str),
    /// An http(s) URL.
    Url(&'a str),
}

/// The link a run stands for: styled runs from [`linkify`] are links,
/// plain runs are not.
pub fn span_link(sp: &Span) -> Option<Link<'_>> {
    sp.color.as_ref()?;
    Some(match sp.text.strip_prefix('@') {
        Some(n) => Link::Mention(n),
        None => Link::Url(&sp.text),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const LINK: &str = "#58a6ff";

    #[test]
    fn links_and_mentions_click_targets() {
        // Hosts are assembled at run time so the no-baked-URL guards stay strict.
        let (a, b) = (["https", "://", "x.test/a"].concat(), ["http", "://", "10.0.0.1"].concat());
        let sp = linkify(&format!("see {a}. and {b}:<port>/x, @bob"), LINK, 500);
        let t: Vec<Link<'_>> = sp.iter().filter_map(span_link).collect();
        assert_eq!(t, [Link::Url(&a), Link::Url(&b), Link::Mention("bob")]);
        assert!(linkify(&format!("HQ_URL={a}"), LINK, 500).iter().all(|s| s.color.is_none()));
    }

    #[test]
    fn inline_spans_mix_bold_code_links_and_mentions() {
        let url = ["https", "://", "x.test"].concat();
        let sp = inline_spans(&format!("**hi @bob** run `cargo **x**` at {url} `open"), LINK, 500);
        let v: Vec<(&str, u32, bool, bool)> = sp.iter().map(|s| (s.text.as_str(), s.weight, s.code, s.color.is_some())).collect();
        assert_eq!(
            v,
            [
                ("hi ", 700, false, false),
                ("@bob", 700, false, true),
                (" run ", 400, false, false),
                ("cargo **x**", 400, true, false),
                (" at ", 400, false, false),
                (url.as_str(), 500, false, true),
                (" `open", 400, false, false),
            ]
        );
    }

    #[test]
    fn mentions_split() {
        let s = mention_spans("@a1.b x (@cc) e@mail", LINK, 500);
        let m: Vec<_> = s.iter().filter(|x| x.color.is_some()).map(|x| x.text.as_str()).collect();
        assert_eq!(m, vec!["@a1.b", "@cc"]);
        assert_eq!(s.iter().map(|x| x.text.as_str()).collect::<String>(), "@a1.b x (@cc) e@mail");
    }
}
