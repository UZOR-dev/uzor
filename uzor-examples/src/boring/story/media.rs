//! The browser provides a local codec and file picker. Controls, time and layout stay in Uzor.
use super::*;
#[cfg(target_arch="wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch="wasm32")]
#[wasm_bindgen]
extern "C"{
    #[wasm_bindgen(catch,js_name=uzorThreadSite)]
    fn browse(url:&str,x:f64,y:f64,w:f64,h:f64)->Result<(),JsValue>;
    #[wasm_bindgen(catch,js_name=uzorThreadFile)]
    fn pick()->Result<(),JsValue>;
    #[wasm_bindgen(catch,js_name=uzorThreadPlay)]
    fn sync(play:bool,ms:f64)->Result<(),JsValue>;
    #[wasm_bindgen(catch,js_name=uzorThreadClock)]
    fn clock(duration:bool)->Result<f64,JsValue>;
    #[wasm_bindgen(catch,js_name=uzorThreadFrame)]
    fn pixels()->Result<Vec<u8>,JsValue>;
}
impl Boring{
    pub(super) fn site(_url:Option<&str>,_area:Option<Rect>){
        #[cfg(target_arch="wasm32")]
        if let (Some(url),Some(r))=(_url,_area){
            let _=browse(url,r.x,r.y,r.width,r.height);
        }else{let _=browse("",0.,0.,0.,0.);}
    }
    pub(super) fn request_video(&mut self){
        #[cfg(target_arch="wasm32")]
        if pick().is_ok(){self.story.picking=true;}
    }
    pub(super) fn video_clock(&mut self){
        #[cfg(target_arch="wasm32")]
        {
            let duration=clock(true).unwrap_or(-1.);
            if duration<0.{
                if duration== -1.{self.story.picking=false;}
                return
            }
            if self.story.picking{
                self.story_action(Act::Video);
                self.story.playing=true;
                self.story.picking=false;
            }
            self.story.video_length=Some(duration as u64);
            self.story.elapsed=clock(false).unwrap_or_default() as u64;
        }
    }
    pub(super) fn discard_video(){
        #[cfg(target_arch="wasm32")]
        let _=sync(false,-2.);
    }
    pub(super) fn sync_video(_play:bool,_ms:Option<u64>){
        #[cfg(target_arch="wasm32")]
        let _=sync(_play,_ms.map_or(-1.,|m|m as f64));
    }
    pub(super) fn video_frame(&self,_d:&mut Draw<'_>,_r:Rect,_h:f64,_ms:u64)->bool{
        #[cfg(target_arch="wasm32")]
        if self.story.video_length.is_some(){
          if let Ok(bytes)=pixels(){
            if bytes.len()==480*270*4{
                if let Some(p)=_d.c.image_painter(){
                    let w=(_h*16./9.).min(_r.width);
                    p.draw_image_rgba(&bytes,480,270,_r.center_x()-w/2.,_r.y,w,_h);
                    return true
                }
            }
          }
        }
        false
    }
}
