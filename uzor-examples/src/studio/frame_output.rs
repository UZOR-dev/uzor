//! Readback boundary for native Studio feeds. The alpha convention here is
//! premultiplied RGBA8. Transparent layers straighten alpha before warping.
use uzor::render::RenderContext;
use uzor_render_tiny_skia::TinySkiaCpuRenderContext;

pub(super) struct FrameOutput(TinySkiaCpuRenderContext);

impl FrameOutput {
    pub fn draw(width:u32,height:u32,paint:impl FnOnce(&mut dyn RenderContext))->Self{
        let mut frame=TinySkiaCpuRenderContext::new(width,height,1.);
        paint(&mut frame);
        Self(frame)
    }

    pub fn pixels(&self)->&[u8]{self.0.pixels()}

    pub fn png(&self)->Result<Vec<u8>,String>{
        self.0.pixmap().encode_png().map_err(super::err)
    }
}
