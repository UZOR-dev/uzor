//! A rich message owns one movable chart. The projected copy never registers hits.
use super::*;
use canvas::{Canvas,Tile,Axis,Side,Mode,Header,Seam,Visibility,Geometry,rect_json};
use workshop::{Document,Panel,Id};
use serde::{Deserialize,Serialize};
use std::cell::{Cell,RefCell};
use uzor_framework::{WindowId,WindowCmd,AppCommand,WindowSpec,SizePx};

mod draw;
mod media;
mod feed;
pub(crate) mod blocks;
pub(crate) mod data;
pub(crate) mod layout;
mod views;

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub(crate) enum Place { #[default] Text, Side, Dock, Window }

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub(crate) enum Attachment{Report,Board}

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(default,deny_unknown_fields)]
pub(crate) struct Thread{
    pub chat:Id,pub side:Id,pub widget:Id,
    pub place:Place,pub mobile:bool,pub sheet:bool,pub slot:u8,
    pub heading:String,pub intro:String,pub source:String,pub title:String,pub details:String,
    pub labels:[String;4],pub values:[u32;4],pub period:usize,pub metric:usize,pub row:usize,
    pub clip:bool,
    #[serde(skip_serializing_if="std::ops::Not::not")]
    pub auto_side:bool,
    #[serde(skip_serializing_if="Option::is_none")]
    pub attachment:Option<Attachment>,
    #[serde(skip_serializing_if="Option::is_none")]
    pub feed:Option<feed::Feed>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub blocks:Vec<blocks::Block>,
}
impl Default for Thread{
    fn default()->Self{
        Self{chat:1,side:2,widget:3,place:Place::Text,mobile:false,sheet:false,slot:0,auto_side:false,
            heading:"Скорость обработки кадров".into(),
            intro:"Сравнил четыре способа обработки одной сцены. Выбери размер кадра и показатель, чтобы увидеть разницу.".into(),
            details:"- **CPU** обрабатывает один кадр за другим или делит работу на блоки.\n- **GPU** выполняет блоки параллельно. Общий буфер сокращает число копирований.\n- Для каждого режима сравниваем медиану трёх запусков одной сцены.".into(),
            source:"Методика замера".into(),title:"Производительность".into(),
            labels:["CPU · один поток","CPU · блоки","GPU · базовый","GPU · общий буфер"].map(String::from),
            values:[750,3570,4270,4310],period:0,metric:0,row:3,clip:false,attachment:None,feed:None,blocks:vec![]}
    }
}
impl Thread{
    pub fn owns(&self,id:Id)->bool{[self.chat,self.side,self.widget].contains(&id)}
    pub fn embeds(&self,id:Id)->bool{
        self.blocks.iter().any(|b|matches!(b.content,blocks::Content::Panel{panel,..} if panel==id))
    }
    pub fn validate(&self,doc:&Document)->Result<(),String>{
        for (id,kind) in [(self.chat,8),(self.side,5),(self.widget,1)]{
            if doc.get(id).map(|p|p.kind)!=Some(kind){return Err("invalid message slot".into())}
        }
        if !self.blocks.is_empty(){
            if self.feed.is_some()||self.attachment.is_some()||self.place!=Place::Text||self.clip{
                return Err("blocks require the inline slot".into())
            }
            blocks::validate(&self.blocks)?;
            let mut used=std::collections::BTreeSet::new();
            for block in &self.blocks{
                if let blocks::Content::Panel{panel,..}=block.content{
                    if self.owns(panel)||doc.get(panel).is_none()||!used.insert(panel){
                        return Err("unknown, recursive or duplicate inline panel".into())
                    }
                }
            }
        }
        if let Some(record)=&self.feed{
            if self.attachment.is_some()||self.place!=Place::Text{return Err("feed requires an inline slot".into())}
            record.validate()?;
        }
        if self.period>=3||self.metric>=2||self.row>=4||self.slot>1
            ||self.values.iter().any(|v|*v==0||*v>10000000)
            ||self.labels.iter().chain([&self.heading,&self.title,&self.source,&self.intro,&self.details]).any(|s|s.trim().is_empty()||s.len()>1200){
            return Err("invalid message chart".into())
        }
        Ok(())
    }
    fn rates(&self)->[f64;4]{
        let factors=[[1.,1.,1.,1.],[0.61,0.64,0.70,0.74],[0.25,0.27,0.39,0.43]];
        std::array::from_fn(|j|{
            let rate=self.values[j] as f64/10.*factors[self.period][j];
            if self.metric==0{rate}else{1000./rate}
        })
    }
}

#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub(crate) enum Act{
    Layout(u16,layout::Action),
    Data(u16,bool,data::Command),
    Block(u16,blocks::Op),
    Grip, Move, Period, Metric, Row(usize),Return,Reader(usize),Close,Insert,Browse,
    Previous,Playback,Next,Timeline,Info,
    Preview,Section(usize),Fit,Clip,Play,Seek,Panel,Link,Scroll,Dismiss,Up,Down,Slot,Target(Place),File,Wide,Video,
}
impl Act{
    pub fn drag(self)->bool{matches!(self,Self::Grip|Self::Move|Self::Seek|Self::Timeline|Self::Scroll|
        Self::Layout(_,layout::Action::Move|layout::Action::ChipGrip)|
        Self::Block(_,blocks::Op::Body|blocks::Op::Companion)|
        Self::Block(_,blocks::Op::Guest|blocks::Op::Element(_)|blocks::Op::Detail)|
        Self::Data(_,_,data::Command::Cell(_)|data::Command::Row(_))|
        Self::Data(_,_,data::Command::Range|data::Command::Left|data::Command::Right)|
        Self::Block(_,blocks::Op::Scrub|blocks::Op::Trace|blocks::Op::Lift|blocks::Op::Shift))}
    pub fn path(self)->String{
        match self{
            Self::Layout(id,cmd)=>format!("block/{id}/layout/{}",cmd.path()),
            Self::Block(id,blocks::Op::Point(n))=>format!("block/{id}/point/{n}"),
            Self::Block(id,blocks::Op::Element(n))=>format!("block/{id}/element/{n}"),
            Self::Block(id,blocks::Op::Candle(n))=>format!("block/{id}/detail/candle/{n}"),
            Self::Data(id,detail,cmd)=>format!("block/{id}/{}{}",if detail{"detail/"}else{""},cmd.path()),
            Self::Block(id,op)=>format!("block/{id}/{}",op.key()),
            Self::Section(i)=>format!("section/{i}"),
            Self::Row(i)=>format!("row/{i}"),Self::Reader(i)=>format!("link/{i}"),
            Self::Target(p)=>format!("drop/{p:?}").to_lowercase(),
            _=>format!("{self:?}").to_lowercase()
        }
    }
    pub fn label(self)->&'static str{
        match self{
            Self::Layout(_,cmd)=>cmd.label(),
            Self::Block(_,op)=>op.label(),
            Self::Data(_,_,cmd)=>cmd.label(),
            Self::Playback=>"Пуск или пауза",Self::Previous=>"Предыдущий шаг",Self::Next=>"Следующий шаг",
            Self::Timeline=>"Позиция в записи",Self::Info=>"Сведения о записи",
            Self::Section(_)=>"Увеличить фрагмент",Self::Preview=>"Открыть иллюстрацию",Self::Fit=>"Весь лист",
            Self::Grip=>"Перетащить виджет",Self::Move=>"Передвинуть окно",Self::Period=>"Размер кадра",Self::Metric=>"Показатель",
            Self::Row(_)=>"Выбрать серию",Self::Return=>"Вернуть в сообщение",Self::Reader(_)=>"Открыть источник",
            Self::Browse=>"Открыть в сообщении",Self::Close=>"Закрыть",Self::Insert=>"Добавить в сообщение",Self::Clip=>"Вставить видео",Self::Play=>"Воспроизведение",
            Self::Seek=>"Перемотка",Self::Panel=>"Материалы",Self::Link=>"Добавить ссылку",Self::Scroll=>"Прокрутить",
            Self::Dismiss=>"Закрыть по фону",Self::Up=>"Выше",Self::Down=>"Ниже",Self::Slot=>"Перенести ниже",Self::Target(_)=>"Место вставки",
            Self::File=>"Открыть видео",Self::Wide=>"Размер страницы",Self::Video=>"Смотреть видео",
        }
    }
}
#[derive(Default)]
pub(super) struct WindowInput{
    hits:Vec<(A,Rect)>,hot:Option<A>,pressed:Option<A>,down:bool,area:Option<Rect>,
    trackers:Vec<(A,DragTracker)>,pointer:Option<(f64,f64)>,swallow:bool,
}
#[derive(Default)]
pub(super) struct Session{
    previous_click:Option<A>,
    pub(super) blocks:blocks::Runtime,
    player:feed::Player,
    pub(super) preview:bool,section:Option<usize>,sheet_bounds:Cell<Option<Rect>>,
    pub drag:Option<(f64,f64)>,pub target:Option<Place>,
    pub regions:RefCell<Vec<(Place,Rect)>>,pub in_child:bool,
    pub main:Option<WindowId>,pub child:Option<WindowId>,pub pending:bool,
    pub detached:bool,child_input:WindowInput,closing_at:Option<u64>,
    scroll:f64,max:Cell<f64>,offset:Option<(f64,f64)>,floating:Cell<Option<Rect>>,
    origin:Option<(f64,f64)>,reader:Option<usize>,menu:bool,materials:bool,
    playing:bool,elapsed:u64,start:u64,wide:bool,video_length:Option<u64>,picking:bool,
    pub local_link:Option<String>,web:bool,web_rect:Cell<Option<Rect>>,posted:usize,follow_post:bool,pub touch:bool,
}
impl Workshop{
    pub fn thread(&self)->Option<&Thread>{self.doc.canvas.as_ref()?.thread.as_ref()}
}
impl Session{
    fn swap(&mut self,app:&mut Boring){
        let s=&mut self.child_input;
        std::mem::swap(&mut s.hits,&mut app.hits);
        std::mem::swap(&mut s.hot,&mut app.hot);
        std::mem::swap(&mut s.down,&mut app.down);
        std::mem::swap(&mut s.pressed,&mut app.pressed);
        std::mem::swap(&mut s.pointer,&mut app.work.pointer);
        std::mem::swap(&mut s.swallow,&mut app.block_click);
        std::mem::swap(&mut s.trackers,&mut app.trackers);
        let last=s.area.replace(app.area);
        app.area=last.unwrap_or(Rect::new(0.,0.,0.,0.));
        self.in_child=!self.in_child;
    }
    fn playhead(&self,now:u64)->u64{
        if self.video_length.is_some(){self.elapsed}
        else if self.playing{(self.elapsed+now.saturating_sub(self.start))%12000}else{self.elapsed%12000}
    }
    fn region(&self,p:(f64,f64))->Option<Place>{
        self.regions.borrow().iter().rev().find(|(_,r)|pointer::inside(*r,p)).map(|(k,_)|*k)
    }
}
impl Boring{
    pub(super) fn thread_visible(&self,id:Id)->bool{
        if self.external_panel(id){return false}
        self.work.thread().is_none_or(|t|{
            let rt=&self.story.blocks;
            if t.side==id&&t.auto_side&&!t.blocks.is_empty(){return rt.summary||rt.at(Place::Side)&&!rt.drawer}
            !t.embeds(id)&&(t.widget!=id||t.place==Place::Dock||!t.blocks.is_empty()&&rt.at(Place::Dock))
        })
    }
    pub(super) fn story_menu(&self)->bool{self.story.blocks.layout_menu.is_some()||self.story.menu||self.story.reader.is_some()}
    pub(super) fn reset_thread(&mut self){
        self.panels=Default::default();
        self.story.blocks.clear();
        Self::discard_video();
        if self.story.web{Self::site(None,None);}
        self.story=Session{main:self.story.main,child:self.story.child,..Session::default()};
    }
    pub(super) fn story_escape(&mut self)->bool{
        if !self.story.blocks.library.recent.is_empty(){self.story.blocks.library.recent.clear();return true}
        if self.story.blocks.layout_menu.take().is_some(){return true}
        if self.close_block(){return true}
        if self.story.drag.take().is_some(){
            self.story.target=None;self.trackers.clear();self.block_click=true;
        }else if self.story.preview||self.story.reader.is_some()||self.story.menu||self.story.materials{
            self.story_action(Act::Close);
        }else{return false}
        true
    }
    fn swap_child(&mut self){
        let mut s=std::mem::take(&mut self.story);
        s.swap(self);self.story=s;
    }
    pub(super) fn thread_frame(&mut self,cx:&mut PanelCx<'_,PageSpec>,now:u64){
        let main=*self.story.main.get_or_insert(cx.window);
        let child=main!=cx.window;
        if child{
            self.story.child=Some(cx.window);self.story.pending=false;
            self.swap_child();
        }
        self.story.touch=cx.view.coarse_pointer();
        if !child{self.figure_clicks(cx);self.scene_frame(cx,now);}
        if !self.down&&cx.view.button_down(){
            self.story.blocks.search=None;
        }
        if self.work.thread().is_some()&&self.work.overlay==Overlay::None{
            let dy=cx.view.scroll().1;
            let s=&self.story;
            if dy!=0.&&s.reader.is_none()&&!s.preview&&!s.menu&&s.drag.is_none()&&self.panels.menu.is_none(){
                let guest=cx.view.raw_pointer().and_then(|p|self.over(p).map(|a|(p,a)));
                if let Some((pos,A::Work(W::Story(Act::Block(id,op @ (blocks::Op::Guest|blocks::Op::Element(_)|blocks::Op::Detail))))))=guest{
                    self.story.blocks.guest_pointer(id,pos,"wheel",json!((-dy*20.).clamp(-1600.,1600.)),op==blocks::Op::Detail);
                }else if !self.data_wheel(dy,cx.view.raw_pointer())&&!child&&!self.surface_modal(){
                    let rt=&mut self.story.blocks;
                    // Framework wheel input is in lines, both reading offsets are in pixels.
                    let dy=if rt.has_blocks(){dy*20.}else{dy};
                    if rt.full.is_some(){
                        rt.full_scroll=(rt.full_scroll-dy).clamp(0.,rt.full_max.get());
                    }else if !rt.shielded(){
                        self.story.scroll=(self.story.scroll-dy).clamp(0.,self.story.max.get());
                    }
                }
            }
        }
        self.story.blocks.clock=now;
        if !child{
            if self.story.picking||self.story.video_length.is_some(){self.video_clock();}
            if let Some(t)=self.work.thread(){
                let n=self.work.live[&t.chat].messages.len();
                if self.story.posted!=n{self.story.follow_post=true;self.story.posted=n;}
            }
            self.story.web_rect.set(None);self.story.sheet_bounds.set(None);
        }
        if !child{
            if let Some(feed)=self.work.thread().and_then(|t|t.feed.as_ref()){
                self.story.player.update(feed,now);
                if self.story.player.running(){cx.out.request_frame();}
            }
        }
        if !child{
            if self.poll_chat(){cx.out.request_frame();}
            let rt=&mut self.story.blocks;
            rt.reconcile(self.work.thread().map(|t|t.blocks.as_slice()).unwrap_or_default());
            if rt.side.is_some(){rt.drawer=rt.at(Place::Side)&&(self.work.viewport.get().width<700.||self.work.thread().is_some_and(|t|t.mobile));}
            rt.begin();
        }
        let anchor=if child{None}else{self.story.blocks.reveal_origin.take()};
        self.frame(cx,now);
        if !child&&!self.down{
            let hover=cx.view.raw_pointer().and_then(|p|match self.over(p){
                Some(A::Work(W::Story(Act::Block(id,op @ (blocks::Op::Guest|blocks::Op::Element(_)|blocks::Op::Detail)))))=>
                    Some((id,p,op==blocks::Op::Detail)),
                _=>None,
            });
            let rt=&mut self.story.blocks;
            if rt.web_hover!=hover{
                if let Some((id,pos,detail))=hover{rt.guest_pointer(id,pos,"move",json!(false),detail);}
                rt.web_hover=hover;
            }
        }
        if !child&&!self.down{self.story.blocks.cancelled_lift=false;}
        if let Some(id)=anchor{
            let rt=&self.story.blocks;
            if let (Some(b),Some(v))=(rt.boxes.borrow().get(&id),rt.view.get()){
                let dy=if b.y<v.y||b.height>=v.height-24.{b.y-v.y-12.}
                    else{(b.bottom()-v.bottom()+12.).max(0.)};
                if dy.abs()>0.5{
                    self.story.scroll=(self.story.scroll+dy).clamp(0.,self.story.max.get());
                    cx.out.request_frame();
                }
            }
        }
        if !child&&self.sync_blocks(){cx.out.request_frame();}
        if !child&&self.story.player.running(){cx.out.request_frame();}
        if !child&&self.story.web{
            let area=self.story.web_rect.get().filter(|_|self.work.overlay==Overlay::None);
            Self::site(self.story.reader.and_then(|i|self.story_url(i)),area);
        }
        if !child&&(self.story.scroll>self.story.max.get()||self.story.follow_post){
            self.story.follow_post=false;
            self.story.scroll=self.story.max.get();cx.out.request_frame();
        }
        if self.story.drag.is_some()||self.story.picking||self.story.playing&&self.work.thread().is_some(){cx.out.request_frame();}
        if child{self.swap_child();}
        let detached=(self.work.thread().is_some_and(|t|t.place==Place::Window||self.story.blocks.at(Place::Window))
            ||self.work.scene().is_some_and(|s|s.window))&&self.story.detached;
        // DevControl finishes a pointer batch with a settling tick on the same window.
        // Leave the returning surface addressable through that tick.
        if detached{self.story.closing_at=None;}
        if detached&&self.story.child.is_none()&&!self.story.pending{
            let mut spec=WindowSpec::new("thread-widget","Uzor · Виджет",SizePx::new(560,396));
            spec.min_inner_size=Some(SizePx::new(320,300));
            self.story.pending=true;
            cx.out.command(AppCommand::Window(WindowCmd::Open(spec)));
        }else if !detached{
            if let Some(win)=self.story.child{
                let end=*self.story.closing_at.get_or_insert(now+140);
                if now<end{cx.out.request_frame();return}
                self.story.child=None;
                self.story.closing_at=None;
                cx.out.command(AppCommand::Window(WindowCmd::Close(win)));
                self.story.child_input=WindowInput::default();
                self.story.detached=false;
            }
        }
        if child{
            cx.out.command(AppCommand::Cadence(uzor_framework::CadenceCmd::Invalidate{
                win:main,region:None,bits:uzor::render::InvalidateBits::ALL}));
        }
    }
    fn story_url(&self,i:usize)->Option<&str>{
        let id=self.work.thread()?.chat;
        let msg=if let Some(key)=i.checked_sub(100000){
            let item=self.work.thread()?.blocks.iter().find(|b|b.id as usize==key)?;
            let blocks::Content::Text{body}=&item.content else{return None};
            body
        }else if i==5{&self.work.thread()?.intro}
            else if i==6{&self.work.thread()?.details}
            else{&self.work.live[&id].messages.get(i.checked_sub(10)?)?.1};
        Some(link_parts(msg)?.2)
    }
    pub(super) fn thread_state(&self)->Value{
        let t=self.work.thread();
        let s=&self.story;
        json!({"revision":self.revision,"model":t,"feed":t.and_then(|t|t.feed.as_ref()).map(|f|s.player.state(f)),"rates":t.map(Thread::rates),"cursor":self.app_pointer(),
            "clock_ms":self.clock,"projection_ms":s.drag.map(|_|self.clock%3000),
            "blocks":s.blocks.state(&self.work,self.clock),"preview":s.preview,"section":s.section,"sheet_bounds":s.sheet_bounds.get().map(rect_json),
            "drag":s.drag,"target":s.target,"scroll":s.scroll,"max_scroll":s.max.get(),"reader":s.reader,"playing":s.playing,"time_ms":s.playhead(self.clock),"video_duration_ms":s.video_length,
            "child":s.child.map(|w|w.0),"main":s.main.map(|w|w.0),"detached":s.detached,
            "child_controls":s.child_input.hits.iter().map(|(a,r)|json!({"id":a.id(self),"rect":rect_json(*r)})).collect::<Vec<_>>(),
            "targets":s.regions.borrow().iter().rev().enumerate().map(|(i,(p,r))|json!({"place":p,"rect":rect_json(*r),"shortcut":i<4&&t.is_some_and(|t|t.blocks.is_empty())})).collect::<Vec<_>>()})
    }
    fn move_thread(&mut self,place:Place){
        let old=self.work.doc.clone();
        let Some(t)=self.work.doc.canvas.as_mut().and_then(|c|c.thread.as_mut())else{return};
        t.place=place;
        let id=match place{Place::Side=>t.side,Place::Dock=>t.widget,_=>t.chat};
        self.story.materials=place==Place::Side;
        self.story.scroll=0.;
        self.story.detached=place==Place::Window&&cfg!(not(target_arch="wasm32"))&&self.mount.is_none();
        if let Some(c)=self.work.doc.canvas.as_mut(){
            if let Some(Tile::Split{mode,..})=c.root.as_mut(){*mode=Mode::Pinned;}
        }
        self.work.select(id);self.work.remember(old);
    }
    pub(super) fn story_action(&mut self,op:Act){
        if let Act::Layout(id,action)=op{self.layout_action(id,action);return}
        if let Act::Data(id,detail,action)=op{self.data_action(id,detail,action);return}
        if let Act::Block(id,action)=op{self.block_action(id,action);return}
        use Act::*;
        let s=&mut self.story;
        let open=s.menu;
        if s.web&&!matches!(op,Act::Browse){
            s.web=false;Self::site(None,None);
        }
        s.menu=false;
        match op{
            Return=>{self.move_thread(Place::Text);return}
            Target(place)=>{self.move_thread(place);return}
            _=>{}
        }
        let Some(t)=self.work.doc.canvas.as_mut().and_then(|c|c.thread.as_mut())else{return};
        match op{
            Playback|Previous|Next|Timeline|Info=>if let Some(feed)=&t.feed{
                s.player.change(feed,op,self.clock,self.work.pointer);
            },
            Period=>t.period=(t.period+1)%3,Metric=>t.metric^=1,Row(i)=>t.row=i,
            Browse=>s.web=true,
            Reader(i)=>{s.reader=Some(i);s.materials=true;},
            Preview|Fit=>{s.preview=true;s.section=None;},
            Section(i)=>{s.preview=true;s.section=Some(i);},
            Close|Dismiss=>{s.reader=None;s.materials=false;s.menu=false;s.preview=false;s.section=None;},
            Insert=>s.menu=!open,Panel=>{
                s.materials=!s.materials;s.reader=None;
                if !t.mobile&&self.work.viewport.get().width>=700.{
                    if let Some(Tile::Split{mode,..})=self.work.doc.canvas.as_mut().and_then(|c|c.root.as_mut()){
                        *mode=if *mode==Mode::Collapsed{Mode::Pinned}else{Mode::Collapsed};
                        s.materials=*mode==Mode::Pinned;
                    }
                }
            },
            Clip=>{t.clip=!t.clip;Self::discard_video();s.video_length=None;s.playing=false;s.elapsed=0;s.scroll=if t.clip{110.}else{0.};}
            Link=>{s.local_link=Some("Сводка по сериям".to_owned());s.scroll=s.max.get();}
            Slot=>{t.slot^=1;s.scroll=0.;}
            Video=>{t.clip=true;s.reader=None;s.materials=false;s.scroll=120.;}
            File=>self.request_video(),
            Play=>{
                s.elapsed=s.playhead(self.clock);s.start=self.clock;s.playing=!s.playing;
                Self::sync_video(s.playing,None);
            }

            Up=>s.scroll=(s.scroll-110.).max(0.),
            Down=>s.scroll=(s.scroll+110.).min(s.max.get()),
            Wide=>s.wide=!s.wide,
            _=>{}
        }
    }
    pub(super) fn story_drag(&mut self,act:Act,r:Rect,ev:Drag){
        use blocks::Op;
        self.story.previous_click=None;
        let act=match act{
            Act::Data(id,detail,data::Command::Cell(_)|data::Command::Row(_))=>{
                if self.story.blocks.full.is_some(){return}
                Act::Block(id,if detail{Op::Shift}else{Op::Lift})
            }
            Act::Block(id,Op::Body)|Act::Layout(id,layout::Action::ChipGrip)=>Act::Block(id,Op::Lift),
            Act::Block(id,Op::Companion)=>Act::Block(id,Op::Shift),
            _=>act,
        };
        let start=matches!(ev,Drag::Start{..});
        let (p,end)=match ev{
            Drag::Start{origin,..}=>{self.story.origin=None;(origin,false)}
            Drag::Move{pos,..}=>(pos,false),
            Drag::End{pos,..}=>(if self.story.touch{pos}else{self.work.pointer.unwrap_or(pos)},true),
        };
        if let Act::Block(id,op @ (blocks::Op::Guest|blocks::Op::Element(_)|blocks::Op::Detail))=act{
            let detail=op==blocks::Op::Detail;
            if let Drag::Start{origin,..}=ev{
                self.story.blocks.web_focus=Some(id);
                self.story.blocks.guest_pointer(id,origin,"down",json!(true),detail);
            }
            self.story.blocks.guest_pointer(id,p,if end{"up"}else{"move"},json!(!end),detail);
            if end{self.block_click=true;self.record(A::Work(W::Story(act)));}
            return
        }
        if let Act::Layout(id,layout::Action::Move)=act{
            if let Some(c)=self.story.blocks.controls.get_mut(&id){c.layout.slide(p,start,end);}
            if end{self.block_click=true;self.record(A::Work(W::Story(act)));}
            return
        }
        if let Act::Data(id,detail,cmd)=act{
            self.data_drag(id,detail,cmd,p.0,start,end);
            if end{self.block_click=true;self.record(A::Work(W::Story(act)));}
            return
        }
        if let Act::Block(id,op @ (blocks::Op::Scrub|blocks::Op::Trace))=act{
            self.block_seek(id,p.0,op==blocks::Op::Trace);
            if end{self.block_click=true;self.record(A::Work(W::Story(act)));}
            return
        }
        if let Act::Block(id,op @ (blocks::Op::Lift|blocks::Op::Shift))=act{
            let s=&mut self.story;
            if s.blocks.cancelled_lift{return}
            let v=self.work.viewport.get();
            let floating=op==blocks::Op::Shift&&s.blocks.at(Place::Window);
            if matches!(ev,Drag::Start{..}){
                s.origin=Some((p.0-r.x,p.1-r.y));
            }
            s.blocks.lifting=Some(id);
            s.drag=Some(p);
            let over=s.region(p);
            let target=if !pointer::inside(v,p){Some(Place::Window)}
                else if floating&&over==Some(Place::Text)&&!s.blocks.boxes.borrow().get(&id).is_some_and(|r|pointer::inside(*r,p)){
                    Some(Place::Window)
                }else{over};
            s.target=target;
            if end{
                if target==Some(Place::Window){
                    let (dx,dy)=s.origin.unwrap_or((30.,14.));
                    s.offset=Some((p.0-v.x-dx.min(300.)-15.,p.1-v.y-dy-7.));
                }
                s.drag=None;s.target=None;s.blocks.lifting=None;
                if let Some(place)=target{self.locate_block(id,place);}
                self.block_click=true;self.record(A::Work(W::Story(act)));
            }
            return
        }
        let s=&mut self.story;
        match act{
            Act::Grip=>{
                s.drag=Some(p);s.target=s.region(p);
                if end{
                    let place=s.target.take();
                    s.drag=None;
                    if let Some(place)=place{self.move_thread(place);}
                }
            }
            Act::Move=>{
                if let Some(a)=s.floating.get(){
                    let &(dx,dy)=&*s.origin.get_or_insert((p.0-a.x,p.1-a.y));
                    s.offset=Some((p.0-dx,p.1-dy));
                }
            }
            Act::Timeline=>if let Some(feed)=self.work.thread().and_then(|t|t.feed.as_ref()){
                s.player.seek(feed,p.0);
            },
            Act::Scroll=>s.scroll=s.max.get()*((p.1-r.y)/r.height).clamp(0.,1.),
            Act::Seek=>{
                let last=s.video_length.unwrap_or(12000).saturating_sub(1);
                s.elapsed=(last as f64*((p.0-r.x)/r.width).clamp(0.,1.)) as u64;
                s.start=self.clock;
                Self::sync_video(s.playing,Some(s.elapsed));
            }
            _=>{}
        }
        if end{self.block_click=true;self.record(A::Work(W::Story(act)));}
    }
}

// Preserve the prose on either side of the first web link in each message.
fn link_parts(msg:&str)->Option<(&str,&str,&str,&str)>{
    let start=msg.find("https://")?;
    let rest=&msg[start..];
    let len=rest.find(|c:char|c.is_whitespace()||matches!(c,')'|'>'|'"'|'<')).unwrap_or(rest.len());
    let url=rest[..len].trim_end_matches(['.',',','!']);
    if url.len()<=8{return None}
    let before=&msg[..start];
    let after=&rest[url.len()..];
    if let Some((lead,label))=before.strip_suffix("](").and_then(|b|b.rsplit_once('[')){
        if let Some(tail)=after.strip_prefix(')'){return Some((lead,label,url,tail))}
    }
    Some((before,url,url,after))
}

// The same recipe works through bs/work/canvas. The side and dock slots are real
// split-tree children. The dock leaf contributes no geometry while the chart is inline.
pub(super) fn sample(w:&mut Workshop,key:&str){
    let mut c=Canvas::default();c.shell=false;
    for bar in &mut c.bars{bar.visibility=Visibility::Hidden;}
    let attachment=match key{"thread-report"=>Some(Attachment::Report),"thread-board"=>Some(Attachment::Board),_=>None};
    let live=matches!(key,"thread-ade"|"thread-trace"|"thread-layout"|"thread-feed"|"thread"|"thread-phone"|"thread-sheet")||attachment.is_some();
    let mobile=matches!(key,"thread-phone"|"thread-sheet");
    let mut doc=Document{name:if live{"Разговор"}else{"Монтаж"}.into(),menu:false,dock:false,..Document::default()};
    let items=if live{[(1,8,"Чат"),(2,5,"Материалы"),(3,1,"Диаграмма")]}
        else{[(1,11,"Каналы"),(2,8,"Переписка"),(3,5,"Заметки")]};
    for (id,kind,name) in items{
        doc.panels.push(Panel{id,kind,name:name.into(),source:(!live&&id==2).then_some(1),
            pinned:false,text:if !live&&id==3{"Согласовать титры и обложку.".into()}else{String::new()},level:30,zone:0});
    }
    let leaf=|id|Tile::Group{tabs:vec![id],active:id};
    let line=key!="flush";
    c.frame.radius=0;c.frame.border=0;
    c.seam=Seam{gap:u8::from(line),width:u8::from(line),hit:12,color:if live{"#35363a"}else{"#bbc1ca"}.into(),fold_on_drag:true,..Seam::default()};
    let split=|axis,pct,a,b,side|Tile::Split{axis,percent:pct,first:Box::new(a),second:Box::new(b),side,mode:Mode::Pinned,seam:c.seam.clone()};
    if live{
        c.root=Some(split(Axis::X,71,split(Axis::Y,58,leaf(1),leaf(3),None),leaf(2),Some(Side::Second)));
        c.frame.header=Header::None;
        let mut t=Thread{mobile,sheet:key=="thread-sheet",attachment,..Thread::default()};
        if let Some(kind)=attachment{
            let report=kind==Attachment::Report;
            t.heading=if report{"Как работает передача"}else{"Как устроена модель"}.into();
            t.title=if report{"Как передаётся движение?"}else{"Шесть этапов сборки"}.into();
            t.intro=if report{"Это результаты виртуального опыта. На чертеже видно, где детали пересекаются и почему меняется ход рычага."}
                else{"**Собрал модель с подвижными крыльями.** Сравнил положение деталей на схеме и в собранном механизме."}.into();
            t.details=if report{"- **Профиль.** Отмечены две области контакта на соседних зубьях.\n- **Зазор.** Чем дальше друг от друга оси, тем слабее контакт.\n- **Импульс.** Первый привод передаёт движение второму.\n- **Рычаг.** После размыкания тяги угол не меняется."}
                else{"- Отдельные детали корпуса и подвижное крыло.\n- Два ракурса на каждой стадии сборки.\n- Порядок соединения узлов на общей оси.\n- Готовый механизм с опорами и колёсами."}.into();
            t.labels=["Профиль зубьев","Область контакта","Импульс на ведущей оси","Угол поворота рычага"].map(String::from);
            doc.name=t.heading.clone();
            c.background="#191819".into();
        }
        if key=="thread-feed"{
            t.feed=Some(feed::demo());
            t.heading="Три этапа обработки".into();
            t.title="Очередь задач · запись событий".into();
            t.source="Ввод → обработка → выдача · по шагам".into();
            t.intro="Передал запись между двумя обработчиками и сохранил результат каждого шага.".into();
            t.details="Состояние можно проверить на любом шаге. Перемотка сохраняет исходные данные.".into();
            doc.name="Ход обработки".into();
        }
        if matches!(key,"thread-ade"|"thread-trace"|"thread-layout"){
            if key!="thread-ade"{
                t.auto_side=true;
                doc.name="Временная диаграмма".into();
                t.heading="Разбор выполнения".into();
                t.blocks=data::sample();
                if key=="thread-layout"{
                    doc.name="Атлас панелей".into();
                    t.heading="Параллельное управление".into();
                    t.blocks=layout::sample(t.blocks);
                }
            }else{
                doc.name="Профиль маршрута".into();
                t.heading="Маршрут через перевал".into();
                t.blocks=blocks::sample();
            }
            if let Some(Tile::Split{percent,seam,first,..})=&mut c.root{
                *percent=78;seam.color="#303032".into();
                if let Tile::Split{percent,..}=first.as_mut(){*percent=69;}
            }
        }
        c.thread=Some(t);
        c.background="#19191b".into();
    }else{
        c.root=Some(split(Axis::X,22,leaf(1),split(Axis::X,68,leaf(2),leaf(3),Some(Side::Second)),Some(Side::First)));
        c.frame.header=if line{Header::Always}else{Header::Hover};
        c.bars[0].visibility=Visibility::Pinned;c.bars[0].height=30;
    }
    doc.canvas=Some(c);w.doc=doc;w.edit=false;w.focus=if live{1}else{2};w.reconcile();
}
