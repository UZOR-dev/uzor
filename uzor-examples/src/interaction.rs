//! Shared Uzor input loop. The standalone editor and a mounted editor consume
//! the same gestures. Each page supplies its own target map and routing policy.
use crate::{boring::{Boring, W, Overlay, take::Capture}, page_app::PageSpec, surface::Surface};
use serde_json::{Value,json};
use uzor::{Rect, WidgetId, input::{Sense, WidgetKind, KeyCode}, render::RenderContext};
use uzor_framework::{PanelCx, KeyInput, widgets::mobile::{Drag, Grip}};

pub(crate) type Draw<'a> = Surface<'a, Action, Rect>;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Action {
    Work(W), Weather, Forecast(usize), Status, Tray, Widget, AppWidget(usize), WidgetItem(usize), Guest, WidgetDismiss, Raise(usize),
    Os(usize), Menu, Outside(usize), NavBack, Recents, Shortcut(usize), Console, Pause, Wipe, Channel(usize), Quick(usize), Theme(usize),
    Launch(usize), Tab(usize), Home, Back, AppBack, Forward, Reload, Refresh, ExitWeb,
    Device(usize), Rotate, Controls, Frame(u8), Switcher,
    Configure, Mode(usize), Dock(usize), Binding, Undo, Save, Load,
    Activate(bool), Reposition, Split, Brush, Preset, Clear, Sort, Pick(usize), Open, Return,
    Scroll(bool), Step(usize), Inspect, Dismiss,
}

use Action as A;
impl Action {
    pub fn id(self, page:&impl Scene)->String{
        match self{
            A::Work(W::Target(_)|W::Devices|W::Browser|W::Turn|W::Shell|W::Study|W::Resume)=>page.local_id(self),
            A::Work(op)=>format!("bs/{}",op.path()),
            _=>page.local_id(self),
        }
    }
    pub fn draggable(self)->bool {matches!(self,A::Work(op) if op.drag())||matches!(self,A::Brush|A::Split|A::Reposition|A::Frame(0..=7|11..=33)|A::Home)}
}

pub(crate) trait Scene:Sized {
    fn model(&self)->&Boring;
    fn model_mut(&mut self)->&mut Boring;
    fn draw(&self,c:&mut dyn RenderContext,b:Rect)->Vec<(A,Rect)>;
    fn activate(&mut self,a:A);
    fn cancel_drag(&mut self);
    fn local_id(&self,a:A)->String;
    fn label(&self,a:A)->String;
    fn layer(&self,a:A)->&'static str;
    fn pointer_snapshot(&self)->Value;
    fn icon(&self,a:A,pressed:bool)->uzor::CursorIcon;
    fn inspecting(&self)->bool{false}
    fn before_draw(&mut self,_cx:&mut PanelCx<'_,PageSpec>){}
    fn after_draw(&mut self,_cx:&mut PanelCx<'_,PageSpec>){}
    fn host_drag(&mut self,_a:A,_r:Rect,_ev:Drag){}
    fn host_click(&mut self,_a:A,_r:Rect,_p:(f64,f64))->bool{false}
    fn controls(&self)->Value{
        let app=self.model();
        json!({"revision":app.revision,"items":app.hits.iter().map(|(a,r)|
            json!({"id":a.id(self),"label":self.label(*a),"rect":[r.x,r.y,r.width,r.height],"drag":a.draggable(),"surface":self.layer(*a),"cursor":self.icon(*a,false).css_name()})).collect::<Vec<_>>()})
    }
    fn work_key(&mut self,key:&KeyInput)->bool{
        let app=self.model_mut();
        if let Some((op,t))=&mut app.work.typing{
            let note=matches!(op,W::Write(_));
            let chat=if let W::Compose(i)=*op{Some(i)}else{None};
            match key.code{
                KeyCode::Backspace=>{t.pop();}
                KeyCode::Enter if note&&key.mods.shift=>{if t.chars().count()<1024{t.push('\n');}}
                KeyCode::Enter|KeyCode::Escape=>{
                    app.work.finish_text(key.code==KeyCode::Enter);
                    if let Some(i)=chat.filter(|_|key.code==KeyCode::Enter){app.work.send(i);}
                }
                _=>if !key.mods.ctrl&&!key.mods.meta&&!key.mods.alt{
                    let cap=if note{1024}else if chat.is_some(){160}else{28};
                    let remaining=cap-t.chars().count();
                    t.extend(key.text.as_deref().unwrap_or_default().chars().filter(|c|!c.is_control()).take(remaining));
                }
            }
            app.revision+=1;
            return true;
        }
        if app.work.overlay!=Overlay::None{
            if key.code==KeyCode::Escape{
                let back=matches!(app.work.overlay,Overlay::Source(_)|Overlay::Detail(_));
                self.activate(A::Work(if back{W::Back}else{W::Close}));return true;
            }
            return false;
        }
        if key.mods.ctrl||key.mods.meta{
            let op=match key.code{
                KeyCode::Z if !key.mods.shift=>W::Undo,
                KeyCode::Y|KeyCode::Z=>W::Redo,
                KeyCode::S=>W::Export,
                _=>return false,
            };
            self.activate(A::Work(op));return true;
        }
        if key.code==KeyCode::Escape&&app.work.phone.get()&&app.work.focus!=app.work.main(){
            self.activate(A::Work(W::ReturnMain));return true;
        }
        if let Some(p)=app.work.doc.get(app.work.focus).filter(|p|p.kind==6){
            if let Some(k)=crate::pocket::key(key){
                let id=p.id;
                self.activate(A::Work(W::Key(id,crate::pocket::Action::Input(k))));
                return true;
            }
        }
        false
    }

    fn frame(&mut self,cx:&mut PanelCx<'_,PageSpec>,now:u64){
        if cx.rect.width<=0.||cx.rect.height<=0.{return;}
        if self.model().area!=cx.rect{
            self.cancel_drag();
            let app=self.model_mut();
            app.area=cx.rect;
            app.revision+=1;
        }
        let app=self.model_mut();
        app.clock=now;
        if !app.work.notice.is_empty()&&now.saturating_sub(app.notice_at)<2400{cx.out.request_frame();}
        if let Some(start)=app.work.transition{
            if now.saturating_sub(start)<185{cx.out.request_frame();}else{app.work.transition=None;}
        }
        app.work.pointer=cx.view.raw_pointer();
        self.before_draw(cx);
        let hits=self.draw(cx.render,cx.rect);
        self.after_draw(cx);
        let app=self.model_mut();
        if app.hits!=hits {app.revision+=1;}
        app.hits=hits;
        let down=cx.view.button_down();
        if down&&!app.down{app.pressed=app.work.pointer.and_then(|p|app.over(p));}
        if !down{app.pressed=None;}
        app.down=down;
        self.capture(now,cx.view.raw_pointer(),down,cx.render);
        let inspect=self.inspecting();
        let mut hot=None;
        let mut click=None;
        let mut moves=Vec::new();
        let mut old=std::mem::take(&mut self.model_mut().trackers);
        let mut trackers=Vec::new();
        let swallow=std::mem::take(&mut self.model_mut().block_click);
        let app=self.model();
        for &(a,r) in &app.hits{
            let name=a.id(self);
            let id=WidgetId::from(name.clone());
            let coord=&mut cx.widgets.coord;
            let drag=a.draggable();
            coord.register_atomic(id.clone(),if drag{WidgetKind::DragHandle}else{WidgetKind::Button},r,
                if drag{Sense::CLICK_AND_DRAG}else{Sense::CLICK|Sense::HOVER},&cx.widgets.layer);
            coord.set_a11y(&id, self.label(a), None);
            coord.set_widget_cursor(&id,self.icon(app.pressed.unwrap_or(a),app.pressed.is_some()));
            if cx.view.pointer_over(&id).is_some(){
                hot=Some(a);
                let dy=cx.view.scroll_over(&id).1;
                if dy!=0. && matches!(a,A::Pick(_)|A::Scroll(_)){click=Some((A::Scroll(dy<0.),r,(r.x,r.y)));}
                if let A::Work(W::Choose(id,_)|W::Page(id,_)|W::Scroll(id))=a{
                    let step=A::Work(W::Page(id,dy<0.));
                    if dy!=0.&&id!=0&&app.hits.iter().any(|(op,_)|*op==step||*op==A::Work(W::Scroll(id))){click=Some((step,r,(r.x,r.y)));}
                }
            }
            if drag&&!inspect{
                let mut tracker=old.iter().position(|(key,_)|*key==a).map(|i|old.swap_remove(i).1).unwrap_or_default();
                for ev in tracker.update(cx.view,&id,Grip::Target(r),None,cx.time.now.0){moves.push((a,r,ev));}
                trackers.push((a,tracker));
            }
            if !swallow&&cx.view.clicked(&id){
                click=Some((a,r,cx.view.click_position(&id).unwrap_or((r.center_x(),r.center_y()))));
            }
        }
        let app=self.model_mut();
        app.trackers=trackers;
        if app.hot!=hot{app.hot=hot;cx.out.request_frame();}
        if !moves.is_empty(){
            for (a,r,ev) in moves{
                if let A::Work(_)=a{self.model_mut().work_drag(a,r,ev);}
                else{self.host_drag(a,r,ev);}
            }
            cx.out.request_frame();
        }else if let Some((a,r,p))=click{
            if !self.host_click(a,r,p){
                if matches!(a,A::Work(W::Slide(_)|W::Scroll(_)|W::Scrub(_))){self.model_mut().work_pointer(a,r,p,true);}
                else{self.activate(a);}
            }
            cx.out.request_frame();
        }
    }
}

/// Exercise the same synthetic channel as Uzor Dev, including cursor tracking.
#[cfg(test)]
pub(crate) mod testing {
    use crate::page_app::Page;
    pub use crate::page_app::testing::{Host,open};
    use uzor::input::{ModifierKeys,MouseButton};
    use uzor_framework::{InputEvent,Point,PointerInput,automation::{self,AutoCmd,AutoReply}};

    pub fn send<P:Page>(host:&mut Host<P>,events:impl IntoIterator<Item=InputEvent>){
        let win=Some(host.snapshot().windows[0].id);
        let (client,port)=automation::channel();
        let mut call=|cmd|{
            let reply=client.call_async(cmd,std::time::Duration::from_secs(5));
            host.serve_automation(&port,0.02);
            use std::{future::Future,task::{Context,Poll,Waker}};
            match std::pin::pin!(reply).poll(&mut Context::from_waker(Waker::noop())){
                Poll::Ready(result)=>result.unwrap(),
                Poll::Pending=>panic!("headless host did not handle input"),
            }
        };
        assert!(matches!(call(AutoCmd::Cursor{win,visible:Some(true)}),AutoReply::Cursor{enabled:true,..}));
        for e in events{
            assert!(matches!(call(AutoCmd::Input{win,events:vec![e]}),AutoReply::InputDone{..}));
        }
    }

    pub fn click_at<P:Page>(host:&mut Host<P>,x:f64,y:f64){
        let pos=Point::new(x,y);
        let mods=ModifierKeys::default();
        let button=MouseButton::Left;
        send(host,[PointerInput::Moved{pos,mods},PointerInput::Down{pos,button,mods},
            PointerInput::Up{pos,button,mods}].map(InputEvent::Pointer));
        for _ in 0..2{host.advance(0.02);}
    }

    pub fn drag<P:Page>(host:&mut Host<P>,a:Point,b:Point){
        let mods=ModifierKeys::default();
        let button=MouseButton::Left;
        send(host,[PointerInput::Moved{pos:a,mods},PointerInput::Down{pos:a,button,mods},
            PointerInput::Moved{pos:b,mods},PointerInput::Up{pos:b,button,mods}].map(InputEvent::Pointer));
        for _ in 0..3{host.advance(0.02);}
    }
}
