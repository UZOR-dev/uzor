//! Inline document and storyboard. Preview, full page and detail share a vector scene.
use super::*;

const PAPER:&str="#f6f7f5";
const INK:&str="#152d40";
const GREY:&str="#496578";
const TEAL:&str="#067b76";
const ORANGE:&str="#ad6107";
const RED:&str="#d83221";
const BLUE:&str="#2ba4fc";
const RULE:&str="#cdd8dd";

fn heading(d:&mut Draw<'_>,text:&str,x:f64,y:f64,w:f64,size:i32,color:&str){
    d.c.set_font(&format!("bold {size}px Inter"));
    let text=uzor::ui::css_box::ellipsize(d.c,text,w.max(1.));
    d.c.set_text_align(uzor::render::TextAlign::Left);
    d.c.set_text_baseline(uzor::render::TextBaseline::Middle);
    d.c.set_fill_color(color);
    d.c.fill_text(&text,x,y);
}

fn link(d:&mut Draw<'_>,a:Act,name:&str,x:f64,y:f64,width:f64){
    if width<36.{return}
    let text=fit(d,name,width-19.,14);
    let extent=(d.c.measure_text(&text)+19.).min(width);
    let hot=hit(d,a,Rect::new(x,y-11.,extent.max(28.),22.));
    let color=if hot{TEXT}else{BLUE};
    d.path(color,&[(x+3.,y-6.),(x+10.,y-6.),(x+13.,y-3.),(x+13.,y+6.),(x+3.,y+6.),(x+3.,y-6.)],1.);
    d.path(color,&[(x+9.,y-6.),(x+9.,y-2.),(x+13.,y-2.)],1.);
    d.label(&text,x+18.,y,14,color);
    if hot{d.rect(color,x+18.,y+9.,(extent-19.).max(1.),1.,0.);}
}

fn cells(kind:Attachment)->Vec<Rect>{
    if kind==Attachment::Report{
        vec![Rect::new(31.,114.,536.,292.),Rect::new(598.,114.,538.,292.),
            Rect::new(31.,435.,536.,281.),Rect::new(598.,435.,538.,281.)]
    }else{
        (0..6).map(|i|Rect::new(26.+i as f64%2.*520.,70.+(i/2) as f64*289.,506.,273.)).collect()
    }
}
fn page_rect(kind:Attachment)->Rect{
    if kind==Attachment::Report{Rect::new(0.,0.,1160.,784.)}else{Rect::new(0.,0.,1080.,954.)}
}
fn document(d:&mut Draw<'_>,t:&Thread,kind:Attachment,dest:Rect,part:Rect){
    let scale=dest.width/part.width;
    d.rect(PAPER,dest.x,dest.y,dest.width,dest.height,(15.*scale).clamp(7.,15.));
    d.c.save();
    d.c.clip_rect(dest.x,dest.y,dest.width,dest.height);
    d.c.translate(dest.x,dest.y);d.c.scale(scale,scale);d.c.translate(-part.x,-part.y);
    match kind{Attachment::Report=>report(d,t,scale),Attachment::Board=>board(d,t)}
    d.c.restore();
}

impl Boring{
    pub(super) fn lightbox(&self,d:&mut Draw<'_>,b:Rect,t:&Thread,kind:Attachment,first:usize){
        let s=&self.story;
        d.hits.truncate(first);
        d.rect("#000000dc",b.x,b.y,b.width,b.height,0.);
        hit(d,Act::Dismiss,b);
        let sections=cells(kind);
        let part=s.section.and_then(|i|sections.get(i).copied()).unwrap_or_else(||page_rect(kind));
        let margin=if b.width<600.||b.height<480.{12.}else{48.};
        let scale=((b.width-2.*margin)/part.width).min((b.height-2.*margin)/part.height)
            .min(if s.section.is_some(){2.}else{1.});
        let (w,h)=(part.width*scale,part.height*scale);
        let x=(b.center_x()-w/2.).round();
        let y=(b.center_y()-h/2.-(margin-12.).min(10.5)).round();
        let dst=Rect::new(x,y,w,h);
        s.sheet_bounds.set(Some(global(d,dst)));
        let before=self.meter.scope.replace(if s.section.is_some(){"detail"}else{"sheet"});
        document(d,t,kind,dst,part);
        self.meter.scope.set(before);
        hit(d,Act::Fit,dst);
        if s.section.is_none(){
            for (i,p) in sections.iter().enumerate(){
                let r=Rect::new(x+p.x*scale,y+p.y*scale,p.width*scale,p.height*scale);
                if hit(d,Act::Section(i),r){
                    d.rect("#00847b0d",r.x,r.y,r.width,r.height,4.);
                    d.rect(TEAL,r.x,r.y,2.,r.height,1.);
                }
            }
        }
        // Keep a close button within reach if the media takes the entire short edge.
        if margin<20.{
            let r=Rect::new(b.right()-43.,b.y+6.,36.,36.);
            let hot=hit(d,Act::Close,r);
            d.dot(if hot{TEAL}else{INK},r.center_x(),r.center_y(),16.);
            d.mid("×",r.center_x(),r.center_y()-1.,20,PAPER);
        }
    }

    pub(super) fn article(&self,d:&mut Draw<'_>,b:Rect,t:&Thread,kind:Attachment){
        if b.width<165.||b.height<138.{return}
        let report=kind==Attachment::Report;
        let s=&self.story;
        let rail=if b.width>510.{if report{26.}else{20.}}else{0.};
        let inset=if b.width<510.{16.}else if report{26.}else{21.};
        let width=(b.width-rail-2.*inset-1.).min(714.);
        let x=b.x+(b.width-rail-1.-width)*0.5;
        let foot=if report{0.}else if b.width<510.||b.height<600.{72.}else{118.};
        let scroll=Rect::new(b.x,b.y,b.width-rail-1.,b.height-foot);
        let start=d.hits.len();
        d.rect("#191819",b.x,b.y,b.width,b.height,0.);
        d.rect("#2c2b2c",scroll.right(),b.y,1.,b.height,0.);
        if self.browsing.is_none()&&self.mount.is_none(){
            let u=b.right()-if rail>0.{rail*0.5}else{16.};
            if d.hit(A::Work(W::Gallery),b.right()-25.,b.y+7.,25.,32.){
                d.dot("#343336",u,b.y+23.,11.);
            }
            for n in 0..3{d.dot(MUTED,u,b.y+19.+n as f64*4.,1.15);}
        }
        d.c.save();d.c.clip_rect(scroll.x,scroll.y,scroll.width,scroll.height);
        let mut y=b.y-s.scroll;
        if report{
            let col=(width*0.57).round();
            for (j,(left,right)) in [("Угол поворота при полной связи","47,36°"),
                ("Угол после размыкания тяги","0°"),("Передача движения при исходном расстоянии между осями","Почти заблокирована")].iter().enumerate(){
                let start=y;
                let v=paragraph(d,left,x,y,col-16.,TEXT);
                let z=paragraph(d,right,x+col,y,width-col,TEXT);
                y=v.max(z);
                if j<2{d.rect("#29282a",x,y+4.,width,1.,0.);y=start+(y-start).max(22.)+if j==0{20.}else{18.};}
            }
            y+=38.;
        }else{
            y=rich(d,&t.intro,5,x,y+18.,width)+24.;
            link(d,Act::Video,"Смотреть ролик",x,y,width.min(158.));
            if width<394.{
                y+=25.;link(d,Act::Section(0),"Сравнить два ракурса",x,y,width);
            }else{link(d,Act::Section(0),"Сравнить два ракурса",x+164.,y,width-164.);}
            y=paragraph(d,"Слева передача в разрезе, справа модель в сборе.",x,y+28.,width,TEXT)+26.;
        }
        if t.clip{
            let h=(width*0.48).clamp(120.,254.);
            self.movie(d,Rect::new(x,y,width,h));y+=h+16.;
        }
        let page=page_rect(kind);
        let w=width.min(if report{234.}else{180.});
        let thumb=Rect::new(x,y,w,page.height*w/page.width);
        let hot=hit(d,Act::Preview,thumb);
        if hot{d.rect(BLUE,x-2.,y-2.,w+4.,thumb.height+4.,9.);}
        let before=self.meter.scope.replace("thumbnail");
        document(d,t,kind,thumb,page);
        self.meter.scope.set(before);
        y=thumb.bottom()+29.;
        if report{y=paragraph(d,&t.intro,x,y,width,TEXT)+17.;}
        title(d,&t.heading,x,y+8.,width,16);
        y=rich(d,&t.details,6,x+8.,y+26.,width-8.)+12.;
        if report{
            y=paragraph(d,"На общем листе можно рассмотреть каждый график отдельно и вернуться к остальным измерениям.",x,y,width,TEXT)+18.;
        }else{
            y=paragraph(d,"Каждый этап можно открыть отдельно. Масштаб миниатюры меняется вместе с шириной сообщения.",x,y,width,TEXT)+23.;
        }
        title(d,"Материалы",x,y+7.,width,16);
        y+=33.;
        let links=if report{["Профиль","Площадь контакта","Движение осей","Поворот рычага"]}
            else{["Вид сверху","Вид сбоку","Установка оси","Монтаж опор"]};
        for (i,name) in links.into_iter().enumerate(){
            link(d,Act::Section(if report{i}else{i+1}),name,x,y,width);y+=23.;
        }
        if !report{
            y=paragraph(d,"Данные этой сцены условные. Открой лист, чтобы сравнить положение крыльев, опор и привода на разных этапах.",x,y+14.,width,TEXT)+24.;
        }
        if let Some(name)=&s.local_link{anchor(d,Act::Reader(1),x,y,width,name);y+=26.;}
        self.message_tail(d,b,t,scroll,start,x,y+18.,width,foot);
    }
}

// The data in both scenes is illustrative. Geometry is painted again at the
// requested scale, including text, so a detail is never a magnified thumbnail.
fn report(d:&mut Draw<'_>,t:&Thread,scale:f64){
    let pen=if cfg!(target_arch="wasm32"){1.}else{scale};
    heading(d,"МАСТЕРСКАЯ   /   КИНЕМАТИКА",40.,35.,550.,14,TEAL);
    d.end("МЕХАНИКА    /    ОПЫТ 04",1119.,42.,14,GREY);
    heading(d,&t.title,40.,69.,955.,34,INK);
    for (y,h) in [(102.,2.),(414.,1.),(727.,1.5)]{d.rect(if h>1.{GREY}else{RULE},40.,y,1080.,h,0.);}
    d.rect(RULE,577.,122.,1.5,590.,0.);
    for (i,p) in cells(Attachment::Report).into_iter().enumerate(){
        let x=if i%2==0{40.}else{612.};let y=p.y+22.;
        heading(d,&format!("0{}  {}",i+1,t.labels[i]),x,y,502.,20,INK);
        d.label(["Два пересечения в поперечном сечении","Площадь перекрытия при повороте на один зуб",
            "Максимальное отклонение за четверть секунды","Изменение угла за одну секунду"][i],x,y+32.,15,GREY);
    }
    let poly=[(40.,188.),(224.,188.),(234.,215.),(318.,211.),(327.,256.),(242.,282.),(239.,315.),(310.,360.),(40.,360.)];
    let other=[(260.,188.),(540.,188.),(540.,360.),(348.,360.),(343.,338.),(255.,331.),(252.,288.),(338.,263.),(341.,227.)];
    d.path("#9edbd2",&poly,0.);d.path("#afbfd8",&other,0.);
    d.path(TEAL,&poly[1..8],1.6*pen);d.path(INK,&other[3..],1.6*pen);
    for (x,y) in [(314.,217.),(260.,326.)]{
        d.path(RED,&[(x-14.,y-6.),(x+10.,y-2.),(x+13.,y+6.)],0.);
        d.c.set_stroke_color(RED);d.c.set_stroke_width(1.5*pen);d.c.begin_path();
        d.c.arc(x,y,16.,0.,std::f64::consts::TAU);d.c.stroke();
    }
    d.label("Места контакта выделены красным.",40.,384.,15,GREY);
    for j in 0..2{
        let y=if j==0{201.}else{504.};
        let labels=if j==0{["0,16","0,08","0,00"]}else{["20°","−5°","−30°"]};
        for (i,n) in labels.iter().enumerate(){
            let v=y+73.*i as f64;
            d.rect(RULE,666.,v,434.,1.,0.);d.end(n,655.,v,13,GREY);
        }
        let ticks=if j==0{vec!["0°","10°","20°","30°"]}else{vec!["0 с","0,25 с","0,5 с","0,75 с","1 с"]};
        for (i,text) in ticks.iter().enumerate(){d.mid(text,666.+434.*i as f64/(ticks.len()-1) as f64,y+164.,13,GREY);}
        let colors=if j==0{vec![(RED,"32,0 мм"),(ORANGE,"32,2 мм"),(TEAL,"32,4 мм")]}else{vec![(TEAL,"С тягой"),(ORANGE,"Без тяги")]};
        for (n,(color,name)) in colors.iter().enumerate(){
            let pts=(0..=96).map(|i|{
                let u=i as f64/96.;
                let f=if j==0{
                    let double=|c:f64,w:f64|(-((u-c)/w).powi(2)).exp()+(-((u-c-0.465)/w).powi(2)).exp();
                    [0.17+0.88*double(0.255,0.158),0.29*double(0.255,0.107),0.026*double(0.255,0.075)][n]
                }else if n==0{
                    0.53+0.43*(-((u-0.098)/0.06).powi(2)).exp()-0.52/(1.+(-25.*(u-0.205)).exp())
                }else{0.53};
                (666.+434.*u,y+146.-146.*f)
            }).collect::<Vec<_>>();
            d.path(color,&pts,2.4*pen);
            let u=666.+n as f64*148.;
            d.rect(color,u,y+189.,23.,3.,0.);d.label(name,u+30.,y+191.,14,INK);
        }
    }
    for (i,(name,a,b)) in [("32,0",0.,0.),("32,2",0.03,0.02),("32,4",9.97,5.97),("32,6",9.92,5.95),("37,0",18.34,0.)].into_iter().enumerate(){
        let y=523.+i as f64*34.;
        d.label(&format!("{name} мм"),41.,y,14,GREY);
        d.rect(INK,119.,y-8.,a*18.,7.,0.);d.rect(TEAL,119.,y+1.,b*18.,7.,0.);
        d.label(&format!("{a:.2}  /  {b:.2}"),132.+a*18.,y,13,INK);
    }
    for (u,color,name) in [(119.,INK,"Привод"),(260.,TEAL,"Ведомая ось")]{
        d.rect(color,u,689.,22.,5.,0.);d.label(name,u+30.,692.,14,INK);
    }
    d.label("Учебный пример. Размеры и движение заданы для иллюстрации.",40.,754.,16,GREY);
}

fn board(d:&mut Draw<'_>,t:&Thread){
    d.rect("#173b3b",0.,0.,1080.,46.,5.);
    heading(d,&t.title,29.,23.,500.,21,PAPER);d.end("ЭСКИЗ      /      МОДЕЛЬ",1047.,23.,15,"#a3d8c1");
    for (i,r) in cells(Attachment::Board).into_iter().enumerate(){
        let x=r.x;let y=r.y;
        let stage=i/2;let side=i%2==1;
        d.rect("#bdcaca",x+1.,y+2.,r.width,r.height,8.);
        let sky=["#f1f0eb","#e1e8e8","#dbd1bc","#adaf96","#d8e6e5","#ecdfcc"][i];
        d.rect(sky,x,y,r.width,r.height,8.);
        d.rect("#ffffffc0",x,y,r.width,33.,6.);
        heading(d,["01    Крылья","01    Ведущая ось","02    Каркас","02    Рычаг","03    Опоры","03    Общий вид"][i],x+13.,y+17.,320.,15,INK);
        d.c.save();
        d.c.translate(x+256.,y+161.);
        let a=if side{1.}else{-1.};
        d.c.set_fill_color("#293e5126");d.c.begin_path();d.c.ellipse(6.,78.,155.,14.,0.,0.,std::f64::consts::TAU);d.c.fill();
        if stage>=1{
            d.path("#a46a37",&[(-122.,39.),(96.,29.),(135.,45.),(-84.,63.)],0.);
            d.path("#f4dab4",&[(-122.,39.),(96.,29.),(135.,43.),(-84.,55.)],0.);
            for u in [-64.,59.]{d.rect("#9d6a47",u-6.,-16.,12.,62.,2.);d.rect("#f1c99b",u-3.,-16.,8.,62.,2.);}
        }
        let gap=if stage==2{0.}else{30.};
        for u in [-67.,64.]{
            d.dot("#922f32",u*1.35,57.,23.);d.dot("#dc5c46",u*1.35+4.,55.,21.);
            d.dot(PAPER,u*1.35+4.,55.,8.);d.dot(INK,u*1.35+4.,55.,3.);
            d.path("#425c6e",&[(u*1.35+4.,55.),(u,26.-gap*0.4),(u*0.45,-6.)],4.);
            d.dot(TEAL,u,26.-gap*0.4,6.);
        }
        let t=-81.+stage as f64*14.;
        d.path("#829da3",&[(-46.,-15.),(a*58.,t-25.),(a*96.,t-12.),(51.,-16.)],0.);
        d.path("#e6f4f4",&[(-32.,-16.),(a*58.,t-25.),(a*85.,t-24.),(49.,-21.)],0.);
        d.path("#afcfd1",&[(-144.*a,-41.),(-63.*a,-30.),(56.*a,-31.),(104.*a,-58.),(116.*a,-31.),(55.*a,-5.),(-60.*a,-5.)],0.);
        d.path("#fcfffc",&[(-144.*a,-41.),(-58.*a,-24.),(54.*a,-31.),(96.*a,-58.),(111.*a,-39.),(48.*a,-14.),(-63.*a,-19.)],0.);
        d.path("#d14432",&[(97.*a,-58.),(132.*a,-48.),(107.*a,-43.)],0.);
        d.dot(INK,94.*a,-47.,3.);
        d.path(if side{"#7abeba"}else{"#a7bbc6"},&[(-31.*a,-20.),(-142.*a,t-9.),(-100.*a,t+24.),(19.*a,-14.)],0.);
        d.path("#f5ffff",&[(-31.*a,-20.),(-142.*a,t-9.),(-83.*a,t+3.),(19.*a,-14.)],0.);
        d.dot(RED,0.,-16.,6.);
        d.c.restore();
    }
}
