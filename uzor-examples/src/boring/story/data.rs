//! Inline data figures. Only the data travels in ADE. Local and expanded views
//! share one selection, query and normalized time interval per block ID.
use super::*;
use blocks::{Block,Content,Flow};

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Span {
    pub name:String,
    pub lane:usize,
    pub start_ms:u32,
    pub duration_ms:u32,
    #[serde(default)] pub alert:bool,
}
impl Span {
    pub fn end(&self)->u32{self.start_ms.saturating_add(self.duration_ms)}
}
// Colours encode categories, not tracks. Two spans with the same category
// may overlap. Pack by interval so no short span disappears behind a longer one.
pub(in crate::boring) fn tracks(spans:&[Span])->(Vec<usize>,usize){
    let mut order=(0..spans.len()).collect::<Vec<_>>();
    order.sort_by_key(|&i|(spans[i].start_ms,i));
    let mut ends=Vec::new();
    let mut indices=vec![0;spans.len()];
    for i in order{
        let line=ends.iter().position(|&end|end<=spans[i].start_ms).unwrap_or(ends.len());
        if line==ends.len(){ends.push(0);}
        ends[line]=spans[i].end();
        indices[i]=line;
    }
    (indices,ends.len())
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Series {
    pub name:String,
    pub values:Vec<u32>,
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub(crate) enum Display { Bars, Heatmap }

fn label(s:&str)->bool{!s.trim().is_empty()&&s.len()<=150&&!s.chars().any(char::is_control)}
pub(super) fn valid(content:&Content)->bool{
    match content{
        Content::Trace{subtitle,lanes,spans,..}=>label(subtitle)&&(1..=4).contains(&lanes.len())
            &&lanes.iter().all(|l|label(l))&&(1..=24).contains(&spans.len())
            &&spans.iter().all(|s|label(&s.name)&&s.lane<lanes.len()&&s.duration_ms>0
                &&s.start_ms.checked_add(s.duration_ms).is_some()),
        Content::Series{display,unit,rows,columns,..}=>label(unit)&&(1..=12).contains(&rows.len())
            &&rows.iter().all(|l|label(l))&&(1..=if *display==Display::Bars{2}else{8}).contains(&columns.len())
            &&columns.iter().all(|c|label(&c.name)&&c.values.len()==rows.len()),
        _=>false,
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Command {
    Search, Clear, Alerts, Out, In, Reset, Fold, Range, Left, Right, Row(usize), Cell(usize),
}
impl Command{
    pub fn path(self)->String{
        match self{
            Self::Row(i)=>format!("row/{i}"),
            Self::Cell(i)=>format!("cell/{i}"),
            _=>format!("{self:?}").to_lowercase(),
        }
    }
    pub fn label(self)->&'static str{
        match self{
            Self::Search=>"Поиск по событиям",Self::Clear=>"Очистить поиск",Self::Alerts=>"Только предупреждения",
            Self::Out=>"Отдалить",Self::In=>"Приблизить",Self::Reset=>"Весь интервал",Self::Fold=>"Свернуть или развернуть",
            Self::Range=>"Выделить или сдвинуть интервал",Self::Left=>"Начало интервала",Self::Right=>"Конец интервала",
            Self::Row(_)=>"Выбрать событие",Self::Cell(_)=>"Выбрать значение",
        }
    }
}

pub(super) struct RangeDrag{
    start:f64,
    window:[f64;2],
    area:Rect,
}
pub(super) struct State{
    pub window:[f64;2],
    pub folded:bool,
    pub alerts:bool,
    pub query:String,
    drag:Option<RangeDrag>,
}
impl Default for State{
    fn default()->Self{Self{window:[0.,1.],folded:false,alerts:false,query:String::new(),drag:None}}
}
const MIN_WIDTH:f64=0.01;
impl State{
    pub fn visible(&self,span:&Span)->bool{
        (!self.alerts||span.alert)&&span.name.to_lowercase().contains(&self.query.to_lowercase())
    }
    pub fn snapshot(&self,spans:&[Span],focus:Option<bool>)->Value{
        let end=spans.iter().map(Span::end).max().unwrap_or_default() as f64;
        json!({"range_ms":self.window.map(|n|(n*end).round() as u32),
            "folded":self.folded,"alerts":self.alerts,"query":self.query,
            "focus":focus.map(|detail|if detail{"detail"}else{"inline"}),
            "visible":spans.iter().enumerate().filter(|(i,s)|*i==0||(!self.folded&&self.visible(s)))
                .map(|(i,_)|i).collect::<Vec<_>>()})
    }
    fn zoom(&mut self,ratio:f64,pivot:f64){
        let [a,b]=self.window;
        let width=((b-a)*ratio).clamp(MIN_WIDTH,1.);
        let left=(a+(b-a-width)*pivot).clamp(0.,1.-width);
        self.window=[left,left+width];
    }
    fn slide(&mut self,cmd:Command,x:f64){
        let Some(drag)=&self.drag else{return};
        let u=((x-drag.area.x)/drag.area.width).clamp(0.,1.);
        let [a,b]=drag.window;
        let delta=u-drag.start;
        self.window=match cmd{
            Command::Left=>[(a+delta).clamp(0.,(b-MIN_WIDTH).max(0.)),b],
            Command::Right=>[a,(b+delta).clamp((a+MIN_WIDTH).min(1.),1.)],
            Command::Range if [a,b]==[0.,1.]||!(a..=b).contains(&drag.start)=>{
                if delta.abs()<MIN_WIDTH{return}
                [drag.start.min(u),drag.start.max(u)]
            }
            Command::Range=>{
                let x=(a+delta).clamp(0.,(1.-(b-a)).max(0.));
                [x,x+(b-a)]
            }
            _=>return,
        };
    }
}

impl Boring{
    pub(super) fn data_action(&mut self,id:u16,detail:bool,cmd:Command){
        use Command::*;
        let rt=&mut self.story.blocks;
        let Some(control)=rt.controls.get_mut(&id)else{return};
        let state=&mut control.data;
        match cmd{
            Search=>rt.search=Some((id,detail)),
            Clear=>{state.query.clear();rt.search=Some((id,detail));}
            Fold=>state.folded=!state.folded,
            Alerts=>{state.alerts=!state.alerts;state.folded=false;}
            In=>state.zoom(0.5,0.5),
            Out=>state.zoom(2.,0.5),
            Reset=>state.window=[0.,1.],
            Row(index)|Cell(index)=>control.selected=(control.selected!=Some(index)).then_some(index),
            _=>{}
        }
    }
    pub(in crate::boring) fn data_key(&mut self,key:&KeyInput)->bool{
        let rt=&mut self.story.blocks;
        let Some((id,_))=rt.search else{return false};
        let Some(control)=rt.controls.get_mut(&id)else{rt.search=None;return false};
        let state=&mut control.data;
        match key.code{
            KeyCode::Enter|KeyCode::Escape=>rt.search=None,
            KeyCode::Backspace=>{state.query.pop();}
            _=>if let Some(t)=&key.text{
                state.query.extend(t.chars().filter(|c|!c.is_control()).take(48-state.query.chars().count()));
                state.folded=false;
            }else{return false},
        }
        true
    }
    pub(super) fn data_drag(&mut self,id:u16,detail:bool,cmd:Command,x:f64,start:bool,end:bool){
        let rt=&mut self.story.blocks;
        rt.search=None;
        let Some(control)=rt.controls.get_mut(&id)else{return};
        let state=&mut control.data;
        if start{
            let area=if detail{rt.detail_track.get()}else{rt.tracks.borrow().get(&id).copied()};
            let Some(area)=area.filter(|a|a.width>0.)else{return};
            state.drag=Some(RangeDrag{area,window:state.window,start:((x-area.x)/area.width).clamp(0.,1.)});
        }
        state.slide(cmd,x);
        if end{state.drag=None;}
    }
    pub(super) fn data_wheel(&mut self,dy:f64,pointer:Option<(f64,f64)>)->bool{
        if self.story.touch||self.down{return false}
        let Some(p)=pointer else{return false};
        let Some(A::Work(W::Story(Act::Data(id,detail,Command::Range|Command::Left|Command::Right))))=self.over(p)else{return false};
        let rt=&mut self.story.blocks;
        let track=if detail{rt.detail_track.get()}else{rt.tracks.borrow().get(&id).copied()};
        let Some(r)=track.filter(|r|r.width>0.)else{return false};
        let Some(c)=rt.controls.get_mut(&id)else{return false};
        let before=c.data.window;
        c.data.zoom(if dy>0.{0.8}else{1.25},((p.0-r.x)/r.width).clamp(0.,1.));
        before!=c.data.window
    }
}

pub(in crate::boring) fn sample()->Vec<Block>{
    let text=|id,body:&str|Block{id,flow:Flow::Full,content:Content::Text{body:body.into()}};
    let span=|name:&str,lane,start_ms,duration_ms,alert|Span{name:name.into(),lane,start_ms,duration_ms,alert};
    let series=|name:&str,values|Series{name:name.into(),values};
    let names=|items:&[&str]|items.iter().map(|s|s.to_string()).collect::<Vec<_>>();
    vec![
        text(1,"**Параллельное управление**\nПока A ждал разрешения, задача D вернула результат. Он стал новым входом для C. Первую версию C отбросили, а B отменили."),
        Block{id:2,flow:Flow::Full,content:Content::Trace{
            title:"Четыре задачи одного агента".into(),subtitle:"Учебная запись от запуска до сбора результатов".into(),
            lanes:names(&["Управление","Результат","Отмена","Замена"]),
            spans:vec![
                span("Сбор результатов",0,0,11100,false),
                span("A · ожидание разрешения",1,0,11100,false),
                span("B · отмена",2,0,4150,true),
                span("C₁ · ответ отброшен",3,0,6880,true),
                span("D · новый вход для C",1,0,205,false),
                span("C₂ · новый результат",1,6880,151,false),
            ]}},
        Block{id:3,flow:Flow::Right,content:Content::Series{
            title:"Время до ответа".into(),unit:"мс".into(),display:Display::Bars,
            rows:names(&["Поиск","Сверка","Разбор","Запись"]),
            columns:vec![series("По очереди",vec![440,730,510,260]),series("Параллельно",vec![260,340,380,215])]}},
        text(4,"**Где выиграли время**"),
        text(5,"На сверке разница самая заметная. Два независимых запроса можно запустить вместе."),
        text(6,"На записи выигрыш меньше. Чтобы сохранить результат, приходится дождаться обоих ответов. Выбери пару полос и посмотри на разницу под графиком. Если запустить сверку и разбор вместе, последний ответ придёт через **380 мс**. Даже мгновенная сверка уже не ускорит запись, пока разбор занимает эти 380 мс."),
        Block{id:7,flow:Flow::Left,content:Content::Series{
            title:"Загрузка за смену".into(),unit:"%".into(),display:Display::Heatmap,
            rows:names(&["Поиск","Сверка","Разбор","Запись"]),
            columns:vec![series("09",vec![72,12,25,11]),series("10",vec![95,37,29,46]),
                series("11",vec![84,50,45,20]),series("12",vec![32,81,76,15]),
                series("13",vec![20,94,83,39]),series("14",vec![12,35,18,65])]}},
        text(8,"**Когда очередь меняется**"),
        text(9,"Утром чаще занят поиск. К полудню основная нагрузка переходит на сверку и разбор."),
        text(10,"Выбери ячейку, чтобы узнать загрузку за час. Например, в 13 часов сверка загружена на **94%**, а поиск только на **20%**. Утром, в 10 часов, почти весь ресурс занят поиском. Если оба процесса используют общую очередь, в середине дня можно отдать часть её ресурсов сверке. Все значения в примере условные."),
    ]
}
