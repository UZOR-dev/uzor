//! A quantity and a countdown participate in line breaking like unbreakable words.
use super::*;
use paint::*;

pub(super) const BASE:[usize;2]=[11,200];
const NAMES:[&str;2]=["Кофе","Вода"];
const ORANGE:&str="#b15422";
const FAWN:&str="#ebe5da";
fn time(s:&Model,now:u64)->String{
    let t=s.left(now).div_ceil(1000);
    format!("{:02}:{:02}",t/60,t%60)
}

fn timer(d:&mut Draw<'_>,s:&Model,now:u64,x:f64,y:f64,size:i32){
    let u=x+11.;
    let hot=hit(d,Timer,Rect::new(x-3.,y-14.,91.,28.));
    d.dot(if hot{"#0057b3"}else{BLUE},u,y,10.);
    if s.since.is_some(){
        for j in [-3.,1.]{d.rect(PAPER,u+j,y-4.,2.,8.,0.);}
    }else{
        d.path(PAPER,&[(u-2.5,y-4.),(u+4.,y),(u-2.5,y+4.)],0.);
    }
    d.label(&time(s,now),x+27.,y,size,BLUE);
}
fn paragraph(d:&mut Draw<'_>,b:Rect,s:&Model,now:u64,size:i32,text:&str)->f64{
    let (mut x,mut y)=(b.x,b.y);
    let lh=(size as f64*1.67).max(28.);
    for token in text.split_whitespace(){
        let i=match token{"$coffee"=>Some(0),"$water"=>Some(1),_=>None};
        let word=i.map_or_else(||token.into(),|i|format!("{} г",BASE[i]*s.cups));
        d.c.set_font(&format!("{size}px Inter"));
        // A metric-free pass must still produce disjoint logical hit regions.
        let gap=d.c.measure_text(" ").max(size as f64*0.25);
        let measured=d.c.measure_text(&word);
        let width=if token=="$timer"{92.}else if measured>0.{measured}
            else{word.chars().count() as f64*size as f64*0.53};
        if x+width>b.right()&&x>b.x{x=b.x;y+=lh;}
        if let Some(i)=i{
            let hot=hit(d,Weight(i),Rect::new(x-2.,y-13.,width+4.,26.));
            if hot||i==s.ingredient{d.rect(if hot{BLUE}else{"#a6cfff"},x,y+size as f64/2.+2.,width,1.4,0.);}
            d.label(&word,x,y,size,BLUE);
        }else if token=="$timer"{timer(d,s,now,x,y,size);}
        else{d.label(&word,x,y,size,INK);}
        x+=width+gap;
    }
    y+lh
}
pub(super) fn preview(d:&mut Draw<'_>,r:Rect,s:&Model,i:usize,now:u64){
    d.label(NAMES[i],r.x,r.y+8.,14,INK);
    d.end(&time(s,now),r.right(),r.y+8.,12,DIM);
    d.label(&format!("{} г  ×  {}  =  {} г",BASE[i],s.cups,BASE[i]*s.cups),r.x,r.y+35.,16,BLUE);
}
fn formula(d:&mut Draw<'_>,b:Rect,s:&Model,selectable:bool){
    let (x,y,w)=(b.x,b.y,b.width);
    let end=b.right();
    d.label("Ингредиент",x,y+13.,12,DIM);
    d.end("На чашку",x+w*0.64,y+13.,12,DIM);
    d.end("Всего",end-6.,y+13.,12,DIM);
    for (i,t) in NAMES.iter().enumerate(){
        let r=Rect::new(x,y+30.+i as f64*37.,w,37.);
        let hot=hit(d,if selectable{Select(i)}else{Ingredient(i)},r);
        if hot||i==s.ingredient{d.rect("#e9f2fa",x,r.y,w,37.,0.);}
        d.rect(FAWN,x,r.y,w,1.,0.);
        d.label(t,x+5.,r.center_y(),14,INK);
        d.end(&format!("{} г",BASE[i]),x+w*0.64,r.center_y(),14,INK);
        d.end(&format!("{} г",BASE[i]*s.cups),end-6.,r.center_y(),14,BLUE);
    }
    d.rect(FAWN,x,y+104.,w,1.,0.);
}
fn cup(d:&mut Draw<'_>,x:f64,y:f64){
    d.path("#ad6e45",&[(x,y),(x+50.,y),(x+33.,y+28.),(x+17.,y+28.)],0.);
    d.path("#794a34",&[(x+7.,y+6.),(x+43.,y+6.),(x+30.,y+24.),(x+20.,y+24.)],0.);
    d.path(INK,&[(x-2.,y+29.),(x+52.,y+29.)],2.);
    d.path(INK,&[(x+10.,y+30.),(x+14.,y+55.),(x+36.,y+55.),(x+40.,y+30.)],1.6);
    d.path(INK,&[(x+40.,y+34.),(x+49.,y+34.),(x+46.,y+44.),(x+38.,y+44.)],1.6);
    d.path("#c47943",&[(x+14.,y+45.),(x+36.,y+45.),(x+35.,y+53.),(x+15.,y+53.)],0.);
    d.dot("#a56740",x+25.,y+37.,2.);
}
pub(super) fn display(d:&mut Draw<'_>,r:Rect,s:&Model,now:u64){
    let compact=r.width<500.;
    let dense=r.height<338.;
    let w=(r.width-if compact{32.}else{74.}).min(711.);
    let x=r.center_x()-w/2.;
    let top=r.y+if dense{10.}else{(r.height*0.08).clamp(23.,76.)};
    let size=if dense{14}else if compact{16}else{19};
    d.rect("#fffefa",r.x,r.y,r.width,r.height,0.);
    if dense{
        d.label("Кофе через фильтр",x,top+14.,17,INK);
    }else{
        d.label("ЗАПИСНАЯ КНИГА    /    04",x,top+8.,12,ORANGE);
        d.label("Кофе через фильтр",x,top+49.,if compact{22}else{31},INK);
        if w>=395.{cup(d,x+w-68.,top+6.);}
        d.rect(FAWN,x,top+86.,w,1.,0.);
    }
    let y=top+if dense{47.}else{117.};
    let v=paragraph(d,Rect::new(x,y,w,r.height),s,now,size,if dense{
        "Возьми $coffee кофе и $water воды. Время заваривания $timer"
    }else{
        "Смочи фильтр и насыпь $coffee кофе среднего помола. Медленно влей $water воды по спирали от центра к краю. Время заваривания $timer"
    });
    let y=v+if dense{1.}else{11.};
    link(d,Less,Rect::new(x,y,28.,31.),"−",BLUE);
    d.mid(&format!("{} порц.",s.cups),x+65.,y+15.,14,INK);
    link(d,More,Rect::new(x+102.,y,28.,31.),"+",BLUE);
    link(d,Pin,Rect::new(x+w-103.,y,103.,31.),if s.pinned{"Увеличить"}else{"Расчёт  →"},BLUE);
    if y+212.>=r.bottom()&&y+93.<r.bottom(){
        d.rect(FAWN,x,y+52.,w,1.,0.);
        d.label(&format!("На чашку    {} г кофе    ·    {} г воды",BASE[0],BASE[1]),x,y+78.,13,DIM);
    }
    if y+212.<r.bottom(){
        d.rect(FAWN,x,y+54.,w,1.,0.);
        d.label("Пропорции",x,y+82.,17,INK);
        formula(d,Rect::new(x,y+105.,w,105.),s,false);
        let note_end=if w<390.{365.}else if w<628.{337.}else{305.};
        if y+note_end<r.bottom(){
            d.label("Помол и температура",x,y+251.,17,INK);
            paragraph(d,Rect::new(x,y+284.,w,100.),s,now,15,
                "Начни с 93 °C. Если вода уходит слишком быстро, попробуй помол чуть мельче.");
        }
    }
}
pub(super) fn detail(d:&mut Draw<'_>,b:Rect,s:&Model,full:bool,now:u64){
    let (x,y,w,h)=(b.x,b.y,b.width,b.height);
    let i=s.ingredient;
    let base=BASE[i];
    d.label(NAMES[i],x,y+14.,16,INK);
    if !full||h<=315.{d.end(&time(s,now),b.right(),y+14.,14,DIM);}
    d.label(&format!("{base} г  ×  {}  =  {} г",s.cups,base*s.cups),x,y+48.,if w>295.{22}else{17},ORANGE);
    link(d,Previous,Rect::new(x,y+66.,32.,32.),"‹",BLUE);
    link(d,Next,Rect::new(b.right()-32.,y+66.,32.,32.),"›",BLUE);
    d.mid("Ингредиент",b.center_x(),y+82.,13,DIM);
    if h>=144.{
        link(d,if full{Less}else{Op::Decrease},Rect::new(x,y+108.,34.,32.),"−",BLUE);
        link(d,if full{More}else{Op::Increase},Rect::new(b.right()-34.,y+108.,34.,32.),"+",BLUE);
        d.mid(&format!("Порций   {}",s.cups),b.center_x(),y+124.,15,INK);
    }
    if h>=263.{formula(d,Rect::new(x,y+156.,w,105.),s,true);}
    if full&&h>315.{
        timer(d,s,now,x,y+299.,16);
        link(d,Reset,Rect::new(b.right()-101.,y+282.,101.,34.),"Сбросить",DIM);
        if h>387.{
            d.label("Время заваривания",x,y+349.,14,DIM);
            d.rect(FAWN,x,y+376.,w,4.,2.);
            d.rect(BLUE,x,y+376.,w*(1.-s.left(now) as f64/120000.),4.,2.);
        }
    }
}
