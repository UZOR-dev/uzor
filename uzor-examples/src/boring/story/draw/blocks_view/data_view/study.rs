//! Alternate furniture around the same hit-tested figure. Draws in message
//! coordinates, with only the internal child and chooser in the overlay pass.
use super::*;
use super::super::super::super::blocks::Control;
use layout::{Action,Style,ALL};
use Style::*;

fn act(b:&Block,cmd:Action)->Act{Act::Layout(b.id,cmd)}
fn arrow(d:&mut Draw<'_>,a:Act,r:Rect,dir:f64){
    let hot=hit(d,a,r);
    if hot{d.rect(RULE,r.x,r.y,r.width,r.height,7.);}
    let (x,y)=(r.center_x(),r.center_y());
    d.path(if hot{TEXT}else{QUIET},&[(x-2.*dir,y-5.),(x+3.*dir,y),(x-2.*dir,y+5.)],1.6);
}

pub(in super::super) fn header_height(width:f64,rt:&Runtime,b:&Block)->f64{
    if width<750.&&rt.controls[&b.id].layout.style==Shared{92.}else{52.}
}
pub(in super::super) fn header(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,heading:&str){
    let c=&rt.controls[&b.id];
    let style=c.layout.style;
    let h=header_height(r.width,rt,b);
    let mid=r.center_x();
    let w=(r.width-12.).min(323.);
    let x=(mid-w/2.).round();
    let y=r.y+8.;
    let nav=Rect::new(x+35.,y,w-70.,35.);
    arrow(d,act(b,Action::Prev),Rect::new(x,y,34.,35.),-1.);
    arrow(d,act(b,Action::Next),Rect::new(x+w-34.,y,34.,35.),1.);
    let hot=hit(d,act(b,Action::Menu),nav);
    if hot||rt.layout_menu.is_some(){d.rect("#2e2e31",nav.x,y,nav.width,35.,8.);}
    let cy=y+17.5;
    d.label(&format!("{:02}",style.index()+1),nav.x+9.,cy,12,MINT);
    d.label(&format!("/ {}",ALL.len()),nav.x+28.,cy,11,QUIET);
    let name=fit(d,style.name(),nav.width-96.,13);
    d.label(&name,nav.x+67.,cy,13,TEXT);
    let ex=nav.right()-15.;
    d.path(QUIET,&[(ex-4.,cy-2.),(ex,cy+2.),(ex+4.,cy-2.)],1.3);
    if x-r.x>143.{title(d,heading,r.x+20.,cy,x-r.x-35.,14);}
    if style==Shared{
        let bar=if h>52.{Rect::new(r.x+14.,r.y+51.,r.width-28.,30.)}
            else{Rect::new(x+w+8.,cy-15.,r.right()-x-w-23.,30.)};
        tools(d,rt,b.id,false,bar,&c.data);
    }else if x-r.x>122.{
        key(d,action(0,Op::Panel),Rect::new(r.right()-112.,y,99.,35.),"Материалы",rt.drawer||rt.summary);
    }
    d.rect(RULE,r.x,r.y+h-1.,r.width,1.,0.);
}

pub(in super::super) fn menu(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,first:usize){
    let c=&rt.controls[&b.id];
    d.hits.truncate(first);
    hit(d,act(b,Action::Dismiss),r);
    d.rect("#0000006e",r.x,r.y,r.width,r.height,0.);
    let cols=if r.width>=550.||r.height<357.{2}else{1};
    let n=ALL.len()/cols;
    let w=(r.width-18.).min(264.*cols as f64);
    let x=(r.center_x()-w/2.).round();
    let y=r.y+if r.height>395.{47.}else{6.};
    let row=((r.bottom()-y-22.)/n as f64).min(42.);
    let h=row*n as f64+14.;
    d.rect("#0000004a",x-3.,y+4.,w+6.,h+4.,13.);
    d.rect("#525155",x,y,w,h,12.);
    d.rect("#232225",x+1.,y+1.,w-2.,h-2.,11.);
    let len=(w-14.)/cols as f64;
    for (i,s) in ALL.into_iter().enumerate(){
        let a=Rect::new(x+7.+(i/n) as f64*len,y+7.+(i%n) as f64*row,len,row);
        let hot=hit(d,act(b,Action::Pick(s)),a);
        let on=c.layout.style==s;
        if hot||on{d.rect(if on{"#21413d"}else{"#353438"},a.x,a.y,a.width,a.height,7.);}
        let cy=a.center_y();
        let col=if on{MINT}else{QUIET};
        d.label(&format!("{:02}",i+1),a.x+11.,cy,11,col);
        let label=fit(d,s.name(),len-83.,13);
        d.label(&label,a.x+40.,cy,13,if on{MINT}else{TEXT});
        // Miniature silhouettes distinguish the local, shared and detached bars.
        let l=a.right()-37.;
        if len>182.{
            if matches!(s,Island|Child|Stacked){d.rect("#ffffff19",l-3.,cy-11.,29.,22.,if s==Island{5.}else{1.});}
            if matches!(s,Chip|Fused|Stacked|Tabs|Child){d.rect(MINT,l,cy-8.,11.,4.,if matches!(s,Chip|Fused){2.}else{0.});}
            for k in 0..3{
                d.rect(col,l,cy-1.+k as f64*4.,[22.,15.,20.][k],1.5,0.5);
            }
            if s==Rail{d.rect(MINT,l-5.,cy-3.,2.,13.,1.);}
            else if s==Wrap{d.rect(MINT,l+13.,cy-8.,9.,8.,1.);}
            else if s==Digest{d.rect(MINT,l,cy-7.,22.,3.,1.);}
            else if !matches!(s,Bare|Chip|Tabs){
                let dy=match s{Bottom=>10.,Embedded=>2.,Context=>6.,Shared=>-12.,_=>-6.};
                for k in 0..3{d.dot(MINT,l+15.+k as f64*4.,cy+dy,1.1);}
            }
        }
    }
}

fn chip(d:&mut Draw<'_>,b:&Block,r:Rect,round:bool,collapsed:bool){
    let x=r.x;
    let y=r.center_y();
    let grip=hit(d,act(b,Action::ChipGrip),Rect::new(x,r.y,r.width-30.,r.height));
    let hot=hit(d,act(b,Action::Collapse),Rect::new(r.right()-30.,r.y,30.,r.height))||grip;
    let fill=if hot{"#3e5a56"}else if round{"#233c38"}else{"#303033"};
    d.rect(fill,x,r.y,r.width,r.height,if round{r.height/2.}else{3.});
    if !round{d.rect(MINT,x,r.bottom()-2.,r.width,2.,0.);}
    icon(d,"trace",x+12.,y,MINT);
    let txt=fit(d,"События",r.width-58.,12);
    d.label(&txt,x+33.,y,12,TEXT);
    let p=r.right()-15.;
    if collapsed{d.path(MINT,&[(p-2.,y-4.),(p+2.,y),(p-2.,y+4.)],1.5);}
    else{d.path(MINT,&[(p-4.,y-2.),(p,y+2.),(p+4.,y-2.)],1.5);}
}

fn tabs(d:&mut Draw<'_>,b:&Block,x:f64,y:f64,w:f64,list:bool){
    d.rect(RULE,x,y+34.,w,1.,0.);
    let size=(w/2.).min(118.);
    for (i,(cmd,name)) in [(Action::Timeline,"По времени"),(Action::List,"События")].into_iter().enumerate(){
        let r=Rect::new(x+size*i as f64,y,size,35.);
        let hot=hit(d,act(b,cmd),r);
        let on=(i==1)==list;
        if hot{d.rect(RULE,r.x,r.y,size,34.,3.);}
        d.mid(name,r.center_x(),r.center_y(),13,if on||hot{TEXT}else{QUIET});
        if on{d.rect(MINT,r.x+6.,r.bottom()-2.,size-12.,2.,0.);}
    }
}

// One target per event. Each mini bar keeps its own full-height hit strip.
fn digest(d:&mut Draw<'_>,b:&Block,c:&Control,x:f64,y:f64,w:f64)->f64{
    let Content::Trace{spans,..}=&b.content else{return 0.};
    let small=w<520.;
    let left=if small{x}else{x+255.};
    let top=y+if small{54.}else{3.};
    let line=if spans.len()>8{10.}else{14.};
    let height=(top-y+rows(spans,&c.data).count() as f64*line+3.).max(55.);
    hit(d,action(b.id,Op::Body),Rect::new(x,y,w,height));
    let half=if small{y+25.}else{y+height/2.};
    let width=if small{w}else{239.};
    hit(d,action(b.id,Op::Lift),Rect::new(x,half-23.,width,46.));
    title(d,b.content.title(),x,half-11.,width-9.,14);
    let end=spans.iter().map(Span::end).max().unwrap_or(1) as f64;
    let [lo,hi]=c.data.window;
    let pos=|n:u32|left+((n as f64/end-lo)/(hi-lo)).clamp(0.,1.)*(x+w-left-1.);
    let mut show=c.selected;
    for (k,(i,s)) in rows(spans,&c.data).enumerate(){
        let cy=top+(k as f64+0.5)*line;
        let hot=hit(d,Act::Data(b.id,false,Command::Row(i)),Rect::new(left,cy-line/2.,x+w-left,line));
        if hot{show=Some(i);}
        let on=c.selected==Some(i)||hot;
        let (a,z)=(pos(s.start_ms),pos(s.end()));
        d.rect(RULE,left,cy-1.,x+w-left,2.,1.);
        let h=if on{line-3.}else{line-6.};
        if z>a{d.rect(if on{COLORS[s.lane]}else{BARS[s.lane]},a.min(x+w-2.),cy-h/2.,(z-a).max(2.),h,1.8);}
    }
    let note=if let Some(span)=show.and_then(|i|spans.get(i)){
        format!("{}  ·  {}",span.name,ms(span.duration_ms))
    }else{format!("{} событий  ·  {}",spans.len(),ms(end as u32))};
    let label=fit(d,&note,width-6.,12);
    d.label(&label,x,half+12.,12,if show.is_some(){MINT}else{QUIET});
    height
}

pub(in super::super) fn inline(d:&mut Draw<'_>,rt:&Runtime,b:&Block,x:f64,y:f64,w:f64,base:f64)->f64{
    let c=&rt.controls[&b.id];
    let s=&c.layout;
    if s.style==Digest{return digest(d,b,c,x,y,w)}
    if s.style==Child{
        d.rect(RULE,x,y,w,1.,0.);
        icon(d,"trace",x,y+21.,MINT);
        title(d,b.content.title(),x+24.,y+21.,w-142.,13);
        key(d,act(b,Action::Inline),Rect::new(x+w-112.,y+5.,112.,32.),"В текст",false);
        d.rect(RULE,x,y+41.,w,1.,0.);
        return 42.
    }
    let mut body=Rect::new(x,y,w,base);
    let mut below=0.;
    let mut pad=0.;
    match s.style{
        Chip|Fused|Stacked=>{
            let fused=s.style==Fused;
            let stacked=s.style==Stacked;
            let separate=stacked||fused&&w<340.;
            if stacked{d.rect(RULE_LIGHT,x,y+31.,w,1.,0.);}
            chip(d,b,Rect::new(x,y,w.min(119.),32.),!stacked,s.collapsed);
            if s.collapsed{
                let info=if let Content::Trace{spans,..}=&b.content{
                    let span=c.selected.and_then(|i|spans.get(i)).unwrap_or(&spans[0]);
                    format!("{}  ·  {}",span.name,ms(span.duration_ms))
                }else{String::new()};
                let summary=fit(d,&info,w-136.,12);
                d.label(&summary,x+133.,y+16.,12,QUIET);
                return 32.
            }
            if fused||stacked{
                let bar=if separate{Rect::new(x,y+43.,w,30.)}else{Rect::new(x+135.,y+1.,w-135.,30.)};
                tools(d,rt,b.id,false,bar,&c.data);
            }
            body.y+=if separate{80.}else{38.};
            if stacked{d.rect(RULE_LIGHT,x,body.bottom()+2.,w,1.,0.);below=6.;}
        }
        Embedded=>body.height+=46.,
        Bottom=>{
            d.rect(RULE,x,body.bottom()+5.,w,1.,0.);
            tools(d,rt,b.id,false,Rect::new(x,body.bottom()+15.,w,30.),&c.data);
            below=46.;
        }
        Rail=>{
            d.rect(RULE_LIGHT,x+38.,y,1.,base,0.);
            for (i,cmd) in [Command::In,Command::Out,Command::Reset,Command::Alerts].into_iter().enumerate(){
                let bar=Rect::new(x,y+36.*i as f64+if i==3{14.}else{0.},32.,34.);
                tool(d,Act::Data(b.id,false,cmd),cmd,bar,c.data.alerts);
            }
            d.rect(RULE,x+4.,y+114.,24.,1.,0.);
            body.x+=51.;body.width-=51.;
        }
        Tabs=>{tabs(d,b,x,y,w,s.list);body.y+=43.;}
        Island=>{
            pad=if w>400.{18.}else{12.};
            body.x+=pad;body.width-=2.*pad;body.y+=pad+42.;
            d.rect("#29292c",x,y,w,base+42.+2.*pad,15.);
            tools(d,rt,b.id,false,Rect::new(body.x,y+pad,body.width,30.),&c.data);
        }
        _=>{}
    }
    figure(d,rt,b,body,View::Inline);
    body.bottom()+below+pad-y
}

pub(super) fn context(d:&mut Draw<'_>,b:&Block,c:&Control,r:Rect){
    let Content::Trace{spans,..}=&b.content else{return};
    let Some(s)=c.selected.and_then(|i|spans.get(i))else{return};
    let short=r.width<380.;
    let len=if short{99.}else{146.};
    let label=fit(d,&format!("{}  ·  {}",s.name,ms(s.duration_ms)),r.width-len-55.,12);
    d.label(&label,r.x,r.center_y(),12,MINT);
    let focus=Rect::new(r.right()-len-41.,r.y,len,28.);
    let hot=hit(d,act(b,Action::Focus),focus);
    d.rect(if hot{"#35534e"}else{"#213c37"},focus.x,focus.y,len,28.,7.);
    d.mid(if short{"Увеличить"}else{"Интервал события"},focus.center_x(),focus.center_y(),12,MINT);
    tool(d,Act::Data(b.id,false,Command::Reset),Command::Reset,Rect::new(r.right()-35.,r.y,34.,28.),false);
}

pub(super) fn event_list(d:&mut Draw<'_>,b:&Block,spans:&[Span],c:&Control,r:Rect,h:f64){
    let compact=r.width<450.;
    let (a,t)=(r.right()-if compact{75.}else{161.},r.right()-13.);
    title(d,"Событие",r.x+14.,r.y+16.,r.width/3.,12);
    d.end("Начало",a,r.y+16.,11,QUIET);
    if !compact{d.end("Конец",a+55.,r.y+16.,11,QUIET);}
    d.end(if compact{"Длина"}else{"Длительность"},t,r.y+16.,11,QUIET);
    for (k,(i,s)) in rows(spans,&c.data).enumerate(){
        let line=r.y+32.+k as f64*h;
        let y=line+h/2.;
        let on=c.selected==Some(i);
        let hot=hit(d,Act::Data(b.id,false,Command::Row(i)),Rect::new(r.x,line,r.width,h));
        d.rect(if on{"#304150"}else if hot{"#302f32"}else{RULE},r.x+1.,line,r.width-2.,if on||hot{h}else{1.},0.);
        d.dot(COLORS[s.lane],r.x+17.,y,3.8);
        let name=fit(d,&s.name,a-92.-r.x,12);
        d.label(&name,r.x+31.,y,12,TEXT);
        d.end(&ms(s.start_ms),a,y,11,QUIET);
        if !compact{d.end(&ms(s.end()),a+55.,y,11,QUIET);}
        d.end(&ms(s.duration_ms),t,y,11,TEXT);
    }
    let footer=fit(d,&format!("{} из {} событий",rows(spans,&c.data).count(),spans.len()),r.width,11);
    d.label(&footer,r.x,r.bottom()+19.,11,QUIET);
}

pub(in super::super) fn child(d:&mut Draw<'_>,rt:&Runtime,b:&Block){
    let c=&rt.controls[&b.id];
    let s=&c.layout;
    if s.style!=Child{return}
    let Some(view)=rt.view.get() else{return};
    let scale=d.scale;
    let room=Rect::new((view.x-d.x)/scale+5.,(view.y-d.y)/scale+4.,view.width/scale-10.,view.height/scale-8.);
    if room.width<194.||room.height<46.{return}
    let wide=s.maximized&&!s.collapsed;
    let w=if wide{room.width}else if s.collapsed{room.width.min(323.)}else{room.width.min(624.)};
    let h=if wide{room.height}else if s.collapsed{40.}else{room.height.min(96.+height(rt,b))};
    let (x,y)=s.position.filter(|_|!wide).map(|(x,y)|((x-d.x)/scale,(y-d.y)/scale))
        .unwrap_or((room.center_x()-w/2.+room.width*0.055,room.y+88.));
    let x=x.clamp(room.x,(room.right()-w).max(room.x));
    let y=y.clamp(room.y,(room.bottom()-h).max(room.y));
    let win=Rect::new(x,y,w,h);
    s.rect.set(Some(global(d,win)));
    for (k,col) in [(12.,"#00000012"),(7.,"#00000024"),(3.,"#00000040")]{
        d.rect(col,x-k,y-k+5.,w+2.*k,h+2.*k,10.+k);
    }
    d.rect("#5b5b61",x,y,w,h,10.);
    d.rect(PAPER,x+1.,y+1.,w-2.,h-2.,9.);
    hit(d,act(b,Action::Surface),win);
    d.rect("#27272b",x+1.,y+1.,w-2.,38.,9.);
    if !s.collapsed{d.rect("#27272b",x+1.,y+21.,w-2.,18.,0.);}
    let bar=Rect::new(x+2.,y+1.,w-109.,38.);
    if !wide{hit(d,act(b,Action::Move),bar);}
    let chip=bar.width.min(117.);
    d.rect("#38383e",x+7.,y+7.,chip-6.,32.,4.);
    d.rect(MINT,x+7.,y+37.,chip-6.,2.,0.);
    icon(d,"trace",x+16.,y+22.,MINT);
    let tag=fit(d,"События",chip-45.,12);
    d.label(&tag,x+39.,y+22.,12,TEXT);
    if bar.width>195.{d.label("Внутри чата",x+134.,y+21.,11,QUIET);}
    for (i,cmd) in [Action::Collapse,Action::Maximize,Action::Close].into_iter().enumerate(){
        let r=Rect::new(win.right()-107.+i as f64*34.,y+3.,34.,34.);
        let hot=hit(d,act(b,cmd),r);
        if hot{d.rect(if cmd==Action::Close{"#99413e"}else{"#45454b"},r.x,r.y,34.,34.,6.);}
        let (u,v)=(r.center_x(),r.center_y());
        let col=if hot{TEXT}else{QUIET};
        match cmd{
            Action::Collapse if s.collapsed=>d.path(col,&[(u-5.,v+2.),(u,v-3.),(u+5.,v+2.)],1.3),
            Action::Collapse=>d.rect(col,u-5.,v+3.,10.,1.4,0.),
            Action::Maximize=>{
                if wide{d.path(col,&[(u-3.,v-5.),(u-3.,v-7.),(u+6.,v-7.),(u+6.,v+2.),(u+4.,v+2.)],1.1);}
                d.path(col,&[(u-5.,v-4.),(u+4.,v-4.),(u+4.,v+5.),(u-5.,v+5.),(u-5.,v-4.)],1.2);
            }
            _=>for k in [-5.,5.]{d.path(col,&[(u-5.,v+k),(u+5.,v-k)],1.2);}
        }
    }
    if s.collapsed||h<84.{return}
    tools(d,rt,b.id,false,Rect::new(x+13.,y+48.,w-26.,29.),&c.data);
    d.rect(RULE,x+1.,y+85.,w-2.,1.,0.);
    if h>160.{
        let body=Rect::new(x+14.,y+90.,w-28.,h-96.);
        figure(d,rt,b,body,View::Inline);
    }
}
