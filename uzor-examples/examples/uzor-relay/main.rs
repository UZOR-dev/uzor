//! Relay, a playable motorcycle take and a transparent Studio source.
#![cfg_attr(all(windows, not(test), feature="native"), windows_subsystem="windows")]
#[path="../../src/courier.rs"]
mod courier;
#[path="../uzor-scene/glb.rs"]
mod glb;
#[allow(dead_code)]
#[path="../../src/surface.rs"]
mod surface;
mod model;
mod animation;
mod stage;
mod arcade;
mod race;
#[path = "../common/simulation_frame.rs"]
mod simulation_frame;
mod view;
mod publish;

use std::{fs,path::{Path,PathBuf}};
use serde_json::{json,Value};
use uzor::{Rect,WidgetId,input::{WidgetKind,Sense,KeyCode},render::{RenderContext,InvalidateBits,TickRate}};
use uzor_examples::page_app::{PageAction, PagePanel, PageOverlay};
use uzor_framework::{
    App,AppCommand,CadenceCmd,DockTarget,Intent,IntentCx,LayoutCmd,OverlayCx,
    OverlayModel,PanelCx,RuntimeConfig,SizePx,UnhandledInput,WindowId,WindowIntent,WindowSpec,KeyState,
    widgets::mobile::{Drag,DragTracker,Grip},
};
use uzor_simulation::contact::P;
use race::{Bike,Run,END,HZ,DIST};
use view::{Art,Draw,W,H,X,Y,UNIT,ANCHOR,WHITE,LIME};

type Result<T,E=String>=std::result::Result<T,E>;
fn err(e:impl std::fmt::Display)->String{e.to_string()}

#[derive(Clone, Copy, Debug, Default)]
pub struct PageSpec;

impl uzor_framework::Spec for PageSpec {
    type Panel = PagePanel;
    type Overlay = PageOverlay;
    type Action = PageAction;

    fn continuous_key(code: uzor::input::KeyCode) -> bool {
        use uzor::input::KeyCode::*;
        matches!(code, Space)
    }

    fn decode_panel(_: uzor_framework::PanelHome, _: &str) -> Option<PagePanel> {
        Some(PagePanel)
    }
}

#[cfg_attr(not(feature="native"),allow(dead_code))]
fn config() -> RuntimeConfig {
    RuntimeConfig {
        windows:vec![WindowSpec::new("main","Курьер  /  Uzor Simulation Engine",SizePx::new(1280,720))],
        dark:true, tick:TickRate::Dirty, ..RuntimeConfig::default()
    }
}

impl App for Desk {
    type Spec = PageSpec;
    fn overlay_model(&self,_:WindowId,id:PageOverlay) -> OverlayModel { match id {} }
    fn overlay_body(&mut self,cx:&mut OverlayCx<'_,PageSpec>) { match cx.id {} }
    fn panel(&mut self,cx:&mut PanelCx<'_,PageSpec>) { Desk::panel(self,cx); }
    fn intent(&mut self, intent:Intent<PageSpec>, cx:&mut IntentCx<'_,PageSpec>) {
        match intent {
            Intent::Window(WindowIntent::Opened { win,.. }) => {
                cx.command(AppCommand::Layout(LayoutCmd::SetChrome { win,visible:false,height:0. }));
                cx.command(AppCommand::Layout(LayoutCmd::OpenPanel {win,panel:PagePanel,at:DockTarget::Root}));
            }
            Intent::Window(WindowIntent::FocusChanged {focused:false,..}) => self.pause(),
            Intent::Unhandled(UnhandledInput::Key {win,key}) => {
                self.key(key.code,key.state,key.mods.ctrl || key.mods.meta);
                cx.command(AppCommand::Cadence(CadenceCmd::Invalidate {win,region:None,bits:InvalidateBits::ALL}));
            }
            _ => {}
        }
    }


    fn automation_state(&self)->Option<String>{Some(self.state().to_string())}
    fn dev_methods(&self)->Vec<(String,bool)>{
        vec![("ride-state".into(),true),("ride-take".into(),true),("app-command".into(),false)]
    }
    fn dev_rpc(&self,name:&str,_:&Value)->Option<Result<Value>>{
        match name {
            "ride-state"=>Some(Ok(self.state())),
            "ride-take"=>Some(Ok(json!({"revision":self.rev,"run":self.run,"events":self.run.replay(END).cues()}))),
            _=>None,
        }
    }
    fn automation_command(&mut self,cmd:&Value)->Option<Result<Value>>{
        Some(self.command(cmd))
    }
}

struct Desk {
    art:Art,run:Run,b:Bike,previous:Option<Run>,rev:u64,playing:bool,replay:bool,
    last:Option<f64>,fraction:f64,drag:DragTracker,stroke:Vec<P>,saves:Option<PathBuf>,message:String,
}

impl Desk {
    fn new(run:Run,saves:Option<PathBuf>)->Self {
        Self{art:Art::new(),b:Bike::new(&run),run,previous:None,rev:0,playing:false,
            replay:false,last:None,fraction:0.,drag:DragTracker::default(),stroke:vec![],saves,message:String::new()}
    }
    fn state(&self)->Value {
        json!({"revision":self.rev,"tick":self.b.tick,"hz":HZ,"playing":self.playing,"replay":self.replay,
            "state":self.b,"won":self.b.won(),"run":self.run,"cues":self.b.cues()})
    }
    fn pause(&mut self){self.playing=false;self.last=None;}
    fn reset(&mut self,replay:bool){
        self.pause();
        self.replay=replay;
        if !replay {self.run.jumps.clear();}
        self.b=Bike::new(&self.run);
        self.fraction=0.;
        self.message.clear();
    }
    fn jump(&mut self)->Result<()> {
        if self.replay || self.b.tick>=END {self.reset(false);}
        let at=self.b.tick+1;
        if self.b.flight || self.b.tick>=race::FINISH {return Err("wheel contact required".into());}
        self.run.jumps.retain(|t|*t<at);
        self.run.jumps.push(at);
        self.playing=true;
        Ok(())
    }
    fn save(&mut self)->Result<()>{
        let dir=self.saves.as_ref().ok_or("no save root")?;
        fs::create_dir_all(dir).map_err(err)?;
        let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(err)?.as_millis();
        let name=format!("ride-{stamp}.json");
        let file=fs::File::create_new(dir.join(&name)).map_err(err)?;
        serde_json::to_writer_pretty(file,&self.run).map_err(err)?;
        self.message=format!("Заезд сохранён   /   {name}");
        Ok(())
    }
    fn action(&mut self,id:&str,value:&Value)->Result<()>{
        match id {
            "play"=>{if self.b.tick>=END {self.reset(false);} self.playing=true;}
            "pause"=>self.pause(),
            "jump"=>self.jump()?,
            "reset"=>self.reset(false),
            "replay"=>{self.reset(true);self.playing=true;}
            "demo"=>{self.run.jumps=Run::demo().jumps;self.reset(true);self.playing=true;}
            "seek"=>{
                let tick=value.as_u64().filter(|v|*v<=END as u64).ok_or("tick outside run")?;
                self.pause();self.b=self.run.replay(tick as u32);
            }
            "road"|"undo"|"clear"=>{
                if self.playing{return Err("pause to draw".into());}
                let mut next=self.run.clone();
                match id {
                    "undo"=>next=self.previous.take().ok_or("nothing to undo")?,
                    "road"=>next.draw(serde_json::from_value(value.clone()).map_err(err)?)?,
                    _=>next.road.clear(),
                }
                if id!="undo" {self.previous=Some(self.run.clone());}
                self.run=next;
                self.b=self.run.replay(self.b.tick);
            }
            _=>return Err("unknown ride action".into()),
        }
        self.message.clear();
        self.rev+=1;
        Ok(())
    }
    fn command(&mut self,v:&Value)->Result<Value>{
        if v["revision"].as_u64()!=Some(self.rev) || v.get("tick").is_some_and(|t|t!=self.b.tick){
            return Err("stale revision or tick".into());
        }
        if !self.stroke.is_empty(){return Err("stroke in progress".into());}
        self.action(v["id"].as_str().ok_or("missing id")?,&v["value"])?;
        Ok(self.state())
    }
    fn key(&mut self,k:KeyCode,state:KeyState,ctrl:bool){
        if state!=KeyState::Down || !self.stroke.is_empty(){return;}
        let id=match k{
            KeyCode::Enter|KeyCode::P=>if self.playing{"pause"}else{"play"},
            KeyCode::Space=>if self.b.tick==0&&!self.playing{"play"}else{"jump"},
            KeyCode::Escape=>"pause",KeyCode::R=>"reset",KeyCode::F=>"replay",KeyCode::D=>"demo",
            KeyCode::C=>"clear",KeyCode::Z if ctrl=>"undo",
            KeyCode::S=>{if let Err(e)=self.save(){self.message=e;}return;}
            _=>return,
        };
        let _=self.action(id,&Value::Null);
    }

    fn draw(&self,c:&mut dyn RenderContext,area:Rect)->Rect {
        let scale=(area.width/W).min(area.height/H);
        let (x,y)=(area.x+(area.width-W*scale)*0.5,area.y+(area.height-H*scale)*0.5);
        c.save();c.set_fill_color("#090a18");c.fill_rect(area.x,area.y,area.width,area.height);
        c.translate(x,y);c.scale(scale,scale);
        let mut d=Draw{c,x,y,scale,hits:vec![],hot:None,geometry:None};
        self.art.road(&mut d,&self.run,&self.b);
        self.art.rider(d.c,&self.b,X,Y-self.b.y*UNIT-ANCHOR);
        d.rect("#0b0c1e",40.,28.,337.,68.,16.);
        for i in 0..3{
            let l=61.+i as f64*12.;
            d.path(LIME,&[(l,77.),(l+9.,47.)],6.);
        }
        d.label("КУРЬЕР",116.,62.,27,WHITE);
        d.label("USE   /   174 BPM",243.,62.,15,LIME);
        view::meter(&mut d,&self.b,842.,28.);
        view::strip(&mut d,&self.run,&self.b,&self.stroke);
        let msg=if !self.message.is_empty(){&self.message}
            else if self.b.tick>=END {if self.b.won(){"Доставка завершена   /   3 из 3"}else{"Не все заряды доставлены   /   R   заново"}}
            else if !self.playing {if self.b.tick==0 {"Enter   Старт      /      D   Показать заезд"}else{"Пауза   /   Нарисуйте трамплин на полосе внизу"}}
            else if self.replay {"Повтор"}else{""};
        if !msg.is_empty(){
            let width=(msg.chars().count() as f64*12.+64.).min(940.);
            d.rect("#0b0c1e",640.-width*0.5,121.,width,55.,14.);
            d.mid(msg,640.,149.,21,LIME);
        }
        d.label("Пробел   прыжок       P   пауза       R   заново       F   повтор       S   запись",44.,695.,17,WHITE);
        d.end("На паузе рисуйте профиль дороги    /    Ctrl + Z   отмена",1236.,695.,16,LIME);
        d.c.restore();
        Rect::new(x+48.*scale,y+608.*scale,1184.*scale,62.*scale)
    }

    fn panel(&mut self,cx:&mut PanelCx<'_,PageSpec>){
        if cx.rect.width<=0.||cx.rect.height<=0.{return;}
        let now=cx.time.now.0;
        if self.playing {
            let dt=now-self.last.replace(now).unwrap_or(now);
            self.fraction+=dt.clamp(0.,0.25)*HZ as f64;
            while self.fraction>=1. && self.b.tick<END {
                self.fraction-=1.;
                self.b.step(&self.run);
            }
            if self.b.tick==END{self.pause();}else{cx.out.request_frame();}
        }
        let r=self.draw(cx.render,cx.rect);
        if self.playing{return;}
        let id=WidgetId::from("relay/road");
        cx.widgets.coord.register_atomic(id.clone(),WidgetKind::DragHandle,r,Sense::CLICK_AND_DRAG,&cx.widgets.layer);
        cx.widgets.coord.set_a11y(&id,"Road profile",None);
        cx.widgets.coord.set_widget_cursor(&id,uzor::CursorIcon::Crosshair);
        let project=|(a,b):(f64,f64)|P(((a-r.x)/r.width).clamp(0.,1.)*DIST,((55.-(b-r.y)*62./r.height)/21.).clamp(0.,2.3));
        for drag in self.drag.update(cx.view,&id,Grip::Target(r),None,now){
            match drag{
                Drag::Start{origin,..}=>self.stroke=vec![project(origin)],
                Drag::Move{pos,..}=>if self.stroke.len()<1024{self.stroke.push(project(pos));},
                Drag::End{pos,..}=>{
                    self.stroke.push(project(pos));
                    let points=std::mem::take(&mut self.stroke);
                    if self.action("road",&json!(points)).is_err(){self.message="Проведите линию вдоль дороги".into();}
                }
            }
            cx.out.request_frame();
        }
    }
}

fn main()->Result<()>{
    let mut args=std::env::args_os().skip(1);
    if matches!(args.len(),3|5) && std::env::args_os().nth(1).is_some_and(|s|s=="--room"){
        let folder=PathBuf::from(args.nth(1).unwrap());
        let target=PathBuf::from(args.next().unwrap());
        let wasm=match args.next(){
            None=>folder.join("room_core.wasm"),
            Some(flag) if flag=="--wasm"=>PathBuf::from(args.next().unwrap()),
            _=>return Err("usage: --room SOURCE OUT [--wasm FILE]".into()),
        };
        return arcade::write(&folder,&target,&wasm);
    }
    if args.len()==3 && std::env::args_os().nth(1).is_some_and(|s|s=="--browser"){
        use base64::{Engine as _,engine::general_purpose::STANDARD};
        use std::io::Write;
        let core=fs::read(args.nth(1).unwrap()).map_err(err)?;
        if !core.starts_with(b"\0asm"){return Err("expected courier_core.wasm".into());}
        let html=include_str!("live/web/Courier.html")
            .replace("__PRESENTATION__",arcade::PRESENTATION)
            .replace("__WASM__",&STANDARD.encode(core))
            .replace("__GLB__",&STANDARD.encode(stage::build()?));
        return fs::File::create_new(args.next().unwrap()).map_err(err)?.write_all(html.as_bytes()).map_err(err);
    }
    if args.len()==2 && std::env::args_os().nth(1).is_some_and(|s|s=="--stage") {
        use std::io::Write;
        let bytes=stage::build()?;
        return fs::File::create_new(args.nth(1).unwrap()).map_err(err)?.write_all(&bytes).map_err(err);
    }
    let mut run=Run::default();
    let mut latest=None;
    let mut studio=None;
    let mut headless=false;
    let mut alpha=false;
    let (mut output,mut saves,mut frame,mut music)=(None,None,None,None);
    while let Some(flag)=args.next(){
        match flag.to_str(){
            Some("--music")=>music=Some(PathBuf::from(args.next().ok_or("missing Studio composition")?)),
            Some("--demo")=>run=Run::demo(),
            Some("--publish-last")=>latest=Some(PathBuf::from(args.next().ok_or("missing library root")?)),
            Some("--run")=>{
                let path=PathBuf::from(args.next().ok_or("missing take")?);
                if fs::metadata(&path).map_err(err)?.len()>1048576{return Err("take too large".into());}
                run=serde_json::from_slice(&fs::read(path).map_err(err)?).map_err(err)?;
            }
            Some("--publish")=>output=Some(PathBuf::from(args.next().ok_or("missing folder")?)),
            Some("--saves")=>saves=Some(PathBuf::from(args.next().ok_or("missing save root")?)),
            Some("--still")=>frame=Some(PathBuf::from(args.next().ok_or("missing frame path")?)),
            Some("--headless")=>headless=true,
            Some("--dev")=>{},
            Some("--alpha")=>alpha=true,
            Some("--open-studio")=>studio=Some(PathBuf::from(args.next().ok_or("missing Studio executable")?)),
            _=>return Err("uzor-relay [--demo | --run FILE] [--still FILE] [--publish NEW_DIR | --publish-last LIBRARY] [--music VOLT_DIR] [--alpha] [--open-studio EXE] [--saves DIR] [--dev | --headless]".into()),
        }
    }
    if studio.is_some() && (headless || (latest.is_none() && output.is_none())) {
        return Err("opening Studio requires an interactive publish".into());
    }
    let last_export=latest.is_some();
    if let Some(library)=latest {
        let saves=saves.as_deref().ok_or("--publish-last requires --saves")?;
        let mut last=None;
        for item in fs::read_dir(saves).map_err(err)? {
            let item=item.map_err(err)?;
            if !item.file_type().map_err(err)?.is_file(){continue;}
            let key=item.file_name();
            let Some(stamp)=key.to_str().and_then(|s|s.strip_prefix("ride-"))
                .and_then(|s|s.strip_suffix(".json")).and_then(|s|s.parse::<u128>().ok()) else {continue;};
            if last.as_ref().is_none_or(|(t,_)|stamp>*t){last=Some((stamp,item.path()));}
        }
        let (stamp,path)=last.ok_or("press S in the game to save a ride first")?;
        if fs::metadata(&path).map_err(err)?.len()>1048576{return Err("take too large".into());}
        run=serde_json::from_slice(&fs::read(path).map_err(err)?).map_err(err)?;
        output=Some(library.join(format!("Relay-{stamp}")));
    }
    run.validate()?;
    let mut desk=Desk::new(run,saves);
    if let Some(dir)=output{
        let dir=std::path::absolute(dir).map_err(err)?;
        if !last_export || studio.is_none() || !dir.join("score.json").is_file() {
            publish::write(&desk,&dir,music.as_deref())?;
        }
        if alpha {publish::alpha(&dir)?;}
        if let Some(exe)=studio {
            if !exe.is_absolute() || !exe.is_file() {return Err("expected the absolute Studio executable".into());}
            let mut editor=std::process::Command::new(exe);
            editor.current_dir(&dir).args(["--score","score.json","--reel","reel","--workspace"]);
            if dir.join("stems").is_dir(){editor.args(["--stems","stems"]);}
            #[cfg(windows)] {
                use std::os::windows::process::CommandExt;
                editor.creation_flags(0x0800_0000);
            }
            use std::process::Stdio;
            editor.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(err)?;
        }
        return Ok(());
    }
    if let Some(file)=frame{
        desk.b=desk.run.replay(207);
        desk.playing=true;
        return publish::still(&desk,&file);
    }
    #[cfg(feature="native")]
    {
        use uzor_framework::host::native::{DevControlConfig,NativeOptions,run_native};
        let opts=NativeOptions{
            dev_control:DevControlConfig::from_args_env("uzor-relay","Relay","UZOR_RELAY_DEV"),
            ..NativeOptions::default()
        };
        run_native(desk,config(),opts).map_err(err)
    }
    #[cfg(not(feature="native"))]
    Err("enable native for the interactive host".into())
}
