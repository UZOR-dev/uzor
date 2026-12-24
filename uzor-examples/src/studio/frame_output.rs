//! Studio feeds use physical pixel dimensions and a transparent backdrop.
//! Keep premultiplied RGBA until exporting to a straight-alpha consumer.
use uzor::render::RenderContext;
use uzor_framework::offscreen;

pub(super) fn draw(width:u32,height:u32,paint:impl FnOnce(&mut dyn RenderContext))->Result<offscreen::Pixmap,String>{
    offscreen::render(width,height,1.,[0;4],paint)
}

#[cfg(test)]
mod tests{
    use super::*;

    #[test]
    fn studio_output_preserves_transparency_and_rejects_empty_frames(){
        assert!(draw(0,8,|_|panic!("invalid frame must not paint")).is_err());
        let frame=draw(8,8,|c|{
            c.set_global_alpha(0.5);
            c.set_fill_color("#ff0000");
            c.fill_rect(0.,0.,4.,8.);
        }).unwrap();
        let pixels=frame.pixels();
        let at=(2*8+2)*4;
        assert!((127..=128).contains(&pixels[at+3]));
        assert_eq!(pixels[at],pixels[at+3]);
        let rgba=offscreen::straight_rgba(&frame);
        assert_eq!(&rgba[at..at+3],&[255,0,0]);
        assert_eq!(&rgba[at+16..at+20],&[0;4]);
        assert!(offscreen::encode_png(frame).unwrap().starts_with(b"\x89PNG\r\n\x1a\n"));
    }
}
