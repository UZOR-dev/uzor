//! One application painter for desktop, compact, browser and independent presentation.
use super::*;
mod patterns;
mod catalogue;
mod canvas_view;
mod examples;
mod studies;
mod unified;
mod guests;
mod mobile;
use super::workshop::MOBILE;
use super::workshop::{Panel,Id,TITLES,EDGES,LIMIT,LAYOUT_NAMES,PLANE_NAMES};

const INK:&str="#202638";
const DIM:&str="#636b81";
const SOFT:&str="#f0f2f8";
const PAPER:&str="#ffffff";
const LINE:&str="#d9dfea";
const BLUE:&str="#5146cb";
const JADE:&str="#007f75";
const CORAL:&str="#c96135";
const NIGHT:&str="#20233a";
const MINT:&str="#8ef1d4";
const HUES:[&str;21]=[BLUE,JADE,"#cb6634","#864abc","#2380b7","#a9761f","#3d7661","#20628c","#4e60d4","#113042","#007c75","#346e9c","#4180bf","#207a79","#247c9b","#6b66bc","#415672","#397eb8","#bf6a36","#1a7f75","#4c53bd"];

fn dismiss_area(d:&mut Draw<'_>,w:f64,h:f64,y:f64,r:Rect){
    let edges=[(0.,y,w,r.y-y),(0.,r.bottom(),w,h-r.bottom()),
        (0.,r.y,r.x,r.height),(r.right(),r.y,w-r.right(),r.height)];
    for (i,(x,y,width,height)) in edges.into_iter().enumerate(){
        if width>0.&&height>0.{d.hit(A::Work(W::Outside(i as u8)),x,y,width,height);}
    }
}
fn short(s:&str,px:f64,size:f64)->String{
    let n=(px.max(0.)/(size*0.62)) as usize;
    if s.chars().count()<=n{s.into()}else if n<2{String::new()}else{format!("{}…",s.chars().take(n-1).collect::<String>())}
}
fn btn(d:&mut Draw<'_>,a:W,r:Rect,t:&str,bg:&str,fg:&str){
    let hot=d.hit(A::Work(a),r.x,r.y,r.width,r.height);
    d.rect(bg,r.x,r.y,r.width,r.height,6.);
    if hot{d.rect(if fg==PAPER{"#ffffff29"}else{"#7368db29"},r.x,r.y,r.width,r.height,6.);}
    d.mid(t,r.center_x(),r.center_y(),if r.width<70.{12}else{13},fg);
}
fn text(d:&mut Draw<'_>,a:W,x:f64,y:f64,w:f64,t:&str,active:bool){
    btn(d,a,Rect::new(x,y,w,31.),t,if active{BLUE}else{SOFT},if active{PAPER}else{INK});
}
fn mark(d:&mut Draw<'_>,k:usize,x:f64,y:f64){
    let c=HUES[k];
    d.rect(c,x,y,23.,23.,6.);
    match k{
        0=>for i in 0..3{d.rect(PAPER,x+5.,y+5.+i as f64*5.,13.,2.,0.6);},
        1=>for (i,h) in [5.,12.,8.].iter().enumerate(){d.rect(PAPER,x+5.+5.*i as f64,y+17.-h,3.,*h,0.7);},
        2=>{d.dot(PAPER,x+8.,y+9.,3.);d.rect(PAPER,x+4.,y+13.,8.,4.,2.);d.rect(PAPER,x+13.,y+9.,6.,2.,1.);}
        3=>{d.rect(PAPER,x+4.,y+10.,15.,2.,1.);d.dot(PAPER,x+10.,y+11.,4.);}
        4=>d.mid("Σ",x+11.,y+11.,16,PAPER),
        5=>d.path(PAPER,&[(x+6.,y+17.),(x+17.,y+6.)],3.),
        8=>{d.rect(PAPER,x+4.,y+5.,15.,11.,4.);d.path(PAPER,&[(x+7.,y+13.),(x+6.,y+19.),(x+13.,y+13.)],0.);}
        9=>for (i,v) in [7.,13.,8.].iter().enumerate(){let u=x+6.+5.*i as f64;d.rect(MINT,u-0.5,y+v-4.,1.,13.,0.);d.rect(MINT,u-1.6,y+v,3.2,6.,0.);}
        10=>{d.dot(PAPER,x+11.,y+11.,7.);d.dot(c,x+11.,y+11.,4.);}
        13..=20=>d.mid(["▥","≡","i","◇","≈","▤","ƒ","∕"][k-13],x+11.,y+11.,16,PAPER),
        12=>d.mid("↓",x+11.,y+11.,19,PAPER),
        11=>d.mid("#",x+11.,y+11.,17,PAPER),
        7=>for (u,v) in [(6.,15.),(10.,7.),(15.,12.),(17.,5.)]{d.dot(PAPER,x+u,y+v,1.8);},
        _=>d.mid("±",x+11.,y+11.,17,PAPER),
    }
}
impl Boring{
    pub(crate) fn work_view(&self,d:&mut Draw<'_>,w:f64,h:f64,y:f64,embedded:bool){
        if w<284.||h-y<174.{d.mid("Расширь окно",w/2.,(y+h)/2.,14,DIM);return;}
        let s=&self.work;
        let edit=s.edit;
        s.phone.set(w<475.);
        if s.scene().is_some()&&s.stock_study(){
            self.scene_view(d,Rect::new(0.,y,w,h-y));
            if s.overlay!=Overlay::None&&self.browsing.is_none(){self.work_popup(d,w,h,y);}
            return
        }
        if s.folded_study(){
            self.composed_view(d,Rect::new(0.,y,w,h-y));
            if s.overlay!=Overlay::None&&self.browsing.is_none(){self.work_popup(d,w,h,y);}
            return
        }
        let integrated=!embedded&&self.custom_title();
        let preview=self.browsing.is_some()&&!embedded;
        let flat=s.doc.style[0]==3&&!edit;
        let bands=flat&&w>=584.&&h-y>=246.;
        let bare_app=!edit&&s.doc.canvas.as_ref().is_some_and(|c|!c.shell);
        let bar=if bare_app||integrated||preview&&!bands{0.}else if h-y<330.{40.}else{48.};
        d.rect(if flat{"#191a20"}else if s.doc.style[3]==1{"#c1c9d6"}else{"#e9ecf4"},0.,y,w,h-y,0.);
        let by=y+6.;
        if !integrated&&bar>0.{
            if bands{self.unified_top(d,Rect::new(0.,y,w,bar),false);}
            else{self.work_header(d,w,y,bar);}
        }
        let mut top=y+bar;
        let can_palette=w>=690.&&h-top>=361.;
        s.compact.set(!can_palette);
        let shelf=edit&&s.palette&&can_palette;
        let left=if shelf{175.}else{0.};
        if edit&&s.focus!=0&&h-top>140.{
            d.rect(PAPER,left,top,w-left,42.,0.);
            let px=left+6.;
            let ww=w-left-12.;
            if ww>=568.{
                for (i,t) in EDGES.iter().enumerate(){
                    text(d,W::Place(i),px+i as f64*68.,top+5.,65.,t,s.doc.get(s.focus).is_some_and(|p|p.zone==i));
                }
                text(d,W::Wire,px+278.,top+5.,75.,"Связать",s.overlay==Overlay::Wire);
                text(d,W::Rename,px+358.,top+5.,55.,"Имя",false);
                text(d,W::Pin,px+418.,top+5.,58.,"В док",s.doc.get(s.focus).is_some_and(|p|p.pinned));
                text(d,W::Remove,w-82.,top+5.,75.,"Удалить",false);
            }else{
                let cw=(ww-79.)/4.;
                for (i,t) in EDGES.iter().enumerate(){
                    let title=if cw<61.{["Центр","Лево","Право","Низ"][i]}else{t};
                    text(d,W::Place(i),px+i as f64*cw,top+5.,cw-3.,title,s.doc.get(s.focus).is_some_and(|p|p.zone==i));
                }
                text(d,W::Wire,w-82.,top+5.,75.,"Связать",false);
            }
            top+=42.;
        }
        if shelf{self.palette(d,Rect::new(0.,y+bar,left,h-y-bar));}
        let mut bottom=h;
        if bands&&!bare_app{
            bottom-=37.;
            self.unified_bottom(d,Rect::new(0.,bottom,w,37.),integrated);
        }
        if s.doc.style[1]==1&&!s.phone.get()&&w-left>=377.&&h-top>207.&&!s.doc.panels.is_empty(){
            self.aux_toolbar(d,Rect::new(left,top,w-left,36.));top+=36.;
        }
        let pinned:Vec<_>=s.doc.panels.iter().filter(|p|p.pinned).collect();
        if s.doc.dock&&(!s.phone.get()||s.visible().count()<=1)&&!pinned.is_empty()&&h-top>165.{
            bottom-=42.;
            d.rect(if flat{"#191a20"}else{PAPER},left,bottom,w-left,42.,0.);
            let cell=((w-left-8.)/pinned.len() as f64).min(149.);
            for (j,p) in pinned.iter().enumerate(){
                let x=left+4.+cell*j as f64;
                let label=if cell<61.{format!("{}",j+1)}else{short(&p.name,cell-10.,12.)};
                if flat{
                    let active=s.focus==p.id;
                    let hot=d.hit(A::Work(W::Dock(p.id)),x,bottom+5.,cell-3.,31.);
                    if active||hot{d.rect(if hot{"#31343e"}else{"#272931"},x,bottom+5.,cell-3.,31.,6.);}
                    if active{d.rect("#76d9fa",x+5.,bottom+34.,(cell-13.).max(1.),2.,1.);}
                    d.mid(&label,x+(cell-3.)/2.,bottom+20.,13,if active||hot{PAPER}else{"#b4b8c5"});
                }else{text(d,W::Dock(p.id),x,bottom+5.,cell-3.,&label,s.focus==p.id);}
            }
        }
        let mut left=left;
        if let Some(owner)=s.owner().and_then(|i|s.doc.get(i)).filter(|p|s.doc.canvas.is_none()&&bottom-top>195.&&s.doc.face(panels::Target::Panel(p.id)).is_none()){
            if s.policy(owner.id)==6&&w-left>=525.{
                let dark=s.doc.style[0]==1;
                let width=if w-left<710.{76.}else{99.};
                d.rect(if dark{"#1d2535"}else{PAPER},left,top,width,bottom-top,0.);
                d.mid(&short(&owner.name,width-8.,12.),left+width/2.,top+22.,12,if dark{MINT}else{JADE});
                self.panel_commands(d,owner,Rect::new(left,top+42.,width,bottom-top-42.),true);
                left+=width+1.;
            }else{
                let lower=s.policy(owner.id)==4||s.policy(owner.id)==6;
                if lower{bottom-=41.;}
                self.panel_commands(d,owner,Rect::new(left,if lower{bottom}else{top},w-left,41.),true);
                if !lower{top+=41.;}
            }
        }
        let pad=if s.doc.style[3]==1{0.}else if flat{8.}else{6.};
        let plan=self.prepare_surfaces(d,Rect::new(left,top,w-left,bottom-top));
        let b=plan.body.inset(pad);
        s.viewport.set(Rect::new(d.x+b.x*d.scale,d.y+b.y*d.scale,b.width*d.scale,b.height*d.scale));
        if let Some(model)=&s.doc.canvas{
            self.canvas_view(d,plan.body,model);
        }else{
            s.canvas.layout.replace(Default::default());
            self.work_panels(d,b);
        }
        self.finish_surfaces(d,plan);
        if let Some((_,zone))=s.drag{
            let (x,y,w,h)=match zone{
                1=>(b.x,b.y,b.width*0.24,b.height*0.72),
                2=>(b.right()-b.width*0.24,b.y,b.width*0.24,b.height*0.72),
                3=>(b.x,b.y+b.height*0.72,b.width,b.height*0.28),
                _=>(b.x+b.width*0.24,b.y,b.width*0.52,b.height*0.72),
            };
            d.rect("#6755d954",x,y,w,h,7.);
            d.rect(BLUE,x+w/2.-41.,y+h/2.-16.,82.,32.,6.);
            d.mid(EDGES[zone],x+w/2.,y+h/2.,14,PAPER);
        }
        if self.take.active{
            d.dot("#fb4d5c",10.,by+3.,5.);
        }
        if !s.notice.is_empty()&&self.clock.saturating_sub(self.notice_at)<2400&&s.overlay==Overlay::None&&s.drag.is_none(){
            let width=(b.width-20.).min(430.);
            let mx=b.center_x()-width/2.;
            d.rect("#19213bee",mx,b.bottom()-32.,width,28.,7.);
            d.mid(&short(&s.notice,width-16.,13.),b.center_x(),b.bottom()-18.,13,PAPER);
        }
        if s.overlay!=Overlay::None||s.typing.as_ref().is_some_and(|(k,_)|!matches!(k,W::Write(_)|W::Compose(_))){
            if !preview{self.work_popup(d,w,h,y);}
        }
    }

    fn palette(&self,d:&mut Draw<'_>,b:Rect){
        d.rect(PAPER,b.x,b.y,b.width,b.height,0.);
        d.label("Библиотека",b.x+15.,b.y+22.,17,INK);
        let (first,last)=if self.work.shelf{(13,TITLES.len())}else{(0,13)};
        text(d,W::Shelf,b.right()-62.,b.y+6.,55.,if first==0{"1 / 2 ›"}else{"‹ 2 / 2"},false);
        let step=((b.height-if b.height>439.{77.}else{44.})/(last-first) as f64).min(45.);
        for (k,name) in TITLES.iter().enumerate().take(last).skip(first){
            let y=b.y+43.+(k-first) as f64*step;
            if self.work.doc.panels.len()<self.panel_limit()&&d.hit(A::Work(W::Add(k)),b.x+5.,y,b.width-10.,step-2.){
                d.rect("#eeebff",b.x+5.,y,b.width-10.,step-2.,6.);
            }
            mark(d,k,b.x+13.,y+step/2.-12.);
            d.label(name,b.x+45.,y+step/2.,14,INK);
            if self.work.doc.panels.len()<self.panel_limit(){d.end("+",b.right()-13.,y+step/2.,16,DIM);}
        }
        if b.height>439.{
            let full=self.work.doc.panels.len()>=self.panel_limit();
            d.label(if full{"Панели заполнены"}else{"Нажми или перетащи"},b.x+12.,b.bottom()-19.,12,DIM);
        }
    }

    fn panel_limit(&self)->usize{if self.work.doc.canvas.is_some(){canvas::LIMIT}else{LIMIT}}
    fn work_panels(&self,d:&mut Draw<'_>,b:Rect){
        let s=&self.work;
        if s.doc.panels.is_empty(){
            if s.welcome&&b.height>=198.{
                self.gallery(d,b,false);
            }else{
                d.mid("Чистый лист",b.center_x(),b.center_y()-15.,19,INK);
                d.mid("Добавь или перетащи панель",b.center_x(),b.center_y()+15.,14,DIM);
            }
            return;
        }
        if s.phone.get(){
            self.phone_panels(d,b);return;
        }
        if s.zoom.is_some()||s.doc.layout!=0{
            self.arrangement(d,b);
            return;
        }
        let present=|i:usize|s.tabs[i]!=0&&s.visible().any(|p|p.zone==i&&!self.external_panel(p.id));
        let n=(0..3).filter(|&z|present(z)).count();
        let lower=present(3)&&n>0;
        let compact=b.width<205.*n as f64+12.||b.width<475.||lower&&b.height<288.;
        if compact{
            self.work_group(d,b,None,s.focus);
            return;
        }
        let gap=|z|if s.doc.line(z){1.}else{9.};
        let amount=|z:usize|{
            let v=s.preview.filter(|(i,_)|*i==z).map(|p|p.1).unwrap_or(s.doc.sizes[z-1]);
            v as f64/100.
        };
        let mut area=b;
        if present(3){
            let grip=gap(3);
            let height=if lower&&s.folded_zones[3]{34.}else if lower{(b.height*amount(3)).clamp(122.,b.height-140.)}else{b.height};
            self.work_group(d,Rect::new(b.x,b.bottom()-height,b.width,height),Some(3),s.tabs[3]);
            if !lower{return;}
            area.height-=height+grip;
            self.divider(d,3,Rect::new(area.x,area.bottom(),b.width,grip));
        }
        let min=182.;
        if present(1){
            let grip=gap(1);
            let ww=if n>1&&s.folded_zones[1]{40.}else if n==1{area.width}else{(b.width*amount(1)).clamp(min,area.width-(n-1) as f64*(min+grip))};
            self.work_group(d,Rect::new(area.x,area.y,ww,area.height),Some(1),s.tabs[1]);
            if n==1{return;}
            self.divider(d,1,Rect::new(area.x+ww,area.y,grip,area.height));
            area.x+=ww+grip;area.width-=ww+grip;
        }
        if present(2){
            let grip=gap(2);
            let ww=if present(0)&&s.folded_zones[2]{40.}else if present(0){(b.width*amount(2)).clamp(min,area.width-min-grip)}else{area.width};
            self.work_group(d,Rect::new(area.right()-ww,area.y,ww,area.height),Some(2),s.tabs[2]);
            if !present(0){return;}
            area.width-=ww+grip;
            self.divider(d,2,Rect::new(area.right(),area.y,grip,area.height));
        }
        if present(0){self.work_group(d,area,Some(0),s.tabs[0]);}
    }

    fn divider(&self,d:&mut Draw<'_>,z:usize,r:Rect){
        let hit=if z==3&&r.height<7.{Rect::new(r.x,r.center_y()-3.5,r.width,7.)}
            else if z!=3&&r.width<7.{Rect::new(r.center_x()-3.5,r.y,7.,r.height)}else{r};
        let hot=d.hit(A::Work(W::Ratio(z)),hit.x,hit.y,hit.width,hit.height);
        let line=self.work.doc.line(z);
        let flat=self.work.doc.style[0]==3&&!self.work.edit;
        let color=if hot&&flat&&line{"#76d9fa"}else if hot{BLUE}else if !line{"#a7aec6"}
            else if flat{"#474a54"}else{"#bfc9d5"};
        let mark=if line{r}else if z==3{Rect::new(r.center_x()-21.,r.y+3.,42.,3.)}
            else{Rect::new(r.x+3.,r.center_y()-21.,3.,42.)};
        d.rect(color,mark.x,mark.y,mark.width,mark.height,if line{0.}else{1.5});
        if self.meter.active(){
            let across=|r:Rect|if z==3{r.height}else{r.width};
            let bar=Rect::new(d.x+mark.x*d.scale,d.y+mark.y*d.scale,mark.width*d.scale,mark.height*d.scale);
            let side=workshop::ZONES[z];
            let folded=self.work.folded_zones[z];
            self.meter.seam(json!({"id":A::Work(W::Ratio(z)).id(self),"path":side,"axis":if z==3{"y"}else{"x"},
                "gap":across(r)*d.scale,"width":across(mark),"paint_px":across(mark)*d.scale,
                "line":canvas::rect_json(bar),"color":color,"draggable":true,"open":!folded,
                "side":side,"mode":if folded{"collapsed"}else{"pinned"},"fold_on_drag":false}));
        }
    }

    fn work_group(&self,d:&mut Draw<'_>,r:Rect,z:Option<usize>,active:Id){
        let s=&self.work;
        let tabs:Vec<_>=s.visible().filter(|p|!self.external_panel(p.id)&&z.is_none_or(|v|p.zone==v)).collect();
        if let Some(zone)=z.filter(|v|*v!=0&&s.tabs.iter().filter(|i|**i!=0).count()>1){
            if r.width<=41.||r.height<=35.{
                d.rect(if !s.edit&&s.doc.style[0]==3{"#24252e"}else{"#eef1f7"},r.x,r.y,r.width,r.height,0.);
                let op=if s.doc.style[1]==1{W::RestoreZone(zone)}else{W::Side(zone)};
                let hot=d.hit(A::Work(op),r.x,r.y,r.width,r.height);
                if let Some(panel)=s.doc.get(active){mark(d,panel.kind,r.center_x()-11.,r.center_y()-11.);}
                if hot{d.rect("#4842cf1c",r.x,r.y,r.width,r.height,0.);}
                return;
            }
        }
        self.group_tabs(d,r,&tabs,active);
    }

    fn group_tabs(&self,d:&mut Draw<'_>,r:Rect,tabs:&[&Panel],active:Id){
        let s=&self.work;
        if tabs.is_empty()||r.height<35.{return;}
        let p=tabs.iter().find(|p|p.id==active).copied().unwrap_or(tabs[0]);
        let active=p.id;
        if tabs.len()==1&&self.origin_surface(d,p.id,r){return}
        let focused=p.id==s.focus;
        let bare=s.doc.style[2]==1&&!s.edit;
        let zone=p.zone;
        let side=s.doc.layout==0&&s.zoom.is_none()&&zone>0&&s.tabs.iter().filter(|i|**i!=0).count()>1&&
            tabs.iter().all(|q|q.zone==zone)&&s.doc.style[1]==0;
        if bare&&tabs.len()==1{
            self.panel_body(d,p,r);return;
        }
        let rad=if s.doc.style[3]==1{0.}else{6.};
        let flat=!s.edit&&s.doc.style[0]==3;
        let dark=flat||!s.edit&&s.doc.style[0]==1&&tabs.iter().any(|q|q.kind==9);
        let bar=if flat{"#191a20"}else if dark{"#161c29"}else{"#f9faff"};
        d.rect(if dark{bar}else{PAPER},r.x,r.y,r.width,r.height,rad);
        d.rect(bar,r.x,r.y,r.width,34.,rad);
        let step=(r.width-if side{32.}else{0.})/tabs.len() as f64;
        if side{
            btn(d,W::Side(zone),Rect::new(r.right()-31.,r.y+1.,30.,31.),["","‹","›","−"][zone],
                if dark{bar}else{SOFT},if dark{PAPER}else{INK});
        }
        for (i,tab) in tabs.iter().enumerate(){
            let x=r.x+step*i as f64;
            let act=if s.edit&&s.zoom.is_none(){W::Move(tab.id)}else{W::Focus(tab.id)};
            let hot=d.hit(A::Work(act),x,r.y,step,34.);
            if hot||tab.id==active{
                d.rect(if flat{if hot{"#30323b"}else{"#23252d"}}else if dark{"#252e40"}else if focused&&tab.id==active{"#edebff"}else{SOFT},x,r.y,step,34.,rad);
            }
            if tab.id==active{
                let accent=if flat{if focused{"#76d9fa"}else{"#444751"}}else if dark{MINT}else if focused{BLUE}else{LINE};
                d.rect(accent,x,r.y+32.,step,2.,0.);
            }
            if step>=94.{mark(d,tab.kind,x+7.,r.y+5.);}
            let offset=if step>=94.{37.}else{6.};
            let t=if step<47.{format!("{}",i+1)}else{short(&tab.name,step-offset-if step>=143.&&s.edit{21.}else{7.},13.)};
            d.label(&t,x+offset,r.y+17.,13,if dark{PAPER}else{INK});
            if step>=143.&&s.edit{for i in 0..3{d.dot(DIM,x+step-12.,r.y+12.+i as f64*5.,1.35);}}
        }
        self.panel_body(d,p,Rect::new(r.x,r.y+35.,r.width,(r.height-35.).max(0.)));
    }

    fn panel_body(&self,d:&mut Draw<'_>,p:&Panel,mut body:Rect){
        if self.origin_surface(d,p.id,body){return}
        let s=&self.work;
        if body.height<21.{return;}
        let framed=s.doc.style[0]==3&&!s.edit;
        if framed{
            let dark=matches!(p.kind,8|9|10|12);
            let rad=if s.doc.style[3]==1{0.}else{9.};
            d.rect("#3a3b43",body.x,body.y,body.width,body.height,rad);
            body=body.inset(1.);
            d.rect(if dark{"#101015"}else{PAPER},body.x,body.y,body.width,body.height,rad);
            body=body.inset(4.);
        }else{d.rect(PAPER,body.x,body.y,body.width,body.height,0.);}
        let bare=self.browsing.is_none()&&s.doc.style[2]==1&&!s.edit&&!s.phone.get()&&s.zoom.is_none()&&!matches!(s.overlay,Overlay::Sheet(_));
        if bare&&s.visible().count()>1{
            let z=p.zone;
            let side=z!=0&&s.doc.layout==0&&s.tabs.iter().filter(|i|**i!=0).count()>1&&s.doc.style[1]==0;
            // Keep the content geometry fixed when hovering the controls.
            let lane=if s.doc.style[3]==1{19.}else{22.};
            let u=body.right()-lane;
            let over=s.pointer.is_some_and(|(x,y)|x>=d.x+body.x*d.scale&&x<=d.x+body.right()*d.scale&&
                y>=d.y+body.y*d.scale&&y<=d.y+body.bottom()*d.scale);
            let dark=p.kind==9||framed&&matches!(p.kind,8|10|12);
            if dark{d.rect(if p.kind==9{"#121925"}else{"#101015"},u,body.y,lane,body.height,0.);}
            let chrome=if dark{"#252f41"}else{SOFT};
            let ink=if dark{PAPER}else{INK};
            if over{
                btn(d,W::Hide(p.id),Rect::new(u,body.y,lane,23.),"×",chrome,ink);
                if side{btn(d,W::Side(z),Rect::new(u,body.y+25.,lane,23.),["","‹","›","−"][z],chrome,ink);}
            }
            body.width-=lane;
        }
        if s.policy(p.id)==3&&body.height>=104.{
            self.panel_commands(d,p,Rect::new(body.x,body.y,body.width,37.),false);
            body.y+=37.;body.height-=37.;
        }
        if body.height<21.{return;}
        d.c.save();d.c.clip_rect(body.x,body.y,body.width,body.height);
        let start=d.hits.len();
        self.work_widget(d,p,body);
        if bare&&d.hits.len()==start{
            let hot=d.hit(A::Work(W::Activate(p.id)),body.x,body.y,body.width,body.height);
            if hot||s.focus==p.id{d.rect(if hot{BLUE}else{JADE},body.x,body.y,2.,body.height,0.);}
        }
        d.c.restore();
    }

    pub(super) fn work_widget(&self,d:&mut Draw<'_>,p:&Panel,r:Rect){
        self.meter.panel(d,&self.work.doc,p,r);
        self.widget_content(d,p,r);
    }

    pub(super) fn widget_content(&self,d:&mut Draw<'_>,p:&Panel,mut r:Rect){
        if self.scene_widget(d,p,r)||self.inline_widget(d,p,r)||self.thread_widget(d,p,r){return;}
        let s=&self.work;
        let Some(live)=s.live.get(&p.id)else{return;};
        let id=p.id;
        let chosen=s.selected(id,&self.jobs);
        let floor=s.filter(id);
        let list:Vec<_>=s.indices(id,&self.jobs).into_iter().map(|i|(i,&self.jobs[i])).collect();
        if p.kind>=13{self.study_widget(d,p,r);return;}
        if p.kind>=8{self.guest(d,p,r);return;}
        if p.kind==7{
            if r.height<64.||r.width<120.{d.mid("Увеличь панель",r.center_x(),r.center_y(),13,DIM);return;}
            let bounds=s.selection(id);
            let sum=list.iter().fold((0,0),|(m,t),(_,j)|(m+j.mb,t+j.seconds));
            let caption=if r.width>345.{format!("{} из {}    ·    {} МБ    ·    {} с",list.len(),self.jobs.len(),sum.0,sum.1)}
                else{format!("{} из {}   ·   {} с",list.len(),self.jobs.len(),sum.1)};
            d.label(&caption,r.x+12.,r.y+17.,13,JADE);
            let preview=s.brush.filter(|(q,_)|*q==id).map(|(_,b)|b);
            let primary=s.doc.panels.iter().filter(|q|q.source==Some(id)).find_map(|q|s.selected(q.id,&self.jobs));
            self.scatter_data(d,Rect::new(r.x,r.y-12.,r.width,r.height+12.),A::Work(W::Brush(id)),preview,bounds,primary);
            return;
        }
        let direct=if let Some(c)=&s.doc.canvas{!c.frames.get(&id).unwrap_or(&c.frame).local&&
            !(0..2).any(|i|s.bar_binding(i)==Some(id)&&c.bars[i].visibility!=canvas::Visibility::Hidden)}
            else{s.policy(id)==0||s.policy(id)==3&&r.height<67.};
        if direct&&matches!(p.kind,0|1)&&r.height>=100.{
            let w=(r.width*0.49).min(107.);
            btn(d,W::Sort(id),Rect::new(r.x+2.,r.y+1.,w-2.,28.),if live.desc{"Время ↓"}else{"Время ↕"},SOFT,BLUE);
            if chosen.is_some(){
                btn(d,W::Open(id),Rect::new(r.right()-w,r.y+1.,w-2.,28.),"Открыть",SOFT,JADE);
            }
            r.y+=31.;r.height-=31.;
        }
        if let Some(src)=p.source.and_then(|i|s.doc.get(i)).filter(|_|r.height>=110.){
            d.label(&short(&format!("← {}   ·   {}",src.name,if matches!(src.kind,3|7){"отбор"}else{"выбор"}),r.width-18.,12.),r.x+10.,r.y+12.,12,JADE);
            r.y+=23.;r.height-=23.;
        }
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        match p.kind{
            // The low, wide dock needs a common baseline and simultaneous comparison.
            1 if w>=355.&&h>=62.=>{
                if list.is_empty(){d.mid("Нет строк",r.center_x(),r.center_y(),14,DIM);return;}
                let per=((w-12.)/42.).floor() as usize;
                let pages=list.len().div_ceil(per);
                live.scroll_max.set(list.len().saturating_sub(per));
                let start=if pages>1{live.scroll.min(list.len()-per)}else{0};
                let count=per.min(list.len());
                let (l,span)=if pages>1{(x+36.,w-72.)}else{(x+6.,w-12.)};
                let cell=span/count as f64;
                let bar=(cell*0.57).min(64.);
                let base=r.bottom()-23.;
                let dy=h-43.;
                for percent in [0.,0.5,1.]{
                    d.rect(LINE,l,base-percent*dy,span,1.,0.);
                }
                for (col,&(i,j)) in list.iter().skip(start).take(count).enumerate(){
                    let at=l+col as f64*cell;
                    let mid=at+cell*0.5;
                    let hot=d.hit(A::Work(W::Choose(id,i)),at,y,cell-1.,h);
                    let on=chosen==Some(i);
                    let top=base-dy*j.seconds as f64/100.;
                    if hot||on{d.rect(if on{"#fc74371a"}else{"#5241bf12"},at,y,cell-1.,h,5.);}
                    d.rect(if on{CORAL}else if hot{BLUE}else{JADE},mid-bar/2.,top,bar,base-top,3.);
                    d.mid(&format!("{} с",j.seconds),mid,top-10.,12,if on{CORAL}else{INK});
                    d.mid(&j.id,mid,base+12.,12,if on{CORAL}else{DIM});
                }
                if start>0{text(d,W::Page(id,false),x+2.,r.center_y()-15.,30.,"←",false);}
                if start+count<list.len(){text(d,W::Page(id,true),r.right()-32.,r.center_y()-15.,30.,"→",false);}
            }
            0|1=>{
                let nav=h>74.&&list.len() as f64*31.>h;
                let scrollbar=nav&&s.doc.style[4]!=0;
                let space=h-if nav&&!scrollbar{30.}else{0.};
                let count=((space/31.) as usize).max(1);
                let start=live.scroll.min(list.len().saturating_sub(count));
                if list.is_empty(){d.mid("Нет строк",r.center_x(),r.center_y(),14,DIM);return;}
                let step=space.min(31.);
                let w=if scrollbar{w-14.}else{w};
                live.scroll_max.set(list.len().saturating_sub(count));
                for (n,&(i,j)) in list.iter().skip(start).take(count).enumerate(){
                    let v=y+n as f64*step;
                    let hot=d.hit(A::Work(W::Choose(id,i)),x+3.,v,w-6.,step-1.);
                    let on=chosen==Some(i);
                    if on||hot||n%2==1{d.rect(if on{"#d9f3ea"}else if hot{"#eeeaff"}else{"#f6f7fb"},x+4.,v,w-8.,step-1.,3.);}
                    d.label(&j.id,x+12.,v+step/2.,13,if on{JADE}else{INK});
                    if p.kind==0{
                        d.end(&format!("{} МБ",j.mb),x+w*0.64,v+step/2.,13,DIM);
                    }else{
                        d.rect(if on{CORAL}else{JADE},x+56.,v+step/2.-4.,(w-115.).max(0.)*j.seconds as f64/100.,8.,3.);
                    }
                    d.end(&format!("{} с",j.seconds),x+w-11.,v+step/2.,13,INK);
                }
                if scrollbar{
                    let track=s.doc.style[4]==1;
                    let hot=d.hit(A::Work(W::Scroll(id)),r.right()-14.,y,14.,h);
                    let size=(h*count as f64/list.len() as f64).max(23.);
                    let y0=y+(h-size)*start as f64/live.scroll_max.get().max(1) as f64;
                    if track{d.rect(SOFT,r.right()-14.,y,14.,h,0.);}
                    let width=if hot{10.}else if track{8.}else{4.};
                    d.rect(if hot{BLUE}else{"#8591ac"},r.right()-7.-width/2.,y0,width,size,4.);
                }else if nav{
                    if start>0{text(d,W::Page(id,false),x+5.,r.bottom()-30.,65.,"Выше",false);}
                    if start+count<list.len(){text(d,W::Page(id,true),r.right()-70.,r.bottom()-30.,65.,"Ниже",false);}
                }
            }
            2=>{
                if let Some(i)=chosen{
                    let j=&self.jobs[i];
                    d.label(&j.id,x+13.,y+24.,24,JADE);
                    d.label(&format!("{} МБ   ·   {} с",j.mb,j.seconds),x+13.,y+60.,16,INK);
                    if h>108.{d.label(&format!("jobs   /   строка {}",i+1),x+13.,y+99.,13,DIM);}
                }else{d.mid(if p.source.is_none(){"Нужна связь"}else{"Выбери строку"},r.center_x(),r.center_y(),14,DIM);}
            }
            3=>{
                d.mid(&format!("от {} с",floor),r.center_x(),y+19.,18,INK);
                if h>=70.{
                    let rr=Rect::new(x+16.,y+34.,w-32.,32.);
                    d.hit(A::Work(W::Slide(id)),rr.x,rr.y,rr.width,rr.height);
                    let u=rr.width*floor as f64/100.;
                    d.rect(LINE,rr.x,rr.center_y()-3.,rr.width,6.,3.);
                    d.rect(BLUE,rr.x,rr.center_y()-3.,u,6.,3.);
                    d.dot(BLUE,rr.x+u,rr.center_y(),8.);
                }
                if h>=105.{
                    for j in 0..2{text(d,W::Number(id,j==1),x+10.+j as f64*(w/2.-5.),y+71.,w/2.-15.,if j==1{"+ 5"}else{"− 5"},false);}
                }
                if h>139.{d.mid(&format!("{} из {} заданий",list.len(),self.jobs.len()),r.center_x(),y+131.,13,DIM);}
            }
            4=>{
                let (n,mb,secs)=list.iter().filter(|(i,_)|chosen.is_none_or(|j|j==*i))
                    .fold((0,0,0),|(n,a,b),(_,j)|(n+1,a+j.mb,b+j.seconds));
                d.label(&format!("{n} записей"),x+14.,y+20.,15,DIM);
                d.label(&format!("{mb} МБ"),x+14.,y+53.,22,INK);
                d.label(&format!("{secs} с"),x+14.,y+85.,18,JADE);
            }
            5=>{
                let text=s.typing.as_ref().filter(|(a,_)|*a==W::Write(id)).map(|(_,t)|format!("{t}│"))
                    .unwrap_or_else(||if p.text.is_empty(){"Нажми, чтобы писать…".into()}else{p.text.clone()});
                d.hit(A::Work(W::Write(id)),x,y,w,h);
                d.rect("#fff9e6",x,y,w,h,0.);
                let mut v=y+19.;
                for line in text.split('\n'){
                    for chunk in line.chars().collect::<Vec<_>>().chunks(((w-26.)/9.).max(1.) as usize){
                        d.label(&chunk.iter().collect::<String>(),x+12.,v,15,INK);v+=21.;
                    }
                }
            }
            _=>{
                let scale=(w/378.).min(h/520.);
                let (a,b)=(r.center_x()-189.*scale,r.center_y()-260.*scale);
                d.rect("#132f31",x,y,w,h,0.);
                d.c.save();d.c.translate(a,b);d.c.scale(scale,scale);
                let mut pocket=Surface{c:d.c,x:d.x+a*d.scale,y:d.y+b*d.scale,scale:scale*d.scale,
                    hits:vec![],hot:match d.hot{Some(A::Work(W::Key(i,k))) if id==i=>Some(k),_=>None},geometry:None};
                live.pocket.draw(&mut pocket,true);
                let bottom=d.y+r.bottom()*d.scale;
                d.hits.extend(pocket.hits.into_iter().filter(|(_,area)|area.bottom()<=bottom)
                    .map(|(k,rect)|(A::Work(W::Key(id,k)),rect)));
                d.c.restore();
            }
        }
    }

    fn work_popup(&self,d:&mut Draw<'_>,w:f64,h:f64,y:f64){
        let s=&self.work;
        d.hits.retain(|(a,_)|matches!(a,A::Tab(_)|A::Back|A::Forward|A::Refresh|A::ExitWeb|A::Home));
        d.rect("#12172458",0.,y,w,h-y,0.);
        if let Overlay::Sheet(i)=s.overlay{
            let Some(p)=s.doc.get(i)else{return;};
            let width=(w-10.).min(480.);
            let height=(h-y-12.).min(620.);
            let x=w-width-5.;
            let v=h-height-6.;
            dismiss_area(d,w,h,y,Rect::new(x,v,width,height));
            d.rect(PAPER,x,v,width,height,12.);
            mark(d,p.kind,x+12.,v+10.);
            d.label(&short(&p.name,width-115.,16.),x+44.,v+22.,16,INK);
            text(d,W::Close,x+width-49.,v+6.,39.,"×",false);
            let mut top=v+45.;
            if matches!(s.policy(i),1|2|4|6)&&height>163.{
                self.panel_commands(d,p,Rect::new(x+6.,top,width-12.,39.),false);top+=39.;
            }
            self.panel_body(d,p,Rect::new(x+6.,top,width-12.,v+height-top-7.));
            return;
        }
        if s.overlay==Overlay::Breakdown{self.review_view(d,w,h,y);return;}
        let (width,height)=match s.overlay{
            Overlay::Style=>(578.,if w<495.{388.}else{342.}),
            Overlay::Chrome=>(916.,448.),
            Overlay::Atlas=>(980.,580.),
            Overlay::Gallery if h-y>=215.=>(870.,548.),
            _=>(0.,0.),
        };
        if width>0.{
            let width=(w-16.).min(width);
            let height=(h-y-16.).min(height);
            let area=Rect::new((w-width)/2.,(h+y-height)/2.,width,height);
            dismiss_area(d,w,h,y,area);
            match s.overlay{
                Overlay::Style=>self.style_editor(d,area),
                Overlay::Chrome=>self.chrome_editor(d,area),
                Overlay::Atlas=>self.atlas_view(d,area),
                _=>self.gallery(d,area,true),
            }
            return;
        }
        let width=(w-18.).min(480.);
        let x=(w-width)/2.;
        let top=y+8.;
        let height=(h-y-16.).min(458.);
        let mut items:Vec<(W,String,bool)>=vec![];
        let selected=s.doc.get(s.focus);
        let title=if let Some((a,t))=s.typing.as_ref().filter(|(a,_)|!matches!(a,W::Write(_)|W::Compose(_))){
            dismiss_area(d,w,h,y,Rect::new(x,top,width,height.min(169.)));
            d.rect(PAPER,x,top,width,height.min(169.),12.);
            d.label(if *a==W::Name{"Имя проекта"}else{"Имя панели"},x+18.,top+24.,17,INK);
            d.label(&format!("{}│",short(t,width-54.,16.)),x+18.,top+65.,16,BLUE);
            text(d,W::Close,x+14.,top+98.,width-28.,"Готово",true);
            return;
        }else{match s.overlay{
            Overlay::Project=>{
                let mut add=|a,t:&str,on|items.push((a,t.to_owned(),on));
                add(W::Gallery,"Коллекция",false);add(W::Breakdown,"Разбор проекта",false);
                add(W::Style,"Окно",false);
                #[cfg(feature="boring-inspection")]
                if self.mount.is_none(){add(W::Audit(0),"Проверка интерфейса",false);}
                add(W::Atlas,"Архив разборов",false);
                add(W::Chrome,"Кнопки и стыки",false);
                add(W::Lab,"Макеты",false);add(W::Trial,"Задача S06",false);
                add(W::New,"Чистый лист",false);add(W::Example,"Пример",false);
                add(W::Name,"Имя проекта",false);
                if self.mount.is_some(){add(W::Shell,if s.standalone{"В устройство"}else{"Отдельно"},false);
                    add(W::Devices,"Устройства",false);}
                add(W::ShowMenu,"Меню",s.doc.menu);add(W::ShowDock,"Док",s.doc.dock);
                add(W::Store,"Запомнить",false);if s.saved.is_some(){add(W::Restore,"Восстановить",false);}
                add(W::Export,"Экспорт JSON",false);
                #[cfg(target_arch="wasm32")]
                if self.mount.is_none(){add(W::Publish,"Приложение HTML",false);}
                add(W::Track,if self.take.active{"Стоп записи"}else{"Запись"},self.take.active);
                add(W::Snapshot,"Снимок",false);
                add(W::Terminal,"Терминал",false);if self.mount.is_some(){add(W::Study,"Исследование",false);}
                if !s.past.is_empty(){add(W::Undo,"Отменить",false);}
                if !s.future.is_empty(){add(W::Redo,"Повторить",false);}
                "Проект"
            }
            Overlay::Gallery=>{
                for (i,t) in workshop::LABELS.iter().enumerate(){items.push((W::Pattern(i),t.to_string(),false));}
                items.push((W::Atlas,"Атлас".into(),false));
                "Образцы"
            }
            Overlay::Lab=>{
                items.push((W::Gallery,"Коллекция".into(),false));
                items.push((W::Style,"Окно и панели".into(),false));
                items.push((W::Layouts,format!("Вид · {}",if s.doc.canvas.is_some(){"Доки"}else if s.phone.get(){MOBILE[s.doc.layout]}else{LAYOUT_NAMES[s.doc.layout]}),false));
                items.push((W::Planes,format!("Команды · {}",PLANE_NAMES[s.doc.plane]),false));
                if !s.doc.panels.is_empty(){
                    for k in 3..=6{items.push((W::Pattern(k),workshop::LABELS[k].into(),false));}
                }
                items.push((W::Trial,"Задача S06".into(),false));
                items.push((W::ResetTrial,"Сбросить выбор".into(),false));
                if let Some(p)=selected{
                    items.push((W::Sheet(p.id),"Открыть листом".into(),false));
                    items.push((W::Fit(p.id),if s.zoom.is_some(){"Вернуть все"}else{"Развернуть панель"}.into(),false));
                }
                "Макеты и команды"
            }
            Overlay::Layouts=>{
                items.push((W::Canvas,"Вложенные доки".into(),s.doc.canvas.is_some()));
                for (i,t) in (if s.phone.get(){MOBILE}else{LAYOUT_NAMES}).iter().enumerate(){items.push((W::Layout(i),t.to_string(),s.doc.canvas.is_none()&&i==s.doc.layout));}
                "Компоновка"
            }
            Overlay::Planes=>{
                for (i,t) in PLANE_NAMES.iter().enumerate(){items.push((W::Plane(i),t.to_string(),i==s.doc.plane));}
                if let Some(p)=selected{
                    for (i,t) in [(6,"Как в проекте"),(0,"Без полосы"),(3,"Своя полоса"),(2,"В общую")]{
                        items.push((W::Override(i),format!("{} · {t}",short(&p.name,64.,13.)),s.doc.overrides.get(&p.id).copied().unwrap_or(6)==i));
                    }
                }
                "Команды"
            }
            Overlay::Detail(id)|Overlay::Source(id)=>{
                let deep=matches!(s.overlay,Overlay::Source(_));
                let hh=height.min(238.);
                dismiss_area(d,w,h,y,Rect::new(x,top,width,hh));
                d.rect(PAPER,x,top,width,hh,12.);
                let Some(i)=s.selected(id,&self.jobs)else{text(d,W::Back,x+12.,top+12.,78.,"Назад",true);return;};
                let j=&self.jobs[i];
                d.label(if deep{"Исходная строка"}else{"Запись"},x+18.,top+24.,15,DIM);
                d.label(&j.id,x+18.,top+66.,25,JADE);
                d.label(&format!("{} МБ      {} с",j.mb,j.seconds),x+18.,top+99.,17,INK);
                if hh>=211.{
                    let data=if deep{format!("jobs.csv   /   {}   /   {}   /   {}",j.id,j.mb,j.seconds)}
                        else{format!("Задания   /   строка {}",i+1)};
                    d.label(&data,x+18.,top+137.,14,DIM);
                }
                text(d,W::Back,x+14.,top+hh-44.,89.,"Назад",false);
                if !deep{text(d,W::Source,x+width-145.,top+hh-44.,131.,"К источнику",true);}
                return;
            }
            Overlay::Devices=>{
                if let Some(mount)=&self.mount{items.extend_from_slice(&mount.options);}
                "Устройства"
            }
            Overlay::Palette=>{
                if s.doc.panels.len()<self.panel_limit(){
                    for (i,t) in TITLES.iter().enumerate(){items.push((W::Add(i),t.to_string(),false));}
                    "Добавить панель"
                }else{"Достигнут предел панелей"}
            }
            Overlay::Wire=>{
                for p in &s.doc.panels{
                    if s.doc.linkable(s.focus,p.id){
                        items.push((W::Connect(p.id),format!("→ {}",p.name),p.source==Some(s.focus)));
                    }
                }
                if selected.is_some_and(|p|p.source.is_some()){items.push((W::Disconnect,"Отвязать вход".into(),false));}
                if items.is_empty(){"Нет подходящих входов"}else{"Куда передать выбор"}
            }
            _=>{
                for p in &s.doc.panels{
                    let a=if s.overlay==Overlay::Menu{W::Jump(p.id)}else{W::Focus(p.id)};
                    items.push((a,if s.hidden.contains(&p.id){format!("+ {}",p.name)}else{p.name.clone()},s.focus==p.id));
                }
                if s.overlay==Overlay::Layers&&selected.is_some(){
                    items.push((W::Rename,"Имя панели".into(),false));
                    items.push((W::Pin,"В док".into(),selected.is_some_and(|p|p.pinned)));
                    items.push((W::Remove,"Удалить".into(),false));
                    if selected.is_some_and(|p|p.source.is_some()){items.push((W::Disconnect,"Отвязать вход".into(),false));}
                }
                if s.overlay==Overlay::Menu{"Меню"}else{"Панели"}
            }
        }};
        let cols=if items.len()<=5&&height>=308.{1}else{2};
        let space=height-56.;
        let page_size=((space/42.).floor() as usize).max(1)*cols;
        let paging=items.len()>page_size;
        let count=if paging{(((space-34.)/35.).floor() as usize).max(1)*cols}else{page_size};
        let start=(s.overlay_page*count).min(items.len().saturating_sub(1));
        let n=(items.len()-start).min(count).div_ceil(cols).max(1);
        let step=((space-if paging{34.}else{0.})/n as f64).min(48.);
        let hh=56.+step*n as f64+if paging{34.}else{0.};
        dismiss_area(d,w,h,y,Rect::new(x,top,width,hh));
        d.rect(PAPER,x,top,width,hh,12.);
        d.label(title,x+15.,top+24.,16,INK);
        text(d,W::Close,x+width-49.,top+8.,39.,"×",false);
        if items.is_empty(){d.label("Добавь таблицу или диаграмму",x+15.,top+67.,14,DIM);}
        for (j,(action,t,active)) in items.iter().skip(start).take(count).enumerate(){
            let cw=(width-22.)/cols as f64;
            let u=x+12.+(j%cols) as f64*cw;
            let v=top+48.+(j/cols) as f64*step;
            btn(d,*action,Rect::new(u,v,cw-5.,step-4.),&short(t,cw-15.,13.),
                if *active{BLUE}else{SOFT},if *active{PAPER}else{INK});
        }
        if paging{
            if start>0{text(d,W::Page(0,false),x+12.,top+hh-36.,83.,"Назад",false);}
            if start+count<items.len(){text(d,W::Page(0,true),x+width-98.,top+hh-36.,83.,"Дальше",false);}
        }
    }
}


impl Boring{
    fn panel_commands(&self,d:&mut Draw<'_>,p:&Panel,bar:Rect,shared:bool){
        let s=&self.work;
        let id=p.id;
        let (x,y,w)=(bar.x,bar.y,bar.width);
        let rail=shared&&bar.height>90.;
        let dark=rail&&s.doc.style[0]==1;
        d.rect(if dark{"#1d2535"}else if shared{"#dadff3"}else{"#edf0fa"},x,y,w,bar.height,0.);
        let mut v=y+4.;
        let mut u=x+5.;
        if shared&&w>440.{
            d.label(&short(&p.name,135.,13.),x+12.,bar.center_y(),13,INK);
            u+=149.;
        }
        let end=bar.right()-5.;
        let full=w>=254.;
        let mut tool=|cmd:W,name:&str,width:f64,active:bool|{
            if rail{
                if v+34.<=bar.bottom(){
                    let name=if w<92.{match cmd{W::Fit(_)=>if s.zoom.is_some(){"Назад"}else{"На весь"},W::Find(_)=>"Строки",W::Clear(_)=>"Сброс",_=>name}}else{name};
                    btn(d,cmd,Rect::new(x+4.,v,w-8.,33.),name,if active{BLUE}else if dark{"#2a3447"}else{PAPER},if active||dark{PAPER}else{INK});
                    v+=37.;
                }
                return;
            }
            if u+width>end{return;}
            btn(d,cmd,Rect::new(u,y+4.,width,bar.height-8.),name,if active{BLUE}else{PAPER},if active{PAPER}else{INK});
            u+=width+5.;
        };
        match p.kind{
            0|1=>{
                let desc=s.live[&id].desc;
                let width=if full{95.}else{(w-18.)/2.};
                tool(W::Sort(id),if desc{"Время ↓"}else{"Время ↕"},width,desc);
                if s.selected(id,&self.jobs).is_some(){tool(W::Open(id),"Открыть",width,false);}
            }
            7=>{
                let set=s.selection(id).is_some();
                tool(if set{W::Clear(id)}else{W::Sample(id)},if set{"Сбросить"}else{"Рамка"},82.,set);
                if s.doc.panels.iter().any(|q|q.kind==0&&q.source==Some(id)){tool(W::Find(id),"К строкам",87.,false);}
            }
            8=>tool(W::Primary(id),"Отправить",96.,false),
            9=>tool(W::Primary(id),"Период",86.,false),
            12=>tool(W::Primary(id),if s.live[&id].enabled{"Пуск"}else{"Пауза"},78.,s.live[&id].enabled),
            10=>tool(W::Primary(id),"Связь",76.,s.live[&id].enabled),
            2 if s.selected(id,&self.jobs).is_some()=>tool(W::Open(id),"Открыть",98.,false),
            _=>{}
        }
        tool(W::Fit(id),if s.zoom.is_some(){"Вернуть"}else{"Развернуть"},101.,false);
    }

    fn arrangement(&self,d:&mut Draw<'_>,b:Rect){
        let s=&self.work;
        let all:Vec<_>=s.visible().filter(|p|!self.external_panel(p.id)).collect();
        let n=all.len();
        if n==0{return;}
        let group=|d:&mut Draw<'_>,r:Rect,tabs:&[&Panel]|{
            if tabs.is_empty(){return;}
            let active=tabs.iter().find(|p|p.id==s.focus)
                .or_else(||tabs.iter().find(|p|s.tabs[p.zone]==p.id)).copied().unwrap_or(tabs[0]);
            self.group_tabs(d,r,tabs,active.id);
        };
        if let Some(p)=s.zoom.filter(|&id|!self.external_panel(id)).and_then(|id|s.doc.get(id)){
            group(d,b,&[p]);return;
        }
        let (x,y,w,h)=(b.x,b.y,b.width,b.height);
        let mode=s.doc.layout;
        if n==1||mode==3||w<475.&&!(mode==2&&h>=390.)||h<162.{
            group(d,b,&all);return;
        }
        let a=&all[..1];
        let rest=&all[1..];
        let gutter=if s.doc.style[3]==1{1.}else{9.};
        let frac=|z:usize|s.preview.filter(|(i,_)|*i==z).map_or(s.doc.sizes[z-1],|(_,v)|v) as f64/100.;
        match mode{
            2 if h>=350.=>{
                let bottom=(h*frac(3)).clamp(154.,h-170.);
                let top=h-gutter-bottom;
                group(d,Rect::new(x,y,w,top),a);
                group(d,Rect::new(x,y+top+gutter,w,bottom),rest);
                self.divider(d,3,Rect::new(x,y+top,w,gutter));
            }
            5 if h>=338.&&n>2=>{
                let cells=4.min(n);
                let half=(w-gutter)*0.5;
                let row=(h-gutter)*0.5;
                for i in 0..cells{
                    let left=x+(i%2) as f64*(half+gutter);
                    let top=y+(i/2) as f64*(row+gutter);
                    let width=if i==2&&cells==3{w}else{half};
                    let end=if i+1==cells{n}else{i+1};
                    group(d,Rect::new(left,top,width,row),&all[i..end]);
                }
            }
            1|7=>{
                let folded=mode==7&&s.folded;
                let left=if folded{41.}else{(w*frac(1)).clamp(215.,w-230.)};
                if mode==7{
                    btn(d,W::Fold,Rect::new(x,y,left,32.),if folded{"›"}else{"‹   Свернуть"},NIGHT,PAPER);
                    if !folded{group(d,Rect::new(x,y+37.,left,h-37.),rest);}
                }else{group(d,Rect::new(x,y,left,h),rest);}
                if !folded{self.divider(d,1,Rect::new(x+left,y,gutter,h));}
                group(d,Rect::new(x+left+gutter,y,w-left-gutter,h),a);
            }
            _=>{
                let ratio=match mode{
                    6 if s.focus!=a[0].id=>0.62,
                    6=>0.32,
                    4=>0.46,
                    _=>0.5,
                };
                let right=(w*ratio).clamp(214.,w-229.);
                let left=w-right-gutter;
                let u=x+left+gutter;
                group(d,Rect::new(x,y,left,h),a);
                if mode==4&&n>=3&&h>=342.{
                    // Right child split is local to this group. Its bottom tab stack
                    // keeps its own selected panel when the top table takes focus.
                    let low=(h*frac(3)).clamp(130.,h-206.);
                    let v=y+h-low;
                    group(d,Rect::new(u,y,right,h-low-gutter),&rest[..1]);
                    group(d,Rect::new(u,v,right,low),&rest[1..]);
                    self.divider(d,3,Rect::new(u,v-gutter,right,gutter));
                }else{group(d,Rect::new(u,y,right,h),rest);}
            }
        }
    }
}
