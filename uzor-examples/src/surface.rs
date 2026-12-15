//! Logical drawing coordinates and inspectable typed hit targets for single-page hosts.
use uzor::{Rect,render::{RenderContext, TextAlign, TextBaseline}};

pub(crate) struct Surface<'a, T, M = ()> {
    pub c: &'a mut dyn RenderContext,
    pub scale: f64,
    pub x: f64,
    pub y: f64,
    pub hits: Vec<(T, Rect)>,
    pub hot: Option<T>,
    pub geometry: Option<M>,
}
impl<T: Copy + PartialEq, M> Surface<'_, T, M> {
    pub fn hit(&mut self, a: T, x:f64, y:f64, w:f64, h:f64) -> bool {
        self.hits.push((a,Rect::new(self.x+x*self.scale,self.y+y*self.scale,w*self.scale,h*self.scale)));
        self.hot == Some(a)
    }
    pub fn rect(&mut self, color:&str, x:f64,y:f64,w:f64,h:f64, r:f64) {
        self.c.set_fill_color(color);
        if r > 0.0 { self.c.fill_rounded_rect(x,y,w,h,r); } else { self.c.fill_rect(x,y,w,h); }
    }
    pub fn dot(&mut self,color:&str,x:f64,y:f64,r:f64) {
        self.c.set_fill_color(color);
        self.c.begin_path();
        self.c.arc(x,y,r,0.,std::f64::consts::TAU);
        self.c.fill();
    }
    pub fn path(&mut self,color:&str,pts:&[(f64,f64)],width:f64) {
        if pts.is_empty() { return; }
        self.c.begin_path();
        self.c.move_to(pts[0].0,pts[0].1);
        for &(x,y) in &pts[1..] {self.c.line_to(x,y);}
        if width == 0. {
            self.c.close_path();
            self.c.set_fill_color(color);
            self.c.fill();
        } else {
            self.c.set_stroke_color(color);
            self.c.set_stroke_width(width);
            self.c.stroke();
        }
    }
    pub fn text(&mut self,t:&str,x:f64,y:f64,size:i32,color:&str,align:TextAlign) {
        let family = if size < 0 { "\"Source Serif 4\"" } else { "Inter" };
        self.c.set_font(&format!("{}px {family}",size.abs()));
        self.c.set_text_align(align);
        self.c.set_text_baseline(TextBaseline::Middle);
        self.c.set_fill_color(color);
        self.c.fill_text(t,x,y);
    }
    pub fn label(&mut self,t:&str,x:f64,y:f64,size:i32,color:&str) {
        self.text(t,x,y,size,color,TextAlign::Left);
    }
    pub fn mid(&mut self,t:&str,x:f64,y:f64,size:i32,color:&str) {
        self.text(t,x,y,size,color,TextAlign::Center);
    }
    pub fn end(&mut self,t:&str,x:f64,y:f64,size:i32,color:&str) {
        self.text(t,x,y,size,color,TextAlign::Right);
    }
}
