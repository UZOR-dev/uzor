//! APEX 50. 125 BPM, fifty beats. Swung minor ninth stabs, octave
//! bass answers, chopped formants and an accelerating four-cylinder send.
use super::dsp::*;
use serde_json::{json,Value};
use std::f64::consts::TAU;

const STEP:usize=5760;
const SWING:usize=638;
fn grid(tick:usize)->usize{tick*STEP+(tick%2)*SWING}

fn kick(rng:&mut Rng,drive_scale:f64)->Vec<f64>{
    let mut x:Vec<_>=(0..samples(0.39)).map(|i|{
        let t=i as f64/SR;
        let phase=TAU*(51.2*t+1.93*(1.-(-t/0.023).exp())+0.68*(1.-(-t/0.0032).exp()));
        let body=phase.sin()*(-9.8*t).exp();
        let click=0.16*rng.noise()*(-640.*t).exp();
        (0.50*drive(body+click,1.52*drive_scale)+0.48*body+click)*0.82
    }).collect();
    low(&mut x,8100.,2);
    fade(&mut x,0.00018,0.04);
    x
}

fn hat(rng:&mut Rng,open:bool)->Vec<f64>{
    let mut x:Vec<_>=(0..samples(if open{0.216}else{0.072})).map(|i|{
        let t=i as f64/SR;
        let metal=(TAU*4241.*t+1.8*(TAU*6223.*t).sin()).sin();
        (rng.noise()+metal*0.52)*(-t/if open{0.066}else{0.019}).exp()
    }).collect();
    band(&mut x,6700.,15700.,3);
    fade(&mut x,0.0006,0.012);
    x
}

// A valve-like pluck with a small downward scoop. Halfway through a bar
// the response jumps up an octave, leaving the low band to the kick.
fn bass(note:i32,steps:f64,tone:f64,amount:f64)->Vec<f64>{
    let f=hz(note as f64);
    let mut x:Vec<_>=(0..(steps*STEP as f64) as usize).map(|i|{
        let t=i as f64/SR;
        let a=TAU*(f*t+0.082*(1.-(-85.*t).exp()));
        let y=a.sin()+0.48*(2.*a).sin()+0.35*(3.*a+0.45).sin()*(-14.*t).exp()
            +0.17*(5.*a).sin()*(-30.*t).exp();
        drive(y,1.55*amount)*(-3.75*t).exp()
    }).collect();
    low(&mut x,530.*tone,2);
    high(&mut x,29.,2);
    fade(&mut x,0.0025,0.038);
    x
}

// The left and right tines have different detuning and decay. The
// delayed fifth and ninth turn each chord into a tiny strummed gesture.
fn stab(voicing:[i32;4],hold:f64,color:f64,amount:f64)->Vec<Pair>{
    let mut wet=vec![[0.;2];samples(hold)];
    for (j,m) in voicing.into_iter().enumerate(){
        let pos=[-0.18,0.44,-0.5,0.25][j];
        let f=hz(m as f64);
        for detune in [-0.0021,0.0021]{
            let mut voice:Vec<_>=(0..wet.len()).map(|i|{
                let t=i as f64/SR;
                let p=TAU*f*(1.+detune)*t;
                let pluck=1.42*color*(-17.*t).exp();
                let tine=(p+pluck*(p*2.002).sin()).sin();
                let organ=0.79*p.sin()+0.38*(p*2.).sin()+0.20*(p*3.).sin();
                let env=0.57*(-5.2*t).exp()+0.43*(-26.*t).exp();
                drive(organ*0.67+tine*0.55,1.08*amount)*env
            }).collect();
            low(&mut voice,3100.*color,2);
            high(&mut voice,165.,2);
            fade(&mut voice,0.0012,0.039);
            add(&mut wet,(j*64) as isize,&voice,0.23,pos+detune*150.);
        }
    }
    wet
}

// A short pitched vowel made of resonant harmonics. Formant centres
// change inside the gate, producing a percussive, wordless vocal chop.
fn vowel(note:i32,answer:bool,duration:f64,tone:f64,amount:f64)->Vec<f64>{
    let base=hz(note as f64);
    let mut x=vec![0.;samples(duration)];
    let formant=|f:f64,centre:f64,width:f64|(-((f-centre)/width).powi(2)).exp();
    for h in 1..=16{
        let f=base*h as f64;
        let a=0.16/(h as f64).sqrt()+formant(f,520.*tone,169.)+0.65*formant(f,1040.,160.);
        let b=0.26/(h as f64).sqrt()+formant(f,790.*tone,199.)+0.47*formant(f,1720.,280.);
        for (i,y) in x.iter_mut().enumerate(){
            let t=i as f64/SR;
            let u=(t/0.051).min(1.);
            let weight=if answer{a*u+b*(1.-u)}else{b*u+a*(1.-u)};
            let pitch=t+0.00052*(1.-(-49.*t).exp())-0.00008*(TAU*5.*t).sin();
            *y+=weight*(TAU*f*pitch+h as f64*0.39).sin();
        }
    }
    for (i,y) in x.iter_mut().enumerate(){
        *y=drive(*y*0.64,1.21*amount)*(-6.*i as f64/SR).exp();
    }
    band(&mut x,220.,4100.,2);
    fade(&mut x,0.0038,0.025);
    x
}

fn ignition(out:&mut [Pair],rng:&mut Rng,beat:f64,len:f64,gain:f64){
    let mut phase=0.;
    let mut air:Vec<_>=(0..samples(len)).map(|_|rng.noise()).collect();
    band(&mut air,730.,5700.,2);
    for (i,v) in air.iter_mut().enumerate(){
        let t=i as f64/SR;
        let u=t/len;
        let k=interp(&[(0.,0.17),(0.37,0.72),(0.415,0.46),(0.72,0.88),(0.762,0.59),(1.,1.)],u);
        phase+=TAU*(52.+174.*k+1.3*(27.*t).sin())/SR;
        let rumble=(phase+0.46*(phase*0.51).sin()).sin()+
            0.63*(phase*2.).sin()+0.42*(phase*3.001).sin()+0.35*(phase*4.5).sin();
        let body=drive(rumble*0.7,1.9);
        *v=(*v*0.33+body+0.21*(phase*9.).sin())*(0.15+0.85*k);
    }
    high(&mut air,165.,2);
    fade(&mut air,0.11,0.074);
    add(out,samples(beat*0.48) as isize,&air,gain,-0.14);
    add(out,samples(beat*0.48+0.022) as isize,&air,gain*0.38,0.95);
}

pub(super) fn compose(seed:u64,tone:f64,drive_scale:f64,pattern:super::Grid)->(super::Parts,Value){
    let mut rng=Rng::new(seed);
    let mut events=vec![];
    let mut bars=vec![];
    let mut kicks=vec![];
    let [mut drums,mut sub,mut chords,mut lead,mut fx]=std::array::from_fn(|_|vec![[0.;2];N]);
    let foot=kick(&mut rng,drive_scale);
    let snare=clap(&mut rng,1.,false);
    let closed=hat(&mut rng,false);
    let open=hat(&mut rng,true);
    let mut map=[[b'.';200];4];
    // Pickup, two four-bar phrases and a short four-beat turn.
    for n in 0..200{
        let beat=n/4;
        let bar=n/16;
        let j=n%16;
        let at=grid(n);
        let full=(16..32).contains(&beat)||(36..48).contains(&beat);
        let second=beat>=36;
        let push=n%4==2;
        let velocity=|lane,hit:bool,accent:bool|pattern.hit(n,lane,if !hit{b'.'}else if accent{b'X'}else{b'x'});
        let k=velocity(0,(full&&n%4==0)||matches!(n,0|190|192),n!=190);
        if k!=b'.'{
            let gain=if k==b'x'{0.61}else{1.};
            add(&mut drums,at as isize,&foot,gain,0.);
            kicks.push((at,gain));
            map[0][n]=k;
            events.push(json!({"type":"kick","sample":at,"velocity":gain}));
        }
        let c=velocity(1,(full&&j%8==4)||matches!(n,28|138|140|142|143|189|191),j%8==4);
        if c!=b'.'{
            let gain=if c==b'X'{0.28}else{0.15};
            let start=at+samples(0.004);
            add(&mut drums,start as isize,&snare,gain,0.02);
            map[1][n]=c;
            events.push(json!({"type":"clap","sample":start,"velocity":gain}));
        }
        let h=velocity(2,((full || (4..8).contains(&beat)) && (push||j==3||j==11||j==15||(second&&j%4==1)))
            || matches!(n,124|126|134|136|138|139|140|141|142|143),push);
        if h!=b'.'{
            let push=h==b'X';
            let start=(at as isize+rng.uniform(-64.,78.) as isize).max(0);
            let gain=if push{0.168}else{0.083}*rng.uniform(0.87,1.09);
            add(&mut drums,start,if push{&open}else{&closed},gain,if push{0.23}else{-0.45});
            map[2][n]=h;
            events.push(json!({"type":"hat","sample":start,"open":push,"velocity":gain}));
        }
        let root=[29,29,25,27][bar%4];
        if full&&matches!(j,0|3|6|8|10|13|15){
            let note=root+match j{3|10=>12,15 if bar%2==1=>7,13=>7,_=>0};
            let len=match j{0=>2.79,3|10=>1.5,6|13=>1.69,8=>1.84,_=>0.79};
            let line=bass(note,len,tone,drive_scale);
            add(&mut sub,at as isize,&line,if j==0{0.37}else{0.326},0.);
            events.push(json!({"type":"bass","sample":at,"midi":note}));
        }
        if n==192{
            add(&mut sub,at as isize,&bass(29,4.,tone,drive_scale),0.36,0.);
            events.push(json!({"type":"bass","sample":at,"midi":29}));
        }
        let harmony=match bar%4{
            0=>[53,56,60,63],1=>[56,60,63,67],2=>[53,56,60,65],_=>[51,55,58,65],
        };
        let hit=match bar{
            0|1=>matches!(j,0|3|6|7|10|13|15),
            2=>matches!(j,0|3|6|10),
            3=>false,
            8=>matches!(j,0|6|7|10),
            12=>j==0,
            _ if bar%2==0=>matches!(j,2|6|7|10|13),
            _=>matches!(j,2|3|6|10|14),
        };
        if hit{
            let color=if bar==2{0.52}else if !full{0.83}else{1.04};
            let voicing=if bar==12{[53,56,60,67]}else{harmony};
            let short=matches!(j,2|6|7|3);
            let duration=if n==192{0.69}else if short{0.117}else{0.203};
            let ping=stab(voicing,duration,color*tone,drive_scale);
            mix(&mut chords,at as isize,&ping,if j==7{0.285}else{0.42});
            events.push(json!({"type":"stab","sample":at,"midi":voicing}));
        }
        let hook=velocity(3,full&&matches!(j,0|3|8|11|15) && !(j==15&&bar%2==1)
            || matches!(n,30|32|128|131|192),!matches!(j,3|11|15));
        if hook!=b'.'{
            let note=match j{3|11=>if bar%2==1{55}else{53},15=>60,_=>if second{56}else{48}};
            let short=hook==b'x';
            let phrase=vowel(note,bar%2==1,if short{0.087}else{0.154},tone,drive_scale);
            let start=at+192;
            add(&mut lead,start as isize,&phrase,if short{0.112}else{0.15},if short{0.23}else{-0.15});
            map[3][n]=hook;
            events.push(json!({"type":"hook","sample":start,"midi":note,"bar":bar+1,"step":j,"accent":!short}));
        }
    }
    for bar in 0..13{
        let line=|k:usize|->String{(bar*16..bar*16+16).map(|i|*map[k].get(i).unwrap_or(&b'.') as char).collect()};
        bars.push(json!({"bar":bar+1,"startSample":bar*16*STEP,"kick":line(0),"clap":line(1),"hat":line(2),"bell":line(3)}));
    }
    let pump=duck(&kicks,0.003,0.045,0.097,0.83);
    mix(&mut fx,0,&room(&chords,1.55,0.013,390.,6800.,&mut rng),0.27);
    mix(&mut fx,0,&echo(&lead,STEP as f64*3.,0.48,5,440.,5700.),0.34);
    mix(&mut fx,0,&echo(&chords,STEP as f64*3.,0.31,4,570.,6300.),0.135);
    for (beat,len,gain) in [(9.5,2.94,0.199),(32.,1.76,0.141)]{
        ignition(&mut fx,&mut rng,beat,len,gain);
        events.push(json!({"type":"fx","name":"engine","sample":samples(beat*0.48),"samples":samples(len)}));
    }
    let milestones:Vec<_>=[("grid",0),("ignition",8),("drop",16),("answer",24),("turn",32),("reprise",36),("finish",48)]
        .iter().map(|&(name,beat)|json!({"name":name,"beat":beat,"sample":grid(beat*4),"frame30":beat as f64*14.4})).collect();
    for v in &milestones{
        events.push(json!({"type":"cue","name":v["name"],"sample":v["sample"]}));
    }
    events.sort_by_key(|v|v["sample"].as_u64().unwrap_or_default());
    let mut parts:super::Parts=std::array::from_fn(|_|Vec::with_capacity(N));
    for (k,mut lane) in [drums,sub,chords,lead,fx].into_iter().enumerate(){
        fade_pair(&mut lane,0.0003,0.112);
        for (i,p) in lane.into_iter().enumerate(){
            let beat=i as f64/23040.;
            let stop=interp(&[(0.,1.),(15.52,1.),(15.73,0.024),(15.98,0.024),(16.,1.),
                (35.83,1.),(35.94,0.07),(36.,1.),(48.87,1.),(50.,0.)],beat);
            let side=match k{1=>pump[i],2|4=>0.62+0.38*pump[i],_=>1.};
            parts[k].push(p.map(|x|(x*stop*side) as f32));
        }
    }
    let kick_samples:Vec<_>=kicks.iter().map(|k|k.0).collect();
    (parts,json!({"key":"F minor","swingSamples":SWING,"samplesPerSixteenth":STEP,
        "beats":50,"kickSamples":kick_samples,"events":events,"bars":bars,"milestones":milestones}))
}
