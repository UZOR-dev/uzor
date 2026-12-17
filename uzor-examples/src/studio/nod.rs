//! Split-screen call and response. The performer is an indexed sticker on
//! the programme. This leaf is playable without any imported media.
use super::*;
use std::f64::consts::TAU;
const INK:&str="#17111f";
const CREAM:&str="#fff7db";
const LIME:&str="#c1fb42";
const PINK:&str="#ff6383";
const SKY:&str="#9ad0ff";

fn rim(d:&mut Canvas<'_>,c:&str,x:f64,y:f64,w:f64,h:f64,r:f64){
    d.rect(INK,x-5.,y-5.,w+10.,h+15.,r+4.);
    d.rect(c,x,y,w,h,r);
}
fn paw(d:&mut Canvas<'_>,x:f64,y:f64,lean:f64,bend:f64){
    let curve=|r:f64|->Vec<_>{
        let mut p=Vec::new();
        for sign in [-1.,1.]{
            for i in 0..=23{
                let u=if sign<0.{i as f64/23.}else{1.-i as f64/23.};
                p.push((x+lean*u+bend*(u*std::f64::consts::PI).sin()+r*sign,y+(900.-y)*u));
            }
        }
        p
    };
    d.path(INK,&curve(60.),0.);
    d.path(CREAM,&curve(53.),0.);
    for dy in [65.,86.,107.]{
        let u=dy/(900.-y);let px=x+lean*u+bend*(u*std::f64::consts::PI).sin();
        d.path("#dd915d",&[(px-52.,y+dy),(px+24.,y+dy-6.),(px-52.,y+dy+13.)],0.);
    }
    for i in -1..=1{
        let cx=x+i as f64*38.;
        let cy=y+(i as f64).abs()*16.;
        d.dot(INK,cx,cy,34.);
    }
    d.dot(INK,x,y+35.,60.);
    d.dot(CREAM,x,y+35.,53.);
    for i in -1..=1{d.dot(CREAM,x+i as f64*38.,y+(i as f64).abs()*16.,27.);}
    for i in [-1.,1.]{d.path(INK,&[(x+i*19.,y-3.),(x+i*16.,y+15.)],3.);}
}

fn headline(d:&mut Canvas<'_>,line:&str,x:f64,y:f64,size:i32,color:&str){
    for i in 0..10{
        let a=i as f64*TAU/10.;
        d.mid(line,x+6.*a.cos(),y+5.+6.*a.sin(),size,INK);
    }
    d.mid(line,x,y,size,color);
}
pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    let b=s.time.beat(s.frame);
    let freeze=(10.25..11.5).contains(&b);
    let solo=(8.0..12.).contains(&b);
    let hit=s.mix.levels[s.frame as usize][0] as f64;
    let bass=s.mix.levels[s.frame as usize][1] as f64;
    let step=s.time.step(s.frame) as usize%16;
    let colour=if freeze{"#aeafba"}else if b<8.{LIME}else if b<12.{"#f0abfa"}else{"#68f3de"};
    d.rect(if freeze{"#66657a"}else{"#ff7853"},0.,0.,1440.,810.,0.);
    d.rect(colour,741.,0.,700.,810.,0.);
    for i in 0..17{
        let a=TAU*(i as f64/17.+b*0.003);
        let point=|u:f64|(1101.+790.*u.cos(),395.+790.*u.sin());
        d.path(if freeze{"#d6d5dc"}else if b<8.{"#daff86"}else if b<12.{"#f6c6fb"}else{"#5be5d2"},
            &[(1101.,395.),point(a),point(a+0.151)],0.);
    }
    d.rect(INK,728.,0.,14.,810.,0.);
    for i in 0..22{
        let x=(i%11) as f64*73.;
        let y=if i<11{32.}else{774.};
        d.path("#fae29c",&[(x,y),(x+18.,y+14.),(x+32.,y)],4.);
    }
    let subtitle=if b<4.{"ЕСТЬ БАС?"}else if b<8.{"ЕСТЬ."}else if b<10.25{"БЕЗ БАСА!"}
        else if b<11.5{"…"}else if b<12.{"мяу?"}else if b<18.{"ВОТ ТАК!"}else if b<19.{"ВСЁ?"}else{"ЕЩЁ!"};
    let size=if freeze{146}else{93};
    headline(d,subtitle,367.,100.-hit*12.,size,CREAM);
    rim(d,CREAM,78.,214.,578.,446.,32.);
    d.rect(INK,105.,239.,526.,99.,13.);
    let lamp=if solo{PINK}else{LIME};
    let waveform=s.mix.scope(s.frame,s.time.hop());
    for i in 0..53{
        let x=118.+9.5*i as f64;
        let h=(waveform[2*i].abs()*89.).min(37.)+1.;
        d.rect(lamp,x,288.-h,5.,2.*h,2.);
    }
    let mut at=[(0.,0.);2];
    for k in 0..2{
        let x=233.+k as f64*269.;
        let level=if freeze||s.score["mute"][CHANNELS[k]]==true{0.}else{
            (s.mix.levels[s.frame as usize][k] as f64*4.6).clamp(0.,1.)
        };
        let hot=d.hit(Action::Deck(Op::Mute(k)),x-123.,353.,246.,244.);
        let y=475.+level*23.;
        d.dot(INK,x,492.,123.);
        d.dot(if k==0{"#da425a"}else{"#246cbe"},x,491.,113.);
        d.dot(INK,x,y,115.);
        d.dot(if hot||level>0.63{CREAM}else{[PINK,SKY][k]},x,y,107.);
        d.dot(INK,x,y,83.);
        d.dot(if level>0.34{LIME}else{CREAM},x,y,80.);
        d.mid(if s.score["mute"][CHANNELS[k]]==true{"OFF"}else{["DRUMS","BASS"][k]},x,y-8.,36,INK);
        at[k]=(x+17.*(b*2.+3.*k as f64).sin(),y+102.-level*121.);
    }
    for j in 0..16{
        let x=101.+33.5*j as f64;
        let hot=d.hit(Action::Pad(1,j),x,602.,31.,46.);
        d.rect(if hot||step==j{PINK}else if shot.cells[1][j]!=0{INK}else{"#c0b9a2"},x,611.,27.,24.,4.);
    }
    paw(d,at[0].0,at[0].1,-105.,-25.);
    paw(d,at[1].0,at[1].1,104.,37.);
    let mut shift=if s.strip.is_some(){0.}else{23.*(b*std::f64::consts::PI).sin()};
    if freeze{shift=0.;}
    // An empty slot doubles as a turntable when media is absent.
    if s.strip.is_none(){
        d.dot(INK,1100.,426.+shift,271.);d.dot(PINK,1100.,426.+shift,131.);
        d.dot(INK,1100.,426.+shift,20.);
        for j in 0..36{
            let a=TAU*(j as f64/36.+b/4.);
            d.path(CREAM,&[(1100.+172.*a.cos(),426.+shift+172.*a.sin()),(1100.+234.*a.cos(),426.+shift+234.*a.sin())],2.);
        }
    }
    if s.strip.is_some(){d.rect(INK,742.,101.,698.,11.,0.);}
    let on=d.hit(Action::Play,803.,24.,267.,65.);
    rim(d,if on{LIME}else{CREAM},807.,29.,259.,53.,24.);
    d.mid(if s.playing{"II   ON AIR"}else{">   ON AIR"},937.,55.,27,INK);
    d.rect(INK,1130.,35.,237.,42.,16.);
    for i in 0..15{
        d.rect(if (i as f64)<bass*32.+1.{colour}else{"#544d5b"},1145.+i as f64*14.,45.,9.,22.,1.);
    }
    if (11.5..12.).contains(&b){headline(d,"?!",1302.,161.,92,PINK);}
}
