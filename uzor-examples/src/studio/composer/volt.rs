//! VOLT RUN. Six bars of two-step, a continuous Reese under the break
//! and a monophonic acid line. All voice onsets refer to the dry clock.
use super::{Grid,Parts,dsp::{self,Pair,Rng,SR,hz,samples}};
use serde_json::{Value,json};
use std::f64::consts::{PI,TAU};

pub(super) const N:usize=248*1600;
const BEAT:f64=60./174.;
fn gate_steps()->[usize;3]{
    super::super::ride::GATES.map(|(beat,_)|(beat*4.).round() as usize)
}

// The second approach leaves beat 12 empty. Gates land on straight
// backbeats, even when the ghost notes and hats behind them are swung.
const BREAK:[[&str;3];6]=[
    ["X.........X.....","....X..x.x..X..x","x.Xx..X.x.Xx.xX."],
    ["X.......x.X.....","....X..x....X.xx","..X.x.Xxx.X...Xx"],
    ["X..x......X...x.","....X.x..x..X..x","x.XX..Xxx.XX..X."],
    ["......x.X.X.....","....X..x.x..X.x.","....XxX.x.Xx..X."],
    ["X.......x.X....x","....X..x....X.x.","x.X.x.Xxx.Xxx.X."],
    ["X.....x...X.X...","....X..x.x.xX...","x.Xx..X.x.X.X..."],
];
// Positive pitches are accented. Negative pitches are the quieter pick-ups.
const RIFF:[[i8;16];6]=[
    [ 54,  0,-54, 61,  0,-57, 54,  0, 64,-66,  0,-61,  0, 57,-56,  0],
    [ 54,  0,-54, 61, 66,  0,  0,-64, 61,  0,-57, 54,  0,-52,-54, 57],
    [ 59,  0,-54, 61,  0,-57, 59,  0, 64,-66,  0,-69, 71,  0,  0,  0],
    [  0,  0,  0,  0, 66,  0,-66, 64, 61,  0,-57, 54,  0,-54,-57, 61],
    [ 66,  0,-54, 73,  0,-69, 66,  0, 76,-78,  0,-73,  0, 69,-68,  0],
    [ 66,  0,-54, 61, 78,  0,  0,-76, 73,  0,-69,-61, 66,  0,  0,  0],
];

fn at(step:usize)->usize{samples(step as f64*BEAT*0.25)}

fn noise(rng:&mut Rng,seconds:f64,lo:f64,hi:f64)->Vec<f64>{
    let mut x=(0..samples(seconds)).map(|_|rng.noise()).collect::<Vec<_>>();
    dsp::band(&mut x,lo,hi,2);
    x
}

pub(super) fn drum(k:usize,accent:bool,open:bool,rng:&mut Rng,tone:f64,drive:f64)->Vec<f64>{
    let mut x=match k{
        0=>noise(rng,0.22,1700.,7800.),
        1=>noise(rng,0.28,980.,13300.),
        _=>noise(rng,if open{0.25}else{0.081},5800.,17800.),
    };
    let skin=if accent{198.}else{rng.uniform(241.,275.)};
    let mut body=0_f64;
    let detune=rng.uniform(0.978,1.022);
    for (i,s) in x.iter_mut().enumerate(){
        let t=i as f64/SR;
        let decay=|tau:f64|(-t/tau).exp();
        let y=match k{
            0=>{
                let phase=TAU*(48.*t+1.51*(1.-decay(0.016))+0.26*(1.-decay(0.0015)));
                let punch=phase.sin()+0.19*(phase*2.-0.2).sin()*decay(0.028);
                1.53*punch*decay(0.067)+(*s*0.42+0.24*(t*TAU*1390.).sin())*decay(0.0039)
            }
            1=>{
                let snap=TAU*(skin*t+0.65*(1.-decay(0.0065)));
                let shell=0.98*snap.sin()+0.39*(1.71*snap+0.3).sin()*decay(0.019);
                let rim=0.44*(4.67*snap).sin()*decay(0.005);
                body+=0.41*(*s-body);
                let wires=(0.43* *s+0.83*body)*decay(if accent{0.065}else{0.029});
                let flam=if t<0.011{0.}else{0.27*body*((0.011-t)/0.014).exp()};
                shell*decay(if accent{0.04}else{0.026})+rim+wires+flam
            }
            _=>{
                let metal=[3367.,4233.,5096.,6657.,8119.,9781.].iter()
                    .map(|w|(w*TAU*t*detune).sin()).sum::<f64>();
                (0.68* *s+0.25*metal)*(0.26*decay(0.0031)+decay(if open{0.078}else{0.017}))
            }
        };
        *s=(y*drive*[1.69,1.84,1.03][k]).tanh();
    }
    dsp::band(&mut x,[30.,126.,5340.][k],([8500.,13000.,17400.][k]*tone.sqrt()).min(20600.),2);
    dsp::fade(&mut x,0.00028,0.016);
    x
}

// A discontinuity correction on both sides of each ramp wrap keeps the
// upper harmonics smooth as the bass and the portamento change pitch.
pub(super) fn saw(p:f64,d:f64)->f64{
    let y=2.*p-1.;
    if p<d{y+(1.-p/d).powi(2)}
    else if p>1.-d{y-(1.-(1.-p)/d).powi(2)}
    else{y}
}

// Topology-preserving state-variable filter. k is reciprocal resonance.
#[derive(Default)]
struct Pole{integral:f64,level:f64}
impl Pole{
    fn tick(&mut self,x:f64,g:f64,k:f64)->(f64,f64){
        let band=(self.integral+g*(x-self.level))/(1.+g*(g+k));
        let low=self.level+g*band;
        self.integral=2.*band-self.integral;
        self.level=2.*low-self.level;
        (low,band)
    }
}

struct Acid{
    sample:usize,pitch:u8,end:usize,slide:bool,accent:bool,
}

fn lead(notes:&[Acid],tone:f64,drive:f64)->Vec<Pair>{
    let mut x=vec![0.;N];
    let (mut front,mut back)=(Pole::default(),Pole::default());
    let (mut phase,mut freq,mut dest)=(0.,hz(54.),hz(54.));
    let (mut gate,mut contour,mut bright)=(0_f64,0_f64,0_f64);
    let (mut end,mut head)=(0,0);
    for (i,y) in x.iter_mut().enumerate(){
        if let Some(n)=notes.get(head).filter(|n|n.sample==i){
            head+=1;
            dest=hz(n.pitch as f64);
            if !n.slide{freq=dest;contour=1.;}
            if n.accent{bright=1.;contour=contour.max(0.7);}
            end=n.end;
        }
        let beat=i as f64/(SR*BEAT);
        let shape=dsp::interp(&[(0.,0.78),(2.,0.49),(5.,0.94),(7.,0.37),(11.5,1.1),
            (13.,0.57),(15.,0.35),(17.,0.84),(19.,0.44),(21.,1.1),(23.,0.66)],beat);
        freq+=(dest-freq)*0.00096;
        contour*=0.99961;
        bright*=0.99972;
        gate+=if i<end{(1.-gate)*0.017}else{-gate*0.0039};
        let cutoff=156.+freq*0.89+contour*(490.+1790.*shape)*(1.+bright*0.91);
        let g=(PI*(tone*cutoff).min(7700.)/(2.*SR)).tan();
        let d=freq/(2.*SR);
        // Two substeps at 96 kHz, with soft saturation and a second filter
        // above the resonance to contain the edge of the pulse oscillator.
        for _ in 0..2{
            phase=(phase+d).fract();
            let ramp=saw(phase,d);
            let pulse=saw((phase+0.53).fract(),d);
            let input=0.83*ramp-0.31*pulse;
            let (low,band)=front.tick(input,g,0.205+0.044*bright);
            let (body,_)=back.tick((low*0.85+band*0.26).tanh(),g*1.27,1.44);
            *y+=0.5*((body+0.17*ramp)*2.34*drive).tanh();
        }
        *y*=gate*(0.14+0.086*bright);
    }
    dsp::band(&mut x,142.,8400.,2);
    let mut out:Vec<Pair>=x.into_iter().map(|s|[s,s]).collect();
    let wet=dsp::echo(&out,0.75*SR*BEAT,0.46,4,540.,5300.);
    dsp::mix(&mut out,0,&wet,0.255);
    out
}

// Sub and saw layers share the same portamento. Filter the beating pair
// separately so cancellation between detuned ramps cannot take out the sub.
fn bass(tone:f64,drive:f64,events:&mut Vec<Value>)->Vec<Pair>{
    // Step, fundamental, number of sixteenths before release.
    let notes=[
        (0,30,7),(7,30,3),(10,37,3),(13,33,3),
        (16,30,4),(20,30,3),(23,28,3),(26,30,4),(30,33,2),
        (32,35,6),(38,33,4),(42,28,5),
        (52,30,5),(57,37,3),(60,33,2),(62,28,2),
        (64,30,7),(71,30,3),(74,37,3),(77,33,3),
        (80,30,4),(84,30,4),(88,28,2),(90,37,2),(92,30,4),
    ];
    let mut low=vec![0.;N];
    let mut top=[vec![0.;N],vec![0.;N]];
    let (mut center,mut left,mut right)=(0.,0.22,0.55);
    let (mut freq,mut dest)=(hz(30.),hz(30.));
    let (mut head,mut release,mut gate,mut hit)=(0,0,0.,0.);
    for (i,s) in low.iter_mut().enumerate(){
        if let Some(&(step,midi,duration))=notes.get(head).filter(|n|at(n.0)==i){
            head+=1;
            dest=hz(midi as f64);
            hit=1.;
            release=at(step+duration)-301;
            events.push(json!({"type":"bass","sample":i,"midi":midi,"end":release.min(N)}));
        }
        let beat=i as f64/(SR*BEAT);
        let wobble=(TAU*(beat*0.49+0.12*(beat*PI).sin())).sin();
        freq+=(dest-freq)*0.00155;
        gate+=if i<release{(1.-gate)*0.006}else{-gate*0.0021};
        hit*=0.99973;
        let delta=freq/SR;
        let drift=(0.68+0.32*wobble)/SR;
        center=(center+delta).fract();
        left=(left+delta-drift).fract();
        right=(right+delta+drift).fract();
        let phase=TAU*center;
        *s=gate*0.339*dsp::drive(phase.sin()+0.135*(2.*phase).sin(),1.08*drive);
        let a=saw(left,delta-drift);
        let b=saw(right,delta+drift);
        let teeth=(3.*phase+(1.6+wobble)*phase.sin()).sin();
        for (c,(l,r)) in [(a,b),(b,a)].into_iter().enumerate(){
            let signal=(0.84*l+0.53*r+0.15*teeth)*(1.9+1.48*hit+0.45*wobble);
            top[c][i]=0.186*gate*(signal*drive).tanh();
        }
    }
    dsp::low(&mut low,169.,2);
    for mid in &mut top{dsp::band(mid,125.,1990.*tone,2);}
    low.into_iter().enumerate().map(|(i,x)|[x+top[0][i],x+top[1][i]]).collect()
}

fn keys(rng:&mut Rng,tone:f64,events:&mut Vec<Value>)->Vec<Pair>{
    let mut out=vec![[0.;2];N];
    const V:[[u8;4];4]=[[57,61,64,68],[54,59,61,66],[57,61,62,66],[56,59,61,66]];
    for (step,voicing,decay) in [
        (0,0,0.31),(6,0,0.12),(14,3,0.10),(20,0,0.31),(26,2,0.14),
        (32,1,0.29),(38,2,0.16),(42,3,0.32),(52,0,0.42),(60,2,0.11),
        (64,0,0.25),(70,0,0.09),(78,3,0.14),(84,0,0.28),(92,0,0.32),
    ]{
        let at=at(step);
        events.push(json!({"type":"stab","sample":at,"midi":V[voicing]}));
        for (j,midi) in V[voicing].into_iter().enumerate(){
            let f=hz(midi as f64+rng.uniform(-0.057,0.057));
            let mut voice:Vec<_>=(0..samples(3.2*decay).min(N-at)).map(|i|{
                let t=i as f64/SR;
                let env=(-t/decay).exp();
                let a=TAU*f*t;
                let chime=(a+1.63*(a*2.013).sin()*env.powi(3)).sin();
                let pair=saw((f*1.005*t).fract(),f*1.005/SR)+saw((f*0.995*t).fract(),f*0.995/SR);
                (chime*0.52+pair*0.71)*env
            }).collect();
            dsp::band(&mut voice,260.,(1530.+midi as f64*20.)*tone,2);
            dsp::fade(&mut voice,0.003,0.028);
            dsp::add(&mut out,at as isize,&voice,0.068,[-0.36,0.49,-0.65,0.24][j]);
        }
    }
    let air=dsp::room(&out,1.31,0.021,468.,6100.,rng);
    dsp::mix(&mut out,0,&air,0.31);
    out
}

fn passes(rng:&mut Rng,events:&mut Vec<Value>)->Vec<Pair>{
    let mut out=vec![[0.;2];N];
    for (gate,step) in gate_steps().into_iter().enumerate(){
        let sample=at(step);
        events.push(json!({"type":"cue","name":"gate","gate":gate+1,"sample":sample,"beat":step/4}));
        let approach=if gate==1{0.51}else{0.32};
        let air=noise(rng,approach+0.64,420.,8700.);
        let sign=if gate==1{-1.}else{1.};
        let mut phase=0_f64;
        let mut filter=Pole::default();
        for (i,x) in air.into_iter().enumerate(){
            let Some(index)=(sample+i).checked_sub(samples(approach)) else{continue};
            if index>=N{break;}
            let t=i as f64/SR-approach;
            let cross=(t*12.).tanh();
            let peak=(-t.abs()/0.123).exp();
            phase+=TAU*hz([66.,69.,73.][gate])*(1.-0.24*cross)/SR;
            let (_,wind)=filter.tick(x,((960.+peak*4920.)*PI/SR).tan(),0.53);
            let wind=(0.17*wind+0.053*(phase+0.83*(phase*1.98).sin()).sin())*peak;
            let onset=(i as f64/1800.).min(1.);
            let pan=sign*cross*0.86;
            out[index]=[onset*wind*(1.-pan).sqrt(),onset*wind*(1.+pan).sqrt()];
        }
        // The three arrivals answer the lead at progressively higher pitches.
        for tap in 0..=gate{
            let midi=[78.,81.,85.][tap];
            let onset=sample+at(tap);
            let mut ping=(0..samples(0.39)).map(|i|{
                let t=i as f64/SR;
                let a=TAU*t*hz(midi);
                (a+1.9*(a*2.01).sin()*(-t/0.031).exp()).sin()*(-t/0.086).exp()
            }).collect::<Vec<_>>();
            dsp::fade(&mut ping,0.002,0.024);
            dsp::add(&mut out,onset as isize,&ping,0.113,sign*(0.46-0.42*tap as f64));
            events.push(json!({"type":"fx","name":"pass","sample":onset,"midi":midi}));
        }
    }
    let tail=dsp::echo(&out,0.5*BEAT*SR,0.44,3,680.,7400.);
    dsp::mix(&mut out,0,&tail,0.31);
    out
}

fn render(mut bus:Vec<Pair>,duck:&[f64],depth:f64)->Vec<[f32;2]>{
    dsp::fade_pair(&mut bus,0.00013,0.024);
    bus.into_iter().zip(duck).map(|(x,g)|{
        let gain=1.-depth*(1.-g);
        x.map(|s|(gain*s).clamp(-1.,1.) as f32)
    }).collect()
}

pub(super) fn compose(seed:u64,tone:f64,drive:f64,grid:Grid)->(Parts,Value){
    let mut drums=vec![[0.;2];N];
    let mut notes=vec![];
    let mut events=vec![];
    let mut bars=vec![];
    let mut kicks=vec![];
    let mut tied=false;
    for bar in 0..6{
        let [kick,snare,hat]:[String;3]=std::array::from_fn(|k|grid.row(bar,k,BREAK[bar][k]));
        let mut mask=String::with_capacity(16);
        for col in 0..16{
            let step=bar*16+col;
            let grid_at=at(step);
            for (k,row) in [&kick,&snare,&hat].into_iter().enumerate(){
                let cell=row.as_bytes()[col];
                if cell==b'.'{continue;}
                let accent=cell==b'X';
                // Each hit owns its noise stream. Removing a ghost note
                // leaves the timbre of every later note unchanged.
                let mut rng=Rng::new(seed^((step*4+k) as u64+1).wrapping_mul(0x9e3779b97f4a7c15));
                let lag=match k{
                    1 if !accent=>rng.uniform(81.,183.) as usize,
                    2=>rng.uniform(0.,39.) as usize+(col%2)*104,
                    _=>0,
                };
                let sample=grid_at+lag;
                let open=k==2&&accent&&matches!(col,6|14);
                let mut gain=if accent{[0.87,0.74,0.221][k]}else{[0.54,0.246,0.139][k]};
                if gate_steps().contains(&step)&&k==1{gain*=1.11;}
                if k==0{kicks.push((sample,if accent{1.}else{0.65}));}
                let pan=match k{
                    0=>0.,1 if accent=>0.,1=>rng.uniform(-0.2,0.2),
                    _=>if col%2==0{0.32}else{-0.41},
                };
                let hit=drum(k,accent,open,&mut rng,tone,drive);
                dsp::add(&mut drums,sample as isize,&hit,gain,pan);
                let kind=["kick","snare","hat"][k];
                events.push(json!({"type":kind,"sample":sample,
                    "bar":bar+1,"step":col,"accent":accent,"open":open,"gain":gain}));
            }

            let token=RIFF[bar][col];
            let cell=grid.hit(step,3,if token>0{b'X'}else if token<0{b'x'}else{b'.'});
            mask.push(cell as char);
            if cell==b'.'{tied=false;continue;}
            let accent=cell==b'X';
            let pitch=if token==0{54}else{token.unsigned_abs()};
            let slide=matches!(step,8|13|19|30|40|55|62|72|77|83|91);
            let sustain=matches!(step,20|44|52|84|92);
            let end=if sustain{at(step+2)}else if slide{at(step+1)+80}
                else{grid_at+samples(BEAT*if accent{0.21}else{0.15})};
            notes.push(Acid{sample:grid_at,pitch,end,slide:tied,accent});
            events.push(json!({"type":"acid","bar":bar+1,"step":col,"sample":grid_at,"midi":pitch,
                "accent":accent,"slideIn":tied,"end":end.min(N)}));
            tied=slide;
        }
        bars.push(json!({"bar":bar+1,"startSample":at(bar*16),
            "kick":kick,"clap":snare,"hat":hat,"bell":mask}));
    }

    let mut room=Rng::new(seed^0xb00d);
    let ambience=dsp::room(&drums,0.34,0.006,520.,8820.,&mut room);
    for (dry,wet) in drums.iter_mut().zip(ambience){
        for c in 0..2{
            dry[c]=0.79*dry[c]+0.18*(2.73*dry[c]).tanh()+0.116*wet[c];
        }
    }
    let duck=dsp::duck(&kicks,0.005,0.033,0.048,0.86);
    let parts=[
        render(drums,&duck,0.),
        render(bass(tone,drive,&mut events),&duck,1.),
        render(keys(&mut Rng::new(seed^0x678e),tone,&mut events),&duck,0.68),
        render(lead(&notes,tone,drive),&duck,0.43),
        render(passes(&mut Rng::new(seed^0xcafe),&mut events),&duck,0.28),
    ];
    events.sort_by_key(|e|e["sample"].as_u64());
    (parts,json!({"key":"F# minor","style":"S084","bars":bars,"events":events,
        "source":"Original synthesized break, Reese, chords, acid and gate passes"}))
}
