//! One layout pass owns the message, its clip and every embedded viewport.
//! Surface hosts receive the full rectangle and a separate visible intersection.
use super::*;
use super::super::blocks::{Content,Block,Op,Runtime};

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
    if kind=="plot"{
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
fn chart_area(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect){
    let Content::Plot{title:name,values,x,unit,initial}=&b.content else{return};
    let i=rt.controls.get(&b.id).and_then(|c|c.selected).unwrap_or(*initial);
    let hi=*values.iter().max().unwrap() as f64;
    let lo=*values.iter().min().unwrap() as f64;
    let center=r.width<380.;
    let right=format!("{}   ·   {} {}",x[i],values[i],unit);
    let label=fit(d,&right,r.width*0.54,14);
    title(d,name,r.x,r.y+12.,r.width*0.45,if center{14}else{16});
    d.end(&label,r.right(),r.y+12.,14,MINT);
    let chart=Rect::new(r.x+1.,r.y+36.,r.width-2.,r.height-60.);
    rt.tracks.borrow_mut().insert(b.id,global(d,chart));
    let hot=hit(d,action(b.id,Op::Scrub),chart);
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
    if web{hit(d,action(id,Op::Guest),visible);}
    rt.placements.borrow_mut().push(json!({"id":id,"side":side,"rect":rect_json(global(d,r)),"clip":rect_json(global(d,visible))}));
}
fn web(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,clip:Rect,side:bool){
    let Content::Web{html,scripts,url,fallback,..}=&b.content else{return};
    let inline=rt.side==Some(b.id)&&!side;
    let ready=rt.controls.get(&b.id).is_some_and(|c|c.active);
    let host=cfg!(target_arch="wasm32");
    if !side{
        let op=if inline{Op::Back}else{Op::Expand};
        let hot=hit(d,action(b.id,op),Rect::new(r.right()-122.,r.y,122.,32.));
        let color=if hot{TEXT}else{BLUE_LINK};
        d.end(if inline{"Вернуть в ленту"}else{"В панель  ↗"},r.right(),r.y+16.,13,color);
    }
    icon(d,"web",r.x,r.y+16.,QUIET);
    title(d,b.content.title(),r.x+23.,r.y+16.,r.width-if side{24.}else{145.},14);
    let frame=Rect::new(r.x,r.y+36.,r.width,(r.height-36.).max(1.));
    if inline{
        d.label("Страница открыта сбоку",r.x,r.y+53.,13,MUTED);return
    }
    d.c.save();d.c.clip_rect(frame.x,frame.y,frame.width,frame.height);
    if host&&ready{
        place(d,rt,b.id,frame,clip,side,true);
    }else{
        let bottom=paragraph(d,fallback,frame.x,frame.y+2.,frame.width,MUTED);
        if host{
            let by=(bottom+10.).min(frame.bottom()-36.);
            let button=Rect::new(frame.x,by,frame.width.min(202.),32.);
            d.rect(PAPER,r.x,by-2.,r.width,38.,0.);
            let hot=hit(d,action(b.id,Op::Start),button);
            d.rect(if hot{"#454348"}else{"#323135"},button.x,button.y,button.width,button.height,16.);
            d.mid(if *scripts{"Запустить виджет"}else{"Загрузить сайт"},button.center_x(),button.center_y(),13,TEXT);
            if html.is_empty()&&r.width>310.{
                let domain=fit(d,url,r.width-216.,12);d.label(&domain,r.x+214.,button.center_y(),12,QUIET);
            }
        }else{
            let y=(bottom+16.).min(frame.bottom()-11.);
            d.label("Текстовая версия · без веб-хоста",frame.x,y,12,QUIET);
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
    title(d,b.content.title(),r.x+23.,r.y+14.,r.width-104.,14);
    if src=="uzor:ridge"{ridge(d,frame,progress);}
    else if cfg!(target_arch="wasm32"){
        place(d,rt,b.id,frame,clip,false,false);
        if src=="local"{key(d,action(b.id,Op::Pick),Rect::new(r.right()-75.,r.y,75.,29.),"Файл…",false);}
        if len==0{
            d.mid(match c.status.as_str(){"error"=>"Видео недоступно","empty"=>"Выбери файл",_=>"Загрузка…"},frame.center_x(),frame.center_y(),13,QUIET);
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
    pub(super) fn block_flow(&self,d:&mut Draw<'_>,b:Rect,t:&Thread){
        if b.width<190.||b.height<156.{return}
        let rt=&self.story.blocks;
        let narrow=b.width<540.;
        let w=(b.width-if narrow{34.}else{58.}).min(706.);
        let x=(b.center_x()-w/2.).round();
        let top=b.y+46.;
        let foot=if narrow{64.}else{77.};
        d.rect(PAPER,b.x,b.y,b.width,b.height,0.);
        title(d,&t.heading,b.x+19.,b.y+22.,b.width-134.,14);
        key(d,action(0,Op::Panel),Rect::new(b.right()-112.,b.y+6.,99.,32.),"Материалы",rt.drawer);
        let scroll=Rect::new(b.x,top,b.width,b.bottom()-foot-top);
        rt.view.set(Some(global(d,scroll)));
        let start=d.hits.len();
        d.c.save();d.c.clip_rect(scroll.x,scroll.y,scroll.width,scroll.height);
        let mut y=top+11.-self.story.scroll;
        for block in &t.blocks{
            self.meter.scope.set(block.content.kind());
            let base=y;
            let id=block.id;
            match &block.content{
                Content::Text{body}=>y=rich(d,body,100000+id as usize,x,y,w),
                Content::Plot{..}=>{
                    let h=if narrow{146.}else{178.};
                    chart_area(d,rt,block,Rect::new(x,y,w,h));y+=h;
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
                        }else{d.mid("Локальный файл веб-сеанса",r.center_x(),r.center_y(),12,QUIET);}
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
                    let h=if rt.side==Some(id){73.}else{36.+measured as f64};
                    web(d,rt,block,Rect::new(x,y,w,h),scroll,false);y+=h;
                }
            }
            rt.boxes.borrow_mut().insert(id,global(d,Rect::new(x,base,w,y-base)));
            y+=if narrow{15.}else{18.};
        }
        self.meter.scope.set("app");
        self.message_tail(d,b,t,scroll,start,x,y+12.,w,foot);
    }

    pub(super) fn block_side(&self,d:&mut Draw<'_>,r:Rect,t:&Thread,popup:bool){
        let rt=&self.story.blocks;
        d.rect(PAPER,r.x,r.y,r.width,r.height,0.);
        let x=r.x+19.;let w=(r.width-38.).max(1.);
        let selected=rt.side.and_then(|id|t.blocks.iter().find(|b|b.id==id));
        title(d,if selected.is_some(){"Браузер"}else{"Сводка"},x,r.y+23.,w-43.,14);
        if selected.is_some()||popup{cross(d,0,Op::Close,Rect::new(r.right()-46.,r.y+6.,34.,34.));}
        if w<82.{return}
        if let Some(block)=selected{
            web(d,rt,block,Rect::new(x,r.y+54.,w,(r.height-70.).max(39.)),r,true);
            return
        }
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
    pub(super) fn block_overlay(&self,d:&mut Draw<'_>,b:Rect,t:&Thread,first:usize,mobile:bool){
        let rt=&self.story.blocks;
        if let Some(id)=rt.lightbox{
            d.hits.truncate(first);
            d.rect("#000000d8",b.x,b.y,b.width,b.height,0.);
            hit(d,action(id,Op::Shield),b);
            let area=b.inset(if b.width<540.{18.}else{50.});
            let bounds=Rect::new(area.x,area.y+16.,area.width,(area.height-32.).max(1.));
            let local=t.blocks.iter().any(|b|b.id==id&&matches!(&b.content,Content::Image{src,..} if src=="local"));
            let r=if local{place(d,rt,id,bounds,b,true,false);bounds}else{picture(d,rt,id,bounds)};
            self.story.sheet_bounds.set(Some(global(d,r)));
            // Keep the entire image inert. Only the backdrop and close control dismiss it.
            hit(d,action(id,Op::Zoom),r);
            cross(d,id,Op::Close,Rect::new(b.right()-48.,b.y+6.,36.,36.));
        }else if mobile&&(rt.drawer||rt.side.is_some()){
            d.hits.truncate(first);
            d.rect("#00000078",b.x,b.y,b.width,b.height,0.);
            let w=(b.width-28.).min(440.);
            let panel=Rect::new(b.right()-w,b.y,w,b.height);
            hit(d,action(0,Op::Shield),Rect::new(b.x,b.y,b.width-w,b.height));
            d.c.save();d.c.clip_rect(panel.x,panel.y,w,b.height);
            self.block_side(d,panel,t,true);
            d.c.restore();crop(d,first,b);
        }
    }
}
