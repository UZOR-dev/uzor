use super::*;
use uzor_framework::widgets::simulator::{Layout,Skin};

const PAPER:&str="#ffffff";

// Draw a falloff along the outside edge. Full translucent fills under a large
// opaque window would blend millions of invisible pixels on every pointer move.
fn shadow(d:&mut Draw<'_>,r:Rect,radius:f64,offset:f64){
    d.c.save();
    for (i,color) in ["#080c2056","#080c204a","#080c203d","#080c202e","#080c201f","#080c200d"].iter().enumerate(){
        // Extend the innermost ring inward to meet both rounded lower corners.
        let overlap=if i==0{offset}else{0.};
        d.c.set_stroke_width(2.+overlap);
        let spread=(2*i+1) as f64-overlap/2.;
        let q=r.inset(-spread);
        d.c.set_stroke_color(color);
        d.c.stroke_rounded_rect(q.x,q.y+offset,q.width,q.height,(radius+spread).max(0.));
    }
    d.c.restore();
}
const CAP:&str="#20213d";
const NAMES:[&str;6]=["Весь набор","Отбор рамкой","По времени","Выбор строки","Первоисточник","Возврат"];
const POLICIES:[&str;4]=["График","По фокусу","Общие","Локально"];
const PLACES:[&str;4]=["Справа","Слева","Снизу","Вкладка"];

pub(super) fn clear(d:&mut Draw<'_>,a:A,r:Rect,title:&str,color:&str){
    if d.hit(a,r.x,r.y,r.width,r.height){d.rect("#948aca44",r.x,r.y,r.width,r.height,6.);}
    d.mid(title,r.center_x(),r.center_y(),14,color);
}
fn launch(page:&Human,d:&mut Draw<'_>,i:usize,x:f64,y:f64,w:f64,s:f64,active:bool){
    let hot=d.hit(A::Launch(i),x-w/2.,y-4.,w,s+30.);
    let side=if hot{s+4.}else{s};
    page.app_mark(d,i,x-side/2.,y+s-side,side);
    if w>=72.{
        d.mid(APPS[i].1,x,y+s+17.,if i==MARKET{11}else{13},"#17132f");
        d.mid(APPS[i].1,x,y+s+16.,if i==MARKET{11}else{13},PAPER);
    }
    if active{d.rect("#ffe0a6",x-6.,y+s+28.,12.,3.,1.5);}
}

impl Human {
    fn button(&self,d:&mut Draw<'_>,a:A,r:Rect,text:&str,on:bool){
        let hot=d.hit(a,r.x,r.y,r.width,r.height);
        let p=self.sys.palette();
        d.rect(if on{p.action}else if hot{p.hover}else{p.card},r.x,r.y,r.width,r.height,7.);
        d.mid(text,r.center_x(),r.center_y(),if r.width<83.{13}else{14},if on{PAPER}else{p.ink});
    }
    fn colors(&self)->[&'static str;7]{
        let p=self.sys.palette();
        [p.ink,p.sub,p.base,p.card,p.rule,p.accent,if p.dark{"#71d8c6"}else{"#0d786f"}]
    }
    pub(super) fn bottom_browser(&self)->bool{self.recipe.web&&self.recipe.os==3&&!self.recipe.rotated&&self.recipe.device!=1}
    pub(super) fn label(&self,a:A)->String{
        match a{
            A::Weather=>"Погода".into(),A::Status=>"Быстрые настройки и оформление".into(),A::Tray=>"Скрытые значки".into(),
            A::Forecast(i)=>format!("Прогноз на {}",desktop::HOURS[i].0),
            A::Widget=>self.label(A::AppWidget(self.guest.product.index())),
            A::AppWidget(HQ)=>"Мультивиджет".into(),
            A::AppWidget(i)=>format!("Виджет · {}",APPS[i].1),A::WidgetItem(i)=>self.guest.item(i),
            A::Raise(_)=>"Показать окно Мультиаппа".into(),A::Guest=>self.guest.product.name().into(),A::WidgetDismiss=>"Скрыть виджеты".into(),
            A::Work(op)=>op.label(&self.app.work),
            A::Os(i)=>OS_NAMES[i].into(),
            A::Quick(i)=>system::LABEL[i].into(),
            A::Theme(i)=>system::THEME_LABEL[i].into(),
            A::Channel(i)=>["Все","Экран","Задача","Система"][i].into(),
            A::Launch(HQ)|A::Shortcut(HQ)|A::Tab(HQ)=>"Мультиапп · Hatchery, MyLittleChart, Mirage и Журнал".into(),
            A::Launch(i)|A::Shortcut(i)|A::Tab(i)=>APPS[i].1.into(),
            A::Pick(i)=>format!("{}, {} МБ, {} с",self.app.jobs[i].id,self.app.jobs[i].mb,self.app.jobs[i].seconds),
            A::Mode(i)=>format!("{} {}",DESKS[i],POLICIES[i]),
            A::Dock(i)=>PLACES[i].into(),
            A::Step(n)=>NAMES[n].into(),
            A::Device(i)=>format!("{} {} × {}",PROFILES[i].0,PROFILES[i].1,PROFILES[i].2),
            _=>match a{
                A::Console=>"Терминал F12",A::Pause=>"Пауза или запись",A::Wipe=>"Очистить журнал",
                A::Menu=>"Меню приложений",A::Outside(_)=>"Скрыть меню",A::NavBack=>"Назад",A::Recents=>"Последнее приложение",
                A::Brush=>"Отбор по объёму и времени",A::Preset=>"Отобрать 40–70 МБ, 30–60 с",
                A::Frame(1)=>"Строка состояния",A::Frame(2)=>"Шторка",A::Frame(0|11..=33)=>"Заголовок окна",
                A::Frame(7)=>"Яркость",A::Frame(8)=>"Свернуть",A::Frame(9)=>"Развернуть или восстановить",
                A::Frame(10)=>"Закрыть окно",A::Frame(_)=>"Размер окна",
                A::Reposition=>"Поменять положение таблицы или открыть результат",A::Refresh=>"Обновить представление",A::Clear=>"Снять отбор",A::Split=>"Доля графика",
                A::Home=>"Домой",A::Return=>"К таблице",A::Back|A::AppBack=>"Назад",A::Forward=>"Вперёд",
                A::Open=>"Открыть источник",A::Reload=>"Начать сначала",A::ExitWeb=>"В приложение",
                A::Rotate=>"Повернуть",A::Switcher=>"Устройство",A::Controls=>"Сторона кнопок",
                A::Activate(true)=>"Таблица",A::Activate(false)=>"График",A::Configure=>"Настроить",
                A::Binding=>if self.recipe.filter{"Подсветить"}else{"Отобрать"},A::Undo=>"Отменить",
                A::Sort=>if self.desc{"По коду"}else{"По времени"},A::Scroll(true)=>"Следующая строка",
                A::Scroll(false)=>"Предыдущая строка",A::Save=>"Сохранить",A::Load=>"Восстановить",
                A::Inspect=>"Указать объект",A::Dismiss=>"Закрыть",_=>unreachable!(),
            }.into(),
        }
    }
    pub(super) fn device_area(&self,b:Rect)->Rect{
        let (left,top,right,bottom)=match self.recipe.os{
            0=>(8.,8.,8.,62.),
            1=>(10.,39.,10.,102.),
            2=>(70.,39.,8.,8.),
            _=>return b.inset(12.),
        };
        Rect::new(b.x+left,b.y+top,(b.width-left-right).max(1.),(b.height-top-bottom).max(1.))
    }
    pub(super) fn top(&self)->f64{if self.recipe.web{
            if self.recipe.rotated&&self.recipe.device>1{44.}else{84.}
        }else{0.}}
    pub(super) fn panel_box(&self,l:Layout)->(f64,f64,f64,f64){
        let s=l.scale;
        let y=if self.bottom_browser(){52.*s}else{(self.top()+52.)*s};
        (l.screen.x,l.screen.y+y,l.screen.width,l.screen.height-(91.+self.top())*s)
    }
    pub(super) fn draw(&self,c:&mut dyn RenderContext,b:Rect)->Vec<(A,Rect)>{
        self.guest.cover.set(None);
        let mobile=self.recipe.device!=0;
        let (w,h)=(b.width,b.height);
        c.save();c.clip_rect(b.x,b.y,w,h);
        let mut d:Draw=Surface{c,x:b.x,y:b.y,scale:1.,hot:self.app.hot,hits:vec![],geometry:None};
        d.c.save();d.c.translate(b.x,b.y);
        if self.app.work.standalone{
            if self.screen==3{self.terminal(&mut d,w,h,0.);}else{self.app.work_view(&mut d,w,h,0.,false);}
            d.c.restore();d.c.restore();
            return d.hits;
        }
        if mobile{
            d.c.begin_path();d.c.rect(0.,0.,w,h);
            d.c.fill_radial_gradient(w*0.52,h*0.59,w.max(h)*0.63,&[(0.,"#453956"),(0.6,"#201e34"),(1.,"#0a0c1a")],0.,0.,w,h);
        }else{
            self.desktop(&mut d,w,h);
        }
        d.c.restore();

        if self.guest_window(){
            self.workspace_window(&mut d,b);
        }else if mobile||self.screen!=HOME{
            let area=self.device_area(b);
            let name=if mobile{""}else if self.recipe.web{"Обзор  /  uzor.local"}else{APPS[self.screen].1};
            let p=self.sys.palette();
            let (chrome,ink,frame)=match self.recipe.os{
                0..=2 if self.sys.theme!=0=>(p.bar,p.ink,p.rule),
                0=>("#f0f3f9","#172133","#bec8d2"),
                1=>("#edecf1","#191821","#cccbd1"),
                2=>("#302e34","#f8f6fc","#363037"),
                3=>("#0a0a11","#ffffff","#87848c"),
                4=>("#12161e","#ffffff","#646c75"),
                _=>("#161923","#ffffff","#40424e"),
            };
            let (frame,chrome,ink,name)=if self.custom_title(){
                if self.app.work.doc.style[0]==3{("#191a20","#191a20","#f5f5f5","")}
                else if self.app.work.doc.style[0]==2{("#15213b60","#192443a6","#ffffff","")}
                else{("#151b29","#151b29","#f4f6fb","")}
            }else{(frame,chrome,ink,if !mobile&&self.app.work.active&&self.screen==0&&!self.recipe.web{if self.app.work.edit{"Uzor Boring"}else{&self.app.work.doc.name[..]}}else{name})};
            let skin=Skin{frame,chrome,ink,glass:if mobile{"#030309"}else{p.base},accent:if mobile{
                if self.sys.flags[3]{"#ffcc42"}else{"#e6f4f4"}
            }else if !self.custom_title()&&self.recipe.os==0&&self.sys.theme!=1{"#192437"}else{"#fc7056"},title:name};
            if let Some(l)=self.sim.layout(area){
                shadow(&mut d,l.body,l.radius,6.);
                d.geometry=Some(l.screen);
                let s=l.scale;
                let mut top=l.status_or_caption();
                if mobile {
                    d.hits.push((A::Frame(1),top));
                    if self.sys.shade==0.&&self.sys.goal==0. {
                        let r=l.home_strip();
                        if self.recipe.os==4{
                            for (i,key) in [A::NavBack,A::Home,A::Recents].into_iter().enumerate(){
                                d.hits.push((key,Rect::new(r.x+r.width*i as f64/3.,r.y,r.width/3.,r.height)));
                            }
                        }else{d.hits.push((A::Home,r));}
                    }
                    // Machined side keys and a contact shadow belong to the device.
                    let r=l.body;
                    for (left,dy,len) in [(true,0.19,40.),(true,0.28,40.),(false,0.23,63.)]{
                        let x=if left{r.x-2.*s}else{r.right()-s};
                        art::wash(&mut d,Rect::new(x,r.y+dy*r.height,3.*s,len*s),s,"#a4a4b9","#39384e");
                    }
                }else{
                    for (hit,button) in l.caption_controls(){
                        let n=match hit{Hit::Minimize=>8,Hit::Maximize=>9,_=>10};
                        d.hits.push((A::Frame(n),button));
                        top.width-=button.width;
                        if self.recipe.left{top.x+=button.width;}
                    }
                    d.hits.push((A::Frame(0),top));
                }
                if !mobile&&self.sim.state()==State::Normal{
                    let r=l.body;
                    let edge=5.*s;
                    for (i,area) in [Rect::new(r.x,r.y,r.width,edge),Rect::new(r.x,r.bottom()-edge,r.width,edge),
                        Rect::new(r.x,r.y+edge,edge,r.height-2.*edge),Rect::new(r.right()-edge,r.y+edge,edge,r.height-2.*edge)].into_iter().enumerate(){
                        d.hits.push((A::Frame(3+i as u8),area));
                    }
                }
            }
            let mut inside=vec![];
            self.sim.paint(d.c,area,&skin,|ctx,l|{
                ctx.translate(l.screen.x,l.screen.y);ctx.scale(l.scale,l.scale);
                let (w,h)=l.viewport();
                let mut inner:Draw=Surface{c:ctx,x:l.screen.x,y:l.screen.y,scale:l.scale,hot:self.app.hot,hits:vec![],geometry:None};
                inner.rect(self.colors()[2],0.,0.,w,h,0.);
                if self.screen==HOME {self.launcher(&mut inner,w,h);}
                else {self.window(&mut inner,w,h);}
                if mobile{
                    let alpha=(1.-self.sys.brightness)*0.75+if self.sys.flags[3]{0.13}else{0.};
                    if alpha>0.{
                        inner.c.set_fill_color_alpha("#08091c",alpha);
                        inner.c.fill_rect(0.,0.,w,h);
                    }
                    if self.sys.shade>0.||self.sys.goal>0.{
                        inner.hits.clear();
                        self.quick_settings(&mut inner,w,h);
                    }
                }
                inside=inner.hits;
            });
            if let Some(l)=self.sim.layout(area){
                self.chrome_detail(&mut d,l);
                if self.custom_title(){self.app.title_tools(&mut d,l.scale);}
            }
            d.hits.extend(inside);
        }
        if self.sys.menu&&!mobile {self.menu(&mut d,w,h);}
        let peer=self.guest.peer();
        if self.screen==HQ && peer.is_object(){
            let id=&peer["identity"];
            let short=|v:&Value,n|v.as_str().unwrap_or("—").chars().take(n).collect::<String>();
            let (line,detail,ink)=if peer["failed"]==true{
                ("Гость недоступен".to_string(),short(&peer["reason"],62),"#ffae85")
            }else if peer["kind"]=="html-prototype"{
                ("HTML · прототип".to_string(),short(&peer["document"],36),"#ffd284")
            }else if peer["ready"]==true{
                (format!("{} · {} · {}",short(&id["kind"],10),short(&id["product"],16),short(&id["renderer"],12)),
                    format!("pin OK   rev {}   dirty {}   build {}",short(&id["revision"],8),short(&id["dirty_fingerprint"],7),
                        short(&id["build_id"],10)),"#96edce")
            }else{
                ("Ожидание гостя".into(),format!("{} мс · часы остановлены",peer["waiting_ms"].as_u64().unwrap_or(0)),"#b8daff")
            };
            if let Some((r,_))=self.guest.view.get(){
                // Keep identity outside the app whenever the simulator has a
                // gutter. Guest observations and images never include it.
                let side=b.right()-r.right();
                let width=if side>=340. {side.min(400.)-22.} else {r.width.min(404.)-12.};
                if r.y-b.y>=31. && r.width>=610.{
                    d.rect("#111c2c",r.x,r.y-29.,610.,25.,5.);
                    d.label(&line,r.x+10.,r.y-16.,12,ink);
                    d.label(&detail,r.x+268.,r.y-16.,12,PAPER);
                }else{
                    let y=if side>=340.{r.y+12.}else{r.bottom()-47.};
                    let x=if side>=340.{r.right()+12.}else{r.right()-width-6.};
                    d.rect("#111c2c",x,y,width,40.,5.);
                    d.label(&line,x+8.,y+11.,12,ink);
                    d.label(&detail,x+8.,y+29.,11,PAPER);
                }
            }
        }
        if let Some(panel)=self.sys.panel.filter(|_|!mobile){self.system_panel(&mut d,b,panel);}
        if self.guest.popup&&!mobile{self.guest.flyout(&mut d,b);}
        if let Some((a,r))=self.probe{
            d.hits.clear();
            d.c.set_stroke_color("#ff923b");d.c.set_stroke_width(3.);
            d.c.stroke_rounded_rect(r.x,r.y,r.width,r.height,4.);
            d.dot("#ffe2a6",r.center_x(),r.center_y(),6.);
            if let Some(screen)=d.geometry{
                let rr=Rect::new(screen.x+5.,screen.bottom()-45.,screen.width-10.,40.);
                d.hits.push((A::Dismiss,rr));
                d.rect(CAP,rr.x,rr.y,rr.width,rr.height,9.);
                d.mid(&format!("{}  ·  {}×{}   ×",a.id(self),r.width.round(),r.height.round()),rr.center_x(),rr.center_y(),13,PAPER);
            }
        }
        d.c.restore();
        d.hits
    }
    fn launcher(&self,d:&mut Draw<'_>,w:f64,h:f64){
        if self.recipe.os==4 {self.android(d,w,h);return;}
        self.landscape(d,w,h);
        let short=h<455.;
        let top=h*0.14;
        if !short{
            d.mid("09:41",w/2.,top,if h<560.{52}else{78},PAPER);
            d.mid("Пятница, 18 декабря",w/2.,top+if h<560.{42.}else{62.},17,PAPER);
        }
        let start=if short{10.}else{(h*0.305).max(top+if h<560.{60.}else{90.})};
        let pitch=((h-start-29.)/3.).min(118.);
        let cell=(w/4.).min(108.);
        let side=(pitch-33.).min(cell-15.).clamp(22.,64.);
        for (j,i) in [HATCH,MARKET,OASIS,JOURNAL,0,2,3,5].into_iter().enumerate(){
            let x=w/2.+((j%4) as f64-1.5)*cell;
            launch(self,d,i,x,start+(j/4) as f64*pitch,cell,side,false);
        }
        let order=&[1,HQ,4,6];
        let cell=((w-24.)/order.len() as f64).min(105.);
        let width=cell*order.len() as f64;
        let x=(w-width)/2.;
        let y=h-side-53.;
        d.rect(if self.sys.theme==1{"#111116cd"}else if self.sys.theme==2{"#4e291baa"}else{"#090d28a8"},x-3.,y-11.,width+6.,side+47.,22.);
        d.c.set_stroke_width(1.);
        d.c.set_stroke_color("#e3e3ff52");
        d.c.stroke_rounded_rect(x-3.,y-11.,width+6.,side+47.,22.);
        for (j,&i) in order.iter().enumerate(){
            launch(self,d,i,x+(j as f64+0.5)*cell,y,cell,side,false);
        }
    }
    fn window(&self,d:&mut Draw<'_>,w:f64,h:f64){
        let web=self.recipe.web;
        let y=self.top();
        if w<285.||h-y<175.{
            d.mid("Расширь окно",w/2.,h/2.,15,self.colors()[0]);
            return;
        }
        let (y,h)=if self.bottom_browser(){
            let old=d.y;
            d.y+=(h-y)*d.scale;
            d.c.save();d.c.translate(0.,h-y);
            self.browser(d,w,y);
            d.c.restore();d.y=old;
            (0.,h-y)
        }else{
            if web{self.browser(d,w,y);}
            (y,h)
        };
        match self.screen{
            HQ=>self.workspace_view(d,w,h,y),
            0 if self.app.work.active=>self.app.work_view(d,w,h,y,false),
            0=>self.workspace(d,w,h,y),
            3=>self.terminal(d,w,h,y),
            _=>self.settings(d,w,h,y),
        }
    }

    // The guest owns the entire desktop window, including all of its title pixels.
    fn workspace_window(&self,d:&mut Draw<'_>,b:Rect){
        self.guest.background(d,self.device_area(b));
        let Some(l)=self.sim.layout(self.device_area(b)) else{return;};
        let r=l.body;
        let k=l.scale;
        let (w,h)=(r.width/k,r.height/k);
        d.geometry=Some(r);
        let radius=if self.sim.state()==State::Maximized{0.}else{8.*k};
        shadow(d,r,radius,5.);
        d.c.save();
        d.c.begin_path();d.c.rounded_rect(r.x,r.y,r.width,r.height,radius);d.c.clip();
        d.c.translate(r.x,r.y);d.c.scale(k,k);
        let mut inner:Draw=Surface{c:d.c,x:r.x,y:r.y,scale:k,hot:d.hot,hits:vec![],geometry:None};
        self.workspace_view(&mut inner,w,h,0.);
        d.hits.extend(inner.hits);
        d.c.restore();
        // Keep the command map on the same logical rectangles as FloatingControls::tray.
        let controls=uzor_framework::FloatingControls::tray(Default::default());
        let keys=controls.buttons(Rect::new(0.,0.,w,h));
        let end=keys.iter().map(|(_,b)|b.x).fold(w,f64::min);
        let project=|b:Rect|Rect::new(r.x+b.x*k,r.y+b.y*k,b.width*k,b.height*k);
        for (i,(_,button)) in keys.into_iter().enumerate(){
            let button=project(button);
            d.hits.push((A::Frame(8+i as u8),button));
            if cfg!(target_arch="wasm32")||!self.guest.linked()||self.guest.product.peer(){
                let hover=self.app.hot==Some(A::Frame(8+i as u8));
                d.rect(if hover&&i==2{"#c42b1c"}else if hover{"#ffffff29"}else{"#00000022"},
                    button.x,button.y,button.width,button.height,0.);
                d.mid(["−","□","×"][i],button.center_x(),button.center_y(),(16.*k).round().max(7.) as i32,if hover{PAPER}else{"#e6e9ed"});
            }
        }
        // Expose an empty grip in the sidebar. The app handles its other drag regions.
        let grip=(end-110.).clamp(0.,148.);
        if self.guest.product.peer()&&w>440.{
            d.hits.push((A::Frame(0),project(Rect::new(end-76.,5.,76.,24.))));
        }
        if self.guest.has_sidebar()&&grip>8.&&w>620.{d.hits.push((A::Frame(0),project(Rect::new(5.,5.,grip,31.))));}
        if self.sim.state()==State::Normal{
            let edge=4.*k;
            for (i,area) in [Rect::new(r.x,r.y,r.width,edge),Rect::new(r.x,r.bottom()-edge,r.width,edge),
                Rect::new(r.x,r.y+edge,edge,r.height-2.*edge),Rect::new(r.right()-edge,r.y+edge,edge,r.height-2.*edge)].into_iter().enumerate(){
                d.hits.push((A::Frame(3+i as u8),area));
            }
        }
    }

    fn workspace_view(&self,d:&mut Draw<'_>,w:f64,h:f64,y:f64){
        let view=Rect::new(d.x,d.y+y*d.scale,w*d.scale,(h-y)*d.scale);
        let active=self.sys.shade==0.&&self.sys.goal==0.&&self.probe.is_none();
        d.rect("#121212",0.,y,w,h-y,0.);
        if self.guest.failed{d.mid("Приложение недоступно",w/2.,(y+h)/2.,16,PAPER);}
        if active{d.hits.push((A::Guest,view));}
        d.c.save();d.c.translate(0.,y);d.c.clip_rect(0.,0.,w,h-y);
        self.guest.paint(d.c,view,d.scale,active);
        d.c.restore();
    }

    fn browser(&self,d:&mut Draw<'_>,w:f64,height:f64){
        let chrome=match self.recipe.os{0=>"#d5e4f6",1|3=>"#dedee4",2=>"#63606b",_=>"#c7e5df"};
        d.rect(if self.sys.theme!=0{self.sys.palette().bar}else{chrome},0.,0.,w,height,0.);
        let flat=height<60.;
        let count=if w<550.||flat{3}else{5};
        let space=if flat{w*0.50}else{w-44.};
        let slot=space/count as f64;
        let tabs=if self.screen==HQ||self.app.work.active{[0,1,self.guest.product.index(),3,6]}else{[0,1,2,3,6]};
        for (j,&k) in tabs.iter().take(count).enumerate(){
            let x=4.+j as f64*slot;
            let selected=if self.screen==0&&self.app.work.active{k==usize::from(self.app.work.edit)}
                else if self.screen==HQ{k==self.guest.product.index()}
                else{self.screen==k || (k==1&&self.screen==5)};
            if selected{
                d.rect(self.colors()[3],x,5.,slot-2.,39.,9.);
                d.rect(self.colors()[3],x,30.,slot-2.,14.,0.);
            }
            if slot>138.{self.app_mark(d,k,x+10.,13.,20.);}
            clear(d,A::Tab(k),Rect::new(x,5.,slot-2.,36.),if !self.app.work.active&&k==1{"Сборка"}else{APPS[k].1},if selected{self.colors()[5]}else{self.colors()[0]});
        }
        clear(d,A::ExitWeb,Rect::new(w-40.,4.,36.,36.),"×",self.colors()[0]);
        let x=if flat{space+6.}else{0.};
        let y=height-42.;
        let right=if flat{w-46.}else{w-7.};
        if !flat {d.rect(self.colors()[3],0.,y,w,42.,0.);}
        for (i,(a,sign,enabled)) in [(A::Back,"←",self.screen!=0||self.detail||self.app.work.overlay!=Overlay::None),
            (A::Forward,"→",self.screen==0&&self.forward)].into_iter().enumerate(){
            let rr=Rect::new(x+3.+i as f64*38.,y+3.,36.,35.);
            if enabled{clear(d,a,rr,sign,self.colors()[0]);}
            else{d.mid(sign,rr.center_x(),rr.center_y(),16,"#a5a7bb");}
        }
        let url=if self.screen==HQ{format!("uzor.local/{}",if self.guest.product==Product::Multi{"hq"}else{self.guest.product.id()})}else if self.screen==0&&self.app.work.active{if self.app.work.edit{"uzor.local/boring"}else{"uzor.local/app"}.into()}else if self.screen==0&&self.detail{
            format!("uzor.local/jobs/{}",self.primary.map_or("",|i|self.app.jobs[i].id.as_str()))
        }else{format!("uzor.local/{}",APPS[self.screen].0)};
        d.rect(self.sys.palette().control,x+82.,y+5.,right-x-82.,32.,if matches!(self.recipe.os,1|3){8.}else{16.});
        if self.recipe.os==1||self.recipe.os==3{
            d.mid(&url,(right+x+48.)/2.,y+21.,13,self.colors()[1]);
        }else{d.label(&url,x+94.,y+21.,13,self.colors()[1]);}
        let rr=Rect::new(right-35.,y+3.,34.,35.);
        if d.hit(A::Refresh,rr.x,rr.y,rr.width,rr.height){d.rect("#dad6f2",rr.x,rr.y,rr.width,rr.height,16.);}
        let (u,v)=(rr.center_x(),rr.center_y());
        d.c.set_stroke_color(self.colors()[5]);d.c.set_stroke_width(1.7);
        d.c.begin_path();d.c.arc(u,v,6.6,0.35,5.84);d.c.stroke();
        d.path(self.colors()[5],&[(u+1.,v-2.),(u+7.,v-2.),(u+7.,v-8.)],1.7);
        d.rect(self.colors()[4],0.,height-1.,w,1.,0.);
    }

    fn workspace(&self,d:&mut Draw<'_>,w:f64,h:f64,y:f64){
        self.compose(d,w,h,y,self.recipe.side);
    }
    fn compose(&self,d:&mut Draw<'_>,w:f64,h:f64,y:f64,side:usize){
        let wide=w>=680.&&h-y>=355.&&side!=3&&(side!=2||h-y>=490.);
        let bar=y+52.;
        let height=h-bar-39.;
        d.rect(self.colors()[3],0.,y,w,52.,0.);
        d.rect(self.colors()[4],0.,bar-1.,w,1.,0.);
        if self.recipe.web{
            if wide{d.label("Длительность заданий",17.,y+26.,18,self.colors()[0]);}
            else{d.label("Задания",14.,y+26.,16,self.colors()[0]);}
        }else{
            clear(d,A::Configure,Rect::new(4.,y+6.,72.,39.),"Сборка",self.colors()[5]);
            if wide{d.label("Длительность заданий",108.,y+26.,18,self.colors()[0]);}
        }
        if self.detail{
            if let Some(i)=self.primary{
                let j=&self.app.jobs[i];
                let mid=bar+height/2.;
                self.button(d,A::Return,Rect::new(w-150.,y+8.,140.,36.),"К таблице",true);
                let region=(w-38.).min(520.);
                let x=(w-region)/2.;
                if height>=220.{
                    d.label("ИСТОЧНИК",x,mid-96.,12,self.colors()[1]);
                    d.label(&format!("jobs   /   строка {}",i+1),x,mid-66.,19,self.colors()[0]);
                    d.rect(self.colors()[4],x,mid-40.,region,1.,0.);
                    d.label(&j.id,x,mid-6.,28,self.colors()[5]);
                    for (n,title,value) in [(0,"Объём, МБ",j.mb),(1,"Время, с",j.seconds)] {
                        let u=x+region*(0.39+n as f64*0.36);
                        d.label(title,u,mid-15.,13,self.colors()[1]);
                        d.label(&value.to_string(),u,mid+11.,22,self.colors()[0]);
                    }
                    d.rect(self.colors()[4],x,mid+43.,region,1.,0.);
                    d.label(if self.chosen(i){"Входит в выборку"}else{"Вне рамки"},x,mid+70.,15,self.colors()[6]);
                    for (k,v) in self.app.jobs.iter().enumerate(){
                        let n=self.app.jobs.len() as f64;
                        let bw=region/n;
                        let bh=v.seconds as f64*0.01*((height-194.)*0.42).min(82.);
                        let base=mid+height*0.47;
                        d.rect(if k==i{"#ed814d"}else if self.chosen(k){self.colors()[6]}else{self.colors()[4]},x+k as f64*bw,base-bh,(bw-2.).max(1.),bh,2.);
                    }
                }else{
                    d.mid(&format!("{}   ·   {} МБ   ·   {} с",j.id,j.mb,j.seconds),w/2.,mid,22,self.colors()[0]);
                }
            }
        }else{
            let local=self.recipe.mode==3;
            let tools=self.active_rows&&(self.recipe.mode!=0||!wide);
            if !local{
                if wide{d.end(if tools{"Таблица"}else{"График"},w-222.,y+26.,14,self.colors()[5]);}
                self.tools(d,w-8.,y+8.,tools);
            }
            if wide{
                let p=self.pending_ratio.unwrap_or(self.recipe.portion) as f64/100.;
                let (plot,rows,split)=match side{
                    1=>{let s=w*(1.-p);(Rect::new(s+6.,bar,w-s-6.,height),Rect::new(0.,bar,s-6.,height),Rect::new(s-6.,bar,12.,height))}
                    2=>{let s=height*p;(Rect::new(0.,bar,w,s-6.),Rect::new(0.,bar+s+6.,w,height-s-6.),Rect::new(0.,bar+s-6.,w,12.))}
                    _=>{let s=w*p;(Rect::new(0.,bar,s-6.,height),Rect::new(s+6.,bar,w-s-6.,height),Rect::new(s-6.,bar,12.,height))}
                };
                self.pane(d,plot,false,local);
                self.pane(d,rows,true,local);
                let hot=d.hit(A::Split,split.x,split.y,split.width,split.height);
                let clr=if hot||self.pending_ratio.is_some(){self.colors()[5]}else{"#a6a8c0"};
                if side==2{d.rect(clr,split.center_x()-24.,split.center_y()-2.,48.,4.,2.);}
                else{d.rect(clr,split.center_x()-2.,split.center_y()-24.,4.,48.,2.);}
            }else{
                self.pane(d,Rect::new(0.,bar,w,height),self.active_rows,local);
                clear(d,A::Activate(!self.active_rows),Rect::new(w-104.,h-37.,100.,35.),if self.active_rows{"← График"}else{"Таблица →"},self.colors()[5]);
            }
        }
        let (n,mb,seconds)=self.summary();
        let summary=if w<390.{format!("{n}/{}  ·  {mb} МБ  ·  {seconds} с",self.app.jobs.len())}
            else{format!("{n}/{}    ·    {mb} МБ    ·    {seconds} с",self.app.jobs.len())};
        d.label(&summary,11.,h-20.,if w<390.{12}else{14},self.colors()[0]);
        if wide{
            d.end(if self.inspect{"Выбери элемент для проверки"}else if self.recipe.filter{"Рамка → отбор строк"}else{"Рамка → подсветка"},w-16.,h-20.,14,self.colors()[5]);
        }
        if self.inspect{d.rect("#ff9a42",0.,h-4.,w,4.,0.);}
    }

    fn tools(&self,d:&mut Draw<'_>,end:f64,y:f64,rows:bool){
        if rows{
            self.button(d,A::Sort,Rect::new(end-178.,y,88.,34.),if self.desc{"По коду"}else{"Время ↓"},false);
            if self.primary.is_some(){self.button(d,A::Open,Rect::new(end-86.,y,86.,34.),"Открыть",true);}
            else {d.mid("Открыть",end-43.,y+17.,13,"#9496aa");}
        }else{
            self.button(d,A::Preset,Rect::new(end-177.,y,103.,34.),"Рамка X × Y",self.bounds==Some(SAMPLE));
            self.button(d,A::Clear,Rect::new(end-70.,y,70.,34.),"Снять",false);
        }
    }

    fn pane(&self,d:&mut Draw<'_>,r:Rect,rows:bool,local:bool){
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        let side=rows&&self.recipe.mode<2;
        d.rect(if side{self.sys.palette().control}else{self.colors()[3]},x,y,w,h,0.);
        let active=rows==self.active_rows;
        if active{d.rect(self.colors()[5],x,y,w,2.,0.);}
        clear(d,A::Activate(rows),Rect::new(x+2.,y+4.,79.,36.),if rows{"Таблица"}else{"График"},if active{self.colors()[5]}else{self.colors()[0]});
        if local{self.tools(d,r.right()-6.,y+5.,rows);}
        else if rows&&self.recipe.mode==0&&!d.hits.iter().any(|(a,_)|*a==A::Sort){
            self.tools(d,r.right()-6.,y+5.,true);
        }else if rows{
            d.end("МБ",x+w*0.41,y+22.,13,self.colors()[1]);
            d.end(if self.desc{"секунды ↓"}else{"секунды"},r.right()-16.,y+22.,13,self.colors()[1]);
        }else{
            d.end("МБ   ×   секунды",r.right()-16.,y+22.,13,self.colors()[1]);
        }
        if rows{
            let list=self.rows();
            let row_h=if h<119.{(h-78.).max(18.)}else{36.};
            let count=(((h-78.)/row_h).floor() as usize).max(1);
            let start=self.scroll.min(list.len().saturating_sub(1));
            if list.is_empty(){d.mid("Нет совпадений",r.center_x(),y+64.,15,self.colors()[1]);}
            for (j,&i) in list.iter().skip(start).take(count).enumerate(){
                let v=y+45.+j as f64*row_h;
                let cy=v+(row_h-2.)/2.;
                let job=&self.app.jobs[i];
                let primary=self.primary==Some(i);
                let hot=d.hit(A::Pick(i),x+4.,v,w-8.,row_h-2.);
                let picked=self.chosen(i)&&self.bounds.is_some();
                let color=if primary&&self.sys.theme==1{"#ffcb94"}else if primary{"#c2542c"}else if picked{self.colors()[6]}else{self.colors()[1]};
                d.rect(if self.sys.theme==1{
                    if primary{"#6c4137"}else if hot{"#453960"}else if picked{"#1d4546"}else{self.colors()[2]}
                }else if primary{"#ffebda"}else if hot{"#e6e1fa"}else if picked{"#def5ed"}else{self.colors()[2]},x+5.,v,w-10.,row_h-2.,4.);
                d.label(&job.id,x+18.,cy,15,color);
                d.end(&job.mb.to_string(),x+w*0.41,cy,15,self.colors()[0]);
                d.rect(color,x+w*0.48,cy-3.,(w*0.5-54.)*job.seconds as f64/100.,6.,3.);
                d.end(&job.seconds.to_string(),r.right()-19.,cy,15,self.colors()[0]);
            }
            // Spare space becomes a live view of the same selection, with a working brush.
            let used=45.+list.len().max(1) as f64*row_h;
            if h-used>218. && !d.hits.iter().any(|(a,_)|*a==A::Brush){
                let sub=Rect::new(x,y+used+15.,w,h-used-15.);
                d.rect(self.colors()[4],sub.x+12.,sub.y,sub.width-24.,1.,0.);
                d.label("Распределение",x+15.,sub.y+21.,15,self.colors()[0]);
                d.end("МБ   ×   секунды",r.right()-16.,sub.y+21.,13,self.colors()[1]);
                self.scatter(d,sub);
            }
            if start>0{clear(d,A::Scroll(false),Rect::new(x+5.,r.bottom()-32.,89.,31.),"↑ Раньше",self.colors()[5]);}
            if start+count<list.len(){clear(d,A::Scroll(true),Rect::new(r.right()-101.,r.bottom()-32.,96.,31.),"Дальше ↓",self.colors()[5]);}
            return;
        }

        self.scatter(d,r);
    }

    fn scatter(&self,d:&mut Draw<'_>,r:Rect){
        self.app.scatter_data(d,r,A::Brush,self.preview,self.bounds,self.primary);
    }

    fn builder(&self,d:&mut Draw<'_>,w:f64,top:f64,space:f64){
        let full=w>=750. && space>=340.;
        let tiled=space>=425.&&w>=302.;
        let span=(w-32.).min(1090.);
        let left=(w-span)/2.;
        let width=if full{(span*0.4).min(390.)}else{span.min(630.)};
        let x=if full{left+span-width}else{(w-width)/2.};
        let gap=if space<215.{4.}else{7.};
        let cols=if !full && (w>550.||space<245.){4}else{2};
        let labels=if full||tiled{28.}else{0.};
        let steps=(8/cols+2) as f64;
        let step=((space-2.*labels)/steps).min(if full{54.}else{47.});
        let height=steps*step+2.*labels;
        let start=top+if full{((space-height)/2.).max(0.)}else if tiled{(space-height-6.).min(266.)}else{0.};
        let cell=width/cols as f64;
        let r=self.recipe;
        let active=self.pending_dock.unwrap_or(r.side);
        let y=start+labels;
        let edge=y+step*(4/cols) as f64+labels;
        if labels>0.{
            d.label("Команды панелей",x,start+10.,15,self.colors()[0]);
            d.label("Положение таблицы",x,edge-17.,15,self.colors()[0]);
        }
        for i in 0..4 {
            let u=x+cell*(i%cols) as f64;
            let v=step*(i/cols) as f64;
            let name=if cell>=120.{format!("{} · {}",DESKS[i],POLICIES[i])}else{DESKS[i].into()};
            self.button(d,A::Mode(i),Rect::new(u,y+v,cell-gap,step-gap),&name,r.mode==i);
            self.button(d,A::Dock(i),Rect::new(u,edge+v,cell-gap,step-gap),PLACES[i],active==i);
        }
        let yy=edge+step*(4/cols) as f64;
        self.button(d,A::Binding,Rect::new(x,yy,width-gap,step-gap),
            if r.filter{"Рамка → отбор строк"}else{"Рамка → подсветка"},false);
        if !self.history.is_empty(){
            self.button(d,A::Undo,Rect::new(x,yy+step,width/2.-gap,step-gap),"Отменить",false);
        }
        self.button(d,A::Tab(5),Rect::new(x+width/2.,yy+step,width/2.-gap,step-gap),"Рецепты",false);
        if full||tiled {
            let pw=if full{x-left-28.}else{width-6.};
            let ph=if full{space-46.}else{start-top-38.};
            if ph<66.{return;}
            let px=if full{left}else{x};
            let py=top+3.;
            let s=((pw-16.)/780.).min((ph-16.)/510.);
            let rr=Rect::new(px,py,pw,ph);
            let hot=d.hit(A::Reposition,rr.x,rr.y,pw,ph);
            d.rect(if hot{self.colors()[5]}else{CAP},px,py,pw,ph,11.);
            let sw=(pw-16.)/s;
            let sh=(ph-16.)/s;
            d.c.save();
            d.c.translate(px+8.,py+8.);
            d.c.scale(s,s);
            d.c.clip_rect(0.,0.,sw,sh);
            let mut view=Surface{c:d.c,x:0.,y:0.,scale:1.,hot:None,hits:vec![],geometry:None};
            view.rect(self.colors()[2],0.,0.,sw,sh,0.);
            self.compose(&mut view,sw,sh,0.,active);
            d.c.restore();
            let title=if self.pending_dock.is_some(){PLACES[active]}
                else if pw>330.{"Перетащи таблицу к краю или в центр"}
                else{"К краю — панель, в центр — вкладка"};
            d.mid(title,px+pw/2.,py+ph+16.,13,self.colors()[5]);
        }
    }

    fn settings(&self,d:&mut Draw<'_>,w:f64,h:f64,y:f64){
        let wide=w>=595.;
        let short=h-y<390.;
        let width=(w-24.).min(660.);
        let x=(w-width)/2.;
        d.rect(self.colors()[3],0.,y,w,47.,0.);
        art::icon(d,self.screen,12.,y+8.,30.);
        d.label(APPS[self.screen].1,52.,y+23.,18,self.colors()[0]);
        clear(d,if self.recipe.web{A::AppBack}else{A::Back},Rect::new(w-127.,y+5.,121.,37.),if self.app.work.active{"К проекту  →"}else{"К заданиям  →"},self.colors()[5]);
        if !self.app.work.active{
            if wide{clear(d,A::Work(W::Resume),Rect::new(w-270.,y+5.,135.,37.),"Конструктор",self.colors()[5]);}
            else{d.hit(A::Work(W::Resume),4.,y+4.,40.,38.);}
        }
        let top=y+if short{51.}else{68.};
        let space=h-top-7.;
        let gap=if short{4.}else{8.};
        let r=self.recipe;
        match self.screen{
            1=>self.builder(d,w,top,space),
            2=>{
                let cols=if wide{2}else{1};
                let step=(space/(6/cols) as f64).min(98.);
                for (i,name) in NAMES.iter().enumerate(){
                    let cell=width/cols as f64;
                    let u=x+cell*(i%cols) as f64;
                    let v=top+step*(i/cols) as f64;
                    let hot=d.hit(A::Step(i),u,v,cell-gap,step-gap);
                    d.rect(if hot||self.step==Some(i){if self.sys.theme==1{"#403756"}else{"#e6defd"}}else{self.colors()[3]},u,v,cell-gap,step-gap,8.);
                    let mid=v+(step-gap)*0.5;
                    if step>54.{
                        d.rect(CAP,u+8.,mid-20.,62.,40.,4.);
                        for j in &self.app.jobs{
                            let clr=if i>0&&Boring::inside(j,SAMPLE){"#7cf4ce"}else{"#a396cc"};
                            d.dot(clr,u+11.+0.53*j.mb as f64,mid+16.-0.32*j.seconds as f64,1.6);
                        }
                        if i==4{d.rect("#ffe6bd",u+31.,mid-12.,31.,24.,3.);}
                    }
                    d.label(&format!("0{i}   {name}"),u+if step>54.{80.}else{10.},mid,15,self.colors()[0]);
                }
            }

            5=>{
                d.label(&format!("jobs    /    {} записей",self.app.jobs.len()),x,top+14.,17,self.colors()[0]);
                d.label("Вариант хранится в текущем сеансе",x,top+43.,14,self.colors()[1]);
                let cell=width/2.;
                self.button(d,A::Save,Rect::new(x,top+64.,cell-4.,38.),"Сохранить",true);
                if self.saved.is_some(){self.button(d,A::Load,Rect::new(x+cell,top+64.,cell,38.),"Вернуть",false);}
                if space>156.{self.button(d,A::Reload,Rect::new(x,top+115.,width,38.),"Начать задачу заново",false);}
            }
            _=>{
                let theme_h=if space>=370.{84.}else if space>=190.{49.}else{0.};
                if theme_h>0.{self.theme_picker(d,Rect::new(x,top,width-gap,theme_h-12.));}
                let top=top+theme_h;
                let space=space-theme_h;
                let choose_two=width<472.&&space>300.;
                let os_step=if short{(space/5.).min(40.)}else{50.};
                let os_height=os_step*if choose_two{2.}else{1.}+gap;
                for (i,name) in OS_NAMES.iter().enumerate(){
                    let per=if !choose_two{5}else if i<3{3}else{2};
                    let cw=width/per as f64;
                    let u=x+cw*if choose_two&&i>=3{(i-3) as f64}else{i as f64};
                    let v=top+if choose_two&&i>=3{os_step}else{0.};
                    self.button(d,A::Os(i),Rect::new(u,v,cw-gap,os_step-gap),name,r.os==i);
                }
                let space=space-os_height;
                let top=top+os_height;
                let cols=if wide||short{4}else{2};
                let cell=width/cols as f64;
                let lines=(8/cols+1) as f64;
                let step=(space/lines).min(76.);
                for (i,&(_,a,b)) in PROFILES.iter().enumerate(){
                    let u=x+cell*(i%cols) as f64;
                    let v=top+step*(i/cols) as f64;
                    let hot=d.hit(A::Device(i),u,v,cell-gap,step-gap);
                    d.rect(if i==r.device{self.sys.palette().action}else if hot{self.colors()[4]}else{self.colors()[3]},u,v,cell-gap,step-gap,8.);
                    let col=if i==r.device{"#ffffff"}else{self.colors()[0]};
                    let name=match i{0=>"Рабочий стол",1=>"Планшет",2|3=>"Телефон · iOS",_=>"Android"};
                    let icon=cell>145.&&step>52.;
                    let mid=u+(cell-gap)/2.+if icon{15.}else{0.};
                    if icon{
                        let (ww,hh,rr)=match i{0=>(30.,21.,3.),1=>(23.,31.,4.),_=>(17.,34.,5.)};
                        let cx=u+23.;
                        let cy=v+(step-gap)*0.5;
                        d.c.set_stroke_color(col);d.c.set_stroke_width(1.7);
                        d.c.stroke_rounded_rect(cx-ww/2.,cy-hh/2.,ww,hh,rr);
                        if i==0{d.rect(col,cx-7.,cy+14.,14.,2.,1.);}
                        else{d.rect(col,cx-3.,cy+hh/2.-4.,6.,1.6,0.8);}
                    }
                    if step>48.{d.mid(name,mid,v+step*0.3,14,col);}
                    d.mid(&format!("{a} × {b}"),mid,v+step*if step>48.{0.64}else{0.45},14,col);
                }
                let yy=top+(lines-1.)*step;
                if r.device==0{self.button(d,A::Controls,Rect::new(x,yy,width-gap,step-gap),if r.left{"Кнопки справа"}else{"Кнопки слева"},false);}
                else{self.button(d,A::Rotate,Rect::new(x,yy,width-gap,step-gap),"Повернуть экран",false);}
            }
        }
    }
}
