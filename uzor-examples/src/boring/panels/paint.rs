//! Layout the host once, then mount the original painters in clipped slots.
use super::*;
use super::Op::*;
const PAPER:&str="#191819";
const LINE:&str="#3c3b3e";
const INK:&str="#f1f0ef";
const DIM:&str="#adaeb4";
const ACCENT:&str="#78dfc5";

pub(in crate::boring) struct Plan{
    pub body:Rect,
    world:Rect,
    editor:Option<Rect>,
    shared:Option<Rect>,
    slots:Vec<(Entry,Rect)>,
}
impl Host{
    pub fn layer(self)->&'static str{match self{
        Self::Origin=>"inline",Self::Canvas=>"canvas",Self::Left|Self::Right=>"sidebar",Self::Dock=>"dock",
        Self::Window=>"window",Self::Modal=>"modal",Self::Popover=>"popover",
    }}
    fn floating(self)->bool{matches!(self,Self::Window|Self::Popover|Self::Modal)}
}
impl Reveal{
    fn shows(self,focused:bool,hover:bool)->bool{
        match self{Self::Always=>true,Self::Focus=>focused,Self::Hover=>hover,Self::FocusOrHover=>focused||hover}
    }
}
fn a(t:Target,op:Op)->A{A::Work(W::Surface(t,op))}
fn global(d:&Draw<'_>,r:Rect)->Rect{
    Rect::new(d.x+r.x*d.scale,d.y+r.y*d.scale,r.width*d.scale,r.height*d.scale)
}
pub(super) fn label(d:&mut Draw<'_>,s:&str,width:f64,size:i32)->String{
    d.c.set_font(&format!("{size}px Inter"));
    uzor::ui::css_box::ellipsize(d.c,s,width.max(0.))
}
pub(super) fn hit(d:&mut Draw<'_>,t:Target,op:Op,r:Rect)->bool{
    d.hit(a(t,op),r.x,r.y,r.width,r.height)
}
pub(super) fn button(d:&mut Draw<'_>,t:Target,op:Op,r:Rect,text:&str,on:bool){
    if r.width<12.||r.height<12.{return}
    let hot=hit(d,t,op,r);
    if hot||on{d.rect(if on{"#22423c"}else{"#373639"},r.x,r.y,r.width,r.height,5.);}
    let s=label(d,text,r.width-8.,12);
    d.mid(&s,r.center_x(),r.center_y(),12,if on{ACCENT}else if hot{INK}else{"#d2d3d6"});
}
fn crop(d:&mut Draw<'_>,start:usize,outer:Rect){
    let mut i=start;
    while i<d.hits.len(){
        let r=d.hits[i].1;
        let x=r.x.max(outer.x);let y=r.y.max(outer.y);
        let w=r.right().min(outer.right())-x;let h=r.bottom().min(outer.bottom())-y;
        if w<1.||h<1.{d.hits.remove(i);}else{d.hits[i].1=Rect::new(x,y,w,h);i+=1;}
    }
}

impl Boring{
    pub(in crate::boring) fn prepare_surfaces(&self,d:&mut Draw<'_>,mut r:Rect)->Plan{
        let session=&self.panels;
        let doc=&self.work.doc;
        session.geometry.borrow_mut().clear();
        session.owners.borrow_mut().clear();
        session.scale.set(d.scale);
        let editor=if session.editor&&self.focused_target().is_some(){
            let h=if r.width<485.{127.}else if r.width<865.{86.}else{46.};
            let bar=Rect::new(r.x,r.y,r.width,h);
            r.y+=h;r.height=(r.height-h).max(0.);Some(bar)
        }else{None};
        let shared=if doc.surfaces.iter().any(|e|e.settings.commands==Commands::Shared)&&r.height>145.{
            let bar=Rect::new(r.x,r.y,r.width,37.);
            r.y+=37.;r.height-=37.;Some(bar)
        }else{None};
        session.area.set(Some(global(d,r)));
        if self.work.thread().is_some()&&doc.surfaces.iter().any(|e|e.settings.container!=Host::Origin){
            d.rect(LINE,r.x,r.y,r.width,r.height,0.);
        }
        let mut plan=Plan{body:r,world:r,editor,shared,slots:vec![]};
        let have_primary=self.work.thread().is_some()||doc.panels.iter().any(|p|!self.external_panel(p.id));
        let panes=doc.surfaces.iter().filter(|e|!e.settings.container.floating()&&e.settings.container!=Host::Origin).count();
        let mut used=0;
        for host in [Host::Dock,Host::Left,Host::Right,Host::Canvas]{
            let items=doc.surfaces.iter().filter(|e|e.settings.container==host).collect::<Vec<_>>();
            if items.is_empty(){continue}
            used+=items.len();
            let rest=used<panes||have_primary;
            let body=&mut plan.body;
            let mut slot=*body;
            let horizontal=host==Host::Dock||host==Host::Canvas;
            if rest&&body.width>=640.&&matches!(host,Host::Left|Host::Right){
                let want=items.iter().map(|e|match e.settings.size{
                    Size::Mini=>245,Size::Inline if e.target.kind(doc)=="video"=>444,
                    Size::Inline=>345,Size::Expanded=>448,Size::Full=>570,
                }).max().unwrap() as f64;
                let width=want.min(body.width*0.46);
                slot.width=width;
                if host==Host::Left{body.x+=width+1.;}else{slot.x=body.right()-width;}
                body.width-=width+1.;
            }else if rest{
                let h=items.iter().map(|e|match e.settings.size{
                    Size::Mini=>160,Size::Inline if e.target.kind(doc)=="web"=>335,
                    Size::Inline if e.target.kind(doc)=="video"=>(body.width*9./16.+76.).ceil() as i32,
                    Size::Inline=>276,Size::Expanded=>385,Size::Full=>655,
                }).max().unwrap() as f64;
                slot.height=h.min(body.height*if host==Host::Canvas{0.58}else{0.46});
                if host==Host::Canvas{body.y+=slot.height+1.;}else{slot.y=body.bottom()-slot.height;}
                body.height=(body.height-slot.height-1.).max(0.);
            }
            let n=items.len() as f64;
            // Return unused height to the document when a short figure shares
            // a column with a widget that can use the full remaining space.
            let preferred=|entry:&Entry|{
                if entry.settings.collapsed{return Some(42.)}
                if let Some(b)=entry.target.content(doc){
                    if let Content::Series{rows,..}=&b.content{
                        let z=match entry.settings.size{Size::Mini=>0.73,Size::Inline=>1.,Size::Expanded=>1.10,Size::Full=>1.20};
                        return Some(decorations(entry.settings,slot.width)+(88.+30.*rows.len() as f64)*z)
                    }
                }
                None
            };
            let limits=items.iter().map(|e|preferred(e)).collect::<Vec<_>>();
            let flexible=limits.iter().filter(|v|v.is_none()).count();
            let free=slot.height-limits.iter().flatten().sum::<f64>();
            let adapt=!horizontal&&flexible>0&&free>=slot.height*flexible as f64/n;
            let mut y=slot.y;
            for (i,e) in items.into_iter().enumerate(){
                let mut part=slot;
                if horizontal{
                    part.x+=slot.width*i as f64/n;part.width=slot.width/n;
                }else{
                    part.y=y;
                    part.height=if adapt{limits[i].unwrap_or(free/flexible as f64)}else{slot.height/n};
                    y+=part.height;
                }
                plan.slots.push((*e,part));
            }
        }
        plan
    }

    pub(in crate::boring) fn block_surface(&self,b:&Block)->Option<(Target,Spec)>{
        let t=Target::block(b)?;
        let spec=self.work.doc.face(t).or_else(||{
            (matches!(b.content,Content::Video{..}|Content::Audio{..}|Content::App{..}|Content::Web{..})&&!b.content.builtin_guide()).then(Spec::default)
        })?;
        Some((t,spec))
    }
    pub(in crate::boring) fn inline_surface(&self,d:&mut Draw<'_>,t:Target,s:Spec,r:Rect)->f64{
        if s.container!=Host::Origin{
            if matches!(s.container,Host::Left|Host::Right)&&r.width>=200.&&
                t.content(&self.work.doc).is_some_and(|b|self.pinned_preview(d,b,r)){
                button(d,t,Home,Rect::new(r.right()-89.,r.y+12.,89.,34.),"Открепить",false);
                return 58.
            }
            let text=label(d,t.title(&self.work.doc),r.width-134.,13);
            d.label(&text,r.x,r.y+17.,13,DIM);
            button(d,t,Home,Rect::new(r.right()-122.,r.y+2.,122.,30.),"Вернуть в текст",false);
            return 34.
        }
        let base=match s.size{
            Size::Mini=>(r.height*0.53).clamp(100.,214.),Size::Inline=>r.height,
            Size::Expanded=>r.height*1.25,Size::Full=>r.height.max(486.),
        };
        let h=if s.collapsed{42.}else{base+decorations(s,r.width)};
        self.face_paint(d,t,s,Rect::new(r.x,r.y,r.width,h));
        h
    }

    pub(in crate::boring) fn origin_surface(&self,d:&mut Draw<'_>,id:Id,r:Rect)->bool{
        let t=Target::Panel(id);
        let Some(s)=self.work.doc.face(t)else{return false};
        if s.container==Host::Origin{self.face_paint(d,t,s,r);}
        true
    }

    pub(in crate::boring) fn finish_surfaces(&self,d:&mut Draw<'_>,plan:Plan){
        let doc=&self.work.doc;
        if doc.surfaces.is_empty()&&plan.editor.is_none(){return}
        let blocked=(self.surface_blocked()&&self.story.blocks.full.is_none())||self.story_menu();
        if !blocked{
            for (entry,slot) in plan.slots{self.face_paint(d,entry.target,entry.settings,slot);}
            for kind in [Host::Window,Host::Popover,Host::Modal]{
                for e in doc.surfaces.iter().filter(|e|e.settings.container==kind){
                    self.floating_face(d,*e,plan.world);
                }
            }
            if let Some(r)=plan.shared{
                d.rect("#212124",r.x,r.y,r.width,r.height,0.);
                d.rect(LINE,r.x,r.bottom()-1.,r.width,1.,0.);
                if let Some(t)=self.focused_target().filter(|&t|doc.face(t).is_some_and(|s|s.commands==Commands::Shared)){
                    let bar=global(d,r);
                    if let Some(item)=self.panels.geometry.borrow_mut().iter_mut().find(|row|row.0==t&&row.2.is_some()){
                        let name=label(d,t.title(doc),r.width*0.37-18.,13);
                        d.label(&name,r.x+12.,r.center_y(),13,ACCENT);
                        let hover=self.story.touch||self.work.pointer.is_some_and(|p|pointer::inside(item.1,p)||pointer::inside(bar,p));
                        if doc.face(t).is_some_and(|s|s.reveal.shows(true,hover)){
                            self.face_tools(d,t,Rect::new(r.x+r.width*0.37,r.y,r.width*0.63,r.height),false);
                            item.3=true;
                        }
                    }
                }else{d.label("Выбери панель с общими командами",r.x+12.,r.center_y(),12,DIM);}
            }
            if let Some((t,_,p))=self.panels.drag{
                if self.pressed==Some(a(t,Grip)){
                    let (x,y)=((p.0-d.x)/d.scale,(p.1-d.y)/d.scale);
                    let b=plan.world;
                    let dest=if !pointer::inside(b,(x,y)){"Отмена"}else if y>b.bottom()-48.{"В док"}else if x<b.x+48.{"Слева"}else if x>b.right()-48.{"Справа"}else if y<b.y+48.{"В окно"}else{"На место"};
                    let (w,h)=(268_f64.min(b.width-8.),144_f64.min(b.height-42.));
                    if w>110.&&h>66.{
                        let u=(x-36.).min(b.right()-w-4.).max(b.x+4.);
                        let v=(y-19.).min(b.bottom()-h-34.).max(b.y+4.);
                        d.rect("#00000066",u-4.,v-1.,w+8.,h+41.,10.);
                        d.rect("#19574e",u-1.,v-1.,w+2.,h+31.,5.);
                        d.label(dest,u+12.,v+14.,12,INK);
                        let paper=if matches!(t,Target::Block(_))||t.kind(doc)=="candles"{PAPER}else{"#ffffff"};
                        d.rect(paper,u,v+29.,w,h,0.);
                        let mini=Spec{size:Size::Mini,..Spec::default()};
                        self.mount_widget(d,t,mini,Rect::new(u,v+29.,w,h),true);
                    }
                }
            }
        }
        if !self.surface_blocked(){
            if let Some(r)=plan.editor{self.surface_editor(d,r,plan.world);}
        }
    }

    fn floating_face(&self,d:&mut Draw<'_>,e:Entry,area:Rect){
        let t=e.target;let s=e.settings;
        let modal=s.container==Host::Modal;
        let pop=s.container==Host::Popover;
        if area.width<48.||area.height<55.{return}
        let (width,height):(f64,f64)=match s.size{
            Size::Mini=>(352.,243.),Size::Inline=>if pop{(428.,365.)}else{(636.,492.)},
            Size::Expanded=>(825.,628.),Size::Full=>(area.width,area.height),
        };
        let w=width.min(area.width-16.);
        let kind=t.kind(&self.work.doc);
        let media=modal&&matches!(kind,"video"|"web"|"app"|"audio");
        let height=if media&&kind=="video"{
            height.min(w*9./16.+66.+decorations(s,w)+12.)
        }else if media&&kind=="audio"{height.min(218.+decorations(s,w))}
        else if media&&kind=="web"{height.max(602.)}else{height};
        let h=if s.collapsed{42.}else{height.min(area.height-16.)};
        let mut x=area.center_x()-w/2.;let mut y=area.center_y()-h/2.;
        if modal||pop{
            if modal{
                d.hits.clear();
                d.rect("#000000a6",area.x,area.y,area.width,area.height,0.);
            }
            hit(d,t,Outside,area);
        }
        if pop{
            let anchor=self.panels.anchor.get().filter(|v|v.0==t).map(|v|v.1);
            if let Some((px,py))=anchor{
                x=(px-d.x)/d.scale+10.;y=(py-d.y)/d.scale+10.;
            }else{x=area.right()-w-22.;y=area.y+25.;}
        }
        if !modal{
            x+=s.offset[0] as f64;y+=s.offset[1] as f64;
            if let Some((owner,start,p))=self.panels.drag.filter(|v|v.0==t){
                if self.pressed==Some(a(owner,Move)){
                    x+=(p.0-start.0)/d.scale;y+=(p.1-start.1)/d.scale;
                }
            }
        }
        let r=Rect::new(x.clamp(area.x+8.,(area.right()-w-8.).max(area.x+8.)),y.clamp(area.y+8.,(area.bottom()-h-8.).max(area.y+8.)),w,h);
        let strip=if s.collapsed||media{0.}else{34.};
        d.rect("#00000060",r.x-4.,r.y-2.,w+8.,h+10.,10.);
        d.rect("#222226",r.x,r.y,w,h,6.);
        hit(d,t,Shield,r);
        if strip>0.{
            d.rect("#2a2a2e",r.x,r.y,w,strip,5.);
            if !modal{hit(d,t,Move,Rect::new(r.x,r.y,w-38.,strip));}
            let text=if matches!(s.identity,Identity::Title|Identity::Chip|Identity::Tab){
                match t.kind(&self.work.doc){
                    "trace"=>"Шкала времени","plot"=>"График","series"=>"Сравнение","candles"=>"Свечи",_=>"Панель",
                }
            }else{t.title(&self.work.doc)};
            let name=label(d,text,w-68.,12);
            d.label(&name,r.x+12.,r.y+17.,12,INK);
            button(d,t,Back,Rect::new(r.right()-36.,r.y+1.,34.,32.),"×",false);
        }
        self.face_paint(d,t,s,Rect::new(r.x,r.y+strip,w,h-strip));
    }
}

fn pad(s:Spec)->f64{
    match s.edge{Edge::None=>0.,Edge::Line=>1.,Edge::Frame=>5.,Edge::Island=>13.,Edge::Shadow=>10.}
}
fn has_header(s:Spec)->bool{s.identity!=Identity::None||s.commands==Commands::Joined||s.collapsed}
fn joined(s:Spec,w:f64)->bool{
    s.commands==Commands::Joined&&match s.identity{Identity::None=>true,Identity::Grip=>w>=362.,_=>w>=518.}
}
fn header_height(s:Spec,w:f64)->f64{
    if !has_header(s){0.}else if s.identity==Identity::Grip&&!s.collapsed&&!joined(s,w){17.}else{35.}
}
fn decorations(s:Spec,w:f64)->f64{
    let inset=pad(s);
    2.*(inset+s.inset as f64)+header_height(s,w-2.*inset)+if matches!(s.commands,Commands::Top|Commands::Bottom)
        ||s.commands==Commands::Joined&&!joined(s,w-2.*inset){35.}else{0.}
}
impl Boring{
    fn face_tools(&self,d:&mut Draw<'_>,t:Target,bar:Rect,vertical:bool){
        if bar.width<20.||bar.height<17.{return}
        let mut items=vec![];
        for (i,(text,_)) in self.surface_tools(t).into_iter().enumerate(){items.push((if i==0{First}else{Second},text));}
        let full=self.work.doc.face(t).is_some_and(|s|s.size==Size::Full);
        items.push((Enlarge,if full{"Обычно"}else{"Крупнее"}));
        items.push((Collapse,"Свернуть"));
        let count=items.len() as f64;
        d.rect("#252528",bar.x,bar.y,bar.width,bar.height,4.);
        let w=if vertical{bar.width}else{(bar.width/count).min(96.)};
        let h=if vertical{(bar.height/count).min(36.)}else{bar.height};
        for (i,(op,text)) in items.into_iter().enumerate(){
            let x=if vertical{bar.x}else{bar.right()-w*(count-i as f64)};
            let y=if vertical{bar.y+h*i as f64}else{bar.y};
            let short=if w>=77.{text}else{match text{
                "Приблизить"=>"Зум +","По строкам"=>"Строки","Свернуть"=>"Скрыть","Крупнее"=>"Больше",
                "Пауза / пуск"=>"Пуск",_=>text,
            }};
            button(d,t,op,Rect::new(x+1.,y+2.,w-2.,h-4.),short,op==Enlarge&&full);
        }
    }

    fn face_paint(&self,d:&mut Draw<'_>,t:Target,s:Spec,mut outer:Rect){
        if outer.width<70.||outer.height<22.{return}
        let start=d.hits.len();
        let name=t.title(&self.work.doc);
        let dark=matches!(t,Target::Block(_))||t.kind(&self.work.doc)=="candles";
        let ink=if dark{INK}else{"#202536"};
        let paper=if dark{PAPER}else{"#ffffff"};
        let rule=if dark{"#45464a"}else{"#c4cbd7"};
        if s.collapsed{outer.height=outer.height.min(42.);}
        let margin=pad(s).min((outer.height-22.).max(0.)/2.);
        let r=outer.inset(margin);
        let radius=if matches!(s.edge,Edge::None|Edge::Line){0.}else{(s.radius as f64).min(r.height/2.)};
        let bounds=global(d,outer);
        let focused=self.focused_target()==Some(t);
        let hover=self.work.pointer.is_some_and(|p|pointer::inside(bounds,p))||self.story.touch&&focused;
        let show=s.reveal.shows(focused,hover);
        let overlay=show&&matches!(s.commands,Commands::OverlayTop|Commands::OverlayBottom);
        d.c.save();
        d.c.clip_rect(outer.x,outer.y,outer.width,outer.height);
        match s.edge{
            Edge::Line=>{d.rect(rule,outer.x,outer.y,outer.width,outer.height,0.);}
            Edge::Frame=>d.rect(rule,r.x-1.,r.y-1.,r.width+2.,r.height+2.,radius+1.),
            Edge::Island=>d.rect(if dark{"#29292d"}else{"#e6eaf2"},outer.x,outer.y,outer.width,outer.height,radius),
            Edge::Shadow=>for i in [8.,5.,2.]{d.rect("#00000032",r.x-i,r.y-i+3.,r.width+2.*i,r.height+2.*i,radius+i);},
            Edge::None=>{}
        }
        d.rect(paper,r.x,r.y,r.width,r.height,radius);
        if radius>0.{d.c.begin_path();d.c.rounded_rect(r.x,r.y,r.width,r.height,radius);d.c.clip();}
        hit(d,t,Select,r);
        let mut body=r;
        let mut visible=false;
        if has_header(s){
            let h=header_height(s,body.width).min(body.height);
            let strip=Rect::new(r.x,r.y,r.width,h);
            if s.collapsed{
                let text=label(d,name,r.width-52.,13);
                d.label(&text,r.x+12.,strip.center_y(),13,ink);
                button(d,t,Collapse,Rect::new(r.right()-34.,r.y,32.,h),"+",true);
            }else{
                let same=joined(s,body.width);
                let mut len=if s.identity==Identity::None{0.}else if s.identity==Identity::Grip{if same{39.}else{body.width}}
                    else if same{(body.width*0.39).min(236.)}else{body.width.min(260.)};
                if s.identity==Identity::Chip||s.identity==Identity::Tab{
                    d.c.set_font("13px Inter");
                    let measured=d.c.measure_text(name);
                    if measured>0.{len=len.min(measured+34.);}
                }
                len=len.min(r.width);
                if len>0.{
                    let cap=Rect::new(r.x,r.y,len,h);
                    let hot=hit(d,t,Grip,cap);
                    if s.identity==Identity::Grip{
                        if same{
                            for i in 0..3{for j in 0..2{d.dot(if hot{ACCENT}else{DIM},cap.x+15.+5.*j as f64,cap.center_y()-5.+5.*i as f64,1.35);}}
                        }else{
                            d.rect(if hot{ACCENT}else{rule},cap.center_x()-21.,cap.center_y()-1.5,42.,3.,1.5);
                        }
                    }else{
                        let chip=s.identity==Identity::Chip;
                        let tab=s.identity==Identity::Tab;
                        if chip||tab||hot{
                            d.rect(if hot{"#32524f"}else if dark{"#243b38"}else{"#d9f0e9"},cap.x+3.,cap.y+3.,len-6.,h-6.,if chip{(s.chip_radius as f64).min((h-6.)/2.)}else{0.});
                            if tab{d.rect(ACCENT,cap.x+3.,cap.bottom()-2.,len-6.,2.,0.);}
                        }
                        let text=label(d,name,len-28.,13);
                        d.label(&text,cap.x+12.,cap.center_y(),13,if hot{INK}else{ink});
                    }
                }
                if same&&show{
                    self.face_tools(d,t,Rect::new(r.x+len,r.y,r.width-len,h),false);
                    visible=true;
                }
            }
            body.y+=h;body.height-=h;
        }
        let mut actual=None;
        if !s.collapsed&&body.height>=34.{
            if body.height>=87.{
                let top=s.commands==Commands::Top||s.commands==Commands::Joined&&!joined(s,body.width);
                if top||s.commands==Commands::Bottom{
                    let y=if top{body.y}else{body.bottom()-35.};
                    if show{self.face_tools(d,t,Rect::new(body.x,y,body.width,35.),false);}
                    if top{body.y+=35.;}
                    body.height-=35.;visible=show;
                }else if s.commands==Commands::Rail&&body.width>=190.{
                    let rail=body.width.min(300.)*0.29;
                    if show{self.face_tools(d,t,Rect::new(body.x,body.y,rail,body.height),true);}
                    body.x+=rail+1.;body.width-=rail+1.;visible=show;
                }
            }
            let inset=(s.inset as f64).min(((body.width-70.)/2.).max(0.)).min(((body.height-34.)/2.).max(0.));
            body=body.inset(inset);
            actual=Some(global(d,body));
            self.mount_widget(d,t,s,body,false);
            if overlay{
                let w=body.width.min(342.);
                let y=if s.commands==Commands::OverlayBottom{body.bottom()-35.}else{body.y};
                self.face_tools(d,t,Rect::new(body.right()-w,y,w,35.),false);
                visible=true;
            }
        }
        d.c.restore();
        crop(d,start,bounds);
        self.panels.owners.borrow_mut().extend(d.hits[start..].iter().map(|(k,_)|(*k,t)));
        self.panels.geometry.borrow_mut().push((t,bounds,actual,visible));
    }

    fn mount_widget(&self,d:&mut Draw<'_>,t:Target,s:Spec,body:Rect,preview:bool){
        if body.width<60.||body.height<32.{return}
        // Scale the scene and target registration together. The original widget
        // continues to own all gestures, selection and editing.
        let z=match s.size{Size::Mini=>0.73,Size::Inline=>1.,Size::Expanded=>1.10,Size::Full=>1.20};
        let kind=t.kind(&self.work.doc);
        let min=match kind{"trace"=>if s.size==Size::Mini{165.}else{258.},"series"=>134.,"plot"=>114.,"pocket"=>240.,"video"=>156.,_=>110.};
        let scale=if matches!(kind,"video"|"web"|"audio"|"app")&&body.width>=235.&&body.height>=min{1.}
            else{(body.height/min).min(body.width/235.).min(z).max(0.25)};
        let pos=global(d,body);
        d.c.save();d.c.clip_rect(body.x,body.y,body.width,body.height);d.c.translate(body.x,body.y);d.c.scale(scale,scale);
        let mut view:Draw=Surface{c:d.c,x:pos.x,y:pos.y,scale:d.scale*scale,hot:d.hot,hits:vec![],geometry:None};
        let r=Rect::new(0.,0.,body.width/scale,body.height/scale);
        match t{
            Target::Panel(i)=>if let Some(p)=self.work.doc.get(i){
                if preview{self.work.projected(||self.widget_content(&mut view,p,r));}
                else{self.work_widget(&mut view,p,r);}
            },
            Target::Block(_)=>if let Some(b)=t.content(&self.work.doc){
                let titled=matches!(s.identity,Identity::Title|Identity::Chip|Identity::Tab)||s.container.floating();
                self.surface_figure(&mut view,b,r,preview,titled,s.container);
            },
        }
        view.c.restore();
        if preview{return}
        let first=d.hits.len();
        d.hits.extend(view.hits);
        crop(d,first,pos);
    }
}
