//! An agent-edited layout recipe. The tree contains panel identities only.
//! Uzor owns track geometry, hit zones, input capture and painting primitives.
use super::*;
use workshop::{Document,Id,KINDS,TITLES};
pub(super) const LIMIT:usize=24;
use serde::{Deserialize,Serialize};
use std::collections::{BTreeMap,BTreeSet};
use uzor::docking::{DropZone,DropZoneDetector,PanelRect};

macro_rules! options {
    ($name:ident,$default:ident,$($variant:ident),+) => {
        #[derive(Default,Copy,Clone,Debug,PartialEq,Eq,Deserialize,Serialize)]
        #[serde(rename_all="snake_case")]
        pub(crate) enum $name { #[default] $default, $($variant),+ }
    };
}
options!(Axis,X,Y);
options!(Mode,Pinned,Locked,Collapsed,Hover,Peek);
options!(Header,Always,Hover,None);
options!(Feed,Focus,Fixed,Static);
options!(Visibility,Pinned,Toggle,Hover,Hidden);
options!(Dnd,Both,Inside,Outer,Off,EdgeTab);
options!(Preview,Live,Guide);
options!(Edge,Tab,Left,Right,Top,Bottom);
options!(Side,First,Second);
options!(ChipWidth,Equal,Content);

/// Strip metrics belong to the dock. Activating a different tab must not move its neighbours.
#[derive(Clone,Debug,PartialEq,Deserialize,Serialize)]
#[serde(deny_unknown_fields,default)]
pub(crate) struct Chips {
    pub width:ChipWidth, pub height:u8, pub gap:u8, pub radius:u8, pub font:u8, pub marker:bool,
    pub selected:String, pub accent:String, pub text:String,
}
impl Default for Chips {
    fn default()->Self { Self{width:ChipWidth::Equal,height:31,gap:0,radius:0,font:13,marker:true,
        selected:"#edf0fb".into(),accent:"#5146cb".into(),text:"#202638".into()} }
}

#[derive(Clone,Debug,PartialEq,Deserialize,Serialize)]
#[serde(deny_unknown_fields,default)]
pub(crate) struct Frame {
    pub hover_tools:bool,
    pub radius:u8, pub border:u8, pub color:String, pub header:Header, pub local:bool,
}
impl Default for Frame {
    fn default()->Self { Self{hover_tools:false,radius:10,border:1,color:"#cbd3e1".into(),header:Header::Always,local:false} }
}
#[derive(Clone,Debug,PartialEq,Deserialize,Serialize)]
#[serde(deny_unknown_fields,default)]
pub(crate) struct Seam {
    pub preview:Preview, pub join:bool, pub fold_on_drag:bool,
    pub width:u8, pub gap:u8, pub hit:u8, pub draggable:bool, pub color:String,
}
impl Default for Seam {
    fn default()->Self { Self{preview:Preview::Live,join:false,fold_on_drag:false,width:2,gap:12,hit:12,draggable:true,color:"#a6b0c1".into()} }
}
#[derive(Clone,Debug,PartialEq,Deserialize,Serialize)]
#[serde(deny_unknown_fields,default)]
pub(crate) struct Bar {
    pub feed:Feed, pub panel:Option<Id>, pub visibility:Visibility, pub collapsed:bool,
    pub reactive:bool, pub interactive:bool, pub items:Vec<String>, pub height:u8,
}
impl Default for Bar {
    fn default()->Self { Self{feed:Feed::Focus,panel:None,visibility:Visibility::Pinned,
        collapsed:false,reactive:true,interactive:true,items:vec![],height:40} }
}
#[derive(Clone,Debug,PartialEq,Deserialize,Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Stroke { pub color:String, pub width:u8, pub points:Vec<[u16;2]> }

#[derive(Clone,Debug,PartialEq,Deserialize,Serialize)]
#[serde(tag="kind",rename_all="snake_case",deny_unknown_fields)]
pub(crate) enum Tile {
    Group{tabs:Vec<Id>,active:Id},
    Split{
        axis:Axis, percent:u8, first:Box<Tile>, second:Box<Tile>,
        #[serde(default)] seam:Seam, #[serde(default)] side:Option<Side>, #[serde(default)] mode:Mode,
    }
}

#[derive(Clone,Debug,PartialEq,Deserialize,Serialize)]
#[serde(deny_unknown_fields,default)]
pub(crate) struct Canvas {
    pub shell:bool, pub chips:Chips,
    #[serde(skip_serializing_if="Option::is_none")]
    pub thread:Option<story::Thread>,
    pub root:Option<Tile>, pub drag:Dnd, pub background:String,
    pub frame:Frame, pub frames:BTreeMap<Id,Frame>, pub seam:Seam,
    pub bars:[Bar;2], pub ink:Vec<Stroke>, pub pen_color:String, pub pen_width:u8,
}
impl Default for Canvas{
    fn default()->Self{
        Self{shell:true,thread:None,chips:Chips::default(),root:None,drag:Dnd::Both,background:"#e9edf4".into(),frame:Frame::default(),
            frames:BTreeMap::new(),seam:Seam::default(),bars:[Bar::default(),
                Bar{feed:Feed::Static,visibility:Visibility::Toggle,
                    items:["pen","clear","layers"].map(String::from).to_vec(),..Bar::default()}],
            ink:vec![],pen_color:"#eb5a3c".into(),pen_width:4}
    }
}
const TOOLS:[&str;10]=["pen","clear","layers","review","undo","redo","menu","library","project","edit"];
const MAX_STROKES:usize=32;
const MAX_POINTS:usize=1024;
fn color(c:&str)->bool{
    (c.len()==7||c.len()==9)&&c.starts_with('#')&&c[1..].bytes().all(|v|v.is_ascii_hexdigit())
}
impl Seam {
    fn valid(&self)->bool{self.width<=self.gap&&self.gap<=48&&self.hit<=48&&(!self.draggable||self.hit>0)&&color(&self.color)}
}
impl Tile {
    pub fn first_active(&self)->Id{
        match self{Self::Group{active,..}=>*active,Self::Split{first,..}=>first.first_active()}
    }
    fn location(&self,id:Id,path:u32)->Option<(u32,usize)>{
        match self{
            Self::Group{tabs,..}=>tabs.iter().position(|t|*t==id).map(|i|(path,i)),
            Self::Split{first,second,..}=>first.location(id,path*2).or_else(||second.location(id,path*2+1))
        }
    }
    fn contains(&self,id:Id)->bool{
        match self { Self::Group{tabs,..}=>tabs.contains(&id),
            Self::Split{first,second,..}=>first.contains(id)||second.contains(id) }
    }
    fn validate(&self,ids:&mut BTreeSet<Id>)->Result<(),String>{
        match self {
            Self::Group{tabs,active}=>{
                if !tabs.contains(active)||!tabs.iter().all(|id|ids.insert(*id)){return Err("duplicate tab or invalid active tab".into())}
            }
            Self::Split{percent,seam,side,mode,first,second,..}=>{
                if !(5..=95).contains(percent)||!seam.valid(){return Err("invalid ratio or separator".into())}
                if side.is_none()&&*mode!=Mode::Pinned{return Err("missing sidebar edge".into())}
                first.validate(ids)?;second.validate(ids)?;
            }
        }
        Ok(())
    }
    fn at_mut(&mut self,path:u32)->Option<&mut Self>{
        if path==0{return None}
        let mut tile=self;
        for bit in (0..path.ilog2()).rev(){
            let Self::Split{first,second,..}=tile else{return None};
            tile=if path&(1<<bit)==0{first}else{second};
        }
        Some(tile)
    }
    fn activate(&mut self,id:Id){
        match self {
            Self::Group{tabs,active}=>if tabs.contains(&id){*active=id;},
            Self::Split{first,second,..}=>{first.activate(id);second.activate(id);}
        }
    }
    fn without(self,id:Id)->Option<Self>{
        match self {
            Self::Group{mut tabs,active}=>{
                tabs.retain(|v|*v!=id);
                let next=if active==id{*tabs.first()?}else{active};
                Some(Self::Group{tabs,active:next})
            }
            Self::Split{axis,percent,first,second,seam,side,mode}=>{
                match (first.without(id),second.without(id)){
                    (Some(a),Some(b))=>Some(Self::Split{axis,percent,first:Box::new(a),second:Box::new(b),seam,side,mode}),
                    (remaining,None)|(None,remaining)=>remaining
                }
            }
        }
    }
    fn attach(&mut self,id:Id,target:Option<Id>,edge:Edge,seam:&Seam){
        if let Self::Split{first,second,..}=self{
            if let Some(t)=target{
                let child=if first.contains(t){first}else{second};
                child.attach(id,target,edge,seam);
                return
            }
        }
        if edge==Edge::Tab{
            if let Self::Group{tabs,active}=self{tabs.push(id);*active=id;}
            return
        }
        let new=Self::Group{tabs:vec![id],active:id};
        let (first,second)=if matches!(edge,Edge::Left|Edge::Top){(new,self.clone())}else{(self.clone(),new)};
        let axis=if matches!(edge,Edge::Top|Edge::Bottom){Axis::Y}else{Axis::X};
        *self=Self::Split{axis,percent:50,seam:seam.clone(),side:None,mode:Mode::Pinned,
            first:Box::new(first),second:Box::new(second)};
    }
}
pub(super) const STYLE_ROWS:[(&str,&str,&[&str]);5]=[
    ("seam","Стыки",&["Встык","1 px","3 px","Острова"]),
    ("hit","Захват",&["6 px","12 px","20 px","Выкл."]),
    ("fold","Сворачивание",&["За край","Кнопкой"]),
    ("corners","Углы панелей",&["Прямые","6 px","14 px"]),
    ("titles","Заголовки",&["Всегда","При наведении","Нет"]),
];
impl Canvas {
    // Keep deserialization defaults for partial legacy recipes. New work starts flush.
    fn compact()->Self{
        let mut c=Self::default();
        c.frame.border=0;c.frame.radius=0;
        c.seam.width=1;c.seam.gap=1;c.seam.color="#c1c6ce".into();
        c
    }
    pub fn style_index(&self,k:usize)->Option<usize>{
        match k{
            0=>[(0,0),(1,1),(3,3),(0,12)].iter().position(|v|*v==(self.seam.width,self.seam.gap)),
            1 if !self.seam.draggable=>Some(3),
            1=>[6,12,20].iter().position(|v|*v==self.seam.hit),
            2=>Some(usize::from(!self.seam.fold_on_drag)),
            3=>[0,6,14].iter().position(|v|*v==self.frame.radius),
            _=>[Header::Always,Header::Hover,Header::None].iter().position(|v|*v==self.frame.header)
        }
    }
    pub fn style_set(&mut self,k:usize,v:usize){
        let patch=|s:&mut Seam|match k{
            0=>(s.width,s.gap)=[(0,0),(1,1),(3,3),(0,12)][v],
            1=>{s.draggable=v!=3;if s.draggable{s.hit=[6,12,20][v];}else{s.fold_on_drag=false;}}
            2=>{s.fold_on_drag=v==0;if s.fold_on_drag{s.draggable=true;s.hit=s.hit.max(6);}}
            _=>{}
        };
        fn walk(tile:&mut Tile,apply:&impl Fn(&mut Seam)){
            if let Tile::Split{first,second,seam,..}=tile{
                apply(seam);walk(first,apply);walk(second,apply);
            }
        }
        patch(&mut self.seam);
        if let Some(t)=&mut self.root{walk(t,&patch);}
        for f in self.frames.values_mut().chain([&mut self.frame]){
            if k==3{f.radius=[0,6,14][v];}
            if k==4{f.header=[Header::Always,Header::Hover,Header::None][v];}
        }
    }
    pub fn selected_tab(&self,id:Id)->Option<Id>{
        let Tile::Group{active,..}=find_group(self.root.as_ref()?,id)? else{return None};
        Some(*active)
    }
    pub fn location(&self,id:Id)->Option<(u32,usize)>{self.root.as_ref()?.location(id,1)}
    pub fn validate(&self,doc:&Document)->Result<(),String>{
        let mut ids=BTreeSet::new();
        if let Some(root)=&self.root{root.validate(&mut ids)?;}
        if ids!=doc.panels.iter().map(|p|p.id).collect() {return Err("each panel must be docked exactly once".into())}
        if self.frames.keys().any(|id|!ids.contains(id))||!self.seam.valid()||!color(&self.background)
            ||self.frames.values().chain([&self.frame]).any(|f|f.radius>36||f.border>8||!color(&f.color)){
            return Err("invalid canvas frame".into())
        }
        let t=&self.chips;
        if !(24..=56).contains(&t.height)||t.radius>t.height/2||t.gap>16||!(10..=20).contains(&t.font)
            ||t.font+6>t.height||!color(&t.selected)||!color(&t.accent)||!color(&t.text){
            return Err("invalid dock chips".into())
        }
        for bar in &self.bars{
            if !(28..=56).contains(&bar.height)||(bar.feed==Feed::Fixed)!=bar.panel.is_some()||bar.panel.is_some_and(|id|!ids.contains(&id))
                ||bar.items.len()>10||bar.items.iter().any(|s|!TOOLS.contains(&s.as_str()))
                ||(bar.feed!=Feed::Static&&!bar.items.is_empty())
                ||(bar.visibility!=Visibility::Toggle&&bar.collapsed){
                return Err("invalid toolbar binding".into())
            }
        }
        if let Some(thread)=&self.thread{thread.validate(doc)?;}
        if self.ink.len()>MAX_STROKES||self.ink.iter().map(|s|s.points.len()).sum::<usize>()>MAX_POINTS
            ||!color(&self.pen_color)||!(1..=24).contains(&self.pen_width)
            ||self.ink.iter().any(|s|!color(&s.color)||!(1..=24).contains(&s.width)||s.points.len()<2
                ||s.points.iter().flatten().any(|v|*v>10000)){
            return Err("invalid drawing".into())
        }
        Ok(())
    }
    pub fn activate(&mut self,id:Id){if let Some(root)=&mut self.root{root.activate(id);}}
    pub fn forget(&mut self,id:Id){
        self.root=self.root.take().and_then(|r|r.without(id));
        self.frames.remove(&id);
        if self.thread.as_ref().is_some_and(|t|t.owns(id)){self.thread=None;}
        for b in &mut self.bars{if b.panel==Some(id){b.panel=None;b.feed=Feed::Focus;}}
    }
    pub(super) fn dock(&mut self,id:Id,target:Option<Id>,edge:Edge)->Result<(),String>{
        if let Some(t)=target{
            if t==id||!self.root.as_ref().is_some_and(|r|r.contains(t)){return Err("invalid dock target".into())}
        }else if edge==Edge::Tab&&self.root.is_some(){return Err("a tab needs a target".into())}
        self.root=self.root.take().and_then(|r|r.without(id));
        if let Some(r)=&mut self.root{r.attach(id,target,edge,&self.seam);}
        else{self.root=Some(Tile::Group{active:id,tabs:vec![id]});}
        Ok(())
    }
    pub fn toggle(&mut self,path:u32){
        if let Some(Tile::Split{mode,side:Some(_),..})=self.root.as_mut().and_then(|t|t.at_mut(path)){
            *mode=match *mode{Mode::Locked=>return,Mode::Pinned=>Mode::Collapsed,_=>Mode::Pinned};
        }
    }
}

#[derive(Clone,Copy,Debug)]
pub(crate) struct Target {pub id:Option<Id>,pub edge:Edge,pub rect:Rect}
#[derive(Default,Clone)]
pub(crate) struct Geometry {
    pub hover:BTreeSet<u32>,
    pub groups:Vec<(Id,Rect)>, pub splits:BTreeMap<u32,(Rect,Axis,f64)>,
    pub bars:Vec<Value>, pub rails:Vec<Value>, pub chips:Vec<Value>,
}
#[derive(Default)]
pub(crate) struct Session {
    pub cross:Option<(u32,u8,u8)>,
    pub layout:std::cell::RefCell<Geometry>,pub pen:bool,pub stroke:Vec<[u16;2]>,
    pub resize:Option<(u32,u8)>, pub target:Option<Target>,
}
impl Session {
    pub fn reset_gesture(&mut self){self.stroke.clear();self.resize=None;self.target=None;self.cross=None;}
    pub fn preview(&self,path:u32)->Option<u8>{
        if let Some((parent,primary,children))=self.cross{
            if path==parent{return Some(primary)}
            if path/2==parent{return Some(children)}
        }
        self.resize.filter(|(id,_)|*id==path).map(|(_,n)|n)
    }
}
pub(crate) fn rect_json(r:Rect)->Value{json!([r.x,r.y,r.width,r.height])}
fn hit_zone(p:(f64,f64),r:Rect,outer:bool)->(Edge,Rect){
    let rect=PanelRect::new(r.x as f32,r.y as f32,r.width as f32,r.height as f32);
    let zone=if outer{
        let gaps=[p.0-r.x,r.right()-p.0,p.1-r.y,r.bottom()-p.1];
        [DropZone::Left,DropZone::Right,DropZone::Up,DropZone::Down][(0..4).min_by(|&a,&b|gaps[a].total_cmp(&gaps[b])).unwrap()]
    }else{DropZoneDetector::with_thresholds(0.23,0.23).detect(p.0 as f32,p.1 as f32,rect)};
    let b=zone.preview_rect(rect);
    (match zone{DropZone::Center=>Edge::Tab,DropZone::Left=>Edge::Left,DropZone::Right=>Edge::Right,
        DropZone::Up=>Edge::Top,DropZone::Down=>Edge::Bottom},Rect::new(b.x as f64,b.y as f64,b.width as f64,b.height as f64))
}

impl Workshop {
    pub fn enable_canvas(&mut self){
        if self.doc.canvas.is_some(){return}
        let mut canvas=Canvas::compact();
        for p in &self.doc.panels{
            let edge=[Edge::Right,Edge::Left,Edge::Right,Edge::Bottom][p.zone];
            let _=canvas.dock(p.id,None,edge);
        }
        self.zoom=None;self.doc.layout=0;self.doc.dock=false;
        self.doc.canvas=Some(canvas);
    }
    pub fn insert_canvas(&mut self,op:W,z:usize){
        let target=self.focus;
        let id=match op{
            W::Add(k) if self.doc.panels.len()<LIMIT=>self.add(k,z),
            W::Move(id)=>id,
            _=>return,
        };
        let mut edge=[Edge::Tab,Edge::Left,Edge::Right,Edge::Bottom][z];
        let anchor=if target==id{self.doc.panels.iter().find(|p|p.id!=id).map(|p|p.id)}else{(target!=0).then_some(target)};
        if edge==Edge::Tab&&anchor.is_none(){edge=Edge::Right;}
        if let Some(c)=&mut self.doc.canvas{
            if c.dock(id,anchor,edge).is_ok(){
                if let Some(p)=self.doc.panel(id){p.zone=z;}
                self.zoom=None;self.select(id);
            }
        }
    }
    pub fn bar_binding(&self,i:usize)->Option<Id>{
        let bar=&self.doc.canvas.as_ref()?.bars[i];
        match bar.feed{Feed::Fixed=>bar.panel,Feed::Focus=>(self.focus!=0).then_some(self.focus),Feed::Static=>None}
    }
    pub fn bar_owner(&self,i:usize)->Option<Id>{
        let id=self.bar_binding(i)?;
        // Remember the selected tab while its parent is folded, but never direct a
        // focus command to an invisible editor. Explicit fixed bindings are independent.
        let fixed=self.doc.canvas.as_ref()?.bars[i].feed==Feed::Fixed;
        (fixed||self.canvas.layout.borrow().groups.iter().any(|(active,_)|*active==id)).then_some(id)
    }
    pub fn bar_item(&self,i:usize,k:usize)->Option<(W,String)>{
        let bar=&self.doc.canvas.as_ref()?.bars[i];
        let op=if bar.feed==Feed::Static{
            match bar.items.get(k)?.as_str(){
                "layers"=>W::Layers,"review"=>W::Breakdown,"pen"=>W::Pen,"clear"=>W::Erase,"undo"=>W::Undo,
                "redo"=>W::Redo,"menu"=>W::Menu,"library"=>W::Library,"project"=>W::Project,"edit"=>W::Run,_=>return None,
            }
        }else{
            let id=self.bar_owner(i)?;
            let kind=self.doc.get(id)?.kind;
            let mut tools=match kind{
                0|1=>vec![W::Sort(id)],3|19=>vec![W::Number(id,false),W::Number(id,true)],
                5=>vec![W::Write(id)],7=>vec![if self.selection(id).is_some(){W::Clear(id)}else{W::Sample(id)}],
                8|9|10|12=>vec![W::Primary(id)],_=>vec![],
            };
            tools.push(W::Fit(id));
            *tools.get(k)?
        };
        Some((op,op.label(self)))
    }
    fn canvas_target(&self,op:W,p:(f64,f64))->Option<Target>{
        let c=self.doc.canvas.as_ref()?;
        let view=self.viewport.get();
        if self.zoom.is_some()||!pointer::inside(view,p)||matches!(op,W::Move(_))&&c.drag==Dnd::Off{return None}
        let margin=22_f64.min(view.width.min(view.height)*0.1);
        let rim=!pointer::inside(view.inset(margin),p);
        // The outer drop band remains reserved when panels have no decorative inset.
        if rim&&c.drag==Dnd::Inside&&c.root.is_some(){return None}
        if c.root.is_none()||rim&&matches!(c.drag,Dnd::Both|Dnd::Outer|Dnd::EdgeTab){
            let (edge,mut rect)=hit_zone(p,view,true);
            if c.drag==Dnd::EdgeTab{
                match edge{
                    Edge::Left|Edge::Right=>{rect.width=24.;if edge==Edge::Right{rect.x=view.right()-24.;}},
                    _=>{rect.height=24.;if edge==Edge::Bottom{rect.y=view.bottom()-24.;}}
                }
            }
            return Some(Target{id:None,edge,rect:if c.root.is_none(){view}else{rect}})
        }
        if matches!(c.drag,Dnd::Outer|Dnd::EdgeTab){return None}
        let g=self.canvas.layout.borrow();
        let &(id,r)=g.groups.iter().rev().find(|(_,r)|pointer::inside(*r,p))?;
        let (edge,rect)=hit_zone(p,r,false);
        let id=if op==W::Move(id){
            let Tile::Group{tabs,..}=find_group(c.root.as_ref()?,id)? else{return None};
            *tabs.iter().find(|v|**v!=id)?
        }else{id};
        Some(Target{id:Some(id),edge,rect})
    }
}
fn find_group(t:&Tile,id:Id)->Option<&Tile>{
    match t{
        Tile::Group{tabs,..}=>tabs.contains(&id).then_some(t),
        Tile::Split{first,second,..}=>find_group(first,id).or_else(||find_group(second,id))
    }
}

#[derive(Deserialize)]
#[serde(tag="op",rename_all="snake_case",deny_unknown_fields)]
enum Edit {
    Reset{name:String},
    Add{id:Id,kind:String,name:Option<String>,target:Option<Id>,#[serde(default)] edge:Edge},
    Dock{id:Id,target:Option<Id>,edge:Edge},
    Remove{id:Id}, Widget{id:Id,kind:String}, Link{id:Id,from:Option<Id>},
    Set{patch:Value}, Split{path:u32,patch:Value}, Bar{index:usize,patch:Value},
    Frame{id:Id,patch:Value}, Focus{id:Id}, Pen{enabled:bool}, Play{enabled:bool},
}
fn merge(old:&mut Value,patch:Value){
    match (old,patch){
        (Value::Object(o),Value::Object(p))=>for (k,v) in p{merge(o.entry(k).or_insert(Value::Null),v);},
        (o,p)=>*o=p,
    }
}
fn patched<T:Serialize+serde::de::DeserializeOwned>(t:&T,p:Value)->Result<T,String>{
    if !p.is_object(){return Err("patch must be an object".into())}
    let mut v=json!(t);
    merge(&mut v,p);
    serde_json::from_value(v).map_err(|e|e.to_string())
}
pub(super) fn spec()->Value{
    json!({"command":"bs/work/canvas","query":"bs-canvas","revision_required":true,
        "max_ops":64,"limit":LIMIT,"operations":["reset","add","dock","widget","remove","link","set","split","bar","frame","focus","play","pen"],
        "default":Canvas::compact(),"edges":["tab","left","right","top","bottom"],"drag":["inside","outer","both","off","edge_tab"],
        "feeds":["static","fixed","focus"],"toolbar_items":TOOLS,"visibility":["pinned","toggle","hover","hidden"],
        "side":["first","second"],"mode":["pinned","collapsed","hover","peek","locked"],"header":["always","hover","none"],
        "preview":["live","guide"],"chip_width":["equal","content"],"bar_height":[28,56],
        "thread":story::Thread::default(),"chip_limits":{"height":[24,56],"font":[10,20],"gap":[0,16],"radius":"0..height/2","min_height":"font+6"},
        "example":[{"op":"reset","name":"Layout"},{"op":"add","id":1,"kind":"note"},
            {"op":"add","id":2,"kind":"talk","edge":"right","target":1},
            {"op":"split","path":1,"patch":{"side":"second","percent":70,"seam":{"width":1,"gap":1,"hit":12}}}]})
}
impl Boring {
    pub(super) fn canvas_state(&self)->Value{
        let s=&self.work;
        let g=s.canvas.layout.borrow();
        let target=s.canvas.target.map(|t|json!({"target":t.id,"edge":t.edge,"rect":rect_json(t.rect)}));
        json!({"format":"uzor.bs.canvas/1","revision":self.revision,"focus":s.focus,"editing":s.edit,
            "model":s.doc.canvas,"pen":s.canvas.pen,"viewport":rect_json(s.viewport.get()),"drop":target,
            "groups":g.groups.iter().map(|(id,r)|json!({"active":id,"rect":rect_json(*r)})).collect::<Vec<_>>(),
            "chips":g.chips,
            "splits":g.splits.iter().map(|(path,(r,axis,_))|json!({"path":path,"axis":axis,"parent":rect_json(*r),
                "aim":self.split_aim(*path,*axis==Axis::X)})).collect::<Vec<_>>(),
            "toolbars":g.bars,"rails":g.rails,"resizing":s.canvas.resize,"cross":s.canvas.cross,"drawing":s.canvas.stroke.len()})
    }
    pub(super) fn edit_canvas(&mut self,c:&Value)->Result<Value,String>{
        #[cfg(feature="boring-inspection")]
        if self.desk.is_some(){return Err("close inspection first".into())}
        if self.console||self.down||self.work.overlay!=Overlay::None||self.work.typing.is_some(){
            return Err("finish the active interaction first".into())
        }
        let ops=c["ops"].as_array().filter(|o|!o.is_empty()&&o.len()<=64).ok_or("expected 1..64 operations")?;
        let ops:Vec<Edit>=serde_json::from_value(Value::Array(ops.clone())).map_err(|e|e.to_string())?;
        let reset=matches!(ops.first(),Some(Edit::Reset{..}));
        if self.browsing.is_some()&&!reset{return Err("adopt the preview or reset first".into())}
        let mut d=self.work.doc.clone();
        let mut focus=self.work.focus;
        let mut edit=self.work.edit;
        let mut pen=self.work.canvas.pen;
        // Validate the entire transaction on a private copy before touching live instances.
        if d.canvas.is_none()&&!reset{
            let mut s=Workshop{doc:d,..Workshop::default()};
            s.enable_canvas();d=s.doc;
        }
        for (i,op) in ops.into_iter().enumerate(){
            let widget=|s:&str|KINDS.iter().position(|k|*k==s).ok_or("unknown widget");
            match op{
                Edit::Reset{name}=>{
                    if i!=0{return Err("reset must come first".into())}
                    d=Document{name,dock:false,canvas:Some(Canvas::compact()),..Document::default()};
                    focus=0;edit=true;pen=false;
                }
                Edit::Add{id,kind,name,target,edge}=>{
                    if d.panels.len()>=LIMIT||d.get(id).is_some()||!(1..=999999).contains(&id){return Err("panel limit or invalid id".into())}
                    let kind=widget(&kind)?;
                    d.panels.push(workshop::Panel{id,kind,name:name.unwrap_or_else(||TITLES[kind].into()),
                        zone:0,source:None,pinned:true,text:String::new(),level:30});
                    d.canvas.as_mut().unwrap().dock(id,target,edge)?;
                    focus=id;
                }
                Edit::Dock{id,target,edge}=>{
                    d.get(id).ok_or("unknown panel")?;
                    d.canvas.as_mut().unwrap().dock(id,target,edge)?;
                    focus=id;
                }
                Edit::Remove{id}=>{
                    d.get(id).ok_or("unknown panel")?;
                    d.panels.retain(|p|p.id!=id);
                    d.overrides.remove(&id);
                    d.surfaces.retain(|e|e.target!=panels::Target::Panel(id));
                    for p in &mut d.panels{if p.source==Some(id){p.source=None;}}
                    d.canvas.as_mut().unwrap().forget(id);
                    if focus==id{focus=d.panels.first().map_or(0,|p|p.id);}
                }
                Edit::Widget{id,kind}=>{
                    let p=d.panel(id).ok_or("unknown panel")?;
                    p.kind=widget(&kind)?;
                }
                Edit::Link{id,from}=>d.panel(id).ok_or("unknown panel")?.source=from,
                Edit::Focus{id}=>{
                    d.get(id).ok_or("unknown panel")?;
                    d.canvas.as_mut().unwrap().activate(id);
                    focus=id;
                }
                Edit::Play{enabled}=>edit=!enabled,
                Edit::Pen{enabled}=>pen=enabled,
                Edit::Set{patch}=>d.canvas=Some(patched(d.canvas.as_ref().unwrap(),patch)?),
                Edit::Split{path,patch}=>{
                    let t=d.canvas.as_mut().unwrap().root.as_mut().and_then(|r|r.at_mut(path))
                        .filter(|t|matches!(t,Tile::Split{..})).ok_or("unknown split")?;
                    *t=patched(t,patch)?;
                }
                Edit::Bar{index,patch}=>{
                    let b=d.canvas.as_mut().unwrap().bars.get_mut(index).ok_or("unknown toolbar")?;
                    *b=patched(b,patch)?;
                }
                Edit::Frame{id,patch}=>{
                    d.get(id).ok_or("unknown panel")?;
                    let model=d.canvas.as_mut().unwrap();
                    let f=model.frames.get(&id).unwrap_or(&model.frame);
                    model.frames.insert(id,patched(f,patch)?);
                }
            }
            d.canvas.as_ref().unwrap().validate(&d)?;
        }
        let parsed=Document::parse(&d.json())?;
        let mut project=self.project();
        project["app"]=parsed.json();
        if project.to_string().len()>131072{return Err("project exceeds 128 KiB".into())}
        if self.browsing.is_some(){self.collection_action(W::Close);}
        let s=&mut self.work;
        if reset{s.live.clear();s.hidden.clear();s.palette=true;}
        if reset||focus!=s.focus{s.zoom=None;}
        s.focus=focus;s.hidden.remove(&focus);
        s.edit=edit;s.canvas.pen=pen;s.welcome=false;
        let old=s.swap_document(parsed);
        s.remember(old);
        s.canvas.layout.replace(Geometry::default());
        self.log(A::Work(W::Canvas),"bs/work/canvas".into(),2,String::new());
        self.hits.clear();
        Ok(self.review())
    }
    pub(super) fn canvas_pointer(&mut self,op:W,r:Rect,p:(f64,f64),commit:bool){
        let s=&mut self.work;
        let before=commit.then(||s.doc.clone());
        match op{
            W::Ink=>{
                let normalize=|x:f64| (10000.*x).round().clamp(0.,10000.) as u16;
                let pt=[normalize((p.0-r.x)/r.width),normalize((p.1-r.y)/r.height)];
                let model=s.doc.canvas.as_mut().unwrap();
                let count=model.ink.iter().map(|v|v.points.len()).sum::<usize>();
                if s.canvas.stroke.last()!=Some(&pt)&&s.canvas.stroke.len()+count<MAX_POINTS{
                    s.canvas.stroke.push(pt);
                }
                if commit{
                    let points=std::mem::take(&mut s.canvas.stroke);
                    if points.len()>=2&&model.ink.len()<MAX_STROKES{
                        model.ink.push(Stroke{color:model.pen_color.clone(),width:model.pen_width,points});
                    }else if count>=MAX_POINTS||model.ink.len()>=MAX_STROKES{
                        s.notice="Слой заполнен. Очисти рисунок.".into();
                        self.notice_at=self.clock;
                    }
                }
            }
            W::Split(path,_)|W::Cross(path)=>{
                let ratio=|key|{
                    let (parent,axis,gap)=s.canvas.layout.borrow().splits.get(&key).copied()?;
                    let (at,size)=if axis==Axis::X{(p.0-parent.x,parent.width)}else{(p.1-parent.y,parent.height)};
                    Some((100.*(at-gap*0.5)/(size-gap).max(1.)).round().clamp(5.,95.) as u8)
                };
                let Some(pct)=ratio(path)else{return};
                let child=if matches!(op,W::Cross(_)){ratio(path*2)}else{None};
                if !commit{
                    if let Some(other)=child{s.canvas.cross=Some((path,pct,other));}
                    else{s.canvas.resize=Some((path,pct));}
                    return
                }
                s.canvas.resize=None;s.canvas.cross=None;
                let root=s.doc.canvas.as_mut().and_then(|c|c.root.as_mut());
                if let Some(root)=root{
                    for (id,n) in [(path,Some(pct)),(path*2,child),(path*2+1,child)]{
                        if let (Some(n),Some(Tile::Split{percent,seam,side,mode,..}))=(n,root.at_mut(id)){
                            if !seam.draggable{continue}
                            if seam.fold_on_drag&&side.is_some()&&*mode!=Mode::Locked&&child.is_none(){
                                let extent=if *side==Some(Side::First){n}else{100-n};
                                if extent<=7{*mode=Mode::Collapsed;continue}
                                *mode=Mode::Pinned;
                            }
                            *percent=n;
                        }
                    }
                }
            }
            W::Add(_)|W::Move(_)=>{
                let t=s.canvas_target(op,p);
                if !commit{s.canvas.target=t;return}
                s.canvas.target=None;
                let Some(t)=t else{return};
                let id=match op{
                    W::Add(k) if s.doc.panels.len()<LIMIT=>s.add(k,0),
                    W::Move(id)=>id,_=>return,
                };
                let model=s.doc.canvas.as_mut().unwrap();
                if model.dock(id,t.id,t.edge).is_err(){return}
                if model.drag==Dnd::EdgeTab&&t.id.is_none(){
                    if let Some(Tile::Split{side,mode,percent,..})=&mut model.root{
                        let near=matches!(t.edge,Edge::Left|Edge::Top);
                        *side=Some(if near{Side::First}else{Side::Second});
                        *percent=if near{30}else{70};
                        *mode=Mode::Collapsed;
                    }
                }
                s.select(id);
            }
            _=>return
        }
        if let Some(old)=before{
            s.remember(old);
            self.record(A::Work(op));
        }
    }
}
