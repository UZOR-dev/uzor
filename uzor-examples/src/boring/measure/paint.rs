//! Observe the drawing commands from the same layout pass as the hit map.
//! This wraps the active painter. It never substitutes monospace test metrics.
use super::*;
use uzor::render::{BatchPainter,Effects,GradientPainter,ImagePainter,Masking,Painter,ShapeHelpers,
    TextAlign,TextBaseline,TextBounds,TextMetrics,TextRenderer,UiEffectHelpers};

#[derive(Clone)]
struct State{
    clip:Rect,x:f64,y:f64,sx:f64,sy:f64,font:String,align:TextAlign,baseline:TextBaseline,
    fill:String,rotated:bool,
}
impl State{
    fn bounds(&self,x:f64,y:f64,w:f64,h:f64)->Rect{
        Rect::new(self.x+self.sx*x,self.y+self.sy*y,self.sx*w,self.sy*h)
    }
}
pub(super) struct Trace<'a>{
    scope:&'a std::cell::Cell<&'static str>,
    ctx:&'a mut dyn RenderContext,state:State,stack:Vec<State>,path:Option<Rect>,
    pub text:Vec<Value>,pub boxes:Vec<Value>,pub omitted:usize,
}
impl<'a> Trace<'a>{
    pub fn new(ctx:&'a mut dyn RenderContext,area:Rect,scope:&'a std::cell::Cell<&'static str>)->Self{
        Self{ctx,scope,state:State{clip:area,x:0.,y:0.,sx:1.,sy:1.,font:"12px Inter".into(),
            align:TextAlign::Left,baseline:TextBaseline::Middle,fill:String::new(),rotated:false},
            stack:vec![],path:None,text:vec![],boxes:vec![],omitted:0}
    }
    fn shape(&mut self,x:f64,y:f64,w:f64,h:f64,r:f64){
        let s=&self.state;
        let b=s.bounds(x,y,w,h);
        let Some(v)=intersect(s.clip,b)else{return};
        if s.rotated||self.boxes.len()>=2048{self.omitted+=1;return}
        self.boxes.push(json!({"scope":self.scope.get(),"rect":rect_json(b),"visible":rect_json(v),"radius":r*s.sx,"fill":s.fill}));
    }
    fn run(&mut self,text:&str,x:f64,y:f64){
        let s=&self.state;
        if text.is_empty(){return}
        if s.rotated||self.text.len()>=2048{self.omitted+=1;return}
        let size=s.font.split_whitespace().find_map(|v|v.strip_suffix("px")?.parse::<f64>().ok());
        let Some(h)=size else{self.omitted+=1;return};
        let w=self.ctx.measure_text(text);
        if w<=0.||!w.is_finite(){self.omitted+=1;return}
        let u=x-match s.align{TextAlign::Left=>0.,TextAlign::Center=>w*0.5,TextAlign::Right=>w};
        let v=y-match s.baseline{TextBaseline::Top=>0.,TextBaseline::Middle=>h*0.5,
            TextBaseline::Bottom=>h,TextBaseline::Alphabetic=>self.ctx.text_bounds(text,&s.font).ascent};
        let b=s.bounds(u,v,w,h);
        let Some(visible)=intersect(s.clip,b)else{return};
        let overflow=(b.width-visible.width).max(0.);
        self.text.push(json!({"scope":self.scope.get(),"text":text,"font":s.font,"px":h*s.sy,"fill":s.fill,"rect":rect_json(b),
            "visible":rect_json(visible),"clip_x":overflow,"ellipsis":text.ends_with('…')||text.ends_with("...")}));
    }
    fn clip_to(&mut self,r:Rect){
        self.state.clip=intersect(self.state.clip,r).unwrap_or(Rect::new(0.,0.,0.,0.));
    }
}
impl Painter for Trace<'_>{
    fn save(&mut self){self.stack.push(self.state.clone());self.ctx.save();}
    fn restore(&mut self){if let Some(s)=self.stack.pop(){self.state=s;}self.ctx.restore();}
    fn translate(&mut self,x:f64,y:f64){
        self.state.x+=x*self.state.sx;self.state.y+=y*self.state.sy;self.ctx.translate(x,y);
    }
    fn scale(&mut self,x:f64,y:f64){
        self.state.rotated|=x<=0.||y<=0.;self.state.sx*=x;self.state.sy*=y;self.ctx.scale(x,y);
    }
    fn rotate(&mut self,a:f64){self.state.rotated|=a!=0.;self.ctx.rotate(a);}
    fn set_fill_color(&mut self,c:&str){self.state.fill=c.into();self.ctx.set_fill_color(c);}
    fn set_stroke_color(&mut self,c:&str){self.ctx.set_stroke_color(c);}
    fn set_global_alpha(&mut self,v:f64){self.ctx.set_global_alpha(v);}
    fn set_stroke_width(&mut self,v:f64){self.ctx.set_stroke_width(v);}
    fn set_line_dash(&mut self,v:&[f64]){self.ctx.set_line_dash(v);}
    fn set_line_cap(&mut self,v:&str){self.ctx.set_line_cap(v);}
    fn set_line_join(&mut self,v:&str){self.ctx.set_line_join(v);}
    fn begin_path(&mut self){self.path=None;self.ctx.begin_path();}
    fn move_to(&mut self,x:f64,y:f64){self.ctx.move_to(x,y);}
    fn line_to(&mut self,x:f64,y:f64){self.ctx.line_to(x,y);}
    fn close_path(&mut self){self.ctx.close_path();}
    fn rect(&mut self,x:f64,y:f64,w:f64,h:f64){
        self.path=Some(self.state.bounds(x,y,w,h));self.ctx.rect(x,y,w,h);
    }
    fn arc(&mut self,x:f64,y:f64,r:f64,a:f64,b:f64){self.ctx.arc(x,y,r,a,b);}
    fn ellipse(&mut self,x:f64,y:f64,rx:f64,ry:f64,a:f64,b:f64,c:f64){self.ctx.ellipse(x,y,rx,ry,a,b,c);}
    fn quadratic_curve_to(&mut self,u:f64,v:f64,x:f64,y:f64){self.ctx.quadratic_curve_to(u,v,x,y);}
    fn bezier_curve_to(&mut self,a:f64,b:f64,c:f64,d:f64,x:f64,y:f64){self.ctx.bezier_curve_to(a,b,c,d,x,y);}
    fn stroke(&mut self){self.ctx.stroke();}
    fn fill(&mut self){self.ctx.fill();}
}
impl TextMetrics for Trace<'_>{
    fn measure_text(&self,t:&str)->f64{self.ctx.measure_text(t)}
    fn text_bounds(&self,t:&str,f:&str)->TextBounds{self.ctx.text_bounds(t,f)}
}
impl TextRenderer for Trace<'_>{
    fn set_font(&mut self,f:&str){self.state.font=f.into();self.ctx.set_font(f);}
    fn set_text_align(&mut self,a:TextAlign){self.state.align=a;self.ctx.set_text_align(a);}
    fn set_text_baseline(&mut self,b:TextBaseline){self.state.baseline=b;self.ctx.set_text_baseline(b);}
    fn fill_text(&mut self,t:&str,x:f64,y:f64){self.run(t,x,y);self.ctx.fill_text(t,x,y);}
    fn stroke_text(&mut self,t:&str,x:f64,y:f64){self.run(t,x,y);self.ctx.stroke_text(t,x,y);}
}
impl ShapeHelpers for Trace<'_>{
    fn rounded_rect(&mut self,x:f64,y:f64,w:f64,h:f64,r:f64){
        self.path=Some(self.state.bounds(x,y,w,h));self.ctx.rounded_rect(x,y,w,h,r);
    }
    fn stroke_rect(&mut self,x:f64,y:f64,w:f64,h:f64){self.ctx.stroke_rect(x,y,w,h);}
    fn fill_rect(&mut self,x:f64,y:f64,w:f64,h:f64){self.shape(x,y,w,h,0.);self.ctx.fill_rect(x,y,w,h);}
    fn fill_rounded_rect(&mut self,x:f64,y:f64,w:f64,h:f64,r:f64){
        self.shape(x,y,w,h,r.min(w.min(h)/2.));self.ctx.fill_rounded_rect(x,y,w,h,r);
    }
}
impl Masking for Trace<'_>{
    fn clip(&mut self){if let Some(b)=self.path{self.clip_to(b);}self.ctx.clip();}
    fn clip_rect(&mut self,x:f64,y:f64,w:f64,h:f64){
        self.clip_to(self.state.bounds(x,y,w,h));self.ctx.clip_rect(x,y,w,h);
    }
}
impl GradientPainter for Trace<'_>{
    fn fill_linear_gradient(&mut self,stops:&[(f32,&str)],x:f64,y:f64,u:f64,v:f64){
        self.ctx.fill_linear_gradient(stops,x,y,u,v);
    }
}
impl BatchPainter for Trace<'_>{}
impl Effects for Trace<'_>{}
impl UiEffectHelpers for Trace<'_>{}
impl RenderContext for Trace<'_>{
    fn dpr(&self)->f64{self.ctx.dpr()}
    fn image_painter(&mut self)->Option<&mut dyn ImagePainter>{self.ctx.image_painter()}
}
