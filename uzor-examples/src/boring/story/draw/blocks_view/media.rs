//! The widget title and controls belong to Uzor. The media host only owns the content rectangle.
use super::*;

pub(super) fn targets(d:&mut Draw<'_>,rt:&Runtime,id:u16,r:Rect){
    let Some(c)=rt.controls.get(&id)else{return};
    for (i,t) in c.targets.iter().take(64).enumerate(){
        if !t.valid(){continue}
        let [x,y,w,h]=t.rect;
        hit(d,action(id,Op::Element(i)),Rect::new(r.x+x*r.width,r.y+y*r.height,w*r.width,h*r.height));
    }
}
impl Boring{
    // A pin shares the existing pixels and player. Only the expanded copy
    // receives guest input, so it never creates a second tab or decoder.
    pub(in crate::boring) fn pinned_preview(&self,d:&mut Draw<'_>,b:&Block,r:Rect)->bool{
        let rt=&self.story.blocks;
        let Some(c)=rt.controls.get(&b.id)else{return false};
        let (w,h)=(88.,50.);
        let image=Rect::new(r.x,r.y+4.,w,h);
        let at=c.time(self.clock);
        let text=match &b.content{
            Content::Web{url,..}=>c.guest["title"].as_str().unwrap_or(url).to_owned(),
            Content::Audio{..}|Content::Video{..}=>format!("{}:{:02} / {}:{:02}",at/60000,at/1000%60,c.duration/60000,c.duration/1000%60),
            Content::App{..} if c.active=>format!("Кадр {} / {}",c.guest["frame"].as_u64().unwrap_or(0)+1,c.guest["frames"]),
            _=>return false,
        };
        let draw=r.width>=304.;
        let mut x=r.x;
        if draw{
            if matches!(b.content,Content::Audio{..}){
                if let Some(peaks)=c.guest["peaks"].as_array().filter(|v|!v.is_empty()){
                    for i in 0..29{
                        let p=peaks[peaks.len()*i/29].as_f64().unwrap_or(0.);
                        let h=2.+p/255.*34.;
                        d.rect(if i as u64*c.duration<at*29{MINT}else{QUIET},r.x+3.*i as f64,image.center_y()-h/2.,2.,h,1.);
                    }
                }else{icon(d,"audio",r.x+34.,image.center_y(),MINT);}
            }else if rt.images.borrow().contains_key(&b.id){
                // Use the leading lines of a tall page instead of scaling a
                // whole portrait document into a postage stamp.
                if matches!(b.content,Content::Web{..}){
                    let cache=rt.images.borrow();
                    let im=&cache[&b.id];
                    let width=w.max(h*im.w as f64/im.h as f64);
                    d.c.save();d.c.clip_rect(image.x,image.y,w,h);
                    if let Some(p)=d.c.image_painter(){
                        p.draw_image_rgba(&im.pixels,im.w,im.h,image.x,image.y,width,width*im.h as f64/im.w as f64);
                    }
                    d.c.restore();
                }else{picture(d,rt,b.id,image);}
            }else if matches!(&b.content,Content::Video{src,..} if src=="uzor:ridge"){
                ridge(d,image,at as f64/12000.);
            }else{icon(d,b.content.kind(),r.x+37.,image.center_y(),MINT);}
            x+=w+12.;
        }
        let max=(r.right()-x-98.).max(20.);
        let name=fit(d,b.content.title(),max,13);
        let sub=fit(d,&text,max,12);
        d.label(&name,x,r.y+19.,13,TEXT);
        d.label(&sub,x,r.y+40.,12,QUIET);
        true
    }
    pub(super) fn media_figure(&self,d:&mut Draw<'_>,b:&Block,r:Rect,preview:bool,host:panels::Host){
        use panels::{Op as Tool,Host};
        let rt=&self.story.blocks;
        if preview{
            if rt.images.borrow().contains_key(&b.id){picture(d,rt,b.id,r);}
            else if matches!(&b.content,Content::Video{src,..} if src=="uzor:ridge"){
                let t=rt.controls.get(&b.id).map_or(0,|c|c.time(self.clock));
                ridge(d,r,t as f64/12000.);
            }else{d.mid(b.content.title(),r.center_x(),r.center_y(),13,TEXT);}
            return
        }
        let clip=if host==Host::Origin{
            rt.view.get().map_or(r,|v|Rect::new((v.x-d.x)/d.scale,(v.y-d.y)/d.scale,v.width/d.scale,v.height/d.scale))
        }else{r};
        let target=panels::Target::Block(b.id);
        let rt_side=matches!(host,Host::Left|Host::Right);
        let r=if host==Host::Modal||rt_side{r.inset(6.)}else{r};
        if matches!(b.content,Content::Video{..}){
            // Keep the seek bar next to the picture on tall surfaces.
            let h=r.height.min(video_height(rt,b.id,r.width));
            motion(d,rt,b,Rect::new(r.x,r.y,r.width,h),clip,self.clock);
        }else if matches!(b.content,Content::Audio{..}){
            sound(d,rt,b,r,clip,self.clock);
        }else if matches!(b.content,Content::App{..}){
            application(d,rt,b,r);
        }else if matches!(&b.content,Content::Web{url,..} if !url.is_empty())&&
            rt.controls.get(&b.id).is_some_and(|c|c.active)&&!cfg!(target_arch="wasm32"){
            navigation(d,rt,b,r);
            web_body(d,rt,b,r,clip,View::Inline);
        }else{
            icon(d,"web",r.x,r.y+15.,QUIET);
            title(d,b.content.title(),r.x+23.,r.y+15.,r.width-101.,14);
            web_body(d,rt,b,r,clip,View::Inline);
        }
        let expand=if host==Host::Modal{Tool::Back}else{Tool::FullView};
        for (i,op) in [Tool::SideView,expand].into_iter().enumerate(){
            let x=r.right()-52.+i as f64*35.;
            let y=r.y+15.;
            let hot=d.hit(A::Work(W::Surface(target,op)),x-16.,y-15.,32.,30.);
            let active=i==0&&rt_side;
            if hot||active{d.rect(if active{"#244239"}else{"#353539"},x-14.,y-13.,28.,26.,5.);}
            let color=if active{MINT}else if hot{TEXT}else{QUIET};
            if i==0{
                d.path(color,&[(x-8.,y-6.),(x+8.,y-6.),(x+8.,y+6.),(x-8.,y+6.),(x-8.,y-6.)],1.4);
                d.rect(color,x+1.,y-6.,1.5,12.,0.);
                if active{d.rect(color,x+4.,y-4.,2.,8.,0.);}
            }else if host==Host::Modal{
                for k in [-1.,1.]{
                    d.path(color,&[(x-5.,y-5.*k),(x+5.,y+5.*k)],1.5);
                }
            }else{
                for k in [-1.,1.]{
                    let (n,m)=(7.,2.);
                    d.path(color,&[(x+n*k,y-m*k),(x+n*k,y-n*k),(x+m*k,y-n*k)],1.4);
                    d.path(color,&[(x+n*k,y-n*k),(x+m*k,y-m*k)],1.4);
                }
            }
        }
    }
}

fn navigation(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect){
    let c=&rt.controls[&b.id];
    let g=&c.guest;
    let y=r.y+15.;
    for (i,(op,enabled)) in [(Op::HistoryBack,g["back"]==true),(Op::HistoryNext,g["forward"]==true),(Op::Reload,c.status=="ready")].into_iter().enumerate(){
        let x=r.x+14.+i as f64*30.;
        let hot=enabled&&hit(d,action(b.id,op),Rect::new(x-14.,y-14.,28.,28.));
        if hot{d.rect("#393a3d",x-14.,y-14.,28.,28.,4.);}
        let ink=if !enabled{"#5f6063"}else if hot{MINT}else{TEXT};
        if i==2{
            let points=(0..23).map(|j|{
                let a=0.1+j as f64*0.24;(x+6.*a.cos(),y+6.*a.sin())
            }).collect::<Vec<_>>();
            d.path(ink,&points,1.3);
            d.path(ink,&[(x+5.,y-9.),(x+5.,y-4.),(x,y-4.)],1.2);
        }else{
            let k=if i==0{-1.}else{1.};
            d.path(ink,&[(x-2.*k,y-5.),(x+3.*k,y),(x-2.*k,y+5.)],1.6);
        }
    }
    let url=g["url"].as_str().unwrap_or("Загрузка…").trim_start_matches("https://");
    let (label,color)=if g["blocked"]==true{("Сайт вне списка", "#ffc374")}
        else if c.status=="renderer-error"{("Страница недоступна", "#ffc374")}
        else{(url,MINT)};
    let name=fit(d,label,(r.width-171.).max(1.),13);
    d.label(&name,r.x+94.,y,13,color);
}

pub(super) fn video_height(rt:&Runtime,id:u16,width:f64)->f64{
    let ratio=rt.controls.get(&id).and_then(|c|{
        Some(c.guest["height"].as_f64()?/c.guest["width"].as_f64()?)
    }).unwrap_or(9./16.);
    (width*ratio).clamp(72.,560.)+66.
}
fn sound(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,clip:Rect,now:u64){
    let Content::Audio{peaks,src,..}=&b.content else{return};
    let c=&rt.controls[&b.id];
    let local=src=="local"&&cfg!(target_arch="wasm32");
    let len=c.duration;
    let t=c.time(now);
    let pos=t as f64/len.max(1) as f64;
    let r=Rect::new(r.x,r.y,r.width,r.height.min(200.));
    title(d,b.content.title(),r.x+3.,r.y+15.,r.width-if local{150.}else{75.},14);
    if local&&cfg!(target_arch="wasm32"){
        key(d,action(b.id,Op::Pick),Rect::new(r.right()-137.,r.y,67.,29.),"Файл…",false);
    }
    let track=Rect::new(r.x+51.,r.y+33.,(r.width-54.).max(10.),(r.height-65.).max(19.));
    if super::super::blocks::available(){
        place(d,rt,b.id,track,clip,false,false);
    }
    if len==0{
        let text=match c.status.as_str(){
            "renderer-error"|"decode-error"|"error"=>"Ошибка декодирования",
            "renderer-limit"=>"Уже открыто четыре источника",
            "empty"=>"Выбери запись",_ if !super::super::blocks::available()=>"Требуется аудиоплеер",
            "" if src=="local"=>"Перетащи запись в чат",
            _=>"Чтение записи…"
        };
        d.mid(text,r.center_x(),track.center_y(),13,QUIET);return
    }
    let (x,y)=(r.x+21.,track.center_y());
    let over=hit(d,action(b.id,Op::Play),Rect::new(x-20.,y-20.,40.,40.));
    d.dot(if over{TEXT}else{MINT},x,y,18.);
    if c.started.is_some(){
        for u in [-5.,2.]{d.rect(PAPER,x+u,y-6.,3.,12.,1.);}
    }else{d.path(PAPER,&[(x-4.,y-7.),(x+7.,y),(x-4.,y+7.)],0.);}
    rt.tracks.borrow_mut().insert(b.id,global(d,track));
    let hot=hit(d,action(b.id,Op::Scrub),track);
    let count=(track.width/3.).floor().max(1.) as usize;
    for i in 0..count{
        let peak=if let Some(values)=c.guest["peaks"].as_array(){
            values.get(i*values.len()/count).and_then(|v|v.as_f64()).unwrap_or_default()/255.
        }else{peaks.get(i*peaks.len()/count).map_or(0.,|p|*p as f64/255.)};
        let h=3.+peak*(track.height-6.);
        let u=i as f64/count as f64;
        d.rect(if u<pos{MINT}else{"#798187"},track.x+u*track.width,y-h/2.,2.,h,1.);
    }
    d.rect(if hot{TEXT}else{MINT},track.x+pos*track.width-1.,track.y,2.,track.height,1.);
    let fmt=|t:u64|format!("{}:{:02}",t/60000,t/1000%60);
    d.label(&fmt(t),track.x,track.bottom()+15.,12,MINT);
    d.end(&fmt(len),track.right(),track.bottom()+15.,12,QUIET);
}

fn application(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect){
    let c=&rt.controls[&b.id];
    let g=&c.guest;
    title(d,b.content.title(),r.x+3.,r.y+15.,r.width-75.,14);
    if !c.active{
        if cfg!(all(feature="studio",not(target_arch="wasm32"))){
            key(d,action(b.id,Op::AppOpen),Rect::new(r.x,r.y+49.,r.width.min(212.),34.),"Открыть в сообщении",true);
            if c.status=="app-error"{d.label("Проверь проект Studio",r.x,r.y+101.,13,QUIET);}
        }else{d.label("Монитор доступен в EXE со Studio",r.x+2.,r.y+50.,13,QUIET);}
        return
    }
    let h=(r.height-106.).min(r.width*9./16.).max(12.);
    let art=picture(d,rt,b.id,Rect::new(r.x,r.y+32.,r.width,h));
    let track=Rect::new(r.x+3.,art.bottom()+5.,r.width-6.,22.);
    let frames=g["frames"].as_u64().unwrap_or(1).max(1);
    let at=g["frame"].as_u64().unwrap_or_default();
    let x=|n:u64|track.x+n as f64/frames as f64*track.width;
    rt.tracks.borrow_mut().insert(b.id,global(d,track));
    let hot=hit(d,action(b.id,Op::Scrub),track);
    let range=&g["selection"]["span"];
    d.rect("#36383a",track.x,track.y+6.,track.width,10.,2.);
    if let (Some(a),Some(z))=(range[0].as_u64(),range[1].as_u64()){
        d.rect("#278474",x(a),track.y+6.,x(z)-x(a),10.,2.);
    }
    for n in (0..frames).step_by((frames/24).max(1) as usize){
        d.rect("#abb6b8",x(n),track.y+6.,1.,4.,0.);
    }
    d.rect(if hot{TEXT}else{"#ffc374"},x(at),track.y,2.,22.,1.);
    let y=track.bottom()+5.;
    for (i,(op,text)) in [(Op::StepBack,"−1"),(Op::StepNext,"+1")].into_iter().enumerate(){
        key(d,action(b.id,op),Rect::new(r.x+38.*i as f64,y,36.,29.),text,false);
    }
    let marked=range.is_array();
    let w=(r.width-156.).clamp(54.,128.);
    key(d,action(b.id,if marked{Op::ClearMark}else{Op::Mark}),Rect::new(r.x+78.,y,w,29.),
        if marked{"Снять"}else if w<98.{"1 с"}else{"Выделить 1 с"},marked);
    d.end(&format!("{} / {}",at+1,frames),r.right()-3.,y+14.,12,MINT);
}
