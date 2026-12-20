//! Offscreen frames for the simulation examples. URX renders premultiplied
//! pixels. The film tracks and the shared PNG encoder both take straight RGBA.
use uzor::render::Painter;
use uzor_render_urx::UrxRenderContext;
use uzor_urx_cpu::{backend::CpuBackend, pixmap::Pixmap};

pub struct Frame {
    ctx: UrxRenderContext,
    backend: CpuBackend,
    pixels: Pixmap,
}

impl Frame {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            ctx: UrxRenderContext::new(1.),
            backend: CpuBackend::new(),
            pixels: Pixmap::new(width, height),
        }
    }

    pub fn paint(&mut self, draw: impl FnOnce(&mut UrxRenderContext)) -> Result<&[u8], String> {
        self.ctx.begin_frame(self.pixels.width(), self.pixels.height());
        self.ctx.save();
        draw(&mut self.ctx);
        self.ctx.restore();
        self.pixels.clear();
        self.backend.render(self.ctx.scene(), &mut self.pixels)
            .map_err(|e| format!("URX frame failed: {e:?}"))?;
        self.ctx.recycle_scene();
        for pixel in self.pixels.pixels_mut().chunks_exact_mut(4) {
            let alpha = u32::from(pixel[3]);
            match alpha {
                0 => pixel.fill(0),
                255 => {}
                _ => for c in &mut pixel[..3] {
                    *c = ((u32::from(*c) * 255 + alpha / 2) / alpha).min(255) as u8;
                },
            }
        }
        Ok(self.pixels.pixels())
    }

    pub fn png(&self) -> Result<Vec<u8>, String> {
        uzor_framework::automation::encode_rgba_png(
            self.pixels.pixels(), self.pixels.width(), self.pixels.height(),
        ).ok_or_else(|| "could not encode simulation frame".into())
    }
}
