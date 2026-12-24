//! One time axis drives the signal, the annotation and the incident journal.
use super::*;
use paint::*;

pub(super) const N:usize=32;
const ACCENT:&str="#49cce0";
fn time(i:usize)->String{format!("11:{:02}",11+i)}
fn event(i:usize)->&'static str{
    match i{0..=4=>"Начало смены",5..=9=>"Прогрев кэша",10..=15=>"Рост трафика",
        16..=19=>"Запуск рассылки",20..=23=>"Смена маршрута",
        24..=26=>"Отключён узел",27..=29=>"Подключён резерв",_=>"Нагрузка в норме"}
}
fn load(i:usize,level:usize)->f64{
    let t=i as f64/5.;
    let spike=(1.-(t-11.4).abs()/2.).max(0.)*19.;
    let noise=((i*43+i*i*31+level*13)%53) as f64/53.-0.5;
    let base=match level{
        0=>if (24.0..26.6).contains(&t){0.}else{28.},
        1=>if (21.0..26.6).contains(&t){32.}else{54.},
        2=>if (19.8..26.6).contains(&t){61.}else{80.},
        _=>if (19.8..26.6).contains(&t){91.}else{108.}
    };
    (base+noise*(3.+level as f64*2.)+(t*1.52).sin()*level as f64+spike*level as f64/3.).max(0.)
}
pub(super) fn rate(i:usize)->usize{load(i*5,3).round() as usize}
fn signal(d:&mut Draw<'_>,b:Rect,s:&Model,axes:bool){
    let x=|t:f64|b.x+b.width*t/N as f64;
    let y=|v:f64|b.bottom()-v*b.height/150.;
    if axes{
        for tick in [0,50,100,150]{
            if b.height<83.&&matches!(tick,50|100){continue}
            let v=y(tick as f64);
            d.rect("#36383a",b.x,v,b.width,1.,0.);
            d.end(&tick.to_string(),b.x-7.,v,11,MUTE);
        }
        for i in (4..N).step_by(if b.width<368.{10}else{5}){
            let u=x(i as f64);
            d.rect("#383a3c",u,b.y,1.,b.height,0.);
            d.mid(&time(i),u,b.bottom()+19.,11,MUTE);
        }
    }
    for i in (0..4).rev(){
        let mut line:Vec<_>=(0..=N*5).map(|j|(x(j as f64/5.),y(load(j,i)))).collect();
        d.path(["#51743f","#5c8d48","#789f6c","#b4c8ad"][i],&line,1.3);
        line.extend([(b.right(),b.bottom()),(b.x,b.bottom())]);
        d.path(["#283722","#32432c","#394b35","#43523f"][i],&line,0.);
    }
    let start=(s.minute+s.interval).min(N-s.interval);
    let a=x(start as f64);
    let z=x((start+s.interval) as f64);
    d.rect("#008fac23",a,b.y,z-a,b.height,0.);
    d.rect("#146778",a,b.bottom(),z-a,5.,0.);
    let u=x(s.minute as f64);
    for v in [u,a,z]{
        let mut py=b.y;
        while py<b.bottom(){d.rect(if v==u{ACCENT}else{"#308591"},v,py,1.,2.,0.);py+=4.;}
    }
    for i in 0..=N{
        if s.marks&(1<<i)!=0{d.dot("#f5b25a",x(i as f64),b.y+3.,3.);}
    }
    d.dot(ACCENT,u,y(rate(s.minute) as f64),3.);
}
pub(super) fn preview(d:&mut Draw<'_>,r:Rect,s:&Model){
    d.label(event(s.minute),r.x,r.y+8.,13,LIGHT);
    d.label(&format!("{}   ·   {} зап/с",time(s.minute),rate(s.minute)),r.x,r.y+31.,12,ACCENT);
}
pub(super) fn display(d:&mut Draw<'_>,r:Rect,id:Id,s:&Model){
    let (x,y,w,h)=(r.x,r.y,r.width,r.height);
    let short=h<253.;
    let footer=if short{58.}else{106.};
    let title=if short{24.}else{36.};
    let extra=if h>487.{(h*0.25).min(178.)}else{0.};
    let b=Rect::new(x+37.,y+title,w-63.,h-title-footer-extra-31.);
    d.rect("#101112",x,y,w,h,0.);
    d.rect("#1c1c1e",x,y,w,b.bottom()-y+32.,0.);
    d.mid("Запросы к серверу",r.center_x(),y+title/2.,14,LIGHT);
    signal(d,b,s,true);
    d.hit(A::Work(W::Scrub(id)),b.x,b.y,b.width,b.height);
    let cx=b.x+b.width*s.minute as f64/N as f64;
    let width=if short{199.}else{221.};
    let u=(cx-width/2.).clamp(x+8.,r.right()-width-8.);
    let v=b.bottom()+if short{32.}else{36.};
    let height=if short{52.}else{94.};
    let hot=hit(d,Annotation,Rect::new(u,v,width,height));
    let bg=if hot{"#2b3134"}else{"#232426"};
    d.rect("#05060655",u-5.,v-4.,width+10.,height+10.,9.);
    d.path(bg,&[(cx-8.,v),(cx,v-9.),(cx+8.,v)],0.);
    d.rect(bg,u,v,width,height,5.);
    d.rect(if hot{ACCENT}else{"#3b3e40"},u,v,width,1.,0.);
    d.dot(if s.marks&(1<<s.minute)==0{ACCENT}else{"#f5b25a"},u+15.,v+15.,3.);
    d.label(&format!("{}   /   {} зап/с",time(s.minute),rate(s.minute)),u+25.,v+15.,12,MUTE);
    d.label(event(s.minute),u+12.,v+39.,14,LIGHT);
    if !short{
        d.rect("#124165",u+12.,v+58.,101.,24.,3.);
        d.label(if s.marks&(1<<s.minute)==0{"наблюдение"}else{"отмечено"},u+21.,v+70.,12,"#c0e0fc");
        link(d,Pin,Rect::new(u+width-99.,v+53.,95.,33.),if s.pinned{"Увеличить"}else{"Закрепить"},ACCENT);
    }
    if extra>0.{
        let top=r.bottom()-extra;
        d.label("Журнал событий",x+19.,top+12.,13,MUTE);
        for (j,i) in [11,16,24,27].into_iter().enumerate(){
            let row=Rect::new(x+18.,top+29.+(extra-31.)/4.*j as f64,w-36.,(extra-31.)/4.);
            let active=hit(d,Select(i),row);
            if active||s.minute==i{d.rect("#182e34",row.x,row.y,row.width,row.height,0.);}
            d.rect("#2e3031",row.x,row.y,row.width,1.,0.);
            d.label(&time(i),x+27.,row.center_y(),12,ACCENT);
            d.label(event(i),x+91.,row.center_y(),13,LIGHT);
            if w>368.{d.end(&format!("{} зап/с",rate(i)),r.right()-27.,row.center_y(),12,MUTE);}
        }
    }
}
pub(super) fn journal(d:&mut Draw<'_>,b:Rect,s:&Model){
    d.rect(DARK,b.x,b.y,b.width,b.height,0.);
    let step=(b.height/4.).min(48.);
    for (j,m) in [11,16,24,27].into_iter().enumerate(){
        let r=Rect::new(b.x,b.y+step*j as f64,b.width,step);
        if hit(d,Jump(m),r)||s.minute==m{d.rect("#203638",r.x,r.y,r.width,step,0.);}
        d.rect("#333639",r.x,r.y,r.width,1.,0.);
        d.label(&time(m),r.x+14.,r.center_y(),13,ACCENT);
        d.label(event(m),r.x+81.,r.center_y(),13,LIGHT);
        if s.marks&(1<<m)!=0{d.dot("#f5bf7c",r.x+69.,r.center_y(),3.);}
        if r.width>342.{d.end(&format!("{} зап/с",rate(m)),r.right()-19.,r.center_y(),13,MUTE);}
    }
}
pub(super) fn detail(d:&mut Draw<'_>,b:Rect,s:&Model,full:bool){
    let (x,y,w,h)=(b.x,b.y,b.width,b.height);
    preview(d,b,s);
    let mut v=y+54.;
    if h>=177.{
        let axes=full&&w>340.&&h>280.;
        let pad=if axes{33.}else{1.};
        let height=(h-if axes{206.}else if full{155.}else{136.}).clamp(34.,219.);
        let plot=Rect::new(x+pad,v+4.,w-pad*1.6,height);
        signal(d,plot,s,axes);
        hit(d,Plot,plot);
        v+=height+if axes{35.}else{15.};
    }
    link(d,Previous,Rect::new(x,v,32.,32.),"‹",ACCENT);
    link(d,Next,Rect::new(b.right()-32.,v,32.,32.),"›",ACCENT);
    link(d,Note,Rect::new(x+35.,v,w-70.,32.),if s.marks&(1<<s.minute)==0{"Отметить"}else{"Снять отметку"},"#f5bf7c");
    if v+73.<=b.bottom(){
        link(d,Interval,Rect::new(x,v+40.,w.min(196.),32.),&format!("Интервал   {} мин",s.interval),ACCENT);
        if full&&w>293.{link(d,Reset,Rect::new(b.right()-91.,v+40.,91.,32.),"Сбросить",MUTE);}
    }
    if v+112.<b.bottom(){
        for i in 0..4{
            let u=v+98.+i as f64*27.;
            if u+13.>b.bottom(){break}
            d.rect("#36383a",x,u-13.,w,1.,0.);
            d.label(["Основной узел","Пул запросов","Кэш","Всего"][i],x,u,13,MUTE);
            d.end(&format!("{:.0} зап/с",load(s.minute*5,i)),b.right(),u,13,LIGHT);
        }
    }
}
