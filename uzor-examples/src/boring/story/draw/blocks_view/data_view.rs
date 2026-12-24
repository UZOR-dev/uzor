//! Frameless figures inside the text measure. No toolbar or tiles around a
//! figure. The overview, table, legend and selection are part of its content.
use super::*;
pub(super) mod study;
use super::super::super::data::{Command,Display,Span,State,tracks};

const COLORS:[&str;4]=["#407dde","#ed984c","#69c481","#df87b3"];
const BARS:[&str;4]=["#31589a","#ba7644","#519d6a","#ad698b"];
const RULE_LIGHT:&str="#454347";
const AQUA:&str="#61d3c3";

fn ms(n:u32)->String{
    if n<1000{return format!("{n} мс")}
    let ticks=(n as u64+5)/10;
    let s=format!("{}.{:02}",ticks/100,ticks%100);
    format!("{} с",s.trim_end_matches('0').trim_end_matches('.').replace('.',","))
}

pub(super) fn height(rt:&Runtime,b:&Block)->f64{
    match &b.content{
        Content::Trace{spans,..}=>{
            let count=rt.controls.get(&b.id).map_or(spans.len(),|c|rows(spans,&c.data).count());
            215.+28.*count as f64
        }
        Content::Series{rows,..}=>82.+rows.len() as f64*30.,
        _=>0.,
    }
}
fn rows<'a>(spans:&'a[Span],state:&'a State)->impl Iterator<Item=(usize,&'a Span)>{
    spans.iter().enumerate().filter(|(i,s)|*i==0||(!state.folded&&state.visible(s)))
}

pub(super) fn surface(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,titled:bool){
    if titled{
        hit(d,action(b.id,Op::Body),r);
        let detail=match &b.content{
            Content::Trace{..}=>rt.controls.get(&b.id).map(|c|{
                let [lo,hi]=c.data.window;
                format!("Интервал  {:.0}–{:.0} %",lo*100.,hi*100.)
            }),
            Content::Series{rows,columns,unit,..}=>Some(format!("{} × {}   ·   {}",rows.len(),columns.len(),unit)),
            _=>None,
        };
        if let Some(text)=detail{d.label(&text,r.x,r.y+15.,12,MINT);}
    }else{caption(d,rt,b,r,View::Inline);}
    match b.content{
        Content::Trace{..}=>trace(d,rt,b,r,View::Inline,true),
        Content::Series{..}=>series(d,rt,b,r,View::Inline),
        _=>{}
    }
}
pub(super) fn figure(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,view:View){
    let start=d.hits.len();
    d.c.save();
    d.c.clip_rect(r.x,r.y,r.width,r.height);
    caption(d,rt,b,r,view);
    if r.width>=140.&&r.height>66.{
        match &b.content{
            Content::Trace{..}=>trace(d,rt,b,r,view,false),
            Content::Series{..}=>series(d,rt,b,r,view),
            _=>{}
        }
    }
    d.c.restore();
    if view==View::Phantom{d.hits.truncate(start);}else{crop(d,start,r);}
}

fn alert(d:&mut Draw<'_>,x:f64,y:f64,color:&str){
    d.path(color,&[(x-7.,y+5.5),(x,y-6.5),(x+7.,y+5.5),(x-7.,y+5.5)],1.3);
    d.rect(color,x-0.7,y-2.5,1.4,4.,0.6);d.dot(color,x,y+3.3,0.8);
}
fn tools(d:&mut Draw<'_>,rt:&Runtime,id:u16,detail:bool,r:Rect,state:&State){
    let target=|cmd|Act::Data(id,detail,cmd);
    let focus=rt.search==Some((id,detail));
    let narrow=r.width<340.;
    let step=if narrow{29.}else{35.};
    let w=r.width-4.*step-8.;
    let y=r.center_y();
    if w>=55.{
        let clear=!state.query.is_empty();
        let hot=hit(d,target(Command::Search),Rect::new(r.x,r.y,w-if clear{26.}else{0.},r.height));
        d.rect(if focus{BLUE_LINK}else if hot{QUIET}else{RULE_LIGHT},r.x,r.y,w,r.height,8.);
        d.rect("#222122",r.x+1.,r.y+1.,w-2.,r.height-2.,7.);
        let txt=if clear{state.query.as_str()}else if focus{""}else if narrow{"Поиск"}else{"Найти событие"};
        let label=fit(d,txt,w-if clear{40.}else{19.},12);
        d.label(&label,r.x+10.,y,12,if clear{TEXT}else{QUIET});
        if focus{
            let end=r.x+11.+d.c.measure_text(&label);
            d.rect(BLUE_LINK,end,y-7.,1.,14.,0.);
        }
        if clear{
            let x=r.x+w-13.;
            let hover=hit(d,target(Command::Clear),Rect::new(r.x+w-26.,r.y,26.,r.height));
            for k in [-4.,4.]{d.path(if hover{TEXT}else{QUIET},&[(x-4.,y-k),(x+4.,y+k)],1.2);}
        }
    }
    for (i,cmd) in [Command::Alerts,Command::Out,Command::In,Command::Reset].into_iter().enumerate(){
        let x=r.right()-(3.5-i as f64)*step;
        tool(d,target(cmd),cmd,Rect::new(x-step/2.,r.y,step,r.height),state.alerts);
        if i==0{d.rect(RULE_LIGHT,x+step/2.,y-8.,1.,16.,0.);}
    }
}
fn tool(d:&mut Draw<'_>,a:Act,cmd:Command,r:Rect,alerts:bool){
        let (x,y)=(r.center_x(),r.center_y());
        let hot=hit(d,a,r);
        let color=if hot{TEXT}else{QUIET};
        if hot||cmd==Command::Alerts&&alerts{d.rect(if hot{"#353437"}else{"#4b3220"},x-13.,y-13.,26.,26.,6.);}
        match cmd{
            Command::Alerts=>alert(d,x,y,if hot{TEXT}else{COLORS[1]}),
            Command::In|Command::Out=>{
                d.rect(color,x-6.,y-0.8,12.,1.6,0.5);
                if cmd==Command::In{d.rect(color,x-0.8,y-6.,1.6,12.,0.5);}
            }
            _=>{
                d.path(color,&[(x-5.,y),(x+5.,y)],1.2);
                for k in [-1.,1.]{
                    d.rect(color,x+7.*k-0.6,y-5.,1.2,10.,0.);
                    d.path(color,&[(x+2.*k,y-3.),(x+5.*k,y),(x+2.*k,y+3.)],1.2);
                }
            }
        }
}

fn trace(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,view:View,custom:bool){
    let Content::Trace{subtitle,lanes,spans,..}=&b.content else{return};
    let Some(c)=rt.controls.get(&b.id)else{return};
    let st=&c.data;
    let [lo,hi]=st.window;
    let (x,y,w)=(r.x,r.y,r.width);
    let end=spans.iter().map(Span::end).max().unwrap_or(1);
    let stamp=|u:f64|ms((u*end as f64).round() as u32);
    let full=view==View::Full;
    let style=(!custom&&view==View::Inline&&layout::style(b).is_some()).then_some(c.layout.style);
    let embedded=style==Some(layout::Style::Embedded);
    let list=style==Some(layout::Style::Tabs)&&c.layout.list;
    let detail=matches!(view,View::Detail|View::Full);
    let target=|cmd|Act::Data(b.id,detail,cmd);
    // Budget all hit strips before drawing the table. A short dock first
    // sacrifices the subtitle and legend, then falls back to the overview.
    let child=custom||style==Some(layout::Style::Child);
    let row_count=rows(spans,st).count();
    let short=(view==View::Detail||child)&&r.height<215.+row_count as f64*20.;
    let micro=r.height<222.||view==View::Phantom||short&&r.height<142.+row_count as f64*16.;
    let narrow=w<460.;
    if !narrow&&view!=View::Phantom{
        d.end(&format!("{}  ·  {} событий",ms(end),spans.len()),r.right()-if view==View::Detail{41.}else{1.},y+15.,12,QUIET);
    }
    if !short{let sub=fit(d,subtitle,w,12);d.label(&sub,x,y+39.,12,QUIET);}
    let area=if short{Rect::new(x,y+34.,w,if micro{(r.height-65.).clamp(12.,69.)}else{34.})}
        else{Rect::new(x,y+54.,w,if micro{(r.height-88.).clamp(20.,69.)}else{68.})};
    let track=area.inset(2.);
    let tx=|u:f64|track.x+u*track.width;
    let (a,z)=(tx(lo),tx(hi));
    let hover=hit(d,target(Command::Range),area);
    d.rect(if hover{QUIET}else{RULE_LIGHT},area.x,area.y,area.width,area.height,5.);
    d.rect(PAPER,x+1.,area.y+1.,w-2.,area.height-2.,4.);
    let (indices,count)=tracks(spans);
    let step=track.height/count as f64;
    let gap=(step*0.18).min(2.);
    for (i,s) in spans.iter().enumerate(){
        let u=tx(s.start_ms as f64/end as f64);
        let u=u.min(track.right()-2.);
        let width=(s.duration_ms as f64/end as f64*track.width).max(2.).min(track.right()-u);
        let top=track.y+indices[i] as f64*step+gap/2.;
        let on=c.selected==Some(i);
        d.rect(if i==0||st.visible(s){COLORS[s.lane]}else{RULE_LIGHT},u,top,width,step-gap,(step/4.).min(2.));
        if on{d.rect(TEXT,u,top+(step-gap)*0.75,width,(step-gap)*0.25,0.);}
    }
    d.rect("#08080ba3",track.x,track.y,a-track.x,track.height,0.);
    d.rect("#08080ba3",z,track.y,track.right()-z,track.height,0.);
    for (p,cmd) in [(a,Command::Left),(z,Command::Right)]{
        let middle=(a+z)/2.;
        let (l,h)=if cmd==Command::Left{((p-8.).max(x),(p+8.).min(middle))}
            else{((p-8.).max(middle),(p+8.).min(r.right()))};
        let band=Rect::new(l,area.y,h-l,area.height);
        let hot=hit(d,target(cmd),band);
        if lo>0.||hi<1.{d.rect("#ffffffaa",p-0.5,area.y,1.,area.height,0.);}
        d.rect(if hot{MINT}else{TEXT},p-1.5,area.center_y()-8.,3.,16.,1.5);
    }
    if view==View::Inline{rt.tracks.borrow_mut().insert(b.id,global(d,track));}
    if full{rt.full_track.set(Some(global(d,track)));}
    else if detail{rt.detail_track.set(Some(global(d,track)));}
    let v=area.bottom()+13.;
    if micro{
        let note=if let Some(span)=c.selected.and_then(|i|spans.get(i)).filter(|_|short){
            format!("{}  ·  {}",span.name,ms(span.duration_ms))
        }else{format!("{} — {}",stamp(lo),stamp(hi))};
        let text=fit(d,&note,w,12);
        d.label(&text,x,v,12,MINT);
        return
    }
    let mut px=x;
    let per=w/lanes.len() as f64;
    for (i,lane) in lanes.iter().enumerate().filter(|_|!short){
        d.rect(COLORS[i],px,v-4.,8.,8.,1.5);
        let name=fit(d,lane,per-17.,11);
        d.label(&name,px+13.,v,11,QUIET);
        px+=(d.c.measure_text(&name)+29.).min(per);
    }
    if full||embedded{
        d.rect(RULE,x,y+149.,w,1.,0.);
        tools(d,rt,b.id,detail,Rect::new(x,y+158.,w,30.),st);
    }
    let base=if full||embedded{261.}else if short{142.}else{215.};
    if r.height<base{return}
    let count=row_count;
    let row_h=((r.height-base)/count as f64).clamp(16.,if full||child{36.}else{28.});
    let compact=w<390.&&row_h>=24.;
    let name_w=(w*0.35).min(251.);
    let x0=if compact{x+9.}else{x+name_w};
    let x1=r.right()-if compact{9.}else if narrow{57.}else{81.};
    let top=y+base-64.;
    let body=top+32.;
    let bottom=body+count as f64*row_h;
    let ticks=if w<230.{1}else if compact||w<595.{2}else{4};
    if w<235.&&!compact{return}
    d.rect(RULE_LIGHT,x,top,w,bottom-top+1.,10.);
    d.rect(PAPER,x+1.,top+1.,w-2.,bottom-top-1.,9.);
    if list{
        study::event_list(d,b,spans,c,Rect::new(x,top,w,bottom-top),row_h);
        return
    }
    if !compact{
        title(d,"Событие",x+if narrow{9.}else{26.},top+16.,name_w-10.,12);
        d.end("Итого",r.right()-10.,top+16.,11,TEXT);
    }
    for j in 0..=ticks{
        let u=j as f64/ticks as f64;
        let px=x0+(x1-x0)*u;
        d.rect(RULE,px,top+1.,1.,if compact{31.}else{bottom-top-1.},0.);
        let t=stamp(lo+(hi-lo)*u);
        if j==0{d.label(&t,px+5.,top+16.,11,TEXT);}
        else if j==ticks{d.end(&t,px-5.,top+16.,11,TEXT);}
        else{d.mid(&t,px,top+16.,11,TEXT);}
    }
    let mut hover_span=None;
    let mut selected=None;
    for (k,(i,s)) in rows(spans,st).enumerate(){
        let line=body+row_h*k as f64;
        let cy=line+row_h/2.-if compact{3.}else{0.};
        let cmd=if i==0&&full{Command::Fold}else{Command::Row(i)};
        let hot=hit(d,target(cmd),Rect::new(x,line,w,row_h));
        let on=c.selected==Some(i);
        if hot{hover_span=Some(s);}
        if on{selected=Some(s);}
        if hot||on||k%2==1{
            d.rect(if on{"#304150"}else if hot{"#302f32"}else{"#ffffff05"},x+1.,line,w-2.,row_h,0.);
        }
        d.rect("#ffffff0f",x+1.,line,w-2.,1.,0.);
        let branch=x+if narrow{11.}else{21.};
        if i==0&&full{
            if st.folded{d.path(QUIET,&[(branch-2.,cy-4.),(branch+2.,cy),(branch-2.,cy+4.)],1.6);}
            else{d.path(QUIET,&[(branch-4.,cy-2.),(branch,cy+2.),(branch+4.,cy-2.)],1.6);}
        }else if i==0{
            d.dot(COLORS[s.lane],branch,cy,3.);
        }else{
            d.rect(RULE,branch,line,1.,if k+1==count{row_h/2.}else{row_h},0.);
            d.rect(RULE,branch,cy,if narrow{6.}else{12.},1.,0.);
        }
        let name_x=branch+if i==0{11.}else if narrow{10.}else{18.};
        let edge=if compact{r.right()-60.}else{x0};
        let available=edge-name_x-if s.alert{24.}else{7.};
        let label=fit(d,&s.name,available,if narrow{11}else{12});
        d.label(&label,name_x,cy,if narrow{11}else{12},if on{MINT}else{TEXT});
        if s.alert{alert(d,edge-13.,cy,COLORS[1]);}
        let pos=|n:u32|x0+1.+((n as f64/end as f64-lo)/(hi-lo)).clamp(0.,1.)*(x1-x0-1.);
        let left=pos(s.start_ms);
        let right=pos(s.end());
        let bar_h=if compact{4.}else{(row_h-6.).min(14.)};
        let bar_y=if compact{line+row_h-6.}else{cy-bar_h/2.};
        if compact{d.rect(RULE,x0+1.,bar_y,x1-x0-1.,bar_h,1.);}
        if right>left{
            let px=left.min(x1-2.);
            d.rect(if hot||on{COLORS[s.lane]}else{BARS[s.lane]},px,bar_y,(right-px).max(2.),bar_h,bar_h.min(5.)/2.);
        }
        let total=fit(d,&ms(s.duration_ms),if compact{51.}else{r.right()-x1-9.},11);
        d.end(&total,r.right()-7.,cy,11,TEXT);
    }
    let footer=bottom+19.;
    if style==Some(layout::Style::Context)&&selected.is_some(){
        study::context(d,b,c,Rect::new(x,footer-14.,w,30.));
        return
    }
    let info=if let Some(s)=selected.or(hover_span){
        format!("{}   ·   {} — {}",s.name,ms(s.start_ms),ms(s.end()))
    }else if count==1&&!st.folded&&spans.len()>1{
        "Совпадений нет".into()
    }else{format!("Показано {} из {}",count,spans.len())};
    let text=fit(d,&info,if narrow{w}else{w-213.},11);
    d.label(&text,x,footer,11,if selected.is_some(){MINT}else{QUIET});
    if !narrow{
        let note=if st.window==[0.,1.]{"Выдели интервал на диаграмме".to_string()}
            else{format!("{} — {}   ·   сдвиг мышью",stamp(lo),stamp(hi))};
        d.end(&note,r.right(),footer,11,QUIET);
    }
    // The second view has room to explain what the brush includes. Sum the
    // intersections per category, including overlaps between parallel events.
    if (view==View::Detail||child)&&r.bottom()>footer+82.+lanes.len() as f64*28.{
        let start=(lo*end as f64).round() as u32;
        let finish=(hi*end as f64).round() as u32;
        d.rect(RULE,x,footer+23.,w,1.,0.);
        title(d,"Внутри интервала",x,footer+47.,w,14);
        let range=fit(d,&format!("{} — {}  ·  {}",ms(start),ms(finish),ms(finish-start)),w,12);
        d.label(&range,x,footer+70.,12,QUIET);
        for (i,lane) in lanes.iter().enumerate(){
            let mut duration=0u64;
            let mut n=0;
            for (index,s) in spans.iter().enumerate(){
                if s.lane!=i||index!=0&&!st.visible(s){continue}
                let part=finish.min(s.end()).saturating_sub(start.max(s.start_ms));
                duration+=part as u64;
                n+=usize::from(part>0);
            }
            let y=footer+96.+28.*i as f64;
            d.dot(COLORS[i],x+4.,y,3.8);
            let l=fit(d,&format!("{lane}  ·  {n}"),w-95.,12);
            d.label(&l,x+16.,y,12,TEXT);
            let total=if duration<=u32::MAX as u64{ms(duration as u32)}else{format!("{} с",duration/1000)};
            let t=fit(d,&total,76.,12);
            d.end(&t,r.right(),y,12,QUIET);
        }
    }
}

fn series(d:&mut Draw<'_>,rt:&Runtime,b:&Block,r:Rect,view:View){
    let Content::Series{display,unit,rows,columns,..}=&b.content else{return};
    let Some(c)=rt.controls.get(&b.id)else{return};
    let bars=*display==Display::Bars;
    let (x,w)=(r.x,r.width);
    let name_w=(w*0.25).min(105.);
    let left=x+name_w;
    let cell_w=(w-name_w)/columns.len() as f64;
    let top=r.y+55.;
    let row_h=((r.height-82.)/rows.len() as f64).clamp(7.,match view{View::Full=>66.,View::Detail=>44.,_=>30.});
    let max=columns.iter().flat_map(|s|&s.values).max().copied().unwrap_or(1).max(1) as f64;
    let mut focus=None;
    let mut selected=None;
    let colors=["#7699d8",AQUA];
    for (j,col) in columns.iter().enumerate(){
        let y=top-13.;
        if bars{
            let col_w=w/columns.len() as f64;
            let u=x+j as f64*col_w;
            d.rect(colors[j],u,y-3.,8.,6.,1.);
            let s=fit(d,&col.name,col_w-18.,11);
            d.label(&s,u+13.,y,11,QUIET);
        }else{
            let s=fit(d,&col.name,cell_w-3.,11);
            d.mid(&s,left+(j as f64+0.5)*cell_w,y,11,QUIET);
        }
    }
    let bottom=top+row_h*rows.len() as f64;
    for (i,name) in rows.iter().enumerate(){
        let y=top+i as f64*row_h;
        let mid=y+row_h/2.;
        if row_h>=13.{
            let s=fit(d,name,name_w-6.,12);
            d.label(&s,x,mid,12,TEXT);
        }
        let act=|n|Act::Data(b.id,matches!(view,View::Detail|View::Full),Command::Cell(n));
        let max=if c.data.by_row{columns.iter().map(|s|s.values[i]).max().unwrap_or(1).max(1) as f64}else{max};
        let hot=bars&&hit(d,act(i),Rect::new(x,y,w,row_h));
        if bars&&hot{focus=Some(i);}
        if bars&&c.selected==Some(i){selected=Some(i);}
        let mut px=left;
        for (j,col) in columns.iter().enumerate(){
            let val=col.values[i];
            let u=val as f64/max;
            if bars{
                let band=(row_h-3.)/columns.len() as f64;
                let v=mid+(j as f64-(columns.len()-1) as f64/2.)*band;
                let bar_h=(band-2.).clamp(1.,if view==View::Full{15.}else{7.});
                let width=(w-name_w-if c.data.hide_numbers{2.}else{42.}).max(1.)*u;
                let active=hot||selected==Some(i);
                d.rect(if active{[LINK,MINT][j]}else{colors[j]},left,v-bar_h/2.,width,bar_h,1.);
                if row_h>=25.&&!c.data.hide_numbers{
                    let s=fit(d,&val.to_string(),39.,10);
                    d.label(&s,left+width+4.,v,10,if active{TEXT}else{QUIET});
                }
            }else{
                let k=i*columns.len()+j;
                let on=c.selected==Some(k);
                let hover=hit(d,act(k),Rect::new(px,y,cell_w,row_h));
                if hover{focus=Some(k);}
                if on{selected=Some(k);}
                let level=(u*6.).round() as usize;
                if on||hover{d.rect(if on{TEXT}else{QUIET},px,y,cell_w-1.,row_h-1.,4.);}
                let color=["#24272f","#263549","#2e4760","#335e76","#367c88","#439fa3","#67d7c2"][level];
                d.rect(color,px+1.,y+1.,cell_w-3.,row_h-3.,3.);
                if !c.data.hide_numbers&&row_h>=17.&&cell_w>24.&&val<1000{
                    d.mid(&val.to_string(),px+(cell_w-1.)/2.,mid,11,if level>=5{"#0e2424"}else{TEXT});
                }
                px+=cell_w;
            }
        }
        if bars&&(hot||selected==Some(i)){
            d.rect(AQUA,x,mid+9.,(name_w-12.).min(45.),1.,0.);
        }
    }
    let at=selected.or(focus);
    let info=match at{
        Some(k) if bars=>{
            let values=columns.iter().map(|s|s.values[k].to_string()).collect::<Vec<_>>().join(" → ");
            let diff=if columns.len()==2{format!("   ({:+} {})",columns[1].values[k] as i64-columns[0].values[k] as i64,unit)}else{String::new()};
            format!("{}   ·   {} {}{}",rows[k],values,unit,diff)
        }
        Some(k)=>{
            let (i,j)=(k/columns.len(),k%columns.len());
            format!("{}   ·   {}   ·   {} {}",rows[i],columns[j].name,columns[j].values[i],unit)
        }
        None if c.data.by_row=>"Своя шкала для каждой строки".into(),
        None if bars=>format!("Значения в {unit}"),
        None=>format!("Шкала от 0 до {} {}",max,unit),
    };
    let s=fit(d,&info,w,12);
    d.label(&s,x,bottom+15.,12,if at.is_some(){MINT}else{QUIET});
}
