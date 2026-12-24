//! Per-instance presentation. A surface borrows the existing widget and its hit map.
//! Only declarative choices belong to the document. Selection and capture stay live.
use super::*;
use workshop::{Document,Id};
use story::blocks::{Block,Content};
use serde::{Deserialize,Serialize};
use std::cell::{Cell,RefCell};
mod paint;
mod actions;
mod editor;

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub(crate) enum Target { Panel(Id), Block(u16) }
impl Target{
    pub fn path(self)->String{
        match self{Self::Panel(id)=>format!("panel/{id}"),Self::Block(id)=>format!("block/{id}")}
    }
    pub fn block(b:&Block)->Option<Self>{
        match b.content{
            Content::Panel{panel,..}=>Some(Self::Panel(panel)),
            Content::Plot{..}|Content::Series{..}|Content::Trace{..}|Content::Web{..}|Content::Video{..}|
            Content::App{..}|Content::Audio{..}=>Some(Self::Block(b.id)),
            _=>None,
        }
    }
    fn content<'a>(self,doc:&'a Document)->Option<&'a Block>{
        doc.canvas.as_ref()?.thread.as_ref()?.blocks.iter().find(|b|Self::block(b)==Some(self))
    }
    fn kind(self,doc:&Document)->&'static str{
        match self{Self::Panel(i)=>doc.get(i).map_or("",|p|workshop::KINDS[p.kind]),
            Self::Block(_)=>self.content(doc).map_or("",|b|b.content.kind())}
    }
    fn title(self,doc:&Document)->&str{
        if let Some(b)=self.content(doc){return b.content.title()}
        match self{Self::Panel(i)=>doc.get(i).map_or("",|p|p.name.as_str()),_=>""}
    }
    fn valid(self,doc:&Document)->bool{
        let thread=doc.canvas.as_ref().and_then(|c|c.thread.as_ref());
        match self{
            Self::Panel(id)=>doc.get(id).is_some()&&!thread.is_some_and(|t|t.owns(id)),
            Self::Block(_)=>self.content(doc).is_some(),
        }
    }
}

fn targets(doc:&Document)->Vec<Target>{
    let mut list=doc.canvas.as_ref().and_then(|c|c.thread.as_ref())
        .map_or_else(Vec::new,|t|t.blocks.iter().filter_map(Target::block).collect());
    for panel in &doc.panels{
        let key=Target::Panel(panel.id);
        if key.valid(doc)&&!list.contains(&key){list.push(key);}
    }
    list
}

macro_rules! axis {
    ($name:ident, $first:ident $(,$case:ident)*)=>{
        #[derive(Clone,Copy,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
        #[serde(rename_all="snake_case")]
        pub(crate) enum $name { #[default] $first, $($case),* }
        impl $name{const ALL:&'static [Self]=&[Self::$first,$(Self::$case),*];}
    }
}
axis!(Size,Inline,Mini,Expanded,Full);
axis!(Host,Origin,Canvas,Left,Right,Dock,Window,Popover,Modal);
axis!(Identity,None,Title,Chip,Tab,Grip);
axis!(Commands,None,Top,Joined,Bottom,Rail,Shared,OverlayBottom,OverlayTop);
axis!(Reveal,Always,Focus,Hover,FocusOrHover);
axis!(Edge,None,Line,Frame,Island,Shadow);
axis!(Wrap,Auto,Left,Right,Off);

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(default,deny_unknown_fields)]
pub(crate) struct Spec{
    pub size:Size,pub container:Host,pub identity:Identity,pub commands:Commands,pub edge:Edge,
    pub wrap:Wrap,pub radius:u8,pub chip_radius:u8,pub inset:u8,pub reveal:Reveal,pub collapsed:bool,
    pub offset:[i16;2],
}
impl Default for Spec{
    fn default()->Self{Self{size:Size::Inline,container:Host::Origin,identity:Identity::None,
        commands:Commands::None,edge:Edge::None,wrap:Wrap::Auto,radius:8,chip_radius:15,inset:0,
        reveal:Reveal::Always,collapsed:false,offset:[0,0]}}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Entry{pub target:Target,pub settings:Spec}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch{target:Target,set:Option<Value>,#[serde(default)] reset:bool}

const AXES:[&str;7]=["size","container","identity","commands","edge","wrap","reveal"];
fn axes()->[Value;7]{[json!(Size::ALL),json!(Host::ALL),json!(Identity::ALL),json!(Commands::ALL),
    json!(Edge::ALL),json!(Wrap::ALL),json!(Reveal::ALL)]}
pub fn catalogue()->Value{
    let mut values=json!({});
    for (name,list) in AXES.iter().zip(axes()){values[*name]=list;}
    json!({"command":"bs/work/panels","query":"bs-panels","axes":values,"default":Spec::default(),
        "radius":[0,32],"chip_radius":[0,15],"inset":[0,32],"offset":[-32768,32767],"limit":64,
        "requires":["revision","ops"],"optional":["editor","focus"]})
}
impl Document{
    pub(crate) fn face(&self,key:Target)->Option<Spec>{
        self.surfaces.iter().find(|e|e.target==key).map(|e|e.settings)
    }
    fn assign(&mut self,key:Target,spec:Spec){
        if let Some(e)=self.surfaces.iter_mut().find(|e|e.target==key){e.settings=spec;}
        else{self.surfaces.push(Entry{target:key,settings:spec});}
    }
    pub fn check_surfaces(&self)->Result<(),String>{
        let mut modal=false;
        let mut popover=false;
        for (i,e) in self.surfaces.iter().enumerate(){
            if !e.target.valid(self){return Err(format!("invalid surface {}",e.target.path()))}
            if self.surfaces[..i].iter().any(|v|v.target==e.target){return Err("duplicate surface".into())}
            if e.settings.radius>32{return Err("radius must be 0..32".into())}
            if e.settings.chip_radius>15{return Err("chip radius must be 0..15".into())}
            if e.settings.inset>32{return Err("inset must be 0..32".into())}
            if e.settings.container==Host::Modal&&std::mem::replace(&mut modal,true){return Err("only one modal can own input".into())}
            if e.settings.container==Host::Popover&&std::mem::replace(&mut popover,true){return Err("only one popover can own dismissal".into())}
        }
        Ok(())
    }
    pub fn prune_surfaces(&mut self){
        if !self.surfaces.is_empty(){
            let mut list=std::mem::take(&mut self.surfaces);
            list.retain(|e|e.target.valid(self));self.surfaces=list;
        }
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Op{
    Select,Menu(usize),Choose(usize,usize),Cancel,Defaults,ToggleEditor,Grip,Collapse,Move,Back,Outside,Shield,
    First,Second,Enlarge,Home,SideView,FullView,
}
impl Op{
    pub fn path(self)->String{
        match self{
            Self::Menu(i)=>format!("menu/{i}"),Self::Choose(i,j)=>format!("choose/{i}/{j}"),
            _=>format!("{self:?}").to_lowercase()
        }
    }
    pub fn label(self)->&'static str{match self{
        Self::Select=>"Активировать",Self::Menu(_)=>"Выбрать параметр",Self::Choose(_,_)=>"Применить вариант",
        Self::Cancel=>"Закрыть список",Self::Defaults=>"Снять настройки",Self::ToggleEditor=>"Редактор панелей",
        Self::Grip=>"Перетащить или свернуть",Self::Collapse=>"Свернуть или раскрыть",
        Self::Move=>"Передвинуть окно",Self::Shield=>"Панель",Self::Back|Self::Outside|Self::Home=>"Вернуть на место",
        Self::First=>"Первое действие",Self::Second=>"Второе действие",Self::Enlarge=>"Развернуть или восстановить",
        Self::SideView=>"Показать сбоку или вернуть в текст",Self::FullView=>"Развернуть или вернуться",
    }}
}
#[derive(Default)]
pub(super) struct Session{
    pub editor:bool,pub focus:Option<Target>,pub menu:Option<usize>,
    pub drag:Option<(Target,(f64,f64),(f64,f64))>,
    pub geometry:RefCell<Vec<(Target,Rect,Option<Rect>,bool)>>,
    pub owners:RefCell<Vec<(A,Target)>>,
    pub area:Cell<Option<Rect>>,
    pub scale:Cell<f64>,
    pub anchor:Cell<Option<(Target,(f64,f64))>>,
    pub restore:Option<(Target,Host)>,
}
impl Session{
    pub fn owner(&self,a:A)->Option<Target>{
        if let A::Work(W::Surface(t,_))=a{return Some(t)}
        self.owners.borrow().iter().rev().find(|v|v.0==a).map(|v|v.1)
    }
}
impl Boring{
    fn focused_target(&self)->Option<Target>{
        let doc=&self.work.doc;
        doc.surfaces.iter().find(|e|e.settings.container==Host::Modal).map(|e|e.target)
            .or_else(||self.panels.focus.filter(|t|t.valid(doc))).or_else(||doc.surfaces.first().map(|e|e.target))
            .or_else(||targets(doc).first().copied())
    }
    pub(super) fn surface_state(&self)->Value{
        let doc=&self.work.doc;
        let geo=self.panels.geometry.borrow();
        let items:Vec<_>=targets(doc).into_iter().map(|target|{
            let p=geo.iter().find(|row|row.0==target);
            json!({"target":target,"title":target.title(doc),"kind":target.kind(doc),
                "settings":doc.face(target),"rect":p.map(|v|canvas::rect_json(v.1)),
                "body":p.and_then(|v|v.2).map(canvas::rect_json),"commands_visible":p.is_some_and(|v|v.3),
                "prefix":format!("bs/work/surface/{}/",target.path())})
        }).collect();
        json!({"format":"uzor.bs.panels/1","revision":self.revision,"editor":self.panels.editor,
            "focus":self.focused_target(),"items":items,"catalogue":catalogue(),
            "drag":self.panels.drag.map(|(target,origin,point)|json!({"target":target,"from":origin,"at":point}))})
    }
    fn install_surfaces(&mut self,doc:Document,focus:Option<Target>,editor:bool)->Result<(),String>{
        doc.check_surfaces()?;
        if focus.is_some_and(|t|!t.valid(&doc)){return Err("unknown focus target".into())}
        let mut project=self.project();project["app"]=doc.json();
        if project.to_string().len()>131072{return Err("project exceeds 128 KiB".into())}
        let old=std::mem::replace(&mut self.work.doc,doc);
        self.work.remember(old);
        let anchor=self.work.doc.surfaces.iter().find(|e|e.settings.container==Host::Popover)
            .and_then(|e|self.panels.anchor.get().filter(|v|v.0==e.target).or_else(||self.work.pointer.map(|p|(e.target,p))));
        let restore=self.panels.restore.filter(|(t,_)|self.work.doc.face(*t).is_some_and(|s|s.container==Host::Modal));
        self.panels=Session{editor,focus,restore,anchor:Cell::new(anchor),..Session::default()};
        self.hits.clear();
        Ok(())
    }
    pub(super) fn edit_surfaces(&mut self,c:&Value)->Result<Value,String>{
        #[cfg(feature="boring-inspection")]
        if self.desk.is_some(){return Err("close inspection first".into())}
        if self.console||self.down||self.work.overlay!=Overlay::None||self.work.typing.is_some()||
            self.story.in_child||self.story.blocks.full.is_some()||self.inline_full()||self.story.detached||self.surface_blocked(){
            return Err("finish the active interaction first".into())
        }
        let ops=c["ops"].as_array().filter(|v|v.len()<=64).ok_or("expected up to 64 operations")?;
        if ops.is_empty()&&c.get("editor").is_none()&&c.get("focus").is_none(){return Err("empty edit".into())}
        let mut doc=self.work.doc.clone();
        let mut focus=self.focused_target();
        for v in ops{
            let op:Patch=serde_json::from_value(v.clone()).map_err(|e|e.to_string())?;
            if !op.target.valid(&doc){return Err(format!("unknown target {}",op.target.path()))}
            focus=Some(op.target);
            if op.reset&&v.get("set").is_none(){doc.surfaces.retain(|e|e.target!=op.target);continue}
            if op.reset{return Err("choose set or reset".into())}
            let changes=op.set.ok_or("missing set")?;
            let updates=changes.as_object().filter(|m|!m.is_empty()).ok_or("empty property map")?;
            let mut spec=json!(doc.face(op.target).unwrap_or_default());
            for (key,value) in updates{spec[key]=value.clone();}
            doc.assign(op.target,serde_json::from_value(spec).map_err(|e|e.to_string())?);
        }
        if let Some(t)=c.get("focus"){focus=Some(serde_json::from_value(t.clone()).map_err(|e|e.to_string())?);}
        let editor=if let Some(v)=c.get("editor"){v.as_bool().ok_or("editor must be boolean")?}else{self.panels.editor};
        self.install_surfaces(doc,focus,editor)?;
        self.log(A::Work(W::Canvas),"bs/work/panels".into(),2,c.to_string());
        Ok(self.surface_state())
    }
}
