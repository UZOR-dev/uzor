//! Live programme, stage and direct feeds share a single score. The monitor
//! mounts a bounded Studio viewport. Its controls remain in the hit tree.
use super::{Action,Canvas,Op,Rect,Shot,Studio,mount};
use super::super::{air,ride,model,avatar};
#[path="echo.rs"] mod echo;

const BLACK:&str="#100f20";
const BASE:&str="#19172e";
const PANEL:&str="#292845";
const TEXT:&str="#f4f1ff";
const GREY:&str="#b9bbda";
const Y:&str="#f9ed52";
const CORAL:&str="#ff536e";
const MINT:&str="#66f7cb";
const LILAC:&str="#ab9aff";
const COLORS:[&str;8]=[MINT,"#99f6df",Y,"#ffab5e",CORAL,"#ff92ab",LILAC,"#9fcbff"];
const KEYS:[&str;8]=["F#3","A3","B3","C#4","E4","F#4","A4","C#5"];

fn scope(d:&mut Canvas<'_>,s:&Studio,x:f64,y:f64,w:f64,h:f64,col:&str){
    let signal=s.mix.scope(s.frame,s.time.hop());
    let points=signal.iter().enumerate().map(|(i,a)|(x+w*i as f64/(signal.len()-1) as f64,
        y+h*(*a as f64).clamp(-1.,1.))).collect::<Vec<_>>();
    d.path(col,&points,2.);
}
fn stripes(d:&mut Canvas<'_>,x:f64,y:f64,n:usize,col:&str){
    for j in 0..n{
        let a=x+j as f64*11.;
        d.path(col,&[(a,y+14.),(a+7.,y),(a+13.,y),(a+6.,y+14.)],0.);
    }
}
fn viewport(d:&mut Canvas<'_>,x:f64,y:f64,w:f64,h:f64){
    d.c.save();d.c.begin_path();d.c.rect(x,y,w,h);d.c.clip();
}
#[path="performance_desk.rs"] mod booth;
pub(super) use booth::performance;
#[path="face_desk.rs"] mod camera;
use camera::{badge,actors,page};
pub(super) use camera::{scene,tracking,pair};

fn set(d:&mut Canvas<'_>,s:&Studio,x:f64,y:f64,w:f64,h:f64,zoom:f64,look:f64,chat:f64,win:f64){
    stage_actor(d,s,x,y,w,h,zoom,look,chat,win,avatar::pose(s).actor);
}
fn stage_actor(d:&mut Canvas<'_>,s:&Studio,x:f64,y:f64,w:f64,h:f64,zoom:f64,look:f64,chat:f64,win:f64,actor:usize){
    viewport(d,x,y,w,h);
    if actor==1{
        camera::dusk(d,s,x,y,w,h);
        super::cinder::talent::draw(d,s,x,y,w,h,actor);
        d.c.restore();
        return;
    }
    let b=s.time.beat(s.frame);
    d.rect("#292455",x,y,w,h,0.);
    for i in 0..19{
        let a=y+h*i as f64/19.;
        d.rect(["#30265a","#362965","#442e75","#563079","#68347c","#8f417e","#ce527c"][(i/3).min(6)],x,a,w,h/19.+1.,0.);
    }
    let cx=x+w*0.49;
    let cy=y+h*0.425;
    for i in (0..5).rev(){
        d.dot(["#fce26e","#ff9961","#f87376","#e65e82","#b74480"][i],cx,cy,
            h*(0.37+i as f64*0.022+0.009*(-b.fract()*5.).exp()));
    }
    for i in 0..12{d.rect("#a24274",x,cy+(i as f64+0.5)*h*0.036,w,1.+i as f64*0.62,0.);}
    for i in 0..26{
        let u=(i as f64*0.6347+b*0.004).fract();
        let k=((i*43)%31) as f64/31.;
        let left=x-30.+(w+60.)*u;
        d.rect("#262049",left,y+h*(0.58+0.33*k),w*0.085,h*0.6,0.);
        d.rect("#423978",left,y+h*(0.58+0.33*k),w*0.085,3.,0.);
        for j in 0..3{d.rect(if i%4==0{CORAL}else{LILAC},left+6.,y+h*(0.61+0.33*k)+j as f64*9.,7.,2.,0.);}
        if i%3==0{d.dot(TEXT,x+w*k,y+h*((u*0.48+0.04).fract()),1.7);}
    }
    if avatar::active(&s.score)||zoom==0.{super::cinder::talent::draw(d,s,x,y,w,h,actor);}
    else{echo::draw(d,s,cx,y+h*0.434,h/386.*zoom,look,chat,win);}
    d.c.restore();
}

fn playing(s:&Studio)->(Option<usize>,f64){
    let head=s.sample() as u32;
    let mut at=s.time.step(s.frame);
    if at>0&&s.time.sample(at as f64/4.)>head{at-=1;}
    for j in (at.saturating_sub(3)..=at).rev(){
        let start=s.time.sample(j as f64/4.);
        if let Some(k)=air::line(&s.score,start)[j as usize%16]{
            let pulse=(1.-head.saturating_sub(start) as f64/14100.).clamp(0.,1.);
            return (Some(k),pulse);
        }
    }
    (None,0.)
}
fn pads(d:&mut Canvas<'_>,s:&Studio,large:bool){
    let line=air::line(&s.score,s.sample() as u32);
    let notes=model::list(&s.score["air"]["notes"]);
    let last=notes.iter().rev().find(|e|e[0].as_u64().unwrap()<=s.sample() as u64);
    let (active,strength)=playing(s);
    let step=s.time.step(s.frame) as usize%16;
    if large{
        d.rect("#434260",46.,114.,876.,548.,22.);
        d.rect(BASE,48.,116.,872.,541.,21.);
        d.rect("#201f39",54.,122.,860.,526.,17.);
        d.label("KEY",81.,163.,29,MINT);d.label("08",149.,163.,29,TEXT);
        d.label("PERFORMANCE  /  LOOP",232.,164.,16,GREY);
        d.rect(BLACK,508.,139.,371.,49.,6.);
        scope(d,s,523.,163.,224.,21.,MINT);
        d.end(&format!("{:02} / 16",step+1),862.,164.,17,Y);
        for i in 0..16{
            let x=82.+i as f64*49.7;
            let col=line[i].map_or(PANEL,|k|COLORS[k]);
            let over=d.hit(Action::Deck(Op::Erase(i)),x,566.,46.,69.);
            d.rect(if over{CORAL}else{BLACK},x,570.,44.,60.,5.);
            d.rect(col,x+4.,575.,36.,25.,3.);
            d.mid(&format!("{:02}",i+1),x+22.,614.,13,if i==step{Y}else{GREY});
            if i==step{d.rect(Y,x,635.,44.,4.,1.);}
        }
    }
    for i in 0..8{
        let c=COLORS[i];
        let pressed=last.is_some_and(|e|e[2].as_u64()==Some(i as u64)
            &&(s.sample() as u64).saturating_sub(e[0].as_u64().unwrap())<6200);
        let lit=active==Some(i)&&strength>0.28;
        let (x,y,w,h)=if large{(81.+(i%4) as f64*200.,208.+(i/4) as f64*178.,189.,164.)}
            else{(458.+i as f64*59.,711.,52.,57.)};
        let hot=d.hit(Action::Deck(Op::Strike(i)),x,y,w,h);
        let r=if large{13.}else{6.};
        d.rect("#09091a",x,y,w,h,r);
        let shift=if pressed{6.}else{0.};
        d.rect(if hot||lit||pressed{TEXT}else{c},x+3.,y+2.+shift,w-6.,h-11.-shift,r-2.);
        if large{
            d.rect(if lit||pressed{c}else{PANEL},x+8.,y+7.+shift,w-16.,h-22.-shift,r-4.);
            d.label(&format!("0{}",i+1),x+21.,y+31.+shift,16,if lit||pressed{BLACK}else{c});
            d.mid(KEYS[i],x+w*0.5,y+h*0.48+shift,39,if lit||pressed{BLACK}else{TEXT});
            for j in 0..16{
                let b=if line[j]==Some(i){if lit||pressed{BLACK}else{c}}else if lit||pressed{TEXT}else{"#494761"};
                d.rect(b,x+23.+j as f64*9.,y+123.+shift,6.,9.,1.);
            }
        }else{d.mid(KEYS[i],x+w*0.5,y+24.+shift,14,BLACK);}
    }
}

fn bar(d:&mut Canvas<'_>,s:&Studio,k:usize){
    let beat=s.time.beat(s.frame);
    let pos=s.frame as f64/s.time.frames as f64;
    let rider=ride::pose(s);
    d.rect(BLACK,0.,0.,1440.,84.,0.);
    d.rect(CORAL,42.,24.,100.,37.,5.);
    d.dot(TEXT,60.,42.,5.);
    d.label("LIVE",74.,42.,19,TEXT);
    d.label("PIT RADIO",164.,42.,28,TEXT);
    d.label("FM",338.,42.,18,MINT);
    let over=d.hit(Action::Deck(Op::Cut(4)),384.,20.,217.,46.);
    d.label(&format!("@{}   /   CALL  F5",badge(s).to_lowercase()),392.,43.,17,if over{Y}else{GREY});
    // The local broadcast audience follows the same score as the chat.
    let audience=248+((beat*1.52).floor() as usize)+rider.wins()*36;
    d.path(GREY,&[(619.,42.),(631.,35.),(641.,35.),(652.,42.),(641.,49.),(631.,49.),(619.,42.)],2.);
    d.dot(MINT,636.,42.,4.);
    d.label(&format!("{audience}"),661.,42.,16,TEXT);
    for j in 0..3{
        let won=rider.hit(j);
        let color=if won{MINT}else if rider.gates[j].is_some(){CORAL}else{"#565476"};
        d.rect(color,760.+j as f64*46.,37.,40.,9.,2.);
    }
    d.label(&format!("{} / 3",rider.wins()),911.,42.,16,TEXT);
    d.end("174 BPM",1192.,42.,16,Y);
    d.end(&format!("00:{:02}.{:02}",s.frame/s.time.fps,s.frame%s.time.fps),1392.,42.,22,TEXT);
    d.rect(BLACK,0.,685.,1440.,125.,0.);
    d.rect(PANEL,0.,685.,1440.,4.,0.);
    d.rect(MINT,0.,685.,1440.*pos,4.,0.);
    for i in 0..4{
        let x=36.+i as f64*102.;
        let hot=d.hit(Action::Deck(Op::Cut(i)),x,709.,94.,62.);
        let ink=if k==i{BLACK}else{TEXT};
        d.rect(if hot{LILAC}else if k==i{CORAL}else{PANEL},x,709.,94.,57.,5.);
        d.mid(["PADS","RIDE","HOST","WALL"][i],x+47.,728.,16,ink);
        d.mid(&format!("F{}",i+1),x+47.,751.,12,if k==i{BLACK}else{GREY});
    }
    if k==0{
        d.label("BAR",466.,739.,16,GREY);
        for i in 0..4{d.dot(if i==beat.floor() as usize%4{Y}else{PANEL},532.+i as f64*24.,738.,7.);}
        scope(d,s,657.,741.,240.,25.,MINT);
    }else{pads(d,s,false);}
    for i in 0..4{
        let x=957.+i as f64*84.;
        let hot=d.hit(Action::Deck(Op::Steer(i)),x,709.,77.,62.);
        let on=rider.mode==i;
        d.rect(if on{Y}else if hot{LILAC}else{PANEL},x,709.,77.,57.,5.);
        d.mid(["LEFT","MID","RIGHT","AUTO"][i],x+38.,728.,14,if on{BLACK}else{TEXT});
        d.mid(["Z","S","X","E"][i],x+38.,751.,12,if on{BLACK}else{GREY});
    }
    let hot=d.hit(Action::Play,1307.,709.,95.,62.);
    d.rect(if hot{TEXT}else{MINT},1307.,709.,95.,57.,6.);
    if s.transport_running(){
        for x in [1345.,1359.]{d.rect(BLACK,x,728.,7.,19.,1.);}
    }else{d.path(BLACK,&[(1349.,725.),(1366.,737.),(1349.,750.)],0.);}
    d.label("PROGRAM",37.,787.,12,GREY);
    d.end("SLALOM   /   STEERING",1287.,787.,12,GREY);
}
fn choices(d:&mut Canvas<'_>,s:&Studio,x:f64,y:f64,w:f64,first:usize){
    let labels=if first==12{avatar::CAMS}else{avatar::HANDS};
    let col=if first==12{MINT}else{Y};
    for (i,key) in labels.iter().enumerate(){
        let x=x+i as f64*w;
        let over=d.hit(Action::Deck(Op::Avatar(first+i)),x,y,w-9.,48.);
        let active=avatar::value(s,first+i)>0.;
        d.rect(if active{col}else if over{LILAC}else{PANEL},x,y,w-9.,48.,8.);
        d.mid(&key.to_uppercase(),x+w/2.-4.,y+24.,15,if active||over{BLACK}else{TEXT});
    }
}
fn voice(d:&mut Canvas<'_>,s:&Studio,x:f64,y:f64,w:f64){
    let now=s.sample();
    let r=avatar::pose(s);
    for j in 0..76{
        let at=(now+j*480).saturating_sub(38*480);
        let h=(s.mix.voice.mouth(at)[0] as f64*34.).max(1.);
        d.rect(if j<=38{MINT}else{LILAC},x+j as f64*w/76.,y-h,w/110.,h*2.,1.);
    }
    d.rect(TEXT,x+w/2.,y-36.,2.,72.,0.);
    for (j,t) in ["JAW","ROUND","WIDE"].iter().enumerate(){
        let x=x+w/3.*j as f64;
        d.label(t,x,y+65.,13,GREY);
        d.rect(PANEL,x+55.,y+61.,w/3.-68.,7.,3.);
        d.rect([CORAL,Y,MINT][j],x+55.,y+61.,(w/3.-68.)*r.lips[j] as f64,7.,3.);
    }
}
pub(super) fn desk(d:&mut Canvas<'_>,s:&Studio){
    d.rect(BLACK,0.,0.,1440.,810.,0.);
    stripes(d,36.,39.,4,MINT);
    d.label("POSE   /   MOTION",107.,46.,26,TEXT);
    actors(d,s,416.);
    page(d,"TRACKING",69,654.);
    page(d,"PAIR",68,800.);
    d.end(&format!("TAKE    {:05}    /    48 kHz",s.frame),1392.,45.,17,MINT);
    set(d,s,36.,90.,704.,606.,0.,0.,0.,0.);
    d.label("LENS",36.,747.,15,GREY);
    choices(d,s,111.,722.,159.,12);
    d.label("POSE    /    KEY AT PLAYHEAD",789.,119.,18,LILAC);
    for (k,key) in avatar::AXES.iter().enumerate(){
        let x=786.+k as f64*51.5;
        let hot=d.hit(Action::Deck(Op::Avatar(k)),x,173.,48.,194.);
        let val=avatar::value(s,k) as f64;
        let y=173.+(1.-val)*194.;
        let c=if hot{TEXT}else if k<5{MINT}else if k<9{Y}else{CORAL};
        d.mid(&key.to_uppercase(),x+23.,151.,11,TEXT);
        d.rect(PANEL,x+20.,173.,6.,194.,2.);
        d.rect(c,x+20.,y,6.,367.-y,2.);
        d.rect(c,x+6.,y-6.,34.,12.,3.);
        d.mid(&format!("{:.0}",val*100.),x+23.,390.,14,c);
    }
    d.label("HAND",789.,457.,16,GREY);
    choices(d,s,858.,433.,138.,16);
    d.label(if s.mix.voice.present(){"VOICE   /   SPEECH ENVELOPE"}else{"VOICE   /   MANUAL"},789.,546.,16,TEXT);
    voice(d,s,789.,607.,610.);
    let hot=d.hit(Action::Play,789.,722.,114.,48.);
    d.rect(if hot{TEXT}else{MINT},789.,722.,114.,48.,7.);
    d.mid(if s.transport_running(){"PAUSE"}else{"PLAY"},846.,746.,16,BLACK);
    let hot=d.hit(Action::Seek,925.,718.,472.,54.);
    d.rect(if hot{LILAC}else{PANEL},925.,736.,472.,18.,4.);
    d.rect(MINT,925.,736.,472.*s.frame as f64/s.time.frames as f64,18.,4.);
}
pub(super) fn call(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    d.rect(BLACK,0.,0.,1440.,810.,0.);
    d.dot(MINT,45.,43.,6.);
    d.label("PIT LINK",65.,42.,24,TEXT);
    d.label("02    /    PRIVATE CALL",259.,44.,15,GREY);
    d.end(&format!("{:02}:{:02}    /    {} + RIDER",s.frame/s.time.fps/60,s.frame/s.time.fps%60,badge(s)),1400.,43.,17,TEXT);
    set(d,s,32.,83.,890.,608.,0.,0.,0.,0.);
    d.rect(BLACK,53.,102.,160.,34.,5.);
    d.label(&format!("{}   /   {}",badge(s),avatar::CAMS[avatar::pose(s).cam].to_uppercase()),62.,119.,14,MINT);
    d.rect(BASE,945.,83.,460.,608.,12.);
    if air::active(&s.score){
        mount(d,s,shot,Rect::new(945.,83.,460.,258.75),61);
        d.rect(BLACK,956.,94.,99.,29.,4.);
        d.mid("RIDER",1005.,108.,13,Y);
    }else{
        d.mid("PIT LINK",1175.,214.,22,TEXT);
    }
    d.label(&format!("{}   /   VOICE",badge(s)),968.,380.,16,MINT);
    voice(d,s,968.,442.,420.);
    d.label("GESTURE",967.,565.,14,GREY);
    choices(d,s,967.,595.,107.,16);
    d.label("CAMERA",36.,750.,16,GREY);
    choices(d,s,133.,725.,163.,12);
    if air::active(&s.score){
        for i in 0..4{
            let x=945.+117.*i as f64;
            let hot=d.hit(Action::Deck(Op::Cut(i)),x,725.,109.,48.);
            d.rect(if hot{CORAL}else{PANEL},x,725.,109.,48.,8.);
            d.mid(&air::SCENES[i].to_uppercase(),x+54.,749.,15,TEXT);
        }
    }
}
fn caption(d:&mut Canvas<'_>,x:f64,y:f64,w:f64,head:&str,body:&str){
    d.rect("#221f3a",x,y,w,106.,10.);
    d.rect(MINT,x,y+14.,4.,78.,2.);d.label(head,x+24.,y+30.,15,MINT);
    d.label(body,x+24.,y+70.,22,TEXT);
}
pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    if !air::active(&s.score){
        d.rect(BLACK,0.,0.,1440.,810.,0.);
        d.mid("Open PIT RADIO  /  onair",720.,405.,40,TEXT);return;
    }
    let (k,cut)=air::scene(s);
    if k==4{call(d,s,shot);return;}
    let elapsed=(s.sample() as u32).saturating_sub(cut) as f64/48000.;
    let beat=s.time.beat(s.frame);
    let rider=ride::pose(s);
    let (pitch,strength)=playing(s);
    let chat=(strength*0.83+s.mix.levels[s.frame as usize][3] as f64*0.46).min(1.);
    let win=rider.flash() as f64;
    let look=(rider.x as f64*0.45-0.18).clamp(-1.,1.);
    let hit_base=d.hits.len();
    let count=air::line(&s.score,s.sample() as u32).iter().flatten().count();
    d.rect("#100e21",0.,0.,1440.,810.,0.);
    for i in 0..52{
        let x=i as f64*36.-351.+(beat*11.).rem_euclid(36.);
        d.path("#272340",&[(x,685.),(x+332.,84.)],1.4);
    }
    match k{
        0=>{
            pads(d,s,true);
            set(d,s,952.,115.,445.,421.,1.,-0.5,chat,win);
            d.rect(BLACK,973.,134.,139.,31.,4.);
            d.label(&format!("{}   /   CAM",badge(s)),986.,149.,14,TEXT);
            let banner=if count==0{"Just the click."}else if count<3{"Catch that note."}
                else if beat<12.{"Keep it looping."}else{"Ready to race?"};
            caption(d,952.,551.,445.,"PIT CHANNEL   /   01",banner);
        }
        1=>{
            viewport(d,0.,84.,1440.,601.);
            mount(d,s,shot,Rect::new(0.,-13.,1440.,810.),61);
            d.c.restore();
            d.rect(BLACK,1117.,374.,292.,289.,9.);
            set(d,s,1123.,380.,280.,248.,1.02,look,chat,win);
            d.label(&badge(s),1138.,645.,15,MINT);
            d.end(&format!("GATES   {:02} / 03",rider.wins()),1387.,645.,14,TEXT);
            if let Some((i,&(when,target)))=ride::GATES.iter().enumerate().find(|(i,_)|rider.gates[*i].is_none()){
                d.rect(BLACK,31.,111.,196.,68.,7.);
                d.label(&format!("NEXT   0{}",i+1),47.,131.,13,GREY);
                d.label(if target<0.{"LEFT"}else if target>0.{"RIGHT"}else{"CENTRE"},47.,158.,20,Y);
                let progress=1.-((when-rider.beat)/8.).clamp(0.,1.);
                d.rect(Y,34.,175.,188.*progress as f64,3.,0.);
            }
            if win>0.01{
                d.rect(MINT,36.,592.,197.,52.,6.);
                d.label("GATE   +1",54.,617.,25,BLACK);
            }
        }
        2=>{
            set(d,s,0.,84.,1440.,601.,1.09,look,chat,win);
            let end=beat>=37.;
            d.rect(BLACK,45.,248.,402.,234.,8.);
            stripes(d,73.,272.,9,MINT);
            d.label(if end{"CHECKERED FLAG"}else{"FREQUENCY   /   084"},73.,324.,18,GREY);
            d.label(if end&&rider.wins()==3{"CLEAN!"}else if end{"REPLAY"}else{"DROP IN"},69.,395.,73,TEXT);
            d.label(&if end{format!("GATES    {} / 3",rider.wins())}
                else{format!("LOOP    {:02} / 16",count)},73.,455.,17,Y);
            let bars=if end{rider.wins()}else{count};
            for j in 0..bars.min(9){
                let a=1100.+(j%3) as f64*84.;
                let b=296.+(j/3) as f64*83.;
                d.rect(BLACK,a,b,76.,76.,7.);
                d.mid(&format!("0{}",j+1),a+38.,b+37.,30,if end{MINT}else{Y});
            }
            d.rect(BLACK,1087.,576.,302.,53.,6.);
            d.label(&badge(s),1105.,603.,18,MINT);
            scope(d,s,1193.,603.,171.,22.,Y);
        }
        _=>{
            d.rect("#524969",32.,102.,967.,568.,12.);
            d.rect(BLACK,36.,106.,959.,560.,9.);
            mount(d,s,shot,Rect::new(40.,117.,950.,534.375),63);
            set(d,s,1021.,107.,383.,307.,0.96,look,chat,win);
            d.rect(BLACK,1038.,120.,93.,32.,6.);
            d.label(&format!("@{}",badge(s).to_lowercase()),1051.,136.,16,MINT);
            room(d,s,count);
        }
    }
    bar(d,s,k);
    if k!=0{
        d.label(&format!("{}   /   16 STEP LOOP",pitch.map_or("KEY",|n|KEYS[n])),460.,787.,12,MINT);
    }
    if cut>0&&elapsed<0.14{
        let u=elapsed/0.14;
        let x=1610.*u-110.;
        d.path(CORAL,&[(x,84.),(x+54.,84.),(x-22.,685.),(x-76.,685.)],0.);
        d.path(Y,&[(x+66.,84.),(x+84.,84.),(x+8.,685.),(x-10.,685.)],0.);
    }
    if s.score["air"]["pointer"]==true{pointer(d,s,hit_base);}
}

// Terminal feed behind the Studio chrome. It cannot follow a scene cut
// back into the monitor. Even the rack and steering inside it stay live.
pub(super) fn input(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    d.rect(BLACK,0.,0.,1440.,810.,0.);
    if !air::active(&s.score){return;}
    if s.time.beat(s.frame)>=air::START{
        mount(d,s,shot,Rect::new(0.,0.,1440.,810.),56);
    }else{
        d.label("NIGHT SHIFT",51.,59.,36,TEXT);
        d.label("LIVE LOOP   /   INPUT 01",515.,61.,21,MINT);
        pads(d,s,true);
        mount(d,s,shot,Rect::new(942.,54.,466.,678.),6);
        for (i,key) in ["KICK","BASS","CHORDS","KEYS","AIR"].iter().enumerate(){
            let x=51.+i as f64*177.;
            d.label(key,x,704.,16,GREY);
            d.rect(PANEL,x,731.,162.,10.,2.);
            d.rect(COLORS[i],x,731.,162.*(s.mix.levels[s.frame as usize][i] as f64).min(1.),10.,2.);
        }
    }
}

fn room(d:&mut Canvas<'_>,s:&Studio,count:usize){
    let rider=ride::pose(s);
    let at=s.sample() as u64;
    let mut messages=vec![(0,"mako","sound check?",LILAC)];
    let notes=model::list(&s.score["air"]["notes"]);
    for (i,name,msg,color) in [(0,"io","got the keys",MINT),(2,"lex","loop it!",Y),(4,"nova","here we go",CORAL)]{
        if let Some(sample)=notes.get(i).and_then(|e|e[0].as_u64()){
            messages.push((sample+4650,name,msg,color));
        }
    }
    if count>0{messages.push((s.time.sample(14.) as u64,"io","turn it up",MINT));}
    for (i,(b,_)) in ride::GATES.iter().enumerate(){
        if rider.gates[i].is_some(){
            let sample=s.time.sample(*b as f64+air::START) as u64;
            let msg=if rider.hit(i){["nice line","that turn!!","clean finish"][i]}else{"so close"};
            messages.push((sample+3000,["nova","mako","lex"][i],msg,[CORAL,LILAC,Y][i]));
        }
    }
    if rider.wins()==3{messages.push((s.time.sample(39.) as u64,"io","3 for 3!",MINT));}
    messages.retain(|m|m.0<=at);
    messages.sort_by_key(|m|m.0);
    d.rect("#201f38",1021.,426.,383.,239.,9.);
    d.dot(CORAL,1046.,451.,5.);
    d.label("STREAM CHAT",1062.,452.,16,TEXT);
    d.end("SLOW MODE",1383.,452.,12,GREY);
    d.rect("#423b58",1037.,474.,346.,1.,0.);
    let age=(at-messages.last().unwrap().0) as f64/8400.;
    let rise=15.*(1.-age.min(1.)).powi(3);
    for (j,&(_,name,msg,col)) in messages.iter().rev().take(4).enumerate(){
        let y=630.-j as f64*41.+rise;
        d.dot(col,1048.,y,5.);
        d.label(name,1064.,y,18,col);
        d.label(msg,1144.,y,19,TEXT);
    }
}

// Project the actual command sequence onto the visible control rectangles.
// This cursor is a presentation layer and never injects a second click.
fn pointer(d:&mut Canvas<'_>,s:&Studio,first:usize){
    let mut path=vec![];
    let mut add=|at:u64,op:Op|{
        if let Some((_,r))=d.hits[first..].iter().find(|(a,_)|*a==Action::Deck(op)){
            let x=(r.center_x()-d.x)/d.scale;
            let y=(r.center_y()-d.y)/d.scale;
            path.push((at,x,y));
        }
    };
    for e in model::list(&s.score["air"]["cuts"]){add(e[0].as_u64().unwrap(),Op::Cut(e[1].as_u64().unwrap() as usize));}
    for e in model::list(&s.score["air"]["notes"]){
        let key=e[2].as_u64().map_or_else(||Op::Erase(e[1].as_u64().unwrap() as usize),|k|Op::Strike(k as usize));
        add(e[0].as_u64().unwrap(),key);
    }
    for e in model::list(&s.score["steering"]){
        if let (Some(t),Some(mode))=(e[0].as_u64(),e[1].as_u64()){add(t,Op::Steer(mode as usize));}
    }
    for e in model::list(&s.score["avatar"]["events"]){
        if let (Some(t),Some(key))=(e[0].as_u64(),e[1].as_u64()){add(t,Op::Avatar(key as usize));}
    }
    let at=s.sample() as u64;
    path.sort_by_key(|p|p.0);
    let i=path.partition_point(|p|p.0<=at);
    let (prev,mut x,mut y)=if i>0{path[i-1]}else{(0,460.,683.)};
    let age=(at-prev) as f64/48000.;
    let mut moving=false;
    if let Some(&(next,nx,ny))=path.get(i){
        let duration=(next-prev).min(13500).max(1) as f64;
        let t=(1.-(next-at) as f64/duration).max(0.);
        let u=t*t*(3.-2.*t);
        x+=(nx-x)*u;
        y+=(ny-y)*u-99.*t*(1.-t);
        moving=t>0.;
    }
    if !moving&&(i==0||age>0.42){return;}
    if i>0&&age<0.205&&!moving{
        d.c.set_stroke_color(MINT);
        d.c.set_stroke_width(3.9-15.*age);
        d.c.begin_path();d.c.arc(x,y,12.+age*121.,0.,std::f64::consts::TAU);d.c.stroke();
    }
    let icon=if moving{uzor::CursorIcon::Default}else{uzor::CursorIcon::PointingHand};
    uzor_framework::automation::CursorFrame{point:uzor_framework::Point::new(x,y),icon,pressed:i>0&&age<0.092}.draw(d.c);
}
