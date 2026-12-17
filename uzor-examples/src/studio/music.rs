//! Three original arrangements on the same transport. Translation to sample
//! positions happens once per note. The percussion grid stays editable.
use std::f32::consts::TAU;
use serde_json::{json,Value};
use uzor_framework::production::{Timeline,RATE};

pub fn cycle(score:&mut Value){
    let (name,kick,clap,hat,bell)=match score["music"].as_str(){
        Some("Glass")=>("Felt","mask(x.........x.....)","every(16,8)","every(4,2)","mask(................)"),
        Some("Felt")=>("Pulse","every(4)","every(8,4)","mask(..X..xX...X..xXx)","mask(.......x.......x)"),
        _=>("Glass","mask(X.....x.x..x....)","every(8,4)","mask(..Xx..x...X...xx)","mask(...............x)"),
    };
    score["music"]=json!(name);
    score["performance"]["program"]=json!({"kick":kick,"clap":clap,"hat":hat,"bell":bell});
}

#[derive(Clone,Copy)]
enum Voice { Pad, Bell, Keys, Bass, Acid, Pick }

fn note(part:&mut [[f32;2]],start:usize,len:usize,midi:i32,amp:f32,pan:f32,voice:Voice){
    let omega=TAU*440.*2f32.powf((midi-69) as f32/12.)/RATE as f32;
    let (attack,release)=match voice {
        Voice::Pad=>(0.23,0.6),Voice::Bass=>(0.01,0.065),Voice::Acid=>(0.003,0.046),
        Voice::Pick=>(0.002,0.028),_=>(0.004,0.18)
    };
    for (i,p) in part.iter_mut().skip(start).take(len).enumerate(){
        let u=i as f32/RATE as f32;
        let a=i as f32*omega;
        let fade=(u/attack).min(1.)*((len-i) as f32/(release*RATE as f32)).min(1.);
        let y=match voice {
            Voice::Pad=>0.43*a.sin()+0.33*(a*1.003).sin()+0.24*(a*0.997).sin()+0.12*(a*2.).sin(),
            Voice::Bell=>(a+(2.01*a).sin()*1.7*(-12.*u).exp()).sin()*(-4.4*u).exp(),
            Voice::Keys=>(a.sin()+0.27*(a*2.002).sin()+0.21*(a*1.0018).sin()
                +0.16*(a*3.007).sin()*(-7.*u).exp())*(-1.56*u).exp(),
            Voice::Bass=>(a.sin()+0.21*(2.*a).sin())*(-1.6*u).exp(),
            Voice::Acid=>(1.32*a.sin()+0.73*(a*2.).sin()+0.62*(a*3.).sin()*(-13.*u).exp()).tanh()*(-3.2*u).exp(),
            Voice::Pick=>(a.sin()+0.58*(2.*a).sin()+0.23*(4.*a).sin())*(-11.*u).exp(),
        }*amp*fade;
        p[0]+=y*(1.-pan).sqrt();
        p[1]+=y*(1.+pan).sqrt();
    }
}

pub fn compose(parts:&mut [Vec<[f32;2]>;5],t:&Timeline,style:&str)->Result<(),String>{
    let felt=style=="Felt";
    let pulse=style=="Pulse";
    if !(felt||pulse||style=="Glass"){return Err("unknown arrangement".into());}
    let chords=if pulse {
        [[38,53,57,60,64],[34,53,57,62,65],[41,53,57,60,67],[36,55,58,62,64]]
    }else if felt{
        [[36,52,55,59,62],[33,52,55,60,64],[29,53,57,60,64],[31,50,55,59,62]]
    }else{
        [[38,54,57,61,64],[33,52,57,59,61],[35,54,57,62,66],[40,56,59,62,66]]
    };
    let bars=t.beats as usize/4;
    for bar in 0..bars {
        let last=bar+1==bars;
        let gap=bar==bars/2 && bars>5;
        let chord=chords[if last {0}else if felt {(bar/2)%4}else{bar%4}];
        let mut play=|channel:usize,step:f64,length:f64,n:i32,amp:f32,pan:f32,voice:Voice|{
            let beat=(bar*4) as f64+step*0.25;
            let start=t.sample(beat) as usize;
            let stop=t.sample((beat+length*0.25).min(t.beats as f64)) as usize;
            note(&mut parts[channel],start,stop.saturating_sub(start),n,amp,pan,voice);
        };
        for j in 0..4 {
            let pan=[-0.42,0.5,-0.23,0.26][j];
            if felt {
                play(2,0.14*j as f64,15.,chord[j+1],0.067,pan,Voice::Keys);
                play(2,0.,20.,chord[j+1],0.027,pan,Voice::Pad);
            }else if pulse{
                for pos in if gap||last{vec![0.]}else{vec![2.,7.,10.,14.]}{
                    play(2,pos,if last{11.}else{1.8},chord[j+1],0.038,pan,Voice::Pick);
                }
            }else{
                play(2,0.,20.,chord[j+1],0.055,pan,Voice::Pad);
                play(2,0.07*j as f64,8.,chord[j+1],0.028,pan,Voice::Keys);
            }
        }
        let rhythm:&[f64]=if last||gap{&[0.]}else if pulse{&[2.,5.,6.,10.,12.5,14.]}
            else if felt{&[0.,10.]}else{&[0.,6.,9.,14.]};
        for (i,step) in rhythm.iter().enumerate(){
            let len=if last{9.}else if pulse{1.46}else if felt{5.5}else{2.8};
            let jump=if i==2 && bar%2==1 {12}else{0};
            play(1,*step,len,chord[0]+jump,if pulse{0.25}else{0.19},0.,if pulse{Voice::Acid}else{Voice::Bass});
        }
        let phrase:&[(f64,usize)]=if last{&[(0.,2),(0.5,4)]}else if gap{&[(0.,3),(9.,2)]}
            else if felt{
                if bar%2==0{&[(0.,3),(6.1,4),(12.,2)]}else{&[(4.,1),(7.,3)]}
            }else if pulse{
                if bar%2==0{&[(3.,1),(6.,3),(11.,2),(15.,4)]}else{&[(2.,4),(8.,2),(10.,3)]}
            }else if bar%2==0 {&[(0.,1),(3.,3),(6.,4),(10.,3),(14.,2)]}
            else {&[(2.,2),(6.,1),(7.15,3),(12.,4)]};
        for &(step,degree) in phrase {
            play(3,step,if felt{13.}else{7.},chord[degree]+12,if felt{0.11}else{0.106},
                if degree%2==0{0.21}else{-0.21},if felt{Voice::Keys}else if pulse{Voice::Pick}else{Voice::Bell});
        }
    }
    // Cross-fed early reflections and a decaying stereo tail.
    let delay=if felt{12811}else{t.sample(0.75) as usize};
    for j in 0..parts[4].len(){
        for ch in 0..2{
            let d=delay+ch*747;
            let mut wet=0.;
            if j>=d {wet=0.25*parts[3][j-d][1-ch]+0.34*parts[4][j-d][1-ch];}
            for offset in [2459,3361,5813] {
                let k=offset+ch*349;
                if j>=k {wet+=0.069*(parts[2][j-k][1-ch]+parts[3][j-k][1-ch])+0.137*parts[4][j-k][ch];}
            }
            parts[4][j][ch]=wet;
        }
    }
    Ok(())
}

pub fn effects(parts:&mut [[f32;2]],score:&Value,t:&Timeline)->Result<(),String>{
    let Some(list)=score.get("sounds") else{return Ok(());};
    for cue in list.as_array().filter(|v|v.len()<=256).ok_or("invalid sound list")?{
        let at=cue["frame"].as_u64().filter(|n|*n<t.frames as u64).ok_or("sound outside film")? as usize*t.hop() as usize;
        let gain=super::model::unit(&cue["gain"],1.)? as f32;
        let (duration,frequency,noise)=match cue["kind"].as_str(){
            Some("tap")=>(2700,1030.,0.22),
            Some("lock")=>(14300,659.255,0.08),
            Some("sweep")=>(22500,0.,1.),
            _=>return Err("unknown sound cue".into()),
        };
        let mut seed=at as u32;
        let mut filter=0.;
        let mut slow=0.;
        for (j,p) in parts.iter_mut().skip(at).take(duration).enumerate(){
            seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let u=j as f32/duration as f32;
            filter+=(seed as i32 as f32/i32::MAX as f32-filter)*(0.04+0.18*u);
            slow+=(filter-slow)*0.03;
            let a=frequency*TAU*(j as f32/RATE as f32);
            let body=if frequency==0. {(filter-slow)*(u*TAU/2.).sin().powi(3)}
                else{(noise*filter+0.33*a.sin()+0.15*(1.5*a).sin())*(-6.*u).exp()*(u*68.).min(1.)};
            let s=body*gain*((duration-j) as f32/60.).min(1.);
            p[0]+=s*(1.-0.42*u);p[1]+=s*(0.68+0.32*u);
        }
    }
    Ok(())
}
