//! Desktop preset for a single custom-painted workspace. The host still
//! owns platform resize, move, system buttons, device selection and cadence.
use crate::{ChromeModel, FloatingControls, IntentCx,
    SizePx, Spec, WindowControlsStyle, WindowId, WindowSpec};
use uzor::{CornerStyle, Rect, render::TickRate};

/// Use `window` at startup, `chrome` in App::chrome_model and `open` on Opened.
/// The controls occupy a reserved strip and never cover interactive content.
#[derive(Clone, Debug)]
pub struct DesktopShell {
    /// Hover, size, placement and action policy for the floating buttons.
    pub controls: FloatingControls,
}

impl Default for DesktopShell {
    fn default() -> Self {
        let mut controls = FloatingControls::new(WindowControlsStyle::default());
        controls.drag_height = controls.reserved_top();
        Self { controls }
    }
}

impl DesktopShell {
    /// Transparent idle buttons, native shadow and resize edges, repaint on demand.
    pub fn window(&self, key: impl Into<String>, title: impl Into<String>, size: SizePx) -> WindowSpec {
        let mut w = WindowSpec::new(key, title, size);
        w.decorations = false;
        w.transparent = true;
        w.corner_style = CornerStyle::Rounded;
        w.tick = Some(TickRate::Dirty);
        w
    }

    /// Keep the title strip and the drag target aligned, including on macOS.
    pub fn split(&self, r: Rect) -> (Rect, Rect) {
        let h = self.controls.reserved_top().max(self.controls.drag_height).min(r.height);
        (Rect::new(r.x, r.y, r.width, h), Rect::new(r.x, r.y + h, r.width, r.height - h))
    }

    /// Palette-aware, transparent system buttons rendered above the title strip.
    pub fn chrome(&self, light: bool) -> ChromeModel {
        let mut fc = self.controls.clone();
        if light {
            fc.style.glyph = "#243249".into();
            fc.style.hover_fill = "rgba(35,52,76,0.10)".into();
            fc.style.press_fill = "rgba(35,52,76,0.17)".into();
        }
        ChromeModel { floating: Some(fc), ..ChromeModel::default() }
    }

    /// Mount a custom canvas. Full pointer forwarding includes release and
    /// cancellation, so drag handles and range selections always terminate.
    pub fn open<S: Spec>(&self, cx: &mut IntentCx<'_, S>, win: WindowId, panel: S::Panel) {
        crate::host::mount_canvas(cx, win, panel);
    }
}
