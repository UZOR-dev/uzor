//! Uzor HUS (Human User Simulator) owns the desktop, phone, tablet, browser and app lifecycle.
//! Boring develops and tests application interfaces. Single apps and the optional multi-app have separate sessions.
mod art;
mod capture;
mod suite;
pub use suite::{Product,Workspace,WorkspaceInput,WorkspaceOutput,WorkspaceTarget,WindowRequest};
mod paint;
mod shell;
mod desktop;
pub use system::Palette;
mod system;
#[path="pointer.rs"]
mod routing;
#[cfg(test)]
mod tests;

use crate::{boring::{Boring,Presentation,Overlay,W,atlas,pointer,study::*,take::Capture},
    interaction::{Action,Action as A,Draw,Scene},
    page_app::{Page,PageSpec},surface::Surface};
use system::{System,Panel,QUICK,THEMES};
use serde_json::{Value,json};
use uzor::{Rect,input::KeyCode,render::RenderContext};
use uzor_framework::{PanelCx,KeyInput,KeyState,widgets::{
    mobile::Drag,simulator::{Simulator,Device,Camera,State,Hit},
}};

const HQ:usize=7;
const HATCH:usize=8;
const MARKET:usize=9;
const OASIS:usize=10;
const JOURNAL:usize=11;
const HOME:usize=12;
const DOCK:[usize;HOME]=[1,HATCH,MARKET,OASIS,JOURNAL,HQ,0,4,5,2,3,6];
const APPS:[(&str,&str);HOME]=[
    ("project","Проект"),("boring","Boring"),("story","Кадры"),("agent","Терминал"),
    ("browser","Браузер"),("files","Рецепты"),("device","Устройство"),("workspace","Мультиапп"),
    ("hatchery","Hatchery"),("mylittlechart","MyLittleChart"),("mirage","Mirage"),("journal","Журнал"),
];

impl Recipe {
    fn desktop(left:bool,w:u32,h:u32)->Simulator{
        Simulator::new(Device::Desktop{controls_left:left},w,h).with_desktop_minimum(1180,760)
    }
    fn workspace_simulator(self)->Simulator{
        if self.device==0{Self::desktop(false,1100,740)}else{self.simulator()}
    }
    fn simulator(self)->Simulator {
        let (_,w,h)=PROFILES[self.device];
        let device=match self.device {
            0=>return Self::desktop(self.left,w,h),
            1|3=>Device::Phone{camera:Camera::None},
            _ if self.os==3=>Device::Phone{camera:Camera::Island},
            _=>Device::Phone{camera:Camera::Hole},
        };
        let mut sim=Simulator::new(device,w,h);
        if self.rotated {sim.rotate();}
        sim
    }
}

pub struct Human{
    app:Boring,
    #[cfg(not(target_arch="wasm32"))]
    wallpaper:std::cell::RefCell<Option<shell::Wallpaper>>,
    guest:suite::Guest,
    tags:capture::Tags,
    running:bool,
    caption_delta:(f64,f64),
    recipe:Recipe,history:Vec<Recipe>,saved:Option<Recipe>,
    sys:System, sim:Simulator, parked:Simulator, screen:usize, active_rows:bool, detail:bool, forward:bool,
    bounds:Option<Bounds>, desc:bool, primary:Option<usize>, scroll:usize,
    preview:Option<Bounds>,pending_ratio:Option<u32>,pending_dock:Option<usize>,
    inspect:bool,probe:Option<(Action,Rect)>,step:Option<usize>,
}

impl Human{
    pub fn open(source:Option<&str>)->Result<Self,String>{
        let (mut app,recipe,study_only)=Boring::load(source)?;
        app.work.standalone=false;
        let mut page=Self{app,guest:suite::Guest::default(),tags:Default::default(),running:false,caption_delta:(0.,0.),
            #[cfg(not(target_arch="wasm32"))]
            wallpaper:Default::default(),
            recipe,sys:System::default(),history:vec![],saved:None,sim:recipe.simulator(),parked:recipe.workspace_simulator(),
            screen:HOME,active_rows:false,detail:false,forward:false,bounds:None,desc:false,primary:None,
            scroll:0,preview:None,pending_ratio:None,pending_dock:None,inspect:false,probe:None,step:None};
        page.project_host_controls();
        if study_only{
            page.app.work.active=false;
            page.checkpoint(0);
        }else if source.is_some(){
            page.screen=0;
        }
        Ok(page)
    }
    pub fn open_boring(&mut self){self.activate(A::Launch(1));}
    pub fn install_workspace(&mut self,workspace:Box<dyn Workspace>){self.guest.install(workspace);}
    fn guest_window(&self)->bool{self.screen==HQ&&self.recipe.device==0&&!self.recipe.web}
    fn switch_frame(&mut self,was_guest:bool){
        if was_guest!=self.guest_window(){std::mem::swap(&mut self.sim,&mut self.parked);}
    }
    pub fn open_product(&mut self,route:&str){
        if let Some(i)=(HQ..=JOURNAL).find(|&i|APPS[i].0==route){self.activate(A::Launch(i));}
    }
    fn enter_product(&mut self,product:Product){
        let frame=if self.guest_window(){&mut self.sim}else{&mut self.parked};
        self.guest.select(product,frame,self.recipe);
        self.app.work.standalone=false;
        self.screen=HQ;
        self.running=true;
    }
    pub fn open_workspace(&mut self){self.activate(A::Launch(HQ));}
    pub fn play(&mut self){self.app.play();}
    pub fn example(&mut self){self.app.example();}
    pub fn project(&self)->Value{self.app.project()}
    fn custom_title(&self)->bool{self.screen==0&&self.app.custom_title()}
    fn terminal(&self,d:&mut Draw<'_>,w:f64,h:f64,y:f64){
        self.app.terminal(d,w,h,y,OS[self.recipe.os],Some(A::Inspect));
    }
    /// Author a contact sequence with the same renderer and reducer as the interactive page.
    pub fn frames(&mut self,dir:&std::path::Path)->Result<(),String>{
        let err=|e:std::io::Error|e.to_string();
        std::fs::create_dir(dir).map_err(err)?;
        let mut index=Vec::new();
        for (name,actions) in [
            ("human",vec![A::Home]),
            ("boring",vec![A::Launch(1)]),
            ("mac",vec![A::Os(1),A::Launch(0),A::Step(1)]),
            ("linux",vec![A::Os(2),A::Launch(4),A::Step(1)]),
            ("android",vec![A::Os(4)]),
            ("start",vec![A::Os(0),A::Launch(0),A::Step(0)]),
            ("desktop",vec![A::Device(0),A::Launch(0),A::Step(1)]),
            ("builder",vec![A::Configure]),
            ("devices",vec![A::Launch(6)]),
            ("detail",vec![A::Step(4)]),
            ("home",vec![A::Device(2)]),
            ("phone",vec![A::Launch(0),A::Step(3)]),
            ("browser",vec![A::Launch(4),A::Step(1)]),
            ("web-record",vec![A::Step(4)]),
            ("layout",vec![A::Step(1),A::Tab(1)]),
            ("story",vec![A::Tab(2)]),
            ("tablet",vec![A::Device(1),A::Launch(0),A::Mode(3),A::Step(3)]),
            ("rotated",vec![A::Rotate]),
            ("compact",vec![A::Device(6),A::Launch(0),A::Step(3)]),
            ("landscape",vec![A::Rotate,A::Launch(4),A::Step(3)]),
            ("agent",vec![A::Launch(3)]),
        ]{
            for a in actions {self.activate(a);}
            let (w,h)=(1440,940);
            self.app.area=Rect::new(0.,0.,w as f64,h as f64);
            let (png,hits)=self.png(self.app.area,None)?;
            self.app.hits=hits;
            std::fs::write(dir.join(format!("{name}.png")),png).map_err(err)?;
            index.push(json!({"frame":name,"state":self.state(),"map":self.controls()}));
        }
        std::fs::write(dir.join("frames.json"),serde_json::to_vec_pretty(&index).unwrap()).map_err(err)
    }

    fn recipe_json(&self)->Value{
        let r=self.recipe;
        let mut d=self.app.document.clone();
        d["environment"]=json!({"os":OS[r.os],"device":PROFILES[r.device].0,"rotated":r.rotated,
            "browser":r.web,"controls":if r.left{"start"}else{"end"}});
        d["layout"]=json!({"policy":DESKS[r.mode],"table":SIDES[r.side],"plotPercent":r.portion});
        d["links"][0]["effect"]=json!(if r.filter{"filter"}else{"highlight"});
        d
    }
    fn chosen(&self,i:usize)->bool{
        self.bounds.is_none_or(|b|Boring::inside(&self.app.jobs[i],b))
    }
    fn rows(&self)->Vec<usize>{
        let mut list:Vec<_>=(0..self.app.jobs.len()).filter(|&i|!self.recipe.filter||self.chosen(i)).collect();
        list.sort_by_key(|&i|(if self.desc{100-self.app.jobs[i].seconds}else{0},&self.app.jobs[i].id));
        list
    }
    fn summary(&self)->(usize,u32,u32){
        (0..self.app.jobs.len()).filter(|&i|self.chosen(i)).fold((0,0,0),|(n,m,s),i|
            (n+1,m+self.app.jobs[i].mb,s+self.app.jobs[i].seconds))
    }
    fn checkpoint(&mut self,n:usize){
        self.screen=0;
        self.bounds=(n>0).then_some(SAMPLE);
        self.desc=n>=2;
        self.active_rows=n>=2;
        self.primary=if n>=3{self.rows().into_iter().find(|&i|self.chosen(i))}else{None};
        self.detail=n==4;
        self.forward=n==5;
        self.scroll=0;
        self.step=Some(n);
    }


    fn record(&mut self,a:Action){
        let channel=match a{
            A::Frame(_)|A::Os(_)|A::Device(_)|A::Launch(_)|A::Home|A::Rotate|A::Switcher|A::Menu|A::Shortcut(_)=>1,
            A::Weather|A::Forecast(_)|A::Tray|A::Status|A::Theme(_)|A::Quick(_)|A::Console|A::Inspect|A::Dismiss=>3,
            _=>2,
        };
        let value=match a{
            A::Theme(i)=>THEMES[i].into(),
            A::Quick(i)=>if self.sys.enabled(i){"on".into()}else{"off".into()},
            A::Brush|A::Preset|A::Clear=>format!("{} rows",self.summary().0),
            A::Frame(7)=>format!("{:.0}%",self.sys.brightness*100.),
            A::Frame(1|2)=>if self.sys.goal>0.{"open".into()}else{"close".into()},
            A::Split=>format!("{}%",self.recipe.portion),
            A::Device(_)|A::Os(_)=>OS[self.recipe.os].into(),
            _=>String::new(),
        };
        self.app.log(a,a.id(self),channel,value);
    }
    fn cancel_drag(&mut self){
        self.app.cancel_drag();
        self.preview=None;
        self.pending_ratio=None;
        self.pending_dock=None;
        self.sim.cancel();
        self.sys.cancel();
    }
    fn wide(&self,w:f64,h:f64)->bool{
        w>=680.&&h>=355.&&self.recipe.side!=3&&(self.recipe.side!=2||h>=490.)
    }
    fn command_owner(&self)->&'static str{
        if self.recipe.mode==3 { return "local"; }
        let wide=self.sim.layout(self.device_area(self.app.area)).is_some_and(|l|{
            let (w,h)=l.viewport();
            self.wide(w,h-self.top())
        });
        if self.active_rows&&(self.recipe.mode!=0||!wide) {"table"}else{"plot"}
    }
    fn remember(&mut self) {
        if self.history.len() >= 64 { self.history.remove(0); }
        self.history.push(self.recipe);
    }
    fn project_host_controls(&mut self){
        let r=self.recipe;
        let full=self.app.work.standalone;
        let current=if r.device==1{5}else{r.os};
        let mut options=Vec::new();
        for (i,t) in OS_NAMES.iter().chain(["Планшет"].iter()).enumerate(){
            options.push((W::Target(i),t.to_string(),!full&&current==i));
        }
        options.push((W::Browser,"Браузер".into(),r.web&&!full));
        if r.device!=0&&!full{options.push((W::Turn,"Повернуть".into(),r.rotated));}
        options.push((W::Shell,if full{"В устройство"}else{"Отдельно"}.into(),full));
        self.app.mount=Some(Presentation{caption:!r.web&&r.device==0,
            android:r.os==4,label:OS_NAMES[r.os],options});
    }
    fn change(&mut self,r:Recipe){
        if self.recipe.os!=r.os||self.recipe.device!=r.device||self.recipe.left!=r.left||self.recipe.rotated!=r.rotated{
            self.sim=r.simulator();self.parked=r.workspace_simulator();self.guest.reset_frames();
            if self.screen==HQ&&r.device==0&&!r.web{std::mem::swap(&mut self.sim,&mut self.parked);}
            self.sys.close();
        }
        self.recipe=r;
        self.project_host_controls();
        if r.filter&&self.primary.is_some_and(|i|!self.chosen(i)){
            self.primary=None;self.detail=false;self.forward=false;
        }
    }

    fn activate(&mut self,a:Action){
        let was_guest=self.guest_window();
        let old_device=(self.recipe.device,self.recipe.os,self.recipe.rotated,self.recipe.left);
        self.cancel_drag();
        if matches!(a,A::Guest){return;}
        if !matches!(a,A::WidgetItem(_)|A::Widget){self.guest.popup=false;}
        let mut r=self.recipe;
        let system_action=matches!(a,A::Weather|A::Status|A::Tray|A::Forecast(_)|A::Theme(_)|A::Quick(_)|A::Outside(_)|A::Widget|A::AppWidget(_)|A::WidgetDismiss|A::WidgetItem(_));
        if !matches!(a,A::Theme(_)|A::Quick(_)|A::Forecast(_)|A::Status|A::Weather|A::Tray){self.sys.panel=None;}
        if a!=A::Menu{self.sys.menu=false;}
        let previous=(self.screen,r.web);
        let back_to_panel=matches!(a,A::NavBack|A::Back)&&self.app.work.active&&self.screen==0&&self.app.work.overlay!=Overlay::None;
        if !system_action&&!matches!(a,A::Work(_)|A::Launch(HQ..=JOURNAL)|A::Shortcut(HQ..=JOURNAL)|A::Tab(HQ..=JOURNAL)|A::Home|A::Menu)&&!back_to_panel&&self.screen==0{
            self.app.work.finish_text(true);
            self.app.work.overlay=Overlay::None;
        }
        match a {
            A::Work(op)=>{
                self.app.apply_work(op);
                match op{
                    W::Shell=>{self.app.work.standalone=!self.app.work.standalone;self.project_host_controls();}
                    W::Target(i)=>{
                        self.app.work.standalone=false;
                        r.device=match i{3=>2,4=>4,5=>1,_=>0};
                        r.os=if i==5{3}else{i};r.left=i==1;r.rotated=false;
                        if r==self.recipe{self.project_host_controls();}
                    }
                    W::Turn=>r.rotated=!r.rotated,
                    W::Browser=>{self.app.work.standalone=false;r.web=!r.web;}
                    W::Study=>{self.app.work.active=false;self.app.work.standalone=false;self.checkpoint(0);self.screen=0;}
                    W::Resume=>{self.app.work.active=true;self.app.work.edit=true;self.screen=0;}
                    W::Terminal=>{self.screen=3;r.web=false;}
                    _=>{}
                }
            }
            A::Raise(i)=>self.guest.raise(i,&mut self.sim),
            A::Weather=>self.sys.toggle_panel(Panel::Weather),
            A::Status=>self.sys.toggle_panel(Panel::Status),
            A::Tray=>self.sys.toggle_panel(Panel::Tray),
            A::Forecast(i)=>self.sys.hour=i,
            A::Widget=>{
                self.guest.widget_product=self.guest.product;
                self.guest.popup=!self.guest.popup;
            }
            A::AppWidget(i)=>{
                self.guest.widget_product=Product::at(i);
                self.guest.popup=true;
            }
            A::WidgetDismiss|A::Guest=>{}
            A::WidgetItem(i)=>{
                if self.guest.activate(i){
                    self.guest.popup=false;
                    self.enter_product(self.guest.widget_product);
                    r.web=false;
                }
            }
            A::Launch(4)|A::Shortcut(4) if self.screen==HQ=>r.web=true,
            A::Launch(i @ HQ..=JOURNAL)|A::Shortcut(i @ HQ..=JOURNAL)|A::Tab(i @ HQ..=JOURNAL)=>{
                self.enter_product(Product::at(i));
                if !matches!(a,A::Tab(_)){r.web=false;}
                if !matches!(self.sim.state(),State::Normal|State::Maximized){self.sim.set_state(State::Normal);}
            }
            A::Launch(1)|A::Shortcut(1)=>{
                self.screen=0;
                self.app.work.active=true;
                self.app.work.edit=true;
                r.web=false;
                if !matches!(self.sim.state(),State::Normal|State::Maximized){self.sim.set_state(State::Normal);}
            }
            A::Shortcut(i @ (0|4))|A::Launch(i @ (0|4))|A::Tab(i @ (0|1)) if self.app.work.active=>{
                self.screen=0;
                if !matches!(a,A::Tab(_)){r.web=i==4;}
                self.app.work.edit=i==1;
                if !matches!(self.sim.state(),State::Normal|State::Maximized){self.sim.set_state(State::Normal);}
            }
            A::Menu=>self.sys.menu=!self.sys.menu,
            A::Outside(_)=>self.sys.menu=false,
            A::NavBack|A::Back if back_to_panel=>self.app.work.apply(W::Close,&self.app.jobs),
            A::NavBack|A::Back if self.screen==HQ=>{
                self.screen=if r.web{0}else{HOME};
            }
            A::NavBack=>{
                if back_to_panel{self.app.work.apply(W::Close,&self.app.jobs);}
                else if self.app.work.active&&self.screen==0&&self.app.work.phone.get()&&self.app.work.main()!=self.app.work.focus{
                    self.app.work.apply(W::ReturnMain,&self.app.jobs);self.app.work.transition=Some(self.sys.clock);
                }
                else if self.screen==0&&self.detail {self.detail=false;self.forward=true;self.active_rows=true;}
                else if self.screen!=HOME&&self.screen!=0 {self.screen=0;}
                else {self.screen=HOME;}
            }
            A::Recents=>{
                if self.screen==HOME{(self.screen,r.web)=self.sys.recent;}
                else{self.screen=HOME;}
            }
            A::Os(i)=>{
                if i<3 {r.device=0;r.left=i==1;}
                else if r.device==0||r.os!=i {r.device=if i==3{2}else{4};}
                r.os=i;r.web=false;r.rotated=false;
                self.screen=if i<3{0}else{HOME};
            }
            A::Shortcut(i)=>{self.screen=if i==4{0}else{i};r.web=i==4;}
            A::Quick(i)=>self.sys.toggle(i),
            A::Theme(i)=>self.sys.theme=i,
            A::Pause=>self.app.paused=!self.app.paused,
            A::Wipe=>self.app.events.clear(),
            A::Channel(i)=>self.app.channel=i,
            A::Console=>{
                self.sys.close();
                self.inspect=false;self.probe=None;
                if self.screen==3{
                    (self.screen,r.web)=self.sys.resume;
                }else{self.screen=3;r.web=false;}
            }
            A::Launch(i)=>{
                if self.sim.state()!=State::Normal&&self.sim.state()!=State::Maximized{self.sim.set_state(State::Normal);}
                r.web=i==4;
                self.screen=if r.web{0}else{i};
            }
            A::Tab(i)=>self.screen=i,
            A::Home=>{self.screen=HOME;r.web=false;self.inspect=false;self.probe=None;}
            A::Switcher=>{self.screen=6;r.web=false;},
            A::Configure=>self.screen=1,
            A::ExitWeb=>{r.web=false;if self.screen!=HQ{self.screen=0;}}
            A::AppBack=>self.screen=0,
            A::Back if self.screen!=0=>self.screen=0,
            A::Back|A::Return=>{self.forward=self.detail;self.detail=false;self.active_rows=true;}
            A::Open|A::Forward=>{self.detail=self.primary.is_some();self.forward=false;}
            A::Reload=>self.checkpoint(0),
            A::Refresh=>{
                self.scroll=0;self.app.hot=None;
                if self.screen==0&&self.app.work.active{
                    self.app.work.live.clear();self.app.work.hidden.clear();self.app.work.reconcile();
                }
            }
            A::Device(i)=>{
                r.device=i;r.rotated=false;r.web=false;
                if i!=0||r.os>=3{r.os=Recipe::preset(i);r.left=r.os==1;}
                self.screen=HOME;
            }
            A::Rotate=>r.rotated=!r.rotated,
            A::Controls=>r.left=!r.left,
            A::Mode(i)=>r.mode=i,
            A::Dock(i)=>r.side=i,
            A::Binding=>{r.filter=!r.filter;self.scroll=0;}
            A::Save=>self.saved=Some(r),
            A::Load=>if let Some(saved)=self.saved{r=saved;self.screen=0;},
            A::Undo=>if let Some(old)=self.history.pop(){r=old;},
            A::Activate(rows)=>self.active_rows=rows,
            A::Preset|A::Clear|A::Brush=>{
                self.bounds=if a==A::Brush{self.bounds}else{(a==A::Preset).then_some(SAMPLE)};
                self.active_rows=false;self.primary=None;self.forward=false;self.scroll=0;
            }
            A::Sort=>{self.desc=!self.desc;self.active_rows=true;self.scroll=0;}
            A::Pick(i)=>{self.primary=Some(i);self.active_rows=true;self.forward=false;}
            A::Scroll(more)=>self.scroll=if more{(self.scroll+1).min(self.rows().len().saturating_sub(1))}else{self.scroll.saturating_sub(1)},
            A::Step(n)=>{self.app.work.active=false;self.app.work.standalone=false;self.checkpoint(n);},
            A::Inspect=>{self.screen=0;self.inspect=true;}
            A::Dismiss=>{self.inspect=false;self.probe=None;}
            A::Reposition|A::Split|A::Frame(_)=>return,
        }
        if self.screen==HOME&&self.app.work.standalone{self.app.work.standalone=false;self.project_host_controls();}
        if self.screen==HOME&&previous.0!=HOME{self.sys.recent=previous;}
        if self.screen==3&&previous.0!=3 {self.sys.resume=previous;}
        if r!=self.recipe{
            if !matches!(a,A::Undo|A::Launch(_)|A::Home|A::ExitWeb|A::Console|A::Shortcut(_)|A::Switcher){
                self.remember();
            }
            self.change(r);
        }
        if old_device==(r.device,r.os,r.rotated,r.left){self.switch_frame(was_guest);}
        if matches!(a,A::Sort|A::Pick(_)|A::Preset|A::Brush|A::Clear|A::Open|A::Return|A::Back|A::Forward){self.step=None;}
        self.record(a);
    }
    fn chrome(&mut self,a:Action,area:Rect,p:(f64,f64)){
        if self.guest_window(){
            match a{
                A::Frame(8|10)=>{
                    // HQ uses CloseButton::HideToTray. Keep the live session and its flyout.
                    self.sys.recent=(HQ,false);
                    self.screen=HOME;
                    self.switch_frame(true);
                }
                A::Frame(9)=>self.sim.set_state(if self.sim.state()==State::Maximized{State::Normal}else{State::Maximized}),
                _=>return,
            }
            self.record(a);
            return;
        }
        if matches!(a,A::Frame(12..=33)){return;}
        if let A::Frame(1|2|7)=a{
            if a==A::Frame(7) {
                if let Some((_,r))=self.app.hits.iter().find(|(k,_)|*k==a){self.sys.set_brightness(*r,p);}
            }else{self.sys.slide(a==A::Frame(1)&&self.sys.goal==0.);}
            self.record(a);
            return;
        }
        let hit=self.sim.press(area,p.0,p.1);
        self.sim.release(area,p.0,p.1);
        if matches!(hit,Hit::Minimize|Hit::Close){
            self.sys.recent=(if hit==Hit::Close{0}else{self.screen},hit!=Hit::Close&&self.recipe.web);
            self.screen=HOME;
            if self.recipe.web{let mut r=self.recipe;r.web=false;self.change(r);}
            self.sim.set_state(State::Normal);
        }
        self.record(a);
    }

    fn state(&self)->Value{
        let (count,mb,seconds)=self.summary();
        let selected:Vec<_>=self.app.jobs.iter().enumerate().filter(|(i,_)|self.chosen(*i)).map(|(_,j)|&j.id).collect();
        let order:Vec<_>=self.rows().into_iter().map(|i|&self.app.jobs[i].id).collect();
        json!({"revision":self.app.revision,"work":self.app.work.state(&self.app.jobs),"capture":self.app.take.info(),
            "host":"human","guest":self.guest.status(),"workspaceRunning":self.running,
            "app":if self.screen==HQ{self.guest.product.id()}else if self.screen==0&&self.app.work.active{if self.app.work.edit{"boring"}else{"project"}}else{APPS.get(self.screen).map_or("home",|a|a.0)},
            "device":PROFILES[self.recipe.device].0,"browser":self.recipe.web,"rotated":self.recipe.rotated,
            "mode":DESKS[self.recipe.mode],"dock":SIDES[self.recipe.side],"filter":self.recipe.filter,
            "focus":if self.active_rows{"table"}else{"plot"},
            "owner":self.command_owner(),"bounds":self.bounds,"count":count,
            "mb":mb,"seconds":seconds,"selection":selected,"order":order,"detail":self.detail,
            "primary":self.primary.map(|i|&self.app.jobs[i].id),"last":self.app.events.last().map(|e|&e.id),"step":self.step,
            "os":OS[self.recipe.os],"shade":self.sys.shade,"brightness":self.sys.brightness,
            "quick":self.sys.flags,"theme":THEMES[self.sys.theme],"menu":self.sys.menu,
            "systemPanel":self.sys.panel.map(Panel::key),"forecastHour":self.sys.hour,
            "console":self.screen==3,"paused":self.app.paused,"logCount":self.app.events.len()})
    }
}

impl Scene for Human{
    fn model(&self)->&Boring{&self.app}
    fn model_mut(&mut self)->&mut Boring{&mut self.app}
    fn local_id(&self,a:A)->String{
        let local = match a {
            A::Work(op)=>format!("preview/{}",op.path().trim_start_matches("work/")),
            A::Raise(i)=>format!("window/{i}"),
            A::AppWidget(i)=>format!("tray/{}",APPS[i].0),
            A::WidgetItem(i)=>format!("widget/{}",self.guest.item(i)),
            A::Forecast(i)=>format!("weather/hour/{i}"),
            A::Outside(i)=>format!("menu/dismiss/{i}"),
            A::Os(i)=>format!("os/{}",OS[i]),
            A::Quick(i)=>format!("quick/{}",QUICK[i]),
            A::Theme(i)=>format!("theme/{}",THEMES[i]),
            A::Shortcut(i)=>format!("shortcut/{}",APPS[i].0),
            A::Channel(i)=>format!("log/{}",["all","shell","task","system"][i]),
            A::Launch(i)=>format!("launch/{}", APPS[i].0),
            A::Tab(i)=>format!("tab/{}", APPS[i].0),
            A::Pick(i)=>format!("jobs/{}",self.app.jobs[i].id),
            A::Device(i)=>format!("device/{}",PROFILES[i].0),
            A::Step(i)=>format!("step/{i}"),
            A::Mode(i)=>format!("mode/{}",DESKS[i]),
            A::Dock(i)=>format!("dock/{}",SIDES[i]),
            A::Frame(i @ 14..=33)=>format!("shell/drag/{}/{}",if i<24{"top"}else{"bottom"},(i-14)%10),
            A::Frame(i)=>format!("shell/{}",["caption","status","shade","top","bottom","left","right",
                "brightness","minimize","maximize","close","grip","footer-left","footer-right"][i as usize]),
            A::Activate(rows)=>if rows {"table"}else{"plot"}.into(),
            A::Scroll(next)=>if next {"next"}else{"previous"}.into(),
            a=>format!("{a:?}").to_lowercase(),
        };
        format!("hs/{local}")
    }
    fn label(&self,a:A)->String{Human::label(self,a)}
    fn layer(&self,a:A)->&'static str{Human::layer(self,a)}
    fn icon(&self,a:A,pressed:bool)->uzor::CursorIcon{Human::icon(self,a,pressed)}
    fn pointer_snapshot(&self)->Value{Human::pointer_snapshot(self)}
    fn draw(&self,c:&mut dyn RenderContext,b:Rect)->Vec<(A,Rect)>{Human::draw(self,c,b)}
    fn activate(&mut self,a:A){Human::activate(self,a)}
    fn cancel_drag(&mut self){Human::cancel_drag(self)}
    fn inspecting(&self)->bool{self.inspect}
    fn before_draw(&mut self,cx:&mut PanelCx<'_,PageSpec>){
        self.guest.live=true;
        self.guest.view.set(None);
        let p=cx.view.raw_pointer();
        let pressed=self.app.pressed.or_else(||p.and_then(|p|self.app.over(p)));
        let allowed=matches!(pressed,None|Some(A::Guest|A::WidgetItem(_)|A::WidgetDismiss));
        let id=uzor::WidgetId::from(pressed.unwrap_or(A::Guest).id(self));
        self.guest.input=WorkspaceInput{
            area:cx.rect,palette:self.sys.palette(),phone:self.recipe.device>=2,
            product:self.guest.product,widget:self.guest.widget_product,
            overlay:self.sys.covered()||self.guest.popup||
                (cfg!(target_arch="wasm32")&&self.app.take.pointer.get().is_some()),
            point:p.filter(|_|self.guest.drag.is_none()&&!self.sys.covered()),
            down:cx.view.button_down()&&allowed,context:cx.view.context_click().is_some()&&allowed,
            wheel:cx.view.scroll_over(&id),maximized:self.sim.state()==State::Maximized,
            desktop:self.guest_window(),seconds:cx.time.now.0,..Default::default()
        };
    }
    fn after_draw(&mut self,cx:&mut PanelCx<'_,PageSpec>){
        self.guest.live=false;
        if self.guest.sync(self.running){cx.out.request_frame();}
        self.stage_capture();
        let command=self.guest.command();
        if !self.guest_window()||self.guest.popup||self.sys.covered(){return;}
        let area=self.device_area(cx.rect);
        let p=cx.view.raw_pointer().unwrap_or_default();
        match command{
            Some(WindowRequest::Drag) if cx.view.button_down()&&self.guest.drag.is_none()=>{
                if let Some(l)=self.sim.layout(area){
                    let top=l.status_or_caption();
                    self.guest.drag=Some((top.center_x()-p.0,top.center_y()-p.1));
                    self.sim.press(area,top.center_x(),top.center_y());
                }
            }
            Some(WindowRequest::New(key))=>self.guest.open_window(&mut self.sim,key),
            Some(WindowRequest::Close)=>self.guest.close_window(&mut self.sim),
            Some(WindowRequest::Hide)=>self.chrome(A::Frame(8),area,p),
            Some(WindowRequest::Maximize(max))=>self.sim.set_state(if max{State::Maximized}else{State::Normal}),
            _=>{}
        }
        if let Some((dx,dy))=self.guest.drag{
            if cx.view.button_down(){self.sim.drag(area,p.0+dx,p.1+dy);}
            else{self.sim.release(area,p.0+dx,p.1+dy);self.guest.drag=None;}
        }
    }
    fn host_drag(&mut self,a:A,r:Rect,ev:Drag){self.drag(a,r,ev,self.device_area(self.app.area));}
    fn host_click(&mut self,a:A,r:Rect,p:(f64,f64))->bool{
        if self.inspect&&a!=A::Dismiss{self.probe=Some((a,r));self.inspect=false;}
        else if matches!(a,A::Frame(_)){self.chrome(a,self.device_area(self.app.area),p);}
        else if a==A::Brush{self.activate(A::Activate(false));}
        else if a==A::Reposition{self.activate(A::Back);}
        else{return false;}
        true
    }
}

impl Page for Human{
    fn title(&self)->&str{"Uzor HUS · Human User Simulator"}
    fn show_chrome(&self)->bool{false}
    fn size(&self)->(u32,u32){(1360,860)}
    fn report(&self)->Option<String>{Some(self.state().to_string())}
    fn queries(&self)->&'static [&'static str]{
        &["hs-guest","hs-pointer","hs-controls","hs-log","hs-take","hs-vision","hs-recipe",
          "bs-atlas","bs-project","bs-pointer","bs-controls","bs-log","bs-take","bs-vision","bs-recipe"]
    }
    fn cursor(&self,frame:Option<uzor_framework::automation::CursorFrame>){self.app.take.pointer.set(frame);}
    fn query(&self,name:&str,params:&Value)->Option<Result<Value,String>>{
        match name {
            "hs-guest"=>Some(Ok(self.guest.controls())),
            "bs-atlas"=>Some(Ok(atlas::index())),
            "hs-pointer"|"bs-pointer"=>Some(Ok(self.pointer_snapshot())),
            "hs-log"|"bs-log"=>Some(Ok(self.app.log_json())),
            "hs-vision"|"bs-vision"=>Some(self.vision(params).map(|mut v|{
                if self.screen==HQ {v["guest"]=self.guest.status();}
                v
            })),
            "bs-project"=>Some(Ok(self.project())),
            "hs-take"|"bs-take"=>Some(Ok(self.tagged_take())),
            "hs-recipe"|"bs-recipe"=>Some(Ok(self.recipe_json())),
            "hs-controls"|"bs-controls"=>Some(Ok(self.controls())),
            _=>None,
        }
    }
    fn edit(&mut self,c:&Value)->Option<Result<Value,String>>{
        Some((||{
            if c["revision"].as_u64()!=Some(self.app.revision){return Err("stale revision".into());}
            if self.app.trackers.iter().any(|(_,t)|t.active())||self.inspect{return Err("gesture in progress".into());}
            if c["id"]=="hs/guest-control"{
                if self.screen!=HQ || self.sys.covered(){return Err("guest is not active".into());}
                if c["action"]=="resize" {
                    if !self.guest_window(){return Err("resize needs a virtual desktop".into());}
                    let peer=self.guest.peer();
                    if peer["kind"]!="native" || peer["ready"]!=true || peer["pending"]!=0{
                        return Err("wait for a verified native guest".into());
                    }
                    let width=c["width"].as_u64().filter(|w|(160..=8192).contains(w)).ok_or("invalid width")?;
                    let height=c["height"].as_u64().filter(|h|(120..=8192).contains(h)).ok_or("invalid height")?;
                    let dpr=peer["frame"]["viewport"]["dpr"].as_f64().ok_or("missing guest DPR")?;
                    let size=[width,height].map(|n|(n as f64*dpr).round() as u64);
                    if size[0].max(size[1])>8192 || size[0]*size[1]>8_388_608 {
                        return Err("guest viewport exceeds frame budget".into());
                    }
                    self.guest.control(&json!({"action":"reconnect"}))?;
                    self.sim=Recipe::desktop(self.recipe.left,width as u32,height as u32);
                }else{self.guest.control(c)?;}
                self.app.revision+=1;
                return Ok(json!({"accepted":true,"revision":self.app.revision}));
            }
            let (a,r)=self.app.hits.iter().copied().find(|(a,_)|c["id"]==a.id(self)).ok_or("unavailable target")?;
            match a {
                A::Work(W::Scrub(_)|W::Brush(_)|W::Ratio(_)|W::Slide(_)|W::Scroll(_))|A::Split|A::Frame(0..=7|11..=33)=>return Err("use pointer input".into()),
                A::Frame(_)=>self.chrome(a,self.device_area(self.app.area),(r.center_x(),r.center_y())),
                A::Reposition=>self.activate(A::Back),
                _=>{
                    if a==A::Brush{
                        let b:[u32;4]=serde_json::from_value(c["bounds"].clone()).map_err(|_|"invalid rectangle")?;
                        if b[0]>b[1]||b[2]>b[3]||b[1]>100||b[3]>100||r.width<=0.{return Err("invalid rectangle".into());}
                        self.bounds=Some(b);
                    }
                    self.activate(a);
                }
            }
            // The next command must resolve the painted map of the new screen.
            let state=self.state();
            self.app.hits.clear();
            Ok(state)
        })())
    }
    fn on_key(&mut self,key:&KeyInput)->bool{
        if self.guest.popup{
            if key.code==KeyCode::Escape{self.guest.popup=false;}else{self.guest.key(key,true);}
            return true;
        }
        if self.sys.panel.is_some(){
            if key.state==KeyState::Down&&key.code==KeyCode::Escape{self.activate(A::Outside(0));}
            return true;
        }
        if self.screen==HQ&&!self.sys.menu&&self.sys.shade==0.
            &&!matches!(key.code,KeyCode::F9|KeyCode::F10|KeyCode::F12)&&self.guest.key(key,false){return true;}
        if key.state!=KeyState::Down{return false;}
        if key.code==KeyCode::F9{self.activate(A::Work(W::Track));return true;}
        if key.code==KeyCode::F10{self.activate(A::Work(W::Snapshot));return true;}
        if key.code==KeyCode::F12{self.activate(A::Console);return true;}
        if self.app.work.active&&self.screen==0&&self.sys.shade==0.&&!self.sys.menu{
            if self.work_key(key){return true;}
        }
        if key.code==KeyCode::Escape&&self.screen==HQ&&!self.sys.menu&&self.sys.shade==0.{
            self.activate(A::Home);return true;
        }
        if key.code==KeyCode::Escape{
            if self.sys.menu{self.activate(A::Menu);return true;}
            if self.sys.shade>0.||self.sys.goal>0.{self.sys.slide(false);self.record(A::Frame(2));return true;}
            if self.screen==3 {self.activate(A::Console);return true;}
        }
        if key.code==KeyCode::Escape{
            if self.app.trackers.iter().any(|(_,t)|t.active()){
                self.cancel_drag();self.app.block_click=true;
            }else if self.inspect||self.probe.is_some(){self.activate(A::Dismiss);}
            else if self.app.work.standalone{return true;}
            else if self.screen==0&&self.detail&&!self.app.work.active {self.activate(A::Return);}
            else if self.screen!=0 {self.activate(A::Tab(0));}
            else {self.activate(A::Home);}
            return true;
        }
        if self.app.work.active || self.inspect || self.probe.is_some() || self.screen!=0 || self.detail
            || self.sys.shade>0. || self.app.trackers.iter().any(|(_,t)|t.active()){return false;}
        let action=match key.code {
            KeyCode::ArrowRight=>A::Activate(true),
            KeyCode::ArrowLeft=>A::Activate(false),
            KeyCode::Enter=>A::Open,
            KeyCode::ArrowUp|KeyCode::ArrowDown=>{
                let visible:Vec<_>=self.app.hits.iter().filter_map(|(a,_)|match a{
                    A::Pick(i)=>Some(*i),_=>None,
                }).collect();
                let Some(&first)=visible.first() else{return false;};
                let index=visible.iter().position(|&i|Some(i)==self.primary);
                match (key.code,index){
                    (_,None)=>A::Pick(first),
                    (KeyCode::ArrowDown,Some(i)) if i+1<visible.len()=>A::Pick(visible[i+1]),
                    (KeyCode::ArrowUp,Some(i)) if i>0=>A::Pick(visible[i-1]),
                    _=>A::Scroll(key.code==KeyCode::ArrowDown),
                }
            }
            _=>return false,
        };
        if !self.app.hits.iter().any(|(a,_)|*a==action){return false;}
        self.activate(action);
        true
    }
    fn paint(&mut self,cx:&mut PanelCx<'_,PageSpec>,now:u64){
        if self.sys.advance(now){cx.out.request_frame();}
        if cx.rect.width<=0.||cx.rect.height<=0.{return;}
        self.frame(cx,now);
        self.tag_captures();
    }
}

impl Human{
    fn drop_zone(r:Rect,p:(f64,f64))->Option<usize>{
        let (x,y)=((p.0-r.x)/r.width,(p.1-r.y)/r.height);
        if !(0.0..=1.0).contains(&x)||!(0.0..=1.0).contains(&y){return None;}
        Some(if y>0.72 {2}else if x<0.33{1}else if x>0.67{0}else{3})
    }
    fn drag(&mut self,a:Action,r:Rect,ev:Drag,area:Rect){
        let coord=|p:(f64,f64)|{
            let pct=|f:f64|(f*100.).round().clamp(0.,100.) as u32;
            [pct((p.0-r.x)/r.width),pct((r.bottom()-p.1)/r.height)]
        };
        match ev{
            Drag::Start{origin,..}=>{
                if a==A::Brush{
                    let [x,y]=coord(origin);
                    self.preview=Some([x,x,y,y]);
                }
                match a{
                    A::Frame(1|2)=>self.sys.begin(origin.1),
                    A::Frame(7)=>self.sys.set_brightness(r,origin),
                    A::Frame(0|11..=33)=>{
                        if let Some(l)=self.sim.layout(area){
                            let top=l.status_or_caption();
                            self.caption_delta=(top.center_x()-origin.0,top.center_y()-origin.1);
                            self.sim.press(area,top.center_x(),top.center_y());
                        }
                    }
                    A::Frame(_)=>{self.sim.press(area,origin.0,origin.1);}
                    _=>{}
                }
            }
            Drag::Move{pos,..}=>{
                match a{
                    A::Frame(1|2)=>self.sys.pull(pos.1,area.height),
                    A::Frame(7)=>self.sys.set_brightness(r,pos),
                    A::Frame(0|11..=33)=>self.sim.drag(area,pos.0+self.caption_delta.0,pos.1+self.caption_delta.1),
                    A::Frame(_)=>self.sim.drag(area,pos.0,pos.1),
                    _=>{}
                }
                if a==A::Brush{
                    let [x,y]=coord(pos);
                    if let Some(b)=&mut self.preview{b[1]=x;b[3]=y;}
                }
                if a==A::Reposition{self.pending_dock=Self::drop_zone(r,pos);}
                if a==A::Split{
                    if let Some(l)=self.sim.layout(area){
                        let (x,y,w,h)=self.panel_box(l);
                        let raw=if self.recipe.side==2{(pos.1-y)/h}else{(pos.0-x)/w};
                        let frac=if self.recipe.side==1{1.-raw}else{raw};
                        self.pending_ratio=Some((frac*100.).round().clamp(40.,60.) as u32);
                    }
                }
            }
            Drag::End{pos,..}=>{
                self.app.block_click=true;
                if matches!(a,A::Frame(_)){
                    match a{
                        A::Frame(1|2)=>self.sys.slide(self.sys.shade>=0.33),
                        A::Frame(7)=>self.sys.set_brightness(r,pos),
                        A::Frame(0|11..=33)=>self.sim.release(area,pos.0+self.caption_delta.0,pos.1+self.caption_delta.1),
                        _=>self.sim.release(area,pos.0,pos.1),
                    }
                    self.record(a);
                }else if a==A::Reposition{
                    self.pending_dock=None;
                    if let Some(zone)=Self::drop_zone(r,pos){self.activate(A::Dock(zone));}
                }else if a==A::Home{self.activate(a);}
                else if a==A::Brush{
                    if let Some([x,_,y,_])=self.preview.take(){
                        let [u,v]=coord(pos);
                        self.bounds=Some([x.min(u),x.max(u),y.min(v),y.max(v)]);
                        self.activate(a);
                    }
                }else if let Some(n)=self.pending_ratio.take(){
                    if self.recipe.portion!=n {self.remember();self.recipe.portion=n;self.record(a);}
                }
            }
        }
    }
}
