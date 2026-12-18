use super::{Action,Studio,model::{CHANNELS,TRACKS,VIEWS,Shot}};
use crate::surface::Surface;
use uzor::{Rect,ui::widgets::universal::{performance::{Ink,fader,wave,pad},frame_view::device::{Simulator,Device,Camera,Skin}}};
use std::f64::consts::TAU;

pub const W:f64=1440.;
pub const H:f64=810.;
type Canvas<'a>=Surface<'a,Action,Vec<String>>;
const DARK:&str="#0c0e14";
const CARD:&str="#191c24";
const LITE:&str="#f7f2eb";
const MUTED:&str="#9da5b6";
const WARM:&str="#ff9a6f";
const MINT:&str="#82edca";
const PALETTE:[&str;5]=[WARM,"#ffd589",MINT,"#c4a4ff","#8bcaf7"];
fn ink(signal:&str)->Ink<'_>{Ink{track:DARK,idle:"#363c49",signal,cursor:LITE}}
fn short(t:&str,n:usize)->String{
    let mut v:String=t.chars().take(n).collect();
    if v.len()!=t.len(){v.push('…');}
    v
}
fn button(d:&mut Canvas<'_>,a:Action,label:&str,x:f64,y:f64,w:f64,h:f64,on:bool){
    let over=d.hit(a,x,y,w,h);
    d.rect(if on{WARM}else if over{"#424959"}else{"#252934"},x,y,w,h,7.);
    d.mid(label,x+w/2.,y+h/2.,15,if on{DARK}else{LITE});
}
fn backdrop(d:&mut Canvas<'_>,r:Rect,shot:&Shot,beat:f64,levels:&[f32;5]){
    d.rect("#111525",r.x,r.y,r.width,r.height,12.);
    d.c.save();
    d.c.clip_rect(r.x,r.y,r.width,r.height);
    match shot.wall.as_str(){
        "notation"=>{
            for row in 0..8{
                let y=r.y+21.+row as f64*49.;
                d.label(&format!("{}   =   {}",TRACKS[row%4],shot.pattern[row%4]),r.x+14.,y,17,PALETTE[row%4]);
                for i in 0..16{
                    let active=shot.cells[row%4][i]>0;
                    d.rect(if active{PALETTE[row%4]}else{"#2d3340"},r.x+313.+i as f64*39.,y-7.,30.,15.,2.);
                }
            }
        }
        "rack"=>{
            for j in 0..3{for i in 0..7{
                let x=r.x+54.+i as f64*136.;let y=r.y+61.+j as f64*129.;
                d.dot("#443133",x,y,51.);d.dot("#22171d",x,y,47.);d.dot("#5f4341",x,y,37.);
                let a=TAU*(0.39+0.74*levels[(i+j)%5] as f64);
                d.path("#ffc792",&[(x,y),(x+34.*a.cos(),y+34.*a.sin())],4.);
            }}
        }
        "tape"=>{
            for j in 0..5{
                for i in 0..135{
                    let level=levels[j] as f64;
                    let h=(level*78.+6.)*(0.6+0.4*(beat*4.+i as f64*0.52).cos());
                    d.rect(PALETTE[j],r.x+7.*i as f64,r.y+37.+j as f64*76.-h/2.,3.,h,1.);
                }
            }
        }
        _=>{
            for j in 0..38{
                let mut pts=Vec::with_capacity(80);
                for i in 0..80{
                    let a=i as f64/79.;
                    let x=r.x+a*r.width;
                    let y=r.center_y()+(j as f64-19.)*4.4+
                        (a*TAU*1.35+beat*0.46+j as f64*0.067).cos()*(79.+levels[0] as f64*92.);
                    pts.push((x,y));
                }
                d.path(if j%6==0{MINT}else if j<17{"#704f81"}else{"#396683"},&pts,1.);
            }
        }
    }
    d.c.restore();
}

fn stage_bounds()->Rect {Rect::new(22.,71.,931.,374.)}
pub(super) fn viewport()->Rect {stage_bounds().inset(12.)}

fn stage(d:&mut Canvas<'_>,studio:&Studio,shot:&Shot){
    let t=&studio.time;
    let f=studio.frame;
    let step=t.step(f) as usize%16;
    let levels=&studio.mix.levels[f as usize];
    backdrop(d,stage_bounds(),shot,t.beat(f),levels);
    let r=viewport();
    let view=shot.view.as_str();
    let mut body=r;
    if ["phone","desktop","tablet"].contains(&view){
        let shell=match view{
            "desktop"=>Simulator::new(Device::Desktop{controls_left:true},1024,580),
            "tablet"=>Simulator::new(Device::Phone{camera:Camera::None},790,550),
            _=>Simulator::new(Device::Phone{camera:Camera::Island},335,672),
        };
        let skin=Skin{frame:"#c5c6ce",chrome:"#202331",glass:"#07080e",accent:WARM,ink:LITE,title:"Uzor"};
        shell.paint(d.c,r,&skin,|_,layout|body=layout.screen);
    }
    d.c.save();
    d.c.clip_rect(body.x,body.y,body.width,body.height);
    let content=if matches!(view,"desktop"|"phone"|"tablet"){shot.open.as_str()}else{view};
    let mut media=false;
    if matches!(content,"window"|"art"){
        if let Some(proxy)=studio.proxy.as_ref(){
            let z=(body.width/640.).min(body.height/360.);
            let (a,b)=(z*640.,z*360.);
            if let Some(images)=d.c.image_painter(){
                images.draw_image_rgba(&proxy.data,640,360,body.center_x()-a/2.,body.center_y()-b/2.,a,b);
                media=true;
            }
        }
    }
    if !media && content!="empty"{
        let scale=(body.width/660.).min(body.height/326.);
        let ox=body.center_x()-330.*scale;
        let oy=body.center_y()-163.*scale;
        d.c.save();d.c.translate(ox,oy);d.c.scale(scale,scale);
        // A covered instrument must not intercept a click through a layer.
        let direct=!shot.shade && shot.panels.is_empty() && shot.caption.is_empty()
            && shot.timer.is_none() && shot.player.is_none();
        if content=="amp"{
            d.rect("#84344a",0.,7.,660.,318.,18.);
            d.rect("#f091a7",0.,0.,660.,318.,18.);
            d.rect("#431f45",15.,16.,630.,174.,8.);
            for j in 0..35{
                let mut line=Vec::with_capacity(98);
                for i in 0..98{
                    let a=i as f64/97.;
                    let y=103.+(j as f64-17.)*2.7+
                        (a*14.+t.beat(f)*0.82+j as f64*0.1).sin()*(20.+levels[1] as f64*31.);
                    line.push((16.+628.*a,y));
                }
                d.path(if j%5==0{"#ffdfc8"}else{"#bd72d8"},&line,1.35);
            }
            d.rect("#fae2d4",15.,188.,630.,114.,7.);
            for i in 0..5{
                let x=82.+i as f64*123.;
                let over=direct && d.hit(Action::Knob(i),ox+(x-27.)*scale,oy+214.*scale,54.*scale,54.*scale);
                d.dot("#8b5260",x+2.,245.,27.);d.dot(if over{MINT}else{"#391e28"},x,241.,27.);
                d.dot("#de889d",x,241.,23.);d.dot("#f5b2b9",x-3.,237.,18.);
                let a=TAU*(0.37+shot.trims[i]*0.38);
                d.path("#321426",&[(x,241.),(x+18.*a.cos(),241.+18.*a.sin())],4.);
                d.mid(CHANNELS[i],x,284.,15,"#492c33");
            }
        }else{
            d.rect(DARK,0.,0.,660.,326.,18.);
            d.label(if content=="code"{"PULSE   /   FUNCTIONS"}else{"RHYTHM   /   16"},24.,34.,20,MINT);
            for j in 0..4{
                let y=76.+j as f64*63.;
                if content=="code"{d.label(&shot.pattern[j],24.,y+17.,17,PALETTE[j]);}
                else{d.label(TRACKS[j],24.,y+17.,18,PALETTE[j]);}
                let pitch=if content=="code"{25.}else{33.};
                for i in 0..16{
                    let x=639.-(16-i) as f64*pitch;
                    let over=direct && d.hit(Action::Pad(j,i),ox+x*scale,oy+y*scale,(pitch-3.)*scale,37.*scale);
                    pad(d.c,Rect::new(x,y,pitch-3.,37.),ink(if over{LITE}else{PALETTE[j]}),shot.cells[j][i],i==step);
                }
            }
        }
        d.c.restore();
    }
    if shot.shade{
        let w=body.width.min(240.);
        d.rect("#292e3a",body.right()-w,body.y,w,body.height*0.5,12.);
        d.mid("Focus",body.right()-w/2.,body.y+38.,18,MINT);
        d.rect(WARM,body.right()-w+18.,body.y+66.,w-36.,14.,7.);
    }
    d.c.restore();
    d.c.save();
    d.c.clip_rect(r.x,r.y,r.width,r.height);
    if let Some(proxy)=studio.proxy.as_ref(){
        for (id,[a,b,u,v],[px,py,size]) in &shot.panels{
            let x=(a*640.).round() as usize;let y=(b*360.).round() as usize;
            if x>=640||y>=360||!(-1.0..=2.0).contains(px)||!(-1.0..=2.0).contains(py){continue;}
            let w=((u*640.).round() as usize).min(640-x);
            let h=((v*360.).round() as usize).min(360-y);
            if w==0||h==0||!(0.1..=4.0).contains(size){continue;}
            let mut pixels=Vec::with_capacity(w*h*4);
            for row in y..y+h{
                let offset=(row*640+x)*4;
                pixels.extend_from_slice(&proxy.data[offset..offset+w*4]);
            }
            let z=(r.width*0.5/w as f64).min(r.height*0.5/h as f64)*size;
            let (width,height)=(w as f64*z,h as f64*z);
            let left=r.x+r.width*px-width/2.;
            let top=r.y+r.height*py-height/2.;
            if left>=r.right()||top>=r.bottom()||left+width<=r.x||top+height<=r.y{continue;}
            d.rect(MINT,left-1.,top-1.,width+2.,height+2.,3.);
            if let Some(images)=d.c.image_painter(){
                images.draw_image_rgba(&pixels,w as u32,h as u32,left,top,width,height);
                d.geometry.get_or_insert_with(Vec::new).push(id.clone());
                if let Some(i)=super::model::objects(&studio.score).iter().position(|o|o["id"].as_str()==Some(id.as_str())){
                    let l=left.max(r.x);
                    let t=top.max(r.y);
                    let right=(left+width).min(r.right());
                    let bottom=(top+height).min(r.bottom());
                    d.hit(Action::Panel(i),l,t,right-l,bottom-t);
                }
            }
        }
    }
    if let Some(seconds)=shot.timer {
        d.rect(CARD,r.right()-148.,r.y+15.,130.,57.,15.);
        d.mid(&format!("{:02}:{:02}",seconds/60,seconds%60),r.right()-83.,r.y+43.,27,MINT);
    }
    if let Some(name)=&shot.player{
        d.rect(CARD,r.x+12.,r.bottom()-89.,180.,78.,16.);
        d.label(&short(name,14),r.x+28.,r.bottom()-63.,18,LITE);
        wave(d.c,Rect::new(r.x+28.,r.bottom()-47.,144.,25.),ink(WARM),&studio.mix.peaks,f as f64/t.frames as f64);
    }
    if !shot.caption.is_empty(){
        d.rect(DARK,body.x+12.,body.bottom()-58.,body.width-24.,48.,8.);
        d.label(&short(&shot.caption,(body.width/14.) as usize),body.x+30.,body.bottom()-33.,20,LITE);
    }
    d.c.restore();
}
fn edit(d:&mut Canvas<'_>,s:&Studio,r:&super::reel::Reel){
    let f=s.frame;
    let film=&r.film;
    let c=&film.clips[r.selected];
    let monitor=Rect::new(22.,71.,848.,477.);
    let ids=r.draw(d.c,f,s.time.fps,monitor);
    d.geometry=Some(ids);
    d.rect(CARD,885.,71.,532.,477.,12.);
    d.label("Picture",910.,102.,23,LITE);
    button(d,Action::Insert,"Copy",1018.,85.,83.,34.,false);
    button(d,Action::Split,"Split",1109.,85.,83.,34.,false);
    button(d,Action::Join,"Join",1200.,85.,79.,34.,false);
    if film.clips.len()>1{button(d,Action::Remove,"Remove",1287.,85.,104.,34.,false);}
    d.label(&short(&c.id,28),910.,149.,22,PALETTE[c.track as usize%5]);
    d.end(&format!("{}  –  {}",c.span[0],c.span[1]-1),1390.,149.,16,MUTED);
    if let Some(id)=&c.source{
        let current=c.at(f).map_or("—".into(),|p|p.source_frame.to_string());
        d.label(&format!("{}    /    {} → {}    /    {}",short(id,12),c.range[0],c.range[1],current),910.,189.,17,LITE);
        button(d,Action::Earlier,"Slip −1",910.,213.,140.,38.,false);
        button(d,Action::Later,"Slip +1",1060.,213.,140.,38.,false);
        button(d,Action::Freeze,"Hold frame",1210.,213.,181.,38.,c.range[0]==c.range[1]);
    }else{
        d.label(&short(c.text.as_deref().unwrap_or_default(),35),910.,202.,19,LITE);
    }
    d.rect("#303746",910.,273.,480.,1.,0.);
    d.label("Soundtrack",910.,310.,21,LITE);
    let music=if s.score["composer"].is_object(){"Composer"}else if s.imported{"Stems"}else{s.score["music"].as_str().unwrap_or("Starter")};
    if s.imported {d.end(music,1390.,311.,17,MINT);}
    else {button(d,Action::Music,&format!("{music}    ›"),1190.,292.,201.,35.,false);}
    for (i,key) in CHANNELS.iter().enumerate(){
        let x=908.+i as f64*98.;
        let hit=Rect::new(x+6.,376.,76.,114.);
        d.mid(&key.to_uppercase(),x+44.,354.,14,PALETTE[i]);
        d.hit(Action::Fader(i),hit.x,hit.y,hit.width,hit.height);
        let volume=match s.drag{Some((Action::Fader(k),v)) if i==k=>v,_=>super::model::value(
            &super::model::lines(&s.score,&s.time,key),s.sample() as u32)};
        fader(d.c,hit,ink(PALETTE[i]),volume/2.,s.mix.levels[f as usize][i] as f64);
        d.mid(&format!("{}%",(volume*100.).round() as u32),x+44.,514.,16,LITE);
    }
    d.rect(CARD,22.,561.,1395.,102.,12.);
    let tracks=film.clips.iter().map(|c|c.track).max().unwrap_or(0) as usize+1;
    let row=88./tracks as f64;
    let scale=1211./s.time.frames as f64;
    for n in 0..tracks{
        let y=568.+(tracks-1-n) as f64*row;
        d.rect(DARK,180.,y,1211.,row-2.,3.);
        d.hit(Action::Range(super::Tool::Video(n as u8)),180.,y,1211.,row-2.);
        d.label(&format!("V{}     /",n+1),42.,y+row/2.,(row*0.68).min(15.) as i32,PALETTE[n%5]);
    }
    for (i,clip) in film.clips.iter().enumerate(){
        let n=clip.track as usize;
        let x=180.+clip.span[0] as f64*scale;
        let y=568.+(tracks-1-n) as f64*row;
        let width=(clip.span[1]-clip.span[0]) as f64*scale;
        let w=(width-2.).max(1.);
        let over=d.hit(Action::Clip(i),x,y,width,row-2.);
        let selected=i==r.selected;
        let color=PALETTE[n%5];
        d.rect(if selected{color}else if over{"#435263"}else{"#303847"},x,y,w,row-2.,3.);
        if w>40.&&row>13.{
            d.label(&short(&clip.id,((w-16.)/9.) as usize),x+8.,y+row/2.-1.,(row-4.).min(14.) as i32,if selected{DARK}else{color});
        }
    }
    for n in 0..tracks{
        let y=568.+(tracks-1-n) as f64*row;
        super::instruments::timeline::selection(d,s,super::Lane::Video(n as u8),Rect::new(180.,y,1211.,row-2.));
    }
    d.rect(LITE,180.+f as f64*scale,564.,2.,94.,0.);
}

pub(super) fn paint(d:&mut Canvas<'_>,studio:&Studio,shot:&Shot){
    screen(d,studio,shot,studio.deck.focus);
}

// A mounted application must select a finite child feed. Following the
// operator's current focus here would recurse when that focus is the stage.
pub(super) fn screen(d:&mut Canvas<'_>,studio:&Studio,shot:&Shot,focus:Option<usize>){
    let t=&studio.time;
    let f=studio.frame;
    let step=t.step(f);
    let at=f as f64/(t.frames-1).max(1) as f64;
    let beat=t.beat(f);
    let clock=format!("{:02}:{:02}.{:02}",f/t.fps/60,f/t.fps%60,f%t.fps);
    d.rect(DARK,0.,0.,W,H,0.);
    for (i,h) in [12.,27.,18.,35.,21.].iter().enumerate(){d.rect(WARM,26.+i as f64*7.,36.-h/2.,4.,*h,2.);}
    d.label("Uzor Studio",78.,35.,26,LITE);
    if studio.reel.is_some(){
        button(d,Action::Workspace,if studio.editing{"Mixer"}else{"Video"},239.,17.,86.,38.,false);
    }else{d.label("LIVE",245.,37.,15,MUTED);}
    button(d,Action::Deck(super::Op::Desk),match focus{
        None=>"Desk",Some(0)=>"Back",_=>"Desk"
    },333.,17.,87.,38.,focus.is_some());
    if studio.score.get("stage").is_some(){
        button(d,Action::Deck(super::Op::Stage),"Scene",429.,17.,75.,38.,focus==Some(super::deck::ROOT));
    }
    let active=studio.capture.active();
    if studio.can_save(){
        button(d,Action::Frame,"Frame",511.,17.,66.,38.,false);
        button(d,Action::Record,if active{"Stop"}else{"Rec"},583.,17.,56.,38.,active);
        d.dot(if active{LITE}else{WARM},590.,36.,2.5);
    }
    button(d,Action::Deck(super::Op::Focus(11)),"Timeline",645.,17.,84.,38.,focus==Some(11));
    button(d,Action::Deck(super::Op::Focus(18)),"Wave",735.,17.,62.,38.,focus==Some(18));
    button(d,Action::Deck(super::Op::Focus(27)),"Analysis",803.,17.,80.,38.,focus==Some(27));
    if let Some(job)=&studio.exporter {
        if job.active(){d.mid("Render…",926.,36.,15,MINT);}
        else {button(d,Action::Movie,"MP4",889.,17.,76.,38.,false);}
    }else{
        d.mid(&format!("{} FPS",t.fps),927.,36.,14,MUTED);
    }
    button(d,Action::Prev,"− 1",975.,17.,62.,38.,false);
    button(d,Action::Play,if studio.transport_running(){"Pause"}else{"Play"},1046.,17.,97.,38.,true);
    button(d,Action::Next,"+ 1",1152.,17.,62.,38.,false);
    button(d,Action::Deck(super::Op::Focus(12)),"Gallery",1223.,17.,84.,38.,matches!(focus,Some(12..=17|20|21)));
    if studio.can_save(){button(d,Action::Save,"Export",1316.,17.,100.,38.,false);}
    if let Some(id)=focus{
        super::deck::mount(d,studio,shot,Rect::new(18.,68.,1404.,720.),id);
        d.rect("#272e39",18.,59.,1404.,3.,1.);
        d.rect(MINT,18.,59.,1404.*at,3.,1.);
        d.hit(Action::Seek,18.,55.,1404.,12.);
        if !studio.status.is_empty(){d.end(&short(&studio.status,90),1414.,799.,13,MUTED);}
        return;
    }
    if let Some(r)=studio.reel.as_ref().filter(|_|studio.editing){
        edit(d,studio,r);
    }else{
    stage(d,studio,shot);
    for (i,v) in VIEWS.iter().enumerate(){
        button(d,Action::View(i),if i==0{"app"}else{v},22.+i as f64*97.,455.,90.,36.,shot.view==*v);
    }
    button(d,Action::Wall,&format!("BG  /  {}",shot.wall),803.,455.,150.,36.,false);
    d.rect(CARD,22.,503.,931.,158.,12.);
    d.label("SEQUENCER",40.,529.,15,LITE);
    d.label(&format!("Step   {:02}   /   16",step%16+1),40.,558.,16,MINT);
    d.label("4 voices",40.,585.,15,MUTED);
    for j in 0..4{
        let y=515.+j as f64*36.;
        d.label(TRACKS[j],167.,y+13.,16,PALETTE[j]);
        d.label(&short(&shot.pattern[j],23),234.,y+13.,14,MUTED);
        for i in 0..16{
            let x=421.+i as f64*32.3;
            let over=d.hit(Action::Cell(j,i),x,y,30.,29.);
            pad(d.c,Rect::new(x,y,30.,29.),ink(if over{LITE}else{PALETTE[j]}),shot.cells[j][i],i==step as usize%16);
        }
    }
    d.rect(CARD,967.,71.,450.,374.,12.);
    d.label("Mixer",989.,104.,23,LITE);
    d.end("STEREO   /   05",1394.,104.,15,MINT);
    let peak=&studio.mix.levels[f as usize];
    for i in 0..5{
        let x=988.+i as f64*83.;
        d.rect("#12141b",x,137.,75.,284.,8.);
        d.mid(&CHANNELS[i].to_uppercase(),x+37.,160.,14,PALETTE[i]);
        let r=Rect::new(x+6.,193.,63.,161.);
        d.hit(Action::Fader(i),r.x,r.y,r.width,r.height);
        fader(d.c,r,ink(PALETTE[i]),shot.trims[i]/2.,peak[i] as f64);
        d.mid(&format!("{}%",(shot.trims[i]*100.).round() as i32),x+37.,392.,16,LITE);
    }
    d.rect(CARD,967.,455.,450.,206.,12.);
    d.label("Story",989.,485.,21,LITE);
    d.end(&format!("{}   /   {}",shot.view,shot.active.len()),1393.,485.,16,MINT);
    let mut y=520.;
    if shot.messages.is_empty(){
        d.label("Active objects",989.,526.,16,MUTED);
        d.label(&short(&shot.active.join("     /     "),39),989.,559.,18,LITE);
        d.label(&format!("Beat   {beat:.2}     /     Sample   {}",f*t.hop()),989.,615.,16,WARM);
    }else{
        for (msg,sent) in shot.messages.iter().rev().take(3).rev(){
            let x=if *sent {1051.}else{985.};
            d.rect(if *sent{"#4d3637"}else{"#2b303e"},x,y-13.,346.,35.,10.);
            d.label(&short(msg,34),x+13.,y+4.,16,if *sent{"#ffcfad"}else{LITE});y+=44.;
        }
    }
    }
    d.rect(CARD,22.,675.,1395.,115.,12.);
    d.label("Timeline",40.,703.,18,LITE);
    d.label(&clock,40.,738.,20,WARM);
    d.label(&format!("{} / {}",f,t.frames-1),40.,765.,14,MUTED);
    let r=Rect::new(180.,689.,1211.,54.);
    wave(d.c,r,ink(WARM),&studio.mix.peaks,at);
    d.hit(Action::Seek,r.x,r.y,r.width,r.height);
    let cues=super::model::list(&studio.score["cues"]);
    for (i,cue) in cues.iter().enumerate(){
        let start=t.frame(cue["beat"].as_f64().unwrap_or(0.));
        let end=cues.get(i+1).and_then(|v|v["beat"].as_f64()).map_or(t.frames,|b|t.frame(b));
        if start>=end||end>t.frames {continue;}
        let x=r.x+r.width*start as f64/t.frames as f64;
        let w=r.width*(end-start) as f64/t.frames as f64;
        if w>40.{button(d,Action::Cut(i),&format!("{:02}",i+1),x,749.,w-4.,29.,(start..end).contains(&f));}
    }
    let pointer=studio.cursor.map(|(x,y)|(x,y,true)).or_else(||shot.pointer.map(|(u,v,click)|(u*W,v*H,click)));
    if let Some((x,y,click))=pointer.filter(|_|studio.capture.pointer.get().is_none()){
        if click {d.dot(WARM,x,y,10.);}
        d.path(LITE,&[(x,y),(x+9.,y+25.),(x+13.,y+15.),(x+24.,y+11.)],0.);
    }
    if !studio.status.is_empty(){d.end(&short(&studio.status,90),1414.,799.,13,MUTED);}
}
