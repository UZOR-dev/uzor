//! Inline studies use a single live owner. The editor exposes its projections
//! as ordinary panels. The reader folds the projections back into the content.
use super::*;
use std::cell::Cell;
use workshop::Id;

mod paint;
mod ledger;
mod timeline;
mod recipe;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Op{
    Trend(usize), Annotation, Weight(usize), Plot, Pin, Unpin, Expand,
    Close, Backdrop(usize), Resize(bool), Previous, Next, Less, More, Decrease, Increase, Reset,
    Section(usize), Jump(usize), Month(bool), Ingredient(usize),
    Timer, Interval, Filter, Period(usize), Select(usize), Totals, Note,
}
use Op::*;

impl Op{
    pub fn path(self)->String{
        match self{
            Trend(i)=>format!("trend/{i}"), Weight(i)=>format!("weight/{i}"),
            Ingredient(i)=>format!("ingredient/{i}"),
            Backdrop(i)=>format!("backdrop/{i}"), Section(i)=>format!("section/{i}"),
            Jump(i)=>format!("jump/{i}"), Month(up)=>if up{"month/next"}else{"month/previous"}.into(),
            Period(i)=>format!("period/{i}"),Select(i)=>format!("select/{i}"),
            _=>match self{
                Annotation=>"annotation",Plot=>"plot",Pin=>"pin",
                Unpin=>"unpin",Expand=>"expand",Close=>"close",
                Resize(_)=>"resize",Previous=>"previous",Next=>"next",
                Decrease=>"decrease",Increase=>"increase",Less=>"less",More=>"more",Reset=>"reset",Timer=>"timer",
                Interval=>"interval",Filter=>"filter",Totals=>"totals",Note=>"note",
                _=>unreachable!()
            }.into()
        }
    }
    pub fn label(self)->&'static str{
        match self{
            Trend(_)=>"Выбрать месяц или закрепить график",Weight(_)=>"Выбрать величину или закрепить расчёт",
            Annotation=>"Закрепить событие",Expand=>"Увеличить",Plot=>"Выбрать на графике",
            Pin=>"Закрепить",Unpin=>"Открепить",Close|Backdrop(_)=>"Закрыть",
            Ingredient(_)=>"Выбрать ингредиент",Month(_)=>"Сменить месяц",Jump(_)=>"Перейти к моменту",Section(_)=>"Выбрать раздел",
            Resize(_)=>"Размер панели",Previous=>"Назад",Next=>"Дальше",
            Decrease|Less=>"Уменьшить",Increase|More=>"Увеличить",Reset=>"Сбросить",Timer=>"Запуск и пауза",
            Interval=>"Ширина интервала",Filter=>"Фильтры",Period(_)=>"Месяц",
            Select(_)=>"Выбрать строку",Totals=>"Только итоги",Note=>"Отметить событие",
        }
    }
    fn origin(self)->bool{matches!(self,Trend(_)|Weight(_)|Annotation)}
    pub fn drag(self)->bool{self.origin()||matches!(self,Resize(_)|Plot)}
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Kind{Ledger,Timeline,Recipe}
use Kind::*;

#[derive(Clone,Copy,Default)]
struct Geometry{
    area:Rect, scale:f64, bottom:bool, extent:f64,
}
impl Geometry{
    fn drop(self)->Rect{
        let r=self.area;
        if self.bottom{Rect::new(r.x,r.bottom()-r.height*0.23,r.width,r.height*0.23)}
        else{Rect::new(r.right()-r.width*0.21,r.y,r.width*0.21,r.height)}
    }
}

pub(crate) struct Model{
    geo:Cell<Geometry>, ghost:Option<(Op,(f64,f64))>, last:Option<(A,usize,usize)>,
    pub(super) pinned:bool, full:bool, extent:[f64;2],
    row:usize, period:usize, filters:bool, totals:bool,
    minute:usize, interval:usize, marks:u64,
    ingredient:usize, pub(super) cups:usize, remaining:u64, since:Option<u64>,
}
impl Default for Model{
    fn default()->Self{
        Self{geo:Cell::default(),ghost:None,last:None,pinned:false,full:false,extent:[0.;2],
            row:0,period:3,filters:true,totals:false,minute:16,interval:7,marks:0,
            ingredient:1,cups:2,remaining:120000,since:None}
    }
}
impl Model{
    fn left(&self,now:u64)->u64{self.remaining.saturating_sub(self.since.map_or(0,|t|now.saturating_sub(t)))}
    fn ready(&self)->bool{self.ghost.is_some_and(|(_,p)|pointer::inside(self.geo.get().drop(),p))}
    fn change(&mut self,kind:Kind,op:Op,now:u64){
        match op{
            Trend(i)=>self.row=i,
            Period(i)=>self.period=i,
            Select(i)=>match kind{Ledger=>self.row=i,Timeline=>self.minute=i,Recipe=>self.ingredient=i},
            Annotation|Resize(_)|Plot=>{},
            Section(i)=>self.row=i,
            Month(up)=>self.period=(self.period+if up{1}else{5})%6,
            Jump(i)=>if kind==Timeline{self.minute=i}else{self.period=i},
            Weight(i)|Ingredient(i)=>self.ingredient=i,
            Expand=>self.full=true,
            Backdrop(_)|Close=>self.full=false,
            Pin=>{self.pinned=true;self.full=false;}
            Unpin=>self.pinned=false,
            Filter=>self.filters=!self.filters,
            Totals=>{self.totals=!self.totals;if self.totals{self.row=ledger::parent(self.row);}}
            Interval=>self.interval=match self.interval{7=>3,3=>12,_=>7},
            Note=>self.marks^=1<<self.minute,
            Timer=>{
                self.remaining=self.left(now);
                if self.since.take().is_none(){
                    if self.remaining==0{self.remaining=120000;}
                    self.since=Some(now);
                }
            }
            Reset=>match kind{
                Ledger=>{self.row=0;self.period=3;self.totals=false;}
                Timeline=>{self.minute=16;self.interval=7;}
                Recipe=>{self.cups=2;self.since=None;self.remaining=120000;}
            },
            Previous|Next|Less|More|Decrease|Increase=>{
                let up=matches!(op,Next|More|Increase);
                let shift=|v:usize,n:usize|if up{(v+1)%n}else{(v+n-1)%n};
                match kind{
                    Ledger=>if matches!(op,Previous|Next){self.period=shift(self.period,6);}
                        else{loop{self.row=shift(self.row,ledger::COUNT);if !self.totals||ledger::parent(self.row)==self.row{break}}}
                    Timeline=>self.minute=shift(self.minute,timeline::N+1),
                    Recipe=>if matches!(op,Previous|Next){self.ingredient=shift(self.ingredient,recipe::BASE.len());}
                        else if up{self.cups=(self.cups+1).min(12);}else{self.cups=self.cups.saturating_sub(1).max(1);}
                }
            }
        }
    }
}

impl Workshop{
    fn study_model(&self)->Option<(Kind,Id)>{
        let case=&atlas::CASES[self.doc.case?];
        let k=match case.key{"mini"=>Ledger,"events"=>Timeline,"inline-value"=>Recipe,_=>return None};
        let first=self.doc.panels.first()?;
        (self.doc.canvas.is_none()&&first.kind==atlas::kind(case.panes[0])?&&self.live.contains_key(&first.id)).then_some((k,first.id))
    }
    pub(super) fn in_place(&self)->Option<&Model>{
        let (_,id)=self.study_model()?;
        Some(&self.live[&id].in_place)
    }
    fn model_mut_inline(&mut self)->Option<&mut Model>{
        let (_,id)=self.study_model()?;
        Some(&mut self.live.get_mut(&id)?.in_place)
    }
    // A changed layout is authoritative. Never cover additional panels,
    // a user's surfaces or overrides with a stock composed view.
    pub(super) fn folded_study(&self)->bool{
        self.study_model().is_some()&&self.stock_study()
    }
    pub(super) fn stock_study(&self)->bool{
        if self.doc.case.is_none()||self.edit||self.doc.canvas.is_some(){return false}
        let doc=&self.doc;
        let c=&atlas::CASES[doc.case.unwrap()];
        let shape=c.panes.iter().enumerate().filter_map(|(z,k)|atlas::kind(*k).map(|k|(z,k)));
        doc.panels.iter().map(|p|(p.zone,p.kind)).eq(shape)
            &&doc.panels.iter().all(|p|p.pinned&&p.level==30&&p.text.is_empty())
            &&doc.panels.iter().skip(1).all(|p|p.source==Some(doc.panels[0].id))
            &&doc.layout==0&&doc.plane==0&&doc.style==c.style&&doc.sizes==[25,30,31]&&!doc.dock
            &&doc.menu&&doc.seams==[None;3]&&doc.chrome.is_none()&&doc.surfaces.is_empty()&&doc.overrides.is_empty()&&self.hidden.is_empty()
            &&self.zoom.is_none()&&!self.folded_zones.iter().any(|v|*v)
    }
}

impl Boring{
    pub(super) fn inline_state(&self)->Value{
        let Some((kind,id))=self.work.study_model()else{return Value::Null};
        let s=&self.work.live[&id].in_place;
        let g=s.geo.get();
        let data=match kind{
            Ledger=>json!({"row":s.row,"period":s.period,"value":ledger::value(s.row,s.period),"totals":s.totals}),
            Timeline=>json!({"minute":s.minute,"interval":s.interval,"marked":s.marks&(1<<s.minute)!=0,"rate":timeline::rate(s.minute)}),
            Recipe=>json!({"ingredient":s.ingredient,"cups":s.cups,"grams":recipe::BASE.map(|v|v*s.cups),
                "remaining_ms":s.left(self.clock),"running":s.since.is_some()}),
        };
        let r=g.drop();
        json!({"owner":id,"study":atlas::CASES[self.work.doc.case.unwrap()].key,"data":data,
            "embedded":self.work.folded_study(),"pinned":s.pinned,"full":s.full,"ghost":s.ghost.is_some(),
            "over_drop":s.ready(),"edge":if g.bottom{"bottom"}else{"right"},"extent":g.extent,
            "drop":[r.x,r.y,r.width,r.height]})
    }
    pub(super) fn inline_layer(&self,op:Op)->&'static str{
        if matches!(op,Resize(_)){return "dock"}
        if let Some((kind,id))=self.work.study_model(){
            let s=&self.work.live[&id].in_place;
            if s.pinned&&self.work.folded_study()&&(matches!(op,Expand|Unpin|Plot|Increase|Decrease|Note|Interval|Previous|Next)
                ||kind==Recipe&&matches!(op,Select(_))){
                return if s.geo.get().bottom{"sheet"}else{"sidebar"}
            }
        }
        "inline"
    }
    pub(super) fn inline_full(&self)->bool{self.work.in_place().is_some_and(|s|s.full)}
    pub(super) fn inline_cancel(&mut self){
        if let Some(s)=self.work.model_mut_inline(){s.ghost=None;}
    }
    pub(super) fn inline_command(&mut self,op:Op){
        let Some((kind,id))=self.work.study_model()else{return};
        let op=if op==Pin&&!self.inline_full()&&(!self.work.folded_study()||self.work.in_place().is_some_and(|s|s.pinned)){Expand}else{op};
        let live=self.work.live.get_mut(&id).unwrap();
        live.in_place.change(kind,op,self.clock);
        if kind==Timeline{live.route=(live.in_place.minute*6/timeline::N).min(5);}
    }
    pub(super) fn inline_frame(&mut self,cx:&mut PanelCx<'_,PageSpec>,now:u64){
        let Some((kind,id))=self.work.study_model()else{return};
        let s=&mut self.work.live.get_mut(&id).unwrap().in_place;
        if s.since.is_some(){
            if s.left(now)==0{s.since=None;s.remaining=0;}else{cx.out.request_frame();}
        }
        if cx.view.clicks().is_empty(){return}
        if self.console||self.work.overlay!=Overlay::None||self.block_click||s.full{
            s.last=None;return
        }
        let a=self.hits.iter().rev().map(|(a,_)|*a).find(|a|cx.view.clicked(&uzor::WidgetId::from(a.id(self))));
        let state=self.work.model_mut_inline().unwrap();
        let previous=state.last;
        state.last=a.map(|key|(key,state.period,state.minute));
        let Some(a)=a else{return};
        if previous.map(|p|p.0)!=Some(a)||!(matches!(a,A::Work(W::Inline(op)) if op.origin()||op==Plot)
            ||kind==Timeline&&a==A::Work(W::Scrub(id))){return}
        let widget=uzor::WidgetId::from(a.id(self));
        if cx.view.click_count(&widget)!=2||cx.view.click_position(&widget).is_none(){return}
        // The first tap can scrub the miniature. Expanding it must not
        // overwrite an existing month or instant just to open the inspector.
        let s=self.work.model_mut_inline().unwrap();
        s.last=None;
        if let Some((_,period,minute))=previous{
            s.period=period;s.minute=minute;
        }
        self.block_click=true;
        self.inline_command(Expand);
        self.log(a,"bs/work/panel/inline/expand".into(),2,"double_click".into());
        cx.out.request_frame();
    }
    pub(super) fn inline_pick(&mut self,a:A,r:Rect,p:(f64,f64))->bool{
        let Some((k,id))=self.work.study_model()else{return false};
        let t=((p.0-r.x)/r.width).clamp(0.,1.);
        match a{
            A::Work(W::Scrub(i)) if i==id&&k==Timeline=>self.inline_command(Select((t*timeline::N as f64).round() as usize)),
            A::Work(W::Inline(op @ (Trend(_)|Plot)))=>{
                self.inline_command(op);
                if k==Ledger{self.inline_command(Period((t*5.).round() as usize));}
                if k==Timeline{self.inline_command(Select((t*timeline::N as f64).round() as usize));}
            }
            _=>return false,
        }
        true
    }
    pub(super) fn inline_drag(&mut self,op:Op,r:Rect,ev:Drag){
        let p=match ev{Drag::Start{pos,..}|Drag::Move{pos,..}|Drag::End{pos,..}=>pos};
        let end=matches!(ev,Drag::End{..});
        let a=A::Work(W::Inline(op));
        if op==Plot{self.inline_pick(a,r,p);}
        if let Some(s)=self.work.model_mut_inline(){
            let g=s.geo.get();
            if let Resize(bottom)=op{
                let size=if bottom{g.area.bottom()-p.1}else{g.area.right()-p.0};
                s.extent[usize::from(bottom)]=size/g.scale;
            }else if op.origin(){
                s.last=None;
                s.ghost=(!end).then_some((op,p));
                if end&&pointer::inside(g.drop(),p){
                    let already=s.pinned;
                    self.inline_command(op);
                    if !already{self.inline_command(Pin);}
                }else if end&&pointer::inside(r,p){self.inline_pick(a,r,p);}
            }
        }
        if end{self.block_click=true;self.record(a);}
    }
}
