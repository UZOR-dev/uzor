//! Presentation cursor, drawn in logical coordinates, outside widget hit testing.
use crate::{InputEvent, Point, PointerInput};
use uzor::CursorIcon;
use uzor::render::{RenderContext, draw_svg_multicolor};

/// Read-only state for child surfaces that composite above the main renderer.
/// The host and the child use the same icon, hotspot and logical coordinates.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CursorFrame {
    /// Hotspot in the client viewport.
    pub point: Point,
    /// Icon resolved by the normal layout and input engines.
    pub icon: CursorIcon,
    /// True between an injected down and up.
    pub pressed: bool,
}

impl CursorFrame {
    /// Trusted, fixed artwork and its hotspot on a 32 by 32 viewBox.
    pub fn artwork(self) -> (&'static str, f64, f64) {
        art(self.icon)
    }

    /// The press shrinks towards the hotspot, never moving the click target.
    pub fn size(self) -> f64 {
        if self.pressed { 27. } else { 32. }
    }

    /// Composite the host cursor in a recording, without injecting pointer input.
    pub fn draw(self, ctx: &mut dyn RenderContext) {
        if self.icon == CursorIcon::None { return; }
        let (svg, x, y) = self.artwork();
        let size = self.size();
        draw_svg_multicolor(ctx, svg, self.point.x - x*size/32., self.point.y - y*size/32., size, size);
    }
}

/// Initialization script for a trusted, embedded browser surface. It only
/// paints on request. No system input, page input or bridge back to Rust.
pub fn web_cursor_script() -> &'static str {
    use CursorIcon::*;
    static SOURCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SOURCE.get_or_init(|| {
        let icons = [Default, None, ContextMenu, Help, PointingHand, Progress, Wait, Cell, Crosshair, Text,
            VerticalText, Alias, Copy, Move, NoDrop, NotAllowed, Grab, Grabbing, AllScroll,
            ResizeHorizontal, ResizeVertical, ResizeNeSw, ResizeNwSe, ResizeEast, ResizeWest, ResizeNorth,
            ResizeSouth, ResizeNorthEast, ResizeNorthWest, ResizeSouthEast, ResizeSouthWest,
            ResizeColumn, ResizeRow, ZoomIn, ZoomOut];
        let catalog: serde_json::Map<_,_> = icons.into_iter().map(|icon| {
            (icon.css_name().to_owned(), serde_json::json!(art(icon)))
        }).collect();
        include_str!("cursor.js").replace("__UZOR_CURSOR_ART__", &serde_json::Value::Object(catalog).to_string())
    })
}

/// Translate from a logical host viewport to a child surface's CSS space.
/// When the hotspot is in the host, preserve its icon across clipped edges.
pub fn web_cursor_update(frame: Option<CursorFrame>, bounds: uzor::Rect, guest_hit: bool) -> String {
    let data = frame.map(|f| serde_json::json!([
        f.point.x - bounds.x, f.point.y - bounds.y, bounds.width, bounds.height,
        f.icon.css_name(), f.size(), guest_hit
    ]));
    format!("window.__uzorCursor?.({});",data.unwrap_or(serde_json::Value::Null))
}

#[derive(Default)]
pub(crate) struct CursorState {
    pub(crate) frame: Option<CursorFrame>,
    pub(crate) pending: bool,
}

impl CursorState {
    pub(crate) fn track(&mut self, event: &InputEvent) -> bool {
        let pressed = self.frame.is_some_and(|f| f.pressed);
        let (point, pressed) = match *event {
            InputEvent::Pointer(PointerInput::Moved { pos, .. }) => (pos, pressed),
            InputEvent::Pointer(PointerInput::Down { pos, .. }) => (pos, true),
            InputEvent::Pointer(PointerInput::Up { pos, .. }) => (pos, false),
            InputEvent::Window(crate::WindowInput::Focused(false))
            | InputEvent::Pointer(PointerInput::Left | PointerInput::Cancelled) => {
                self.frame = None;
                self.pending = true;
                return true;
            }
            InputEvent::Wheel(w) => (w.pos, pressed),
            _ => return false,
        };
        if !point.x.is_finite() || !point.y.is_finite() { return false; }
        self.frame = Some(CursorFrame { point, pressed, icon: CursorIcon::Default });
        self.pending = true;
        true
    }
}

// Both the light silhouette and the dark keyline are needed for mixed scenes.
// All paths are constant, including the ones shared with embedded renderers.
fn art(icon: CursorIcon) -> (&'static str, f64, f64) {
    use CursorIcon::*;
    macro_rules! solid {
        ($path:literal) => { concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path stroke="#121828" stroke-width="1.6" fill="#ffffff" stroke-linejoin="round" d=""##,
            $path, r#""/></svg>"#) }
    }
    macro_rules! line {
        ($path:literal) => { concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><g fill="none" stroke-linecap="round" stroke-linejoin="round"><path stroke="#111827" stroke-width="4" d=""##,
            $path, r##""/><path stroke="#ffffff" stroke-width="1.8" d=""##,
            $path, r#""/></g></svg>"#) }
    }
    let center = |svg: &'static str| (svg, 16., 16.);
    match icon {
        None => ("", 0., 0.),
        Default => (solid!("M5 3 L5 24 L10.7 18.7 L15.6 28.5 L19.8 26.4 L14.9 16.8 L23 16.8 Z"),5.,3.),
        PointingHand => (solid!("M10 17 V5 Q10 1 14 3 Q15 3 15 5 V12 Q18 9 20 13 Q24 11 25 15 Q29 14 28 20 L26 27 H12 L4 17 Q2 14 6 13 Z M15 12 V16 M20 13 V17 M25 15 V18"),12.,3.),
        Text => center(line!("M12 6 Q16 6 16 9 V23 Q16 26 12 26 M20 6 Q16 6 16 9 M16 23 Q16 26 20 26 M13 16 H19")),
        VerticalText => center(line!("M6 12 V20 M6 16 H26 M26 12 V20")),
        Crosshair => center(line!("M16 4 V13 M16 19 V28 M4 16 H13 M19 16 H28")),
        Cell => center(solid!("M13 5 H19 V13 H27 V19 H19 V27 H13 V19 H5 V13 H13Z")),
        ResizeColumn | ResizeEast | ResizeWest | ResizeHorizontal =>
            center(line!("M4 16 H28 M10 10 L4 16 L10 22 M22 10 L28 16 L22 22")),
        ResizeRow | ResizeNorth | ResizeSouth | ResizeVertical =>
            center(line!("M16 4 V28 M10 10 L16 4 L22 10 M10 22 L16 28 L22 22")),
        ResizeNeSw | ResizeNorthEast | ResizeSouthWest =>
            center(line!("M7 25 L25 7 M16 7 H25 V16 M7 16 V25 H16")),
        ResizeNwSe | ResizeNorthWest | ResizeSouthEast =>
            center(line!("M7 7 L25 25 M7 16 V7 H16 M16 25 H25 V16")),
        Move | AllScroll => center(line!("M4 16 H28 M16 4 V28 M8 12 L4 16 L8 20 M24 12 L28 16 L24 20 M12 8 L16 4 L20 8 M12 24 L16 28 L20 24")),
        Grab => center(solid!("M9 17 L7 8 Q8 4 11 7 L13 13 V5 Q15 1 17 5 V13 L19 6 Q22 3 23 7 L22 14 L25 10 Q28 9 28 12 L24 26 H12 L4 17 Q3 12 7 15 Z")),
        Grabbing => center(solid!("M8 16 V12 Q8 8 12 10 Q14 6 17 9 Q20 6 22 10 Q27 9 27 14 L24 25 H11 L5 18 Q4 13 8 16 Z M12 10 V15 M17 9 V14 M22 10 V15")),
        NotAllowed | NoDrop => center(line!("M16 6 A10 10 0 1 1 15.9 6 M9 9 L23 23")),
        ZoomIn => (line!("M14 5 A9 9 0 1 1 13.9 5 M21 21 L28 28 M10 14 H18 M14 10 V18"),14.,14.),
        ZoomOut => (line!("M14 5 A9 9 0 1 1 13.9 5 M21 21 L28 28 M10 14 H18"),14.,14.),
        Wait | Progress => center(line!("M5 16 A11 11 0 1 1 16 27 M16 9 V16 L21 19")),
        Copy => (solid!("M4 3 V22 L10 16 H20 Z M22 15 V29 M15 22 H29"),4.,3.),
        Alias => (solid!("M4 3 V22 L10 16 H20 Z M17 27 L27 17 M18 17 H27 V26"),4.,3.),
        Help => (solid!("M4 3 V22 L10 16 H20 Z M17 19 Q18 14 24 16 Q29 19 23 23 V25 M23 27 V29"),4.,3.),
        ContextMenu => (solid!("M4 3 V22 L10 16 H20 Z M14 18 H28 V28 H14 Z M17 21 H25 M17 25 H25"),4.,3.),
    }
}
