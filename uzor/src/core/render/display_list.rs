//! Retain a self-contained vector drawing between immediate-mode frames.
//! Unlike an offscreen texture, this keeps glyphs and paths at device quality.
//! The caller owns invalidation for application data, theme and local geometry.

use super::RenderContext;
use std::any::Any;

/// Opt-in backend capability. Backends may decline to capture volatile resources.
pub trait CommandStream {
    fn offset(&self) -> usize;
    fn capture(&self, start: usize) -> Option<Box<dyn Any + Send + Sync>>;
    fn replay(&mut self, data: &(dyn Any + Send + Sync)) -> bool;
}

/// One bounded, caller-owned layer. Paint must balance its save/restore calls,
/// start its own paths, and set all styles it uses. No callback is retained.
#[derive(Default)]
pub struct DisplayList {
    data: Option<Box<dyn Any + Send + Sync>>,
}

impl DisplayList {
    pub fn invalidate(&mut self) {
        self.data = None;
    }

    /// Returns true on a replay. Other backends execute the same draw closure inline.
    pub fn paint(&mut self, ctx: &mut dyn RenderContext, draw: impl FnOnce(&mut dyn RenderContext)) -> bool {
        if let Some(stream) = ctx.command_stream() {
            if self.data.as_deref().is_some_and(|data| stream.replay(data)) {
                return true;
            }
        }
        let start = ctx.command_stream().map(|s| s.offset());
        ctx.save();
        draw(ctx);
        ctx.restore();
        self.data = start.and_then(|i| ctx.command_stream()?.capture(i));
        false
    }
}
