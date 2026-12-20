//! Native panels. Every item registers the same action whether rendered
//! alone, on the production desk or inside a moving stage slot.
use super::{Action,Studio,Shot,CHANNELS,TRACKS,deck::{Canvas,mount,Op},sound::BINS,model};
use uzor::{Rect,ui::widgets::universal::performance::{Ink,dial,envelope}};
#[path="media_desk.rs"]
pub(super) mod media_desk;
#[path="timeline.rs"]
pub(super) mod timeline;
#[path="gallery.rs"]
mod gallery;
#[path="sample.rs"]
mod sample;
#[path="performance.rs"]
mod performance;
#[path="racing.rs"]
mod racing;
#[path="booth.rs"]
mod booth;
#[path="dimension.rs"]
mod dimension;
#[path="transducer.rs"]
mod transducer;
#[path="orbit_call.rs"]
mod orbit_call;
#[path="misprint.rs"]
mod misprint;
#[path="atelier.rs"]
mod atelier;
#[path="tide.rs"]
mod tide;
#[path="director.rs"]
mod director;
#[path="blue.rs"]
mod blue;
#[path="dust.rs"]
mod dust;
#[path="spring.rs"]
mod spring;
#[path="radio.rs"] mod radio;
#[path="cinder.rs"]
mod cinder;
#[path="nod.rs"]
mod nod;
#[path="glass.rs"]
mod glass;
#[path="camera_desk.rs"]
mod camera_desk;
#[cfg(all(feature="studio-urx",not(target_arch="wasm32")))]
#[path="venue_gpu.rs"]
mod venue_gpu;

pub(super) fn mechanism(s:&Studio)->serde_json::Value{if super::stagecraft::venue(s)==56{cinder::velodrome::report(s)}else if super::stagecraft::venue(s)==54{cinder::cards::report(s)}else{cinder::report(s)}}

const BASE:&str="#0b0e14";
const CARD:&str="#191e28";
const FIELD:&str="#10141d";
const EDGE:&str="#323b4b";
const TEXT:&str="#f0f3f5";
const DIM:&str="#97a6bc";
const JADE:&str="#71e7bb";
const RED:&str="#ff906b";
const LILAC:&str="#c1a0ff";
const GOLD:&str="#ffd28b";
const BLUE:&str="#78baf6";
const INKS:[&str;5]=[RED,GOLD,JADE,LILAC,BLUE];
const LANE_X:f64=171.;
const LANE_W:f64=588.;
fn ink(color:&str)->Ink<'_>{Ink{track:BASE,idle:"#50596b",signal:color,cursor:TEXT}}
fn clip(s:&str,len:usize)->String{
    if s.chars().count()<=len{return s.into();}
    s.chars().take(len.saturating_sub(1)).chain(['…']).collect()
}
fn button(d:&mut Canvas<'_>,a:Action,label:&str,x:f64,y:f64,w:f64,h:f64,color:&str,active:bool){
    let over=d.hit(a,x,y,w,h);
    d.rect(if active{color}else if over{"#435169"}else{"#28303f"},x,y,w,h,4.);
    d.mid(label,x+w/2.,y+h/2.,if h<23.{12}else{14},if active{BASE}else{color});
}
fn key(d:&mut Canvas<'_>,op:Op,label:&str,x:f64,y:f64,w:f64,h:f64,col:&str,on:bool){
    button(d,Action::Deck(op),label,x,y,w,h,col,on);
}
fn focus(d:&mut Canvas<'_>,id:usize,x:f64,y:f64){
    let over=d.hit(Action::Deck(Op::Focus(id)),x-5.,y-4.,26.,24.);
    let c=if over{TEXT}else{DIM};
    d.path(c,&[(x,y+6.),(x,y),(x+6.,y)],1.5);
    d.path(c,&[(x+8.,y+14.),(x+14.,y+14.),(x+14.,y+8.)],1.5);
}
fn title(d:&mut Canvas<'_>,label:&str,x:f64,y:f64,color:&str){
    d.rect(color,x,y-7.,3.,14.,1.);
    d.label(label,x+11.,y,14,TEXT);
}
pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot,id:usize){
    let (w,h)=super::deck::SIZES[id];
    let card=|d:&mut Canvas<'_>|d.rect(CARD,0.,0.,w as f64,h as f64,10.);
    let mut slot=|i:usize,x:f64,y:f64|{
        let (w,h)=super::deck::SIZES[i];
        mount(d,s,shot,Rect::new(x,y,w as f64,h as f64),i);
    };
    match id{
        0=>{slot(1,0.,0.);slot(6,876.,0.);}
        1=>{slot(2,0.,0.);slot(3,556.,0.);slot(4,0.,318.);slot(5,0.,468.);}
        6=>{slot(7,0.,0.);slot(8,0.,240.);slot(9,0.,466.);}
        2=>{
            if let Some(reel)=&s.reel{
                let ids=reel.draw(d.c,s.frame,s.time.fps,Rect::new(0.,0.,544.,306.));
                d.geometry.get_or_insert_with(Vec::new).extend(ids);
            }else{
                card(d);
                d.label("MASTER",24.,30.,16,JADE);
                d.end(&format!("{:02} / {:02}",s.time.step(s.frame)/16+1,s.time.beats/4),522.,30.,16,DIM);
                let samples=s.mix.scope(s.frame,s.time.hop());
                for j in 0..15{
                    let points=samples.iter().enumerate().map(|(i,v)|{
                        (20.+504.*i as f64/143.,77.+10.*j as f64+v*93.*(0.7+j as f64/25.))
                    }).collect::<Vec<_>>();
                    d.path(INKS[j/3],&points,1.3);
                }
                uzor::ui::widgets::universal::performance::wave(d.c,Rect::new(22.,256.,500.,30.),ink(JADE),
                    &s.mix.peaks,s.frame as f64/s.time.frames as f64);
            }
        }
        3=>{card(d);tools(d,s,shot);}
        4=>{card(d);strip(d,s);}
        5=>{card(d);tracks(d,s,shot);}
        7=>synth(d,s),
        8=>{card(d);roll(d,s);}
        9=>{card(d);pads(d,s,shot);}
        10=>bank(d,s,shot),
        11=>timeline::draw(d,s,shot),
        12..=17|20|21=>gallery::draw(d,s,shot,id),
        18=>sample::draw(d,s,shot),
        19=>sample::kit(d,s),
        22..=26=>performance::draw(d,s,shot,id),
        27=>performance::analysis(d,s,shot),
        28..=30=>racing::draw(d,s,shot,id),
        31..=34=>booth::draw(d,s,shot,id),
        35..=38=>dimension::draw(d,s,shot,id),
        39=>transducer::draw(d,s,shot),
        40=>orbit_call::draw(d,s,shot),
        41=>misprint::draw(d,s,shot),
        42=>atelier::pads(d,s,shot),
        43=>atelier::synth(d,s,shot),
        44=>tide::draw(d,s,shot),
        45=>director::form(d,s,shot),
        46=>director::draw(d,s,shot),
        47..=52|54=>camera_desk::view(d,s,shot,id),
        53=>camera_desk::panel(d,s,shot),
        55=>media_desk::draw(d,s),
        56..=61=>cinder::velodrome::draw(d,s,shot,id),
        62=>radio::draw(d,s,shot),
        63=>super::paint::screen(d,s,shot,Some(64)),
        64=>radio::input(d,s,shot),
        65=>radio::desk(d,s),
        66=>radio::call(d,s,shot),
        67=>radio::scene(d,s),
        68=>radio::pair(d,s),
        69=>radio::tracking(d,s),
        70=>radio::performance(d,s),
        71=>super::sound_desk::draw(d,s),
        _=>{}
    }
}

fn tools(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    title(d,"TRANSPORT",15.,21.,RED);
    key(d,Op::Focus(2),"Monitor",167.,9.,87.,24.,DIM,false);
    focus(d,3,277.,14.);
    let f=s.frame;
    let rate=s.time.fps;
    d.label(&format!("{:02}:{:02}.{:02}",f/rate/60,f/rate%60,f%rate),14.,62.,36,TEXT);
    d.end(&format!("F  {f:04}"),292.,54.,15,JADE);
    d.end(&format!("{rate} FPS"),292.,74.,12,DIM);
    d.rect(EDGE,15.,93.,278.,1.,0.);
    if let Some(reel)=&s.reel{
        let selected=&reel.film.clips[reel.selected];
        d.label(&clip(&selected.id,17),16.,114.,16,GOLD);
        d.end(&format!("{} – {}",selected.span[0],selected.span[1]-1),292.,114.,14,DIM);
        let source=selected.source.as_deref().unwrap_or("Title");
        let at=selected.at(f).map_or("off air".to_owned(),|p|format!("frame {}",p.source_frame));
        d.label(&format!("{}   /   {at}",clip(source,14)),16.,137.,13,DIM);
        for (i,(a,name)) in [(Action::Split,"Split"),(Action::Join,"Join"),(Action::Freeze,"Hold")].into_iter().enumerate(){
            button(d,a,name,15.+i as f64*95.,156.,88.,30.,TEXT,false);
        }
        for (i,(a,name)) in [(Action::Earlier,"Slip −"),(Action::Later,"Slip +"),
            (Action::Deck(Op::Shift(-1)),"Move −"),(Action::Deck(Op::Shift(1)),"Move +")].into_iter().enumerate(){
            button(d,a,name,15.+i as f64*71.,193.,65.,28.,DIM,false);
        }
    }else{
        title(d,"MIX",16.,118.,JADE);
        for (k,name) in CHANNELS.iter().enumerate(){
            let x=18.+k as f64*56.;
            d.mid(name,x+23.,144.,12,INKS[k]);
            let r=Rect::new(x,155.,46.,63.);
            d.hit(Action::Fader(k),r.x,r.y,r.width,r.height);
            uzor::ui::widgets::universal::performance::fader(d.c,r,ink(INKS[k]),shot.trims[k]/2.,s.mix.levels[f as usize][k] as f64);
        }
    }
    d.rect(EDGE,15.,233.,278.,1.,0.);
    if timeline::compact(d,s){return;}
    let g=s.time.step(f);
    d.label(&format!("BAR {:02}   /   {:02}",g/16+1,g%16+1),16.,256.,14,TEXT);
    if s.score.get("composer").is_some(){
        key(d,Op::Focus(28),"Composer",174.,243.,119.,26.,JADE,false);
    }else if !s.imported{
        let voice=s.score["music"].as_str().unwrap_or("Starter");
        button(d,Action::Music,&format!("{voice}    ›"),174.,243.,119.,26.,JADE,false);
    }
    for i in 0..16{
        let x=16.+i as f64*17.5;
        let over=d.hit(Action::Deck(Op::Step(i)),x,275.,16.,20.);
        d.rect(if i==g as usize%16{JADE}else if over{TEXT}else if i%4==0{"#788498"}else{EDGE},x,278.,14.,12.,2.);
    }
}

fn strip(d:&mut Canvas<'_>,s:&Studio){
    let win=s.deck.window(s);
    title(d,"FILMSTRIP",14.,19.,RED);
    d.label(&format!("{} – {}   /   {}",win.first,win.first+win.count-1,s.time.frames),134.,19.,13,DIM);
    let shown=|f|win.first<=f&&f<win.first+win.count;
    key(d,Op::Focus(1),"Cut",543.,7.,66.,24.,DIM,false);
    key(d,Op::Zoom,["Full take","4 sec","1 sec","Frames"][s.deck.zoom],618.,7.,103.,24.,JADE,s.deck.zoom>0);
    focus(d,4,834.,12.);
    d.end(&format!("× {}",(s.time.frames as f64/win.count as f64).round() as u32),807.,19.,13,DIM);
    let r=Rect::new(LANE_X,38.,LANE_W,58.);
    d.rect(BASE,r.x,r.y,r.width,r.height,4.);
    for (i,(n,name)) in [(-1,"Earlier"),(0,"Start"),(1,"Later")].into_iter().enumerate(){
        key(d,Op::Page(n),name,770.,38.+32.*i as f64,80.,27.,DIM,false);
    }
    if let Some(reel)=&s.reel{
        d.rect(RED,14.,38.,146.,84.,3.);
        reel.draw(d.c,s.frame,s.time.fps,Rect::new(16.,40.,142.,80.));
        d.rect(BASE,18.,101.,62.,17.,2.);
        d.label(&format!("F  {:04}",s.frame),23.,109.,12,TEXT);
        win.strip(d.c,r,if s.deck.zoom==3{8}else{6},|c,cell,a,b|{
            let f=a+(b-a)/2;
            if reel.thumbnail(c,cell,f,s.time.fps).is_err(){c.set_fill_color("#be5447");c.fill_rect(cell.x,cell.y,cell.width,3.);}
            c.set_fill_color("#0a0c12");c.fill_rect(cell.x+3.,cell.bottom()-17.,42.,15.);
            c.set_font("11px Inter");c.set_text_align(uzor::render::TextAlign::Left);
            c.set_text_baseline(uzor::render::TextBaseline::Middle);
            c.set_fill_color(TEXT);c.fill_text(&format!("{f:04}"),cell.x+6.,cell.bottom()-9.);
        });
        let mut rows=vec![];
        for (i,clip) in reel.film.clips.iter().enumerate(){
            let a=clip.span[0].max(win.first);
            let b=clip.span[1].min(win.first+win.count);
            if b<=a{continue;}
            if clip.source.is_none()&&i!=reel.selected{continue;}
            let dx=r.width/win.count as f64;
            let x=r.x+(a-win.first) as f64*dx;
            let width=(b-a) as f64*dx;
            let w=(width-2.).max(1.);
            let row=rows.iter().position(|&end|end<=a).unwrap_or(rows.len());
            if row>=2{continue;}
            if row==rows.len(){rows.push(b);}else{rows[row]=b;}
            let y=99.+row as f64*17.;
            let over=d.hit(Action::Clip(i),x,y,width,15.);
            let selected=reel.selected==i;
            d.rect(if selected{GOLD}else if over{"#647185"}else{"#354154"},x,y,w,15.,3.);
            if w>40.{d.label(&clip_label(&clip.id,w),x+5.,y+7.,11,if selected{BASE}else{TEXT});}
        }
    }else{
        let levels=&s.mix.peaks[win.first as usize..(win.first+win.count) as usize];
        uzor::ui::widgets::universal::performance::wave(d.c,r,ink(JADE),levels,win.position(s.frame));
        d.label("MASTER",16.,64.,16,TEXT);
        d.label("48 kHz stereo",16.,86.,13,DIM);
    }
    d.hit(Action::Deck(Op::Scrub),r.x,r.y,r.width,r.height);
    timeline::selection(d,s,super::Lane::Picture,r);
    if shown(s.frame){
        let x=r.x+r.width*win.position(s.frame);
        d.rect(RED,x-1.,34.,2.,99.,0.);
        d.path(RED,&[(x-5.,34.),(x+5.,34.),(x,42.)],0.);
    }
}
fn clip_label(id:&str,width:f64)->String{clip(id,((width-10.)/7.) as usize)}

fn tracks(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    let win=s.deck.window(s);
    let k=s.deck.channel;
    let [a,b]=model::region(&s.score,&s.time,k);
    title(d,"AUDIO",14.,21.,JADE);
    d.label(&format!("{}   /   {} – {}",CHANNELS[k].to_uppercase(),a,b-1),110.,21.,14,INKS[k]);
    key(d,Op::In,"Set in",545.,8.,80.,25.,TEXT,false);
    key(d,Op::Out,"Set out",632.,8.,80.,25.,TEXT,false);
    key(d,Op::Whole,"Restore",719.,8.,89.,25.,DIM,false);
    focus(d,5,834.,14.);
    let (x,w)=(LANE_X,LANE_W);
    for (i,name) in CHANNELS.iter().enumerate(){
        let y=42.+41.*i as f64;
        let color=INKS[i];
        let solo=s.score["solo"]==*name;
        let mute=s.score["mute"][name]==true;
        let quiet=mute||(!s.score["solo"].is_null()&&!solo);
        d.rect(if i==k{"#273040"}else{FIELD},12.,y,840.,38.,4.);
        if i==k{d.rect(color,12.,y+4.,3.,30.,1.);}
        d.hit(Action::Deck(Op::Region(i)),15.,y,80.,38.);
        d.label(&name.to_uppercase(),23.,y+19.,13,color);
        key(d,Op::Mute(i),"M",95.,y+7.,29.,24.,RED,mute);
        key(d,Op::Solo(i),"S",129.,y+7.,29.,24.,GOLD,solo);
        let r=Rect::new(x,y+3.,w,32.);
        d.hit(Action::Deck(Op::Row(i)),x,y,w,38.);
        let first=win.first as usize*BINS;
        let peaks=&s.mix.traces[i][first..first+win.count as usize*BINS];
        envelope(d.c,r,ink(if quiet{"#4d586e"}else{color}),peaks,if i==0{1.7}else{3.6});
        timeline::seams(d,s,i,r);
        timeline::selection(d,s,super::Lane::Audio(i),r);
        if i==k{
            for (end,at) in [(false,a),(true,b)]{
                if at<win.first||at>win.first+win.count{continue;}
                let edge=x+(at-win.first) as f64*w/win.count as f64;
                let hot=d.hit(Action::Deck(Op::Edge(i,end)),edge-5.,y,10.,38.);
                let edge=match s.drag{
                    Some((Action::Deck(Op::Edge(j,e)),u)) if e==end&&j==i=>x+w*u,_=>edge
                };
                let c=if hot{TEXT}else{color};
                d.rect(c,edge-1.,y+1.,2.,36.,0.);
                d.rect(c,edge-3.5,y+9.,7.,20.,2.);
                d.rect(BASE,edge-1.,y+14.,2.,10.,0.);
            }
        }
        for (sample,level) in model::lines(&s.score,&s.time,name).into_iter().skip(1){
            let f=sample/s.time.hop();
            if f>=win.first&&f<win.first+win.count{
                d.dot(TEXT,x+w*win.position(f),y+34.-14.*level,2.4);
            }
        }
        let gain=match s.drag{Some((Action::Fader(j),g)) if i==j=>g,_=>shot.trims[i]};
        d.hit(Action::Fader(i),766.,y+2.,83.,34.);
        d.rect("#414c61",775.,y+3.,5.,32.,2.);
        d.rect(color,771.,y+17.-14.*(gain-1.),13.,4.,1.);
        d.end(&format!("{:.0}%",100.*gain),844.,y+19.,13,TEXT);
    }
    d.rect(RED,x+w*win.position(s.frame)-1.,41.,2.,203.,0.);
}

fn synth(d:&mut Canvas<'_>,s:&Studio){
    d.c.begin_path();d.c.rounded_rect(0.,0.,528.,228.,12.);
    d.c.fill_linear_gradient(&[(0.,"#433a50"),(0.06,"#2b2838"),(0.9,"#242333"),(1.,"#161924")],0.,0.,0.,228.);
    title(d,"FM  /  SYNTH",16.,22.,LILAC);
    key(d,Op::Focus(6),"Rack",382.,9.,87.,25.,LILAC,false);
    focus(d,7,497.,14.);
    d.label("MASTER EQ",290.,22.,13,GOLD);
    d.rect("#090e17",14.,45.,500.,58.,5.);
    for n in 1..16{d.rect("#1c2633",14.+n as f64*31.25,46.,1.,56.,0.);}
    for n in 1..4{d.rect("#1c2633",15.,45.+n as f64*14.5,498.,1.,0.);}
    let wave=s.mix.scope(s.frame,s.time.hop());
    let points=wave.iter().enumerate().map(|(i,v)|(20.+i as f64*238./143.,74.-(v*52.).clamp(-26.,26.))).collect::<Vec<_>>();
    d.path("#333049",&points,4.);
    d.path(LILAC,&points,1.55);
    d.rect("#455063",264.,50.,1.,48.,0.);
    for (i,p) in s.mix.spectrum(s.frame,s.time.hop()).iter().enumerate(){
        let x=273.+i as f64*7.9;
        let color=if i<8{RED}else if i<21{GOLD}else{JADE};
        let h=(*p*46.).max(1.5);
        d.rect(color,x,96.-h,5.,h,1.);
    }
    for i in 0..6{
        let color=if i<3{LILAC}else{GOLD};
        let x=52.+84.7*i as f64;
        let op=Action::Deck(Op::Dial(i));
        let v=match s.drag{Some((action,v)) if action==op=>v,_=>s.mix.knobs[s.frame as usize][i]};
        d.mid(["INDEX","TAIL","LEVEL","LOW","MID","HIGH"][i],x,119.,12,TEXT);
        let hit=d.hit(op,x-37.,128.,74.,85.);
        dial(d.c,Rect::new(x-34.,126.,68.,68.),ink(if hit{TEXT}else{color}),v);
        let val=match i{
            0=>format!("{:.2}",v*4.8),
            1=>format!("{:.0} ms",45.+950.*v*v),
            2=>format!("{:.0}%",100.*v),
            _=>format!("{:+.1} dB",(v-0.5)*24.),
        };
        d.mid(&val,x,205.,13,color);
    }
    d.rect("#514858",264.,114.,1.,99.,0.);
}

fn roll(d:&mut Canvas<'_>,s:&Studio){
    let current=(s.time.step(s.frame)%16) as usize;
    let notes=model::notes(&s.score,&s.time,s.frame);
    title(d,"PIANO ROLL",15.,21.,LILAC);
    d.label("D major",157.,21.,14,DIM);
    d.end(&format!("{} notes   /   1/16",notes.iter().filter(|n|**n>0).count()),470.,21.,14,LILAC);
    focus(d,8,497.,14.);
    for (row,&midi) in model::NOTES.iter().enumerate(){
        let y=43.+20.*row as f64;
        let sharp=row==1||row==5;
        let active=notes[current]==midi;
        d.rect(if active{LILAC}else if sharp{BASE}else{"#d9deea"},14.,y,47.,18.,2.);
        d.mid(["D5","C#5","B4","A4","G4","F#4","E4","D4"][row],37.,y+9.,12,if sharp&&!active{TEXT}else{BASE});
        for (i,&n) in notes.iter().enumerate(){
            let x=66.+i as f64*28.;
            let on=midi==n;
            let over=d.hit(Action::Deck(Op::Note(row,i)),x,y,27.,19.);
            d.rect(if on&&i==current{TEXT}else if on{LILAC}else if over{"#746486"}
                else if i==current{"#4d4262"}else if i/4%2==0{"#262d3b"}else{"#313747"},x,y,26.,18.,2.);
            if on{d.rect("#f5ddff",x+2.,y+2.,2.,13.,1.);}
        }
    }
    d.rect(LILAC,66.+current as f64*28.,37.,26.,3.,1.);
}

fn pads(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    let current=(s.time.step(s.frame)%16) as usize;
    title(d,"PATTERN CODE",16.,20.,JADE);
    key(d,Op::Focus(10),"Pads",177.,8.,65.,24.,JADE,false);
    d.end(&format!("CYCLE  {:02}   /   STEP  {:02}",s.time.step(s.frame)/16+1,current+1),470.,20.,13,JADE);
    focus(d,9,497.,13.);
    for (k,name) in TRACKS.iter().enumerate(){
        let y=37.+53.*k as f64;
        let color=INKS[k];
        let editing=s.deck.editor.as_ref().filter(|e|e.0==k);
        let expr=editing.map_or(shot.pattern[k].as_str(),|v|v.1.as_str());
        d.label(&name.to_uppercase(),15.,y+12.,13,color);
        let over=d.hit(Action::Deck(Op::Code(k)),87.,y,359.,23.);
        d.rect(if editing.is_some(){"#343d4e"}else if over{"#28303f"}else{FIELD},87.,y,359.,22.,3.);
        let valid=uzor_framework::production::pattern(expr).is_ok();
        let col=if !valid{RED}else if editing.is_some(){TEXT}else{color};
        let text=if editing.is_some(){
            let suffix=expr.chars().rev().take(39).collect::<Vec<_>>().into_iter().rev().collect::<String>();
            format!("{suffix}│")
        }else{clip(expr,42)};
        d.label(&text,97.,y+11.,14,col);
        key(d,Op::Run(k),if editing.is_some(){"Run"}else{"Next"},453.,y,60.,22.,col,editing.is_some());
        for i in 0..16{
            let x=15.+i as f64*31.35;
            let v=shot.cells[k][i];
            let hit=d.hit(Action::Pad(k,i),x,y+25.,29.,22.);
            let face=if hit||i==current&&v>0{TEXT}else if v>0{color}else if i==current{"#5b6376"}
                else if i/4%2==0{"#343e50"}else{"#293140"};
            d.rect(BASE,x,y+27.,28.,21.,3.);
            d.rect(face,x,y+25.,28.,20.,3.);
            if v==2{d.rect(BASE,x+7.,y+33.,14.,3.,1.);}
            if i==current{d.rect(color,x+3.,y+46.,22.,2.,1.);}
        }
    }
}

fn bank(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    let voice=s.deck.voice;
    let color=INKS[voice];
    let step=s.time.step(s.frame) as usize%16;
    d.c.begin_path();d.c.rounded_rect(0.,0.,528.,528.,20.);
    d.c.fill_linear_gradient(&[(0.,"#424954"),(0.10,"#232933"),(0.91,"#181b23"),(1.,"#303540")],0.,0.,34.,528.);
    title(d,"STEP PADS",23.,25.,color);
    key(d,Op::Focus(9),"Code",393.,13.,75.,25.,TEXT,false);
    focus(d,10,492.,18.);
    for (i,key_name) in TRACKS.iter().enumerate(){
        key(d,Op::Voice(i),&key_name.to_uppercase(),21.+123.*i as f64,51.,116.,33.,INKS[i],i==voice);
    }
    d.rect("#080c11",21.,95.,485.,43.,6.);
    d.label(&clip(&shot.pattern[voice],34),33.,117.,16,color);
    d.end(&format!("{:02} / 16",step+1),492.,117.,16,TEXT);
    for (i,&velocity) in shot.cells[voice].iter().enumerate(){
        let x=21.+123.*(i%4) as f64;
        let y=152.+88.*(i/4) as f64;
        let hit=d.hit(Action::Pad(voice,i),x,y,116.,81.);
        let face=match (i==step,velocity,hit){
            (true,1..,_)=>TEXT,(_,1..,_)=>color,(_,_,true)=>"#586475",_=>"#394151"
        };
        let label=if velocity==0{DIM}else{BASE};
        d.rect(BASE,x,y+1.,116.,83.,10.);
        d.rect(if step==i{TEXT}else{"#596375"},x+2.,y,112.,77.,9.);
        d.rect(face,x+3.,y+2.,110.,73.,8.);
        d.label(&format!("{:02}",i+1),x+13.,y+18.,15,label);
        for j in 0..velocity{
            d.rect(BASE,x+81.+10.*j as f64,y+12.,5.,12.,1.);
        }
        if i==step{d.rect(if velocity>0{BASE}else{color},x+20.,y+61.,76.,5.,2.);}
    }
    for x in [14.,514.]{
        d.dot(BASE,x,512.,4.);
        d.rect(DIM,x-2.,511.5,4.,1.,0.);
    }
}
