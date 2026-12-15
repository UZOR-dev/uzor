//! Original office toolbar controls.

pub const LINKED_TABLE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"><path d="M3 4H15V15H3Z M3 8H15 M7 8V15 M12 8V15 M3 12H12 M13 18L16 15 M14 20L16 20L21 15L21 13L19 13L14 18Z"/></svg>"#;

pub const LINKED_CHART: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"><path d="M3 4V16H13 M5 12L8 9L11 11L15 6 M14 18L18 14L21 14L21 17L17 21L14 21Z M16 19L19 16"/></svg>"#;

pub const INLINE_TREND: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"><path d="M3 17H21 M4 13L8 8L12 12L19 5 M16 5H19V8"/></svg>"#;

pub const LAYER_UP: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"><path d="M3 10L11 6L19 10L11 14Z M3 14L11 18L16 15 M3 18L11 22L16 19 M19 17V4 M16 7L19 4L22 7"/></svg>"#;

pub const CLIP_MASK: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"><path d="M3 4H15V15H3Z M9 9H21V20H9Z M9 12L12 9 M9 15L15 9 M12 15L15 12"/></svg>"#;

pub const FRAME_RESIZE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"><path d="M4 4H20V20H4Z M9 15L15 9 M11 9H15V13 M7 15H9V17"/></svg>"#;

pub const ALL: &[(&str, &str)] = &[
    ("LINKED_TABLE", LINKED_TABLE),
    ("LINKED_CHART", LINKED_CHART),
    ("INLINE_TREND", INLINE_TREND),
    ("LAYER_UP", LAYER_UP),
    ("CLIP_MASK", CLIP_MASK),
    ("FRAME_RESIZE", FRAME_RESIZE),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn office_icons_have_consistent_roots() {
        assert_eq!(ALL.len(), 6);
        for (name, svg) in ALL {
            assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""), "{name}");
            assert!(svg.contains("viewBox=\"0 0 24 24\""), "{name}");
            assert!(svg.contains("stroke-width=\"1.25\""), "{name}");
            assert!(svg.ends_with("</svg>"), "{name}");
        }
    }
}
