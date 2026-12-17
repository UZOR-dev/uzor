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

/// Shared, half-open frame window for picture, audio and pointer input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FrameWindow {
    /// First included frame.
    pub first:u32,
    /// Number of displayed frames.
    pub count:u32,
}

impl FrameWindow {
    /// Follow the playhead in whole pages. Pages are stable during scrubbing.
    pub fn page(total:u32, current:u32, count:u32)->Self{
        let n=count.max(1).min(total.max(1));
        let first=current.min(total.saturating_sub(1))/n*n;
        Self{first,count:n.min(total.saturating_sub(first))}
    }
    /// Inverse of the strip mapping. The right edge belongs to the last frame.
    pub fn frame(self,u:f64)->u32{
        self.first.saturating_add(((u.clamp(0.,1.)*self.count as f64) as u32).min(self.count.saturating_sub(1)))
    }
    /// Relative position of a frame centre.
    pub fn position(self,frame:u32)->f64{
        ((frame as f64-self.first as f64+0.5)/self.count.max(1) as f64).clamp(0.,1.)
    }
    /// Draw real previews supplied by the host. A one-frame-wide cell always
    /// maps to exactly one frame. Return the range represented by each preview.
    pub fn strip(self,c:&mut dyn RenderContext,r:Rect,slots:u32,mut paint:impl FnMut(&mut dyn RenderContext,Rect,u32,u32)){
        let n=slots.min(self.count);
        for i in 0..n {
            let at=|j:u32| (self.count as u64*j as u64/n as u64) as u32;
            let (a,b)=(at(i),at(i+1));
            let dx=r.width/self.count as f64;
            let cell=Rect::new(r.x+a as f64*dx,r.y,((b-a) as f64*dx-2.).max(0.),r.height);
            paint(c,cell,self.first+a,self.first+b);
        }
    }
}

/// A signed audio envelope. Preserve both polarities and narrow transients on zoom out.
pub fn envelope(c:&mut dyn RenderContext,r:Rect,ink:Ink<'_>,peaks:&[[f32;2]],amplify:f64){
    if peaks.is_empty() || r.width<1. || r.height<1. {return;}
    let n=peaks.len().min(r.width.ceil() as usize);
    let dx=r.width/n as f64;
    let y=|v:f32|r.center_y()-(v as f64*amplify).clamp(-1.,1.)*r.height*0.5;
    c.set_fill_color(ink.idle);
    c.fill_rect(r.x,r.center_y(),r.width,1.);
    c.set_fill_color(ink.signal);
    for i in 0..n{
        let section=&peaks[i*peaks.len()/n..(i+1)*peaks.len()/n];
        let [lo,hi]=section.iter().fold([0f32;2],|a,p|[a[0].min(p[0]),a[1].max(p[1])]);
        if hi>lo{c.fill_rect(r.x+dx*i as f64,y(hi),dx.max(1.),(y(lo)-y(hi)).max(1.));}
    }
}

/// A continuous rotary control. Use a vertical fraction or a relative drag
/// for input. The caller supplies the value range and markings.
pub fn dial(c:&mut dyn RenderContext,r:Rect,ink:Ink<'_>,value:f64){
    use std::f64::consts::PI;
    let (x,y)=(r.center_x(),r.center_y());
    let rad=r.width.min(r.height)*0.49;
    let phase=|v:f64|PI*(0.75+1.50*v.clamp(0.,1.));
    let line=|c:&mut dyn RenderContext,a:f64,lo:f64,hi:f64,color:&str,width:f64|{
        c.begin_path();
        c.move_to(x+rad*a.cos()*lo,y+rad*a.sin()*lo);
        c.line_to(x+rad*a.cos()*hi,y+rad*a.sin()*hi);
        c.set_stroke_color(color); c.set_stroke_width(width); c.stroke();
    };
    c.save();
    for i in 0..=24 {
        let v=i as f64/24.;
        line(c,phase(v),if i%6==0{0.80}else{0.88},1.,if v<=value{ink.signal}else{ink.idle},1.6);
    }
    c.begin_path(); c.arc(x,y+rad*0.08,rad*0.77,0.,PI*2.);
    c.set_fill_color(ink.track); c.fill();
    c.begin_path(); c.arc(x,y,rad*0.74,0.,PI*2.);
    c.fill_linear_gradient(&[(0.,ink.cursor),(0.10,ink.idle),(0.64,ink.track),(1.,ink.idle)],x,y-rad*0.74,x,y+rad*0.74);
    c.begin_path(); c.arc(x,y,rad*0.63,0.,PI*2.);
    c.fill_linear_gradient(&[(0.,ink.idle),(1.,ink.track)],x-rad*0.28,y-rad*0.65,x+rad*0.38,y+rad*0.65);
    line(c,phase(value),0.28,0.64,ink.signal,3.2);
    c.restore();
}

/// A child surface can be fitted recursively without changing its layout.
/// Input is mapped through the inverse of the paint transform.
#[derive(Clone,Copy,Debug)]
pub struct Mount {
    /// Fitted rectangle in the parent's coordinate system.
    pub bounds:Rect,
    /// Parent units per child unit.
    pub scale:f64,
}
impl Mount{
    /// Uniform fit preserving aspect ratio.
    pub fn fit(slot:Rect,w:f64,h:f64)->Self{
        let scale=(slot.width/w.max(1.)).min(slot.height/h.max(1.)).max(0.);
        Self{bounds:Rect::new(slot.center_x()-w*scale/2.,slot.center_y()-h*scale/2.,w*scale,h*scale),scale}
    }
    /// A pointer outside the actual fitted child misses.
    pub fn local(self,x:f64,y:f64)->Option<(f64,f64)>{
        let b=self.bounds;
        if self.scale>0. && x>=b.x && x<b.right() && y>=b.y && y<b.bottom(){
            Some(((x-b.x)/self.scale,(y-b.y)/self.scale))
        }else{None}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn inverse_matches_last_partial_page_and_letterboxes(){
        for n in [1,8,90,721]{
            for f in 0..721{
                let p=FrameWindow::page(721,f,n);
                assert_eq!(p.frame(p.position(f)),f);
                assert!(p.frame(1.)<721);
            }
        }
        let m=Mount::fit(Rect::new(0.,0.,600.,600.),300.,100.);
        assert_eq!(m.local(3.,4.),None);
        assert_eq!(m.local(20.,240.),Some((10.,20.)));
    }
}
