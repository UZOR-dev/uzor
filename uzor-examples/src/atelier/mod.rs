//! An illustrated print and a cost planner. One action path per document.
use crate::page_app::{Page, PageSpec};
use uzor::{Rect, WidgetId, input::{Sense, WidgetKind}, render::{RenderContext, TextAlign, TextBaseline}};
use uzor_framework::PanelCx;
use uzor_office::{allocation::allocate, flow};

mod poster;
mod budget;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene { Poster, Budget }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Select(usize), Toggle(usize), Palette(usize), Shift(i32),
    Budget(i32), Weight(i32), Units(usize), Undo, Redo, Reset,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Data {
    shown: [bool; 5],
    shift: [i32; 5],
    palette: usize,
    budget: i32,
    weights: [u32; 5],
}
impl Default for Data {
    fn default() -> Self {
        Self { shown: [true; 5], shift: [0; 5], palette: 0,
            budget: 240_000, weights: [36,26,18,12,8] }
    }
}

pub struct Atelier {
    scene: Scene,
    data: Data,
    undo: Vec<Data>,
    redo: Vec<Data>,
    selected: usize,
    units: usize,
    /// Rectangles in window pixels, after responsive layout and zoom.
    pub hits: Vec<(Action, Rect)>,
    hover: Option<Action>,
    flow: Option<FlowMap>,
}
use Action::*;
impl Atelier {
    pub fn new(scene: Scene) -> Self {
        Self { scene, data: Data::default(), undo: vec![], redo: vec![],
            units: 0, selected: if scene == Scene::Poster { 3 } else { 0 },
            hits: vec![], hover: None, flow: None }
    }
    pub fn selected(&self) -> usize { self.selected }
    /// Window coordinates of a stable point inside the last painted ribbon.
    pub fn ribbon_point(&self, row:usize, fraction:f64) -> Option<(f64,f64)> {
        let map=self.flow.as_ref()?;
        let [a,b]=flow::extent(*map.bands.get(row)?,fraction)?;
        if a>=b {return None;}
        Some((map.rect.x+map.rect.width*fraction,map.baseline+(a+b)*0.5*map.scale))
    }
    pub fn allocation(&self) -> Vec<i64> {
        allocate(i64::from(self.data.budget), &self.data.weights).unwrap_or_default()
    }
    pub fn activate(&mut self, a: Action) -> bool {
        let old = self.data;
        match (self.scene, a) {
            (_, Select(i)) if i < 5 => { self.selected = i; return true; }
            (Scene::Budget, Units(i)) if i < 2 => { self.units = i; return true; }
            (_, Undo) => {
                let Some(last) = self.undo.pop() else { return false };
                self.redo.push(old);
                self.data = last;
                return true;
            }
            (_, Redo) => {
                let Some(next) = self.redo.pop() else { return false };
                self.undo.push(old);
                self.data = next;
                return true;
            }
            (_, Reset) => self.data = Data::default(),
            (Scene::Poster, Toggle(i)) if i < 5 => self.data.shown[i] = !old.shown[i],
            (Scene::Poster, Palette(i)) if i < 3 => self.data.palette = i,
            (Scene::Poster, Shift(d)) => {
                self.data.shift[self.selected] = old.shift[self.selected].saturating_add(d).clamp(-5,5)
            }
            (Scene::Budget, Budget(d)) => self.data.budget = old.budget.saturating_add(d).clamp(10_000,990_000),
            (Scene::Budget, Weight(d)) => {
                let w = &mut self.data.weights[self.selected];
                *w = (*w as i32).saturating_add(d).clamp(1,99) as u32;
            }
            _ => return false,
        }
        if old == self.data { return false; }
        if self.undo.len() == 128 { self.undo.remove(0); }
        self.undo.push(old);
        self.redo.clear();
        true
    }
}

/// Converts host-space clicks on a single plot into original row indices.
struct FlowMap {
    rect: Rect,
    scale: f64,
    baseline: f64,
    bands: Vec<flow::Band>,
}
impl FlowMap {
    fn pick(&self, (x,y):(f64,f64)) -> Option<Action> {
        flow::hit(&self.bands,(x-self.rect.x)/self.rect.width,(y-self.baseline)/self.scale).map(Select)
    }
}

struct Desk<'a> {
    c: &'a mut dyn RenderContext,
    scale: f64, x: f64, y: f64,
    hits: Vec<(Action, Rect)>,
    hot: Option<Action>,
    flow: Option<FlowMap>,
}
impl Desk<'_> {
    fn hit(&mut self, a: Action, x:f64, y:f64, w:f64, h:f64) -> bool {
        self.hits.push((a,Rect::new(self.x+x*self.scale,self.y+y*self.scale,w*self.scale,h*self.scale)));
        self.hot == Some(a)
    }
    fn rect(&mut self, color:&str, x:f64,y:f64,w:f64,h:f64, r:f64) {
        self.c.set_fill_color(color);
        if r > 0.0 { self.c.fill_rounded_rect(x,y,w,h,r); } else { self.c.fill_rect(x,y,w,h); }
    }
    fn dot(&mut self,color:&str,x:f64,y:f64,r:f64) {
        self.c.set_fill_color(color);
        self.c.begin_path();
        self.c.arc(x,y,r,0.,std::f64::consts::TAU);
        self.c.fill();
    }
    fn path(&mut self,color:&str,pts:&[(f64,f64)],width:f64) {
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
    fn text(&mut self,t:&str,x:f64,y:f64,size:i32,color:&str,align:TextAlign) {
        let family = if size < 0 { "\"Source Serif 4\"" } else { "Inter" };
        self.c.set_font(&format!("{}px {family}",size.abs()));
        self.c.set_text_align(align);
        self.c.set_text_baseline(TextBaseline::Middle);
        self.c.set_fill_color(color);
        self.c.fill_text(t,x,y);
    }
    fn label(&mut self,t:&str,x:f64,y:f64,size:i32,color:&str) {
        self.text(t,x,y,size,color,TextAlign::Left);
    }
    fn mid(&mut self,t:&str,x:f64,y:f64,size:i32,color:&str) {
        self.text(t,x,y,size,color,TextAlign::Center);
    }
    fn end(&mut self,t:&str,x:f64,y:f64,size:i32,color:&str) {
        self.text(t,x,y,size,color,TextAlign::Right);
    }
    fn history(&mut self, app:&Atelier, x:f64, y:f64, dark:bool) {
        let (ink,off,over,bg) = if dark {
            ("#f0f3f5","#727580","#40414b","#2b2c33")
        } else { ("#223e36","#a7ada9","#cedbd0","#e6ebe4") };
        for (i,(a,enabled)) in [(Undo,!app.undo.is_empty()),(Redo,!app.redo.is_empty()),
            (Reset,app.data!=Data::default())].into_iter().enumerate() {
            let left=x+i as f64*44.;
            let w=if i==2 {78.} else {38.};
            let hot=enabled && self.hit(a,left,y,w,36.);
            self.rect(if hot {over} else {bg},left,y,w,36.,8.);
            let fg=if enabled {ink} else {off};
            if i==2 {
                self.mid("Сбросить",left+w/2.,y+18.,13,fg);
            } else {
                let d=if i==0 {1.} else {-1.};
                let x=left+19.;
                self.path(fg,&[(x-2.*d,y+10.),(x-8.*d,y+15.),(x-2.*d,y+20.)],1.6);
                self.c.begin_path();
                self.c.move_to(x-7.*d,y+15.);
                self.c.bezier_curve_to(x+8.*d,y+14.,x+9.*d,y+17.,x+8.*d,y+25.);
                self.c.stroke();
            }
        }
    }
}
impl Page for Atelier {
    fn title(&self) -> &str {
        match self.scene { Scene::Poster => "Эстамп", Scene::Budget => "Смета тиража" }
    }
    fn show_chrome(&self) -> bool { !cfg!(target_arch = "wasm32") }
    fn size(&self) -> (u32,u32) { (1260,856) }
    fn paint(&mut self, cx:&mut PanelCx<'_, PageSpec>, _:u64) {
        let area=cx.rect;
        if area.width <= 0. || area.height <= 0. {return;}
        let phone=area.width < area.height*0.94;
        let (w,h) = if phone {(400.,820.)} else {(1200.,780.)};
        let scale=(area.width/w).min(area.height/h);
        let x=area.x+(area.width-w*scale)/2.;
        let y=area.y+(area.height-h*scale)/2.;
        cx.render.set_fill_color(match self.scene {Scene::Poster=>"#17181d",Scene::Budget=>"#f7f7f2"});
        cx.render.fill_rect(area.x,area.y,area.width,area.height);
        cx.render.save();
        cx.render.translate(x,y);
        cx.render.scale(scale,scale);
        let mut d=Desk {c:cx.render,scale,x,y,hits:vec![],hot:self.hover,flow:None};
        match self.scene {
            Scene::Poster=>self.poster(&mut d,phone),
            Scene::Budget=>self.budget(&mut d,phone),
        }
        let chart=d.flow;
        self.hits=d.hits;
        cx.render.restore();
        let mut action=None;
        let mut hover=None;
        if let Some(chart)=&chart {
            let id=WidgetId::from("atelier/flow");
            cx.widgets.coord.register_atomic(id.clone(),WidgetKind::Button,chart.rect,
                Sense::CLICK|Sense::HOVER,&cx.widgets.layer);
            hover=cx.view.pointer_over(&id).and_then(|pos|chart.pick(pos));
            // The input snapshot describes the drawing from the preceding frame.
            action=cx.view.click_position(&id).and_then(|pos|self.flow.as_ref()?.pick(pos));
        }
        self.flow=chart;
        // Count only alternate presentations of this target. Enabling undo
        // or hiding an unrelated layer must not change another control's ID.
        for (i,&(target,r)) in self.hits.iter().enumerate() {
            let occurrence=self.hits[..i].iter().filter(|(a,_)|*a==target).count();
            let id=WidgetId::from(format!("atelier/{:?}/{target:?}/{occurrence}",self.scene));
            cx.widgets.coord.register_atomic(id.clone(),WidgetKind::Button,r,
                Sense::CLICK|Sense::HOVER,&cx.widgets.layer);
            if cx.view.pointer_over(&id).is_some() { hover=Some(target); }
            if cx.view.clicked(&id) { action=Some(target); }
        }
        if self.hover!=hover {self.hover=hover; cx.out.request_frame();}
        if action.is_some_and(|a| self.activate(a)) { cx.out.request_frame(); }
    }
}
