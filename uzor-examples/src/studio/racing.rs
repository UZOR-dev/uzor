//! A cold-seekable mountain pass, a peak meter and a performance panel.
//! All three use the same timeline and command routes as the standard desk.
use super::*;
use std::f64::consts::{PI,TAU};
const CREAM:&str="#fff0cb";
const EDGE:&str="#322d31";
const CARBON:&str="#171b22";
const FIRE:&str="#ff542d";
const MINT:&str="#9ad5b2";

pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot,id:usize){
    match id{
        28=>console(d,s,shot),
        29=>road(d,s),
        30=>tach(d,s),
        _=>{}
    }
}

fn enamel(d:&mut Canvas<'_>,r:Rect,radius:f64,colors:&[(f32,&str)]){
    d.c.begin_path();
    d.c.rounded_rect(r.x,r.y,r.width,r.height,radius);
    d.c.fill_linear_gradient(colors,r.x,r.y,r.x,r.bottom());
}

fn circle(d:&mut Canvas<'_>,x:f64,y:f64,r:f64,colors:&[(f32,&str)]){
    d.c.begin_path();
    d.c.arc(x,y,r,0.,TAU);
    d.c.fill_linear_gradient(colors,x,y-r,x,y+r);
}

fn tach(d:&mut Canvas<'_>,s:&Studio){
    let frame=s.frame as usize;
    let peak=s.mix.peaks[frame] as f64;
    let db=20.*peak.max(0.00001).log10();
    let mut needle=0.;
    let mut norm=0.;
    for i in 0..=frame.min(5){
        let w=(-0.54*i as f64).exp();
        needle+=w*s.mix.peaks[frame-i] as f64;
        norm+=w;
    }
    let vu=((20.*(needle/norm).max(0.00001).log10()+42.)/42.).clamp(0.,1.);
    let hot=d.hit(Action::Play,113.,113.,584.,584.);
    let f=|v:f64,r:f64|{
        let a=PI*(0.78+1.44*v);
        (405.+r*a.cos(),405.+r*a.sin())
    };
    circle(d,405.,405.,389.,&[(0.,"#f2dfbe"),(0.27,"#636665"),(0.64,"#15171a"),(0.89,"#8d8a82"),(1.,"#403e3f")]);
    d.dot("#101216",405.,405.,377.);
    circle(d,405.,405.,362.,&[(0.,"#353638"),(0.56,"#192028"),(1.,"#080f16")]);
    for i in 0..=84{
        let col=if i>=72{FIRE}else{CREAM};
        let radius=if i%12==0{269.}else if i%2==0{298.}else{312.};
        d.path(col,&[f(i as f64/84.,radius),f(i as f64/84.,328.)],if i%12==0{7.}else{2.8});
        if i%12==0{
            let (x,y)=f(i as f64/84.,226.);
            d.mid(&(i/2-42).to_string(),x,y,38,col);
        }
    }
    for i in 0..60{
        let col=if i as f64/60.>vu{"#444648"}else if i>48{FIRE}else{MINT};
        d.path(col,&[f(i as f64/60.,347.),f((i as f64+0.69)/60.,347.)],8.);
    }
    d.mid("M A S T E R",405.,297.,20,CREAM);
    d.mid("dBFS",405.,332.,24,CREAM);
    d.rect("#090d10",296.,534.,218.,87.,14.);
    let value=if peak<0.0001{"—".to_owned()}else{format!("{db:+.1}")};
    d.mid(&value,405.,577.,61,MINT);
    d.mid(if s.playing{"PAUSE"}else{"PLAY"},405.,691.,25,if hot{FIRE}else{CREAM});
    d.path("#11171a",&[f(vu,311.),f(vu+0.011,-84.)],18.);
    d.path(FIRE,&[f(vu,318.),f(vu,-82.)],10.);
    d.dot("#121519",405.,408.,51.);
    circle(d,405.,405.,42.,&[(0.,"#adb1ac"),(0.37,"#707477"),(0.82,"#161a20"),(1.,"#524f4e")]);
    d.dot(CARBON,405.,405.,33.);
}

fn console(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    enamel(d,Rect::new(0.,0.,1404.,720.),22.,&[(0.,"#fbf2da"),(0.03,"#ebe3cd"),(0.91,"#d4ccb9"),(1.,"#8f897e")]);
    let gen=s.score["composer"].is_object();
    let title=s.score["title"].as_str().unwrap_or("MONITOR");
    d.label("UZOR",44.,58.,48,CARBON);
    for j in 0..4{
        let x=214.+j as f64*21.;
        d.path([FIRE,"#e09a47","#a7beb0",CARBON][j],&[(x,36.),(x+17.,36.),(x-1.,77.),(x-18.,77.)],0.);
    }
    d.label(if gen{"COMPOSER"}else{"MASTER EQ"},324.,58.,24,CARBON);
    d.rect(CARBON,544.,23.,824.,68.,9.);
    d.label(&clip(title,23),571.,56.,29,MINT);
    d.end(&format!("{}  BPM     /     {:02} · {:02}",s.score["bpm"],1+s.time.step(s.frame)/16,1+s.time.step(s.frame)%16),1340.,56.,27,CREAM);
    d.rect("#323135",28.,110.,1348.,366.,17.);
    d.rect("#10181c",385.,136.,608.,189.,11.);
    for i in 0..=24{d.rect("#203036",404.+23.7*i as f64,150.,1.,157.,0.);}
    for i in 0..=6{d.rect("#203036",404.,150.+26.*i as f64,571.,1.,0.);}
    let bins=s.mix.spectrum(s.frame,s.time.hop());
    for (i,b) in bins.iter().enumerate(){
        let h=(b*150.).max(1.);
        d.rect("#38534e",409.+18.9*i as f64,306.-h,14.,h,0.);
        d.rect("#e2b457",409.+18.9*i as f64,302.-h,14.,3.,0.);
    }
    let wave=s.mix.scope(s.frame,s.time.hop());
    let path:[_;144]=std::array::from_fn(|i|(405.+i as f64*3.97,228.-wave[i]*97.));
    d.path(MINT,&path,3.);
    d.hit(Action::Deck(Op::Focus(27)),385.,136.,608.,189.);
    mount(d,s,shot,Rect::new(34.,117.,346.,346.),30);
    for k in 0..2{
        let x=1096.+k as f64*171.;
        let action=if gen{Op::Engine(k)}else{Op::Dial(k*2+3)};
        let val=if gen{s.engine(k)}else{s.mix.knobs[s.frame as usize][k*2+3]};
        let v=if gen{(val-0.5)/1.1}else{val};
        let hover=d.hit(Action::Deck(action),x-81.,145.,162.,211.);
        let name=if gen{["TONE","DRIVE"][k]}else{["LOW","HIGH"][k]};
        d.mid(name,x,163.,19,CREAM);
        for i in 0..=28{
            let a=PI*(0.72+1.56*i as f64/28.);
            let mark=|r:f64|(x+r*a.cos(),258.+r*a.sin());
            d.path(if (i as f64)<=28.*v{FIRE}else{"#8e9292"},&[mark(66.),mark(if i%7==0{77.}else{72.})],2.7);
        }
        d.dot("#141719",x+2.,263.,60.);
        circle(d,x,258.,60.,&[(0.,"#e7e2d7"),(0.3,"#a39c90"),(0.76,"#4f4b47"),(1.,"#222121")]);
        circle(d,x,258.,52.,&[(0.,"#544f4d"),(1.,CARBON)]);
        let a=PI*(0.72+1.56*v);
        d.path(if hover{FIRE}else{CREAM},&[(x+25.*a.cos(),258.+25.*a.sin()),(x+54.*a.cos(),258.+54.*a.sin())],5.);
        let text=if gen{format!("{val:.2} ×")}else{format!("{:+.1} dB",(v-0.5)*24.)};
        d.mid(&text,x,347.,18,MINT);
    }
    let switch=|d:&mut Canvas<'_>,a:Action,label:&str,x:f64,w:f64,lit:bool|{
        let over=d.hit(a,x,382.,w,61.);
        d.rect("#111418",x-3.,380.,w+6.,68.,6.);
        d.rect(if over{MINT}else if lit{FIRE}else{"#ebdfc4"},x,382.,w,57.,4.);
        d.label(label,x+15.,410.,17,CARBON);
    };
    switch(d,Action::Play,if s.playing{"PAUSE"}else{"PLAY"},387.,110.,true);
    switch(d,Action::Deck(Op::Focus(27)),"NOTES",511.,122.,false);
    switch(d,Action::Deck(Op::Focus(11)),"TIMELINE",647.,128.,false);
    switch(d,Action::Deck(Op::Focus(26)),"STEPS",789.,120.,false);
    if gen{
        switch(d,Action::Deck(Op::Seed),&format!("SEED   {}",s.score["composer"]["seed"]),923.,242.,false);
        switch(d,Action::Deck(Op::Generate),"RESET",1179.,163.,false);
    }else{
        switch(d,Action::Deck(Op::Focus(18)),"WAVE",923.,170.,false);
        switch(d,Action::Deck(Op::Focus(12)),"GALLERY",1107.,235.,false);
    }
    let beat=s.time.step(s.frame) as usize;
    for k in 0..4{
        let y=505.+k as f64*45.;
        let name=s.score["rowLabels"][k].as_str().unwrap_or(TRACKS[k]);
        d.hit(Action::Deck(Op::Voice(k)),37.,y,102.,40.);
        d.label(&clip(name,7).to_uppercase(),47.,y+18.,17,if s.deck.voice==k{FIRE}else{CARBON});
        for j in 0..16{
            let x=151.+75.7*j as f64;
            if gen && beat/16*16+j>=model::list(&s.score["transcription"]["steps"]).len(){
                d.rect("#b1aa9c",x,y,66.,36.,6.);
                continue;
            }
            let on=shot.cells[k][j];
            let hot=d.hit(Action::Pad(k,j),x,y,66.,37.);
            d.rect(EDGE,x,y+2.,66.,36.,6.);
            let cap=if j==beat%16||hot{CREAM}else if on==0{"#77736c"}else{[FIRE,"#f89d51","#83c5bd","#ffcb63"][k]};
            d.rect(cap,x,y,66.,32.,5.);
            if on>0{
                d.rect(CARBON,x+21.,y+if on==2{11.}else{15.},24.,3.,0.);
                if on==2{d.rect(CARBON,x+21.,y+19.,24.,3.,0.);}
            }
            if k==0{
                d.rect(if j==beat%16{FIRE}else{CARBON},x+24.,488.,18.,7.,2.);
            }
        }
    }
}

// Use world distance for all markings, trees and reflectors. Each section
// is projected relative to the tangent at the current vehicle position.
fn road(d:&mut Canvas<'_>,s:&Studio){
    let beat=s.time.beat(s.frame);
    let frame=s.frame as usize;
    let power=s.mix.levels[frame][0] as f64;
    let travel=beat*10.;
    let curve=|x:f64|12.*(x*0.036).sin()+4.*(x*0.064+0.3).sin();
    let tangent=0.432*(travel*0.036).cos()+0.256*(travel*0.064+0.3).cos();
    let origin=curve(travel);
    let horizon=368.+12.*(travel*0.066).sin()-power*2.9;
    let project=|z:f64,offset:f64|{
        let r=758./z;
        (720.+r*(curve(travel+z)-origin-z*tangent+offset),horizon+r*1.52,r)
    };
    d.c.save();
    d.c.begin_path();
    d.c.rect(0.,0.,1440.,810.);
    d.c.clip();
    enamel(d,Rect::new(0.,0.,1440.,475.),0.,&[
        (0.,"#192942"),(0.31,"#735878"),(0.53,"#df7770"),(0.76,"#ffb25d"),(1.,"#fff8cd")
    ]);
    let sun=979.-310.*tangent;
    for i in (0..15).rev(){
        d.c.set_global_alpha(0.026);
        d.dot("#ffe18e",sun,294.,100.+i as f64*12.);
    }
    d.c.set_global_alpha(1.);
    d.dot("#fff7c0",sun,294.,85.+power*1.9);
    for j in 0..4{
        let mut points=vec![(-5.,475.)];
        for i in 0..=210{
            let x=i as f64*7.;
            let u=x/260.+tangent*1.5+travel*(0.0007+j as f64*0.00065)+9.4*j as f64;
            let h=(u*1.92).sin()*34.+(u*4.4).cos()*23.+(u*14.1).sin()*8.+(u*38.).sin()*2.2;
            let peak=if j<2{55.*(u*1.3).cos().abs()}else{0.};
            points.push((x,horizon-37.+j as f64*19.+h-peak));
        }
        points.push((1450.,475.));
        d.path(["#bc6968","#95576a","#553d5c","#31334c"][j],&points,0.);
    }
    enamel(d,Rect::new(0.,horizon+4.,1440.,470.),0.,&[(0.,"#544654"),(0.4,"#3d3743"),(1.,"#151720")]);
    let first=(travel+2.25).floor() as i32;
    // Continuous road ribbons, fog and raised edge markers. Screen-space
    // overscan hides tiny cracks where adjacent polygons meet.
    for i in (first..=first+178).rev(){
        let near=(i as f64-travel).max(1.9);
        let far=(i as f64+1.-travel).max(near+0.001);
        let (x,y,z)=project(near,0.);
        let (x2,y2,z2)=project(far,0.);
        let strip=|d:&mut Canvas<'_>,a:f64,b:f64,c:&str|{
            d.path(c,&[(x2+a*z2,y2-0.8),(x2+b*z2,y2-0.8),(x+b*z,y+0.8),(x+a*z,y+0.8)],0.);
        };
        strip(d,-3.9,3.9,if i%4<2{"#7d5b54"}else{"#785852"});
        strip(d,-3.37,3.37,if i%4<2{"#322e3c"}else{"#34303e"});
        strip(d,-2.36,2.36,if i%4<2{"#383440"}else{"#393542"});
        if i%10<4{strip(d,-0.045,0.045,"#ffdc90");}
        for sign in [-1.,1.]{
            strip(d,3.08*sign,3.16*sign,"#ead1a1");
            strip(d,3.29*sign,3.49*sign,if i%4<2{"#df5435"}else{"#e6c594"});
            if i%2==0{
                let jitter=((i as f64*3.13+sign*3.1).sin()*3718.43).fract().abs();
                let (tx,ty,r)=project(near,sign*(5.2+5.7*jitter));
                let h=r*(4.+4.86*jitter);
                if tx+h<0.||tx-h>1440.{continue;}
                let color=if i%6==0{"#181e2e"}else{"#202536"};
                d.rect(color,tx-r*0.12,ty-h*0.62,0.24*r,h*0.64,0.);
                for layer in 0..4{
                    let t=layer as f64*0.165;
                    let a=h*(0.091+t*0.22);
                    let base=ty-h*(0.63-t);
                    d.path(color,&[(tx-a,base),(tx,ty-h*(1.-t)),(tx+a,base),(tx,base-a*0.19)],0.);
                }
            }
            if i%10==0{
                let (x,y,r)=project(near,sign*3.85);
                d.rect("#ded3b6",x-r*0.062,y-r*0.92,r*0.124,r*0.92,0.);
                d.rect(CARBON,x-r*0.062,y-r*0.84,r*0.124,r*0.25,0.);
                d.rect(if sign<0.{CREAM}else{FIRE},x-r*0.041,y-r*0.78,r*0.082,r*0.105,0.);
            }
        }
        if near>45.{
            d.c.set_global_alpha(((near-45.)/180.).min(0.53));
            strip(d,-4.,4.,"#db8e78");
            d.c.set_global_alpha(1.);
        }
    }
    let at=(s.sample() as f64/48000.*100.).floor() as u32;
    let clock=format!("{:02}:{:02}.{:02}",at/6000,at/100%60,at%100);
    d.rect(CARBON,53.,48.,268.,58.,4.);
    d.rect(FIRE,53.,48.,62.,58.,4.);
    if s.playing{
        for x in [76.,87.]{d.rect(CREAM,x,66.,5.,22.,1.);}
    }else{
        d.path(CREAM,&[(77.,65.),(97.,77.),(77.,89.)],0.);
    }
    d.label(&clock,141.,78.,30,CREAM);
    d.hit(Action::Play,53.,48.,268.,58.);
    let step=s.time.step(s.frame);
    d.rect(CARBON,1132.,48.,254.,58.,4.);
    d.label(&format!("{}  BPM",s.score["bpm"]),1150.,77.,23,CREAM);
    d.end(&format!("{:02} · {:02}",1+step/16,1+step%16),1368.,77.,23,"#ff9764");
    let bins=s.mix.spectrum(s.frame,s.time.hop());
    for (i,v) in bins.into_iter().enumerate(){
        let h=2.+v*58.;
        d.rect(if i<8{FIRE}else if i<22{"#ffc364"}else{CREAM},55.+9.*i as f64,715.-h,6.,h,0.);
    }
    for i in 0..3{d.hit(Action::Deck(Op::Dial(i+3)),54.+90.*i as f64,628.,90.,91.);}
    let r=Rect::new(55.,729.,1330.,33.);
    d.hit(Action::Seek,r.x,r.y,r.width,r.height);
    let end=s.time.frames.saturating_sub(1).max(1);
    let progress=s.frame as f64/end as f64;
    d.rect("#5d5952",55.,742.,1330.,4.,0.);
    d.rect(CREAM,55.,742.,1330.*progress,4.,0.);
    d.rect(FIRE,51.+1330.*progress,733.,8.,22.,1.);
    for i in 0..4{
        d.rect(if i==step/4%4{FIRE}else{CREAM},1238.+37.*i as f64,698.,30.,17.,1.);
    }
    d.c.restore();
}
