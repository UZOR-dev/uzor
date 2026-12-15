//! A reusable calculator face. Paint and hit testing share one logical coordinate
//! space. The caller owns focus, scaling and the decision to commit a number.
use super::{Calculator, Key, Key::*};
use crate::formula::Error;
use uzor::{Rect, render::{RenderContext, TextAlign, TextBaseline}};

pub const WIDTH: f64 = 320.;
pub const HEIGHT: f64 = 395.;

#[derive(Clone, Copy, Debug)]
pub struct Palette<'a> {
    pub display: &'a str,
    pub digits: &'a str,
    pub operators: &'a str,
    pub ink: &'a str,
    pub accent: &'a str,
    pub muted: &'a str,
}

impl Default for Palette<'_> {
    fn default() -> Self {
        Self { display:"#102536", digits:"#fffdf6", operators:"#e5dbc3",
            ink:"#152f3e", accent:"#ff9566", muted:"#aec5cc" }
    }
}

/// All bounds use the same local origin as `paint`.
pub fn targets() -> impl Iterator<Item=(Key,Rect)> {
    [Clear,Backspace,Divide,Multiply,Digit(7),Digit(8),Digit(9),Subtract,
     Digit(4),Digit(5),Digit(6),Add,Digit(1),Digit(2),Digit(3),Equal,
     Digit(0),Decimal].into_iter().enumerate().map(|(i,k)| {
        let slot=if k==Decimal {18} else {i};
        let r=Rect::new((slot%4) as f64*82.,108.+(slot/4) as f64*59.,
            if k==Digit(0){156.}else{74.},if k==Equal{110.}else{51.});
        (k,r)
    })
}

pub fn hit(x:f64,y:f64) -> Option<Key> {
    targets().find_map(|(k,r)| (x>=r.x && y>=r.y && x<r.x+r.width && y<r.y+r.height).then_some(k))
}

fn text(c:&mut dyn RenderContext,x:f64,y:f64,size:i32,color:&str,s:&str,align:TextAlign) {
    c.set_font(&format!("{size}px Inter"));
    c.set_text_align(align);
    c.set_text_baseline(TextBaseline::Middle);
    c.set_fill_color(color);
    c.fill_text(s,x,y);
}

fn local(raw:&str) -> String {
    raw.replace('.',",").replace('*',"×").replace('/',"÷").replace('-', "−")
}

/// The face is 320 by 395 logical units. Apply a transform before painting.
pub fn paint(c:&mut dyn RenderContext, calc:&Calculator, hover:Option<Key>, colors:Palette<'_>) {
    let p=colors;
    c.save();
    c.set_fill_color(p.display);
    c.fill_rounded_rect(0.,0.,WIDTH,96.,13.);
    let e=calc.previous().unwrap_or(calc.expression());
    // The calculator accepts ASCII only, so a byte boundary is a character boundary.
    let top=if e.len()>26 {format!("…{}",local(&e[e.len()-25..]))} else {local(e)};

    let (answer,ink)=match calc.result() {
        Ok(v)=>(local(&v.normalize().to_string()),p.digits),
        Err(Error::Empty)=>("0".into(),p.digits),
        Err(Error::Syntax)=>("…".into(),p.muted),
        Err(Error::Divide)=>("Деление на ноль".into(),p.accent),
        Err(_)=>("Вне диапазона".into(),p.accent),
    };
    let n=answer.chars().count().max(1) as i32;
    let separate=!top.is_empty() && top!=answer;
    if separate {text(c,WIDTH-15.,23.,15,p.muted,&top,TextAlign::Right);}
    text(c,WIDTH-15.,if separate {62.} else {48.},(420/n).clamp(12,36),ink,&answer,TextAlign::Right);
    for (key,b) in targets() {
        let (glyph,fill)=match key {
            Digit(n)=>(n.to_string(),p.digits),
            Decimal=>(",".into(),p.digits),
            Add=>("+".into(),p.operators),
            Subtract=>("−".into(),p.operators),
            Divide=>("÷".into(),p.operators),
            Multiply=>("×".into(),p.operators),
            Clear=>("C".into(),p.operators),
            Backspace=>("".into(),p.operators),
            Equal=>("=".into(),p.accent),
        };
        let (fg,bg)=if hover==Some(key) {(p.digits,p.ink)}else{(p.ink,fill)};
        c.set_fill_color(bg);
        c.fill_rounded_rect(b.x,b.y,b.width,b.height,12.);
        let x=b.x+b.width/2.;
        let y=b.y+b.height/2.;
        if key!=Backspace {text(c,x,y,23,fg,&glyph,TextAlign::Center);continue;}
        c.set_stroke_color(fg);
        c.set_stroke_width(1.7);
        c.begin_path();
        c.move_to(x-12.,y);
        for (u,v) in [(-5.,-8.),(11.,-8.),(11.,8.),(-5.,8.),(-12.,0.)] {c.line_to(x+u,y+v);}
        for v in [-3.5,3.5] {
            c.move_to(x-1.,y+v);
            c.line_to(x+6.,y-v);
        }
        c.stroke();
    }
    c.restore();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn double_height_and_double_width_keys_have_one_identity() {
        for (key,b) in targets() {
            assert_eq!(hit(b.x+b.width*0.9,b.y+b.height*0.9),Some(key));
            assert!(b.x+b.width<=WIDTH && b.y+b.height<=HEIGHT);
        }
        assert_eq!(hit(145.,375.),Some(Digit(0)));
        assert_eq!(hit(290.,375.),Some(Equal));
        assert_eq!(hit(80.,128.),None);
        assert_eq!(hit(10.,10.),None);
    }
}
