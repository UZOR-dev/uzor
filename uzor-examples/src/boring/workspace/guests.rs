//! Sample content for exercising layout independently from the linked jobs fixture.
use super::*;
use super::super::workshop::{NODES,PERIODS,ROOMS,SHEETS};

const THREADS:[(&str,&str);6]=[
    ("Покажем два варианта?","Да, оставим место для заметок."),
    ("Собрал наблюдения.","Сверим с планшетом."),
    ("Кто уже здесь?","Я на связи."),
    ("Какой кадр поставить первым?","Где видны обе панели."),
    ("Вкладки оставляем?","Проверим на телефоне."),
    ("Идея на завтра","Попробовать меню снизу."),
];
impl Boring{
    pub(super) fn guest(&self,d:&mut Draw<'_>,p:&Panel,r:Rect){
        let s=&self.work;
        let id=p.id;
        let live=&s.live[&id];
        let index=s.route(id);
        let (x,y,w,h)=(r.x,r.y,r.width,r.height);
        let (cx,cy)=(r.center_x(),r.center_y());
        if p.kind==12{self.transfers(d,p,r);return;}
        if p.kind==8&&s.doc.style[0]==3&&!s.edit{self.side_chat(d,p,r);return;}
        match p.kind{
            11=>{
                d.rect("#f5f6fa",x,y,w,h,0.);
                d.label("Каналы",x+15.,y+23.,18,INK);
                let step=((h-46.)/6.).min(60.);
                if step<17.{return;}
                for (j,t) in ROOMS.iter().enumerate(){
                    let v=y+45.+step*j as f64;
                    let hot=d.hit(A::Work(W::Room(id,j)),x+5.,v,w-10.,step-1.);
                    if index==j||hot{d.rect(if index==j{"#dfe5ff"}else{"#e9edf4"},x+5.,v,w-10.,step-1.,9.);}
                    let m=v+step/2.;
                    if step>=31.{
                        d.dot(HUES[j],x+25.,m,14.);
                        d.mid(&t[..t.chars().next().unwrap().len_utf8()],x+25.,m,14,PAPER);
                    }
                    let u=x+if step>=31.{48.}else{13.};
                    let span=r.right()-u-13.;
                    d.label(&short(t,span,14.),u,m-if step>=46.{10.}else{0.},14,INK);
                    if step>=46.{
                        let last=s.doc.panels.iter().find(|q|q.source==Some(id)&&q.kind==8)
                            .and_then(|q|s.live[&q.id].messages.iter().rev().find(|m|m.0==j));
                        let msg=last.map_or(THREADS[j].1,|m|m.1.as_str());
                        d.label(&short(msg,span,12.),u,m+10.,12,DIM);
                    }
                }
            }
            8=>{
                d.rect(PAPER,x,y,w,h,0.);
                d.label(ROOMS[index],x+15.,y+21.,16,INK);
                if w>242.{d.end("локальный чат",r.right()-16.,y+21.,12,DIM);}
                d.rect(LINE,x,y+41.,w,1.,0.);
                if h<98.{return;}
                let input=r.bottom()-51.;
                let draft=s.typing.as_ref().filter(|(a,_)|*a==W::Compose(id)).map(|(_,t)|format!("{t}│"))
                    .unwrap_or_else(||live.draft.clone());
                let hot=d.hit(A::Work(W::Compose(id)),x+10.,input,w-66.,40.);
                d.rect(if hot{"#e6e9fa"}else{SOFT},x+10.,input,w-66.,40.,18.);
                let value=if draft.is_empty(){"Сообщение"}else{&draft};
                d.label(&short(value,w-86.,14.),x+21.,input+20.,14,if draft.is_empty(){DIM}else{INK});
                btn(d,W::Post(id),Rect::new(r.right()-49.,input,39.,40.),"↑",BLUE,PAPER);
                let mut bottom=input-10.;
                let bubbles=live.messages.iter().rev().filter(|q|q.0==index).map(|q|(true,q.1.as_str()))
                    .chain([(true,THREADS[index].1),(false,THREADS[index].0)]);
                for (mine,msg) in bubbles{
                    let width=(w*0.83).min(375.).min(msg.chars().count() as f64*8.6+29.);
                    let u=if mine{r.right()-width-12.}else{x+12.};
                    let chars:Vec<_>=msg.chars().collect();
                    let capacity=((width-23.)/8.5).max(1.) as usize;
                    let mut lines=Vec::new();
                    let mut tail=chars.as_slice();
                    while !tail.is_empty(){
                        let end=if tail.len()<=capacity{tail.len()}else{
                            tail[..capacity].iter().rposition(|ch|ch.is_whitespace()).map_or(capacity,|n|n+1)
                        };
                        lines.push(&tail[..end]);
                        tail=&tail[end..];
                    }
                    let bh=lines.len() as f64*19.+16.;
                    if bottom-bh<y+45.{break;}
                    d.rect(if mine{"#5047ce"}else{"#eef0f6"},u,bottom-bh,width,bh,13.);
                    for (j,line) in lines.into_iter().enumerate(){
                        d.label(&line.iter().collect::<String>(),u+11.,bottom-bh+17.+j as f64*19.,14,if mine{PAPER}else{INK});
                    }
                    bottom-=bh+8.;
                }
            }
            9=>{
                let inline=s.thread().is_some_and(|t|t.embeds(id));
                if !inline{d.rect("#121925",x,y,w,h,0.);}
                d.label(&short(&p.name,w-133.,14.),x+12.,y+20.,14,"#dbe6f8");
                for (j,period) in PERIODS.iter().enumerate(){
                    if inline{
                        let u=r.right()-116.+38.*j as f64;
                        let hot=d.hit(A::Work(W::Period(id,j)),u,y+4.,35.,31.);
                        d.mid(period,u+17.,y+20.,13,if hot||index==j{MINT}else{"#a7a5ab"});
                        if index==j{d.rect(MINT,u+6.,y+34.,22.,1.,0.);}
                        continue
                    }
                    btn(d,W::Period(id,j),Rect::new(r.right()-119.+38.*j as f64,y+5.,35.,29.),period,
                        if index==j{"#315fff"}else{"#222c3e"},PAPER);
                }
                if h<104.{return;}
                let span=w-58.;
                let height=h-72.;
                for i in 0..=4{
                    let v=y+43.+height*0.25*i as f64;
                    d.rect("#2b3545",x,v,span,1.,0.);
                    d.end(&format!("{:.1}",124.-6.*i as f64),r.right()-8.,v,12,"#8a9ab2");
                }
                let n=((span/7.) as usize).clamp(12,104);
                let step=span/n as f64;
                let value=|j:usize|{
                    let t=j as f64/n as f64;
                    let p=index as f64*1.1+(p.name.bytes().fold(0u32,|a,n|a.wrapping_add(n as u32))%13) as f64*0.49;
                    0.63-t*0.27+(t*9.+p).sin()*0.16+(t*23.+p*1.7).cos()*0.092+(t*83.+p).sin()*0.04
                };
                let active=live.inspect.unwrap_or(n-1).min(n-1);
                for i in 0..n{
                    let u=x+i as f64*step;
                    let hot=d.hit(A::Work(W::Inspect(id,i)),u,y+39.,step,h-63.);
                    let a=y+43.+value(i)*height;
                    let b=y+43.+value(i+1)*height;
                    let color=if b<=a{"#34c8ac"}else{"#ff707c"};
                    let wick=2.+((i*37)%9) as f64;
                    let mid=u+step/2.;
                    if i%10==0{d.rect("#2b3545",mid,y+42.,1.,height,0.);}
                    if hot||i==active&&live.inspect.is_some(){
                        d.rect("#d4e5ff55",mid,y+40.,1.,height+4.,0.);
                        d.rect("#d4e5ff55",x,b,span,1.,0.);
                    }
                    d.rect(color,mid-0.5,a.min(b)-wick,1.,(a-b).abs()+1.6*wick,0.);
                    d.rect(color,u+step*0.15,a.min(b),step*0.7,(a-b).abs().max(1.5),0.);
                    let vol=height*(0.03+((i*13)%17) as f64*0.006);
                    d.rect(if b<=a{"#1d5352"}else{"#652f44"},u+1.,y+43.+height-vol,step-1.,vol,0.);
                }
                d.label(&format!("№ {}    {:.2}",active+1,124.-value(active+1)*24.),x+12.,r.bottom()-14.,13,MINT);
                if w>244.{d.end("учебный ряд",r.right()-13.,r.bottom()-14.,12,"#93a2b9");}
            }
            _=>{
                d.rect("#08353e",x,y,w,h,0.);
                for i in 0..26{
                    let path:Vec<_>=(0..51).map(|j|{
                        let t=j as f64/50.;
                        (x+w*t,y+h*(i as f64/23.+(t*7.+i as f64*0.16).sin()*0.094+(t*13.+i as f64*0.27).cos()*0.047))
                    }).collect();
                    d.path("#175058",&path,1.4);
                }
                if h<105.{return;}
                let cell=((w-14.)/4.).min(124.);
                let bar=if s.phone.get(){r.bottom()-47.}else{y+9.};
                for (i,t) in SHEETS.iter().enumerate(){
                    btn(d,W::MapTab(id,i),Rect::new(cx-2.*cell+cell*i as f64,bar,cell-4.,38.),t,
                        if live.sheet==i{MINT}else{"#104b55"},if live.sheet==i{INK}else{PAPER});
                }
                if h<192.{return;}
                let mid=cy+if s.phone.get(){-22.}else{22.};
                let width=(w-22.).min(324.);
                let u=cx-width/2.;
                match live.sheet{
                    0=>{
                        let radius=((h-130.)*0.35).min(81.).min(w*0.27);
                        let v=mid-19.;
                        for (f,c) in [(1.48,"#43f9d211"),(1.23,"#43f9d222"),(1.,"#acf8db")]{
                            d.dot(c,cx,v,radius*f);
                        }
                        let hot=d.hit(A::Work(W::Power(id)),cx-radius,v-radius,radius*2.,radius*2.);
                        let note=if live.enabled{"Отключить"}else{"Включить"};
                        d.dot(if hot{"#0e5251"}else{"#063039"},cx,v,radius-4.);
                        d.mid(if radius>42.{note}else{"●"},cx,v,15,MINT);
                        d.mid(&format!("{}  ·  {}",NODES[index],if live.enabled{"в сети"}else{"ожидание"}),cx,v+radius+26.,16,PAPER);
                        if h>380.{d.mid("Локальная симуляция",cx,v+radius+54.,13,"#95c3c0");}
                    }
                    1=>{
                        let step=((h-64.)/4.).min(51.);
                        for (i,name) in NODES.iter().enumerate(){
                            let v=mid-2.*step+step*i as f64;
                            btn(d,W::Node(id,i),Rect::new(u,v,width,step-4.),&format!("{name}    {} мс",18+13*i),
                                if index==i{MINT}else{"#115862"},if index==i{INK}else{PAPER});
                        }
                    }
                    _=>{
                        d.rect("#0d5058",u,mid-57.,width,114.,15.);
                        d.mid(if live.sheet==2{"Последнее состояние"}else{"Профиль маршрута"},cx,mid-29.,14,MINT);
                        d.mid(NODES[index],cx,mid,18,PAPER);
                        d.mid(if live.enabled{"Соединение активно"}else{"Отключено"},cx,mid+28.,14,PAPER);
                    }
                }
            }
        }
    }
}
