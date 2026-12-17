//! Performance views. All inputs go through the desk's typed actions. The
//! pictures use only the mix at the requested frame and its absolute clock.
use super::*;
use std::f64::consts::{PI, TAU};

const GALLERY:usize=12;
const FIELD:usize=13;
const STEPS:usize=14;
const MIX:usize=15;
const TONE:usize=16;
const GLYPH:usize=17;
const FIELD_ART:usize=20;
const GLYPH_ART:usize=21;

pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot,id:usize){
    match id{
        GALLERY=>{
            for (child,x,y) in [(FIELD,0.,0.),(STEPS,0.,420.),(MIX,800.,0.),(TONE,800.,432.)]{
                let (w,h)=s.deck.size(child);
                mount(d,s,shot,Rect::new(x,y,w as f64,h as f64),child);
            }
        }
        FIELD|GLYPH|FIELD_ART|GLYPH_ART=>visual(d,s,id),
        STEPS=>steps(d,s,shot),
        MIX=>console(d,s,shot),
        TONE=>tone(d,s),
        _=>{}
    }
}

fn enamel(d:&mut Canvas<'_>,r:Rect,radius:f64,stops:&[(f32,&str)]){
    d.c.begin_path();
    d.c.rounded_rect(r.x,r.y,r.width,r.height,radius);
    d.c.fill_linear_gradient(stops,r.x,r.y,r.x,r.bottom());
}

fn expand(d:&mut Canvas<'_>,s:&Studio,id:usize,x:f64,y:f64,ink:&str){
    let small=s.deck.focus==Some(id);
    let target=if small{GALLERY}else{id};
    let hot=d.hit(Action::Deck(Op::Focus(target)),x-15.,y-15.,30.,30.);
    for side in [-1.,1.]{
        let at=|v:f64|side*if small{10.-v}else{v};
        d.path(if hot{RED}else{ink},&[(x+at(2.),y+at(8.)),(x+at(8.),y+at(8.)),(x+at(8.),y+at(2.))],1.7);
    }
}

fn dial_value(s:&Studio,k:usize)->f64{
    match s.drag{
        Some((Action::Deck(Op::Dial(i)),v)) if i==k=>v,
        _=>s.mix.knobs[s.frame as usize][k],
    }
}

fn units(k:usize,v:f64)->String{
    match k{
        0=>format!("{:.2}",v*4.8),
        1=>format!("{:.0} ms",45.+950.*v*v),
        2=>format!("{:.0}%",100.*v),
        _=>format!("{:+.1} dB",(v-0.5)*24.),
    }
}

// One third of the surface per crossover band. The 30 log-spaced analysis
// bins cross 220 Hz at bin 8 and 3200 Hz at bin 22.
struct Signal{
    bins:[f64;30],
    phase:f64,
    energy:f64,
}

impl Signal{
    fn read(s:&Studio)->Self{
        let peak=s.mix.peaks[s.frame as usize] as f64;
        let bins=s.mix.spectrum(s.frame,s.time.hop());
        let phase=s.time.beat(s.frame).rem_euclid(8.)*TAU/8.;
        Self{bins,phase,energy:(peak*4.).sqrt().min(1.)}
    }
    fn band(&self,u:f64)->f64{
        let x=u.clamp(0.,1.)*3.;
        let f=if x<1.{x*8.}else if x<2.{8.+(x-1.)*14.}else{22.+(x-2.)*7.};
        let i=f as usize;
        let v=f.fract();
        let k=v*v*(3.-2.*v);
        self.bins[i]*(1.-k)+self.bins[(i+1).min(29)]*k
    }
}

// A folded ribbon. Each strand is a different section through the same
// surface. Frequency bends it locally. A silent frame produces no motion.
fn ribbon(d:&mut Canvas<'_>,r:Rect,sig:&Signal){
    const THREADS:[&str;15]=[
        "#ffb663","#ff8568","#f05b68","#fe709a","#f98cb8","#de92dd",
        "#cd96fc","#9379ff","#777cff","#608cfe","#529dff","#39bbfb",
        "#3dd6da","#71eac5","#c4fbe0",
    ];
    let (a,t)=(sig.energy,sig.phase);
    let column=|u:f64|{
        let v=sig.band(u).sqrt();
        let edge=(u*PI).sin().max(0.).powf(0.85);
        let turn=TAU*1.65*u+1.6*v+2.*t;
        let rise=0.115*(TAU*u+t).sin()+0.055*(3.*TAU*u-t).sin();
        (u,v,edge,turn,rise)
    };
    let grid:[_;181]=std::array::from_fn(|i|column(i as f64/180.));
    let point=|(u,v,edge,turn,rise):(f64,f64,f64,f64,f64),z:f64|{
        let angle=turn+z*2.7;
        let x=u+edge*0.032*angle.cos()*a;
        let y=0.5+edge*a*(rise+(0.105+0.16*v)*angle.sin()+0.038*z);
        (r.x+x*r.width,r.y+y*r.height)
    };
    if a<0.001{
        d.rect("#4c4771",r.x,r.center_y(),r.width,1.,0.);
        return;
    }
    d.c.save();
    d.c.set_line_join("round");
    let mut pts=[(0.,0.);181];
    for i in 0..45{
        let z=i as f64/22.-1.;
        for (p,&c) in pts.iter_mut().zip(&grid){*p=point(c,z);}
        let ink=THREADS[i/3];
        if i%11==0{
            d.c.set_global_alpha(0.09);
            d.path(ink,&pts,6.);
        }
        d.c.set_global_alpha(0.52+0.4*z.abs());
        d.path(ink,&pts,if i%11==0{1.7}else{0.95});
    }
    d.c.restore();
    for i in 1..29{
        let f=i as f64;
        let x=if i<8{f/8.}else if i<22{1.+(f-8.)/14.}else{2.+(f-22.)/7.};
        let c=column(x/3.);
        let (x,y)=point(c,(3.*TAU*c.0+t).cos());
        d.dot("#fff2dd",x,y,0.65+1.95*a*c.1);
    }
}

// A fixed 3 x 5 dot alphabet keeps the level thresholds independent of
// typeface and host. Rasterize one batched path per phosphor intensity.
fn glyphs(d:&mut Canvas<'_>,r:Rect,sig:&Signal){
    const MASKS:[[u8;5];6]=[
        [0,0,2,0,0], [0,2,0,2,0], [0,2,7,2,0],
        [5,2,7,2,5], [5,7,5,7,5], [7,7,7,7,7],
    ];
    const COLORS:[&str;6]=["#26584a","#308161","#68ba76","#a7d95e","#f4ef86","#fffbd1"];
    let cols=(r.width/9.) as usize;
    let rows=(r.height/12.) as usize;
    let (dx,dy)=(r.width/cols as f64,r.height/rows as f64);
    let mut groups:[Vec<(f64,f64)>;6]=std::array::from_fn(|_|Vec::new());
    let peak=|from:usize,to:usize|sig.bins[from..to].iter().copied().fold(0.,f64::max);
    let (low,mid,high)=(peak(0,8),peak(8,22),peak(22,30));
    let t=sig.phase;
    for i in 0..cols{
        let u=(i as f64+0.5)/cols as f64;
        let x=(u-0.5)*PI*2.;
        let l=((3.+3.*low)*x+t).cos();
        let h=((6.+5.*high)*x-t).cos();
        let lift=sig.band(u).sqrt();
        for j in 0..rows{
            let y=((j as f64+0.5)/rows as f64-0.5)*PI;
            let v=l*((5.+mid*3.)*y-t).cos()-h*(3.*y+t).cos();
            let brightness=(-v.abs()*2.9).exp()*(0.77+0.95*lift)*sig.energy;
            let k=(brightness*6.).min(5.) as usize;
            groups[k].push((r.x+(i as f64+0.5)*dx,r.y+(j as f64+0.5)*dy));
        }
    }
    for (k,cells) in groups.iter().enumerate(){
        if cells.is_empty(){continue;}
        d.c.begin_path();
        for &(x,y) in cells{
            for (j,&row) in MASKS[k].iter().enumerate(){
                for i in 0..3{
                    if row&(1<<i)!=0{d.c.rect(x+2.*i as f64-2.8,y+2.*j as f64-4.8,1.65,1.65);}
                }
            }
        }
        d.c.set_fill_color(COLORS[k]);
        d.c.fill();
    }
}

fn visual(d:&mut Canvas<'_>,s:&Studio,id:usize){
    let glyph=matches!(id,GLYPH|GLYPH_ART);
    let clean=matches!(id,FIELD_ART|GLYPH_ART);
    let (paper,light,accent)=if glyph{("#061610","#103224","#c8ff80")}else{("#090e23","#281c45","#c3a9ff")};
    let r=if clean{Rect::new(0.,0.,788.,408.)}else{Rect::new(22.,55.,744.,256.)};
    enamel(d,Rect::new(0.,0.,788.,408.),if clean{0.}else{13.},&[(0.,paper),(0.5,light),(1.,paper)]);
    let sig=Signal::read(s);
    if glyph{glyphs(d,r,&sig);}else{ribbon(d,r,&sig);}
    for k in 0..3{
        let x=r.x+k as f64*r.width/3.;
        let w=r.width/3.;
        let hot=d.hit(Action::Deck(Op::Dial(k+3)),x,r.y,w,r.height);
        if clean{continue;}
        let v=dial_value(s,k+3);
        if hot{
            let y=r.bottom()-r.height*v;
            d.rect(accent,x+3.,y,w-6.,1.,0.);
            d.dot(TEXT,x+w/2.,y,3.8);
        }
        if k>0{d.rect(if glyph{"#285643"}else{"#483a68"},x,317.,1.,19.,0.);}
        let text=format!("{}     {}",["LOW","MID","HIGH"][k],units(k+3,v));
        d.mid(&text,x+w/2.,327.,14,if hot{TEXT}else{accent});
    }
    if clean{return;}
    d.label(if glyph{"Glyph"}else{"Field"},22.,28.,21,TEXT);
    d.label(if sig.energy<0.001{"MASTER SILENT"}else{"MASTER   /   DRAG BANDS TO EQ"},114.,29.,12,accent);
    key(d,Op::Focus(if glyph{FIELD}else{GLYPH}),if glyph{"Field"}else{"Glyph"},483.,14.,76.,29.,accent,false);
    key(d,Op::Focus(if glyph{GLYPH_ART}else{FIELD_ART}),"Art",567.,14.,66.,29.,TEXT,false);
    key(d,Op::Focus(0),"Desk",641.,14.,78.,29.,TEXT,false);
    expand(d,s,id,752.,28.,accent);
    let over=d.hit(Action::Play,17.,350.,48.,48.);
    d.dot(if over{TEXT}else{accent},41.,374.,18.);
    if s.playing{
        for x in [35.,43.]{d.rect(paper,x,367.,4.,14.,1.);}
    }else{
        d.path(paper,&[(37.,366.),(49.,374.),(37.,382.)],0.);
    }
    let at=s.frame as f64/(s.time.frames-1).max(1) as f64;
    let strip=Rect::new(78.,357.,555.,34.);
    d.hit(Action::Seek,strip.x,strip.y,strip.width,strip.height);
    uzor::ui::widgets::universal::performance::wave(d.c,strip,ink(accent),&s.mix.peaks,at);
    let (f,rate)=(s.frame,s.time.fps);
    d.end(&format!("{:02}:{:02}.{:02}",f/rate/60,f/rate%60,f%rate),765.,374.,19,TEXT);
}

// The needle reads the post-mute channel meter, independent of the gain cap.
// Its travel is normalized like the desk's LED meters.
fn bridge(d:&mut Canvas<'_>,x:f64,level:f64){
    let pivot=145.;
    let pt=|p:f64,r:f64|{
        let angle=(p-0.5)*1.61;
        (x+r*angle.sin(),pivot-r*angle.cos())
    };
    d.rect("#827e73",x-49.,87.,98.,66.,6.);
    d.rect("#272826",x-49.,85.,98.,66.,6.);
    enamel(d,Rect::new(x-45.,89.,90.,57.),3.,&[
        (0.,"#ab8b57"),(0.13,"#ffeab0"),(0.6,"#ffe8ac"),(1.,"#c7a466"),
    ]);
    for tick in 0..=20{
        let p=tick as f64/20.;
        let col=if tick<16{"#493821"}else{"#d1402d"};
        d.path(col,&[pt(p,43.),pt(p,if tick%5==0{52.}else{47.})],if tick%5==0{1.7}else{0.95});
        if tick>0{d.path(col,&[pt(p-0.05,43.),pt(p,43.)],1.1);}
    }
    d.mid("LVL",x,118.,10,"#6f5935");
    let end=pt(level.clamp(0.,1.),49.);
    d.path("#251e1a",&[(x,pivot),end],1.6);
    d.rect("#191c1b",x-16.,136.,32.,12.,5.);
    d.rect("#5c5650",x-10.,137.,20.,1.,0.);
}

fn slider(d:&mut Canvas<'_>,x:f64,k:usize,gain:f64){
    let r=Rect::new(x-46.,180.,92.,132.);
    let hot=d.hit(Action::Fader(k),r.x,r.y,r.width,r.height);
    let at=r.bottom()-r.height*gain.clamp(0.,2.)/2.;
    d.rect("#ebe4d9",x-5.,r.y-9.,10.,r.height+20.,4.);
    d.rect("#7b7a74",x-5.,r.y-10.,10.,r.height+20.,4.);
    d.rect("#242628",x-3.,r.y-9.,6.,r.height+18.,3.);
    for i in 0..=16{
        let y=r.y+r.height*i as f64/16.;
        let len=if i%4==0{14.}else{7.};
        d.rect("#696962",x+20.,y,len,1.,0.);
        d.rect("#696962",x-20.-len,y,len,1.,0.);
    }
    d.rect("#847e73",x-20.,at-13.,41.,35.,5.);
    d.rect("#17191c",x-20.,at-16.,40.,35.,5.);
    enamel(d,Rect::new(x-19.,at-16.,38.,32.),4.,&[
        (0.,"#8d9292"),(0.08,"#44494b"),(0.38,"#272a2e"),
        (0.58,"#292e31"),(0.89,"#484c4e"),(1.,"#1d2020"),
    ]);
    for dy in [-10.,-7.,6.,9.]{d.rect("#202225",x-16.,at+dy,32.,1.,0.);}
    d.rect(if hot{"#ff9b46"}else{"#fff3d4"},x-19.,at-1.6,38.,3.2,0.);
}

fn console(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    const PRINT:&str="#292920";
    const MARKS:[&str;5]=["#c85032","#c7942e","#398e83","#87509c","#46769f"];
    enamel(d,Rect::new(0.,0.,604.,420.),14.,&[
        (0.,"#fffced"),(0.014,"#d4cfc2"),(0.25,"#e4ded0"),
        (0.85,"#ccc9bf"),(0.98,"#b6b5ad"),(1.,"#84827b"),
    ]);
    for (i,len) in [12.,23.,17.,25.,11.].into_iter().enumerate(){
        d.rect(if i==1||i==3{"#d05a34"}else{PRINT},22.+i as f64*6.,26.-len*0.5,4.,len,1.);
    }
    d.label("Console",64.,25.,21,PRINT);
    d.label("5 CHANNELS",178.,26.,12,"#646259");
    if s.imported{
        d.end("EXTERNAL STEMS",539.,26.,12,PRINT);
    }else{
        let title=s.score["music"].as_str().unwrap_or("Starter");
        let hit=d.hit(Action::Music,384.,11.,160.,29.);
        d.rect(if hit{"#5b635c"}else{"#303534"},384.,11.,160.,29.,4.);
        d.mid(&format!("{}   ›",clip(title,15)),464.,25.,14,"#feeca7");
    }
    expand(d,s,MIX,575.,26.,PRINT);
    d.rect("#a7a397",15.,49.,574.,1.,0.);
    d.rect("#f4efe6",15.,50.,574.,1.,0.);
    for (k,name) in CHANNELS.iter().enumerate(){
        let x=72.+115.*k as f64;
        if k>0{
            d.rect("#b1ac9f",x-58.,62.,1.,337.,0.);
            d.rect("#ebe5d7",x-57.,62.,1.,337.,0.);
        }
        let hot=d.hit(Action::Deck(Op::Region(k)),x-47.,55.,94.,26.);
        if hot||k==s.deck.channel{
            d.rect(if hot{"#f4ecda"}else{"#ede5d7"},x-45.,57.,90.,22.,3.);
        }
        d.dot(if k==s.deck.channel{MARKS[k]}else{"#989487"},x-37.,68.,3.4);
        d.mid(&name.to_uppercase(),x+3.,68.,13,PRINT);
        bridge(d,x,s.mix.levels[s.frame as usize][k] as f64);
        let gain=match s.drag{Some((Action::Fader(i),v)) if i==k=>v,_=>shot.trims[k]};
        slider(d,x,k,gain);
        let db=if gain>0.{format!("{:+.1} dB",20.*gain.log10())}else{"−∞ dB".into()};
        d.mid(&db,x,347.,14,PRINT);
        let mute=s.score["mute"][name]==true;
        let solo=s.score["solo"]==*name;
        for (i,(op,label,lit,col)) in [
            (Op::Mute(k),"M",mute,"#fd8053"),(Op::Solo(k),"S",solo,"#9dedac")
        ].into_iter().enumerate(){
            let l=x-46.+48.*i as f64;
            let hit=d.hit(Action::Deck(op),l,366.,44.,31.);
            d.rect("#242526",l,367.,44.,32.,4.);
            d.rect(if lit{col}else if hit{"#59625f"}else{"#414544"},l+1.,366.,42.,29.,4.);
            d.rect(if lit{"#fff4cd"}else{"#747771"},l+3.,367.,38.,1.,0.);
            d.mid(label,l+22.,381.,14,if lit{PRINT}else{TEXT});
        }
    }
}

fn tone(d:&mut Canvas<'_>,s:&Studio){
    const AQUA:&str="#a2ece9";
    const LIME:&str="#ddec8a";
    enamel(d,Rect::new(0.,0.,604.,288.),14.,&[
        (0.,"#647593"),(0.017,"#3d4b68"),(0.44,"#313d56"),(0.93,"#232e46"),(1.,"#151f34"),
    ]);
    d.label("Tone",22.,25.,21,TEXT);
    d.label("MASTER   /   48 kHz",111.,26.,12,"#c5d3e6");
    key(d,Op::Focus(8),"Piano roll",436.,11.,108.,29.,AQUA,false);
    expand(d,s,TONE,575.,26.,TEXT);
    d.rect("#607089",17.,51.,570.,61.,6.);
    d.rect("#101727",17.,49.,570.,61.,6.);
    for i in 1..=28{d.rect("#1c2936",22.+19.3*i as f64,54.,1.,52.,0.);}
    for j in 1..=3{d.rect("#1c2936",23.,53.+13.*j as f64,558.,1.,0.);}
    let wave=s.mix.scope(s.frame,s.time.hop());
    let points:[_;144]=std::array::from_fn(|i|
        (27.+i as f64*264./143.,79.-(wave[i]*57.).clamp(-25.,25.)));
    d.path("#175158",&points,4.);
    d.path(AQUA,&points,1.35);
    d.rect("#3a4659",301.,55.,2.,49.,0.);
    let bins=s.mix.spectrum(s.frame,s.time.hop());
    for (i,v) in bins.into_iter().enumerate(){
        let h=(v*49.).max(1.);
        d.rect(if i<8{"#fdab74"}else if i<22{LIME}else{AQUA},312.+8.9*i as f64,104.-h,6.6,h,1.);
    }
    d.mid("FM   /   VOICE",154.,131.,12,AQUA);
    d.mid("EQ   /   MASTER",450.,131.,12,LIME);
    d.rect("#56637c",301.,124.,1.,143.,0.);
    for k in 0..6{
        let x=64.+90.*k as f64+if k>=3{26.}else{0.};
        let hot=d.hit(Action::Deck(Op::Dial(k)),x-41.,144.,82.,88.);
        let v=dial_value(s,k);
        let lit=if hot{TEXT}else if k<3{AQUA}else{LIME};
        let face=Ink{track:"#141b28",idle:"#748099",signal:lit,cursor:"#edf7fb"};
        dial(d.c,Rect::new(x-43.,144.,86.,86.),face,v);
        d.mid(["INDEX","TAIL","LEVEL","LOW","MID","HIGH"][k],x,238.,12,TEXT);
        d.mid(&units(k,v),x,260.,14,lit);
    }
}

fn steps(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    const CAPS:[&str;4]=["#ff7950","#ffc96e","#f4e3bf","#97dec9"];
    enamel(d,Rect::new(0.,0.,788.,300.),14.,&[
        (0.,"#66646b"),(0.02,"#393a40"),(0.35,"#29292d"),(0.97,"#242326"),(1.,"#111114"),
    ]);
    let voice=s.deck.voice;
    let step=s.time.step(s.frame) as usize;
    let col=step%16;
    d.label("Steps",22.,31.,21,TEXT);
    d.rect("#151517",111.,14.,96.,33.,5.);
    d.mid(&format!("{:02}  /  {:02}",step/16+1,col+1),159.,31.,16,CAPS[0]);
    let draft=s.deck.editor.as_ref().filter(|v|v.0==voice);
    let code=draft.map_or(shot.pattern[voice].as_str(),|v|v.1.as_str());
    let hot=d.hit(Action::Deck(Op::Code(voice)),219.,14.,413.,33.);
    d.rect(if hot||draft.is_some(){"#181c24"}else{"#151517"},219.,14.,413.,33.,5.);
    d.label(TRACKS[voice],231.,31.,14,CAPS[voice]);
    let ink=if uzor_framework::production::pattern(code).is_ok(){TEXT}else{RED};
    let display=if draft.is_some(){
        let text=code.chars().rev().take(32).collect::<Vec<_>>().into_iter().rev().collect::<String>();
        format!("{text}│")
    }else{clip(code,33)};
    d.label(&display,284.,31.,14,ink);
    key(d,Op::Run(voice),if draft.is_some(){"Run"}else{"Next"},642.,14.,78.,33.,CAPS[voice],draft.is_some());
    expand(d,s,STEPS,753.,31.,TEXT);
    let left=|i:usize|112.+i as f64*40.+(i/4) as f64*6.;
    key(d,Op::Focus(19),"Kit",17.,58.,81.,26.,TEXT,false);
    for i in 0..16{
        let x=left(i);
        let hit=d.hit(Action::Deck(Op::Step(i)),x,56.,36.,30.);
        if i==col{d.rect(CAPS[0],x,59.,36.,23.,4.);}
        d.mid(&format!("{:02}",i+1),x+18.,71.,13,if i==col{BASE}else if hit||i%4==0{TEXT}else{DIM});
    }
    for (k,name) in TRACKS.iter().enumerate(){
        let y=93.+k as f64*48.;
        let hit=d.hit(Action::Deck(Op::Voice(k)),17.,y,81.,39.);
        let active=k==voice;
        d.rect(if active{CAPS[k]}else if hit{"#52545a"}else{"#17181d"},17.,y,81.,37.,5.);
        let sound=super::super::bank::label(&s.score,k);
        d.mid(&name.to_uppercase(),57.,y+12.,13,if active{BASE}else{CAPS[k]});
        d.mid(&clip(&sound,9),57.,y+27.,11,if active{BASE}else{DIM});
        for (i,&velocity) in shot.cells[k].iter().enumerate(){
            let x=left(i);
            let hit=d.hit(Action::Pad(k,i),x,y,36.,39.);
            let face=if hit{TEXT}else if velocity>0{CAPS[k]}else if i/4%2==0{"#515156"}else{"#43444b"};
            d.rect("#101013",x,y+1.,36.,39.,5.);
            d.rect(if col==i{CAPS[k]}else{"#202023"},x+1.,y+1.,34.,37.,4.);
            d.rect(face,x+1.,y,34.,33.,4.);
            d.rect(if hit||velocity>0{"#fff3d4"}else{"#66686d"},x+4.,y+1.,28.,1.,0.);
            let lamp=if velocity>0||hit{"#33271d"}else{"#28282d"};
            match velocity{
                0=>d.dot(lamp,x+18.,y+16.,2.8),
                1=>d.rect(lamp,x+11.,y+14.,14.,4.,2.),
                _=>for dy in [11.,18.]{d.rect(lamp,x+10.,y+dy,16.,4.,2.);}
            }
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use serde_json::json;
    use uzor_render_tiny_skia::TinySkiaCpuRenderContext;

    #[test]
    fn nested_performance_panels_share_live_controls_and_seek_safe_art(){
        let mut s=Studio::load(None,None,None,None,true).unwrap();
        s.feed("desk/gallery",false).unwrap();
        let hits=s.feed_hits(GALLERY);
        let ids=s.target_ids(&hits);
        assert!(ids.iter().any(|id|id=="studio/fader/bass"));
        assert!(ids.iter().any(|id|id=="studio/dial/low@1"));
        assert_eq!(hits.iter().filter(|(a,_)|matches!(a,Action::Pad(..))).count(),64);
        assert!(hits.iter().all(|(_,r)|r.x>=0.&&r.y>=0.&&r.right()<=1404.&&r.bottom()<=720.));
        let render=|s:&Studio,id|{
            let mut c=TinySkiaCpuRenderContext::new(788,408,1.);
            s.feed_draw(&mut c,id);
            c.pixmap().data().to_vec()
        };
        let before=s.mix.wave(0,24000);
        let color=render(&s,FIELD_ART);
        let dots=render(&s,GLYPH_ART);
        assert!(color!=dots);
        s.seek(17).unwrap();
        s.seek(0).unwrap();
        assert!(color==render(&s,FIELD_ART));
        assert!(dots==render(&s,GLYPH_ART));
        s.command(&json!({"revision":0,"feed":"desk/gallery/field/art","id":"studio/dial/low","value":0.95})).unwrap();
        assert!(before!=s.mix.wave(0,24000));
        assert!(color!=render(&s,FIELD_ART));
        assert_eq!(s.deck.focus,Some(GALLERY));
        assert_eq!(s.deck.output,Some(GALLERY));
        assert!((dial_value(&s,3)-0.95).abs()<0.0001);
    }
}
