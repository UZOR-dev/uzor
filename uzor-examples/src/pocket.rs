//! Pocket calculator, sharing its keys and decimal evaluator with the slide editor.
use crate::{page_app::{Page, PageSpec}, surface::Surface};
use uzor::{Rect, WidgetId, input::{KeyCode, Sense, WidgetKind}};
use uzor_framework::{KeyInput, PanelCx};
use uzor_office::calculator::{Calculator, Key, keypad};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action { Input(Key), Recall(usize), ClearTape }

#[derive(Default)]
pub struct Pocket {
    pub calculator: Calculator,
    tape: Vec<(String,Calculator)>,
    pub hits: Vec<(Action,Rect)>,
    hover: Option<Action>,
}

pub(super) fn key(input:&KeyInput)->Option<Key> {
    if input.mods.ctrl || input.mods.meta || input.mods.alt {return None;}
    match input.code {
        KeyCode::Enter=>Some(Key::Equal),
        KeyCode::Backspace=>Some(Key::Backspace),
        KeyCode::Delete|KeyCode::Escape=>Some(Key::Clear),
        _=>input.text.as_deref().and_then(|s|s.chars().next()).and_then(Calculator::key)
            .or(match input.code {
                KeyCode::Plus=>Some(Key::Add),
                KeyCode::Minus=>Some(Key::Subtract),
                _=>None,
            }),
    }
}

impl Pocket {
    pub fn activate(&mut self, action:Action) -> bool {
        match action {
            Action::Input(Key::Equal) => {
                let expr=self.calculator.expression().to_owned();
                if !self.calculator.press(Key::Equal) {return false;}
                if expr!=self.calculator.expression() {
                    self.tape.insert(0,(expr,self.calculator.clone()));
                    self.tape.truncate(5);
                }
            }
            Action::Input(k)=>return self.calculator.press(k),
            Action::Recall(i)=>{
                let Some((_,answer))=self.tape.get(i) else {return false;};
                self.calculator=answer.clone();
            }
            Action::ClearTape=>self.tape.clear(),
        }
        true
    }

    pub(crate) fn draw(&self,d:&mut Surface<Action>,phone:bool) {
        let (dark,ivory,mint)=("#132f31","#fbf6e5","#9cdbc4");
        let (x,y)=(29.,91.);
        d.rect("#e9e2d2",9.,12.,360.,494.,26.);
        // Abacus mark with three offset beads.
        for (i,u) in [5.,19.,11.].into_iter().enumerate() {
            let v=43.+9.*i as f64;
            d.rect(dark,32.,v,29.,1.7,0.);
            d.dot(if i==1 {"#e96e46"} else {dark},33.+u,v+0.8,4.);
        }
        d.label("Счёт",76.,52.,-28,dark);
        if phone {
            let over=d.hit(Action::ClearTape,217.,31.,133.,42.);
            d.end("Очистить ленту",346.,52.,14,if over {"#9c3917"} else {dark});
        }
        let hot=match self.hover {Some(Action::Input(k))=>Some(k),_=>None};
        d.c.save();
        d.c.translate(x,y);
        keypad::paint(d.c,&self.calculator,hot,keypad::Palette {
            ink:dark,display:dark,operators:"#d7ccb6",..Default::default()
        });
        d.c.restore();
        for (k,b) in keypad::targets(){d.hit(Action::Input(k),x+b.x,y+b.y,b.width,b.height);}
        let (u,v,w,h,count)=if phone {(10.,531.,358.,60.,3)}else{(416.,41.,325.,78.,5)};
        d.label("Лента",u,v,if phone {17} else {-28},ivory);
        if !phone && !self.tape.is_empty(){
            let over=d.hit(Action::ClearTape,u+w-91.,v-19.,91.,39.);
            d.end("Очистить",u+w,v,14,if over {ivory} else {mint});
        }
        if self.tape.is_empty() {
            d.label("Нажмите «=», чтобы оставить расчёт",u,v+49.,15,mint);
            d.label("в ленте. Нажмите на результат,",u,v+72.,15,mint);
            d.label("чтобы использовать его ещё раз.",u,v+95.,15,mint);
        }
        for (i,(expr,value)) in self.tape.iter().take(count).enumerate() {
            let y=v+26.+i as f64*h;
            if d.hit(Action::Recall(i),u-3.,y,w+6.,h) {d.rect("#224344",u-3.,y,w+6.,h,8.);}
            d.rect("#396162",u,y,w,1.,0.);
            let s=if expr.len()>31 {format!("…{}",&expr[expr.len()-30..])} else {expr.clone()};
            d.label(&s.replace('.',",").replace('*',"×").replace('/',"÷"),u+5.,y+17.,14,mint);
            let result=value.expression().replace('.',",");
            d.end(&result,u+w-5.,y+h-18.,if result.len()>20 {14} else {21},ivory);
        }
    }
}

impl Page for Pocket {
    fn title(&self)->&str {"Счёт"}
    fn size(&self)->(u32,u32) {(824,609)}
    fn show_chrome(&self)->bool { !cfg!(target_arch="wasm32") }
    fn on_key(&mut self,input:&KeyInput)->bool {
        key(input).is_some_and(|k|self.activate(Action::Input(k)))
    }
    fn paint(&mut self,cx:&mut PanelCx<'_,PageSpec>,_:u64) {
        let b=cx.rect;
        if b.width<=0. || b.height<=0. {return;}
        let phone=b.width<b.height;
        let (width,height)=if phone {(378.,755.)} else {(760.,519.)};
        let scale=(b.width/width).min(b.height/height).min(1.45);
        let x=b.x+(b.width-width*scale)/2.;
        let y=b.y+(b.height-height*scale)/2.;
        cx.render.set_fill_color("#132f31");
        cx.render.fill_rect(b.x,b.y,b.width,b.height);
        cx.render.save();
        cx.render.translate(x,y);
        cx.render.scale(scale,scale);
        let mut d=Surface {c:cx.render,scale,x,y,hits:vec![],hot:self.hover,geometry:None};
        self.draw(&mut d,phone);
        self.hits=d.hits;
        cx.render.restore();
        let mut hover=None;
        let mut action=None;
        for &(a,r) in &self.hits {
            let id=WidgetId::from(format!("calc/{a:?}"));
            cx.widgets.coord.register_atomic(id.clone(),WidgetKind::Button,r,
                Sense::CLICK|Sense::HOVER,&cx.widgets.layer);
            if cx.view.pointer_over(&id).is_some(){hover=Some(a);}
            if cx.view.clicked(&id){action=Some(a);}
        }
        if self.hover!=hover {self.hover=hover;cx.out.request_frame();}
        if action.is_some_and(|a|self.activate(a)) {cx.out.request_frame();}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page_app::testing::{open,click_at};
    #[test]
    fn tape_reuses_a_result_without_retyping_it() {
        let mut h=open(Pocket::default());
        let keys=|s:&str|s.chars().map(|c|Action::Input(Calculator::key(c).unwrap())).collect::<Vec<_>>();
        let mut actions=keys("32*4=1+2=");
        actions.push(Action::Recall(1));
        actions.extend(keys("/2="));
        for action in actions {
            let (_,r)=h.runtime().app().page.hits.iter().find(|(a,_)|*a==action).unwrap();
            let (x,y)=(r.x+r.width/2.,r.y+r.height/2.);
            click_at(&mut h,x,y);
        }
        assert_eq!(h.runtime().app().page.calculator.expression(),"64");
    }
}
