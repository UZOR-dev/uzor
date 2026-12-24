//! Portable application constructor and player. This page can also be projected
//! into another Uzor scene. Native media decoding uses an optional isolated worker.
mod chrome;
mod inplace;
mod scenes;
mod measure;
pub(crate) mod story;
mod collection;
pub(crate) mod panels;
mod canvas;
pub(crate) mod atlas;
pub(crate) mod pointer;
pub(crate) mod study;
pub(crate) mod take;
pub(crate) mod workshop;
mod workspace;
mod console;
mod scatter;
#[cfg(feature="boring-inspection")]
pub mod inspection;
#[cfg(test)]
mod tests;

use crate::{page_app::{Page,PageSpec}, surface::Surface, interaction::{Action,Action as A,Draw,Scene}};
use serde_json::{Value,json};
use uzor::{Rect,input::KeyCode,render::RenderContext};
use uzor_framework::{PanelCx,KeyInput,KeyState, widgets::mobile::{Drag, DragTracker}};
use take::Capture;
use study::*;
pub(crate) use workshop::{Workshop,Command as W,Overlay};

pub(crate) struct Event{
    pub rev:u64,pub at:u64,pub id:String,pub value:String,pub channel:usize,
}

/// Optional presentation capabilities provided by an enclosing window.
/// No device, guest session or host handles cross this boundary.
pub(crate) struct Presentation{
    pub caption:bool,
    pub android:bool,
    pub label:&'static str,
    pub options:Vec<(W,String,bool)>,
}

pub struct Boring{
    panels:panels::Session,
    story:story::Session,
    meter:measure::Meter,
    browsing:Option<collection::Browse>,
    #[cfg(feature="boring-inspection")]
    desk:Option<Box<inspection::Desk>>,
    pub(crate) work:Workshop,
    pub(crate) jobs:Vec<Job>,
    pub(crate) document:Value,
    pub(crate) mount:Option<Presentation>,
    pub(crate) clock:u64,
    pub(crate) notice_at:u64,
    pub(crate) take:take::Take,
    pub(crate) events:Vec<Event>,
    pub(crate) paused:bool,
    pub(crate) channel:usize,
    console:bool,
    pub(crate) revision:u64,
    pub(crate) hits:Vec<(Action,Rect)>,
    pub(crate) hot:Option<Action>,
    pub(crate) pressed:Option<Action>,
    pub(crate) down:bool,
    pub(crate) area:Rect,
    pub(crate) trackers:Vec<(Action,DragTracker)>,
    pub(crate) block_click:bool,
}

impl Boring{
    pub fn open(source:Option<&str>)->Result<Self,String>{
        Self::load(source).map(|(page,_,_)|page)
    }

    pub(crate) fn load(source:Option<&str>)->Result<(Self,Recipe,bool),String>{
        let mut study_only=false;
        let mut panel_editor=false;
        let mut work=Workshop::default();
        let (document,recipe,jobs)=if let Some(source)=source{
            if source.len()>131072{return Err("project exceeds 128 KiB".into());}
            let mut root:Value=serde_json::from_str(source).map_err(|e|e.to_string())?;
            if root["format"]=="uzor.bs.ade/1"||root["format"]=="uzor.bs.app/1"{
                if let Some(flag)=root.as_object_mut().unwrap().remove("panel_editor"){panel_editor=flag.as_bool().ok_or("panel_editor must be boolean")?;}
            }
            if root["format"]=="uzor.bs.ade/1"{
                story::blocks::open(&mut work,root)?;
                let parsed=Recipe::parse(None)?;
                if json!({"format":"uzor.bs.app/1","study":parsed.0,"app":work.doc.json()}).to_string().len()>131072{
                    return Err("expanded ADE project exceeds 128 KiB".into())
                }
                parsed
            }else if root["format"]=="uzor.bs.study/1"{
                study_only=true;
                work.apply(W::Trial,&[]);
                Recipe::parse(Some(source))?
            }else{
                if root["format"]!="uzor.bs.app/1"||root.as_object().map(|o|o.len())!=Some(3){
                    return Err("unsupported project".into());
                }
                work.welcome=false;
                work.doc=workshop::Document::parse(&root["app"])?;
                work.reconcile();
                Recipe::parse(Some(&root["study"].to_string()))?
            }
        }else{Recipe::parse(None)?};
        work.active=true;
        work.standalone=true;
        Ok((Self{
            panels:panels::Session{editor:panel_editor,..Default::default()},
            #[cfg(feature="boring-inspection")]
            desk:None,
            meter:measure::Meter::default(),story:story::Session::default(),browsing:None,work,document,jobs,mount:None,clock:0,notice_at:0,take:take::Take::default(),
            events:vec![],paused:false,channel:0,console:false,revision:0,hits:vec![],hot:None,
            pressed:None,down:false,area:Rect::new(0.,0.,0.,0.),trackers:vec![],block_click:false},recipe,study_only))
    }

    pub fn play(&mut self){self.work.edit=false;}
    pub fn example(&mut self){
        self.activate(A::Work(W::Example));
    }
    pub fn project(&self)->Value{
        json!({"format":"uzor.bs.app/1","study":self.document,"app":self.work.doc.json()})
    }
    /// Paint only the app into a parent scene. Preserve the interactive host's drop coordinates.
    pub fn paint_project(&self,c:&mut dyn RenderContext,b:Rect)->Vec<(String,Rect)>{
        c.save();c.clip_rect(b.x,b.y,b.width,b.height);c.translate(b.x,b.y);
        let mut d:Draw=Surface{c,x:b.x,y:b.y,scale:1.,hot:None,hits:vec![],geometry:None};
        self.work.projected(||self.work_view(&mut d,b.width,b.height,0.,true));
        d.c.restore();
        d.hits.into_iter().map(|(a,r)|(a.id(self),r)).collect()
    }
    pub(crate) fn inside(j:&Job,b:Bounds)->bool{
        (b[0]..=b[1]).contains(&j.mb)&&(b[2]..=b[3]).contains(&j.seconds)
    }

    pub(crate) fn apply_work(&mut self,op:W){
        if let W::Post(chat)=op{
            if self.send_to_feed(chat){return}
        }
        if let W::Surface(key,action)=op{self.surface_action(key,action);return}
        let op=if matches!(op,W::Outside(_)){W::Close}else{op};
        if op==W::Measure{self.toggle_meter();return}
        if let W::Scene(op)=op{self.scene_action(op);return}
        if let W::Inline(op)=op{self.inline_command(op);return}
        if let W::Story(act)=op{self.story_action(act);return}
        if matches!(op,W::New|W::Case(_)|W::Example|W::Pick(_)|W::Gallery|W::Pattern(_)){
            self.reset_thread();
        }
        if self.collection_action(op){self.notice_at=self.clock;return;}
        let s=&mut self.work;
        let old=s.focus;
        s.apply(op,&self.jobs);
        if s.focus==s.main()&&s.phone.get(){s.expanded=false;}
        if s.phone.get()&&matches!(s.doc.layout,0|1|4|6)&&matches!(op,W::Dock(_)|W::Focus(_)|W::Pull|W::ReturnMain|W::Find(_)|W::Room(..)|W::Jump(_)){
            if (s.focus==s.main())!=(old==s.main()){s.transition=Some(self.clock);}
        }else{s.transition=None;}
        self.notice_at=self.clock;
        match op{
            W::Export=>self.export_project(),
            #[cfg(target_arch="wasm32")]
            W::Publish=>self.publish_project(),
            W::Track=>self.toggle_take(),
            W::Snapshot=>self.take.shot=true,
            _=>{}
        }
    }

    pub(crate) fn log(&mut self,a:A,id:String,channel:usize,value:String){
        self.revision+=1;
        if self.take.active{self.take.event(self.clock,id.clone(),self.revision);}
        if !self.paused&&!matches!(a,A::Wipe|A::Pause|A::Channel(_)){
            self.events.push(Event{rev:self.revision,at:self.clock,channel,id,value});
            if self.events.len()>600{self.events.remove(0);}
        }
        self.hot=None;
    }
    fn record(&mut self,a:A){self.log(a,a.id(self),2,String::new());}
    fn state(&self)->Value{
        #[cfg(feature="boring-inspection")]
        if let Some(desk)=&self.desk{return json!({"app":"boring","revision":self.revision,"inspection":desk.summary()})}
        json!({"app":"boring","revision":self.revision,"work":self.work.state(&self.jobs),"inline":self.inline_state(),"scene":self.scene_state(),
            "template":self.browsing.as_ref().map(|b|collection::SAMPLES[b.index].key),
            "capture":self.take.info(),"console":self.console,"paused":self.paused,"logCount":self.events.len(),
            "last":self.events.last().map(|e|&e.id)})
    }
    pub(crate) fn log_json(&self)->Value{
        json!({"paused":self.paused,"events":self.events.iter().map(|e|
            json!({"revision":e.rev,"ms":e.at,"channel":e.channel,"id":e.id,"value":e.value})).collect::<Vec<_>>()})
    }
    pub fn frames(&mut self,dir:&std::path::Path)->Result<(),String>{
        let err=|e:std::io::Error|e.to_string();
        std::fs::create_dir(dir).map_err(err)?;
        let mut index=Vec::new();
        for (name,w,h) in [("wide",1440,940),("compact",744,1024),("narrow",393,852)]{
            self.area=Rect::new(0.,0.,w as f64,h as f64);
            let (png,hits)=self.png(self.area,None)?;
            self.hits=hits;
            std::fs::write(dir.join(format!("{name}.png")),png).map_err(err)?;
            index.push(json!({"frame":name,"state":self.state(),"map":self.controls()}));
        }
        std::fs::write(dir.join("frames.json"),serde_json::to_vec_pretty(&index).unwrap()).map_err(err)
    }
}

impl Scene for Boring{
    fn model(&self)->&Boring{self}
    fn model_mut(&mut self)->&mut Boring{self}
    fn local_id(&self,a:A)->String{
        match a{A::Channel(i)=>format!("bs/log/{i}"),_=>format!("bs/{a:?}").to_lowercase()}
    }
    fn label(&self,a:A)->String{
        match a{
            A::Work(W::Story(story::Act::Block(id,story::blocks::Op::Element(n))))=>
                self.story.blocks.element_name(id,n).unwrap_or("Элемент страницы").into(),
            A::Work(W::Surface(t,op @ (panels::Op::First|panels::Op::Second)))=>
                self.surface_tools(t).get(usize::from(op==panels::Op::Second)).map_or(op.label(),|v|v.0).into(),
            A::Work(op)=>op.label(&self.work),
            A::Console=>"Закрыть терминал".into(),A::Wipe=>"Очистить".into(),A::Pause=>"Пауза".into(),
            A::Channel(i)=>["Все","Экран","Задача","Система"][i].into(),
            _=>format!("{a:?}"),
        }
    }
    fn layer(&self,a:A)->&'static str{self.app_layer(a)}
    fn icon(&self,a:A,pressed:bool)->uzor::CursorIcon{self.app_icon(a,pressed)}
    fn pointer_snapshot(&self)->Value{self.app_pointer()}
    fn host_click(&mut self,a:A,r:Rect,p:(f64,f64))->bool{
        if let A::Work(W::Scene(scenes::Op::Track(i)))=a{self.scene_track(i,r,p);self.record(a);return true}
        if self.inline_pick(a,r,p){self.record(a);return true}
        false
    }
    fn cancel_drag(&mut self){
        self.inline_cancel();
        self.scene_cancel();
        self.panels.drag=None;
        self.story.drag=None;self.story.target=None;
        self.story.blocks.lifting=None;
        self.work.canvas.reset_gesture();
        self.pressed=None;self.work.floating=None;self.work.preview=None;self.work.pull=None;
        self.work.drag=None;
        self.work.slider=None;
        self.work.brush=None;
        self.trackers.clear();
    }
    fn activate(&mut self,a:A){
        if !matches!(a,A::Work(W::Story(story::Act::Block(_,story::blocks::Op::OpenChat|story::blocks::Op::Recent)))){
            self.story.blocks.library.recent.clear();
        }
        // Moving the focused guest must not force another click into its text field.
        let moving=matches!(a,A::Work(W::Surface(panels::Target::Block(id),
            panels::Op::SideView|panels::Op::FullView|panels::Op::Back|panels::Op::Home|panels::Op::Outside))
            if self.story.blocks.web_focus==Some(id));
        if !moving&&!matches!(a,A::Work(W::Story(story::Act::Block(_,story::blocks::Op::Guest|story::blocks::Op::Element(_)|story::blocks::Op::Detail)))){
            self.story.blocks.web_focus=None;
        }
        if let Some(target)=self.panels.owner(a){self.panels.focus=Some(target);}
        self.cancel_drag();
        match a{
            #[cfg(feature="boring-inspection")]
            A::Work(W::Audit(i))=>self.inspect_action(i),
            A::Work(W::Terminal)=>{self.apply_work(W::Terminal);self.console=true;}
            A::Work(op)=>self.apply_work(op),
            A::Console=>self.console=!self.console,
            A::Wipe=>self.events.clear(),
            A::Pause=>self.paused=!self.paused,
            A::Channel(i)=>self.channel=i,
            _=>return,
        }
        self.record(a);
    }
    fn draw(&self,c:&mut dyn RenderContext,b:Rect)->Vec<(A,Rect)>{
        self.metered_draw(c,b,|c|self.paint_content(c,b))
    }
}
impl Boring{
    fn paint_content(&self,c:&mut dyn RenderContext,b:Rect)->Vec<(A,Rect)>{
        c.save();c.clip_rect(b.x,b.y,b.width,b.height);c.translate(b.x,b.y);
        let mut d:Draw=Surface{c,x:b.x,y:b.y,scale:1.,hot:self.hot,hits:vec![],geometry:None};
        #[cfg(feature="boring-inspection")]
        if let Some(desk)=&self.desk{
            desk.draw(&mut d,b.width,b.height);
            d.c.restore();
            return d.hits
        }
        if self.story.in_child{
            if self.work.scene().is_some(){self.scene_child(&mut d,b.width,b.height);}
            else{self.thread_child(&mut d,b.width,b.height);}
        }
        else if self.console{self.terminal(&mut d,b.width,b.height,0.,"Boring",None);}
        else if let Some(browse)=&self.browsing{self.collection_view(&mut d,b.width,b.height,browse.index);}
        else{self.work_view(&mut d,b.width,b.height,0.,false);}
        if !self.story.in_child&&!self.console{
            self.full_figure(&mut d,b.width,b.height);
            self.inline_modal(&mut d,Rect::new(0.,0.,b.width,b.height));
            self.scene_overlays(&mut d,Rect::new(0.,0.,b.width,b.height));
        }
        d.c.restore();
        d.hits
    }
}

impl Page for Boring{
    fn title(&self)->&str{"Uzor Boring"}
    fn show_chrome(&self)->bool{false}
    fn size(&self)->(u32,u32){(1360,860)}
    fn report(&self)->Option<String>{Some(self.state().to_string())}
    fn queries(&self)->&'static [&'static str]{&["bs-scene","bs-inline","bs-panels","bs-measure","bs-thread","bs-pointer","bs-atlas","bs-review","bs-canvas","bs-catalogue","bs-recipe","bs-controls","bs-log","bs-project","bs-take","bs-vision",
        #[cfg(feature="boring-inspection")] "bs-inspection"]}
    fn cursor(&self,frame:Option<uzor_framework::automation::CursorFrame>){self.take.pointer.set(frame);}
    fn query(&self,name:&str,params:&Value)->Option<Result<Value,String>>{
        match name{
            #[cfg(feature="boring-inspection")]
            "bs-inspection"=>Some(self.desk.as_ref().map(|d|d.state()).ok_or("inspection closed".into())),
            "bs-measure"=>Some(self.meter.get(params["child"]==true)),
            "bs-scene"=>Some(Ok(self.scene_state())),
            "bs-inline"=>Some(Ok(self.inline_state())),
            "bs-thread"=>Some(Ok(self.thread_state())),
            "bs-project"=>Some(Ok(self.project())),
            "bs-review"=>Some(Ok(self.review())),
            "bs-canvas"=>Some(Ok(self.canvas_state())),
            "bs-catalogue"=>Some(Ok(collection::catalogue())),
            "bs-panels"=>Some(Ok(self.surface_state())),
            "bs-recipe"=>Some(Ok(self.document.clone())),
            "bs-controls"=>Some(Ok(self.controls())),
            "bs-log"=>Some(Ok(self.log_json())),
            "bs-pointer"=>Some(Ok(self.pointer_snapshot())),
            "bs-atlas"=>Some(Ok(atlas::index())),
            "bs-take"=>Some(Ok(self.take.data())),
            "bs-vision"=>Some(self.vision(params)),
            _=>None,
        }
    }
    fn edit(&mut self,c:&Value)->Option<Result<Value,String>>{
        Some((||{
            if c["revision"].as_u64()!=Some(self.revision){return Err("stale revision".into());}
            if self.trackers.iter().any(|(_,t)|t.active()){return Err("gesture in progress".into());}
            if c["id"]=="bs/work/canvas"{return self.edit_canvas(c)}
            if c["id"]=="bs/work/blocks"{return self.edit_blocks(c)}
            if c["id"]=="bs/work/panels"{return self.edit_surfaces(c)}
            if c["id"]=="bs/work/compose"{
                #[cfg(feature="boring-inspection")]
                if self.desk.is_some(){return Err("close inspection first".into())}
                if self.console||self.down||!self.work.edit||self.work.overlay!=Overlay::None||self.browsing.is_some(){
                    return Err("open the editor before composing".into())
                }
                self.replace_app(c.get("app").ok_or("missing app")?)?;
                self.log(A::Work(W::Rebuild),"bs/work/compose".into(),2,String::new());
                self.hits.clear();
                return Ok(self.review())
            }
            let (a,_)=self.hits.iter().copied().find(|(a,_)|c["id"]==a.id(self)).ok_or("unavailable target")?;
            if matches!(a,A::Work(W::Surface(_,panels::Op::Move|panels::Op::Grip))){return Err("use pointer input".into())}
            if matches!(a,A::Work(W::Scene(op)) if op.drag())||matches!(a,A::Work(W::Inline(op)) if op.drag())||matches!(a,A::Work(W::Story(op)) if op.drag())||matches!(a,A::Work(W::Split(..)|W::Cross(_)|W::Ink|W::Adjust(_)|W::Scrub(_)|W::Brush(_)|W::Ratio(_)|W::Slide(_)|W::Scroll(_))){return Err("use pointer input".into());}
            self.activate(a);
            self.hits.clear();
            Ok(self.state())
        })())
    }
    fn on_transfer(&mut self,intent:&uzor_framework::Intent<PageSpec>)->Option<uzor_framework::WindowId>{
        self.feed_transfer(intent)
    }
    fn on_key(&mut self,key:&KeyInput)->bool{
        if key.state!=KeyState::Down{return false;}
        if !self.console&&self.scene_key(key){return true}
        if self.inline_full()&&!self.console{
            if key.code==KeyCode::Escape{self.activate(A::Work(W::Inline(inplace::Op::Close)));}
            return true
        }
        if (key.mods.ctrl||key.mods.meta)&&!key.mods.alt&&!self.console&&self.work.overlay==Overlay::None
            &&self.work.thread().is_some_and(|t|!t.blocks.is_empty())&&!self.surface_modal()&&!self.story.blocks.shielded(){
            let op=match key.code{KeyCode::S=>Some(story::blocks::Op::SaveChat),KeyCode::O=>Some(story::blocks::Op::OpenChat),_=>None};
            if let Some(op)=op{self.activate(A::Work(W::Story(story::Act::Block(0,op))));return true}
        }
        if self.story.blocks.full.is_some(){
            if key.code==KeyCode::Escape{self.story_escape();return true}
            if self.data_key(key){return true}
            self.full_navigation(key.code);
            return true
        }
        #[cfg(feature="boring-inspection")]
        if self.desk.is_some(){
            let i=match key.code{KeyCode::Escape=>0,KeyCode::F9=>5,_=>return false};
            self.activate(A::Work(W::Audit(i)));return true
        }
        if key.code==KeyCode::F8||key.code==KeyCode::Escape&&self.meter.enabled&&self.work.overlay==Overlay::None&&self.work.typing.is_none(){
            self.activate(A::Work(W::Measure));return true
        }
        if key.code==KeyCode::F9{self.activate(A::Work(W::Track));return true;}
        if key.code==KeyCode::F10{self.activate(A::Work(W::Snapshot));return true;}
        if key.code==KeyCode::F12{self.activate(A::Console);return true;}
        if key.code==KeyCode::F2&&!self.console&&self.work.overlay==Overlay::None&&(self.work.doc.canvas.is_some()||self.work.in_place().is_some()||self.work.scene().is_some())&&!self.down{
            self.activate(A::Work(W::Run));return true
        }
        if self.console{
            if key.code==KeyCode::Escape{self.activate(A::Console);return true;}
            return false;
        }
        if self.panel_key(key){return true}
        if self.work.overlay==Overlay::None&&self.work.typing.is_none()&&self.story.blocks.guest_key(key){return true}
        if (self.surface_modal()||self.panels.menu.is_some())&&self.work.typing.is_none()&&self.work.overlay==Overlay::None{
            return true
        }
        if self.work.thread().is_some()&&self.work.overlay==Overlay::None&&self.work.typing.is_none(){
            if self.data_key(key){return true}
            if key.code==KeyCode::Escape&&self.story_escape(){return true}
            if matches!(key.code,KeyCode::PageUp|KeyCode::PageDown){
                self.story_action(if key.code==KeyCode::PageUp{story::Act::Up}else{story::Act::Down});return true;
            }
        }
        if self.feed_key(key)||self.work_key(key){return true;}
        if key.code==KeyCode::Escape&&self.browsing.is_some()&&!self.down{self.activate(A::Work(W::Close));return true;}
        if key.code==KeyCode::Escape{
            self.cancel_drag();self.block_click=true;
            return true;
        }
        false
    }
    fn paint(&mut self,cx:&mut PanelCx<'_,PageSpec>,now:u64){
        #[cfg(feature="boring-inspection")]
        if let Some(desk)=&mut self.desk{
            desk.update();
            if desk.busy(){cx.out.request_frame();}
        }
        self.inline_frame(cx,now);
        self.thread_frame(cx,now);
    }
}

impl Boring{
    pub(crate) fn work_pointer(&mut self,a:Action,r:Rect,p:(f64,f64),commit:bool){
        let A::Work(op)=a else{return;};
        if self.work.doc.canvas.is_some()&&matches!(op,W::Split(..)|W::Cross(_)|W::Ink|W::Add(_)|W::Move(_)){
            self.canvas_pointer(op,r,p,commit);
            return
        }
        if self.inline_pick(a,r,p){if commit{self.record(a);}return}
        let s=&mut self.work;
        if let W::Object(id,j)=op{
            s.object_at(id,j,p,commit);
            if commit{self.record(a);}
            return;
        }
        if let W::Adjust(id)=op{
            let Some(b)=s.live.get(&id).and_then(|l|l.board.get())else{return};
            let source=s.parameter(id).0;
            let v=((b.bottom()-p.1)/b.height*100.).clamp(0.,100.).round() as u32;
            if !commit{s.slider=Some((source,v));return;}
            let old=s.doc.clone();
            s.slider=None;
            if let Some(panel)=s.doc.panel(source){panel.level=v;}
            s.select(id);
            s.remember(old);
            self.record(a);
            return
        }
        if let W::Scrub(id)=op{
            let j=(((p.0-r.x)/r.width*6.).floor() as usize).min(5);
            s.pick_entry(id,j);
            if commit{self.record(a);}
            return;
        }
        if matches!(op,W::Tool(_)|W::Slot(_)){
            if !commit{s.floating=Some(op);return;}
            s.floating=None;
            if let Some((A::Work(W::Slot(i)),_))=self.hits.iter().find(|(k,r)|matches!(k,A::Work(W::Slot(_)))&&pointer::inside(*r,p)){
                s.drop_tool(op,*i);self.record(a);
            }
            return;
        }
        if let W::Scroll(i)=op{
            if let Some(live)=s.live.get_mut(&i){
                let pct=((p.1-r.y)/r.height).clamp(0.,1.);
                live.scroll=(live.scroll_max.get() as f64*pct).round() as usize;
            }
            if commit{self.record(a);}
            return;
        }
        if op==W::Pull{
            let view=s.viewport.get();
            let frac=match s.doc.layout{
                1=>(p.0-view.x)/view.width,4=>(view.right()-p.0)/view.width,
                _=>(view.bottom()-p.1)/view.height,
            }.clamp(0.,1.);
            if commit{
                let main=s.main();
                if s.doc.layout==0{s.expanded=frac>0.79;}
                if frac<0.33{s.select(main);}
                else if main==s.focus{s.apply(W::Pull,&self.jobs);}
                s.pull=None;s.transition=None;self.record(a);
            }else{s.pull=Some(frac);}
            return;
        }
        let z=s.zone(p);
        let level=s.measure(op,r,p);
        if !commit{
            match op{
                W::Slide(i)=>s.slider=Some((i,level)),
                W::Ratio(i)=>s.preview=Some((i,level)),
                W::Move(_)|W::Add(_)=>s.drag=z.map(|z|(op,z)),
                _=>{}
            }
            return;
        }
        s.drag=None;s.preview=None;s.slider=None;
        s.finish_text(true);
        let old=s.doc.clone();
        match op{
            W::Add(_)|W::Move(_)=>if let Some(z)=z{s.insert(op,z);}else{return;},
            W::Ratio(z)=>{
                let view=s.viewport.get();
                let collapse=s.doc.layout==0&&!s.phone.get()&&match z{
                    1=>p.0<view.x+view.width*0.09,2=>p.0>view.right()-view.width*0.09,
                    _=>p.1>view.bottom()-view.height*0.10,
                };
                if collapse{
                    if !s.folded_zones[z]{s.apply(W::Side(z),&self.jobs);}
                }else{s.folded_zones[z]=false;s.doc.sizes[z-1]=level;}
            }
            W::Slide(id)=>if let Some(panel)=s.doc.panel(id){panel.level=level;s.select(id);},
            _=>return,
        }
        s.remember(old);
        self.record(a);
    }
    pub(crate) fn work_drag(&mut self,a:A,r:Rect,ev:Drag){
        if let Some(target)=self.panels.owner(a){self.panels.focus=Some(target);}
        if let A::Work(W::Surface(target,op))=a{self.surface_drag(target,op,ev);return;}
        if let A::Work(W::Scene(op))=a{self.scene_drag(op,r,ev);return;}
        if let A::Work(W::Inline(op))=a{self.inline_drag(op,r,ev);return;}
        if let A::Work(W::Story(act))=a{self.story_drag(act,r,ev);return;}
        if a==A::Work(W::Ink){
            if let Drag::Start{origin,..}=ev{self.work_pointer(a,r,origin,false);return}
        }
        if let A::Work(W::Brush(i))=a{
            let xy=|p:(f64,f64)|{
                let pct=|f:f64|(100.*f).round().clamp(0.,100.) as u32;
                (pct((p.0-r.x)/r.width),pct((r.bottom()-p.1)/r.height))
            };
            match ev{
                Drag::Start{origin,..}=>{let (x,y)=xy(origin);self.work.brush=Some((i,[x,x,y,y]));}
                Drag::Move{pos,..}=>if let Some((_,b))=&mut self.work.brush{(b[1],b[3])=xy(pos);},
                Drag::End{pos,..}=>if let Some((_,[x,_,y,_]))=self.work.brush.take(){
                    self.block_click=true;
                    let (u,v)=xy(pos);
                    self.work.set_selection(i,Some([u.min(x),u.max(x),y.min(v),y.max(v)]));
                    self.record(a);
                }
            }
            return;
        }
        if let A::Work(_)=a{
            match ev{
                Drag::Move{pos,..}=>self.work_pointer(a,r,pos,false),
                Drag::End{pos,..}=>{
                    let at=if !self.story.touch&&matches!(a,A::Work(W::Split(..)|W::Cross(_))){self.work.pointer.unwrap_or(pos)}else{pos};
                    self.block_click=true;self.work_pointer(a,r,at,true);
                }
                _=>{}
            }
            return;
        }
    }
}
