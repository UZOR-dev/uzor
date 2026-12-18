//! The scene lens is independent of audio transport. It transforms picking
//! through the same coordinates as the rendered shot.
use super::*;
use super::super::stagecraft;

pub(super) fn view(d:&mut Canvas<'_>,s:&Studio,shot:&Shot,id:usize){
    let p=stagecraft::params(s);
    // Forge moves the 3D camera itself. Flat stages use a cropped rostrum.
    if id==54{cinder::cards::draw(d,s,shot);return;}
    if id==50{cinder::draw(d,s,shot);return;}
    let z=1.+1.2*p[0];
    let (left,top)=(-1440.*(z-1.)*p[1],-810.*(z-1.)*p[2]);
    let (x,y,k)=(d.x,d.y,d.scale);
    let at=d.hits.len();
    d.c.save();
    d.c.begin_path();d.c.rect(0.,0.,1440.,810.);d.c.clip();
    d.c.translate(left,top);d.c.scale(z,z);
    d.x+=left*k;d.y+=top*k;d.scale*=z;
    match id{
        47=>blue::draw(d,s,shot),48=>dust::draw(d,s,shot),
        49=>spring::draw(d,s,shot),51=>nod::draw(d,s,shot),52=>glass::draw(d,s,shot),
        _=>{}
    }
    d.c.restore();
    d.x=x;d.y=y;d.scale=k;
    let mut i=at;
    while i<d.hits.len(){
        let r=d.hits[i].1;
        let (a,b)=(r.x.max(x),r.y.max(y));
        let (w,h)=(r.right().min(x+k*1440.)-a,r.bottom().min(y+k*810.)-b);
        if w>0.5&&h>0.5{d.hits[i].1=Rect::new(a,b,w,h);i+=1;}else{d.hits.remove(i);}
    }
}

pub(super) fn panel(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    let p=stagecraft::params(s);
    let source=stagecraft::venue(s);
    d.rect("#0e1418",0.,0.,1440.,810.,0.);
    d.label("Camera",35.,49.,34,TEXT);
    d.label(&format!("F {:04}    /    {}    •    {} BPM",s.frame,s.time.frames,s.score["bpm"]),235.,49.,17,DIM);
    for (i,(a,name)) in [(46,"Director"),(11,"Timeline"),(42,"Pads"),(43,"Keys")].into_iter().enumerate(){
        key(d,Op::Focus(a),name,724.+i as f64*113.,26.,105.,45.,JADE,false);
    }
    button(d,Action::Play,if s.playing{"Pause"}else{"Play"},1185.,26.,216.,45.,RED,true);
    d.rect("#21292d",1009.,100.,391.,641.,9.);
    mount(d,s,shot,Rect::new(33.,100.,960.,540.),source);
    if s.strip.is_some(){
        let (x,y,k)=(d.x,d.y,d.scale);
        d.c.save();
        d.c.translate(33.,100.);d.c.scale(2./3.,2./3.);
        d.x+=33.*k;d.y+=100.*k;d.scale*=2./3.;
        stagecraft::overlay(d,s);
        d.c.restore();
        d.x=x;d.y=y;d.scale=k;
    }
    let src=s.deck.name(source).rsplit('/').next().unwrap();
    d.label(&src.to_uppercase(),36.,671.,20,JADE);
    d.end("PROGRAMME",993.,671.,15,DIM);
    let bar=Rect::new(35.,700.,956.,54.);
    d.rect("#232d32",bar.x,bar.y,bar.width,bar.height,7.);
    d.hit(Action::Seek,bar.x,bar.y,bar.width,bar.height);
    for i in 0..=s.time.beats.min(128){
        let x=bar.x+bar.width*i as f64/s.time.beats.max(1) as f64;
        d.rect("#536770",x,704.,1.,if i%4==0{33.}else{13.},0.);
    }
    let at=|frame:u32|35.+956.*frame as f64/(s.time.frames-1).max(1) as f64;
    for key in model::list(&s.score["sceneRig"]["keys"]){
        let f=key["frame"].as_u64().unwrap() as u32;
        if f<s.time.frames{d.dot(JADE,at(f),737.,6.);}
    }
    d.rect(RED,at(s.frame)-1.,698.,3.,59.,0.);
    d.label("LENS",1035.,135.,15,JADE);
    let labels=["Zoom","Truck","Crane","Gravity","Bounce","Texture","Loop speed","Loop phase"];
    let mut row=0;
    for i in 0..8{
        if (3..6).contains(&i)&&!matches!(source,50|52|54|56)||i>=6&&s.strip.is_none(){continue;}
        let y=176.+row as f64*65.;
        row+=1;
        let hot=d.hit(Action::Deck(Op::Scene(i)),1032.,y-28.,344.,57.);
        d.label(labels[i],1035.,y,17,TEXT);
        let x=1202.+p[i]*118.;
        d.rect("#0d171b",1202.,y-3.,118.,6.,2.);
        d.rect(JADE,1202.,y-3.,x-1202.,6.,2.);
        d.dot(if hot{RED}else{JADE},x,y,9.);
        d.end(&format!("{:.0}",100.*p[i]),1378.,y,16,DIM);
    }
    let on=stagecraft::marked(s);
    key(d,Op::Mark,if on{"Remove key"}else{"Add key"},1033.,672.,346.,49.,JADE,on);
    d.label("Q   /   CAMERA",1035.,772.,13,DIM);
    if s.strip.is_some(){d.label("Drag the sticker in Stage",36.,779.,15,DIM);}
}
