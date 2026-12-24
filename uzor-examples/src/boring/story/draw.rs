use super::*;
mod attachment;
mod playback;
mod blocks_view;

const BG:&str="#19191b";
const RAIL:&str="#202023";
const TEXT:&str="#f1f1f2";
const MUTED:&str="#aaaab3";
const LINE:&str="#38383d";
const FIELD:&str="#27272b";
const LINK:&str="#93c5fc";
const SEA:&str="#66daca";
const COLD:&str="#4d91ed";
const WARM:&str="#f5a059";
fn global(d:&Draw<'_>,r:Rect)->Rect{
    Rect::new(d.x+r.x*d.scale,d.y+r.y*d.scale,r.width*d.scale,r.height*d.scale)
}
fn fit(d:&mut Draw<'_>,t:&str,w:f64,size:i32)->String{
    d.c.set_font(&format!("{size}px Inter"));
    uzor::ui::css_box::ellipsize(d.c,t,w.max(0.))
}
fn title(d:&mut Draw<'_>,t:&str,x:f64,y:f64,w:f64,size:i32){
    let text=fit(d,t,w,size);
    d.c.set_font(&format!("bold {size}px Inter"));
    d.c.set_text_align(uzor::render::TextAlign::Left);
    d.c.set_text_baseline(uzor::render::TextBaseline::Middle);
    d.c.set_fill_color(TEXT);d.c.fill_text(&text,x,y);
}
fn hit(d:&mut Draw<'_>,a:Act,r:Rect)->bool{
    d.hit(A::Work(W::Story(a)),r.x,r.y,r.width,r.height)
}
fn key(d:&mut Draw<'_>,a:Act,r:Rect,label:&str,active:bool){
    let hot=hit(d,a,r);
    if active||hot{d.rect(if active{"#36495b"}else{"#36363b"},r.x,r.y,r.width,r.height,7.);}
    let txt=fit(d,label,r.width-5.,13);
    d.mid(&txt,r.center_x(),r.center_y(),13,if hot||active{TEXT}else{MUTED});
}
fn crop(d:&mut Draw<'_>,start:usize,r:Rect){
    let r=global(d,r);
    let mut i=start;
    while i<d.hits.len(){
        let a=d.hits[i].1;
        let x=r.x.max(a.x);let y=r.y.max(a.y);
        let width=r.right().min(a.right())-x;let height=r.bottom().min(a.bottom())-y;
        if width<=0.||height<=0.{d.hits.remove(i);}else{d.hits[i].1=Rect::new(x,y,width,height);i+=1;}
    }
}
fn paragraph(d:&mut Draw<'_>,t:&str,x:f64,mut y:f64,w:f64,color:&str)->f64{
    d.c.set_font("15px Inter");
    let mut line=String::new();
    for word in t.split_whitespace(){
        let joined=if line.is_empty(){word.to_owned()}else{format!("{line} {word}")};
        if d.c.measure_text(&joined)>w&&!line.is_empty(){
            d.label(&line,x,y+10.,15,color);y+=22.;line=word.to_owned();
        }else{line=joined;}
        if d.c.measure_text(&line)>w{
            let trimmed=fit(d,&line,w,15);d.label(&trimmed,x,y+10.,15,color);line.clear();y+=22.;
        }
    }
    if !line.is_empty(){d.label(&line,x,y+10.,15,color);y+=22.;}
    y
}
// Lay out the first hyperlink, emphasis, code and list items in one flow.
// A link gets exactly one hit target even if the caption has several words.
fn rich(d:&mut Draw<'_>,msg:&str,id:usize,x:f64,y:f64,w:f64)->f64{
    rich_around(d,msg,id,x,y,w,None,|_|{})
}
// Re-evaluate the available measure on every baseline, including mid-paragraph.
fn rich_around(d:&mut Draw<'_>,msg:&str,id:usize,x:f64,mut y:f64,w:f64,omit:Option<Rect>,mut line_box:impl FnMut(Rect))->f64{
    let bounds=|row:f64|match omit{
        Some(a) if row<a.bottom()+6.&&a.x<=x+1.=>(a.right()+24.,x+w),
        Some(a) if row<a.bottom()+6.=>(x,a.x-24.),
        _=>(x,x+w),
    };
    let mut linked=false;
    for line in msg.lines(){
        let bullet=line.starts_with("- ");
        let indent=if bullet{16.}else{0.};
        if bullet{d.dot(MUTED,bounds(y).0+5.,y+10.,2.3);}
        let mut start=bounds(y).0+indent;
        let mut u=start;
        let line=line.strip_prefix("- ").unwrap_or(line);
        let (lead,name,_,tail)=if linked{(line,"","","")}else{link_parts(line).unwrap_or((line,"","",""))};
        for (i,part) in [lead,name,tail].iter().enumerate(){
            if part.is_empty(){continue}
            let link=i==1;
            let words=if link{vec![*part]}else{part.split_whitespace().collect()};
            let mut bold=false;
            for word in words{
                let core=word.trim_end_matches(['.',',','!', '?',':',';',')','»']);
                let suffix=&word[core.len()..];
                if core.starts_with("**"){bold=true;}
                let end_bold=core.ends_with("**");
                let code=core.starts_with('`')&&core.ends_with('`');
                let word=format!("{}{suffix}",core.trim_matches('*').trim_matches('`'));
                let font=if code{"13px Inter"}else if bold{"bold 15px Inter"}else{"15px Inter"};
                d.c.set_font(font);
                let mut text=word.to_owned();
                let raw=d.c.measure_text(&text);
                let span=if raw>0.{raw}else{text.chars().count() as f64*7.5}+if code{9.}else{0.};
                if u>start&&u+span>bounds(y).1{
                    line_box(Rect::new(start,y,bounds(y).1-start,22.));
                    y+=22.;start=bounds(y).0+indent;u=start;
                }
                let available=bounds(y).1-start;
                if raw>available-9.{text=uzor::ui::css_box::ellipsize(d.c,&text,(available-9.).max(4.));}
                let measured=d.c.measure_text(&text);
                let width=if measured>0.{measured}else{text.chars().count() as f64*7.5}+if code{9.}else{0.};
                let mut color=TEXT;
                if link{
                    let hot=hit(d,Act::Reader(id),Rect::new(u,y,width,22.));
                    color=if hot{TEXT}else{LINK};
                    d.rect(color,u,y+19.,width,1.,0.);linked=true;
                }else if code{d.rect("#37373c",u,y+1.,width,19.,4.);}
                d.c.set_text_align(uzor::render::TextAlign::Left);
                d.c.set_text_baseline(uzor::render::TextBaseline::Middle);
                d.c.set_fill_color(color);
                d.c.fill_text(&text,u+if code{4.5}else{0.},y+10.);
                u+=width+4.3;
                if end_bold{bold=false;}
            }
        }
        line_box(Rect::new(start,y,bounds(y).1-start,22.));
        y+=if bullet{28.}else{22.};
    }
    y
}
fn grip(d:&mut Draw<'_>,r:Rect){
    let hot=hit(d,Act::Grip,r);
    if hot{d.rect("#3a4047",r.x,r.y,r.width,r.height,6.);}
    for i in 0..3{for j in 0..2{
        d.dot(if hot{TEXT}else{MUTED},r.center_x()-3.+6.*j as f64,r.center_y()-6.+6.*i as f64,1.45);
    }}
}
fn num(x:f64,metric:usize)->String{
    if metric==0{format!("{x:.1}")}else{format!("{x:.2}")}.replace('.',",")
}
fn chart(d:&mut Draw<'_>,t:&Thread,r:Rect,now:u64,live:bool,projected:bool){
    if r.height<95.||r.width<110.{return}
    let start=d.hits.len();d.c.save();d.c.clip_rect(r.x,r.y,r.width,r.height);
    let x=r.x;let y=r.y;let w=r.width;
    let narrow=w<460.;
    let unit=if t.metric==0{"кадр/с"}else{"мс/кадр"};
    grip(d,Rect::new(x,y,28.,30.));
    title(d,&t.title,x+33.,y+15.,w-103.,if narrow{14}else{16});
    if t.place!=Place::Text&&!projected&&!live{key(d,Act::Return,Rect::new(r.right()-70.,y+1.,69.,28.),"В текст",false);}
    if live{
        let phase=(now%3000) as f64/3000.;
        let u=r.right()-47.;
        d.dot(SEA,u,y+15.,3.);
        for i in 0..6{let bh=5.+9.*(phase*6.28+i as f64*1.1).sin().abs();
            d.rect(SEA,u+9.+i as f64*5.,y+15.-bh/2.,3.,bh,1.);}
    }
    let ch=((w-9.)*0.5).floor();
    for (i,(a,name)) in [(Act::Period,["1080p","1440p","2160p"][t.period]),(Act::Metric,if t.metric==0{"Кадров в секунду"}else{"Время кадра"})].iter().enumerate(){
        let q=Rect::new(x+((ch+9.)*i as f64),y+36.,ch,29.);
        let hot=hit(d,*a,q);
        d.rect(if hot{LINK}else{LINE},q.x,q.y,q.width,q.height,7.);
        d.rect(FIELD,q.x+1.,q.y+1.,q.width-2.,q.height-2.,6.);
        let label=fit(d,name,q.width-32.,12);
        d.label(&label,q.x+10.,q.center_y(),12,TEXT);
        let u=q.right()-14.;let v=q.center_y();
        d.path(MUTED,&[(u-4.,v-2.),(u,v+2.),(u+4.,v-2.)],1.6);
    }
    let h=((r.height-98.)/4.).clamp(12.,44.);
    let label=if narrow{(w*0.36).min(108.)}else{158.};
    let u=x+label;
    let space=(w-label-51.).max(8.);
    let rates=t.rates();
    let max=rates.iter().copied().fold(0.,f64::max)*1.025;
    for j in 0..=4{
        let a=u+space*j as f64/4.;
        d.rect(LINE,a,y+77.,1.,h*4.,0.);
    }
    for (i,base) in rates.iter().enumerate(){
        let row=Rect::new(x,y+77.+i as f64*h,w,h);
        let hot=hit(d,Act::Row(i),row);
        if hot{d.rect("#ffffff0c",row.x,row.y,w,h,4.);}
        let text=fit(d,&t.labels[i],label-10.,if narrow{11}else{13});
        d.label(&text,x+2.,row.center_y(),if narrow{11}else{13},if i==t.row{TEXT}else{MUTED});
        let rate=*base;
        let bw=space*rate/max;
        let bh=(h*0.62).min(27.);
        let tone=match (i<2,i==t.row){(true,true)=>"#80baff",(true,false)=>COLD,(false,true)=>"#ffba79",_=>WARM};
        d.rect(tone,u,row.center_y()-bh/2.,bw,bh,(bh/3.).min(5.));
        if live{
            let progress=((now+300*i as u64)%1750) as f64/1750.;
            d.rect("#ffffff7a",u+progress*(bw-3.).max(0.),row.center_y()-bh/2.,bw.min(3.),bh,1.);
        }
        d.label(&num(rate,t.metric),u+bw+6.,row.center_y(),12,if i==t.row{TEXT}else{MUTED});
    }
    if r.height>=183.{
        let legend=y+77.+4.*h+12.;
        for (i,c) in [COLD,WARM].into_iter().enumerate(){
            d.dot(c,x+6.+65.*i as f64,legend,4.);d.label(if i==0{"CPU"}else{"GPU"},x+16.+65.*i as f64,legend,12,MUTED);
        }
        d.end(unit,r.right()-2.,legend,12,MUTED);
    }
    d.c.restore();
    if projected{d.hits.truncate(start);}else{crop(d,start,r);}
}
fn anchor(d:&mut Draw<'_>,a:Act,x:f64,y:f64,w:f64,name:&str){
    let text=fit(d,name,w,13);
    let width=d.c.measure_text(&text).max(85.).min(w);
    let hot=hit(d,a,Rect::new(x,y-12.,width,25.));
    d.label(&text,x,y,13,if hot{TEXT}else{LINK});
    if hot{d.rect(LINK,x,y+9.,width,1.,0.);}
}

impl Boring{
    pub(in crate::boring) fn thread_widget(&self,d:&mut Draw<'_>,p:&Panel,b:Rect)->bool{
        let Some(t)=self.work.thread()else{return false};
        if !t.owns(p.id){return false}
        let start=d.hits.len();
        d.c.save();d.c.clip_rect(b.x,b.y,b.width,b.height);
        d.rect(if p.id==t.chat{BG}else{RAIL},b.x,b.y,b.width,b.height,0.);
        if p.id==t.chat{
            if !t.blocks.is_empty(){self.block_flow(d,b,t);}
            else if let Some(f)=&t.feed{self.playback_view(d,b,t,f);}
            else if let Some(kind)=t.attachment{self.article(d,b,t,kind);}
            else{self.message(d,b,t);}
        }
        else if p.id==t.side&&!t.blocks.is_empty(){self.block_side(d,b,t,false);}
        else if p.id==t.side{self.sources(d,b,t,false);}
        else if !t.blocks.is_empty(){self.block_detail(d,b,t,false);}
        else if t.place==Place::Dock{
            let width=(b.width-32.).min(780.);
            chart(d,t,Rect::new(b.center_x()-width/2.,b.y+9.,width,b.height-15.),self.clock,self.story.drag.is_some(),false);
        }
        d.c.restore();crop(d,start,b);true
    }
    fn message(&self,d:&mut Draw<'_>,b:Rect,t:&Thread){
        let s=&self.story;
        let narrow=b.width<540.;
        let width=(b.width-if narrow{32.}else{72.}).min(if s.wide{1030.}else{774.});
        let x=b.center_x()-width/2.;
        let head=47.;
        let foot=if narrow{64.}else{84.};
        d.rect(LINE,b.x,b.y+head-1.,b.width,1.,0.);
        d.dot(SEA,b.x+21.,b.y+24.,4.);
        d.label(if narrow{"Разговор"}else{"Анализ  /  Обсуждение"},b.x+35.,b.y+23.,14,TEXT);
        if b.width>=590.{key(d,Act::Wide,Rect::new(b.right()-316.,b.y+7.,119.,32.),if s.wide{"По центру"}else{"Во всю ширину"},false);}
        key(d,Act::Panel,Rect::new(b.right()-193.,b.y+7.,103.,32.),"Материалы",s.materials);
        if self.browsing.is_none()&&self.mount.is_none(){
            if d.hit(A::Work(W::Gallery),b.right()-86.,b.y+7.,81.,32.){d.rect(FIELD,b.right()-86.,b.y+7.,81.,32.,6.);}
            d.mid("Образцы",b.right()-46.,b.y+23.,13,LINK);
        }
        if b.height<145.||width<130.{return}
        let scroll=Rect::new(b.x,b.y+head,b.width,b.height-head-foot);
        let start=d.hits.len();
        d.c.save();d.c.clip_rect(scroll.x,scroll.y,scroll.width,scroll.height);
        let mut y=scroll.y+17.-s.scroll;
        let prompt=if narrow{"Что ускорило обработку?"}else{"Что дало наибольший прирост скорости?"};
        let bubble=if narrow{(width-6.).min(229.)}else{330.};
        d.rect("#303034",x+width-bubble,y,bubble,36.,16.);
        d.mid(prompt,x+width-bubble/2.,y+18.,14,TEXT);
        y+=61.;
        title(d,&t.heading,x,y,width,if narrow{18}else{22});
        y=rich(d,&t.intro,5,x,y+21.,width)+15.;
        anchor(d,Act::Reader(0),x,y,width*0.52,&t.source);
        anchor(d,Act::Video,x+(width*0.53).min(186.),y,width*0.45,if s.video_length.is_some(){"Видеофайл"}else{"Видео · 0:12"});
        y+=21.;
        if t.clip{
            let vh=(width*0.45).clamp(120.,254.);
            self.movie(d,Rect::new(x,y,width,vh));y+=vh+15.;
        }
        let rate=t.rates()[t.row];
        for i in 0..2{
            if t.slot==i{
                if t.place==Place::Text{
                    let h=if narrow{225.}else{268.};
                    chart(d,t,Rect::new(x,y,width,h),self.clock,s.drag.is_some(),false);
                    y+=h+12.;
                    anchor(d,Act::Slot,x,y,width,if i==0{"Переместить под вывод"}else{"Поставить перед выводом"});
                    y+=26.;
                }else{
                    let name=match t.place{Place::Side=>"в материалах",Place::Dock=>"в нижнем доке",_=>"в окне"};
                    let hot=hit(d,Act::Target(Place::Text),Rect::new(x,y,width,40.));
                    d.rect(if hot{"#283c43"}else{FIELD},x,y,width,40.,8.);
                    d.label(&format!("График {name}"),x+12.,y+20.,13,MUTED);
                    d.end("Вернуть",x+width-13.,y+20.,13,SEA);
                    y+=57.;
                }
            }
            if i==0{
                title(d,"Выбранная серия",x,y+5.,width,15);
                let text=format!("{}  ·  {} {}. Значения рассчитаны для демонстрационной сцены.",t.labels[t.row],num(rate,t.metric),if t.metric==0{"кадр/с"}else{"мс/кадр"});
                y=paragraph(d,&text,x,y+21.,width,MUTED)+18.;
                title(d,"Откуда разница",x,y+6.,width,15);
                y=rich(d,&t.details,6,x,y+24.,width)+11.;
            }
        }
        if let Some(link)=&s.local_link{anchor(d,Act::Reader(1),x,y,width,link);y+=32.;}
        self.message_tail(d,b,t,scroll,start,x,y,width,foot);
    }
    #[allow(clippy::too_many_arguments)]
    fn message_tail(&self,d:&mut Draw<'_>,b:Rect,t:&Thread,scroll:Rect,start:usize,x:f64,mut y:f64,width:f64,foot:f64){
        let s=&self.story;
        let current=&self.work.live[&t.chat];
        for (idx,(_,msg)) in current.messages.iter().enumerate(){
            d.label("Вы",x,y+9.,12,MUTED);y+=23.;
            y=rich(d,msg,10+idx,x,y,width)+16.;
        }
        d.c.restore();crop(d,start,scroll);
        let max=(y+s.scroll-scroll.bottom()).max(0.);
        s.max.set(max);
        if max>0.{
            let h=(scroll.height*scroll.height/(scroll.height+max)).max(18.);
            // Leave the host's outer edge and the splitter's half grip to their owners.
            let a=Rect::new(scroll.right()-17.,scroll.y,12.,scroll.height);
            let hot=hit(d,Act::Scroll,a);
            d.rect(if hot{TEXT}else{"#65656d"},a.x+5.,scroll.y+(scroll.height-h)*(s.scroll/max).min(1.),4.,h,2.);
        }
        if foot==0.{return}
        let r=Rect::new(x,b.bottom()-foot+5.,width,foot-15.);
        d.rect("#414146",r.x,r.y,r.width,r.height,18.);
        d.rect("#29292c",r.x+1.,r.y+1.,r.width-2.,r.height-2.,17.);
        if t.blocks.is_empty(){
            key(d,Act::Insert,Rect::new(x+7.,r.center_y()-17.,32.,34.),"",s.menu);
            d.rect(TEXT,x+16.,r.center_y()-1.,14.,2.,1.);
            d.rect(TEXT,x+22.,r.center_y()-7.,2.,14.,1.);
        }else if cfg!(target_arch="wasm32")&&self.mount.is_none(){
            let hot=hit(d,Act::Block(0,blocks::Op::Attach),Rect::new(x+6.,r.center_y()-17.,34.,34.));
            let tone=if hot{TEXT}else{MUTED};
            d.rect(tone,x+16.,r.center_y()-1.,14.,2.,1.);
            d.rect(tone,x+22.,r.center_y()-7.,2.,14.,1.);
        }else{
            let hot=hit(d,Act::Down,Rect::new(x+6.,r.center_y()-17.,34.,34.));
            d.mid("↓",x+23.,r.center_y(),18,if hot{TEXT}else{MUTED});
        }
        let input=Rect::new(x+42.,r.y+3.,width-93.,r.height-6.);
        d.hit(A::Work(W::Compose(t.chat)),input.x,input.y,input.width,input.height);
        let value=self.work.typing.as_ref().filter(|(k,_)|*k==W::Compose(t.chat)).map(|(_,v)|format!("{v}│")).unwrap_or_else(||current.draft.clone());
        let placeholder=if t.blocks.is_empty()||input.width<300.{"Сообщение или ссылка"}else{"Вставь ссылку или перетащи файл"};
        let shown=fit(d,if value.is_empty(){placeholder}else{&value},input.width,14);
        d.label(&shown,input.x,input.center_y(),14,if value.is_empty(){MUTED}else{TEXT});
        let send=d.hit(A::Work(W::Post(t.chat)),r.right()-45.,r.center_y()-18.,36.,36.);
        d.dot(if send{SEA}else{TEXT},r.right()-26.,r.center_y(),15.);
        d.mid("↑",r.right()-26.,r.center_y(),18,BG);
        if s.menu{
            let height=if cfg!(target_arch="wasm32"){112.}else{77.};
            let pop=Rect::new(x,r.y-height-8.,width.min(224.),height);
            d.hits.truncate(start);
            hit(d,Act::Close,b);
            d.rect("#343439",pop.x,pop.y,pop.width,pop.height,11.);
            for (j,(act,text)) in [(Act::Link,"Ссылка на сводку"),(Act::Clip,if t.clip{"Убрать ролик"}else{"Вставить ролик"}),(Act::File,"Открыть видеофайл")].into_iter().enumerate(){
                if act==Act::File&&!cfg!(target_arch="wasm32"){continue}
                key(d,act,Rect::new(x+4.,pop.y+4.+j as f64*35.,pop.width-8.,34.),text,false);
            }
        }
    }

    fn sources(&self,d:&mut Draw<'_>,b:Rect,t:&Thread,popup:bool){
        d.rect(RAIL,b.x,b.y,b.width,b.height,0.);
        let x=b.x+16.;let w=b.width-32.;
        title(d,"Материалы",x,b.y+24.,w-48.,15);
        if popup{key(d,Act::Panel,Rect::new(b.right()-43.,b.y+5.,34.,36.),"×",false);}
        let mut y=b.y+50.;
        if t.place==Place::Side{
            let h=(b.height-68.).min(280.);
            chart(d,t,Rect::new(x,y,w,h),self.clock,self.story.drag.is_some(),false);y+=h+18.;
        }else{
            d.label("В обсуждении",x,y+10.,13,MUTED);
            for (i,c) in ["#927cf5","#57b9ab","#f3ab76"].iter().enumerate(){
                d.dot(c,x+12.+i as f64*20.,y+40.,11.);
                d.mid(["К","Л","А"][i],x+12.+i as f64*20.,y+40.,11,BG);
            }
            d.label("3 участника",x+76.,y+40.,13,TEXT);
            y+=74.;
        }
        d.rect(LINE,x,y,w,1.,0.);y+=26.;
        title(d,"Источники",x,y,w,14);y+=30.;
        for (i,label) in [t.source.as_str(),"Таблица замеров","Как читать график"].iter().enumerate(){
            d.rect(LINE,x,y-7.,12.,14.,2.);
            d.rect(MUTED,x+3.,y-3.,6.,1.,0.);d.rect(MUTED,x+3.,y,5.,1.,0.);
            anchor(d,Act::Reader(2+i),x+23.,y,w-24.,label);y+=34.;
        }
        if y+78.<b.bottom()&&t.place!=Place::Side{
            y+=8.;d.rect(LINE,x,y,w,1.,0.);
            paragraph(d,"Потяни график за шесть точек рядом с заголовком. Здесь можно оставить его на виду.",x,y+17.,w,MUTED);
        }
    }

    fn reader(&self,d:&mut Draw<'_>,b:Rect,t:&Thread,page:usize){
        let x=b.x+17.;let w=b.width-34.;
        let pos=match page{1|3=>1,4=>2,_=>0};
        let url=if page>=5{
            self.story_url(page).unwrap_or("")
        }else{["local://notes/method","local://notes/results","local://notes/guide"][pos]};
        d.rect(RAIL,b.x,b.y,b.width,b.height,10.);
        let address=Rect::new(x,b.y+12.,w-36.,31.);
        d.rect(BG,address.x,address.y,address.width,address.height,8.);
        let text=fit(d,url,w-55.,13);
        d.label(&text,x+10.,address.center_y(),13,TEXT);
        key(d,Act::Close,Rect::new(b.right()-48.,b.y+10.,36.,34.),"×",false);
        for (i,name) in ["Методика","Замеры","Справка"].iter().enumerate(){
            key(d,Act::Reader(2+i),Rect::new(x+i as f64*w/3.,b.y+53.,w/3.-3.,32.),name,pos==i&&page<5);
        }
        let y=b.y+113.;
        if page>=5{
            if self.story.web{
                self.story.web_rect.set(Some(global(d,Rect::new(x,y-16.,w,(b.bottom()-y-2.).max(1.)))));
                return
            }
            title(d,"Внешняя ссылка",x,y,w,16);
            let ny=paragraph(d,url,x,y+21.,w,LINK)+20.;
            if cfg!(target_arch="wasm32"){
                key(d,Act::Browse,Rect::new(x,ny,w,39.),"Загрузить сайт здесь",true);
                paragraph(d,"Откроется в изолированной области без скриптов. Некоторые сайты запрещают встраивание.",x,ny+56.,w,MUTED);
            }else{
                paragraph(d,"Загрузка внешних сайтов доступна в HTML. В этом окне доступны локальные страницы.",x,ny,w,MUTED);
            }
        }else if pos==1{
            title(d,&t.title,x,y,w,16);
            for (i,v) in t.rates().into_iter().enumerate(){
                let a=Rect::new(x,y+21.+i as f64*35.,w,34.);
                let hot=hit(d,Act::Row(i),a);
                if i==t.row||hot{d.rect("#334353",a.x,a.y,w,34.,5.);}
                let text=fit(d,&t.labels[i],w-75.,13);
                d.label(&text,x+7.,a.center_y(),13,TEXT);
                d.end(&num(v,t.metric),x+w-7.,a.center_y(),13,SEA);
            }
            key(d,Act::Metric,Rect::new(x,y+177.,w,34.),if t.metric==0{"Кадры в секунду"}else{"Время кадра в мс"},true);
        }else{
            title(d,if pos==0{&t.source}else{"Как читать график"},x,y,w,16);
            let body=if pos==0{"Все серии используют один набор кадров. Сравниваем обработку в одном потоке, блоками и с общим буфером. Цифры в этом примере синтетические."}
                else{"Синий цвет обозначает CPU, оранжевый — GPU. Чем выше частота кадров, тем лучше. Для времени одного кадра всё наоборот. Нажми на полосу, чтобы сменить выбранную серию."};
            let y=paragraph(d,body,x,y+24.,w,TEXT);
            anchor(d,Act::Reader(1),x,y+24.,w,"Открыть таблицу замеров");
        }

    }
    fn movie(&self,d:&mut Draw<'_>,r:Rect){
        let elapsed=self.story.playhead(self.clock);
        let duration=self.story.video_length.unwrap_or(12000);
        let phase=if duration==0{0.}else{(elapsed as f64/duration as f64).min(1.)};
        d.c.save();d.c.clip_rect(r.x,r.y,r.width,r.height);
        d.rect("#10141e",r.x,r.y,r.width,r.height,9.);
        let h=r.height-33.;
        if !self.video_frame(d,r,h,elapsed)&&self.story.video_length.is_none(){
            let height=h*0.52;
            let unit=(r.width/38.).min(19.);
            for j in 0..3{
                for i in 0..39{
                    let u=i as f64/38.;
                    let x=r.x+r.width*u;
                    let k=j as f64;
                    let y=r.y+height+(u*8.+phase*19.+k).sin()*height*0.33+(u*17.-phase*31.+k*3.).cos()*height*0.17;
                    d.rect(["#264781","#4588de","#70dacb"][j],x-unit*0.32,y,unit*0.64,r.y+h-y,unit*0.3);
                }
            }
            title(d,["01    Кадр","02    Блоки","03    Общий буфер"][(elapsed/4000) as usize],r.x+15.,r.y+21.,r.width-30.,16);
        }
        let y=r.bottom()-17.;
        key(d,Act::Play,Rect::new(r.x+5.,y-15.,62.,30.),if self.story.playing{"Пауза"}else{"Пуск"},true);
        let x=r.x+78.;let w=(r.width-172.).max(1.);
        if duration!=0{hit(d,Act::Seek,Rect::new(x,y-14.,w,28.));}
        d.rect(LINE,x,y-1.,w,3.,1.);
        d.rect(SEA,x,y-1.,w*phase,3.,1.);d.dot(TEXT,x+w*phase,y,4.);
        let time=|v:u64|format!("{}:{:02}",v/60000,(v/1000)%60);
        let stamp=if duration==0{time(elapsed)}else{format!("{} / {}",time(elapsed),time(duration))};
        d.end(&stamp,r.right()-11.,y,12,TEXT);
        d.c.restore();
    }

    pub(in crate::boring) fn thread_mobile(&self,d:&mut Draw<'_>,b:Rect,g:&mut Geometry,t:&Thread){
        let dock=t.place==Place::Dock||self.story.blocks.at(Place::Dock);
        let mut r=b;
        if dock{r.height=(b.height*0.55).max(b.height-292.);}
        for (id,area) in [(t.chat,r),(t.widget,Rect::new(b.x,r.bottom()+1.,b.width,(b.height-r.height-1.).max(0.)))]{
            if id==t.widget&&!dock{break}
            if let Some(p)=self.work.doc.get(id){
                self.meter.panel(d,&self.work.doc,p,area);
                g.groups.push((id,global(d,area)));self.thread_widget(d,p,area);
            }
        }
    }
    pub(in crate::boring) fn thread_overlay(&self,d:&mut Draw<'_>,b:Rect,g:&mut Geometry,first:usize){
        let Some(t)=self.work.thread()else{return};
        if b.width<160.||b.height<136.{return}
        let s=&self.story;
        let mobile=b.width<700.||t.mobile||t.attachment.is_some();
        if !t.blocks.is_empty()&&s.reader.is_none(){
            self.block_overlay(d,b,t,first,mobile,g);
            return
        }
        if let Some(kind)=t.attachment.filter(|_|s.preview){
            self.lightbox(d,b,t,kind,first);
            return
        }
        if s.reader.is_some()||mobile&&s.materials{
            let sheet=t.sheet&&s.reader.is_none();
            let w=if sheet{b.width}else{(b.width*0.90).min(469.)};
            let h=if sheet{(b.height*0.74).min(600.)}else{b.height};
            let panel=Rect::new(b.right()-w,b.bottom()-h,w,h);
            d.hits.truncate(first);
            d.rect("#00000079",b.x,b.y,b.width,b.height,0.);
            let area=if sheet{Rect::new(b.x,b.y,b.width,b.height-h)}else{Rect::new(b.x,b.y,b.width-w,h)};
            hit(d,Act::Dismiss,area);
            d.c.save();d.c.clip_rect(panel.x,panel.y,w,h);
            if let Some(page)=s.reader{self.reader(d,panel,t,page);}
            else{
                if let Some(p)=self.work.doc.get(t.side){self.meter.panel(d,&self.work.doc,p,panel);}
                g.groups.push((t.side,global(d,panel)));
                self.sources(d,panel,t,true);
                if sheet{d.rect(MUTED,panel.center_x()-19.,panel.y+4.,38.,3.,1.5);}
            }
            d.c.restore();crop(d,first,b);
        }else if t.place==Place::Window&&!s.detached{
            let w=(b.width-20.).min(515.);let h=(b.height-24.).min(358.);
            let (x,y)=s.offset.unwrap_or((b.right()-w-14.,b.center_y()-h/2.));
            let x=x.clamp(b.x,b.right()-w);
            let y=y.clamp(b.y,b.bottom()-h);
            let area=Rect::new(x,y,w,h);
            s.floating.set(Some(global(d,area)));
            d.rect("#08080a77",x-5.,y-3.,w+10.,h+12.,15.);
            d.rect("#626570",x,y,w,h,12.);
            d.rect(RAIL,x+1.,y+1.,w-2.,h-2.,11.);
            let hot=hit(d,Act::Move,area);
            d.label("График  /  Отдельное окно",x+17.,y+19.,13,if hot{TEXT}else{MUTED});
            d.rect(LINE,x+1.,y+35.,w-2.,1.,0.);
            chart(d,t,Rect::new(x+15.,y+44.,w-30.,h-55.),self.clock,s.drag.is_some(),false);
        }
        if !s.detached{
            self.projection(d,t,b,false);
            // The real surfaces also accept drops, independent of the shortcut strip.
            let mut zones=vec![];
            for &(id,r) in &g.groups{
                if id==t.side{zones.push((Place::Side,r));}
                if id==t.chat{
                    let dock=(r.height*0.19).min(96.);
                    zones.push((Place::Text,Rect::new(r.x,r.y,r.width,r.height-dock)));
                    zones.push((Place::Dock,Rect::new(r.x,r.bottom()-dock,r.width,dock)));
                }
                if id==t.widget{zones.push((Place::Dock,r));}
            }
            if let Some((px,py))=s.drag{
                if s.region((px,py)).is_none(){
                    if let Some((_,r))=zones.iter().rev().find(|(_,r)|pointer::inside(*r,(px,py))){
                        let (x,y,w,h)=((r.x-d.x)/d.scale,(r.y-d.y)/d.scale,r.width/d.scale,r.height/d.scale);
                        d.path(SEA,&[(x+2.,y+2.),(x+w-2.,y+2.),(x+w-2.,y+h-2.),(x+2.,y+h-2.),(x+2.,y+2.)],2.);
                    }
                }
            }
            s.regions.borrow_mut().splice(0..0,zones);
        }
    }
    pub(in crate::boring) fn thread_child(&self,d:&mut Draw<'_>,w:f64,h:f64){
        let Some(t)=self.work.thread()else{return};
        if !t.blocks.is_empty(){
            self.block_detail(d,Rect::new(0.,0.,w,h),t,true);
            return
        }
        d.rect(RAIL,0.,0.,w,h,0.);
        chart(d,t,Rect::new(17.,15.,w-34.,(h-80.).max(160.)),self.clock,self.story.drag.is_some(),false);
        self.projection(d,t,Rect::new(0.,0.,w,h),true);
    }
    fn projection(&self,d:&mut Draw<'_>,t:&Thread,b:Rect,child:bool){
        let s=&self.story;
        let width=(b.width-16.).min(625.);
        let w=width/4.;
        let height=if child{43.}else{42.};
        let y=b.bottom()-height-10.;
        let places=[Place::Text,Place::Side,Place::Dock,Place::Window];
        let pads=places.map(|p|{
            let i=places.iter().position(|k|*k==p).unwrap();
            (p,Rect::new(b.center_x()-width/2.+w*i as f64+2.,y,w-4.,height))
        });
        *s.regions.borrow_mut()=pads.iter().map(|(p,r)|(*p,global(d,*r))).collect();
        if let Some((px,py))=s.drag{
            let u=(px-d.x)/d.scale;
            let v=(py-d.y)/d.scale;
            let width=(b.width-20.).min(386.);
            let height=(b.height-80.).clamp(50.,225.);
            let x=(u-width*0.40).clamp(b.x+7.,b.right()-width-7.);
            let y=(v-height-18.).clamp(b.y+5.,(y-height-9.).max(b.y+5.));
            d.rect("#07090c51",b.x,b.y,b.width,b.height,0.);
            d.rect("#00000050",x-5.,y-5.,width+10.,height+13.,16.);
            d.rect(SEA,x,y,width,height,11.);
            d.rect("#22272e",x+1.,y+1.,width-2.,height-2.,10.);
            chart(d,t,Rect::new(x+12.,y+5.,width-24.,height-13.),self.clock,true,true);
            d.dot(SEA,u,v,5.);
        }
        if s.drag.is_some()||child{
            d.rect("#0e1014",b.center_x()-width/2.-4.,y-5.,width+8.,height+10.,10.);
            for ((p,r),name) in pads.into_iter().zip(["В текст","Сбоку","В док","В окно"]){
                let on=s.target==Some(p);
                d.rect(if on{SEA}else if p==t.place{FIELD}else{"#383e49"},r.x,r.y,r.width,r.height,7.);
                d.mid(name,r.center_x(),r.center_y(),13,if on{BG}else if p==t.place{MUTED}else{TEXT});
                if child&&p!=Place::Window{hit(d,Act::Target(p),r);}
            }
        }
    }
}
