//! An addressable multitrack editor, also mountable as an instrument.
use super::*;
use super::super::{arrange::{self,Lane,Tool},deck};
const LEFT:f64=154.;
const WIDTH:f64=1236.;
const RANGE:&str="#7cf1ce";

pub(super) fn control(d:&mut Canvas<'_>,s:&Studio,t:Tool,name:&str,x:f64,y:f64,w:f64,h:f64,color:&str){
    let t=s.edit.mapped(t);
    let name=match t{
        Tool::RippleCut=>if w>80.{"Ripple cut"}else{"Cut +"},
        Tool::RippleDelete=>if w>80.{"Close gap"}else{"Del +"},
        Tool::Insert=>"Insert",Tool::Duplicate=>"Repeat +",_=>name
    };
    if !s.edit.available(t){
        d.rect("#202632",x,y,w,h,4.);
        d.mid(name,x+w/2.,y+h/2.,if h<23.{12}else{14},"#748196");
        return;
    }
    let active=match t{
        Tool::Loop=>s.edit.looping,Tool::Link=>s.edit.linked,Tool::Ripple=>s.edit.ripple,
        Tool::Hide(n)=>s.reel.as_ref().is_some_and(|r|r.hidden&(1<<n)!=0),_=>false,
    };
    button(d,Action::Range(t),name,x,y,w,h,color,active);
}

pub(super) fn compact(d:&mut Canvas<'_>,s:&Studio)->bool{
    use Tool::*;
    if !s.edit.available(Clear){return false;}
    for (i,(tool,name)) in [(Cut,"Cut"),(Copy,"Copy"),(Paste,"Paste"),(Move,"Move"),
        (Loop,"Loop"),(Repeat,"Repeat"),(Undo,"Undo"),(Clear,"Clear")].into_iter().enumerate(){
        control(d,s,tool,name,14.+71.*(i%4) as f64,241.+30.*(i/4) as f64,65.,25.,if i<2{RED}else{JADE});
    }
    true
}

pub(in crate::studio) fn selection(d:&mut Canvas<'_>,s:&Studio,lane:Lane,r:Rect){
    let win=if s.deck.focus.is_none(){
        uzor::ui::widgets::universal::performance::FrameWindow{first:0,count:s.time.frames}
    }else{s.deck.window(s)};
    let at=|f:f64|r.x+(f-win.first as f64)*r.width/win.count as f64;
    let mut band=|p:arrange::Range,ghost:bool|{
        if !p.lane.includes(lane){return;}
        let unit=if p.fine{s.time.hop() as f64}else{1.};
        let (l,b)=(at(p.a as f64/unit),at(p.b as f64/unit));
        let (x,w)=(r.x.max(l),r.right().min(b)-r.x.max(l));
        if w<=0.{return;}
        let color=if ghost{GOLD}else{RANGE};
        d.c.save();
        d.c.set_global_alpha(if ghost{0.12}else{0.25});
        d.rect(color,x,r.y,w,r.height,0.);
        d.c.restore();
        for y in [r.y,r.bottom()-1.]{d.rect(color,x,y,w,1.,0.);}
        for edge in [l,b]{
            if edge<r.x||edge>r.right(){continue;}
            d.rect(color,edge-1.,r.y,2.,r.height,0.);
            if !ghost&&p.lane==lane&&w>12.{
                d.rect(color,edge-3.,r.center_y()-8.,6.,16.,2.);
                d.rect(BASE,edge-0.7,r.center_y()-4.,1.4,8.,0.);
            }
        }
    };
    if let Some(g)=s.edit.drag{
        if g.moving(){if let Some(p)=s.edit.pick{band(p,true);}}
        band(g.preview,false);
    }else if let Some(p)=s.edit.pick{band(p,false);}
}

pub(super) fn seams(d:&mut Canvas<'_>,s:&Studio,k:usize,r:Rect){
    if s.score["audioEdits"][CHANNELS[k]].is_null()&&s.score["sampleEdits"][CHANNELS[k]].is_null(){return;}
    let win=s.deck.window(s);
    let at=|f:u32|r.x+(f as f64/s.time.hop() as f64-win.first as f64)*r.width/win.count as f64;
    for [a,b,_] in arrange::sample_segments(&s.score,k,&s.time){
        let x=at(a).max(r.x);
        let width=at(b).min(r.right())-x;
        if width<=0.{continue;}
        d.rect(INKS[k],x,r.y,width,1.,0.);
        for edge in [at(a),at(b)]{
            if edge<r.x||edge>r.right(){continue;}
            d.rect(INKS[k],edge-0.75,r.y,1.5,r.height,0.);
        }
    }
}

fn toolbar(d:&mut Canvas<'_>,s:&Studio){
    use Tool::*;
    let (f,rate)=(s.frame,s.time.fps);
    d.rect(CARD,396.,0.,1008.,216.,10.);
    title(d,"TIMELINE",415.,25.,JADE);
    d.label(&format!("{:02}:{:02}.{:02}",f/rate/60,f/rate%60,f%rate),526.,26.,24,TEXT);
    d.label(&format!("{f:04} / {}",s.time.frames),662.,26.,14,DIM);
    control(d,s,End,"End",795.,11.,62.,30.,DIM);
    key(d,Op::Page(-1),"‹",869.,11.,37.,30.,TEXT,false);
    key(d,Op::Zoom,["Full take","4 sec","1 sec","Frames"][s.deck.zoom],913.,11.,100.,30.,JADE,s.deck.zoom!=0);
    key(d,Op::Page(1),"›",1020.,11.,37.,30.,TEXT,false);
    control(d,s,Undo,"Undo",1085.,11.,85.,30.,TEXT);
    control(d,s,Redo,"Redo",1177.,11.,85.,30.,TEXT);
    control(d,s,Ripple,if s.edit.ripple{"Ripple"}else{"Overwrite"},1270.,11.,116.,30.,RANGE);
    d.rect(EDGE,415.,52.,970.,1.,0.);
    let pick=s.edit.drag.map(|g|g.preview).or(s.edit.pick);
    let moving=s.edit.drag.is_some_and(|g|g.moving());
    if let Some(p)=pick{
        let text=if moving{"MOVE"}else{"RANGE"};
        if p.fine{
            d.label(&format!("{}    {} – {}",p.lane.name().to_uppercase(),p.a,p.b-1),415.,76.,15,RANGE);
            d.label(&format!("{} sample{}",p.len(),if p.len()==1{""}else{"s"}),725.,76.,14,TEXT);
        }else{
            d.label(&format!("{text}    {}     {:04} – {:04}",p.lane.name().to_uppercase(),p.a,p.b-1),415.,76.,16,RANGE);
            d.label(&format!("{} frame{}    /    {:.3} s",p.len(),if p.len()==1{""}else{"s"},p.len() as f64/rate as f64),721.,76.,14,TEXT);
        }
    }else{
        d.label("Drag across a waveform, a clip or the filmstrip to select.",415.,76.,16,TEXT);
    }
    let edge=if s.can_save()&&s.edit.available(Sample){
        control(d,s,Sample,"Sample WAV",1269.,62.,116.,27.,JADE);
        1250.
    }else{1385.};
    if let Some(p)=s.edit.copied(){
        let unit=if p.fine{"sample"}else{"frame"};
        d.end(&format!("COPIED   {}    {} {unit}{}",p.lane.name().to_uppercase(),p.len(),if p.len()==1{""}else{"s"}),edge,76.,14,GOLD);
    }else{d.end("CLIPBOARD    Empty",edge,76.,13,DIM);}
    for (i,(t,n,c)) in [(Cut,"Cut",RED),(Copy,"Copy",TEXT),(Paste,"Paste here",GOLD),(Move,"Move here",JADE),
        (Repeat,"Repeat",GOLD),(Loop,"Loop",JADE),(Delete,"Delete",RED),(Clear,"Deselect",DIM)].into_iter().enumerate(){
        control(d,s,t,n,415.+122.*i as f64,96.,115.,35.,c);
    }
    let help=if s.edit.ripple{
        "Ripple closes the gap on cut and shifts the tail on insert. Drag on the filmstrip with Link A/V to edit the whole project."
    }else if pick.is_some(){
        "Drag inside to move or pull the edges to resize. Paste replaces at the playhead. Repeat replaces the next span."
    }else if s.edit.available(Paste){
        "Click the ruler to set the destination, then Paste here. The original track stays on the clipboard."
    }else{
        "Click to seek. Drag the ruler to scrub. Link A/V includes all sound tracks when you select on the filmstrip."
    };
    d.label(help,415.,152.,14,DIM);
    if let Some(reel)=&s.reel{
        let c=&reel.film.clips[reel.selected];
        d.label(&format!("V{}     {}",c.track+1,clip(&c.id,28)),415.,190.,15,GOLD);
        d.label(&format!("{} – {}",c.span[0],c.span[1]-1),708.,190.,14,DIM);
        control(d,s,Select,"Select clip",832.,175.,124.,30.,TEXT);
        for (i,(a,name)) in [(Action::Split,"Split"),(Action::Join,"Join"),(Action::Freeze,"Hold")].into_iter().enumerate(){
            button(d,a,name,965.+91.*i as f64,175.,84.,30.,TEXT,false);
        }
        control(d,s,Link,"Link A/V",1242.,175.,143.,30.,JADE);
    }else{
        d.label("AUDIO    /    48 kHz   •   Stereo",415.,190.,14,JADE);
    }
}

fn ruler(d:&mut Canvas<'_>,s:&Studio){
    let win=s.deck.window(s);
    let (a,b)=(win.first,win.first+win.count);
    let fps=s.time.fps;
    title(d,"TIME",12.,242.,RED);
    d.hit(Action::Range(Tool::Ruler),LEFT,226.,WIDTH,31.);
    let step=if win.count<=10{1}else if win.count<=fps{(fps/6).max(1)}else if win.count<=fps*4{(fps/2).max(1)}else{fps*win.count.div_ceil(fps*15)};
    for f in (a..b).step_by(step as usize){
        let x=LEFT+WIDTH*(f-a) as f64/win.count as f64;
        d.rect(DIM,x,246.,1.,9.,0.);
        let label=if step>=fps{format!("{:02}:{:02}",f/fps/60,f/fps%60)}else{format!("F {f:04}")};
        if x<LEFT+WIDTH-57.{d.label(&label,x+5.,239.,12,DIM);}
    }
}

fn film(d:&mut Canvas<'_>,s:&Studio){
    let Some(reel)=&s.reel else{return};
    let win=s.deck.window(s);
    let strip=Rect::new(LEFT,258.,WIDTH,56.);
    title(d,if s.edit.linked{"ALL TRACKS"}else{"PICTURE"},12.,276.,GOLD);
    d.label(if s.edit.linked{"Video + audio"}else{"All video layers"},23.,298.,13,DIM);
    win.strip(d.c,strip,12,|c,cell,a,b|{
        if reel.thumbnail(c,cell,a+(b-a)/2,s.time.fps).is_err(){c.set_fill_color(RED);c.fill_rect(cell.x,cell.y,cell.width,3.);}
    });
    d.hit(Action::Deck(Op::Scrub),strip.x,strip.y,strip.width,strip.height);
    selection(d,s,Lane::Picture,strip);
    let n=1+reel.film.clips.iter().map(|c|c.track).max().unwrap_or(0);
    let h=208./n as f64;
    let dx=WIDTH/win.count as f64;
    for k in (0..n).rev(){
        let y=320.+(n-1-k) as f64*h;
        let off=reel.hidden&(1<<k)!=0;
        let lane=Lane::Video(k);
        let r=Rect::new(LEFT,y,WIDTH,h-3.);
        let color=if off{DIM}else{[BLUE,LILAC,JADE,RED,GOLD][k as usize%5]};
        d.label(&format!("V{}",k+1),22.,r.center_y(),14,color);
        control(d,s,Tool::Hide(k),if off{"Show"}else{"Hide"},71.,r.center_y()-10.5,72.,21.,if off{GOLD}else{DIM});
        d.rect(BASE,r.x,r.y,r.width,r.height,3.);
        d.hit(Action::Range(Tool::Video(k)),r.x,r.y,r.width,r.height);
        for (i,clip) in reel.film.clips.iter().enumerate().filter(|(_,c)|c.track==k){
            let a=clip.span[0].max(win.first);
            let b=clip.span[1].min(win.first+win.count);
            if b<=a{continue;}
            let x=LEFT+(a-win.first) as f64*dx;
            let width=(b-a) as f64*dx;
            let over=d.hit(Action::Clip(i),x,y,width,r.height);
            let current=reel.selected==i;
            let fill=if off{"#252831"}else if over{"#435169"}else if clip.source.is_some(){"#253d54"}else{"#3c3254"};
            let w=(width-1.5).max(1.);
            d.rect(if current{GOLD}else{fill},x,y,w,r.height,3.);
            if !current{d.rect(color,x,y,w.min(3.),r.height,1.);}
            if w>42.{
                let desc=if let Some(text)=&clip.text{format!("T   {text}")}else{clip.id.clone()};
                d.label(&clip_label(&desc,w-7.),x+8.,r.center_y(),13,if current{BASE}else{color});
            }
        }
        selection(d,s,lane,r);
    }
}

pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    d.rect(BASE,0.,0.,1404.,720.,0.);
    deck::mount(d,s,shot,Rect::new(0.,0.,384.,216.),2);
    toolbar(d,s);
    d.rect(CARD,0.,225.,1404.,495.,10.);
    ruler(d,s);
    film(d,s);
    let win=s.deck.window(s);
    let top=if s.reel.is_some(){531.}else{260.};
    let h=(713.-top)/CHANNELS.len() as f64;
    for (k,name) in CHANNELS.iter().enumerate(){
        let y=top+k as f64*h;
        let r=Rect::new(LEFT,y,WIDTH,h-3.);
        let (solo,mute)=(s.score["solo"]==*name,s.score["mute"][name]==true);
        let quiet=mute||(!s.score["solo"].is_null()&&!solo);
        let col=if quiet{"#59677c"}else{INKS[k]};
        d.hit(Action::Deck(Op::Region(k)),10.,y,75.,r.height);
        if k==s.deck.channel{d.rect(col,10.,y+4.,3.,r.height-8.,1.);}
        d.label(&name.to_uppercase(),18.,r.center_y(),13,INKS[k]);
        key(d,Op::Mute(k),"M",83.,r.center_y()-11.,27.,22.,RED,mute);
        key(d,Op::Solo(k),"S",115.,r.center_y()-11.,27.,22.,GOLD,solo);
        d.hit(Action::Deck(Op::Row(k)),r.x,r.y,r.width,r.height);
        let first=win.first as usize*BINS;
        let peaks=&s.mix.traces[k][first..first+win.count as usize*BINS];
        envelope(d.c,r,ink(col),peaks,if k==0{1.7}else{3.6});
        seams(d,s,k,r);
        selection(d,s,Lane::Audio(k),r);
    }
    let x=LEFT+WIDTH*win.position(s.frame);
    d.rect(RED,x-1.,248.,2.,464.,0.);
    d.path(RED,&[(x-5.,248.),(x+5.,248.),(x,256.),(x-5.,248.)],0.);
}
