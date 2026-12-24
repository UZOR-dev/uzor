//! Source-synchronous overlap-add. Every phrase owns a fixed half-open interval.
//! Pitch, energy and timing are separate codebooks. Edits never modify dry PCM.
use super::{Layer, Pair, Value, number, setting, curve, Curve};

pub(super) struct Group {
    pub a:usize,
    pub b:usize,
    observed:[Curve;3],
}

impl Group {
    pub fn parse(p:&Value,n:usize,prev:usize)->Result<Self,String>{
        let [a,b]:[usize;2]=serde_json::from_value(p["samples"].clone()).map_err(|_|"invalid group")?;
        if a<prev||b>n||b<=a+960{return Err("unordered or short group".into());}
        Ok(Self{a,b,observed:[curve(&p["st"],12.)?,curve(&p["db"],24.)?,curve(&p["delay"],0.2)?]})
    }
}

fn at(c:&Curve,u:f64)->f64{
    let t=u.clamp(0.,1.)*8.;
    let i=(t as usize).min(7);
    c[i]+(c[i+1]-c[i])*(t-i as f64)
}

pub(super) struct Shape {
    pub shifts:Curve,
    pub gain:Curve,
    pub timing:Curve,
    formant:f64,
}

impl Shape {
    pub fn new(profiles:&[[Curve;3]],g:&Group,v:&Value)->Self{
        let r=&v["profile"];
        let target=|d:usize|profiles[r[d].as_u64().unwrap_or(0).min(3) as usize][d];
        let strength=|id:&str|number(v,id,0.);
        let pitch=setting(v,"pitch")*8.-4.;
        let slope=setting(v,"slope")*12.-6.;
        let formant=2f64.powf((setting(v,"formant")*4.-2.)/12.);
        let shifts=std::array::from_fn(|i|{
            let hand=v["points"][i].as_f64().unwrap_or(0.5).clamp(0.,1.)*8.-4.;
            (pitch+hand+slope*(i as f64/8.-0.5)+strength("intonation")*(target(0)[i]-g.observed[0][i])).clamp(-6.,6.)
        });
        let gain=std::array::from_fn(|i|(strength("accent")*(target(1)[i]-g.observed[1][i])).clamp(-5.,5.));
        // Constrain the local rate, even for an extreme preset. Both ends are fixed.
        let mut timing:Curve=std::array::from_fn(|i|{
            (target(2)[i]-g.observed[2][i])*strength("rhythm")*(g.b-g.a) as f64
        });
        timing[0]=0.;
        timing[8]=0.;
        let bound=(g.b-g.a) as f64*0.32/8.;
        let max_delta=timing.windows(2).map(|p|(p[1]-p[0]).abs()).fold(0.,f64::max);
        let max_shift=timing.iter().map(|x|x.abs()).fold(0.,f64::max);
        let scale=(bound/max_delta.max(bound)).min(3120./max_shift.max(3120.));
        for v in &mut timing{*v*=scale;}
        Self{shifts,gain,timing,formant}
    }

    pub fn target(&self,g:&Group,pos:usize)->f64{
        let u=(pos-g.a) as f64/(g.b-g.a) as f64;
        pos as f64+at(&self.timing,u)
    }

    pub fn delta(&self,g:&Group,pos:usize)->f64{
        at(&self.shifts,(pos-g.a) as f64/(g.b-g.a) as f64)
    }

    fn render(&self,layer:&Layer,g:&Group,out:&mut [Pair]){
        let hz=|p:usize|layer.hz.get(p/480).copied().unwrap_or(0.);
        let period=|p:usize|if hz(p)>0.{48000./hz(p)}else{240.};
        let speed=self.formant;
        let mut marks=Vec::new();
        let mut src=g.a as f64;
        while src<g.b as f64{
            let i=(src.round() as usize).min(g.b-1);
            marks.push((self.target(g,i),i));
            src+=period(i);
        }
        let mut next=g.a as f64;
        let mut left=g.a;
        let mut prev=g.a;
        let mut k=0;
        while left<g.b{
            let voiced=hz(prev)>0.;
            let pitch=if voiced{self.delta(g,prev)}else{0.};
            next+=period(prev)*2f64.powf(-pitch/12.);
            let right=(next.round() as usize).min(g.b);
            while k+1<marks.len()&&(marks[k].0+marks[k+1].0)*0.5<next{k+=1;}
            let center=if right==g.b{g.b}else{marks[k].1};
            let rate=if voiced{speed}else{1.};
            let amp=10f32.powf(at(&self.gain,(prev-g.a) as f64/(g.b-g.a) as f64) as f32/20.);
            let sample=|p:f64|{
                let p=p.clamp(g.a as f64,(g.b-1) as f64);
                let j=p as usize;
                let x=layer.pcm[j];
                let y=layer.pcm[(j+1).min(g.b-1)];
                [x[0]+(y[0]-x[0])*p.fract() as f32,x[1]+(y[1]-x[1])*p.fract() as f32]
            };
            for i in left..right{
                let t=(i-left) as f32/(right-left) as f32;
                let u=t*t*(3.-2.*t);
                let a=sample(prev as f64+(i-left) as f64*rate);
                let b=sample(center as f64-(right-i) as f64*rate);
                let wet=((i-g.a).min(g.b-1-i) as f32/960.).min(1.);
                let dry=layer.pcm[i];
                out[i]=std::array::from_fn(|c|dry[c]+wet*((a[c]+(b[c]-a[c])*u)*amp-dry[c]));
            }
            left=right;
            prev=center.min(g.b-1);
        }
    }
}

pub(super) fn morph(layer:&Layer,profiles:&[[Curve;3]],v:&Value)->Vec<Pair>{
    let mut out=layer.pcm.clone();
    for (j,g) in layer.groups.iter().enumerate(){
        let shape=Shape::new(profiles,g,super::local(v,j));
        if shape.timing!=[0.;9]||shape.shifts!=[0.;9]||shape.gain!=[0.;9]||shape.formant!=1.{
            shape.render(layer,g,&mut out);
        }
    }
    out
}
