//! A continuous desktop field around independently framed content.
//! The footer and caption share paint but never overlap the window buttons.
use super::*;
use super::super::workshop::ROOMS;

const BASE:&str="#191a20";
const CANVAS:&str="#101015";
const STRIP:&str="#24252e";
const QUIET:&str="#b4b8c5";
const ICE:&str="#76d9fa";

fn item(d:&mut Draw<'_>,cmd:W,r:Rect,name:&str,color:&str){
    if d.hit(A::Work(cmd),r.x,r.y,r.width,r.height){
        d.rect("#ffffff10",r.x,r.y,r.width,r.height,5.);
        d.rect(ICE,r.x+6.,r.bottom()-2.,r.width-12.,2.,0.);
    }
    let (u,v)=(r.x+14.,r.center_y());
    let icon=r.width>68.&&matches!(cmd,W::Gallery|W::Lab|W::Style|W::Transfer(_)|W::MaximizePane|W::Devices);
    if icon{
        match cmd{
            W::Gallery=>for i in 0..4{
                d.rect(color,u-6.+(i%2) as f64*7.,v-6.+(i/2) as f64*7.,5.4,5.4,1.);
            }
            W::Lab=>{
                d.rect(color,u-6.,v-6.,4.,12.,1.);
                d.rect(color,u,v-6.,7.,5.,1.);
                d.rect(color,u,v+1.,7.,5.,1.);
            }
            W::Style|W::Devices=>{
                d.path(color,&[(u-7.,v-5.),(u+7.,v-5.),(u+7.,v+5.),(u-7.,v+5.),(u-7.,v-5.)],1.3);
                if cmd==W::Style{d.rect(color,u-7.,v-3.,14.,1.,0.);}
                else{d.rect(color,u-3.,v+7.,6.,1.,0.);}
            }
            W::Transfer(_) if name=="Пауза"=>{
                d.rect(color,u-4.,v-5.,3.,10.,0.8);
                d.rect(color,u+1.,v-5.,3.,10.,0.8);
            }
            W::Transfer(_)=>d.path(color,&[(u-4.,v-6.),(u+5.,v),(u-4.,v+6.)],0.),
            _=>for sx in [-1.,1.]{for sy in [-1.,1.]{
                d.path(color,&[(u+sx*6.,v+sy*2.),(u+sx*6.,v+sy*6.),(u+sx*2.,v+sy*6.)],1.4);
            }}
        }
    }
    d.mid(name,r.center_x()+if icon{10.}else{0.},r.center_y(),13,color);
}

impl Boring{
    pub(super) fn unified_top(&self,d:&mut Draw<'_>,r:Rect,drag:bool){
        let s=&self.work;
        if s.doc.chrome.is_some(){self.band(d,r,0,drag);return;}
        let (w,h)=(r.width,r.height);
        d.rect(BASE,r.x,r.y,w,h,0.);
        let cy=r.center_y();
        let width=(w*0.19).clamp(74.,148.);
        d.rect("#9795fa",r.x+12.,cy-9.,18.,18.,5.);
        for n in 0..3{
            d.rect(PAPER,r.x+16.+4.*n as f64,cy-4.+(n%2) as f64*2.,2.,8.,1.);
        }
        let name=short(&s.doc.name,width-23.,13.);
        if self.browsing.is_some(){
            d.label(&name,r.x+41.,cy,15,PAPER);
            item(d,W::Layers,Rect::new(r.x+width+28.,r.y+2.,85.,h-4.),"Панели",QUIET);
            item(d,W::Snapshot,Rect::new(r.x+width+118.,r.y+2.,85.,h-4.),"Снимок",QUIET);
            return
        }
        item(d,W::Project,Rect::new(r.x+33.,r.y+2.,width,h-4.),&format!("{name}  ▾"),PAPER);
        let mut x=r.x+width+34.;
        let space=(w*0.07).clamp(22.,90.);
        if drag{d.hit(A::Frame(11),x,r.y+4.,space,h-6.);}
        x+=space;
        for (a,l,size) in [(W::Gallery,"Образцы",99.),(W::Lab,"Макеты",89.),(W::Style,"Окно",75.)]{
            if x+size>r.right()-31.{break;}
            item(d,a,Rect::new(x,r.y+2.,size,h-4.),l,QUIET);
            x+=size;
        }
        if drag{d.hit(A::Frame(0),x,r.y+4.,(r.right()-x).max(1.),h-6.);}
    }

    pub(super) fn unified_bottom(&self,d:&mut Draw<'_>,r:Rect,drag:bool){
        let s=&self.work;
        if s.doc.chrome.is_some(){self.band(d,r,10,drag);return;}
        let y=r.y+2.;
        let height=r.height-4.;
        d.rect(BASE,r.x,r.y,r.width,r.height,0.);
        let x=r.x+7.;
        item(d,if s.doc.menu{W::Menu}else{W::Layers},Rect::new(x,y,105.,height),"Панели   ▴",QUIET);
        let main=r.center_x()-78.;
        if drag{d.hit(A::Frame(12),x+106.,y,main-x-106.,height);}
        item(d,W::MaximizePane,Rect::new(main,y,137.,height),
            if s.zoom.is_some(){"Все панели"}else{"Только активная"},QUIET);
        let mut right=r.right()-85.;
        if self.browsing.is_some(){
            item(d,W::Export,Rect::new(right-27.,y,102.,height),"Экспорт","#ffce7b");
            return
        }
        item(d,W::Run,Rect::new(right,y,78.,height),"Правка","#ffce7b");
        right-=110.;
        if let Some(mount)=&self.mount{
            item(d,W::Devices,Rect::new(right,y,105.,height),if s.standalone{"Устройства"}else{mount.label},QUIET);
        }else{
            item(d,W::Snapshot,Rect::new(right,y,105.,height),"Снимок",QUIET);
        }
        if r.width>806.{
            right-=112.;
            if self.mount.is_some(){item(d,W::Shell,Rect::new(right,y,110.,height),if s.standalone{"В устройство"}else{"Отдельно"},QUIET);}
            else{item(d,W::Export,Rect::new(right,y,110.,height),"Экспорт",QUIET);}
        }
        if drag&&right>main+138.{d.hit(A::Frame(13),main+138.,y,right-main-138.,height);}
    }

    pub(super) fn transfers(&self,d:&mut Draw<'_>,p:&Panel,r:Rect){
        let live=&self.work.live[&p.id];
        let paused=live.enabled;
        let margin=if r.width>482.{28.}else{12.};
        let x=r.x+margin;
        let y=r.y+7.;
        let w=r.width-2.*margin;
        let end=x+w;
        d.rect(CANVAS,r.x,r.y,r.width,r.height,0.);
        if r.height<83.{d.mid("Передачи",r.center_x(),r.center_y(),15,PAPER);return;}
        d.label("Передачи",x,y+20.,if w>238.{22}else{16},PAPER);
        let bw=if w>231.{102.}else{61.};
        item(d,W::Transfer(p.id),Rect::new(end-bw,y+3.,bw,35.),if paused{"Пуск"}else{"Пауза"},ICE);
        if r.height<171.{return;}
        let large=r.height>322.;
        let row=(w*0.43).min(127.);
        for (i,t) in ["Скорость","Диски"].iter().enumerate(){
            let u=x+i as f64*row;
            item(d,W::Metric(p.id,i),Rect::new(u,y+44.,row,31.),t,if live.sheet==i{PAPER}else{QUIET});
            if live.sheet==i{d.rect(ICE,u+3.,y+75.,row-6.,2.,0.);}
        }
        let v=y+90.;
        let available=r.bottom()-v-12.;
        let height=if large{(available-12.)*0.55}else{available};
        let storage=|d:&mut Draw<'_>,v:f64,hh:f64|{
            d.rect("#1c1d23",x,v,w,hh,8.);
            for (i,(label,value,tint)) in [("Архив",0.76,"#87e2bc"),("Проекты",0.54,"#f7b564")].iter().enumerate(){
                let top=v+i as f64*hh*0.5;
                d.label(label,x+12.,top+hh*0.19,13,PAPER);
                if w>185.{d.end(&format!("{:.0} ГБ из 500",500.*value),end-12.,top+hh*0.19,12,QUIET);}
                d.rect("#373941",x+12.,top+hh*0.34,w-24.,5.,3.);
                d.rect(tint,x+12.,top+hh*0.34,(w-24.)*value,5.,3.);
            }
        };
        let rates=|d:&mut Draw<'_>,v:f64,hh:f64|{
            d.rect("#1c1d23",x,v,w,hh,8.);
            let left=x+if w>249.{107.}else{71.};
            for i in 0..2{
                let base=v+hh*(0.44+0.48*i as f64);
                let tint=if i==0{"#99a5ff"}else{"#f497b7"};
                let t=if i==0{"Приём"}else{"Отдача"};
                d.label(t,x+12.,base-hh*0.3,13,QUIET);
                if hh>91.{d.label(if paused{"0 МБ/с"}else if i==0{"26 МБ/с"}else{"9 МБ/с"},x+12.,base-hh*0.12,12,PAPER);}
                let pts:Vec<_>=(0..85).map(|j|{
                    let f=j as f64/84.;
                    let amplitude=if paused&&j>55{0.}else{
                        (0.32+0.31*(f*6.+i as f64).sin()+0.1*(f*23.).cos()+
                            0.18*(f*91.+i as f64).sin().abs()+0.22*f).clamp(0.01,0.95)
                    };
                    (left+(end-left-12.)*f,base-hh*0.39*amplitude)
                }).collect();
                let mut fill=pts.clone();fill.push((end-12.,base));fill.push((left,base));
                d.path(if i==0{"#99a5ff1c"}else{"#f497b71c"},&fill,0.);
                d.path(tint,&pts,1.4);
            }
        };
        if live.sheet==0{
            rates(d,v,height);
            if large{storage(d,v+height+12.,available-height-12.);}
        }else{
            storage(d,v,height);
            if large{rates(d,v+height+12.,available-height-12.);}
        }
    }

    pub(super) fn side_chat(&self,d:&mut Draw<'_>,p:&Panel,r:Rect){
        let s=&self.work;
        let id=p.id;
        let l=&s.live[&id];
        let (x,y,w,h)=(r.x+10.,r.y+5.,r.width-20.,r.height-10.);
        let end=x+w;
        let index=s.route(id);
        d.rect(CANVAS,r.x,r.y,r.width,r.height,0.);
        if h<64.{return;}
        let people=l.sheet!=0;
        d.label(if people{"Участники"}else{"Чат"},x+4.,y+19.,16,PAPER);
        if w>177.{item(d,W::SwitchChat(id),Rect::new(end-92.,y+2.,92.,34.),if people{"Чат"}else{"Участники"},QUIET);}
        else{item(d,W::SwitchChat(id),Rect::new(end-29.,y+2.,29.,34.),"⇄",QUIET);}
        d.rect(ICE,x+3.,y+39.,if people{81.}else{35.},2.,0.);
        if h<106.{return;}
        let names=["Даша","Роман","Алексей"];
        for i in 0..if people{3}else{1}{
            let top=y+64.+50.*i as f64;
            if top+20.>r.bottom(){break;}
            d.dot(["#ef91bd","#9499ff","#58b6db"][i],x+18.,top,15.);
            d.mid(["Д","Р","А"][i],x+18.,top,14,INK);
            d.dot("#66dab2",x+30.,top+10.,4.);
            d.label(if people{names[i]}else{ROOMS[index]},x+43.,top-6.,13,PAPER);
            d.label("в сети",x+43.,top+10.,12,QUIET);
        }
        if people||h<135.{return;}
        let input=r.bottom()-51.;
        let draft=s.typing.as_ref().filter(|(a,_)|*a==W::Compose(id)).map(|(_,t)|format!("{t}│"))
            .unwrap_or_else(||l.draft.clone());
        let hot=d.hit(A::Work(W::Compose(id)),x,input,w-42.,38.);
        d.rect(if hot{"#353845"}else{STRIP},x,input,w-42.,38.,9.);
        d.label(&short(if draft.is_empty(){"Сообщение"}else{&draft},w-56.,13.),x+9.,input+19.,13,QUIET);
        btn(d,W::Post(id),Rect::new(end-38.,input,38.,38.),"↑","#383954",ICE);
        let mut bottom=input-11.;
        for (mine,msg) in l.messages.iter().rev().filter(|q|q.0==index).map(|q|(true,q.1.as_str()))
            .chain([(true,"Сверю в архиве."),(false,"Получил файлы?")]){
            let len=(msg.chars().count() as f64*8.2+20.).min(w-12.);
            let u=if mine{end-len}else{x};
            let chars:Vec<_>=msg.chars().collect();
            let lines=chars.chunks(((len-17.)/8.3).max(1.) as usize);
            let height=lines.len() as f64*18.+15.;
            if bottom-height<y+91.{break;}
            d.rect(if mine{"#343557"}else{STRIP},u,bottom-height,len,height,11.);
            for (j,line) in lines.enumerate(){d.label(&line.iter().collect::<String>(),u+8.,bottom-height+16.+j as f64*18.,13,PAPER);}
            bottom-=height+8.;
        }
    }
}


use super::super::chrome::{NAMES as TOOLS,SMALL};
impl Boring{
    fn band(&self,d:&mut Draw<'_>,r:Rect,start:usize,drag:bool){
        let s=&self.work;
        let strip=s.doc.strip();
        d.rect(BASE,r.x,r.y,r.width,r.height,0.);
        // Keep a way back when the author did not place the editor command.
        let escape=start==10&&!strip.contains(&10);
        let width=(r.width-if escape{80.}else{0.})/10.;
        if escape{item(d,W::Run,Rect::new(r.right()-80.,r.y+2.,78.,r.height-4.),"Правка","#ffce7b");}
        for j in 0..10{
            let i=j+start;
            let k=strip[i];
            let cell=Rect::new(r.x+width*j as f64,r.y+3.,width,r.height-6.);
            if k==1&&drag{
                let hot=d.hit(A::Frame(i as u8+14),cell.x,cell.y,cell.width,cell.height);
                if hot{for n in -1..=1{d.dot(QUIET,cell.center_x()+n as f64*6.,cell.center_y(),1.4);}}
            }
            if let Some(op)=s.command(k){
                let label=match k{
                    2=>s.doc.name.as_str(),7 if s.zoom.is_some()=>"Все",
                    12 if self.take.active=>"Стоп",_=>TOOLS[k],
                };
                let color=match k{2|13=>ICE,10=>"#ffce7b",12 if self.take.active=>"#ff7d83",_=>QUIET};
                let icon=if width>68.&&matches!(k,3|4|5|7|8){26.}else{5.};
                item(d,op,cell,&short(label,width-icon,12.),color);
            }
        }
    }

    pub(super) fn chrome_editor(&self,d:&mut Draw<'_>,b:Rect){
        let s=&self.work;
        let strip=s.doc.strip();
        let width=b.width.min(916.);
        let height=b.height.min(448.);
        let (x,y,w)=(b.center_x()-width/2.+12.,b.y,width-24.);
        let narrow=width<544.;
        d.rect("#f6f7fc",x-12.,y,width,height,12.);
        d.label(if narrow{"Полосы"}else{"Верх и низ окна"},x,y+21.,17,INK);
        text(d,W::ResetChrome,x+w-167.,y+5.,87.,"Очистить",false);
        text(d,W::Close,x+w-76.,y+5.,76.,"Готово",true);
        let room=height>312.;
        if room{d.label(if narrow{"Кнопка → место  ·  ↔ захват"}else{"Перетащи команду на полосу или выбери её и нажми на место. Захват двигает окно."},x,y+57.,13,DIM);}
        let start=y+if room{79.}else{40.};
        let cols=if narrow{5}else{7};
        let rows=if narrow{3}else{2};
        let unit=((height-(start-y)-6.)/(rows+4) as f64).min(57.);
        let cw=w/cols as f64;
        for (i,t) in TOOLS.iter().enumerate(){
            let v=start+(i/cols) as f64*unit;
            let active=s.tool==i;
            btn(d,W::Tool(i),Rect::new(x+(i%cols) as f64*cw,v,cw-3.,unit-4.),
                &short(t,cw-7.,12.),if active{BLUE}else if i==1{"#d9f3ee"}else{"#e6e9f4"},if active{PAPER}else{INK});
        }
        let base=start+unit*rows as f64;
        let label=if narrow{17.}else{56.};
        let cw=(w-label)/10.;
        for row in 0..2{
            let v=base+unit*(row as f64+0.22);
            d.label(if narrow{["↑","↓"][row]}else{["Верх","Низ"][row]},x,v+unit*0.42,13,DIM);
            d.rect(BASE,x+label,v,w-label,unit-3.,6.);
            for j in 0..10{
                let i=row*10+j;
                let k=strip[i];
                let u=x+label+cw*j as f64;
                let hot=d.hit(A::Work(W::Slot(i)),u,v,cw,unit-3.);
                let color=if hot{BLUE}else if k==1{"#255854"}else if k>1{"#39394a"}else{"#24252c"};
                d.rect(color,u+1.5,v+2.,cw-3.,unit-7.,4.);
                let t=if cw<54.||k<2{SMALL[k]}else{TOOLS[k]};
                d.mid(t,u+cw/2.,v+(unit-3.)/2.,12,if k==1{MINT}else{PAPER});
            }
        }
        let v=base+unit*2.7;
        let cell=w/3.;
        for i in 0..3{
            let value=if s.doc.line(i+1){"линия"}else{"остров"};
            let zone=if narrow{["Л","П","Н"][i]}else{EDGES[i+1]};
            btn(d,W::Seam(i+1),Rect::new(x+cell*i as f64,v,cell-4.,unit-3.),&format!("{zone} · {value}"),if s.doc.line(i+1){"#d9e7fa"}else{"#e4e6f0"},INK);
        }
        if let (Some(op),Some(pos))=(s.floating,s.pointer){
            let t=match op{W::Tool(i)=>i,W::Slot(i)=>strip[i],_=>0};
            let u=((pos.0-d.x)/d.scale+12.).clamp(x,x+w-92.);
            let v=((pos.1-d.y)/d.scale+10.).clamp(y,y+height-29.);
            d.rect(BLUE,u,v,92.,29.,7.);d.mid(TOOLS[t],u+46.,v+14.,13,PAPER);
        }
    }
}
