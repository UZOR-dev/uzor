//! Oscillators, resonant bodies, synthetic vocal articulations and noise cues.
//! The envelope of each event is closed locally before it reaches a stem.
use super::{Sound, Sound::*, Rng, SR, TAU, dsp, hz};
mod speech;

pub(super) fn note(patch:Sound,key:u8,len:usize,tone:f64,step:usize,id:u32,rng:&mut Rng) -> Vec<f64> {
    let freq = hz(key as f64);
    let mut y = vec![0.;len];
    let span = len as f64/SR;
    let (a,b) = match patch {
        Sine|Soft|Warm|Rubber|Slide|Clip|Crush|Triangle|Pulse|Saw|Stack|Fold|Reese|
        Growl|Bark|ReverseBass|Gliss|Scoop|Dial|Port|Beacon => {
            synth(&mut y,patch,freq,tone,step,id);
            match patch {
                Sine|Soft|Warm => (0.008,0.038),
                Stack|Port|Beacon => (0.014,0.045),
                _ => (0.0017,0.013),
            }
        }
        Pick|Slap|Nylon|Steel|Pluck|Pizz|Bamboo|Chorus|Fall|Tremolo|Fuzz|Chug|Pinch|
        Tine|Felt|Clav|TapeKeys => {
            string(&mut y,patch,freq,tone,rng);
            match patch {
                Tine|Felt|TapeKeys => (0.0058,0.097),
                Tremolo => (0.18,0.27),
                _ => (0.00072,0.023),
            }
        }
        Bow|Viola|Reed|Pipe|Organ|Halo|Strings|Cup|Horn|Brass|Choir => {
            sustained(&mut y,patch,freq,tone,id,rng);
            match patch {
                Cup|Horn|Brass => (0.0041,0.029),
                Reed|Pipe|Organ => (0.018,0.065),
                _ => (0.128,0.19),
            }
        }
        Harp|Glass|Chime|Celesta|Toy|Bell|Marimba|MusicBox|Ceramic|Star|Spring|Iron|
        Clank|Block|Cow|Water|Pop|Bend|Croak|Wheel|Skid|Doppler => {
            strike(&mut y,patch,freq,tone,step,id,rng);
            if matches!(patch,Glass|Ceramic) {(0.10,0.13)} else {(0.00076,0.032)}
        }
        Motor|Rev|Brake|Hum|Wire|Fan => {
            machine(&mut y,patch,freq,tone,id,rng);
            if matches!(patch,Hum|Fan|Wire) {(0.021,0.095)} else {(0.005,0.041)}
        }
        Rustle|Wind|Surf|Scrape|Breath|Paper|Brush|Shake|Swell|Crash|Thud|Shutter|
        Ratchet|Bits|Gate|Whip|Switch|Reverse|Static|Gravel|Chain|Crowd|Snap => {
            texture(&mut y,patch,freq,tone,rng);
            if matches!(patch,Wind|Surf|Crowd|Reverse|Swell|Breath) {(0.08,0.069)} else {(0.00034,0.012)}
        }
        Talk(text)|Vox(text)|Bright(text)|Low(text)|Tenor(text)|Shout(text)|Whisper(text)|Radio(text) => {
            speech::sing(&mut y,patch,text,freq,tone,id,rng);
            (0.0038,0.022)
        }
    };
    dsp::fade(&mut y,f64::min(a,span*0.36),f64::min(b,span*0.34));
    y
}

// Polynomial edge correction keeps saw and variable duty-cycle voices from
// folding their hard transitions back through the bright end of the range.
fn saw(phase:f64,delta:f64) -> f64 {
    let x = phase.fract();
    let mut value=2.*x-1.;
    if x<delta {value+=(1.-x/delta).powi(2);}
    if x>1.-delta {value-=(1.-(1.-x)/delta).powi(2);}
    value
}

fn synth(out:&mut [f64],v:Sound,f:f64,tone:f64,j:usize,id:u32) {
    let span=out.len() as f64/SR;
    let mut p=0.0_f64;
    let mut held=0.;
    for (i,x) in out.iter_mut().enumerate() {
        let t=i as f64/SR;
        let u=t/span;
        let rise=match v {
            Slide if id==97 && j>=8 => -7.*u,
            Slide if id==50 => 4.7*u*u,
            Slide => 5.*u*u,
            Gliss => 12.*u,
            Scoop => -5.*(-t*39.).exp(),
            Port => -2.7*(-t*9.).exp(),
            Reese => -2.2*(1.-u).powi(3),
            ReverseBass => -8.*(1.-u).powi(2),
            _=>0.,
        };
        let delta=f/SR*(rise/12.).exp2();
        p+=delta;
        let phase=TAU*p;
        let a=phase.sin();
        let b=(phase*2.).sin();
        let transient=(-t*12.).exp();
        *x=match v {
            Sine=>a,
            Soft=>(a+0.19*b)*(-t*1.21).exp(),
            Warm=>(a*1.56+0.51*b+0.17*(3.*phase).sin()).tanh()*(-t*0.82).exp(),
            Rubber=>(phase+tone*transient*1.27*b).sin()*(-t*3.48).exp(),
            Slide=>0.84*a+0.28*b+0.18*(3.*phase).sin()*transient,
            Clip=>(2.41*a+0.97*saw(p,delta)+0.26*(phase*5.).sin()).tanh(),
            Crush=>{
                if i%11==0 {held=((a+0.62*saw(p,delta))*6.).round()/6.;}
                held.tanh()
            }
            Triangle=>2.*(2.*p.fract()-1.).abs()-1.,
            Pulse=>0.77*(saw(p,delta)-saw(p+0.34+0.18*(TAU*t*3.1).sin(),delta)),
            Saw=>0.84*saw(p,delta)+0.36*a,
            Stack=>{
                let mut sum=0.;
                for detune in [-0.012,-0.0051,0.,0.0048,0.011] {
                    let k=1.+detune;
                    sum+=saw(p*k,delta*k);
                }
                (sum*0.38).tanh()+0.22*a
            }
            Fold=>(2.7*(a+0.73*b*transient)*tone).sin()*0.79+0.31*a,
            Reese=>0.61*a+0.47*saw(p*0.978,delta)+0.46*saw(p*1.023,delta),
            Growl=>{
                let lfo=0.5-0.5*(TAU*u*2.).cos();
                let depth=if id==87 {2.6+5.9*lfo} else {1.2+1.87*lfo};
                let modulated=(2.*phase+depth*tone*(phase*3.07).sin()).sin();
                if id==87 {
                    0.37*a+0.72*(modulated*1.89+0.47*saw(p*6.,delta*6.)).tanh()
                } else {0.44*a+0.73*modulated}
            }
            Bark=>{
                let form=(phase*3.+8.4*transient*(phase*2.5).sin()).sin();
                0.39*a+(form*1.89+0.72*(phase*5.).sin()).tanh()*(-t*4.).exp()
            }
            ReverseBass=>u.powf(1.43)*(1.96*a+0.84*saw(p,delta)).tanh(),
            Gliss=>0.69*(saw(p,delta)-saw(p+0.17,delta)),
            Scoop=>0.61*a+0.49*saw(p,delta),
            Dial=>0.61*a+0.51*(TAU*t*(if j%2==0 {1209.} else {1477.})).sin(),
            Port=>0.42*a+0.51*(phase*1.007).sin()+0.28*saw(0.995*p,delta),
            Beacon=>(phase+0.34*(8.*t).sin()).sin()*(0.39+0.16*(TAU*t*2.15).sin()),
            _=>unreachable!(),
        };
    }
    let cut = match v {
        Sine=>return,
        Soft|Warm|Rubber => 920.,
        Reese|Clip|Crush|Slide|Bark|Growl|ReverseBass=>2120.,
        Pulse|Gliss|Triangle=>9210.,
        _=>4610.,
    };
    dsp::high(out,26.,2);
    dsp::low(out,cut*tone,2);
}

// A picked string circulates in a fractional delay. The excitation depends
// on the point of contact, the pickup reads the difference between taps.
// Each take has its own pitch, pick angle, muted envelope and speaker.
pub(super) fn electric(v:Sound,key:u8,len:usize,tone:f64,step:usize,pair:bool,rng:&mut Rng) -> Vec<f64> {
    let clean=v==Chorus;
    let muted=v==Chug;
    let haze=v==Tremolo;
    let mut out=vec![0.;len];
    let strings=if pair {2} else {1};
    for string in 0..strings {
        let freq=hz(key as f64+7.*string as f64+rng.uniform(-0.054,0.054));
        let period=SR/freq;
        let size=period.ceil() as usize;
        let frac=size as f64-period;
        let position=rng.uniform(0.13,0.26);
        let pickup=(rng.uniform(0.088,0.154)*period).round() as usize;
        let mut line=vec![0.;size];
        let mut dust=0.;
        for (i,p) in line.iter_mut().enumerate() {
            let phase=i as f64/period;
            let rise=(phase/position).min((1.-phase)/(1.-position));
            dust+=0.41*(rng.noise()-dust);
            *p=1.8*rise-0.9+0.13*dust;
        }
        let loss=if muted {7.3} else if haze {0.26} else {1.27};
        let feedback=(-loss/freq).exp();
        let offset=if string==0 {0} else {dsp::samples(rng.uniform(0.0012,0.0032))};
        let amp=if string==0 {1.} else {0.64};
        let mut prev=0.;
        for (i,x) in out.iter_mut().skip(offset).enumerate() {
            let j=i%size;
            let sample=line[j];
            let next=line[(j+1)%size];
            let bridge=line[(j+pickup)%size];
            line[j]=feedback*(sample+frac*(next-sample));
            let t=i as f64/SR;
            let noise=rng.noise();
            let scratch=(noise-prev*0.81)*(-t*246.).exp();
            prev=noise;
            *x+=amp*(sample-0.74*bridge+0.34*scratch);
        }
    }
    let drive=if clean {1.28} else if haze {2.54} else if muted {4.92} else {5.63};
    let attack=if step%4==0 {1.} else {0.84};
    dsp::high(&mut out,if clean {130.} else {84.},1);
    for (i,x) in out.iter_mut().enumerate() {
        let t=i as f64/SR;
        let envelope=if muted {(-t*4.85).exp()}
            else if haze {0.73+0.26*(27.*t).sin()} else {1.};
        let input=*x*drive*attack;
        *x=envelope*((input+0.063).tanh()-0.063);
    }
    let mut cone=out.clone();
    dsp::band(&mut cone,1360.*tone,3270.*tone,2);
    let presence=if clean {0.51} else {0.79};
    for (x,mid) in out.iter_mut().zip(cone) {*x+=presence*mid;}
    dsp::high(&mut out,if clean {152.} else {76.},2);
    dsp::low(&mut out,rng.uniform(3890.,4710.)*tone,4);
    let release:f64=if muted {0.009} else {0.034};
    dsp::fade(&mut out,if haze {0.097} else {0.00042},release.min(0.24*len as f64/SR));
    out
}

fn string(out:&mut [f64],v:Sound,f:f64,tone:f64,rng:&mut Rng) {
    let span=out.len() as f64/SR;
    let (decay,edge,pick) = match v {
        Steel=>(3.1,0.59,0.52), Nylon=>(3.53,0.21,0.23),
        Pizz=>(10.9,0.29,0.48), Bamboo=>(5.8,0.39,0.30),
        Pick=>(2.56,0.38,0.32), Slap=>(3.8,0.64,0.88),
        Pluck=>(4.55,0.31,0.095), Clav=>(6.12,0.68,0.27),
        Chug=>(12.7,0.57,0.48), Fuzz=>(2.2,0.63,0.52),
        Pinch=>(1.44,0.38,0.31), Tremolo=>(0.12,0.46,0.15),
        Chorus|Fall=>(2.18,0.46,0.42),
        Tine|TapeKeys=>(1.65,0.26,0.08), Felt=>(1.87,0.17,0.19),
        _=>unreachable!(),
    };
    let f=f*rng.uniform(0.9988,1.0012);
    let mut p=0.0_f64;
    let mut air=0.0_f64;
    for (i,x) in out.iter_mut().enumerate() {
        let t=i as f64/SR;
        let u=t/span;
        let bend=match v {
            Fall=>-5.*(u*1.26).min(1.),
            Pinch=>-1.6*(-t*20.).exp()+0.39*(36.5*t).sin()*(t*3.9).min(1.),
            TapeKeys=>0.13*(4.71*t).sin()+0.036*(25.*t).sin(),
            Slap=>0.71*(-t*31.).exp(),
            _=>0.074*(-t*33.).exp(),
        };
        p+=TAU*f/SR*(bend/12.).exp2();
        let snap=(-t*16.).exp();
        let a=p.sin();
        let b=(p*2.0008).sin();
        let c=(p*3.004).sin();
        let high=(p*4.011).sin()+0.53*(p*6.02).sin()+0.35*(p*7.042).sin();
        let wood=a+0.38*b+0.19*c+edge*(0.31+snap)*high;
        let voiced=match v {
            Tine|TapeKeys=>(p+tone*(0.17+1.41*snap)*b).sin()
                +0.34*(p*0.997).sin()+0.17*(p*6.79).sin()*(-t*13.).exp(),
            Felt=>a+0.34*b+0.16*c+0.31*(p*1.004).sin()+0.14*high*snap,
            Bamboo=>a+0.31*(p*2.67).sin()*(-t*19.).exp()+0.22*b,
            Clav=>(p+1.28*b*snap).sin()+0.33*c,
            Chorus|Fall=>0.67*wood+0.57*(p*1.006+0.36*(19.*t).sin()).sin(),
            Tremolo=>(wood+0.7*(p*1.009).sin()).tanh()*(0.74+0.26*(28.*t).sin()),
            Chug|Fuzz=>{
                let fifth=(1.496*p).sin()+0.31*(p*4.493).sin();
                let pressure=if v==Chug {(-t*6.2).exp()} else {1.};
                ((wood+0.73*fifth)*pressure*2.76).tanh()
            }
            Pinch=>0.41*wood+0.68*c+0.25*(p*4.).sin(),
            _=>wood,
        };
        let noise=rng.noise();
        let contact=pick*(noise-air)*(-t*167.).exp();
        air=noise*0.56+air*0.44;
        *x=voiced*(-t*decay).exp()+contact;
    }
    let cutoff=match v {
        Felt|Nylon|TapeKeys=>2150.,
        Pick|Slap=>3240.,
        Chug|Fuzz|Tremolo=>3840.,
        _=>7530.,
    };
    dsp::low(out,tone*cutoff,3);
}

fn sustained(out:&mut [f64],v:Sound,f:f64,tone:f64,id:u32,rng:&mut Rng) {
    let span=out.len() as f64/SR;
    let f=f*rng.uniform(0.997,1.003);
    let vib=TAU*rng.uniform(4.5,5.93);
    let mut p=0.0_f64;
    let mut scrape=0.;
    for (i,x) in out.iter_mut().enumerate() {
        let t=i as f64/SR;
        let u=t/span;
        let attack=(-t*26.).exp();
        let hold=(t*4.5).min(1.);
        let pulse=(vib*t).sin();
        let vibrato=match v {Organ=>0.,Viola|Cup=>0.008,Strings|Pipe=>0.002,_=>0.004};
        p+=TAU*f/SR*(1.+vibrato*pulse*hold-if matches!(v,Horn|Cup|Brass){0.025*attack}else{0.});
        let a=p.sin();
        let b=(p*2.).sin();
        let c=(p*3.).sin();
        let breath=rng.noise()-scrape;
        scrape+=0.71*breath;
        let texture=breath*(0.043+attack*0.21);
        let rise=(std::f64::consts::PI*u).sin();
        *x=match v {
            Pipe=>0.85*a+0.19*b+0.066*c+texture,
            Organ=>a+0.45*b+0.21*c+0.16*(4.*p).sin(),
            Reed=>a+0.48*c+0.21*(5.*p).sin()+0.17*(7.*p).sin()+texture,
            Halo=>0.48*a+0.44*(p*1.005).sin()+0.24*(p*0.997).sin()+0.13*b*rise,
            Strings=>0.46*a+0.42*(p*1.007).sin()+0.44*saw(p/TAU,f/SR)+0.17*c+texture*0.53,
            Bow|Viola=>{
                let shine=if id==55 {0.15+rise*0.30} else {0.13+rise*0.14};
                let grain=(p*4.003).sin()+0.41*(p*7.012).sin();
                let bow=if id==55 {1.-0.39*(-((u-0.63)*17.).powi(2)).exp()} else {1.};
                let body=if id==58 && f<50. {0.58*a+0.92*b+0.51*c} else {a+0.47*b+0.28*c};
                (body+shine*grain+texture*1.35)*(0.71+0.32*rise)*bow
            }
            Cup|Horn|Brass=>{
                let edge=if v==Cup {0.22} else if v==Brass {0.49} else {0.36};
                let lip=(p+edge*(0.6+rise)*a).sin()+0.53*b+0.27*c;
                let buzz=(4.*p).sin()+0.47*(5.*p).sin()+0.35*(6.*p).sin();
                (lip+texture+edge*buzz*(0.64+attack))*(1.-0.29*u)
            }
            Choir=>{
                let glottis=(p+0.18*b).sin()+0.33*(p*1.009).sin()+0.32*(p*0.992).sin();
                0.63*glottis+0.17*c+0.091*(5.*p).sin()+texture*0.81
            }
            _=>unreachable!(),
        };
    }
    let cutoff=match v {Bow|Brass=>2890.,Organ|Choir=>2240.,_=>5140.};
    dsp::low(out,tone*cutoff,2);
}

fn strike(out:&mut [f64],v:Sound,f:f64,tone:f64,step:usize,id:u32,rng:&mut Rng) {
    let span=out.len() as f64/SR;
    let (decay,ratio,gain,extra) = match v {
        Harp=>(1.05,2.003,0.27,5.04), Glass=>(3.14,2.73,0.22,5.36),
        Chime=>(0.31,2.79,0.34,4.49), Celesta=>(0.48,3.98,0.31,6.03),
        Toy=>(0.39,2.12,0.56,3.37), MusicBox=>(0.59,2.04,0.24,6.66),
        Bell=>(0.89,2.57,0.34,5.51), Marimba=>(0.212,3.99,0.32,10.07),
        Ceramic=>(1.84,1.73,0.38,4.23), Star=>(0.23,1.50,0.43,2.04),
        Spring=>(0.126,1.68,0.55,3.44), Iron=>(1.16,2.34,0.46,5.07),
        Clank=>(0.154,1.91,0.58,4.27), Block=>(0.039,2.31,0.51,3.45),
        Cow=>(0.121,1.486,0.83,2.993), Water=>(0.064,2.07,0.22,3.10),
        Pop=>(0.055,1.83,0.24,2.97), Bend=>(0.105,1.59,0.34,2.28),
        Croak=>(0.149,1.94,0.39,3.15), Wheel=>(0.069,2.18,0.65,3.07),
        Skid=>(0.31,1.51,0.41,2.99), Doppler=>(0.89,2.37,0.32,4.18),
        _=>unreachable!(),
    };
    let mut p=0.0_f64;
    let mut hiss=0.;
    let bell=matches!(v,Celesta|Harp|Bell|MusicBox|Chime|Star|Glass);
    let sharp=if matches!(v,Block|Clank|Iron|Bend|Toy) {0.67} else if bell {0.072} else {0.26};
    for (i,x) in out.iter_mut().enumerate() {
        let t=i as f64/SR;
        let u=t/span;
        let arc=(std::f64::consts::PI*u).sin();
        let speed=match v {
            Water=>1.-0.62*(-t*81.).exp(),
            Pop=>1.+1.06*(-t*44.).exp(),
            Bend=>1.+0.72*(-t*32.).exp(),
            Spring=>1.+0.27*(t*73.).sin()*(-t*14.).exp(),
            Wheel=>1.+0.12*arc+0.04*(t*99.).sin(),
            Skid=>1.+0.16*(5.*u).sin()+0.055*(t*84.).sin(),
            Croak=>1.15-0.42*u+0.042*(68.*t).sin(),
            Doppler=>1.22-0.46*(0.5+0.5*((u-0.48)*9.).tanh()),
            MusicBox if id==61=>((step as f64/32.+t/4.)*0.5/12.).exp2(),
            _=>1.,
        };
        p+=TAU*f*speed/SR;
        let noise=rng.noise();
        hiss+=0.42*(noise-hiss);
        let grit=noise-hiss;
        let high=if extra*f<17300. {(p*extra).sin()} else {0.};
        let upper=gain*(ratio*p).sin()*(-t*3./decay).exp()+0.22*high*(-t*22.).exp();
        let open=if v==Harp {0.45+step as f64/21.} else {1.};
        let sustain=if bell {0.21*(p*1.003).sin()} else {0.};
        let wave=(p.sin()+sustain)*(-t/decay).exp()+open*upper*tone;
        let dry=wave+sharp*grit*(-t*165.).exp();
        *x=match v {
            Cow if matches!(id,97|102)=>{
                let square=(4.5*p.sin()).tanh()+0.86*(4.5*(ratio*p).sin()).tanh();
                let stick=(grit+0.42*(p*5.13).sin())*(-t*118.).exp();
                (0.62*dry+0.95*square*(-t*10.4).exp()+0.32*stick).tanh()
            }
            Cow=>(1.72*dry+0.31*(p*3.1).sin()*(-t*24.).exp()).tanh(),
            Skid=>arc*(0.25*dry+0.29*grit+0.29*(p+grit*0.28).sin()),
            Croak=>dry*(0.69+0.34*(t*142.).sin()),
            Doppler=>dry*(0.23+1.23*arc*arc),
            Glass=>dry*(0.65+0.32*(t*8.).sin()),
            _=>dry,
        };
    }
    dsp::low(out,(7050.*tone).min(15700.),2);
}

fn machine(out:&mut [f64],v:Sound,f:f64,tone:f64,id:u32,rng:&mut Rng) {
    let span=out.len() as f64/SR;
    let mut p=0.0_f64;
    let mut air=0.;
    for (i,x) in out.iter_mut().enumerate() {
        let t=i as f64/SR;
        let u=t/span;
        let rise=match v {
            Motor if id==94=>0.71+0.34*(1.-(-t*12.).exp())+0.046*(65.*t).sin(),
            Rev if id==91=>0.68+1.72*u-0.69*((u-0.64)*20.).tanh(),
            Motor|Rev=>0.69+u*1.18+0.018*(104.*t).sin(),
            Brake=>1.-0.88*u*u,
            _=>1.+0.003*(10.*t).sin(),
        };
        p+=TAU*f*rise/SR;
        let grain=rng.noise();
        air+=0.14*(grain-air);
        let pulse=(0.5+0.5*p.cos()).powi(5);
        let load=if id==91 {0.16+0.84*(std::f64::consts::PI*u).sin()} else {1.};
        *x=match v {
            Motor|Rev|Brake=>{
                let body=p.sin()+0.51*(2.*p).sin()+0.31*(2.99*p).sin()+0.22*(5.03*p).sin();
                let hiss=if v==Rev {0.53} else {0.22};
                ((body+0.57*(pulse-0.246)+hiss*air*(0.34+pulse))*1.56).tanh()*load
            }
            Wire=>(p.sin()+0.52*(3.*p).sin()+0.27*(8.*p).sin()+0.23*grain)*(0.64+0.17*(96.*t).sin()),
            Fan=>(0.57*p.sin()+air)*(0.62+0.27*(41.*t).sin()),
            Hum=>0.78*p.sin()+0.36*(2.*p).sin()+0.17*(4.003*p).sin()+0.13*air,
            _=>unreachable!(),
        };
    }
    dsp::band(out,28.,if id==91 {2390.*tone} else {4030.*tone},2);
}

fn texture(out:&mut [f64],v:Sound,f:f64,tone:f64,rng:&mut Rng) {
    let (low,high):(f64,f64) = match v {
        Crowd=>(386.,5400.), Rustle|Paper=>(1330.,8820.), Wind|Surf=>(151.,4260.),
        Breath=>(640.,5730.), Switch|Shutter|Thud=>(440.,6840.),
        Crash|Brush|Swell|Shake=>(3680.,15180.), Chain|Gravel=>(1210.,8950.),
        Static|Bits=>(470.,7400.), _=>(690.,8620.),
    };
    for x in out.iter_mut() { *x=rng.noise(); }
    dsp::band(out,low,(high*tone).clamp(low+1260.,18000.),2);
    let span=out.len() as f64/SR;
    let mut pebble=0.;
    let mut hold=0.;
    for (i,x) in out.iter_mut().enumerate() {
        let t=i as f64/SR;
        let u=t/span;
        let arc=(std::f64::consts::PI*u).sin();
        let p=TAU*f*t;
        let clicks=(0.5+0.5*(TAU*t*(15.+33.*u)).cos()).powi(7);
        let ring=(p.sin()+0.41*(p*2.35).sin()+0.26*(p*4.76).sin())*(-t*42.).exp();
        *x=match v {
            Rustle=>*x*arc*(0.23+0.22*(37.*t).sin()+0.16*(81.*t).sin()),
            Wind=>*x*arc*(0.23+0.088*(4.*t).sin()),
            Surf=>*x*(0.35+0.46*arc+0.16*(8.*t).sin()),
            Scrape=>(*x*0.44+0.37*(p+2.42*(1.71*p).sin()).sin())*arc*(0.54+0.41*u),
            Breath=>*x*arc*0.59,
            Paper=>*x*(0.31+0.34*(42.*t).sin()+0.23*clicks)*arc,
            Brush=>*x*(0.46+0.27*(85.*t).sin())*arc,
            Shake=>*x*clicks,
            Swell=>*x*u*u,
            Crash=>(*x+0.11*(p*5.2).sin()+0.13*(p*3.17).sin())*(-t*4.5).exp(),
            Thud=>0.85*(TAU*(f*0.5*t+1.-(-t*63.).exp())).sin()*(-t*24.).exp()+*x*(-t*146.).exp(),
            Switch|Snap=>ring+*x*(0.93*(-t*263.).exp()+0.42*(-(t-0.011).abs()*318.).exp()),
            Shutter=>ring*0.72+*x*((-t*123.).exp()+0.89*(-(t-0.059).abs()*117.).exp()),
            Ratchet=>(*x+0.44*(p*1.71).sin())*clicks*(0.57+u*0.39),
            Bits=>{
                if i%13==0 {hold=(*x*4.).round()/4.;}
                hold*(0.43+0.32*(84.*t).sin())
            }
            Gate=>(*x+0.54*ring)*(1.-u.powi(6)),
            Whip=>(*x+0.54*(p*u*2.).sin())*u.powi(4),
            Reverse=>(*x+0.47*(p+0.45*(p*2.).sin()).sin())*u.powi(2),
            Static=>0.24* *x,
            Gravel|Chain=>{
                if rng.uniform(0.,1.)<0.004 {pebble=1.;}
                pebble*=0.986;
                let metal=if v==Chain {0.57*(p*3.31).sin()} else {0.};
                (*x+metal)*pebble*arc
            }
            Crowd=>(*x+0.18*(p+0.43*(t*14.).sin()).sin())*(0.16+0.75*u),
            _=>unreachable!(),
        };
    }
}
