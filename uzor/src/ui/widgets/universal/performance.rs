//! Renderer-independent controls that can also be painted in a film.
//! Hosts supply colours, labels, units and all data. Coordinates are logical.
use crate::{Rect,render::RenderContext};

/// Inks for the track, idle marks, signal and playhead.
#[derive(Clone, Copy)]
pub struct Ink<'a> {
    /// Background.
    pub track: &'a str,
    /// Inactive elements.
    pub idle: &'a str,
    /// Active elements.
    pub signal: &'a str,
    /// Handle or cursor.
    pub cursor: &'a str,
}

fn block(c:&mut dyn RenderContext, color:&str, r:Rect, radius:f64) {
    c.set_fill_color(color);
    c.fill_rounded_rect(r.x,r.y,r.width,r.height,radius);
}

/// Normalized position of a handle or seek point, including out-of-bounds drags.
pub fn fraction(r: Rect, x: f64, y: f64, vertical: bool) -> f64 {
    let v=if vertical { (r.bottom()-y)/r.height } else { (x-r.x)/r.width };
    if v.is_finite() { v.clamp(0.,1.) } else { 0. }
}

/// An independent vertical fader and segmented level meter. The handle
/// travels over the full height of the hit rectangle.
pub fn fader(c:&mut dyn RenderContext,r:Rect,ink:Ink<'_>,value:f64,level:f64) {
    let (x,w)=(r.x,r.width);
    let at=r.bottom()-r.height*value.clamp(0.,1.);
    block(c,ink.track,Rect::new(x+w*0.4,r.y,w*0.07,r.height),w*0.03);
    for i in 0..28 {
        let y=r.bottom()-(i+1) as f64*r.height/28.;
        let on=(i as f64)<level.clamp(0.,1.)*28.;
        block(c,if on{ink.signal}else{ink.idle},Rect::new(x+w*0.78,y,w*0.14,r.height/39.),0.5);
        block(c,ink.idle,Rect::new(x+w*0.07,y,if i%4==0{w*0.19}else{w*0.09},1.),0.);
    }
    block(c,ink.track,Rect::new(x+w*0.16,at-8.,w*0.55,20.),3.);
    block(c,ink.cursor,Rect::new(x+w*0.16,at-9.,w*0.55,17.),3.);
    block(c,ink.track,Rect::new(x+w*0.19,at-2.,w*0.49,4.),0.);
    block(c,ink.signal,Rect::new(x+w*0.19,at-1.,w*0.49,2.),0.);
}

/// A pad with three velocity states and an independent playback light.
pub fn pad(c:&mut dyn RenderContext,r:Rect,ink:Ink<'_>,velocity:u8,playing:bool) {
    block(c,if playing {ink.cursor}else{ink.track},r,5.);
    let face=r.inset(2.);
    block(c,if velocity==0 {ink.idle}else{ink.signal},face,4.);
    if velocity>1 || playing {
        block(c,if velocity>1 {ink.track}else{ink.cursor},
            Rect::new(r.x+r.width*0.24,r.y+r.height*0.45,r.width*0.52,3.),1.);
    }
}

/// A frame-indexed envelope. Each displayed column retains the maximum
/// of its source range even when the host zooms out.
pub fn wave(c:&mut dyn RenderContext,r:Rect,ink:Ink<'_>,levels:&[f32],progress:f64) {
    if levels.is_empty() || r.width<1. || r.height<1. {return;}
    let n=levels.len().min((r.width/3.).max(1.) as usize);
    let step=r.width/n as f64;
    let pos=r.x+r.width*progress.clamp(0.,1.);
    for i in 0..n {
        let peak=levels[i*levels.len()/n..(i+1)*levels.len()/n].iter().copied().fold(0.,f32::max);
        let h=(peak as f64*r.height).clamp(1.,r.height);
        let x=r.x+i as f64*step;
        block(c,if x<pos{ink.signal}else{ink.idle},Rect::new(x,r.center_y()-h/2.,step*0.7,h),0.5);
    }
    block(c,ink.cursor,Rect::new(pos-1.,r.y-3.,2.,r.height+6.),0.);
}
