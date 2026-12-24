//! A player is one flow element. The response height determines the y position
//! of the two summary fields and the following paragraph on every frame.
use super::*;

const WHITE:&str="#f5f5f5";
const QUIET:&str="#989798";
const AZURE:&str="#80aaff";
const AMBER:&str="#ffaf7c";

fn arrow(d:&mut Draw<'_>,a:Act,cx:f64,y:f64,enabled:bool){
    let hot=enabled&&hit(d,a,Rect::new(cx-16.,y-17.,32.,34.));
    d.dot(if enabled{"#373636"}else{"#232223"},cx,y,14.);
    d.dot(if hot{"#454445"}else{"#201f20"},cx,y,13.);
    let sign=if a==Act::Next{1.}else{-1.};
    let c=if enabled{WHITE}else{"#6c6b6c"};
    d.path(c,&[(cx-4.*sign,y),(cx+4.*sign,y)],1.);
    d.path(c,&[(cx+sign,y-3.),(cx+4.*sign,y),(cx+sign,y+3.)],1.);
}

fn code(d:&mut Draw<'_>,text:&str,x:f64,y:f64,w:f64,color:&str){
    d.c.set_font("13px monospace");
    d.c.set_text_align(uzor::render::TextAlign::Left);
    d.c.set_text_baseline(uzor::render::TextBaseline::Middle);
    d.c.set_fill_color(color);
    let text=uzor::ui::css_box::ellipsize(d.c,text,w.max(1.));
    d.c.fill_text(&text,x,y);
}

impl Boring{
    pub(super) fn playback_view(&self,d:&mut Draw<'_>,b:Rect,t:&Thread,record:&feed::Feed){
        if b.width<212.||b.height<136.{return}
        let phone=b.width<610.;
        let w=(b.width-if phone{32.}else{56.}).min(676.);
        let x=b.center_x()-w/2.+if phone{0.}else{2.};
        let top=b.y-self.story.scroll;
        let s=&self.story;
        let player=&s.player;
        let index=player.index(record);
        let count=record.events.len();
        let event=&record.events[index];
        let last=index+1==count;
        let tone=if event.accent{AMBER}else{AZURE};
        let start=d.hits.len();
        d.rect("#191819",b.x,b.y,b.width,b.height,0.);
        d.c.save();d.c.clip_rect(b.x,b.y,b.width,b.height);
        title(d,&t.heading,x,top+8.,w,16);
        let notes=["**Ввод** — читаем исходную запись и проверяем порядок задач.",
            "**Очередь** — собираем задания и отслеживаем, какие из них уже обработаны. Все промежуточные события остаются в ленте.",
            "**Выдача** — передаём готовые страницы следующему обработчику и следим за изменениями в каждой записи."];
        let mut y=top+24.;
        for (i,note) in notes.iter().enumerate(){
            d.dot(WHITE,x+8.,y+9.,2.2);
            let bottom=rich(d,note,5,x+28.,y,w-28.);
            y=bottom.max(y+if phone||i==0{23.}else{46.});
        }
        title(d,"Живой эксперимент",x,y+24.,w,16);
        let detail=fit(d,&t.intro,w,14);
        d.label(&detail,x,y+50.,14,WHITE);
        y+=89.;
        let before=self.meter.scope.replace("player");
        title(d,&t.title,x,y,w-47.,16);
        let sub=fit(d,&t.source,w-45.,12);
        d.label(&sub,x,y+24.,12,QUIET);
        let menu=x+w-20.;
        if hit(d,Act::Info,Rect::new(menu-17.,y-10.,34.,34.)){
            d.dot("#302f30",menu,y+7.,15.);
        }
        for i in -1..=1{d.dot(QUIET,menu+i as f64*5.,y+7.,1.1);}
        if player.info{
            let r=Rect::new(x,y+42.,w,37.);
            d.rect("#282729",r.x,r.y,r.width,r.height,9.);
            d.label(&format!("{} шагов  ·  {} мс на шаг",count,record.interval_ms),x+12.,y+60.,13,WHITE);
            if self.browsing.is_none()&&w>282.{
                let hot=d.hit(A::Work(W::Gallery),x+w-90.,y+45.,84.,32.);
                d.end("Образцы",x+w-12.,y+60.,13,if hot{WHITE}else{LINK});
            }
            y+=46.;
        }
        let (label,bw)=if player.running(){("Пауза",50.)}else if last{("Сначала",64.)}else{("Пуск",50.)};
        let cy=y+61.;
        let px=x+38.;
        let next=px+bw+24.;
        arrow(d,Act::Previous,x+14.,cy,index>0);
        let hot=hit(d,Act::Playback,Rect::new(px,cy-16.,bw,32.));
        d.rect(if hot{"#d7d6d7"}else{"#ffffff"},px,cy-14.,bw,28.,14.);
        d.mid(label,px+bw/2.,cy,12,"#141414");
        arrow(d,Act::Next,next,cy,!last);
        let status=if w<248.{format!("{}/{}",index+1,count)}else{format!("Шаг {} из {}",index+1,count)};
        d.label(&status,next+24.,cy-3.,13,WHITE);
        let ry=y+101.;
        let bar=Rect::new(x+10.,ry-16.,w-20.,32.);
        player.track.set(Some(global(d,bar)));
        let hot=hit(d,Act::Timeline,Rect::new(x,ry-17.,w,34.));
        d.rect("#302f30",x,ry-1.,w,2.,1.);
        let cx=bar.x+bar.width*index as f64/(count-1) as f64;
        player.knob.set(Some([d.x+cx*d.scale,d.y+ry*d.scale]));
        if hot{d.dot("#ffffff22",cx,ry,14.);}
        d.dot("#ffffff",cx,ry,10.);
        let phase=fit(d,&event.phase,w*0.52,13);
        d.label(&phase,x,y+138.,13,tone);
        let len=d.c.measure_text(&phase);
        let prefix=if index==0{"Начало".to_string()}else{format!("Команда {index}")};
        let rev=fit(d,&format!("{prefix} · ревизия {}",event.revision),w-len-12.,12);
        d.label(&rev,x+len+10.,y+138.,12,QUIET);
        let area=Rect::new(x,y+160.,w,116.+20.5*(event.reply.len()-1) as f64);
        player.response.set(Some(global(d,area)));
        d.rect("#242424",x,area.y,w,area.height,15.);
        d.label("Команда",x+12.,area.y+24.,12,QUIET);
        code(d,&event.request,x+12.,area.y+45.,w-24.,WHITE);
        d.label("Ответ",x+12.,area.y+72.,12,QUIET);
        for (i,line) in event.reply.iter().enumerate(){
            code(d,line,x+12.,area.y+93.+20.5*i as f64,w-24.,tone);
        }
        let col=(w-14.)/2.;
        for (i,(k,v)) in event.fields.iter().enumerate(){
            let u=x+i as f64*(col+14.);
            let label=fit(d,k,col,12);
            d.label(&label,u,area.bottom()+22.,12,QUIET);
            title(d,v,u,area.bottom()+44.,col,13);
        }
        self.meter.scope.set(before);
        let message=rich(d,&format!("**{} шагов в записи.** {}",count,t.details),6,x,area.bottom()+71.,w);
        let link=if self.browsing.is_none()&&self.mount.is_none(){128.}else{0.};
        let bottom=paragraph(d,"Запись работает локально.",x,message+15.,w-link,WHITE);
        if link>0.{
            let hot=d.hit(A::Work(W::Gallery),x+w-link,message+9.,link,32.);
            d.end("К образцам",x+w,message+25.,13,if hot{WHITE}else{QUIET});
        }
        self.message_tail(d,b,t,b,start,x,bottom+9.,w,0.);
        if s.max.get()>s.scroll+2.{
            let u=b.center_x();let v=b.bottom()-23.;
            let hot=hit(d,Act::Down,Rect::new(u-17.,v-17.,34.,34.));
            d.dot("#383838",u,v,16.);d.dot(if hot{"#3c3b3b"}else{"#191819"},u,v,15.);
            d.path(WHITE,&[(u,v-7.),(u,v+6.)],1.3);
            d.path(WHITE,&[(u-5.,v+1.),(u,v+6.),(u+5.,v+1.)],1.3);
        }
    }
}
