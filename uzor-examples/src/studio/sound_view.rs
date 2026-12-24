//! A single native surface for the layer mixer, acoustic evidence and voice editor.
use super::{Action,Studio,Canvas,Knob,Tool,Value,selected,muted,shape,list,json,NX,NY};
const BG:&str="#0d1119";
const PANEL:&str="#161d29";
const FIELD:&str="#101621";
const LINE:&str="#303b4c";
const DIM:&str="#99abc0";
const TEXT:&str="#f1f5f9";
const MINT:&str="#60e6c1";
const GOLD:&str="#ffd18a";
const BLUE:&str="#80baff";
const RED:&str="#ff846e";
const HEAT:[&str;12]=["#101622","#192239","#203151","#264369","#265982","#20768d",
    "#209698","#39b5a3","#75c899","#ced596","#f6d485","#ff9f70"];

fn btn(d:&mut Canvas,a:Action,t:&str,x:f64,y:f64,w:f64,h:f64,color:&str,on:bool){
    let over=d.hit(a,x,y,w,h);
    d.rect(if on{color}else if over{"#435167"}else{"#263245"},x,y,w,h,5.);
    d.mid(t,x+w/2.,y+h/2.,13,if on{BG}else{color});
}

fn drag(s:&Studio,k:Knob)->f64{
    if let Some((Action::Sound(a),v))=s.drag{
        if k==a{return v;}
    }
    k.value(&s.score).as_f64().unwrap_or(0.5).clamp(0.,1.)
}

fn slider(d:&mut Canvas,s:&Studio,k:Knob,x:f64,y:f64,w:f64,color:&str){
    let u=drag(s,k);
    let over=d.hit(Action::Sound(k),x,y-12.,w,24.);
    d.rect(if over{"#566b87"}else{LINE},x,y-2.,w,4.,2.);
    d.rect(color,x,y-2.,w*u,4.,2.);
    d.dot(color,x+w*u,y,if over{6.5}else{5.});
}

fn color(v:&Value,i:usize)->&'static str{
    if v["voice"].is_string(){return [MINT,BLUE,"#c49aff","#ffa5be"][i%4];}
    match v["type"].as_str(){
        Some("unknown")=>DIM,Some("two_tone_candidate")=>RED,_=>GOLD,
    }
}

fn name(v:&Value)->&str{
    match v["id"].as_str().unwrap_or("Layer"){
        "speaker_1"=>"Voice 01","speaker_2"=>"Voice 02","speaker_3"=>"Voice 03",
        "candidate_1"=>"Voice 02 ?","repeat"=>"Music loop","bed"=>"Backing ?",
        "residual"=>"Residual","alert"=>"Chime ?","line"=>"Speech",x=>x,
    }
}

pub(in crate::studio) fn draw(d:&mut Canvas,s:&Studio){
    d.rect(BG,0.,0.,1440.,810.,0.);
    let Some(b)=&s.mix.board else{
        d.mid("Open a Sound project to inspect its layers",720.,405.,24,TEXT);
        return;
    };
    let score=&s.score["soundDesk"];
    let rows=list(&score["layers"]);
    let i=selected(score);
    let l=&b.layers[i];
    let row=&rows[i];
    let v=&score["edits"][i];
    let n=b.original.len() as f64;
    let pos=s.sample() as f64/n;
    let a=|k|Action::Sound(k);
    let on=|k:Knob|k.value(&s.score)==true;
    let origin=s.score["review"]["origin"].as_u64().unwrap_or(0);
    let peak=20.*b.peak.max(0.00001).log10();
    d.rect(PANEL,0.,0.,1440.,66.,0.);
    d.rect(MINT,22.,18.,4.,30.,2.);
    d.label("SOUND",38.,33.,23,TEXT);
    d.label("STUDIO   /   48 kHz",144.,33.,13,DIM);
    btn(d,Action::Play,if s.playing{"Pause"}else{"Play"},308.,14.,82.,38.,MINT,s.playing);
    btn(d,Action::Range(Tool::Loop),"Loop",398.,14.,68.,38.,BLUE,s.edit.looping);
    d.label(&format!("{:06.3}  /  {:.3} s",pos*n/48000.,n/48000.),486.,25.,16,TEXT);
    d.label(&format!("PTS   {}",origin+s.sample() as u64),486.,46.,12,DIM);
    btn(d,a(Knob::Bypass),"Bypass",673.,14.,88.,38.,GOLD,on(Knob::Bypass));
    btn(d,a(Knob::Reset),"Reset all",769.,14.,86.,38.,TEXT,false);
    d.label("BUS PEAK",888.,25.,12,DIM);
    d.label(&format!("{peak:+.1} dBFS"),888.,45.,14,if b.clipped>0{RED}else{TEXT});
    for j in 0..28{
        let col=if peak>=-54.+2.*j as f32{if j>25{RED}else if j>21{GOLD}else{MINT}}else{LINE};
        d.rect(col,991.+j as f64*7.,22.,5.,22.,1.);
    }
    d.label(&format!("{} clip",b.clipped),1201.,34.,13,if b.clipped>0{RED}else{DIM});
    btn(d,Action::Save,"Save WAV",1294.,14.,123.,38.,MINT,true);

    const X:f64=239.;
    const W:f64=878.;
    let rx=|x:usize|X+W*x as f64/n;
    d.label("SOURCE",23.,90.,12,DIM);
    d.label("M       S",154.,90.,12,DIM);
    d.label("GAIN   /   dB",1141.,90.,12,DIM);
    d.label("PAN",1294.,90.,12,DIM);
    for j in 0..=8{
        let x=X+j as f64*W/8.;
        d.mid(&format!("{:.2}",n*j as f64/384000.),x,90.,12,DIM);
    }
    let h=if rows.len()==1{147.}else{248./rows.len() as f64};
    for (j,(r,layer)) in rows.iter().zip(&b.layers).enumerate(){
        let y=107.+j as f64*h;
        let mid=y+(h-3.)/2.;
        let c=color(r,j);
        let sel=i==j;
        d.rect(if sel{"#203043"}else{PANEL},16.,y,1408.,h-3.,5.);
        let hot=d.hit(a(Knob::Select(j)),17.,y,125.,h-3.);
        d.rect(if sel||hot{c}else{LINE},16.,y,4.,h-3.,2.);
        let label=score["edits"][j]["replace"].as_str().unwrap_or_else(||name(r));
        d.label(label,29.,mid,14,if sel||hot{c}else{TEXT});
        for (k,t,col,x) in [(8,"M",RED,146.),(9,"S",GOLD,183.)]{
            let key=Knob::Mix(j,k);
            btn(d,a(key),t,x,mid-12.,31.,24.,col,on(key));
        }
        let m=muted(score,j)&&score["bypass"]!=true;
        d.rect(FIELD,X,y+2.,W,h-7.,2.);
        for region in list(&score["regions"]){
            let span=&region["samples"];
            let (lo,hi)=(span[0].as_u64().unwrap_or(0),span[1].as_u64().unwrap_or(0));
            if hi>lo&&hi<=n as u64{d.rect("#302a31",rx(lo as usize),y+2.,W*(hi-lo) as f64/n,h-7.,0.);}
        }
        for tick in 1..8{d.rect("#273143",X+W*tick as f64/8.,y+2.,1.,h-7.,0.);}
        let scale=0.43*(h-7.)/layer.peaks.iter().copied().fold(0.01,f32::max) as f64;
        for (u,p) in layer.peaks.iter().enumerate(){
            let half=(*p as f64*scale).max(0.35);
            d.rect(if m{"#41526a"}else{c},X+W*u as f64/768.,mid-half,W/768.,2.*half,0.);
        }
        let gain=Knob::Mix(j,0);
        let pan=Knob::Mix(j,1);
        slider(d,s,gain,1141.,mid,87.,c);
        d.end(&format!("{:+.1}",drag(s,gain)*48.-36.),1277.,mid,13,TEXT);
        slider(d,s,pan,1295.,mid,70.,c);
        d.end(&format!("{:+.0}",drag(s,pan)*200.-100.),1410.,mid,13,TEXT);
    }
    let bottom=107.+h*rows.len() as f64;
    d.hit(a(Knob::Seek),X,79.,W,bottom-79.);
    let needle=if matches!(s.drag,Some((Action::Sound(Knob::Seek),_))){drag(s,Knob::Seek)}else{pos};
    d.rect(TEXT,X+needle*W,102.,1.5,bottom-105.,0.);
    if let Some(pick)=s.edit.pick{
        let [lo,hi]=pick.samples(s.time.hop());
        d.rect(GOLD,rx(lo as usize),bottom-4.,W*(hi-lo) as f64/n,3.,0.);
    }
    if rows.len()==1{
        d.rect(PANEL,16.,259.,1408.,91.,6.);
        d.label("Word timing",30.,284.,15,TEXT);
        d.label("ASR   /   estimated",30.,311.,12,DIM);
        d.label("Select a word",1143.,284.,14,TEXT);
        d.label("Loop to audition the range",1143.,311.,12,DIM);
        let mut edges=[X;3];
        for (k,word) in list(&row["words"]).iter().enumerate(){
            let item=&word["source_samples"];
            let start=item[0].as_u64().unwrap_or(0).saturating_sub(origin);
            let end=item[1].as_u64().unwrap_or(0).saturating_sub(origin);
            if end<=start||end>n as u64{continue;}
            let title=word["text"].as_str().unwrap_or("");
            let left=rx(start as usize);
            let right=rx(end as usize);
            let width=(title.chars().count() as f64*7.8+14.).clamp(28.,175.);
            let x=((left+right-width)*0.5).clamp(X,X+W-width);
            let Some(t)=edges.iter().position(|&e|e<=x) else{continue};
            edges[t]=x+3.+width;
            let y=265.+t as f64*28.;
            let selected=s.edit.pick.is_some_and(|p|p.samples(s.time.hop())==[start as u32,end as u32]);
            btn(d,a(Knob::Word(k)),title,x,y,width,23.,if selected{GOLD}else{TEXT},
                selected||(start..end).contains(&(s.sample() as u64)));
            d.rect(if selected{GOLD}else{color(row,i)},left,y+23.,(right-left).max(1.),1.6,0.);
        }
    }
    d.label("REGIONS",26.,377.,12,DIM);
    for (k,r) in list(&score["regions"]).iter().take(6).enumerate(){
        let span=&r["samples"];
        let label=format!("{}  {:.2}s",r["label"].as_str().unwrap_or("Region"),span[0].as_f64().unwrap_or(0.)/48000.);
        let active=s.edit.pick.is_some_and(|p|span==&json!(p.samples(s.time.hop())));
        btn(d,a(Knob::Focus(k)),&label,110.+k as f64*151.,362.,143.,29.,GOLD,active);
    }
    d.end("Waveforms scaled per source   /   Click to seek",1415.,377.,13,DIM);
    let c=color(row,i);
    d.rect(PANEL,16.,406.,862.,385.,8.);
    d.label(name(row),34.,431.,18,c);
    d.label("DRY SPECTRUM",196.,432.,12,DIM);
    d.end("24 bands     /     -85 to -15 dBFS",855.,432.,12,DIM);
    let (x,w)=(93.,761.);
    for band in 0..NY{
        for j in 0..NX{
            let col=l.heat[band*NX+j] as usize*12/256;
            d.rect(HEAT[col],x+w*j as f64/NX as f64,456.+(NY-1-band) as f64*5.,w/NX as f64+0.3,5.25,0.);
        }
    }
    for (y,t) in [(460.,"12 kHz"),(515.,"900 Hz"),(572.,"65 Hz")]{d.end(t,83.,y,11,DIM);}
    if l.groups.is_empty(){
        d.rect(TEXT,x+needle*w,456.,1.,120.,0.);
        d.rect(PANEL,893.,406.,531.,385.,8.);
        let shot=b.bank.iter().find(|p|v["replace"]==p.id);
        let samples=shot.map_or(&l.pcm,|p|&p.pcm);
        let active=shot.map_or("Source",|p|p.id.as_str());
        d.label("Stereo peaks",34.,603.,14,TEXT);
        d.end(active,855.,603.,14,c);
        for ch in 0..2{
            let mid=651.+ch as f64*71.;
            d.end(["L","R"][ch],79.,mid,13,DIM);
            d.rect(FIELD,x,mid-33.,w,66.,3.);
            let scale=31./samples.iter().map(|p|p[ch].abs()).fold(0.001,f32::max) as f64;
            let hop=samples.len().div_ceil(480).max(1);
            for (j,chunk) in samples.chunks(hop).enumerate(){
                let peak=(chunk.iter().map(|p|p[ch].abs()).fold(0.,f32::max) as f64*scale).max(0.4);
                d.rect(c,x+w*(j*hop) as f64/samples.len() as f64,mid-peak,w*chunk.len() as f64/samples.len() as f64,2.*peak,0.);
            }
        }
        d.label(row["method"].as_str().unwrap_or(""),34.,772.,13,DIM);
        if l.events.is_empty(){
            d.label("Source evidence",913.,435.,18,TEXT);
            d.label(row["type"].as_str().unwrap_or("unknown"),913.,484.,16,c);
            d.label("No editable voiced group on this layer.",913.,530.,14,DIM);
            d.label("Select a speech layer to edit pitch, accents and timing.",913.,558.,14,DIM);
            return;
        }
        d.label("Event replacement",913.,435.,18,TEXT);
        btn(d,a(Knob::Replace(None)),"Original",1298.,418.,102.,32.,c,shot.is_none());
        let [lo,hi]=l.events[0];
        d.label(&format!("{} event(s)    /    first [{}, {})    /    {:.0} ms",l.events.len(),origin+lo as u64,
            origin+hi as u64,(hi-lo) as f64/48.),913.,474.,13,DIM);
        for (j,sample) in b.bank.iter().enumerate(){
            let key=Knob::Replace(Some(j));
            let x=914.+(j%2) as f64*249.;
            let y=505.+(j/2) as f64*51.;
            let label=&s.score["bank"][j]["label"];
            let short=label.as_str().unwrap_or("").chars().take(17).collect::<String>();
            btn(d,a(key),&format!("{}    /    {:.0} ms",short,sample.pcm.len() as f64/48.),
                x,y,235.,41.,MINT,on(key));
        }
        if b.bank.is_empty(){d.label("No one-shots in the project bank.",913.,532.,15,DIM);}
        d.label("Peak matched   /   Trimmed to each detected window",914.,731.,14,TEXT);
        d.label("The original layer stays available for A/B.",914.,761.,13,DIM);
        return;
    }
    d.label("F0",34.,602.,14,TEXT);
    d.label("Source",x,602.,12,DIM);
    d.label("Target",x+78.,602.,12,c);
    d.label("Nuclei",x+151.,602.,12,GOLD);
    d.end("Semitones above voice median",855.,602.,12,DIM);
    d.rect(FIELD,x,620.,w,112.,2.);
    for (y,t) in [(628.,"+6"),(676.,"0"),(724.,"-6")]{
        d.end(t,83.,y,12,DIM);
        d.rect(LINE,x,y,w,1.,0.);
    }
    let tx=|z:f64|x+w*z/n;
    let ty=|z:f64|676.-z.clamp(-6.8,6.8)*8.;
    for (j,g) in l.groups.iter().enumerate(){
        let sh=shape::Shape::new(&b.profiles,g,super::local(v,j));
        if super::current(v)==Some(j){d.rect(GOLD,tx(g.a as f64),616.,w*(g.b-g.a) as f64/n,2.,0.);}
        let mut dry=vec![];
        let mut wet=vec![];
        for j in g.a/480..g.b.div_ceil(480){
            let at=j*480+240;
            if at<g.a||at>=g.b{continue;}
            if l.hz[j]<=0.{
                if dry.len()>1{d.path(DIM,&dry,2.);d.path(c,&wet,1.6);}
                dry.clear();wet.clear();continue;
            }
            let st=12.*(l.hz[j]/l.median).log2();
            dry.push((tx(at as f64),ty(st)));
            wet.push((tx(sh.target(g,at)),ty(st+sh.delta(g,at))));
        }
        if dry.len()>1{d.path(DIM,&dry,2.);d.path(c,&wet,1.6);}
        for &p in l.nuclei.iter().filter(|&&p|g.a<=p&&p<g.b){
            d.rect(DIM,tx(p as f64),736.,1.,9.,0.);
            d.dot(GOLD,tx(sh.target(g,p)),749.,2.8);
        }
    }
    d.rect(TEXT,tx(needle*n),456.,1.,120.,0.);
    d.rect(TEXT,tx(needle*n),620.,1.,112.,0.);
    d.label(&format!("{} samples    /    {} nucleus candidates",n as usize,l.nuclei.len()),34.,771.,13,DIM);
    let now=origin+s.sample() as u64;
    if let Some(word)=list(&row["words"]).iter().find(|r|{
        let span=&r["source_samples"];
        span[0].as_u64().is_some_and(|a|now>=a)&&span[1].as_u64().is_some_and(|b|now<b)
    }){
        d.end(word["text"].as_str().unwrap_or(""),851.,771.,15,GOLD);
    }else{
        d.end(&format!("rev  {}",s.revision),855.,771.,12,DIM);
    }

    d.rect(PANEL,893.,406.,531.,385.,8.);
    d.label("Voice shape",913.,432.,18,TEXT);
    d.label("Fixed length",1036.,433.,12,MINT);
    let count=l.groups.len();
    let group=Knob::Group(None);
    btn(d,a(group),"Base",1145.,419.,50.,26.,c,on(group));
    let start=super::current(v).unwrap_or(0).saturating_sub(2).min(count.saturating_sub(4));
    for j in start..(start+4).min(count){
        let key=Knob::Group(Some(j));
        let edited=v["overrides"].get(j.to_string()).is_some();
        let x=1202.+(j-start) as f64*32.;
        btn(d,a(key),&format!("{}",j+1),x,419.,28.,26.,c,on(key));
        if edited{d.dot(GOLD,x+24.,420.,3.);}
    }
    btn(d,a(Knob::Revert),"Revert",1338.,419.,64.,26.,DIM,false);
    for (j,t) in ["Intonation","Accent","Rhythm"].iter().enumerate(){
        let y=476.+j as f64*41.;
        d.label(t,913.,y,14,TEXT);
        for k in 0..4{
            let key=Knob::Profile(j,k);
            btn(d,a(key),&format!("{}",k+1),1006.+k as f64*38.,y-14.,32.,28.,c,on(key));
        }
        let key=Knob::Mix(i,j+2);
        slider(d,s,key,1181.,y,163.,c);
        d.end(&format!("{:.0}%",drag(s,key)*100.),1402.,y,13,TEXT);
    }
    d.rect(LINE,913.,585.,488.,1.,0.);
    for (k,label,m) in [(5,"Pitch",8.),(6,"Slope",12.),(7,"Formant",4.)]{
        let x=914.+(k-5) as f64*170.;
        let key=Knob::Mix(i,k);
        d.label(label,x,608.,13,DIM);
        d.end(&format!("{:+.1} st",(drag(s,key)-0.5)*m),x+144.,608.,13,TEXT);
        slider(d,s,key,x,636.,144.,BLUE);
    }
    d.label("Pitch correction",913.,675.,14,TEXT);
    d.end("9 points per group   /   ±4 st",1402.,675.,12,DIM);
    for k in 0..9{
        let x=914.+k as f64*55.;
        let key=Knob::Point(k);
        let u=drag(s,key);
        d.mid(&format!("{:+.1}",u*8.-4.),x+22.,703.,12,if u==0.5{DIM}else{GOLD});
        slider(d,s,key,x,726.,44.,GOLD);
        d.mid(&format!("{:.0}%",k as f64*12.5),x+22.,759.,11,DIM);
    }
}
