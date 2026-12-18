//! An original all-pole formant instrument for sung and speech-like cues.
//! These are synthetic syllables. No imported voices or speaker profiles.
use super::{Sound, Sound::*, Rng, SR, TAU, dsp};

#[derive(Default)]
struct Pole {
    one:f64,
    two:f64,
    a:f64,
    b:f64,
    gain:f64,
}

impl Pole {
    fn tune(&mut self, freq:f64, width:f64) {
        let w=TAU*freq/SR;
        let r=(-0.5*TAU*width/SR).exp();
        self.a=2.*r*w.cos();
        self.b=-r*r;
        self.gain=2.*(1.-r)*w.sin();
    }
    fn tick(&mut self,x:f64) -> f64 {
        let y=self.gain*x+self.a*self.one+self.b*self.two;
        self.two=self.one;
        self.one=y;
        y
    }
}

fn vowel(c:u8) -> [f64;3] {
    match c {
        b'i'=>[310.,2360.,3030.],
        b'e'=>[530.,1940.,2650.],
        b'o'=>[492.,871.,2430.],
        b'u'=>[342.,755.,2130.],
        _=>[782.,1210.,2600.],
    }
}

pub(super) fn sing(y:&mut [f64],v:Sound,text:&str,f:f64,tone:f64,id:u32,rng:&mut Rng) {
    let len=y.len() as f64/SR;
    let bytes=text.as_bytes();
    let head=bytes[0];
    let last=*bytes.last().unwrap_or(&head);
    let at=bytes.iter().position(|c|b"aeiou".contains(c)).unwrap_or(bytes.len());
    let voiced=at<bytes.len();
    let fric=matches!(head,b's'|b'z'|b'c'|b'h'|b'v') || text=="tss";
    let nasal=matches!(head,b'm'|b'n'|b'l');
    let begin=if !voiced {len} else if at==0 {0.003} else if fric {0.062} else {0.039};
    let begin=if voiced {begin.min(len*0.33)} else {begin};
    let end=if matches!(last,b'm'|b'r'|b'y') {len*0.77} else {len};
    let formant=vowel(*bytes.get(at).unwrap_or(&b'a'));
    let scale=tone.sqrt()*match v {
        Bright(_)=>1.34, Low(_)=>0.76, Talk(_)|Radio(_)=>0.89, _=>1.,
    };
    let mut res:[Pole;3]=Default::default();
    let is_speech=matches!(v,Talk(_)|Radio(_)|Whisper(_));
    let whisper=matches!(v,Whisper(_));
    let shout=matches!(v,Shout(_));
    let mut p=0.0_f64;
    let mut prev=0.;
    let mut hold=0.;
    for (i,x) in y.iter_mut().enumerate() {
        let t=i as f64/SR;
        let u=t/len;
        let on=((t-begin+0.006)/0.019).clamp(0.,1.);
        let off=((t-end)/0.029).clamp(0.,1.);
        let gate=on*(1.-off);
        let rasp=(1.-u*1.38).max(0.);
        let pitch=if is_speech {
            let up=if (id==100 && text=="da") || text=="chem" {0.20*u} else {-0.148*u};
            1.+up+0.059*(u*4.6).sin()
        } else if matches!(v,Tenor(_)) {
            1.+0.022*(31.*t).sin()-0.094*(-((u-0.44)*18.).powi(2)).exp()
        } else {1.-0.046*(-t*52.).exp()+0.008*(34.*t).sin()};
        p+=f*pitch/SR;
        let voice=|q:f64| {
            let z=q.fract();
            if z<0.56 {(z*TAU/0.56).sin()*(z*std::f64::consts::PI/0.56).sin()} else {0.}
        };
        let mut src=voice(p);
        if shout {src+=0.71*voice(p*0.977+0.16)+0.62*voice(p*1.021+0.08);}
        let white=rng.noise();
        let consonant=if t<begin {
            if fric {0.26+0.17*(t*146.).sin()} else if nasal {0.021} else {0.54*(-t*139.).exp()}
        } else {0.};
        if i%24==0 {
            for n in 0..3 {
                let start=if nasal {[256.,1020.,1960.]} else {[392.,1610.,2350.]};
                let mut target=start[n]+(formant[n]-start[n])*gate;
                if last==b'y' {target=target*(1.-off)+vowel(b'i')[n]*off;}
                let shift=if id==82 {1.-0.25*rasp} else {1.};
                res[n].tune(target*scale*shift,[104.,148.,239.][n]*if shout {1.68}else{1.});
            }
        }
        let source=if whisper {white*0.65} else {src+white*if shout {0.14} else {0.052}};
        let source=source*(if nasal {0.41+0.59*on} else {on})*(1.-0.56*off);
        let sound=2.16*res[0].tick(source)+1.56*res[1].tick(source)+0.95*res[2].tick(source);
        let raw=(sound+0.14*source+(white-prev*0.71)*consonant)*(1.-u.powi(5)*0.43);
        prev=white;
        *x=if matches!(v,Low(_)) {
            if i%7==0 {hold=(raw*31.).round()/31.;}
            hold
        } else {raw};
    }
    if matches!(v,Radio(_)) {dsp::band(y,362.,2910.,3);}
    let rms=(y.iter().map(|x|x*x).sum::<f64>()/y.len().max(1) as f64).sqrt();
    let gain=(0.45/rms.max(0.026)).clamp(0.39,6.8);
    for x in y {*x=(*x*gain).tanh();}
}
