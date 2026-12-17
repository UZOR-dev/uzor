//! Director mounts the live programme and edits its top-level shot list.
//! Form is a separate addressable surface around the same generated object.
use super::*;
use super::super::{direction,deck};
use serde_json::Value;

const NIGHT:&str="#0d1114";
const PANE:&str="#161d21";
const MUTED:&str="#9daeb5";
const PAPER:&str="#edf1ec";
const ACCENT:&str="#ff784c";
const MINT:&str="#b9efd8";
const TINT:[&str;5]=[MINT,"#a4b8ff","#ffc497","#f8b2bc","#d7baff"];

fn header(d:&mut Canvas<'_>,s:&Studio,label:&str){
    d.rect(NIGHT,0.,0.,1440.,810.,0.);
    for i in 0..3{
        let x=32.+i as f64*12.;
        d.path(ACCENT,&[(x,57.),(x+10.,26.),(x+17.,26.),(x+7.,57.)],0.);
    }
    d.label(label,96.,42.,29,PAPER);
    let stamp=format!("F {:04}    /    {:04}",s.frame,s.time.frames);
    d.end(&stamp,865.,43.,17,MUTED);
    for (i,(id,name)) in [(46,"Director"),(45,"Form"),(42,"Pads"),(43,"Keys")].into_iter().enumerate(){
        key(d,Op::Focus(id),name,901.+i as f64*96.,23.,87.,38.,MINT,s.deck.focus==Some(id));
    }
    button(d,Action::Play,if s.playing{"Pause"}else{"Play"},1289.,23.,119.,38.,ACCENT,true);
    d.rect("#334047",30.,82.,1378.,1.,0.);
}

fn rail(d:&mut Canvas<'_>,s:&Studio,k:usize,x:f64,y:f64,w:f64,h:f64){
    let high=d.hit(Action::Deck(Op::Live(k)),x,y,w,h);
    let val=s.live_param(k);
    let col=if high{ACCENT}else{MINT};
    let u=x+w/2.;
    d.rect("#243138",x,y,w,h,7.);
    d.rect("#0c1012",u-4.,y+13.,8.,h-26.,4.);
    for j in 0..17{
        let len=if j%4==0{16.}else{9.};
        d.rect("#7b8b94",x+7.,y+13.+(h-26.)*j as f64/16.,len,1.,0.);
    }
    let at=y+13.+(h-26.)*(1.-val);
    d.rect(col,x+5.,at-6.,w-10.,12.,3.);
    d.rect(NIGHT,x+10.,at-1.,w-20.,2.,0.);
}

fn curve(d:&mut Canvas<'_>,s:&Studio,points:&[direction::Anchor]){
    let at=direction::cursor(s);
    d.rect(NIGHT,1035.,441.,160.,170.,4.);
    let outline:Vec<_>=tide::outline("curve",points).iter()
        .map(|(x,y)|(1115.+x*65.,526.+y*65.)).collect();
    d.path(MINT,&outline,1.8);
    for (i,p) in points.iter().enumerate(){
        let (x,y)=(1115.+p[0]*65.,526.+p[1]*65.);
        let hot=d.hit(Action::Deck(Op::Point(i)),x-9.,y-9.,18.,18.);
        d.dot(if i==at{ACCENT}else if hot{MINT}else{PAPER},x,y,if i==at{7.}else{4.});
    }
    d.label(&format!("POINT {:02}   /   {:02}",at+1,points.len()),1037.,629.,13,MUTED);
    for k in 0..4{
        let x=1213.+k as f64*45.;
        let over=d.hit(Action::Deck(Op::Axis(k)),x,456.,35.,147.);
        d.label(["X","Y","Z","R"][k],x+12.,439.,16,TINT[k]);
        d.rect(NIGHT,x,456.,35.,147.,4.);
        d.rect("#405059",x+16.,463.,3.,133.,1.);
        let y=596.-133.*direction::axis(s,k);
        d.rect(if over{ACCENT}else{TINT[k]},x+3.,y-6.,29.,12.,3.);
        d.label(&format!("{:.2}",points[at][k]),x-1.,626.,13,PAPER);
    }
}

pub(super) fn form(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    header(d,s,"Form   /   Object generator");
    let rect=Rect::new(32.,109.,960.,540.);
    mount(d,s,shot,rect,44);
    d.rect(PANE,1011.,109.,397.,540.,8.);
    d.label("SURFACE",1035.,143.,16,MUTED);
    if let Some(i)=direction::active(s){
        let local=direction::local(s).is_some();
        let name=if local{format!("SHOT {:02}",i+1)}else{"GLOBAL".to_string()};
        key(d,Op::Cue(i,5),&name,1140.,125.,117.,36.,MINT,local);
    }
    let custom=direction::setting(s,0)=="curve";
    key(d,Op::Path,if custom{"Reset path"}else{"Draw curve"},1267.,125.,117.,36.,PAPER,false);
    for (k,name) in ["Contour","Finish","Lighting","Scale"].into_iter().enumerate(){
        let y=176.+58.*k as f64;
        d.label(name,1035.,y+21.,17,PAPER);
        let label=direction::setting(s,k);
        let hot=d.hit(Action::Deck(Op::Form(k)),1140.,y,244.,42.);
        d.rect(if hot{MINT}else{"#25323a"},1140.,y,244.,42.,5.);
        d.label(&label.to_uppercase(),1156.,y+21.,16,if hot{NIGHT}else{TINT[k]});
        d.end(">",1366.,y+21.,19,if hot{NIGHT}else{MUTED});
    }
    d.rect("#344149",1035.,415.,348.,1.,0.);
    let points=direction::preview(s);
    if custom{curve(d,s,&points);}
    else{for (i,k) in [8,9].into_iter().enumerate(){
        let x=1035.+180.*i as f64;
        rail(d,s,k,x,443.,65.,176.);
        d.label(["Orbit","Energy"][i],x+79.,470.,15,MUTED);
        d.label(&format!("{:02}%",(s.live_param(k)*100.).round()),x+79.,502.,22,PAPER);
    }}
    d.label("GEOMETRY",34.,688.,14,MUTED);
    for (i,&shape) in direction::OPTIONS[0].iter().enumerate(){
        let x=35.+i as f64*160.;
        let y=719.;
        let line=tide::outline(shape,&points);
        let active=shape==direction::setting(s,0);
        let a=Action::Deck(Op::Shape(i));
        let hot=d.hit(a,x,y,148.,64.);
        d.rect(if active{MINT}else if hot{"#3b4951"}else{PANE},x,y,148.,64.,6.);
        let col=if active{NIGHT}else{PAPER};
        let profile:Vec<_>=line.iter().map(|p|(x+37.+p.0*21.,y+32.+p.1*21.)).collect();
        d.path(col,&profile,2.4);
        d.label(shape,x+65.,y+32.,18,col);
    }
    d.label("MASTER",1012.,688.,14,MUTED);
    timeline(d,s,1012.,719.,396.,64.);
}

fn timeline(d:&mut Canvas<'_>,s:&Studio,x:f64,y:f64,w:f64,h:f64){
    d.hit(Action::Seek,x,y,w,h);
    d.rect(PANE,x,y,w,h,4.);
    let mid=y+h/2.;
    let n=(w/3.) as usize;
    let size=s.mix.peaks.len();
    for j in 0..n{
        let a=j*size/n;
        let b=((j+1)*size/n).max(a+1).min(size);
        let v=s.mix.peaks[a..b].iter().copied().fold(0.,f32::max);
        let l=(v.min(1.) as f64*h*0.46).max(1.);
        d.rect(if a<=s.frame as usize{MINT}else{"#556d79"},x+3.*j as f64,mid-l,1.9,2.*l,0.);
    }
    let pos=x+w*s.frame as f64/(s.time.frames-1).max(1) as f64;
    d.rect(ACCENT,pos-1.,y,2.,h,0.);
}

fn contains_director(node:&Value)->bool{
    node["feed"]=="desk/director"||model::list(&node["children"]).iter().any(contains_director)
}

pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    header(d,s,"Director   /   Shot list");
    let spec=&s.score["director"];
    let rows=model::list(&s.score["stage"]["children"]);
    let active=direction::active(s);
    let start=active.unwrap_or(0).saturating_sub(3).min(rows.len().saturating_sub(7));
    d.rect(PANE,32.,105.,848.,477.,0.);
    let stage=&s.score["stage"];
    // A programme can contain its own director. Stop the recursive monitor
    // at a real instrument and keep its controls connected.
    let route=if stage.is_object()&&!contains_director(stage){deck::ROOT}else{43};
    mount(d,s,shot,Rect::new(32.,105.,848.,477.),route);
    d.label("CUES",905.,124.,15,MUTED);
    d.end(&format!("{}  /  {:02} shots",spec["batch"].as_str().unwrap_or("Studio"),rows.len()),1406.,124.,15,MUTED);
    if rows.is_empty(){
        d.label("Add stage children via studio/layout",906.,174.,18,PAPER);
    }
    for (i,v) in rows.iter().enumerate().skip(start).take(7){
        let y=146.+(i-start) as f64*64.;
        let col=TINT[i%TINT.len()];
        let sel=Some(i)==active;
        d.rect(if sel{"#2b363a"}else{PANE},902.,y,506.,59.,4.);
        d.rect(if sel{ACCENT}else{col},902.,y,4.,59.,1.);
        let label=v["caption"].as_str().or_else(||v["id"].as_str()).unwrap_or("Shot");
        let on=d.hit(Action::Deck(Op::Cue(i,0)),910.,y,194.,59.);
        d.label(&clip(label,18),920.,y+18.,15,if on{ACCENT}else{PAPER});
        let beat=v["beats"][0].as_f64().unwrap_or(0.);
        d.label(&format!("{:02}    F {:03}    {beat:.2}",i+1,s.time.frame(beat)),920.,y+41.,13,MUTED);
        if let Some(name)=v["feed"].as_str(){
            let name=name.rsplit('/').next().unwrap_or("feed");
            key(d,Op::Cue(i,1),&clip(name,12),1106.,y+10.,108.,38.,col,false);
        }else{d.mid(if v.get("card").is_some(){"card"}else{"group"},1160.,y+29.,14,MUTED);}
        key(d,Op::Cue(i,2),v["fx"].as_str().unwrap_or("clean"),1222.,y+10.,79.,38.,col,false);
        if direction::adjoining(rows,i){
            for k in 0..2{
                key(d,Op::Cue(i,3+k),["−","+"][k],1310.+k as f64*48.,y+10.,41.,38.,PAPER,false);
            }
        }
    }
    let name=s.score["title"].as_str().unwrap_or("Studio");
    d.label(&clip(name,31),32.,622.,23,PAPER);
    let route=spec["route"].as_str().unwrap_or("manual");
    d.end(&format!("{}   /   {} BPM",clip(route,20).to_uppercase(),s.score["bpm"]),879.,622.,15,MINT);
    d.label("I   SHOTS      O   FORM      U   PADS      Y   KEYS",905.,622.,15,MUTED);
    timeline(d,s,32.,660.,1376.,71.);
    for (i,row) in rows.iter().enumerate(){
        let x=|end:usize|32.+1376.*s.time.frame(row["beats"][end].as_f64().unwrap_or(if end==0{0.}else{s.time.beats as f64})).min(s.time.frames) as f64/s.time.frames as f64;
        let (a,b)=(x(0),x(1));
        if b<=a+3.{continue;}
        let hit=d.hit(Action::Deck(Op::Cue(i,0)),a,740.,b-a-2.,40.);
        let color=if hit||active==Some(i){ACCENT}else{TINT[i%TINT.len()]};
        d.rect(color,a,740.,b-a-2.,40.,3.);
        if b>a+34.{d.label(&format!("{:02}",i+1),a+9.,760.,14,NIGHT);}
    }
}
