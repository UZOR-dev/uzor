//! Local activity log. A host may supply an inspector target in the footer.
use super::*;
use uzor::render::{TextAlign,TextBaseline};
const MINT:&str="#8ef8da";
const WHITE:&str="#ffffff";
impl Boring{
    pub(crate) fn terminal(&self,d:&mut Draw<'_>,w:f64,h:f64,y:f64,title:&str,inspect:Option<A>){
        let slim=w<490.;
        d.rect("#0d111a",0.,y,w,h-y,0.);
        d.rect("#1c2330",0.,y,w,47.,0.);
        d.label(if slim{">_  Uzor"}else{">_  Uzor   /   dev console"},14.,y+23.,16,MINT);
        for (n,(a,label)) in [(A::Pause,if self.paused{"Пуск"}else{"Пауза"}),(A::Wipe,"Сброс"),(A::Console,"×")].into_iter().enumerate(){
            let x=w-177.+n as f64*59.;
            if d.hit(a,x,y+5.,54.,36.){d.rect("#394458",x,y+5.,54.,36.,6.);}
            d.mid(label,x+27.,y+23.,14,WHITE);
        }
        let space=(w-14.).min(504.)/4.;
        for (i,t) in ["Все","Экран","Задача","Система"].iter().enumerate(){
            let x=7.+i as f64*space;
            if d.hit(A::Channel(i),x,y+53.,space-3.,32.)||i==self.channel{
                d.rect("#2e4056",x,y+53.,space-3.,32.,6.);
            }
            d.mid(t,x+space/2.,y+69.,13,if i==self.channel{MINT}else{"#b4c3db"});
        }
        let last=h-51.;
        let count=((last-y-95.)/23.).max(0.) as usize;
        let items:Vec<_>=self.events.iter().rev().filter(|e|self.channel==0||self.channel==e.channel).take(count).collect();
        for (i,e) in items.iter().rev().enumerate(){
            let v=y+106.+i as f64*23.;
            let offset=if slim{9.}else{119.};
            if !slim{mono(d,&format!("{:02}:{:02}.{:03}",e.at/60000%60,e.at/1000%60,e.at%1000),12.,v,"#8494af");}
            mono(d,&format!("r{:<4}",e.rev),offset,v,"#93a4c7");
            let tag=["","os","ui","sys"][e.channel];
            mono(d,tag,offset+48.,v,["",MINT,"#b49aff","#ffbd77"][e.channel]);
            mono(d,&e.id,offset+86.,v,WHITE);
            if w>545.{mono(d,&e.value,offset+305.,v,MINT);}
        }
        if items.is_empty()&&count>0{mono(d,"waiting for events...",12.,y+105.,"#8d9eba");}
        d.rect("#171f2d",0.,last,w,51.,0.);
        mono(d,&format!("{}  r{}  {}/600",title,self.revision,self.events.len()),10.,last+25.,MINT);
        if w>635.{mono(d,&format!("{}x{}",w.round(),h.round()),260.,last+25.,"#8e9fbb");}
        if let Some(action)=inspect{
            let x=w-123.;
            let hot=d.hit(action,x,last+7.,114.,36.);
            d.rect(if hot{"#7664c4"}else{"#6049b8"},x,last+7.,114.,36.,6.);
            d.mid("Инспектор",x+57.,last+25.,14,WHITE);
        }
    }
}
fn mono(d:&mut Draw<'_>,text:&str,x:f64,y:f64,color:&str){
    d.c.set_font("13px monospace");
    d.c.set_text_align(TextAlign::Left);
    d.c.set_text_baseline(TextBaseline::Middle);
    d.c.set_fill_color(color);
    d.c.fill_text(text,x,y);
}
