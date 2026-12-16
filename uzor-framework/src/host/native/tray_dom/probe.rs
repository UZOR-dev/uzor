//! Drive an isolated flyout through its own layout and local event path.
//! No application window, tray icon, OS pointer or desktop capture is involved.

use super::{DomInput, TrayDom, TrayDomAction};
use crate::FrameworkError;
use uzor_render_tiny_skia::TinySkiaCpuRenderContext;
use winit::{
    dpi::PhysicalPosition,
    event::{DeviceId, ElementState, MouseButton, WindowEvent},
};

/// Offscreen input and measurement for a single native tray definition.
pub struct TrayDomProbe {
    content: TrayDom,
    input: DomInput,
    height: u32,
}

impl TrayDomProbe {
    /// Start with the same empty input state as a newly opened system popup.
    pub fn new(content: TrayDom) -> Self {
        Self { content, input: DomInput::default(), height: 0 }
    }

    /// Rebuild the input map at 1x scale. PNG encoding is opt-in.
    pub fn render(&mut self, seconds: f64, pixels: bool) -> Result<Option<Vec<u8>>, FrameworkError> {
        let w = self.content.width;
        let h = self.content.max_height;
        if u64::from(w) * u64::from(h) > 16_777_216 {
            return Err(FrameworkError::Host("tray probe exceeds pixel budget".into()));
        }
        let mut ctx = TinySkiaCpuRenderContext::new(w, h, 1.0);
        self.height = self.input.paint(&mut ctx, &self.content, w.into(), h.into(), seconds, false) as u32;
        if !pixels {
            return Ok(None);
        }
        // Tiny-skia stores premultiplied colours. Only encode the measured flyout.
        let mut rgba = ctx.pixmap().data()[..(w * self.height * 4) as usize].to_vec();
        for px in rgba.chunks_exact_mut(4) {
            let a = u32::from(px[3]);
            if a > 0 && a < 255 {
                for c in &mut px[..3] {
                    *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        super::super::encode_png(&rgba, w, self.height)
            .map(Some)
            .ok_or_else(|| FrameworkError::Host("tray PNG encoding failed".into()))
    }

    /// Logical height of the last rendered frame.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// IDs from the actual focus order, without serializing any text.
    pub fn targets(&self) -> impl Iterator<Item = &str> {
        self.input.tree.tabbable()
    }

    /// Resolve a visible target and send a local pointer move, press and release.
    /// Unlike direct activation, this rejects hidden, overlapped and clipped targets.
    pub fn click(&mut self, id: &str) -> Result<TrayDomAction, FrameworkError> {
        let missing = || FrameworkError::Host(format!("tray target not reachable: {id}"));
        let rect = self.input.tree.rect(id).ok_or_else(missing)?;
        let x = rect.x + rect.width * 0.5;
        let y = rect.y + rect.height * 0.5;
        if !(0.0..f64::from(self.content.width)).contains(&x)
            || !(0.0..f64::from(self.height)).contains(&y)
            || !self.targets().any(|target| target == id)
            || self.input.tree.hit(x, y) != Some(id)
        {
            return Err(missing());
        }
        let device_id = DeviceId::dummy();
        let pointer = WindowEvent::CursorMoved { device_id, position: PhysicalPosition::new(x, y) };
        let button = |state| WindowEvent::MouseInput { device_id, state, button: MouseButton::Left };
        for event in [pointer, button(ElementState::Pressed), button(ElementState::Released)] {
            let (_, action) = self.input.event(&self.content, &event, 1.0);
            if action != TrayDomAction::KeepOpen {
                return Ok(action);
            }
        }
        Ok(TrayDomAction::KeepOpen)
    }
}
