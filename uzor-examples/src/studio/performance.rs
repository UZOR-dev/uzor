//! Reactive art feeds. All gestures register regular Studio actions.
use super::*;
use std::f64::consts::TAU;

const LIME:&str="#CEFF35";
const BLACK:&str="#0b0c11";
const BLUE:&str="#8074fc";

pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,shot:&Shot,id:usize){
    let beat=s.time.beat(s.frame);
    let mix=s.mix.levels[s.frame as usize].map(f64::from);
    let kick=mix[0];
    match id{
        22=>{
            chrome(d,beat,kick,mix[3]);
            d.hit(Action::Deck(Op::Dial(3)),108.,108.,594.,594.);
        }
        23=>laser(d,s,beat,kick),
        24=>orbit(d,s,beat,kick),
        25=>terrain(d,s,beat,kick),
        26=>step_desk(d,s,shot),
        _=>{}
    }
}

// A closed trefoil swept with a circular section. Project ring vertices
// orthographically, depth test individual fragments and reflect a virtual
// studio light rig in the interpolated surface normal.
#[derive(Clone, Copy, Default)]
struct P(f32,f32,f32);
impl P{
    fn add(self,q:P)->P{P(self.0+q.0,self.1+q.1,self.2+q.2)}
    fn scale(self,v:f32)->P{P(self.0*v,self.1*v,self.2*v)}
    fn unit(self)->P{self.scale(1./(self.0*self.0+self.1*self.1+self.2*self.2).sqrt().max(0.00001))}
    fn cross(self,q:P)->P{P(self.1*q.2-self.2*q.1,self.2*q.0-self.0*q.2,self.0*q.1-self.1*q.0)}
}
#[derive(Clone,Copy,Default)]
struct Vertex{p:P,n:P}
const WIDTH:usize=768;
struct Raster{
    z:Vec<f32>,
    rgba:Vec<u8>,
    light:(f32,f32),
}

impl Raster{
    fn shade(&self,n:P,z:f32)->[u8;4]{
        let P(x,y,h)=n.unit();
        let (sin,cos)=self.light;
        let (rx,ry,rz)=(2.*x*h,2.*y*h,2.*h*h-1.);
        let u=rx*cos+rz*sin;
        let v=ry+0.22*(rz*cos-rx*sin)+0.22*u*u;
        let strip=|d:f32,w:f32|(1.-d.abs()/w).clamp(0.,1.);
        let rim=(1.-h.abs()).powi(4);
        let spec=strip(v+0.56,0.07)+0.45*strip(v+0.48,0.043)
            +0.98*strip(u-0.8,0.065)*strip(v,0.7)+0.9*rim+0.58*strip(v-0.48,0.035);
        let acid=strip(v-0.26,0.18)+0.6*strip(u+0.83,0.13);
        let cold=strip(v+0.24,0.24)*0.43+strip(v-0.82,0.23)*0.88;
        let silver=if v< -0.02{0.12+0.78*strip(v+0.75,0.44)}else{0.03+0.46*strip(v-0.1,0.18)};
        let depth=(0.76+z*0.00092).clamp(0.43,1.);
        let tone=|base:f32|((base+silver)*depth*255.+spec*260.).clamp(0.,255.) as u8;
        [tone(0.70*acid+0.32*cold),tone(1.05*acid+0.36*cold),tone(0.08*acid+0.84*cold+0.028),255]
    }
    fn triangle(&mut self,a:Vertex,b:Vertex,c:Vertex){
        let (p,q,r)=(a.p,b.p,c.p);
        let det=(q.0-p.0)*(r.1-p.1)-(q.1-p.1)*(r.0-p.0);
        if det.abs()<0.00001{return;}
        let x0=p.0.min(q.0).min(r.0) as usize;
        let y0=p.1.min(q.1).min(r.1) as usize;
        let x1=(p.0.max(q.0).max(r.0).ceil() as usize).min(WIDTH);
        let y1=(p.1.max(q.1).max(r.1).ceil() as usize).min(WIDTH);
        for y in y0..y1{
            for x in x0..x1{
                let (dx,dy)=(x as f32+0.5-p.0,y as f32+0.5-p.1);
                let u=(dx*(r.1-p.1)-dy*(r.0-p.0))/det;
                let v=((q.0-p.0)*dy-(q.1-p.1)*dx)/det;
                let w=1.-u-v;
                if u< -0.0001||v< -0.0001||w< -0.0001{continue;}
                let at=y*WIDTH+x;
                let depth=p.2*w+q.2*u+r.2*v;
                if self.z[at]>=depth{continue;}
                self.z[at]=depth;
                let shade=self.shade(a.n.scale(w).add(b.n.scale(u)).add(c.n.scale(v)),depth);
                self.rgba[4*at..4*at+4].copy_from_slice(&shade);
            }
        }
    }
}

fn chrome(d:&mut Canvas<'_>,beat:f64,kick:f64,lead:f64){
    if d.c.image_painter().is_none(){return;}
    const RINGS:usize=260;
    const SEG:usize=42;
    let angle=(beat*TAU/16.) as f32;
    let (a,b)=(angle*0.55).sin_cos();
    let (c,e)=(angle*0.8).sin_cos();
    let at=|t:f32|{
        let r=189.+69.*(3.*t).cos();
        let x=r*(2.*t).cos();
        let y=r*(2.*t).sin();
        let z=94.*(3.*t).sin();
        let h=y*b-z*a;
        P(x*e-h*c,x*c+h*e,z*b+y*a)
    };
    let ring=|i:usize|{
        let t=std::f32::consts::TAU*(i%RINGS) as f32/RINGS as f32;
        let p=at(t);
        let tangent=at(t+0.001).add(at(t-0.001).scale(-1.)).unit();
        let u=tangent.cross(P(-a*c,a*e,-b)).unit();
        let v=tangent.cross(u);
        let radius=60.+16.*kick as f32+11.*lead as f32*(6.*t-angle*6.).sin();
        std::array::from_fn::<_,SEG,_>(|j|{
            let (s,c)=(j as f32*std::f32::consts::TAU/SEG as f32).sin_cos();
            let n=u.scale(c).add(v.scale(s));
            Vertex{p:p.add(n.scale(radius)).add(P(384.,384.,0.)),n}
        })
    };
    let mut surface=Raster{z:vec![f32::NEG_INFINITY;WIDTH*WIDTH],rgba:vec![0;WIDTH*WIDTH*4],light:(angle*2.).sin_cos()};
    let mut prev=ring(0);
    for i in 1..=RINGS{
        let next=ring(i);
        for j in 0..SEG{
            let k=(j+1)%SEG;
            surface.triangle(prev[j],next[j],next[k]);
            surface.triangle(next[k],prev[k],prev[j]);
        }
        prev=next;
    }
    if let Some(target)=d.c.image_painter(){
        target.draw_image_rgba(&surface.rgba,WIDTH as u32,WIDTH as u32,0.,0.,810.,810.);
    }
}

fn laser(d:&mut Canvas<'_>,s:&Studio,beat:f64,kick:f64){
    d.rect("#080911",0.,0.,1440.,810.,0.);
    let bins=s.mix.spectrum(s.frame,s.time.hop());
    let phase=beat*TAU/16.;
    let peak=s.mix.peaks[s.frame as usize] as f64;
    let cx=720.+110.*phase.sin();
    let cy=405.+59.*(2.*phase).sin();
    d.c.save();
    d.c.begin_path();
    d.c.rect(0.,0.,1440.,810.);
    d.c.clip();
    for j in (0..28).rev(){
        let t=(j as f64+(beat*1.35).fract())/28.;
        let radius=52.+1100.*t.powf(2.28)+kick*10.;
        let pts:[_;157]=std::array::from_fn(|i|{
            let f=i as f64/156.;
            let a=f*TAU;
            let freq=(f*60.-30.).abs().min(29.) as usize;
            let turn=phase*1.4+t*3.1;
            let r=radius*(1.+0.092*(6.*a+turn*3.).cos()+0.094*(3.*a-turn*4.).sin()
                +0.17*bins[freq]*peak);
            (cx+r*(a+turn).cos()*1.27+t*(720.-cx),cy+r*(a+turn).sin()+t*(405.-cy))
        });
        let ink=if j%7==0{LIME}else if j%7==1{"#e6f4ff"}else{BLUE};
        d.c.set_global_alpha(0.06+t*(0.66+0.19*kick));
        d.path(ink,&pts,0.82+t*2.7);
        if j%7==0{
            d.c.set_global_alpha(0.13);
            d.path(ink,&pts,10.);
        }
    }
    d.c.restore();
    for i in 0..3{d.hit(Action::Deck(Op::Dial(i+3)),i as f64*480.,0.,480.,810.);}
}

// Mirror the log spectrum around the vertical axis to close the polar trace.
fn orbit(d:&mut Canvas<'_>,s:&Studio,beat:f64,kick:f64){
    let bins=s.mix.spectrum(s.frame,s.time.hop());
    let pos=|turn:f64,length:f64|{
        let (y,x)=((turn-0.25)*TAU).sin_cos();
        (405.+x*length,405.+y*length)
    };
    let ring=|d:&mut Canvas<'_>,r:f64,col:&str,width:f64|{
        d.c.begin_path();
        d.c.arc(405.,405.,r,0.,TAU);
        d.c.set_stroke_color(col);
        d.c.set_stroke_width(width);
        d.c.stroke();
    };
    d.c.save();
    d.c.set_line_cap("round");
    d.dot("#0b0e19",405.,405.,362.);
    for r in [111.,174.,234.,294.,361.]{
        ring(d,r,"#323447",1.3);
    }
    for i in 0..120{
        let t=i as f64/120.;
        let on=i%10==0;
        d.path(if on{TEXT}else{DIM},&[pos(t,353.),pos(t,if on{368.}else{357.})],if on{2.8}else{1.1});
    }
    let ratio=|t:f64|{
        let k=(t*58.-29.).abs().min(29.);
        let i=k as usize;
        bins[i]+k.fract()*(bins[(i+1).min(29)]-bins[i])
    };
    for pass in 0..16{
        let f=pass as f64/15.;
        let pts:[_;241]=std::array::from_fn(|i|{
            let t=i as f64/240.;
            let phi=t*TAU;
            let r=131.+(36.+129.*f+25.*kick)*ratio(t)
                +14.*(phi*4.+beat*0.8-3.*f).cos()+6.*(phi*9.-beat*1.6+f*2.).sin();
            pos(t,r)
        });
        let ink=if pass==15{LIME}else if pass<7{"#9778fc"}else{"#a6f6eb"};
        d.c.set_global_alpha(0.3+0.65*f);
        d.path(ink,&pts,if pass==15{3.6}else{1.5});
        if pass==15{
            d.c.set_global_alpha(0.14);
            d.path(ink,&pts,13.);
        }
    }
    d.c.set_global_alpha(1.);
    for i in 0..16{
        let t=i as f64/16.;
        let (x,y)=pos(t,332.);
        let active=s.time.step(s.frame) as usize%16==i;
        let over=d.hit(Action::Deck(Op::Step(i)),x-27.,y-27.,54.,54.);
        d.dot(if over||active{LIME}else{TEXT},x,y,if active||over{9.}else{3.});
    }
    let (x,y)=pos(beat/4.,361.);
    d.dot(TEXT,x,y,8.);
    let step=s.time.step(s.frame);
    d.mid("BAR   /   STEP",405.,364.,15,DIM);
    d.mid(&format!("{:02} · {:02}",1+step/16,1+step%16),405.,407.,43,TEXT);
    d.mid(&format!("{}  BPM",s.score["bpm"]),405.,449.,17,LIME);
    d.hit(Action::Play,319.,343.,172.,122.);
    d.c.restore();
}

// Reconstruct the visible history from the mix, so any cold seek yields
// exactly the same landscape. Distant crests are occluded by nearer rows.
fn terrain(d:&mut Canvas<'_>,s:&Studio,beat:f64,kick:f64){
    let hop=s.time.hop();
    let angle=(beat*TAU/16.).sin();
    d.c.save();
    d.c.set_line_join("round");
    for row in (0..32).rev(){
        let f=row as f64/31.;
        let bins=s.mix.spectrum(s.frame.saturating_sub(row),hop);
        let width=680.-196.*f;
        let x=405.-width/2.+(f-0.5)*angle*64.;
        let y=708.-385.*f;
        let mut points=Vec::with_capacity(120);
        for i in 0..=116{
            let u=i as f64/116.;
            let ix=(i/4).min(28);
            let t=(u*29.-ix as f64).clamp(0.,1.);
            let v=bins[ix]+(bins[ix+1]-bins[ix])*t*t*(3.-2.*t);
            let lift=(0.5*TAU*u).sin().sqrt()*(211.+50.*kick)*(0.86+0.14*(f*TAU+beat).sin());
            points.push((x+u*width,y-v*lift+angle*(u-0.5)*56.));
        }
        points.extend([(x+width,y+28.),(x,y+28.)]);
        d.path("#0b0c16",&points,0.);
        let c=if row==0{LIME}else if row<7{"#f0fcf8"}else if row<16{"#76e0e9"}else if row<25{"#998dff"}else{"#ef8da8"};
        d.path(c,&points[..117],if row==0{4.}else{1.8});
    }
    d.c.restore();
    for (i,label) in ["LOW","MID","HIGH"].iter().enumerate(){
        let x=65.+227.*i as f64;
        let hover=d.hit(Action::Deck(Op::Dial(i+3)),x,106.,227.,665.);
        d.mid(label,x+112.,759.,15,if hover{LIME}else{DIM});
    }
}

// Pads and the oscilloscope are backed by the same state as the small
// instrument rack. The caption of each row comes from the source score.
fn step_desk(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    d.rect(BLACK,0.,0.,1440.,810.,0.);
    let step=s.time.step(s.frame) as usize;
    let col=step%16;
    let tones=[LIME,"#ff7b51","#8beaff","#b18eff"];
    let labels=["KICK","CLAP","HAT","BELL"];
    d.label("UZOR    /    SEQUENCER",54.,60.,26,TEXT);
    d.end(&format!("{:02}   –   {:02}      /      {} BPM",step/16+1,col+1,s.score["bpm"]),1386.,60.,26,TEXT);
    d.rect("#24252d",52.,105.,1336.,156.,9.);
    for i in 0..=32{d.rect("#353640",76.+i as f64*40.,121.,1.,124.,0.);}
    let wave=s.mix.scope(s.frame,s.time.hop());
    let points:[_;144]=std::array::from_fn(|i|
        (76.+i as f64*1280./143.,183.-(wave[i]*109.).clamp(-73.,73.)));
    d.path(LIME,&points,3.8);
    d.hit(Action::Deck(Op::Dial(4)),52.,105.,1336.,156.);
    for i in 0..16{
        let x=169.+76.5*i as f64;
        let over=d.hit(Action::Deck(Op::Step(i)),x,280.,68.,50.);
        d.mid(&format!("{:02}",i+1),x+34.,304.,23,if over||i==col{LIME}else{DIM});
        if i==col{d.rect(LIME,x,331.,68.,5.,1.);}
        for k in 0..4{
            let y=350.+102.*k as f64;
            let p=shot.cells[k][i];
            let hit=d.hit(Action::Pad(k,i),x,y,68.,90.);
            let accent=if i==col||hit{TEXT}else{tones[k]};
            d.rect(if p>0{accent}else if i==col{"#60606a"}else if i/4%2==1{"#26272d"}else{"#33343c"},x,y,68.,90.,6.);
            if p==0{d.dot(if hit{TEXT}else{"#14161d"},x+34.,y+44.,5.);}
            else{
                for j in 0..p{
                    let py=if p==1{y+45.}else{y+39.+12.*j as f64};
                    d.rect(BLACK,x+18.,py-3.,32.,6.,2.);
                }
            }
        }
    }
    for k in 0..4{
        let y=350.+102.*k as f64;
        let label=s.score["rowLabels"][k].as_str().unwrap_or(labels[k]);
        let hover=d.hit(Action::Deck(Op::Voice(k)),42.,y,112.,90.);
        if s.deck.voice==k||hover{d.rect(tones[k],46.,y+4.,6.,82.,0.);}
        d.label(&clip(label,6),67.,y+44.,23,tones[k]);
    }
}

// The upper register shows immutable source estimates. Lower panels are
// the editable mix and trigger grid. Seeking never retriggers a gesture.
pub(super) fn analysis(d:&mut Canvas<'_>,s:&Studio,shot:&Shot){
    if model::source_only(&s.score){return super::media_desk::draw(d,s);}
    let info=&s.score["transcription"];
    let cells=model::list(&info["steps"]);
    let step=s.time.step(s.frame) as usize;
    let bar=step/16;
    let estimated=info["method"]=="estimated";
    let lanes=model::analysis_lanes(&s.score);
    let this_bar=&cells[(bar*16).min(cells.len())..((bar+1)*16).min(cells.len())];
    let drums=!estimated||lanes.contains(&0)&&this_bar.iter().any(|c|
        model::list(&c["velocity"]).iter().take(3).any(|x|x.as_u64().unwrap_or(0)>0));
    let pitched=!estimated||cells.iter().any(|c|c["pitch"].is_number());
    if estimated&&lanes.is_empty(){
        d.rect("#11151d",0.,0.,1404.,720.,12.);
        d.label("Source",23.,37.,26,TEXT);
        d.mid("No audible signal",702.,315.,28,TEXT);
        d.mid("No notes, tempo or instrument parts detected",702.,353.,16,DIM);
        key(d,Op::Focus(11),"Timeline",630.,400.,144.,40.,JADE,false);
        return;
    }
    d.rect("#11151d",0.,0.,1404.,720.,12.);
    d.label("Transcription",23.,33.,22,TEXT);
    let tempo=model::tempo_source(&s.score);
    let status=if tempo=="fixed"{"FIXED TEMPO".into()}
        else if tempo=="unresolved"{"TEMPO UNCERTAIN".into()}
        else if info["method"]=="estimated"{
        format!("EST.   /   PULSE {:.0}%",100.*info["confidence"].as_f64().unwrap_or(0.))
    }else if info["method"]=="authored"{"AUTHORED    /    SOURCE".into()}
        else{"LIVE     /     NO SOURCE ANALYSIS".into()};
    d.label(&status,191.,22.,12,JADE);
    let key_hint=&info["key"];
    let hint=match key_hint["status"].as_str(){
        Some("estimated")=>format!("{} {}?",key_hint["tonic"].as_str().unwrap_or(""),
            if key_hint["mode"]=="minor"{"min"}else{"maj"}),
        Some("ambiguous"|"insufficient")=>"key ?".into(),
        _=>format!("BAR {:02}",bar+1),
    };
    let label=if tempo=="unresolved"{format!("Grid {}",s.score["bpm"])}else{format!("{} BPM",s.score["bpm"])};
    d.label(&format!("{label}  /  {hint}"),191.,44.,14,TEXT);
    let left=86.;
    let dx=45.4;
    let note=|i:usize|model::pitch(&s.score,i).map(i32::from);
    let lowest=(0..16).filter_map(|i|note(bar*16+i)).min().unwrap_or(36);
    let highest=(0..16).filter_map(|i|note(bar*16+i)).max().unwrap_or(71);
    let lo=(lowest/12*12).max(0);
    let rows=(highest-lo+1).max(24);
    let dy=206./rows as f64;
    let freq_name=|n:i32|format!("{}{}",["C","C#","D","D#","E","F","F#","G","G#","A","A#","B"][n as usize%12],n/12-1);
    if !cells.is_empty(){
        if pitched{key(d,Op::Rescore,"FM notes",375.,15.,104.,36.,LILAC,s.score["rescore"]==true);}
        if drums{key(d,Op::Redrum,"Drum kit",486.,15.,98.,36.,RED,s.score["redrum"]==true);}
        if pitched&&step<cells.len(){
            let current=note(step).map(freq_name).unwrap_or_else(||"Rest".into());
            let edited=s.score["pitchEdits"].get(step.to_string()).is_some();
            key(d,Op::Pitch(-1),"-",595.,15.,36.,36.,TEXT,false);
            key(d,Op::Pitch(0),&current,635.,15.,66.,36.,GOLD,edited);
            key(d,Op::Pitch(1),"+",705.,15.,36.,36.,TEXT,false);
            if edited{key(d,Op::Revert,"Reset",748.,15.,77.,36.,DIM,false);}
        }
    }
    d.rect(BASE,19.,67.,806.,303.,5.);
    for n in 0..rows{
        let y=294.-(n+1) as f64*dy;
        if (n+lo)%12==0{
            d.label(&freq_name(n+lo),32.,y,13,DIM);
            d.rect(EDGE,left,y,16.*dx,1.,0.);
        }
    }
    for i in 0..16{
        let x=left+dx*i as f64;
        let active=step%16==i;
        let hot=d.hit(Action::Deck(Op::Step(i)),x,75.,dx,286.);
        if active||hot{
            d.rect(if active{"#24352e"}else{CARD},x,75.,dx,286.,2.);
        }
        let tick=bar*16+i;
        d.rect(if i%4==0{"#535a68"}else{"#282d38"},x,76.,1.,268.,0.);
        if let Some(pitch)=note(tick){
            let y=294.-(pitch-lo+1) as f64*dy;
            d.rect(if active{TEXT}else{LIME},x+2.,y-3.,dx-4.,dy.max(6.),2.);
            d.mid(&freq_name(pitch),x+dx/2.,y+17.,12,GOLD);
        }
        if let Some(row)=cells.get(tick){
            for &k in &lanes{
                if k==0&&!drums{continue;}
                let level=row["levels"][k].as_f64().unwrap_or(0.).clamp(0.,1.);
                let h=36.*level.sqrt();
                d.rect(INKS[k],x+5.+k as f64*7.,340.-h,5.,h,1.);
            }
        }
        d.mid(&format!("{:02}",i+1),x+dx/2.,354.,12,if active{LIME}else{DIM});
    }
    if cells.is_empty(){d.mid("Open an analyzed project to inspect note estimates",448.,184.,18,DIM);}
    d.label("MIDI",30.,78.,11,DIM);
    d.label("RMS",30.,330.,11,DIM);
    d.rect(BASE,842.,14.,550.,313.,7.);
    mount(d,s,shot,Rect::new(845.,17.,544.,306.),2);
    button(d,Action::Play,if s.playing{"Pause"}else{"Play"},846.,337.,100.,37.,JADE,s.playing);
    key(d,Op::Focus(18),"Wave",953.,337.,104.,37.,GOLD,false);
    key(d,Op::Focus(11),"Timeline",1064.,337.,115.,37.,TEXT,false);
    if drums{key(d,Op::Focus(26),"Sequencer",1186.,337.,198.,37.,LILAC,false);}
    else if s.score["review"].is_object(){key(d,Op::Focus(55),"Source",1186.,337.,198.,37.,JADE,false);}
    let at=s.frame as f64/s.time.frames.max(1) as f64;
    let r=Rect::new(19.,385.,1365.,48.);
    d.hit(Action::Seek,r.x,r.y,r.width,r.height);
    uzor::ui::widgets::universal::performance::wave(d.c,r,ink(JADE),&s.mix.peaks,at);
    if estimated{
        d.rect(BASE,19.,451.,1366.,251.,7.);
        d.label("Source bands",39.,480.,17,TEXT);
        d.label("Estimated from the mix",201.,480.,14,DIM);
        let bands=lanes.iter().copied().filter(|&k|k!=0||drums).collect::<Vec<_>>();
        let count=bands.len().max(1);
        for (row,k) in bands.into_iter().enumerate(){
            let y=494.+(row as f64+0.5)*196./count as f64;
            let name=CHANNELS[k];
            key(d,Op::Stem(k),model::band_label(k),35.,y-15.,103.,30.,INKS[k],s.deck.channel==k);
            key(d,Op::Mute(k),"M",149.,y-15.,39.,30.,RED,s.score["mute"][name]==true);
            key(d,Op::Solo(k),"S",195.,y-15.,39.,30.,JADE,s.score["solo"]==name);
            for j in 0..16{
                let Some(row)=cells.get(bar*16+j) else{continue};
                let level=row["levels"][k].as_f64().unwrap_or(0.).clamp(0.,1.);
                let x=260.+j as f64*68.;
                let over=d.hit(Action::Deck(Op::Step(j)),x,y-16.,66.,32.);
                d.rect(if over||j==step%16{"#344452"}else{CARD},x,y-16.,65.,32.,3.);
                let h=level.sqrt()*14.;
                if h>0.1{d.rect(INKS[k],x+4.,y-h,57.,2.*h,2.);}
            }
        }
        let status=if drums{"Rhythm detected"}else if pitched{"Dominant pitch"}else{"No note evidence"};
        d.end(status,1344.,480.,14,JADE);
    }else{
        mount(d,s,shot,Rect::new(10.,451.,864.,252.),5);
        mount(d,s,shot,Rect::new(890.,448.,503.,255.),14);
    }
}
