//! Three short scores with explicit musical gestures. Beat positions drive
//! edits and effects. The rendered stems never contain reference recordings.
use super::{Grid,Parts,dsp::{self,SR,Rng,hz,Pair}};
use serde_json::{json,Value};
use std::f64::consts::TAU;

pub(super) const N:usize=480_000;
#[derive(Clone,Copy,PartialEq)]
enum Song{Breaks,Spring,Bay}

pub(super) fn relay(seed:u64,tone:f64,drive:f64,grid:Grid)->(Parts,Value){
    arrange(Song::Breaks,168,seed,tone,drive,grid)
}
pub(super) fn stamp(seed:u64,tone:f64,drive:f64,grid:Grid)->(Parts,Value){
    arrange(Song::Spring,144,seed,tone,drive,grid)
}
pub(super) fn tide(seed:u64,tone:f64,drive:f64,grid:Grid)->(Parts,Value){
    arrange(Song::Bay,96,seed,tone,drive,grid)
}

fn window(t:f64,len:f64,attack:f64,release:f64)->f64{
    (t/attack).min(1.)*((len-t)/release).clamp(0.,1.)
}

// Additive oscillators keep the short, bright attacks free of folded harmonics.
fn voice(song:Song,k:usize,midi:i32,len:f64,tone:f64,seed:f64)->Vec<f64>{
    let freq=hz(midi as f64);
    let mut phase=0.;
    let mut y=Vec::with_capacity(dsp::samples(len));
    for i in 0..dsp::samples(len){
        let t=i as f64/SR;
        let wob=(TAU*(4.7*t+seed)).sin()*t.min(0.27);
        phase+=TAU*freq*(1.+wob*0.016)/SR;
        let v=match k{
            1=>{
                let sub=phase+0.97*(1.-(-t*48.).exp());
                let rasp=if song==Song::Breaks{
                    0.21*((phase*1.992).sin()+(phase*2.013).sin())+0.17*(3.*phase).sin()
                }else{0.27*(sub*2.).sin()*(-t*6.).exp()};
                let wave=sub.sin()+tone*rasp;
                let decay=if song==Song::Spring{(-5.3*t).exp()}else{(-1.25*t).exp()};
                (wave*1.28).tanh()*decay*window(t,len,0.004,0.04)
            }
            2=>{
                let slow=phase+0.04*(t*2.1).sin();
                let a=if song==Song::Bay{
                    let mallet=(phase*3.012).sin()*1.34*tone*(-t*9.).exp();
                    ((phase+mallet).sin()+0.18*(2.004*phase).sin())*(-2.6*t).exp()
                }else{
                    let mut sum=0.;
                    for h in 1..=6{
                        let p=h as f64;
                        sum+=((slow*p).sin()+(slow*p*1.004).sin())*
                            (1./(p*p.sqrt()))*0.51*(-p*t*0.51/tone).exp();
                    }
                    sum
                };
                a*window(t,len,if song==Song::Bay{0.005}else{0.038},0.22)
            }
            _=>{
                let (shape,rate)=match song{
                    Song::Breaks=>{
                        let a=phase+tone*1.7*(phase*1.999).sin()*(-t*19.).exp();
                        (a.sin()+0.26*(phase*3.).sin(),6.2)
                    }
                    Song::Spring=>{
                        let bend=0.90*(-t*36.).exp();
                        let x=phase-bend+2.25*tone*(-t*8.).exp()*(phase*2.).sin();
                        let rev=(x.sin()+0.35*(2.*x).sin())*1.42;
                        (rev.tanh()+0.17*(3.*phase).sin(),3.4)
                    }
                    Song::Bay=>{
                        let bark=tone*(2.01*phase).sin()*1.98*(-t*9.).exp();
                        let body=(phase+bark).sin()+0.28*(phase*1.003).sin();
                        (body+0.075*(phase*5.01).sin()*(-11.*t).exp(),3.7)
                    }
                };
                shape*(-t*rate).exp()*window(t,len,0.0025,0.035)
            }
        };
        y.push(v);
    }
    y
}

fn rows(song:Song,bar:usize)->[&'static str;3]{
    match song{
        Song::Breaks=>[
            ["X.........x.....","X......x..X.....","X..x......X..x..","X......x..X....x",
             "X.....x...x.....","X......x..X..x..","X......x..X....."][bar],
            ["....X.......X...","....X..x.x..X..x","....X..x.x..X.x.","....X....x..X.XX",
             "....x.......x...","....X..x.x..X..x","....X..x.x..X..."][bar],
            if bar==0||bar==4{"..x...x...x...x."}else{"X.xXx.X.x.XxX.xx"}
        ],
        Song::Spring=>[
            ["X...............","........x...x...","X...X...X.X.X.XX",
             "X...X...X...X...","X...X...X...X...","................"][bar],
            ["................","X...x...x...x.xx","x...x...xxxxxxxx",
             "....X.......X...","....X.......X.xx","................"][bar],
            if bar==3||bar==4{"..X...X...X.x.Xx"}else if bar==2{"..x...x.x.x.x.xx"}else{"................"}
        ],
        Song::Bay=>[
            ["x.........x.....","x......x..x.....","x.........x.....","x......x........"][bar],
            "....x.......x...","..x...x...x...x."
        ],
    }
}

fn line(song:Song,bar:usize)->[(i32,i32);8]{
    let mut out=[(-1,0);8];
    let notes:&[(i32,i32)]=match (song,bar){
        (Song::Breaks,0)=>&[(0,72),(3,79),(6,75)],
        (Song::Breaks,1)=>&[(10,70),(12,72),(14,75)],
        (Song::Breaks,2|3)=>&[(0,84),(2,79),(4,84),(6,79),(12,82)],
        (Song::Breaks,4)=>&[(0,80),(4,75),(8,77),(11,79),(14,82)],
        (Song::Breaks,5)=>&[(0,84),(3,79),(6,87),(10,82),(12,79)],
        (Song::Breaks,_)=>&[(0,80),(3,79),(6,75),(12,72)],
        (Song::Spring,0)=>&[(0,65),(4,68),(8,72),(10,77)],
        (Song::Spring,1)=>&[(4,77),(8,80),(12,84),(14,87)],
        (Song::Spring,2)=>&[(0,77),(4,77),(8,80),(10,82),(12,84),(14,87)],
        (Song::Spring,3)=>&[(0,77),(3,80),(6,84),(9,77),(12,75),(14,72)],
        (Song::Spring,4)=>&[(0,77),(3,80),(6,87),(9,84),(12,80),(14,77)],
        (Song::Spring,_)=>&[(0,53),(12,65)],
        (Song::Bay,0)=>&[(2,76),(5,71),(12,69)],
        (Song::Bay,1)=>&[(2,66),(7,69),(10,71),(14,73)],
        (Song::Bay,2)=>&[(0,76),(6,78),(9,74)],
        (Song::Bay,_)=>&[(2,73),(6,71),(10,69)],
    };
    out[..notes.len()].copy_from_slice(notes);
    out
}

fn chords(song:Song,bar:usize)->[i32;5]{
    match song{
        Song::Breaks=>[[36,55,62,63,70],[32,55,60,63,70],[29,53,60,63,68],
            [32,55,60,63,70],[34,53,60,62,68],[29,56,60,63,67],[32,55,60,63,70]][bar],
        Song::Spring=>[[29,53,60,65,68],[32,56,60,63,68],[36,55,60,63,67],
            [29,53,60,65,68],[25,53,56,60,65],[29,53,60,65,68]][bar],
        Song::Bay=>[[38,54,57,61,64],[37,52,56,59,64],[35,54,57,61,62],[40,52,57,59,62]][bar],
    }
}

fn cymbal(y:&mut [f64],rng:&mut Rng,tail:f64){
    for (i,s) in y.iter_mut().enumerate(){
        let t=i as f64/SR;
        *s=rng.noise()*(-t/tail).exp()*window(t,tail*5.,0.0007,0.01);
    }
    dsp::band(y,6450.,16100.,2);
}

fn drums(song:Song,seed:u64,tone:f64,drive:f64,rng:&mut Rng)->[Vec<f64>;4]{
    let mut out=std::array::from_fn(|_|vec![]);
    let patch=[if song==Song::Spring{0.53}else{0.49},0.32,(tone*0.5) as f32,(drive*0.53) as f32,0.,0.,0.,0.,0.,0.];
    let kind=if song==Song::Spring{1}else{0};
    out[0]=super::super::machines::hit(kind,0,true,seed as u32,patch).iter().map(|p|p[0] as f64).collect();
    out[1]=dsp::clap(rng,1.,song!=Song::Spring);
    if song==Song::Breaks{
        for (i,y) in out[1].iter_mut().enumerate(){
            let t=i as f64/SR;
            *y=(*y*1.24+0.71*(TAU*(195.*t+0.51*(1.-(-182.*t).exp()))).sin()*(-t*28.).exp()).tanh();
        }
    }
    if song==Song::Bay{
        dsp::low(&mut out[0],1850.,2);
        dsp::band(&mut out[1],970.,5600.,2);
    }
    out[2]=vec![0.;samples_for_hat(song)];
    out[3]=vec![0.;32160];
    cymbal(&mut out[2],rng,0.035);
    cymbal(&mut out[3],rng,0.13);
    out
}
fn samples_for_hat(song:Song)->usize{if song==Song::Bay{4320}else{7620}}

// Rising or falling noise with a phase-continuous two-octave chirp.
fn cue(part:&mut [Pair],at:f64,duration:f64,gain:f64,up:bool,rng:&mut Rng){
    let mut y=vec![0.;dsp::samples(duration)];
    for x in &mut y{*x=rng.noise();}
    dsp::band(&mut y,980.,9050.,2);
    let mut phase=0.;
    for (i,x) in y.iter_mut().enumerate(){
        let u=i as f64/SR/duration;
        let t=if up{u}else{1.-u};
        phase+=TAU*(165.+480.*t*t)/SR;
        *x=(*x*0.72+0.19*phase.sin())*t.powi(3)*window(u,1.,0.02,0.012);
    }
    dsp::add(part,dsp::samples(at) as isize,&y,gain,0.);
}

fn arrange(song:Song,bpm:usize,seed:u64,tone:f64,drive:f64,grid:Grid)->(Parts,Value){
    let mut rng=Rng::new(seed);
    let mut p:[Vec<Pair>;5]=std::array::from_fn(|_|vec![[0.;2];N]);
    let beat=60./bpm as f64;
    let pos=|b:f64|dsp::samples(b*beat);
    let mut bars=vec![];
    let mut events=vec![];
    let mut kicks=vec![];
    let kit=drums(song,seed,tone,drive,&mut rng);
    let jungle=song==Song::Breaks;
    let meme=song==Song::Spring;
    let calm=song==Song::Bay;
    for bar in 0..bpm/24{
        let at=4.*bar as f64;
        let chord=chords(song,bar);
        let root=chord[0];
        let line=line(song,bar);
        let rhythm=rows(song,bar);
        let mut m:[String;4]=Default::default();
        for j in 0..16{
            let i=bar*16+j;
            let onset=at+j as f64/4.;
            let written=line.iter().find(|e|e.0==j as i32).map(|e|e.1);

            for k in 0..4{
                let base=if k==3{if written.is_some(){b'X'}else{b'.'}}else{rhythm[k].as_bytes()[j]};
                let hit=grid.hit(i,k,base);
                m[k].push(hit as char);
                if hit==b'.'{continue;}
                let strong=hit==b'X';
                let v=if strong{1.}else if k==1 && jungle{0.39}else{0.67};
                let swing=if j%2==1{if calm{0.045}else if jungle{0.018}else{0.}}else{0.};
                let at=pos(onset+swing);
                let mut event=json!({"sample":at,"beat":onset,"bar":bar+1,"step":j,
                    "type":(["kick","clap","hat","hook"][k]),"accent":strong});
                if k==3{
                    let key=written.unwrap_or(root+36);
                    let len=if calm{1.18}else if meme{0.19}else{0.24};
                    let mut y=voice(song,k,key,len,tone,rng.uniform(0.,1.));
                    if meme&&bar==5&&j==0{
                        // A stopped duplicator winds down an octave.
                        for (n,x) in y.iter_mut().enumerate(){
                            let t=n as f64/SR;
                            *x=0.73*(TAU*(119.*t+14.*(1.-(-t*18.).exp()))).sin()*window(t,len,0.003,0.07);
                        }
                    }
                    let level=if calm{0.129}else if meme{0.246}else{0.161};
                    dsp::add(&mut p[k],at as isize,&y,level*v,rng.uniform(-0.15,0.15));
                    event["midi"]=json!(key);
                }else{
                    let pan=if k==2{rng.uniform(-0.47,0.47)}else if k==1{rng.uniform(-0.11,0.11)}else{0.};
                    let amp=if calm{[0.57,0.25,0.16]}else if meme{[0.92,0.71,0.34]}else{[0.70,0.60,0.36]};
                    let drum=if k==2&&strong&&j%4==2{3}else{k};
                    dsp::add(&mut p[0],at as isize,&kit[drum],v*amp[k],pan);
                    if k==0{kicks.push((at,v));}
                    if meme&&k==1&&bar==1{
                        let y=voice(song,3,68+j as i32/2,0.12,1.28,0.);
                        dsp::add(&mut p[4],at as isize,&y,0.115,pan*6.);
                    }
                }
                events.push(event);
            }
        }
        let bass:&[(f64,i32,f64)]=if meme{
            if (3..=4).contains(&bar){&[(0.37,0,0.58),(1.37,0,0.58),(2.37,12,0.58),(3.37,0,0.58)]}
            else if bar==0{&[(0.,12,0.33)]}else{&[]}
        }else if calm{&[(0.,0,1.71),(2.5,7,0.6),(3.5,12,0.42)]}
        else if bar==4{&[(0.,12,1.72)]}else{&[(0.,0,1.43),(1.75,12,0.45),(2.5,0,1.45)]};
        for &(b,delta,l) in bass{
            let y=voice(song,1,root+delta,l*beat,tone,0.);
            let gain=if calm{0.205}else if meme{0.37}else{0.32};
            dsp::add(&mut p[1],pos(at+b) as isize,&y,gain,0.);
            events.push(json!({"type":"bass","sample":pos(at+b),"midi":root+delta,"beat":at+b}));
        }
        let chord_beats:&[f64]=if calm{&[0.,2.46]}else if meme{
            if bar==3||bar==4{&[0.5,1.5,2.5,3.5]}else{&[]}
        }else{&[0.,1.75]};
        for &b in chord_beats{
            for (note,&pitch) in chord[1..].iter().enumerate(){
                let at=pos(at+b)+note*if calm{372}else{89};
                let y=voice(song,2,pitch,if calm{1.73}else if meme{0.19}else{1.12},tone,rng.uniform(0.,1.));
                dsp::add(&mut p[2],at as isize,&y,if calm{0.095}else{0.067},[-0.4,0.43,0.2,-0.23][note]);
                events.push(json!({"type":"chord","sample":at,"midi":pitch}));
            }
        }
        bars.push(json!({"bar":bar+1,"startSample":pos(at),"kick":m[0],"clap":m[1],"hat":m[2],"bell":m[3]}));
    }
    let space=dsp::room(&p[2],if calm{1.65}else{0.77},0.023,200.,7550.,&mut rng);
    let lead=dsp::echo(&p[3],SR*beat*0.75,if meme{0.24}else{0.54},5,305.,7400.);
    let dust=dsp::room(&p[0],0.27,0.009,520.,8900.,&mut rng);
    dsp::mix(&mut p[4],0,&space,0.63);
    dsp::mix(&mut p[4],0,&lead,if meme{0.12}else{0.34});
    dsp::mix(&mut p[4],0,&dust,0.28);
    if calm{
        for ch in [0,1]{
            let mut foam:Vec<f64>=(0..N).map(|_|rng.noise()).collect();
            dsp::band(&mut foam,280.,3700.,2);
            for (i,x) in foam.into_iter().enumerate(){
                let t=TAU*i as f64/N as f64;
                p[4][i][ch]+=x*(0.012+0.006*(2.*t+ch as f64).sin());
            }
        }
    }else if jungle{
        for (a,b) in [(6.,8.),(15.,16.),(18.,20.)]{
            cue(&mut p[4],a*beat,(b-a)*beat,0.28,true,&mut rng);
        }
        cue(&mut p[4],20.*beat,0.69,0.24,false,&mut rng);
    }else{
        cue(&mut p[4],10.*beat,1.92*beat,0.54,true,&mut rng);
        cue(&mut p[4],12.*beat,0.48,0.33,false,&mut rng);
        cue(&mut p[4],23.12*beat,0.86*beat,0.32,true,&mut rng);
        for lane in [0,1,2,4]{
            let stop=pos(20.);
            for n in stop-1440..pos(23.){
                let gain=(stop.saturating_sub(n) as f64/1440.).min(1.);
                p[lane][n]=p[lane][n].map(|v|v*gain);
            }
        }
    }
    let mut duck=vec![1_f64;N];
    for (kick,v) in kicks{
        for (j,a) in duck[kick..].iter_mut().take(10560).enumerate(){
            *a=(*a).min(1.-v*0.61*(-(j as f64/4930.).powi(2)).exp());
        }
    }
    let parts=std::array::from_fn(|k|{
        let gain=if calm{1.27}else{1.02};
        p[k].iter().enumerate().map(|(i,x)|{
            let fade=window(i as f64/SR,10.,0.0007,if calm{0.156}else{0.034});
            let amp=if k==1||k==2{duck[i]}else{1.};
            x.map(|v|((v*drive*gain).tanh()*amp*fade) as f32)
        }).collect()
    });
    events.sort_by_key(|e|e["sample"].as_u64());
    (parts,json!({"bars":bars,"events":events}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn clap_cues_are_sample_locked_and_the_freeze_stops_the_drums(){
        let (p,log)=stamp(44,1.,1.,Grid::default());
        let marks:Vec<_>=log["events"].as_array().unwrap().iter().filter(|e|e["type"]=="clap")
            .map(|e|e["sample"].as_u64().unwrap()).collect();
        for at in [80000,100000,120000,140000,150000,155000,260000,300000,340000,380000,390000,395000]{
            assert!(marks.contains(&at));
        }
        assert!(p[0][400000..].iter().flatten().all(|v|*v==0.));
        assert!(p.iter().flatten().flatten().all(|v|v.is_finite()));
    }
}
