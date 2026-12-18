//! PIT RADIO. A played electric-key riff, broken two-step, sub, suspended
//! ninths and a gated stereo lift. All times refer to the 48 kHz score.
use super::{Grid,Parts,dsp::{self,Pair,Rng,SR,hz,samples},volt};
use serde_json::{Value,json};
use std::f64::consts::TAU;
use std::sync::OnceLock;

pub(super) const N:usize=455*1600;
const BEAT:f64=60./174.;
fn at(step:usize)->usize{samples(step as f64*BEAT/4.)}

// Build one voice only on its first use. Later transport edits just overlap
// the damped note and its stereo delay at sample offsets in the lead lane.
pub(in super::super) fn play(bus:&mut [[f32;2]],pad:usize,step:usize){
    static NOTES:[OnceLock<Vec<[f32;2]>>;8]=[const{OnceLock::new()};8];
    let voice=NOTES[pad].get_or_init(||{
        let pitch=super::super::air::NOTES[pad];
        let f=hz(pitch as f64);
        let mut out=vec![[0.;2];samples(1.17)];
        let pan=0.1*(pad as f64%4.-1.5);
        for (c,detune) in [0.9978,1.0022].into_iter().enumerate(){
            let mut lp=0.;
            let mut lp2=0.;
            for (i,p) in out.iter_mut().take(samples(0.54)).enumerate(){
                let t=i as f64/SR;
                let attack=1.-(-t*540.).exp();
                let env=attack*(-t*5.7).exp()*(1.-(t/0.54).powi(4));
                let a=TAU*f*t;
                let tine=(a+0.82*(-t*12.).exp()*(2.006*a).sin()).sin();
                let ramp=volt::saw((t*f*detune).fract(),f*detune/SR);
                let body=0.53*tine+0.19*(a*1.998).sin()-0.67*ramp+0.21*(a*detune*3.).sin();
                let cf=0.10+0.45*(-t*19.).exp();
                lp+=cf*(body-lp);
                lp2+=cf*(lp-lp2);
                p[c]=env*(lp2*1.42).tanh()*(1.+if c==0{pan}else{-pan});
            }
        }
        let tail=dsp::echo(&out,0.75*BEAT*SR,0.43,4,410.,5100.);
        dsp::mix(&mut out,0,&tail,0.275);
        dsp::fade_pair(&mut out,0.0005,0.054);
        out.into_iter().map(|p|p.map(|v|v as f32)).collect()
    });
    let gain=match step{0..=59=>0.32,60..=63=>0.105,64..=159=>0.24,160..=171=>0.185,_=>0.};
    for (p,q) in bus.iter_mut().zip(voice){
        for c in 0..2{p[c]+=q[c]*gain;}
    }
}

const EMPTY:&str="................";
const TICK:&str="X...x...x...x...";
const BREAK:[[&str;3];11]=[
    [EMPTY,EMPTY,TICK], [EMPTY,EMPTY,TICK],
    ["X.........x.....","....x.......x...","..x...X...x...X."],
    ["X.......X.......","....X..x.xXx....","x.X...X.x.X....."],
    ["X.........X.....","....X..x.x..X...","x.X..xX.x.X..xX."],
    ["X......x..X.....","....X....x..X.x.","..X.x.X..xX.x.X."],
    ["X.........X..x..","....X..x....X...","x.X.x.X.x.X..xXx"],
    ["X.....x...X.....","....X....x..X.xx","..X.xxX...X.x.X."],
    ["X.........X.....","....X..x.x..X...","x.X...X.x.X..xX."],
    ["X......x..X.....","....X....x..X...","..X.x.X.x.X.X..."],
    ["X...............",EMPTY,EMPTY],
];

fn rhythm(seed:u64,grid:&Grid,tone:f64,drive:f64,bars:&mut Vec<Value>,events:&mut Vec<Value>)->(Vec<Pair>,Vec<f64>){
    let mut drums=vec![[0.;2];N];
    let mut kicks=vec![];
    for (bar,rows) in BREAK.iter().enumerate(){
        let [kick,snare,hat]:[String;3]=std::array::from_fn(|k|grid.row(bar,k,rows[k]));
        let answer=match bar{
            3=>"...........x....",5=>"......x..x....X.",7=>"..x....x..X.....",
            9=>"..x....x..X..x..",_=>EMPTY,
        };
        for (k,row) in [&kick,&snare,&hat].into_iter().enumerate(){
            for (j,token) in row.bytes().enumerate(){
                if token==b'.'{continue;}
                let step=bar*16+j;
                let hard=token==b'X';
                let mut rng=Rng::new(seed^(((step*4+k) as u64+1)*0xa1b224d7));
                let delay=if k==0{0}else if k==1&&hard{24}else{(j%2)*159+rng.uniform(0.,68.) as usize};
                let start=at(step)+delay;
                let tick=k==2&&bar<2;
                let kind=if tick{"click"}else{["kick","snare","hat"][k]};
                events.push(json!({"type":kind,"bar":bar+1,"step":j,"sample":start,"accent":hard}));
                if k==0{kicks.push((start,if hard{1.}else{0.6}));}
                if tick{
                    let f=if hard{1360.}else{940.};
                    for (i,p) in drums[start..].iter_mut().take(3600).enumerate(){
                        let t=i as f64/SR;
                        let v=0.156*(-t*101.).exp()*((TAU*f*t).sin()+0.48*rng.noise());
                        *p=[v,v];
                    }
                }else{
                    let open=k==2&&hard&&matches!(j,6|14);
                    let mut hit=volt::drum(k,hard,open,&mut rng,0.82*tone,drive);
                    // Short shell behind the break. Roll the brittle top off the
                    // ghost notes so the backbeat leaves room for the riff.
                    if k==1{
                        for (i,v) in hit.iter_mut().enumerate(){
                            let t=i as f64/SR;
                            *v=*v*0.68*(-t*10.).exp()+0.33*(TAU*t*185.).sin()*(-t*25.).exp();
                        }
                        dsp::low(&mut hit,if hard{8650.}else{4850.},2);
                    }
                    let level=if hard{[0.87,0.69,0.123][k]}else{[0.39,0.177,0.078][k]};
                    let pan=if k==2{if j%2==1{-0.45}else{0.26}}else{0.};
                    dsp::add(&mut drums,start as isize,&hit,level,pan);
                }
            }
        }
        bars.push(json!({"bar":bar+1,"startSample":at(bar*16),"kick":kick,"clap":snare,
            "hat":hat,"bell":grid.row(bar,3,answer)}));
    }
    let air=dsp::room(&drums,0.39,0.012,610.,6800.,&mut Rng::new(seed^413));
    dsp::mix(&mut drums,0,&air,0.115);
    (drums,dsp::duck(&kicks,0.004,0.042,0.065,0.89))
}

// F#m9 – Dmaj9 – Aadd9 – Esus. Common upper voices let the played
// ostinato change colour without retuning the user's pads.
const HARMONY:[[u8;5];4]=[
    [45,52,56,61,66], [45,50,54,61,64], [45,52,59,61,64], [47,52,56,59,66],
];
const ORDER:[usize;11]=[0,0,1,3,0,1,2,3,0,1,0];
fn keys(seed:u64,tone:f64,events:&mut Vec<Value>)->Vec<Pair>{
    let mut keys=vec![[0.;2];N];
    let mut rng=Rng::new(seed^0x7854);
    for (bar,&chord) in ORDER.iter().enumerate().skip(1){
        let start=at(bar*16);
        let len=if bar==3{at(11)}else{at(17)};
        events.push(json!({"type":"chord","sample":start,"midi":HARMONY[chord]}));
        for (i,pitch) in HARMONY[chord].into_iter().enumerate(){
            let freq=hz(pitch as f64);
            let delay=if bar==1{180*i}else{59*i};
            let phi=rng.uniform(0.,1.);
            let mut voice=Vec::with_capacity(len);
            for j in 0..len{
                let t=j as f64/SR;
                let x=t*freq;
                let key=(TAU*x+0.71*(TAU*x*2.002).sin()*(-t*6.).exp()).sin();
                let a=volt::saw((x*0.995+phi).fract(),freq*0.995/SR);
                let b=volt::saw((x*1.004+phi).fract(),freq*1.004/SR);
                let bloom=1.-(-t*7.).exp();
                let cloud=(a+b)*0.46*bloom;
                voice.push((key*(0.66*(-t*4.).exp()+0.32)-cloud)*(1.-0.3*t));
            }
            dsp::band(&mut voice,104.,(if bar<=2{1120.}else{2630.})*tone,2);
            dsp::fade(&mut voice,0.008,0.18);
            dsp::add(&mut keys,(start+delay) as isize,&voice,if bar==1{0.076}else{0.102},
                     [-0.28,0.43,-0.65,0.15,0.66][i]);
        }
    }
    let air=dsp::room(&keys,1.58,0.018,310.,6450.,&mut rng);
    dsp::mix(&mut keys,0,&air,0.395);
    keys
}

fn bass(drive:f64,events:&mut Vec<Value>)->Vec<Pair>{
    let mut sub=vec![[0.;2];N];
    let (mut f,mut phase,mut detune)=(hz(26.),0.,0.);
    for (step,pitch,len) in [
        (32,26,10),(42,33,5),(48,28,8),(56,40,4),
        (64,30,7),(71,42,3),(74,30,5),(79,28,1),
        (80,26,10),(90,33,4),(94,37,2),
        (96,33,9),(106,40,3),(109,33,3),
        (112,28,6),(118,35,3),(122,28,5),
        (128,30,7),(135,42,3),(138,30,6),
        (144,26,7),(151,33,3),(154,37,3),(157,28,3),(160,30,12),
    ]{
        let start=at(step);
        let end=at(step+len);
        events.push(json!({"type":"bass","sample":start,"end":end,"midi":pitch}));
        let next=hz(pitch as f64);
        let mut lp=[0.;2];
        for (i,p) in sub[start..end].iter_mut().enumerate(){
            let t=i as f64/SR;
            f+=(next-f)*0.0014;
            phase=(phase+f/SR).fract();
            detune=(detune+(f+0.84)/SR).fract();
            let a=TAU*phase;
            let base=a.sin()+0.24*(a*2.).sin();
            let growl=0.16+0.31*(-t*6.8).exp()+0.07*(TAU*t/BEAT).sin();
            let env=(t*260.).min(1.)*((end-start-i) as f64/736.).min(1.);
            for (c,x) in [phase,detune].into_iter().enumerate(){
                let teeth=(TAU*3.*x+1.25*(a*2.).sin()).sin();
                lp[c]+=0.12*(teeth-lp[c]);
                p[c]=env*0.468*((base+growl*lp[c])*drive*1.32).tanh();
            }
        }
    }
    sub
}
fn answer(bars:&[Value],events:&mut Vec<Value>)->Vec<Pair>{
    let mut bus=vec![[0.;2];N];
    for (i,row) in bars.iter().enumerate(){
        for (j,cell) in row["bell"].as_str().unwrap().bytes().enumerate(){
            if cell==b'.'{continue;}
            let pitch=[73,76,73,71,69,66][(j/3+i)%6];
            let start=at(i*16+j);
            let end=(start+at(3)).min(N);
            events.push(json!({"type":"hook","bar":i+1,"step":j,"sample":start,"midi":pitch,"end":end}));
            let f=hz(pitch as f64);
            let gain=if cell==b'X'{0.127}else{0.088};
            for (k,p) in bus[start..end].iter_mut().enumerate(){
                let t=k as f64/SR;
                let a=TAU*f*t*(1.+0.006*(t*34.).sin())+0.93*(-t*44.).exp();
                let env=(t*80.).min(1.)*(-t*12.).exp()*((end-start-k) as f64/576.).min(1.);
                let v=env*gain*(a.sin()+0.41*(2.*a).sin()+0.2*(4.*a).sin());
                *p=[v*0.64,v];
            }
        }
    }
    let wet=dsp::echo(&bus,BEAT*SR*0.75,0.46,4,660.,5200.);
    dsp::mix(&mut bus,0,&wet,0.45);
    bus
}

pub(super) fn compose(seed:u64,tone:f64,drive:f64,grid:Grid)->(Parts,Value){
    let (mut bars,mut events)=(vec![],vec![]);
    let (drums,duck)=rhythm(seed,&grid,tone,drive,&mut bars,&mut events);
    let mut fx=vec![[0.;2];N];
    let mut rng=Rng::new(seed^9443);
    for step in [64,84,116,148,160]{
        let span=if step==64{at(10)}else{at(3)};
        let end=at(step)-if step==64{at(1)}else{0};
        let mut lp=0.;
        events.push(json!({"type":"fx","sample":end-span,"name":"intake","end":end}));
        for (k,p) in fx[end-span..end].iter_mut().enumerate(){
            let u=k as f64/span as f64;
            lp+=(rng.noise()-lp)*(0.025+0.27*u);
            let x=(0.44*lp+0.063*(TAU*(u*42.+u*u*180.)).sin())*u*u*((1.-u)*29.).min(1.);
            *p=[x*(1.3-u),x*(0.3+u)];
        }
    }
    let lanes=[drums,bass(drive,&mut events),keys(seed,tone,&mut events),answer(&bars,&mut events),fx];
    let mut iter=lanes.into_iter();
    let parts=std::array::from_fn(|i|{
        let mut bus=iter.next().unwrap();
        dsp::fade_pair(&mut bus,0.00015,if i==0{0.018}else{0.24});
        let depth=[0.,0.93,0.77,0.31,0.3][i];
        bus.into_iter().zip(&duck).map(|(x,g)|x.map(|v|(v*(1.-depth*(1.-g))) as f32)).collect()
    });
    events.sort_by_key(|e|e["sample"].as_u64());
    (parts,json!({"key":"F# minor","style":"PIT RADIO / Night Shift","bars":bars,"events":events,
        "dropSample":at(64),"source":"Played keys, liquid break, sliding sub and wide ninths"}))
}
