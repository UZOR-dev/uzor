//! Working studies. Panels, floating inspectors and the child window borrow
//! one model by owner id. Placement never creates a second document.
use super::*;
use std::cell::Cell;
use workshop::Id;

mod paint;
mod layers;
mod mobile;
mod branches;
mod graph;
mod routes;
mod input;

pub(super) const SKINS:[&str;6]=["bare","tab","pill","graphite","pearl","signal"];
const FACES:[&str;6]=["Без шапки","Прямой чип","Капсула","Графит","Жемчуг","Сигнал"];

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Kind{Touch,Mind,Route,Execution}
use Kind::*;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Op{
    Menu,Sub(usize),Back,Block,Tray,Preview,Shade,Outside(usize),Skin(usize),Islands,Glass,
    Pin,Unpin,Enlarge,Expand,Pop,Return,Close,Move(usize),Resize(usize),Grip,
    Reset,Confirm,Cancel,More,Less,Tree,Choose(usize),Fold(usize),
    Node(usize),Scroll,Pan,Zoom(bool),Home,Undo,Redo,Add,Sprout,Color,Strong,Lock,Rename,
    Peer,Axis,Stroke,Tone(usize),Edge(usize),End(bool),Swap,Head,Insert,Shape(usize),
    Step,Toggle,Page(usize),Detail(usize),Track(usize),Bump(usize,bool),Formula,Unit,
}
use Op::*;
impl Op{
    pub fn path(self)->String{
        match self{
            Sub(n)=>format!("sub/{n}"),Outside(n)=>format!("outside/{n}"),
            Skin(n)=>format!("skin/{}",SKINS[n]),Move(n)=>format!("move/{n}"),
            Resize(n)=>format!("resize/{n}"),Choose(n)=>format!("choose/{n}"),
            Node(n)=>format!("node/{n}"),Fold(n)=>format!("fold/{n}"),
            Tone(n)=>format!("tone/{n}"),Shape(n)=>format!("shape/{n}"),Edge(n)=>format!("edge/{n}"),
            End(tail)=>if tail{"end/from"}else{"end/to"}.into(),
            Page(n)=>format!("page/{n}"),Detail(n)=>format!("detail/{n}"),
            Track(n)=>format!("track/{n}"),Bump(n,up)=>format!("bump/{n}/{}",if up{"up"}else{"down"}),
            Zoom(up)=>if up{"zoom/in"}else{"zoom/out"}.into(),
            _=>format!("{self:?}").to_lowercase(),
        }
    }
    pub fn label(self)->&'static str{
        match self{
            Preview=>"Переключить ширину макета",Menu=>"Меню",Sub(0)=>"Вид панели",Sub(_)=>"Заголовок",Back=>"Назад",
            Skin(n)=>FACES[n],Islands=>"Линия или острова",Glass=>"Прозрачность фона",
            Pin=>"Закрепить",Unpin=>"Открепить",Enlarge|Expand=>"Открыть подробно",Pop=>"В отдельное окно",
            Return=>"Вернуть",Block=>"Окно",Shade|Close|Outside(_)=>"Закрыть",Move(_)|Grip=>"Перетащить окно",
            Resize(_)=>"Изменить ширину",Reset=>"Сбросить",Confirm=>"Подтвердить",Cancel=>"Отменить",
            More|Bump(_,true)=>"Увеличить",Less|Bump(_,false)=>"Уменьшить",Tree=>"Дерево",
            Choose(_)=>"Выбрать в списке",Fold(_)=>"Свернуть или раскрыть ветвь",
            Node(_)=>"Выбрать или перенести",Tray=>"Монитор исполнения",Pan|Scroll=>"Прокрутить",Zoom(_)=>"Масштаб",
            Home=>"По размеру экрана",Undo=>"Отменить действие",Redo=>"Повторить действие",
            Sprout|Add=>"Добавить ветвь",Color=>"Выбрать цвет",Strong=>"Выделение",Lock=>"Закрепить или отпустить",
            Rename=>"Переименовать",Step=>"Шаг",Toggle=>"Включить узел",
            Page(_)=>"Перейти",Detail(_)=>"Расшифровка",Track(_)=>"Изменить значение",
            Peer=>"Добавить соседнюю ветвь",Axis=>"Повернуть карту",Stroke=>"Изменить изгиб",
            Edge(_)=>"Выбрать связь",End(true)=>"Перенести начало",End(false)=>"Перенести конец",
            Swap=>"Развернуть связь",Head=>"Изменить наконечник",Insert=>"Вставить фигуру в связь",
            Tone(_)=>"Задать цвет",Shape(0)=>"Прямоугольник",Shape(1)=>"Круг",Shape(_)=>"Ромб",
            Formula=>"Формула",Unit=>"Масштаб суммы",
        }
    }
    pub fn drag(self)->bool{matches!(self,Move(_)|Resize(_)|Grip|Node(_)|End(_)|Track(_)|Scroll|Pan)}
}

#[derive(Clone,Copy,Default)]
pub(super) struct Layout{
    area:Rect, scale:f64, popup:Rect, menu:Rect, tray:Rect, canvas:Rect, nodes:[Rect;12],
    lanes:[f64;2], scroll:f64, gap:f64,
}
impl Layout{
    fn drop(self)->Rect{
        let r=self.area;
        Rect::new(r.right()-r.width*0.19,r.y,r.width*0.19,r.height)
    }
    fn outside(self,p:(f64,f64))->bool{!pointer::inside(self.area.inset(6.),p)}
}
#[derive(Clone)]
struct Branch{
    parent:usize, name:String, tint:usize, strong:bool, locked:bool, folded:bool,
}
impl Branch{
    fn new(parent:usize,name:&str)->Self{Self{parent,name:name.into(),tint:0,strong:false,locked:false,folded:false}}
}
#[derive(Clone,Copy)]
struct Gesture{
    op:Op, at:(f64,f64), base:(f64,f64), origin:(f64,f64),
}
#[derive(Default)]
struct Calculation{
    inputs:[i32;3], pages:Vec<usize>, formula:bool, thousands:bool, scroll:f64,
}
#[derive(Clone)]
struct Map{
    items:Vec<Branch>, selected:usize, vertical:bool, stroke:usize,
}
impl Default for Map{
    fn default()->Self{Self{items:vec![Branch::new(0,"Новый выпуск"),Branch::new(0,"Сценарий")],selected:1,vertical:false,stroke:0}}
}
#[derive(Default)]
struct Branches{
    map:Map, past:Vec<Map>, future:Vec<Map>, edit:Option<String>,
}
#[derive(Default)]
struct Program{
    selected:usize, offset:[(f64,f64);6], values:[i32;6], disabled:[bool;6],
    folded:[bool;3], steps:usize, current:usize, signal:i32,
}
pub(super) struct State{
    kind:Kind, pub(super) layout:Cell<Layout>, drag:Option<Gesture>,
    pub(super) phone:bool, skin:usize, islands:bool, glass:bool, pin:bool, tree:bool, drawer:Option<usize>, widths:[f64;2],
    pub(super) window:bool, tray:bool, menu:usize, depth:usize, shifts:[(f64,f64);3],
    toast:Option<(&'static str,u64)>, zoom:f64, pan:(f64,f64),
    hint:Option<(Op,Rect,u64)>, picker:Option<Op>, routes:routes::Network,
    calc:Calculation, ideas:Branches, program:Program,
}
impl State{
    fn new(kind:Kind)->Self{
        Self{kind,layout:Cell::default(),drag:None,phone:kind==Touch,skin:if kind==Execution{5}else{0},islands:false,glass:false,
            pin:kind==Execution,tree:kind==Execution,drawer:None,widths:[0.,0.],
            window:false,tray:false,menu:0,depth:0,shifts:[(0.,0.);3],toast:None,
            zoom:1.,pan:(0.,0.),hint:None,picker:None,routes:routes::Network::default(),calc:Calculation::default(),ideas:Branches::default(),
            program:Program{values:[1,2,1,1,3,1],..Program::default()}}
    }
    fn title(&self)->&str{
        match self.kind{
            Touch=>"Денежная маржа",Mind=>&self.ideas.map.items[self.ideas.map.selected].name,
            Route=>self.routes.title(),Execution=>graph::NAMES[self.program.selected],
        }
    }
    pub(super) fn changed(&self)->bool{
        match self.kind{Touch=>self.calc.inputs!=[0;3],Mind=>self.ideas.map.items.len()>2,Route=>self.routes.inserted(),Execution=>self.program.steps>0}
    }
    fn data(&self)->Value{
        match self.kind{
            Touch=>self.calc.snapshot(),
            Mind=>self.ideas.snapshot(),
            Route=>self.routes.snapshot(),
            Execution=>self.program.snapshot(),
        }
    }
    fn inform(&mut self,msg:&'static str,now:u64){self.toast=Some((msg,now));}
    fn ghost(&self)->Option<Gesture>{self.drag.filter(|g|matches!(g.op,Node(_)|Grip)&&(self.kind!=Route||g.op==Grip||self.layout.get().outside(g.at)))}
    fn toast_at(&self,now:u64)->Option<(&'static str,u64)>{
        self.toast.map(|(t,start)|(t,now.saturating_sub(start))).filter(|(_,ms)|*ms<1850)
    }
}
impl Workshop{
    fn scene_id(&self)->Option<(Kind,Id)>{
        let c=&atlas::CASES[self.doc.case?];
        let k=match c.key{"touch"=>Touch,"mind"=>Mind,"reroute"=>Route,"execution"=>Execution,_=>return None};
        let p=self.doc.panels.first()?;
        (self.doc.canvas.is_none()&&p.kind==atlas::kind(c.panes[0])?&&self.live.contains_key(&p.id)).then_some((k,p.id))
    }
    pub(super) fn scene(&self)->Option<&State>{
        let (kind,id)=self.scene_id()?;
        let s=self.live[&id].scene.get_or_init(||Box::new(State::new(kind)));
        (s.kind==kind).then_some(s)
    }
    fn scene_mut(&mut self)->Option<&mut State>{
        let (kind,id)=self.scene_id()?;
        let cell=&mut self.live.get_mut(&id)?.scene;
        let s=cell.get_or_init(||Box::new(State::new(kind)));
        if s.kind!=kind{return None}
        cell.get_mut().map(Box::as_mut)
    }
}
fn coords(r:Rect)->[f64;4]{[r.x,r.y,r.width,r.height]}
impl Boring{
    pub(super) fn scene_state(&self)->Value{
        let Some(s)=self.work.scene()else{return Value::Null};
        let l=s.layout.get();
        let names=["menu","appearance","headers"];
        json!({"owner":self.work.doc.panels[0].id,"study":atlas::CASES[self.work.doc.case.unwrap()].key,
            "embedded":self.work.stock_study(),"portrait":s.phone&&self.browsing.is_some(),"data":s.data(),"title":s.title(),"skin":SKINS[s.skin],
            "drawer":s.drawer,"islands":s.islands,"glass":s.glass,"tree":s.tree,"pinned":s.pin,"window":s.window,
            "native":self.story.detached,"tray":s.tray,"modal":s.depth,"menu":names[..s.menu],"offsets":s.shifts,
            "picker":s.picker.map(Op::path),"toast":s.toast_at(self.clock).map(|p|p.0),"zoom":s.zoom,"pan":s.pan,
            "area":coords(l.area),"drop":coords(l.drop()),"widths":l.lanes,"gap":l.gap,
            "ghost":s.ghost().is_some(),"over_drop":s.ghost().is_some_and(|g|pointer::inside(l.drop(),g.at))})
    }
    pub(super) fn scene_layer(&self,op:Op)->&'static str{
        let Some(s)=self.work.scene()else{return "widget"};
        if self.story.in_child||op==Block{return "window"}
        if s.tray||op==Tray{return "tray"}
        if s.menu>0||s.picker.is_some(){return "menu"}
        if s.depth>0{return "modal"}
        match op{
            Return|Move(0)=>"window",Node(_)|Edge(_)|End(_)|Scroll|Pan=>"canvas",Resize(_)=>"dock",
            Choose(_)|Fold(_)|Unpin|Enlarge|More|Less|Toggle=>"sidebar",Track(_)|Bump(..)=>"inline",
            _=>"toolbar"
        }
    }
}
