//! Pitch-synchronous overlap-add on measured voiced runs in source time.
//! Unvoiced consonants, gaps, ambiguous intervals and other voices pass through.
use super::{json,model,Value};

const HOP:usize=960;
type Pair=[f32;2];

pub(super) fn configure(score:&mut Value,index:usize,value:Option<&Value>)->Result<(),String>{
    if !model::source_only(score){return Err("select a speech source".into());}
    let track=&score["review"]["acoustics"]["tracks"][index];
    let key=track["voice"].as_str().filter(|v|v.starts_with("speaker_"))
        .ok_or("choose a measured single voice")?.to_owned();
    if !track["delivery"]["f0HzP10P50P90"].is_array(){return Err("no pitch evidence".into());}
    let old=&score["delivery"][&key];
    let state=if let Some(spec)=value{
        let fields=spec.as_object().ok_or("expected delivery parameters")?;
        if fields.keys().any(|key|!matches!(key.as_str(),"pitch"|"slope"|"swing"|"accent")){
            return Err("unknown delivery parameter".into());
        }
        let mut next=json!({});
        for (k,bound) in [("pitch",4.),("slope",8.),("swing",1.),("accent",4.)]{
            let v=match fields.get(k){
                Some(n)=>n.as_f64().filter(|x|x.abs()<=bound).ok_or("invalid delivery parameter")?,
                None=>old[k].as_f64().unwrap_or(0.),
            };
            next[k]=json!(v);
        }
        next
    }else if old.is_object(){Value::Null}
    else{json!({"pitch":0.0,"slope":5.0,"swing":0.72,"accent":2.0})};
    score["delivery"][&key]=state;
    Ok(())
}

#[derive(Default)]
pub(super) struct Schedule{grains:Vec<Grain>}

struct Grain{
    a:usize,b:usize,x:usize,y:usize,
    first:usize,last:usize,gain:f32,
}

impl Schedule{
    pub fn new(score:&Value,k:usize)->Self{
        let mut out=Self::default();
        if k!=4||!model::source_only(score)||!score["delivery"].is_object(){return out;}
        let r=&score["review"];
        let origin=r["origin"].as_u64().unwrap_or(0);
        for t in model::list(&r["acoustics"]["turns"]){
            let Some(name)=t["voice"].as_str().filter(|v|v.starts_with("speaker_")) else{continue};
            let p=&score["delivery"][name];
            if !p.is_object(){continue;}
            let amount=|key:&str,bound:f64|p[key].as_f64().unwrap_or(0.).clamp(-bound,bound);
            let settings=[amount("pitch",4.),amount("slope",8.),amount("swing",1.),amount("accent",4.)];
            if settings==[0.;4]{continue;}
            let bound=|key:&str|t[key].as_u64().and_then(|v|v.checked_sub(origin)).filter(|&v|v<=30*48000).map(|v|v as usize);
            let (Some(a),Some(b))=(bound("sourceSample"),bound("endSample")) else{continue};
            if b<=a||out.grains.last().is_some_and(|g|g.b>a){continue;}
            let bins=model::list(&t["delivery"]["f0Hz"]);
            if bins.len()!=(b-a).div_ceil(HOP){continue;}
            let f0=|i:usize|bins[i].as_f64().filter(|v|(62.0..=420.0).contains(v));
            let mut j=0;
            while j<bins.len(){
                if f0(j).is_none(){j+=1;continue;}
                let first=j;
                while j<bins.len()&&f0(j).is_some(){j+=1;}
                if j-first<3{continue;}
                let hz=|pos:usize|f0(((pos-a)/HOP).clamp(first,j-1)).unwrap_or(120.);
                out.island(a,b,a+HOP*first,(a+HOP*j).min(b),hz,settings);
            }
        }
        out
    }

    fn island(&mut self,a:usize,b:usize,first:usize,last:usize,hz:impl Fn(usize)->f64,settings:[f64;4]){
        let [pitch,slope,swing,accent]=settings;
        let mut src=vec![];
        let mut p=first as f64;
        while p<last as f64{
            src.push(p.round() as usize);
            p+=48000./hz(p as usize);
        }
        let mut at=first as f64;
        let mut prev=None;
        while at<last as f64{
            let dst=at.round() as usize;
            let phase=(at-a as f64)/(b-a) as f64;
            let u=(at-first as f64)/(last-first) as f64;
            // Keep the time warp monotone and pin both ends of each island.
            let cycles=((last-first) as f64/14400.).round().max(1.);
            let wave=(std::f64::consts::TAU*cycles*u).sin();
            let delta=wave*swing*((last-first) as f64*0.095/cycles).min(1360.);
            let goal=at+delta;
            let k=src.partition_point(|&v|(v as f64)<goal).min(src.len()-1);
            let center=if k>0&&goal-(src[k-1] as f64)<src[k] as f64-goal{src[k-1]}else{src[k]};
            if let Some((left,x))=prev{
                let gain=10f64.powf(accent*wave/20.) as f32;
                self.grains.push(Grain{a:left,b:dst,x,y:center,first,last,gain});
            }
            prev=Some((dst,center));
            let shift=(pitch+slope*(phase-0.5)).clamp(-6.,6.);
            at+=48000./hz(center)*2f64.powf(-shift/12.);
        }
    }

    pub fn read(&self,pcm:&[Pair],i:usize)->Pair{
        let dry=pcm[i];
        if self.grains.is_empty(){return dry;}
        let k=self.grains.partition_point(|g|g.b<=i);
        let Some(g)=self.grains.get(k).filter(|g|g.a<=i) else{return dry};
        let lo=g.x+(i-g.a);
        let hi=g.y.saturating_sub(g.b-i);
        if hi<g.first||lo>=g.last||hi>=pcm.len()||lo>=pcm.len(){return dry;}
        let t=(i-g.a) as f32/(g.b-g.a) as f32;
        let blend=t*t*(3.-2.*t);
        let wet=((i-g.first).min(g.last-i) as f32/960.).min(1.);
        std::array::from_fn(|ch|{
            let x=pcm[lo][ch];
            dry[ch]+wet*((x+(pcm[hi][ch]-x)*blend)*g.gain-dry[ch])
        })
    }
}

/// One bounded stereo packet from a caller-owned PCM stream. No device or
/// process-global audio state. The caller can change settings on every packet.
pub(super) fn packet(p:&Value)->Result<Value,String>{
    use base64::{Engine as _,engine::general_purpose::STANDARD};
    #[cfg(not(target_arch="wasm32"))]
    let stamp=std::time::Instant::now();
    const N:usize=6*HOP;
    let input=p["pcm"].as_str().filter(|s|s.len()==N*4/3*4)
        .ok_or("expected 5760 frames of base64 stereo s16le at 48 kHz")?;
    let bytes=STANDARD.decode(input).map_err(|_|"invalid PCM encoding")?;
    if bytes.len()!=4*N{return Err("invalid packet length".into());}
    let mut args=[0.;4];
    for (i,(key,bound)) in [("pitch",4.),("slope",8.),("swing",1.),("accent",4.)].into_iter().enumerate(){
        if let Some(v)=p.get(key){args[i]=v.as_f64().filter(|v|v.abs()<=bound).ok_or("invalid delivery parameter")?;}
    }
    let frames:Vec<Pair>=bytes.chunks_exact(4).map(|v|[
        i16::from_le_bytes([v[0],v[1]]) as f32,i16::from_le_bytes([v[2],v[3]]) as f32
    ]).collect();
    // Estimate a period over each 40 ms region. A conservative normalized
    // correlation threshold keeps noisy attacks in the unprocessed path.
    let mono:Vec<_>=frames.chunks_exact(6).map(|g|g.iter().map(|x|x[0]+x[1]).sum::<f32>()/12.).collect();
    let mut hz=[0.;6];
    for (i,freq) in hz.iter_mut().enumerate(){
        let start=(i*160usize).saturating_sub(80).min(mono.len()-320);
        let x=&mono[start..start+320];
        let mean=x.iter().sum::<f32>()/320.;
        let mut y=[0.;320];
        for (a,b) in y.iter_mut().zip(x){*a=*b-mean;}
        if y.iter().map(|v|v*v).sum::<f32>()<320.*65.*65.{continue;}
        let mut corr=[0f32;126];
        for lag in 19..126{
            let (mut num,mut den)=(0.,0.);
            for (&a,&b) in y.iter().zip(&y[lag..]){num+=a*b;den+=a*a+b*b;}
            corr[lag]=2.*num/den.max(1.);
        }
        let threshold=(corr.iter().copied().fold(0.,f32::max)-0.09).max(0.65);
        if let Some(k)=(20..125).find(|&j|corr[j]>=threshold&&corr[j]>corr[j-1]&&corr[j]>=corr[j+1]){
            *freq=8000./k as f64;
        }
    }
    let mut plan=Schedule::default();
    let mut j=0;
    while j<hz.len()&&args!=[0.;4]{
        if hz[j]==0.{j+=1;continue;}
        let a=j;
        while j<hz.len()&&hz[j]>0.{j+=1;}
        if j-a>=3{
            plan.island(0,N,a*HOP,j*HOP,|pos|hz[(pos/HOP).clamp(a,j-1)],args);
        }
    }
    let mut raw=Vec::with_capacity(bytes.len());
    for i in 0..N{
        for v in plan.read(&frames,i){raw.extend_from_slice(&(v.round() as i16).to_le_bytes());}
    }
    let mut response=json!({"pcm":STANDARD.encode(raw),"frames":N,"rate":48000,"packetMs":120,"f0Hz":hz,
        "grains":plan.grains.len()});
    #[cfg(not(target_arch="wasm32"))]
    {response["processMicros"]=json!(stamp.elapsed().as_micros() as u64);}
    Ok(response)
}

#[cfg(test)]
mod tests{
    use super::*;

    #[test]
    fn bounded_stream_has_a_bit_exact_bypass_and_no_device(){
        use base64::{Engine as _,engine::general_purpose::STANDARD};
        let raw:Vec<u8>=(0..5760).flat_map(|i|{
            let x=(12000.*(i as f32*std::f32::consts::TAU/240.).sin()) as i16;
            [x,-x/2].into_iter().flat_map(i16::to_le_bytes)
        }).collect();
        let mut p=json!({"pcm":STANDARD.encode(&raw)});
        assert_eq!(packet(&p).unwrap()["pcm"],p["pcm"]);
        p["swing"]=json!(0.9);
        p["slope"]=json!(5.);
        let result=packet(&p).unwrap();
        assert_ne!(result["pcm"],p["pcm"]);
        assert_eq!(result["frames"],5760);
        assert!(packet(&json!({"pcm":"Zg=="})).is_err());
    }
    #[test]
    fn shift_retains_the_other_voice_and_timebase(){
        let mut s=json!({"review":{"mode":"speech","audio":true,"origin":480000,"acoustics":{
            "tracks":[{"voice":"speaker_1","delivery":{"f0HzP10P50P90":[200,200,200]}}],
            "turns":[{"voice":"speaker_1","sourceSample":480000,"endSample":528000,"delivery":{"f0Hz":vec![200;50]}}]}}});
        assert!(configure(&mut s,0,Some(&json!({"swing":2}))).is_err());
        configure(&mut s,0,Some(&json!({"pitch":3.0}))).unwrap();
        let data:Vec<_>=(0..96000).map(|i|[(i as f32*std::f32::consts::TAU/240.).sin();2]).collect();
        let plan=Schedule::new(&s,4);
        let out:Vec<_>=(0..data.len()).map(|i|plan.read(&data,i)).collect();
        assert_eq!(&out[48000..],&data[48000..]);
        let hz=out[1200..46800].windows(2).filter(|w|w[0][0]<0.&&w[1][0]>=0.).count() as f32/0.95;
        assert!((hz-237.84).abs()<3.,"{hz}");
        configure(&mut s,0,None).unwrap();
        assert!(Schedule::new(&s,4).grains.is_empty());
    }
}
