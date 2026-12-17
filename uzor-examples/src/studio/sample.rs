//! An addressable sample editor and a four-voice kit. All hit targets use
//! the shared Studio routing even when only the sampler is mounted on stage.
use super::*;
use super::super::{bank,arrange::{Tool,Lane}};
use super::timeline::control;

pub(super) fn kit(d:&mut Canvas<'_>,s:&Studio){
    let count=model::list(&s.score["bank"]).len();
    d.rect(CARD,0.,0.,522.,248.,10.);
    title(d,"SAMPLER",18.,25.,GOLD);
    d.end(&format!("{count} WAV   /   4 VOICES"),501.,25.,13,DIM);
    for (i,voice) in TRACKS.iter().enumerate(){
        let y=48.+47.*i as f64;
        let color=INKS[i];
        let current=s.deck.voice==i;
        let over=d.hit(Action::Deck(Op::Voice(i)),17.,y,117.,39.);
        d.rect(if current{color}else if over{EDGE}else{FIELD},17.,y,117.,39.,5.);
        d.path(if current{BASE}else{color},&[(29.,y+13.),(39.,y+19.5),(29.,y+26.)],0.);
        d.label(&voice.to_uppercase(),51.,y+20.,14,if current{BASE}else{color});
        if count>0{
            let hot=d.hit(Action::Kit(i),146.,y,357.,39.);
            d.rect(if hot{"#3b465b"}else{FIELD},146.,y,357.,39.,5.);
            d.rect(color,154.,y+10.,3.,19.,1.);
            d.label(&clip(&bank::label(&s.score,i),30),173.,y+20.,15,TEXT);
            d.end("NEXT   ›",490.,y+20.,13,if hot{TEXT}else{DIM});
        }else{
            d.label("Synth",168.,y+20.,15,DIM);
        }
    }
}

fn waveform(d:&mut Canvas<'_>,s:&Studio,k:usize,r:Rect){
    let [a,b]=s.edit.window(s);
    let at=|n:u32|r.x+(n as f64-a as f64)*r.width/(b-a) as f64;
    let col=INKS[k];
    d.rect(BASE,r.x,r.y,r.width,r.height,4.);
    let hot=d.hit(Action::Range(Tool::Wave(k)),r.x,r.y,r.width,r.height);
    let center=r.center_y();
    for i in 0..=8{
        let n=a+(b-a)*i/8;
        let x=at(n);
        d.rect(if hot{EDGE}else{CARD},x,r.y,1.,r.height,0.);
        if i<8{d.label(&format!("{n}"),x+4.,r.y+15.,12,DIM);}
    }
    for i in -1..=1{
        d.rect(if i==0{"#465366"}else{CARD},r.x,center+54.*i as f64,r.width,1.,0.);
    }
    let columns=r.width as usize;
    let samples=s.mix.detail(&s.score,&s.time,k,a,b,columns);
    let dy=|v:f32|center-(v as f64*95.).clamp(-101.,101.);
    if samples.len()<=200{
        let mut line=vec![];
        for (i,p) in samples.iter().enumerate(){
            let x=(at(a+i as u32)+at(a+i as u32+1))/2.;
            let y=dy((p[0]+p[1])*0.5);
            line.push((x,y));
            d.rect(EDGE,x-0.8,dy(p[1]),1.6,(dy(p[0])-dy(p[1])).max(1.),0.);
            d.dot(col,x,y,if samples.len()<=64{3.8}else{2.});
        }
        d.path(col,&line,1.8);
    }else{
        let dx=r.width/samples.len() as f64;
        for (i,p) in samples.iter().enumerate(){
            let y=dy(p[1].max(0.));
            d.rect(col,r.x+i as f64*dx,y,dx.max(1.),(dy(p[0].min(0.))-y).max(1.),0.);
        }
    }
    for [first,end,_] in super::super::arrange::sample_segments(&s.score,k,&s.time){
        for n in [first,end]{
            if n>a&&n<b{d.rect(GOLD,at(n)-1.,r.y+29.,2.,r.height-37.,0.);}
        }
    }
    if let Some(p)=s.edit.drag.map(|g|g.preview).or(s.edit.pick).filter(|p|p.lane.includes(Lane::Audio(k))){
        let [first,end]=p.samples(s.time.hop());
        let x=at(first.max(a));
        let w=at(end.min(b))-x;
        if w>0.{
            d.c.save();d.c.set_global_alpha(0.22);d.rect(JADE,x,r.y,w,r.height,0.);d.c.restore();
            d.rect(JADE,x,r.y,w,2.,0.);
            d.rect(JADE,x,r.bottom()-2.,w,2.,0.);
            for n in [first,end]{
                if n<a||n>b{continue;}
                let edge=at(n);
                d.rect(JADE,edge-1.,r.y,2.,r.height,0.);
                d.rect(JADE,edge-3.,center-15.,6.,30.,2.);
            }
        }
    }
    let x=at(s.sample() as u32);
    d.rect(RED,x-1.,r.y,2.,r.height,0.);
    d.path(RED,&[(x-5.,r.y),(x+5.,r.y),(x,r.y+8.)],0.);
}

pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    use Tool::*;
    let k=s.deck.channel;
    let [a,b]=s.edit.window(s);
    let current=s.sample();
    d.rect(CARD,0.,0.,1404.,460.,10.);
    title(d,"SAMPLE EDITOR",21.,29.,INKS[k]);
    d.label("48 kHz   /   STEREO",191.,29.,13,DIM);
    for (i,name) in CHANNELS.iter().enumerate(){
        key(d,Op::Region(i),&name.to_uppercase(),386.+111.*i as f64,13.,103.,32.,INKS[i],i==k);
    }
    key(d,Op::Mute(k),"M",951.,13.,42.,32.,RED,s.score["mute"][CHANNELS[k]]==true);
    key(d,Op::Solo(k),"S",1000.,13.,42.,32.,GOLD,s.score["solo"]==CHANNELS[k]);
    control(d,s,Prev,"‹",1086.,13.,48.,32.,TEXT);
    control(d,s,Zoom,&format!("{} samples",b-a),1143.,13.,182.,32.,JADE);
    control(d,s,Next,"›",1334.,13.,48.,32.,TEXT);
    waveform(d,s,k,Rect::new(22.,59.,1360.,246.));
    d.label("CURSOR",22.,337.,13,DIM);
    d.label(&format!("{current}"),106.,337.,22,TEXT);
    for (i,(tool,label)) in [(Left,"−1"),(Right,"+1"),(One,"Select 1"),(End,"End")].into_iter().enumerate(){
        control(d,s,tool,label,259.+86.*i as f64,322.,79.,30.,TEXT);
    }
    let pick=s.edit.drag.map(|g|g.preview).or(s.edit.pick);
    if let Some(p)=pick{
        let [first,end]=p.samples(s.time.hop());
        let lane=p.lane.name().to_uppercase();
        let text=if end-first==1{format!("{lane}     {first}    /    1 sample")}
            else{format!("{lane}     {} – {}    /    {} samples",first,end-1,end-first)};
        d.end(&text,1380.,337.,17,JADE);
    }else{
        d.end("Drag to select   /   Z zooms   /   Arrows step one sample",1381.,337.,15,DIM);
    }
    for (i,(tool,text)) in [(InLess,"In −1"),(InMore,"In +1"),(OutLess,"Out −1"),(OutMore,"Out +1"),
        (Cut,"Cut"),(Copy,"Copy"),(Paste,"Paste"),(Move,"Move"),(Repeat,"Repeat"),(Loop,"Loop"),(Clear,"Clear")].into_iter().enumerate(){
        control(d,s,tool,text,22.+124.2*i as f64,366.,117.,34.,if i<4{DIM}else{JADE});
    }
    control(d,s,Ripple,if s.edit.ripple{"Ripple"}else{"Overwrite"},22.,413.,117.,32.,JADE);
    control(d,s,Undo,"Undo",146.,413.,105.,32.,TEXT);
    control(d,s,Redo,"Redo",258.,413.,105.,32.,TEXT);
    control(d,s,Delete,"Delete",370.,413.,116.,32.,RED);
    if s.can_save(){control(d,s,Sample,"Sample WAV",493.,413.,148.,32.,GOLD);}
    let mode=if s.edit.ripple{"Insert shifts later material. Cut closes the gap."}else{"Paste replaces material. Cut leaves silence."};
    d.end(mode,1381.,430.,15,DIM);
    mount(d,s,shot,Rect::new(0.,472.,522.,248.),19);
    mount(d,s,shot,Rect::new(535.,472.,869.,248.),5);
}
