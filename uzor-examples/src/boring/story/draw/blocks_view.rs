//! One layout pass owns the message, its clip and every embedded viewport.
//! Surface hosts receive the full rectangle and a separate visible intersection.
use super::*;
use super::super::blocks::{Content,Block,Flow,Op,Runtime};
mod data_view;
use data_view::study;
mod focus;
mod media;

const PAPER:&str="#191819";
const RULE:&str="#323134";
const QUIET:&str="#aaa7aa";
const BLUE_LINK:&str="#60b6fb";
const MINT:&str="#73d9c0";
fn action(id:u16,op:Op)->Act{Act::Block(id,op)}
fn cross(d:&mut Draw<'_>,id:u16,op:Op,r:Rect){
    let hot=hit(d,action(id,op),r);
    if hot{d.rect("#ffffff19",r.x,r.y,r.width,r.height,7.);}
    let (x,y)=(r.center_x(),r.center_y());
    for k in [-1.,1.]{d.path(TEXT,&[(x-5.,y-5.*k),(x+5.,y+5.*k)],1.5);}
}
fn icon(d:&mut Draw<'_>,kind:&str,x:f64,y:f64,c:&str){
    if kind=="trace"||kind=="series"{
        for (i,length) in [14.,8.,11.].into_iter().enumerate(){
            d.rect(c,x,y-5.+4.*i as f64,length,2.,0.6);
        }
    }else if kind=="plot"||kind=="panel"{
        d.path(c,&[(x,y-6.),(x,y+6.),(x+14.,y+6.)],1.2);
        d.path(c,&[(x+2.,y+2.),(x+6.,y-3.),(x+9.,y-1.),(x+14.,y-7.)],1.4);
    }else if kind=="web"{
        d.c.set_stroke_color(c);d.c.set_stroke_width(1.2);d.c.begin_path();
        d.c.arc(x+7.,y,6.6,0.,std::f64::consts::TAU);d.c.stroke();
        d.path(c,&[(x+0.5,y),(x+13.5,y)],1.);
        d.path(c,&[(x+7.,y-6.),(x+4.5,y-2.),(x+4.5,y+2.),(x+7.,y+6.),(x+9.5,y+2.),(x+9.5,y-2.),(x+7.,y-6.)],1.);
    }else{
        d.path(c,&[(x,y-5.5),(x+14.,y-5.5),(x+14.,y+5.5),(x,y+5.5),(x,y-5.5)],1.1);
        if kind=="video"{d.path(c,&[(x+5.,y-3.),(x+10.,y),(x+5.,y+3.)],0.);}
        else{d.path(c,&[(x,y+4.),(x+5.,y),(x+8.,y+2.),(x+11.,y-1.),(x+14.,y+3.)],1.);d.dot(c,x+4.,y-2.6,1.);}
    }
}
// The native illustration and motion study share the same vector scene.
fn ridge(d:&mut Draw<'_>,r:Rect,phase:f64){
    let (w,h)=(r.width,r.height);
    let wave=(phase*std::f64::consts::TAU).cos();
    d.c.save();d.c.clip_rect(r.x,r.y,w,h);d.c.translate(r.x,r.y);
    for j in 0..36{
        let t=j as f64/35.;
        let rgb=|start:f64,end:f64|(start+(end-start)*t) as u8;
        let sky=format!("#{:02x}{:02x}{:02x}",rgb(78.,253.),rgb(111.,180.),rgb(166.,119.));
        d.rect(&sky,0.,h*j as f64/60.,w,h/60.+1.,0.);
    }
    let sx=w*(0.66+0.046*wave);
    let sy=h*(0.29+0.075*wave);
    for i in (0..5).rev(){d.dot("#ffe2a613",sx,sy,h*(0.118+0.036*i as f64));}
    d.dot("#ffe8b0",sx,sy,h*0.114);
    for (x,y,n) in [(0.08,0.22,0.22),(0.16,0.245,0.20),(0.56,0.34,0.18),(0.72,0.308,0.19)]{
        let u=w*(x+wave*0.02);
        d.path("#ffdab782",&[(u,h*y),(u+w*n*0.47,h*(y-0.017)),(u+w*n,h*y)],0.);
    }
    let shape=|d:&mut Draw<'_>,color:&str,p:&[(f64,f64)]|{
        d.path(color,&p.iter().map(|(x,y)|(x*w,y*h)).collect::<Vec<_>>(),0.);
    };
    shape(d,"#995f73",&[(0.,0.43),(0.09,0.39),(0.16,0.45),(0.31,0.24),(0.38,0.36),(0.43,0.30),(0.49,0.44),(0.52,0.40),(0.61,0.51),(0.67,0.46),(0.72,0.49),(0.82,0.36),(0.95,0.47),(1.,0.40),(1.,0.8),(0.,0.8)]);
    shape(d,"#ffc090",&[(0.31,0.24),(0.38,0.36),(0.36,0.395),(0.34,0.355),(0.335,0.39)]);
    shape(d,"#ffca96",&[(0.43,0.30),(0.49,0.44),(0.445,0.39),(0.451,0.438)]);
    shape(d,"#604e70",&[(0.,0.34),(0.15,0.42),(0.20,0.375),(0.29,0.50),(0.35,0.46),(0.49,0.61),(0.61,0.57),(0.72,0.53),(0.83,0.43),(0.865,0.445),(1.,0.27),(1.,1.),(0.,1.)]);
    shape(d,"#f8b37e",&[(0.32,0.625),(0.86,0.625),(0.76,0.68),(0.49,0.72),(0.77,0.78),(0.35,1.),(0.,1.)]);
    for i in 0..22{
        let k=i as f64;
        d.rect("#fff0b6aa",w*(0.6-0.004*k+0.05*(k*2.7+wave).sin()),h*(0.63+0.006*k),w*(0.035+0.002*k),h*0.004,0.);
    }
    shape(d,"#3d405e",&[(0.,0.40),(0.14,0.52),(0.27,0.58),(0.39,0.68),(0.49,0.69),(0.36,0.735),(0.57,0.85),(0.59,1.),(0.,1.)]);
    shape(d,"#252d48",&[(0.,0.61),(0.26,0.78),(0.47,0.85),(0.58,0.83),(0.76,0.71),(0.89,0.59),(1.,0.60),(1.,1.),(0.,1.)]);
    for i in 0..35{
        let t=i as f64/34.;
        let x=w*t;
        let foot=h*(0.73+0.215*(t*3.2).sin());
        let size=h*(0.06+0.14*(t*33.).cos().abs())*(t-0.49).abs()*2.2;
        for j in 0..3{
            let z=j as f64;
            let y=foot-z*0.20*size;
            let a=size*(0.28-z*0.044);
            d.path("#131e30",&[(x-a,y),(x,y-0.63*size),(x+a,y)],0.);
        }
        d.rect("#131e30",x-size*0.035,foot-0.24*size,0.07*size,0.45*size,0.);
    }
    shape(d,"#131e30",&[(0.,0.71),(0.39,0.925),(0.57,0.93),(0.73,0.87),(1.,0.714),(1.,1.),(0.,1.)]);
    d.c.restore();
}
fn picture(d:&mut Draw<'_>,rt:&Runtime,id:u16,area:Rect)->Rect{
    let cache=rt.images.borrow();
    let im=cache.get(&id);
    let ratio=im.map_or(16./9.,|v|v.w as f64/v.h as f64);
    let w=area.width.min(area.height*ratio);
    let h=w/ratio;
    let r=Rect::new(area.center_x()-w/2.,area.center_y()-h/2.,w,h);
    if let Some(im)=im{
        if let Some(p)=d.c.image_painter(){
            p.draw_image_rgba(&im.pixels,im.w,im.h,r.x,r.y,w,h);
        }else{d.mid("Нет растрового вывода",r.center_x(),r.center_y(),12,MUTED);}
    }else{ridge(d,r,0.);}
    r
}
#[derive(Clone,Copy,PartialEq)]
enum View { Inline, Detail, Phantom, Full }

// Use the existing caption as the handle. The body retains its own gestures.
fn caption(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,view:View){
    let detail=view==View::Detail;
    let plain=matches!(view,View::Phantom|View::Full);
    let clean=view==View::Inline&&!matches!(b.content,Content::Web{..});
    let end=if plain||clean{0.}else{32.};
    let width=(r.width-end).max(1.);
    if !plain&&!matches!(b.content,Content::Web{..}){
        hit(d,action(b.id,if detail{Op::Companion}else{Op::Body}),r);
    }
    let hot=!plain&&hit(d,action(b.id,if detail{Op::Shift}else{Op::Lift}),Rect::new(r.x,r.y,width,30.));
    let h=r.y+15.;
    let text_w=match b.content{
        Content::Plot{..} if r.width>=380.=>r.width*0.52-34.,
        Content::Trace{..} if r.width>=460.=>width-155.,
        _=>width-4.,
    };
    title(d,b.content.title(),r.x,h,text_w,if view==View::Full{19}else if detail{16}else{14});
    if plain||clean{return}
    let arrow=Rect::new(r.right()-30.,r.y,30.,30.);
    if detail{cross(d,0,Op::Close,arrow);return}
    let active=rt.side==Some(b.id);
    let hover=hit(d,action(b.id,if active{Op::Back}else{Op::Expand}),arrow);
    let color=if hover||hot||active{MINT}else{QUIET};
    let (x,k)=(arrow.center_x(),if active{-1.}else{1.});
    d.path(color,&[(x-5.*k,h+5.*k),(x+5.*k,h-5.*k)],1.5);
    d.path(color,&[(x-3.*k,h-5.*k),(x+5.*k,h-5.*k),(x+5.*k,h+3.*k)],1.5);
}
fn chart_area(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,view:View){
    let Content::Plot{values,x,unit,initial,..}=&b.content else{return};
    let i=rt.controls.get(&b.id).and_then(|c|c.selected).unwrap_or(*initial);
    // A tall inspector has room for observations, not an elongated plot.
    let mut r=r;
    if view==View::Detail&&r.height>r.width*0.68+220.{
        let height=(r.width*0.65+60.).min(r.height-148.);
        let slots=(((r.height-height-54.)/34.) as usize).min(x.len());
        let start=i.saturating_sub(slots/2).min(x.len()-slots);
        d.rect(RULE,r.x,r.y+height+14.,r.width,1.,0.);
        d.label("Точки профиля",r.x,r.y+height+39.,13,QUIET);
        for n in start..start+slots{
            let y=r.y+height+70.+34.*(n-start) as f64;
            let hot=hit(d,action(b.id,Op::Point(n)),Rect::new(r.x,y-16.,r.width,32.));
            let color=if i==n{MINT}else if hot{TEXT}else{"#c4c0c6"};
            let left=fit(d,&x[n],r.width*0.46,13);
            let value=fit(d,&format!("{} {}",values[n],unit),r.width*0.46,13);
            if i==n{d.dot(MINT,r.x+3.,y,2.5);}
            d.label(&left,r.x+12.,y,13,color);d.end(&value,r.right(),y,13,color);
        }
        r.height=height;
    }
    let hi=*values.iter().max().unwrap() as f64;
    let lo=*values.iter().min().unwrap() as f64;
    let center=r.width<380.;
    let right=format!("{}   ·   {} {}",x[i],values[i],unit);
    let row=if center{22.}else{0.};
    let label=fit(d,&right,if center{r.width}else{r.width*0.46},14);
    if center{d.label(&label,r.x,r.y+36.,14,MINT);}
    else{d.end(&label,r.right()-34.,r.y+15.,14,MINT);}
    caption(d,rt,b,r,view);
    let chart=Rect::new(r.x+1.,r.y+36.+row,r.width-2.,(r.height-60.-row).max(16.));
    let hot=match view{
        View::Inline=>{
            rt.tracks.borrow_mut().insert(b.id,global(d,chart));
            hit(d,action(b.id,Op::Scrub),chart)
        }
        View::Detail=>{
            rt.detail_track.set(Some(global(d,chart)));
            hit(d,action(b.id,Op::Trace),chart)
        }
        View::Full=>{
            rt.full_track.set(Some(global(d,chart)));
            hit(d,action(b.id,Op::Trace),chart)
        }
        View::Phantom=>false,
    };
    let pts:Vec<_>=values.iter().enumerate().map(|(n,v)|(
        chart.x+n as f64*chart.width/(x.len()-1) as f64,
        chart.bottom()-6.-(*v as f64-lo)/(hi-lo).max(1.)*(chart.height-14.))).collect();
    for j in 0..=3{
        d.rect(RULE,chart.x,(chart.y+chart.height*j as f64/3.).round(),chart.width,1.,0.);
    }
    let mut area=pts.clone();area.extend([(chart.right(),chart.bottom()),(chart.x,chart.bottom())]);
    d.path("#22413c",&area,0.);
    d.path(MINT,&pts,2.);
    let (u,v)=pts[i];
    d.rect("#abf0d7",u.round(),chart.y,1.,chart.height,0.);
    d.dot("#77dec044",u,v,if hot{12.}else{9.});
    d.dot("#c2ffe9",u,v,5.);d.dot("#164a3e",u,v,2.4);
    let n=if center{2}else{4}.min(x.len()-1);
    for j in 0..=n{
        let k=(x.len()-1)*j/n;
        let tick=fit(d,&x[k],chart.width/n as f64-3.,12);
        let y=chart.bottom()+15.;
        if j==0{d.label(&tick,chart.x,y,12,QUIET);}
        else if j==n{d.end(&tick,chart.right(),y,12,QUIET);}
        else{d.mid(&tick,pts[k].0,y,12,QUIET);}
    }
}

fn place(d:&mut Draw<'_>,rt:&Runtime,id:u16,r:Rect,clip:Rect,side:bool,web:bool){
    if rt.lightbox.is_some_and(|visible|visible!=id)||rt.drawer&&!side{return}
    let x=r.x.max(clip.x);let y=r.y.max(clip.y);
    let w=r.right().min(clip.right())-x;let h=r.bottom().min(clip.bottom())-y;
    if w<1.||h<1.{return}
    let visible=Rect::new(x,y,w,h);
    if web{hit(d,action(id,if side{Op::Detail}else{Op::Guest}),visible);}
    rt.placements.borrow_mut().push(json!({"id":id,"side":side,"rect":rect_json(global(d,r)),"clip":rect_json(global(d,visible))}));
}
// The built-in guide also works without a browser renderer.
fn itinerary(d:&mut Draw<'_>,rt:&Runtime,id:u16,r:Rect,view:View){
    let Some(c)=rt.controls.get(&id)else{return};
    let wide=r.width>=535.&&r.height>=175.;
    let w=if wide{r.width*0.38}else{r.width};
    let x=r.x;
    let y=r.y;
    let pace=c.guest["pace"].as_u64().unwrap_or(1)+3;
    let rest=c.guest["rest"]==true;
    d.label(&c.arrival(12000),x,y+21.,24,TEXT);
    if w>=226.{d.label("у озера",x+72.,y+24.,12,QUIET);}
    let op=if view==View::Detail{Op::PaceDetail}else{Op::Pace};
    let hot=view!=View::Phantom&&hit(d,action(id,op),Rect::new(x+w-76.,y+2.,76.,36.));
    d.end(&format!("{pace} км/ч  ↻"),x+w-2.,y+21.,14,if hot{TEXT}else{MINT});
    let path=[35.,30.,28.,21.,17.,12.,4.,11.,19.,21.,27.,29.,29.];
    let pts:Vec<_>=path.iter().enumerate().map(|(i,v)|(x+4.+(w-8.)*i as f64/12.,y+47.+v)).collect();
    let mut area=pts.clone();area.extend([(x+w-4.,y+85.),(x+4.,y+85.)]);
    d.path("#23352f",&area,0.);d.path(MINT,&pts,1.75);
    for i in [0,6,12]{d.dot(MINT,pts[i].0,pts[i].1,3.8);d.dot(PAPER,pts[i].0,pts[i].1,2.4);}
    let t=(rt.clock%60000*pace%60000) as f64/5000.;
    let i=t as usize;
    let (a,b)=(pts[i],pts[i+1]);
    let u=t-i as f64;
    let (mx,my)=(a.0+u*(b.0-a.0),a.1+u*(b.1-a.1));
    d.dot("#a9efd139",mx,my,8.);
    d.dot(TEXT,mx,my,4.);
    let note=if rest{"06:30 · 12 км · остановка 20 мин"}else{"06:30 · 12 км · без остановок"};
    let note=fit(d,note,w,13);
    d.label(&note,x,y+105.,13,"#c5c3c6");
    if view!=View::Detail||r.height<174.{return}
    let x=if wide{x+r.width*0.45}else{x};
    let w=r.right()-x;
    let offset=if wide{10.}else if r.height>=445.{172.}else{133.};
    let rows=if wide||r.height>=333.{5}else{0};
    if !wide&&r.height>=445.{title(d,"План перехода",x,y+141.,w,14);}
    let h=((r.height-offset-39.)/5.).min(if wide{44.}else{76.});
    let stops=["Начало тропы","Лесная поляна","Перевал","Верхний ручей","Берег озера"];
    for j in 0..rows{
        let v=y+offset+j as f64*h+8.;
        let km=[0,3000,6500,9000,12000][j];
        if j<4{d.rect("#4d625b",x+4.,v,1.,h,0.);}
        d.dot(MINT,x+4.5,v,4.);if j<4{d.dot(PAPER,x+4.5,v,3.);}
        let label=fit(d,stops[j],w-72.,13);
        d.label(&label,x+18.,v,13,TEXT);
        d.end(&c.arrival(km),r.right(),v,13,MINT);
        let detail=["0 км · 620 м","3 км · 1 002 м","6,5 км · 1 784 м","9 км · 1 325 м","12 км · 990 м"][j];
        if h>=46.{d.label(detail,x+18.,v+20.,12,QUIET);}
        else if w>314.{d.end(detail,r.right()-58.,v,12,QUIET);}
    }
    let v=y+offset+rows as f64*h+16.;
    let hot=hit(d,action(id,Op::Rest),Rect::new(x,v-16.,w,32.));
    d.rect(if rest{MINT}else{QUIET},x,v-7.,14.,14.,2.);
    if rest{d.path(PAPER,&[(x+3.,v),(x+6.,v+3.),(x+11.,v-4.)],1.7);}
    else{d.rect(PAPER,x+1.,v-6.,12.,12.,1.);}
    let label=fit(d,"20 минут отдыха на перевале",w-22.,13);
    d.label(&label,x+22.,v,13,if hot{TEXT}else{"#ceced0"});
}
fn web(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,clip:Rect,view:View){
    caption(d,rt,b,r,view);
    web_body(d,rt,b,r,clip,view)
}
fn web_body(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,clip:Rect,view:View){
    let Content::Web{html,scripts,url,fallback,..}=&b.content else{return};
    let side=view==View::Detail;
    let paired=rt.controls.get(&b.id).is_some_and(|c|c.paired);
    let elsewhere=rt.side==Some(b.id)&&!side&&!paired;
    let ready=rt.controls.get(&b.id).is_some_and(|c|c.active);
    let host=super::super::blocks::available();
    let frame=Rect::new(r.x,r.y+36.,r.width,(r.height-36.).max(1.));
    d.c.save();d.c.clip_rect(frame.x,frame.y,frame.width,frame.height);
    if rt.controls.get(&b.id).is_some_and(|c|c.status=="uzor"){
        itinerary(d,rt,b.id,frame,view);
    }else if view==View::Phantom&&paired{
        let rect=rect_json(global(d,frame));
        rt.placements.borrow_mut().push(json!({"id":b.id,"ghost":true,"side":false,"rect":rect,"clip":rect}));
    }else if host&&ready&&!elsewhere&&view!=View::Phantom{
        if !cfg!(target_arch="wasm32"){
            if rt.images.borrow().contains_key(&b.id){picture(d,rt,b.id,frame);}
            else{
                let info=match rt.controls.get(&b.id).map(|c|c.status.as_str()){
                    Some("renderer-limit")=>"Уже открыто четыре источника",
                    Some("renderer-error"|"decode-error")=>"Ошибка запуска браузера",
                    _=>"Открываю страницу…",
                };
                d.mid(info,frame.center_x(),frame.center_y(),13,QUIET);
            }
        }
        place(d,rt,b.id,frame,clip,side,true);
        if !side{media::targets(d,rt,b.id,frame);}
    }else{
        let bottom=paragraph(d,fallback,frame.x,frame.y+2.,frame.width,MUTED);
        if host&&!elsewhere&&view!=View::Phantom{
            let by=(bottom+10.).min(frame.bottom()-36.);
            let button=Rect::new(frame.x,by,frame.width.min(202.),32.);
            d.rect(PAPER,r.x,by-2.,r.width,38.,0.);
            let hot=hit(d,action(b.id,Op::Start),button);
            d.rect(if hot{"#454348"}else{"#323135"},button.x,button.y,button.width,button.height,16.);
            d.mid(if *scripts{"Запустить виджет"}else{"Открыть страницу"},button.center_x(),button.center_y(),13,TEXT);
            if html.is_empty()&&r.width>310.{
                let domain=fit(d,url,r.width-216.,12);d.label(&domain,r.x+214.,button.center_y(),12,QUIET);
            }
        }else if !host&&view!=View::Phantom&&bottom+26.<frame.bottom(){
            d.label("Текстовая версия · без веб-хоста",frame.x,bottom+16.,12,QUIET);
        }
    }
    d.c.restore();
}
fn motion(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,clip:Rect,now:u64){
    let Content::Video{src,..}=&b.content else{return};
    let Some(c)=rt.controls.get(&b.id)else{return};
    let time=c.time(now);
    let len=c.duration;
    let progress=time as f64/len.max(1) as f64;
    let frame=Rect::new(r.x,r.y+31.,r.width,r.height-66.);
    icon(d,"video",r.x,r.y+14.,QUIET);
    let pick=src=="local"&&cfg!(target_arch="wasm32");
    title(d,b.content.title(),r.x+23.,r.y+14.,r.width-if pick{173.}else{104.},14);
    if src=="uzor:ridge"{ridge(d,frame,progress);}
    else if super::super::blocks::available(){
        place(d,rt,b.id,frame,clip,false,false);
        if !cfg!(target_arch="wasm32")&&rt.images.borrow().contains_key(&b.id){picture(d,rt,b.id,frame);}
        if pick{key(d,action(b.id,Op::Pick),Rect::new(r.right()-145.,r.y,73.,29.),"Файл…",false);}
        if len==0{
            d.mid(match c.status.as_str(){
                "error"|"renderer-error"|"decode-error"=>"Видео недоступно","empty"=>"Выбери файл",
                "" if src=="local"=>"Перетащи видео в чат",
                "renderer-limit"=>"Уже открыто четыре источника",_=>"Загрузка…"
            },frame.center_x(),frame.center_y(),13,QUIET);
        }
    }else{d.mid("Декодирование в веб-версии",frame.center_x(),frame.center_y(),13,MUTED);}
    if len==0{return}
    let y=r.bottom()-17.;
    key(d,action(b.id,Op::Play),Rect::new(r.x,y-15.,57.,30.),if c.started.is_some(){"Пауза"}else{"Пуск"},true);
    let bar=Rect::new(r.x+69.,y-13.,(r.width-158.).max(5.),26.);
    rt.tracks.borrow_mut().insert(b.id,global(d,bar));
    let hot=hit(d,action(b.id,Op::Scrub),bar);
    d.rect(LINE,bar.x,y-1.,bar.width,3.,0.);
    d.rect(MINT,bar.x,y-1.,bar.width*progress,3.,0.);
    d.dot(TEXT,bar.x+bar.width*progress,y,if hot{6.}else{4.});
    let fmt=|t:u64|format!("{}:{:02}",t/60000,t/1000%60);
    d.end(&format!("{} / {}",fmt(time),fmt(len)),r.right(),y,11,QUIET);
}

impl Boring{
    pub(in crate::boring) fn surface_figure(&self,d:&mut Draw<'_>,block:&Block,r:Rect,preview:bool,titled:bool,host:panels::Host){
        let rt=&self.story.blocks;
        match block.content{
            Content::Video{..}|Content::Web{..}|Content::Audio{..}|Content::App{..}=>self.media_figure(d,block,r,preview,host),
            Content::Trace{..}|Content::Series{..} if preview=>data_view::figure(d,rt,block,r,View::Phantom),
            Content::Trace{..}|Content::Series{..}=>data_view::surface(d,rt,block,r,titled),
            Content::Plot{..}=>chart_area(d,rt,block,r,if preview{View::Phantom}else{View::Inline}),
            _=>{}
        }
    }

    pub(super) fn block_flow(&self,d:&mut Draw<'_>,b:Rect,t:&Thread){
        if b.width<190.||b.height<156.{return}
        let rt=&self.story.blocks;
        let narrow=b.width<540.;
        let w=(b.width-if narrow{34.}else{58.}).min(706.);
        let x=(b.center_x()-w/2.).round();
        let subject=t.blocks.iter().find(|block|layout::style(block).is_some()&&self.block_surface(block).is_none());
        let header=subject.map_or(46.,|s|study::header_height(b.width,rt,s));
        let rows=rt.library.recent.len().min(((b.height-header-116.).max(32.)/32.) as usize);
        let top=b.y+header+rows as f64*32.;
        let foot=if narrow{64.}else{77.};
        d.rect(PAPER,b.x,b.y,b.width,b.height,0.);
        if let Some(subject)=subject{
            study::header(d,rt,subject,b,&t.heading);
        }else{
            let compact=b.width<465.;
            let scale=((b.width-12.)/212.).min(1.);
            let mut x=b.right()-9.;
            for (op,label,width,selected) in [
                (Op::Panel,if compact{"Ещё"}else{"Материалы"},if compact{53.}else{99.},rt.drawer||rt.summary),
                (Op::OpenChat,"Открыть",72.,rows>0),
                (Op::SaveChat,"Сохранить",87.,rt.library.busy()),
            ]{
                let width=width*scale;
                x-=width;
                key(d,action(0,op),Rect::new(x,b.y+6.,width,32.),label,selected);
            }
            if x-b.x>80.{title(d,&t.heading,b.x+19.,b.y+22.,x-b.x-28.,14);}
        }
        for (i,name) in rt.library.recent.iter().take(rows).enumerate(){
            let y=b.y+header+i as f64*32.;
            let row=Rect::new(b.x+8.,y,b.width-16.,31.);
            let hot=hit(d,action(i as u16,Op::Recent),row);
            if hot{d.rect("#2a2a2d",row.x,y,row.width,31.,6.);}
            if b.width>447.{d.label(if i==0{"Последнее"}else{"Сохранение"},b.x+19.,y+16.,13,if i==0{MINT}else{QUIET});}
            let stamp=name.strip_prefix("Chat-").and_then(|v|v.strip_suffix("Z.uzchat"))
                .filter(|s|s.len()==21&&s.is_ascii()).map(|s|format!("{}   {}:{}:{} UTC",&s[..10],&s[11..13],&s[13..15],&s[15..17]));
            let name=fit(d,stamp.as_deref().unwrap_or(name),row.width-14.,13);
            d.end(&name,row.right()-9.,y+16.,13,TEXT);
            d.rect(RULE,row.x,y+31.,row.width,1.,0.);
        }
        let scroll=Rect::new(b.x,top,b.width,b.bottom()-foot-top);
        rt.view.set(Some(global(d,scroll)));
        let start=d.hits.len();
        d.c.save();d.c.clip_rect(scroll.x,scroll.y,scroll.width,scroll.height);
        let mut y=top+11.-self.story.scroll;
        let (left,measure)=(x,w);
        let mut around:Option<Rect>=None;
        let gap=if narrow{15.}else{18.};
        for (index,block) in t.blocks.iter().enumerate(){
            self.meter.scope.set(block.content.kind());
            // A float occupies every baseline down to its bottom, even across
            // paragraph IDs. Only the next non-text block clears it.
            if !matches!(block.content,Content::Text{..}){
                if let Some(a)=around.take(){y=y.max(a.bottom()+gap);}
            }
            let base=y;
            let id=block.id;
            let surface=self.block_surface(block);
            let placement=if let Some((_,spec))=surface{
                match spec.wrap{
                    panels::Wrap::Auto=>block.flow,panels::Wrap::Off=>Flow::Full,
                    panels::Wrap::Left=>Flow::Left,panels::Wrap::Right=>Flow::Right,
                }
            }else if rt.controls.get(&id).is_some_and(|c|c.layout.style==layout::Style::Wrap){Flow::Right}else{block.flow};
            let flow=placement!=Flow::Full&&measure>=555.&&!matches!(block.content,Content::Text{..})
                &&t.blocks.get(index+1).is_some_and(|next|matches!(next.content,Content::Text{..}));
            let w=if !flow{measure}else{match block.content{
                Content::Image{..}=>measure.min(242.),
                Content::Video{..}|Content::Audio{..}|Content::App{..}=>measure*0.49,
                _=>(measure*0.46).min(321.),
            }};
            let x=if flow&&placement==Flow::Right{left+measure-w}else{left};
            if let Some((target,spec))=surface{
                let height=match block.content{
                    Content::Panel{height,..}=>height as f64,
                    Content::Plot{..}=>if narrow{155.}else{184.},
                    Content::Video{..}=>media::video_height(rt,id,w),
                    Content::Audio{..}=>142.,
                    Content::App{..}=>w*9./16.+108.,
                    Content::Web{height,..}=>36.+rt.controls.get(&id).and_then(|c|c.intrinsic).unwrap_or(height) as f64,
                    _=>data_view::height(rt,block),
                };
                let h=self.inline_surface(d,target,spec,Rect::new(x,y,w,height));
                let bounds=Rect::new(x,y,w,h);
                rt.boxes.borrow_mut().insert(id,global(d,bounds));
                if flow{around=Some(bounds);}else{y+=h+gap;}
                continue
            }
            match &block.content{
                Content::Panel{panel,height,..}=>{
                    // This is the existing live body. The text flow owns the surrounding space.
                    let r=Rect::new(x,y,w,*height as f64);
                    if let Some(p)=self.work.doc.get(*panel){
                        let first=d.hits.len();
                        d.c.save();d.c.clip_rect(r.x,r.y,r.width,r.height);
                        if block.supports_views(&self.work){
                            hit(d,action(id,Op::Body),r);
                            hit(d,action(id,Op::Lift),Rect::new(x,y,w,37.));
                        }
                        if !matches!(p.kind,6|9|10){d.rect("#ffffff",x,y,w,r.height,0.);}
                        self.work_widget(d,p,r);
                        crop(d,first,r);
                        d.c.restore();
                    }
                    y=r.bottom();
                }
                Content::Text{body}=>{
                    let mut lines=vec![];
                    y=rich_around(d,body,100000+id as usize,x,y,w,around,|r|lines.push(r));
                    rt.lines.borrow_mut().insert(id,lines.into_iter().map(|r|rect_json(global(d,r))).collect());
                }
                Content::Trace{..}|Content::Series{..}=>{
                    let h=data_view::height(rt,block);
                    let h=if layout::style(block).is_some(){
                        study::inline(d,rt,block,x,y,w,h)
                    }else{
                        data_view::figure(d,rt,block,Rect::new(x,y,w,h),View::Inline);
                        h
                    };
                    y+=h;
                }
                Content::Plot{..}=>{
                    let h=if narrow{146.}else{178.};
                    chart_area(d,rt,block,Rect::new(x,y,w,h),View::Inline);y+=h;
                }
                Content::Image{title,src}=>{
                    let ratio=rt.images.borrow().get(&id).map_or(16./9.,|v|v.w as f64/v.h as f64);
                    let width=w.min(280.).min(ratio*190.);
                    let r=Rect::new(x,y,width,width/ratio);
                    let local=src=="local";
                    let ready=!local||rt.controls.get(&id).is_some_and(|c|c.status=="ready");
                    if local{
                        if cfg!(target_arch="wasm32"){
                            if rt.lightbox.is_none(){place(d,rt,id,r,scroll,false,false);}
                            if !ready{d.mid("Выбрать изображение…",r.center_x(),r.center_y(),13,BLUE_LINK);}
                        }else if ready{picture(d,rt,id,r);}
                        else{d.mid(if rt.controls.get(&id).is_some_and(|c|c.status=="loading"){"Чтение…"}else{"Перетащи изображение в чат"},r.center_x(),r.center_y(),12,QUIET);}
                    }else{picture(d,rt,id,r);}
                    let hot=(ready||cfg!(target_arch="wasm32"))&&hit(d,action(id,if ready{Op::Zoom}else{Op::Pick}),r);
                    let caption=fit(d,title,w,12);
                    d.label(&caption,x,r.bottom()+15.,12,if hot{BLUE_LINK}else{QUIET});
                    y=r.bottom()+24.;
                }
                Content::Video{..}=>{
                    let width=w.min(448.);
                    let h=width*9./16.+66.;
                    motion(d,rt,block,Rect::new(x,y,width,h),scroll,self.clock);y+=h;
                }
                Content::Web{height,..}=>{
                    let measured=rt.controls.get(&id).and_then(|c|c.intrinsic).unwrap_or(*height);
                    let h=36.+measured as f64;
                    web(d,rt,block,Rect::new(x,y,w,h),scroll,View::Inline);y+=h;
                }
                Content::App{..}|Content::Audio{..}=>unreachable!("always a block surface"),
            }
            let bounds=Rect::new(x,base,w,y-base);
            rt.boxes.borrow_mut().insert(id,global(d,bounds));
            if flow{around=Some(bounds);y=base;continue}
            y+=gap;
        }
        if let Some(a)=around{y=y.max(a.bottom()+gap);}
        self.meter.scope.set("app");
        self.message_tail(d,b,t,scroll,start,x,y+12.,w,foot);
        let issue=rt.intake_error.as_ref().filter(|(at,_)|self.clock.saturating_sub(*at)<5000);
        if rt.dragging_file||issue.is_some(){
            let hint=if rt.dragging_file{"Отпусти, чтобы добавить в ленту"}else{&issue.unwrap().1};
            let y=scroll.bottom()-39.;
            let text=fit(d,hint,w-30.,14);
            d.rect(if rt.dragging_file{"#16473f"}else{"#523228"},x,y,w,36.,8.);
            d.mid(&text,x+w/2.,y+18.,14,TEXT);
        }else if let Some((hint,error))=rt.library.notice(self.clock){
            let text=fit(d,hint,w-30.,13);
            let y=scroll.bottom()-39.;
            d.rect(if error{"#523228"}else{"#153d35"},x,y,w,34.,7.);
            d.mid(&text,x+w/2.,y+17.,13,if error{TEXT}else{MINT});
        }
    }

    pub(super) fn block_side(&self,d:&mut Draw<'_>,r:Rect,t:&Thread,popup:bool){
        let rt=&self.story.blocks;
        d.rect(PAPER,r.x,r.y,r.width,r.height,0.);
        let x=r.x+19.;let w=(r.width-38.).max(1.);
        if rt.at(Place::Side){self.block_detail(d,r,t,false);return}
        title(d,"Сводка",x,r.y+23.,w-43.,14);
        if popup{cross(d,0,Op::Close,Rect::new(r.right()-46.,r.y+6.,34.,34.));}
        if w<82.{return}
        let mut y=r.y+71.;
        d.label("В сообщении",x,y,13,QUIET);y+=27.;
        for b in t.blocks.iter().filter(|v|!matches!(v.content,Content::Text{..})){
            if y+16.>r.bottom(){break}
            let focus=hit(d,action(b.id,Op::Jump),Rect::new(x-6.,y-15.,w+12.,31.));
            if focus{d.rect("#282729",x-6.,y-15.,w+12.,31.,6.);}
            icon(d,b.content.kind(),x,y,if focus{BLUE_LINK}else{QUIET});
            let name=fit(d,b.content.title(),w-26.,13);
            d.label(&name,x+24.,y,13,if focus{TEXT}else{"#cecbce"});
            y+=32.;
        }
        for b in &t.blocks{
            if y+70.>r.bottom(){break}
            if let Content::Plot{values,x:labels,unit,..}=&b.content{
                if let Some(i)=rt.controls.get(&b.id).and_then(|v|v.selected){
                    d.rect(RULE,x,y+2.,w,1.,0.);
                    let name=fit(d,b.content.title(),w,12);d.label(&name,x,y+28.,12,QUIET);
                    let val=fit(d,&format!("{}  ·  {} {}",labels[i],values[i],unit),w,14);
                    d.label(&val,x,y+53.,14,MINT);y+=76.;
                }
            }
        }
    }
    fn block_zones(&self,d:&Draw<'_>,b:Rect,t:&Thread,g:&Geometry){
        let all=global(d,b);
        let region=|id|g.groups.iter().find(|(k,_)|*k==id).map(|(_,r)|*r);
        let chat=region(t.chat).unwrap_or(all);
        let rail=region(t.side).filter(|r|r.width>40.).unwrap_or_else(||{
            let w=(all.width*0.16).min(98.);
            Rect::new(all.right()-w,all.y,w,all.height)
        });
        let h=(chat.height*0.20).min(92.);
        let dock=region(t.widget).unwrap_or(Rect::new(chat.x,chat.bottom()-h,chat.width,h));
        let bar=Rect::new(chat.x,chat.y,chat.width,(46.*d.scale).min(chat.height/4.));
        let mut zones=self.story.regions.borrow_mut();
        zones.clear();
        zones.extend([(Place::Text,chat),(Place::Dock,dock),(Place::Side,rail),(Place::Window,bar)]);
    }
    fn block_phantom(&self,d:&mut Draw<'_>,b:Rect,t:&Thread){
        let s=&self.story;
        let rt=&s.blocks;
        let (Some((px,py)),Some(id))=(s.drag,rt.lifting)else{return};
        let Some(block)=t.blocks.iter().find(|b|b.id==id)else{return};
        let (u,v)=((px-d.x)/d.scale,(py-d.y)/d.scale);
        if let Some(place)=s.target{
            let zone=if place==Place::Text{
                rt.boxes.borrow().get(&id).copied()
            }else{s.regions.borrow().iter().find(|(p,_)|*p==place).map(|(_,r)|*r)};
            if let Some(r)=zone{
                let (x,y,w,h)=((r.x-d.x)/d.scale,(r.y-d.y)/d.scale,r.width/d.scale,r.height/d.scale);
                d.rect("#6ee4ca10",x,y,w,h,0.);
                match place{
                    Place::Side=>d.rect(MINT,x,y,2.,h,0.),
                    Place::Dock=>d.rect(MINT,x,y,w,2.,0.),
                    Place::Window=>d.rect(MINT,x,y+h-2.,w,2.,0.),
                    Place::Text=>d.rect(MINT,x-7.,y,2.,h,0.),
                }
            }
        }
        let w=(b.width-28.).min(323.);
        let h=(b.height-24.).min(186.);
        let x=(u-0.31*w).clamp(b.x+9.,b.right()-w-9.);
        let y=(if v+h+21.<b.bottom(){v+13.}else{v-h-12.}).clamp(b.y+9.,b.bottom()-h-9.);
        let r=Rect::new(x,y,w,h);
        rt.phantom.set(Some(global(d,r)));
        for i in [8.,4.,2.]{d.rect("#00000024",x-i,y-i+3.,w+2.*i,h+2.*i,i+7.);}
        d.rect("#525956",x-1.,y-1.,w+2.,h+2.,10.);
        d.rect(PAPER,x,y,w,h,9.);
        let inner=r.inset(12.);
        match block.content{
            Content::Web{..}=>web(d,rt,block,inner,b,View::Phantom),
            Content::Plot{..}=>chart_area(d,rt,block,inner,View::Phantom),
            Content::Trace{..}|Content::Series{..}=>data_view::figure(d,rt,block,inner,View::Phantom),
            Content::Panel{panel,..}=>self.panel_projection(d,block,panel,inner,View::Phantom),
            _=>{}
        }
    }
    pub(super) fn block_detail(&self,d:&mut Draw<'_>,r:Rect,t:&Thread,child:bool){
        let rt=&self.story.blocks;
        d.rect(PAPER,r.x,r.y,r.width,r.height,0.);
        let Some(block)=t.blocks.iter().find(|b|Some(b.id)==rt.side)else{return};
        rt.detail_rect.set(Some(global(d,r)));
        let w=(r.width-32.).min(820.);
        if w<70.||r.height<86.{cross(d,0,Op::Close,Rect::new(r.right()-32.,r.y+1.,30.,30.));return}
        let inner=Rect::new(r.center_x()-w/2.,r.y+8.,w,r.height-21.);
        let start=d.hits.len();
        match block.content{
            Content::Web{..}=>web(d,rt,block,inner,r,View::Detail),
            Content::Plot{..}=>chart_area(d,rt,block,inner,View::Detail),
            Content::Trace{..}|Content::Series{..}=>data_view::figure(d,rt,block,inner,View::Detail),
            Content::Panel{panel,..}=>self.panel_projection(d,block,panel,inner,View::Detail),
            _=>{}
        }
        if child{
            // Native window coordinates are independent of the desktop canvas.
            for (a,_) in &mut d.hits[start..]{
                if *a==A::Work(W::Story(action(block.id,Op::Shift))){
                    *a=A::Work(W::Story(action(block.id,Op::Back)));
                }
            }
        }
    }
    pub(super) fn block_overlay(&self,d:&mut Draw<'_>,b:Rect,t:&Thread,first:usize,mobile:bool,g:&Geometry){
        let rt=&self.story.blocks;
        if let Some(block)=t.blocks.iter().find(|b|layout::style(b).is_some()&&self.block_surface(b).is_none()){
            study::child(d,rt,block);
            if rt.layout_menu==Some(block.id){study::menu(d,rt,block,b,first);return}
        }
        self.block_zones(d,b,t,g);
        if let Some(id)=rt.lightbox{
            d.hits.truncate(first);
            d.rect("#000000d8",b.x,b.y,b.width,b.height,0.);
            hit(d,action(id,Op::Shield),b);
            let area=b.inset(if b.width<540.{18.}else{50.});
            let bounds=Rect::new(area.x,area.y+16.,area.width,(area.height-32.).max(1.));
            let local=t.blocks.iter().any(|b|b.id==id&&matches!(&b.content,Content::Image{src,..} if src=="local"));
            let r=if local&&cfg!(target_arch="wasm32"){place(d,rt,id,bounds,b,true,false);bounds}else{picture(d,rt,id,bounds)};
            self.story.sheet_bounds.set(Some(global(d,r)));
            // Keep the entire image inert. Only the backdrop and close control dismiss it.
            hit(d,action(id,Op::Zoom),r);
            cross(d,id,Op::Close,Rect::new(b.right()-48.,b.y+6.,36.,36.));
        }else if mobile&&(rt.drawer||rt.at(Place::Side)){
            d.hits.truncate(first);
            d.rect("#00000078",b.x,b.y,b.width,b.height,0.);
            let w=(b.width-28.).min(440.);
            let panel=Rect::new(b.right()-w,b.y,w,b.height);
            hit(d,action(0,Op::Shield),Rect::new(b.x,b.y,b.width-w,b.height));
            d.c.save();d.c.clip_rect(panel.x,panel.y,w,b.height);
            self.block_side(d,panel,t,true);
            d.c.restore();crop(d,first,b);
        }else if rt.at(Place::Window)&&!self.story.detached{
            let w=(b.width-20.).min(420.);
            let h=(b.height-24.).min(584.);
            let (dx,dy)=self.story.offset.unwrap_or((b.width-w-12.,18.));
            let r=Rect::new(b.x+dx.clamp(9.,b.width-w-9.),b.y+dy.clamp(9.,b.height-h-9.),w,h);
            self.story.floating.set(Some(global(d,r)));
            d.rect("#00000044",r.x-4.,r.y-2.,w+8.,h+10.,9.);
            d.rect("#555558",r.x-1.,r.y-1.,w+2.,h+2.,4.);
            hit(d,action(0,Op::FloatBody),r);
            self.block_detail(d,r,t,false);
        }
        if rt.lightbox.is_none(){self.block_phantom(d,b,t);}
    }
}
