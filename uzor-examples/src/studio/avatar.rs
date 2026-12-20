//! A seekable performance. All input, including recorded face tracking,
//! is in Studio coordinates and shares the 48 kHz transport.
use super::{json,model,Studio,Value,Action,Op};
use base64::{Engine,engine::general_purpose::STANDARD};

#[path="upper_body.rs"] mod upper;

pub(super) fn observed_body(c:&Value,frame:usize)->Option<Value>{
    if frame>=model::list(&c["body"]["rows"]).len(){return None;}
    let at=u32::try_from(frame).ok()?.checked_mul(1600)?;
    upper::sample(c,at,[0.5;7],[1.;3]).map(|b|b.state())
}
#[path="face_motion.rs"] mod motion;
pub use motion::{DIALS,ACTORS,correct};
pub const AXES:[&str;12]=["yaw","pitch","roll","look-x","look-y","smile","brow","blink-l","blink-r","jaw","round","breath"];
pub const CAMS:[&str;4]=["front","portrait","side","wide"];
pub const HANDS:[&str;4]=["rest","wave","peace","point"];
pub const KEYS:[&str;37]=["yaw","pitch","roll","look-x","look-y","smile","brow","blink-l","blink-r","jaw","round","breath",
    "camera/front","camera/portrait","camera/side","camera/wide","gesture/rest","gesture/wave","gesture/peace","gesture/point",
    "model/echo","model/rook","track/head","track/face","track/eyes","track/lips","track/voice","track/damp",
    "track/sync","track/neutral","track/reset","track/frame",
    "body/torso","body/arms","body/fingers","body/overlay","body/program"];
const REST:[f32;12]=[0.5,0.5,0.5,0.5,0.5,0.47,0.5,0.,0.,0.,0.,0.55];

#[derive(Default)]
pub(super) struct Voice{
    pcm:Vec<f32>,
    embedded_mix:bool,unity:bool,
    // Open, round, stretch and music attenuation at 100 Hz.
    shape:Vec<[f32;4]>,
}

impl Voice{
    pub fn from_score(score:&Value)->Result<Self,String>{
        let Some(data)=score["avatar"].get("pcm24")else{return Ok(Self::default());};
        let raw=STANDARD.decode(data.as_str().ok_or("expected base64 mono PCM")?).map_err(|_|"invalid avatar PCM")?;
        if raw.is_empty()||raw.len()%2!=0||raw.len()>4_800_000{return Err("expected up to 100 s mono 24 kHz PCM16LE".into());}
        let pcm:Vec<f32>=raw.chunks_exact(2).map(|p|i16::from_le_bytes([p[0],p[1]]) as f32/32768.).collect();
        let mut shape=vec![];
        let (mut env,mut duck,mut low,mut mid,mut round,mut wide)=(0f32,0f32,0f32,0f32,0f32,0f32);
        for block in pcm.chunks(240){
            let mut bands=[0.;4];
            for &x in block{
                low+=0.183*(x-low);
                mid+=0.503*(x-mid);
                for (i,s) in [x,low,mid-low,x-mid].into_iter().enumerate(){bands[i]+=s*s;}
            }
            let rms=(bands[0]/block.len() as f32).sqrt();
            let open=((rms-0.011)*4.7).clamp(0.,1.).sqrt();
            let energy=bands[1]+bands[2]+bands[3]+0.0001;
            let hiss=(bands[3]/energy*2.7).clamp(0.,1.);
            let aa=open*(1.-0.73*hiss);
            env+=(aa-env)*if aa>env{0.70}else{0.32};
            round+=(((bands[1]/energy-0.71)*3.9).clamp(0.,1.)*open-round)*0.4;
            wide+=(((bands[2]/energy*3.4).min(1.)+hiss*0.52)*open-wide)*0.42;
            duck+=(open-duck)*if open>duck{0.74}else{0.044};
            shape.push([env,round,wide.min(1.),duck]);
        }
        Ok(Self{pcm,shape,unity:score["avatar"]["capture"].is_object(),embedded_mix:score["review"]["mode"]=="speech"})
    }
    pub fn at(&self,i:usize)->f32{
        let a=self.pcm.get(i/2).copied().unwrap_or(0.);
        if i%2==0{a}else{(a+self.pcm.get(i/2+1).copied().unwrap_or(0.))*0.5}
    }
    pub fn mouth(&self,i:usize)->[f32;4]{
        let k=i/480;
        let a=self.shape.get(k).copied().unwrap_or_default();
        let b=self.shape.get(k+1).copied().unwrap_or_default();
        let t=(i%480) as f32/480.;
        std::array::from_fn(|j|a[j]+(b[j]-a[j])*t)
    }
    pub fn present(&self)->bool{!self.pcm.is_empty()}
    pub fn mix(&self,bed:[f32;2],i:usize)->[f32;2]{
        if self.embedded_mix||!self.present(){return bed;}
        let v=self.at(i)*if self.unity{1.}else{1.12};
        let gain=1.-0.77*self.mouth(i+960)[3];
        bed.map(|a|a*gain+v)
    }
}
pub fn active(score:&Value)->bool{score["avatar"].is_object()}
pub fn validate(score:&Value)->Result<(),String>{
    let Some(a)=score.get("avatar")else{return Ok(());};
    motion::validate(a)?;
    upper::validate(a)?;
    let rows=a["events"].as_array().filter(|v|v.len()<=8192).ok_or("expected avatar events")?;
    let mut last=0;
    for row in rows{
        last=row[0].as_u64().filter(|v|*v>=last&&*v<=u32::MAX as u64).ok_or("invalid pose clock")?;
        if !row[1].as_u64().is_some_and(|k|k!=31&&k<KEYS.len() as u64)
            ||!row[2].as_f64().is_some_and(|v|(0.0..=1.0).contains(&v)){return Err("invalid pose control".into());}
    }
    Ok(())
}
pub fn write(s:&Studio,next:&mut Value,k:usize,param:Option<f64>)->Result<(),String>{
    let value=if k>=upper::KEY{
        if next["avatar"]["capture"]["body"].is_null(){return Err("no upper-body take".into());}
        match param{None=>if pose(s).switches[k-upper::KEY]{0.}else{1.},
            Some(v) if v==0.||v==1.=>v,_=>return Err("expected 0 or 1".into())}
    }else if k<AXES.len()||(motion::FIRST..motion::CENTER).contains(&k){param.filter(|v|(0.0..=1.0).contains(v)).ok_or("avatar value outside 0..1")?}else{1.};
    if !active(next){next["avatar"]=json!({"events":[]});}
    if k==motion::CENTER&&next["avatar"]["capture"].is_null(){return Err("no recorded camera".into());}
    let list=next["avatar"]["events"].as_array_mut().ok_or("missing avatar lane")?;
    let time=s.sample() as u64;
    let pos=list.partition_point(|r|r[0].as_u64().unwrap()<=time);
    if list.len()>=8192{return Err("avatar event limit".into());}
    list.insert(pos,json!([time,k,value]));
    Ok(())
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Pose{
    pub time:f32,pub yaw:f32,pub pitch:f32,pub roll:f32,pub look:[f32;2],
    pub smile:f32,pub brow:f32,pub blink:[f32;2],pub lips:[f32;3],
    pub body:Option<upper::Body>,pub switches:[bool;5],
    pub actor:usize,pub dials:[f32;7],pub capture:Option<(usize,bool)>,pub calibrated:bool,
    pub follow:[f32;2],pub accent:[f32;3],pub offset:[f32;3],
    pub cam:usize,pub hand:usize,pub lift:f32,pub age:f32,pub breath:f32,
}
fn ease(u:f32)->f32{let x=u.clamp(0.,1.);x*x*(3.-2.*x)}
fn evaluate(score:&Value,sample:u32,voice:&Voice,drag:Option<(Action,f64)>)->([f32;12],Pose){
    let mut goal=REST;
    let mut dials=motion::DEFAULTS;
    let mut actor=usize::from(score["avatar"]["model"]=="rook");
    let mut neutral=None;
    let mut switches=upper::DEFAULTS;
    let mut from=[1.0;3];
    let mut changed=[0u32;3];
    let mut start=REST;
    let mut stamp=[0;12];
    let (mut cam,mut hand,mut since)=(if score["avatar"]["capture"]["body"].is_object(){3}else{0},0usize,0u32);
    let at=|i:usize,a:f32,b:f32,dt:u32|{
        let duration=match i{3|4=>3600.,7..=10=>2200.,_=>8900.};
        a+(b-a)*ease(dt as f32/duration)
    };
    for e in model::list(&score["avatar"]["events"]){
        let t=e[0].as_u64().unwrap() as u32;
        if t>sample{break;}
        let k=e[1].as_u64().unwrap() as usize;
        if k<12{
            start[k]=at(k,start[k],goal[k],t-stamp[k]);
            goal[k]=e[2].as_f64().unwrap() as f32;stamp[k]=t;
        }else if k<16{cam=k-12;}else if k<20{hand=k-16;since=t;}
        else if k<22{actor=k-20;}
        else if k<motion::CENTER{dials[k-motion::FIRST]=e[2].as_f64().unwrap() as f32;}
        else if k==motion::CENTER{neutral=Some(t);}
        else if k==motion::RESET{dials=motion::DEFAULTS;neutral=None;}
        else if k>=upper::KEY{
            let i=k-upper::KEY;
            if i<3{
                from[i]+=(switches[i] as u8 as f32-from[i])*ease((t-changed[i]) as f32/9600.);
                changed[i]=t;
            }
            switches[i]=e[2].as_f64().unwrap()>=0.5;
        }
    }
    let mut values:[f32;12]=std::array::from_fn(|i|at(i,start[i],goal[i],sample-stamp[i]));
    if let Some((Action::Deck(Op::Avatar(k)),x))=drag.filter(|(a,_)|matches!(a,Action::Deck(Op::Avatar(0..=11)))){
        values[k]=x as f32;goal[k]=x as f32;
    }
    if let Some((Action::Deck(Op::Avatar(k @ 22..=28)),x))=drag{dials[k-motion::FIRST]=x as f32;}
    let t=sample as f32/48000.;
    let [y,p,r,gx,gy,smile,brow,left,right,jaw,round,idle]=values;
    let age=(sample-since) as f32/48000.;
    let lift=if hand==0{0.}else{ease(age*4.4)*(1.-ease((age-if hand==1{1.15}else{1.48})*3.6))};
    let mouth=voice.mouth(sample as usize);
    let blink=(1.-((t+1.05).rem_euclid(2.84)-1.44).abs()/0.095).max(0.);
    let lips=[jaw.max(mouth[0]),round.max(mouth[1]),mouth[2]];
    let mix=std::array::from_fn(|i|from[i]+(switches[i] as u8 as f32-from[i])*ease((sample-changed[i]) as f32/9600.));
    let body=upper::sample(&score["avatar"]["capture"],sample,dials,mix);
    let mut pose=Pose{time:t,body,switches,actor,dials,capture:None,calibrated:neutral.is_some(),follow:[0.;2],offset:[0.;3],accent:[0.;3],yaw:(y-0.5)*1.44+idle*0.086*(t*2.34).sin(),
        pitch:(p-0.5)*0.89+idle*(0.049*(t*4.4).cos()+0.065*lips[0]),
        roll:(r-0.5)*0.75+idle*0.073*(t*2.76).sin(),
        look:[gx*2.-1.,gy*2.-1.],smile,brow,blink:[left.max(blink),right.max(blink)],lips,cam,hand,lift,age,
        breath:idle*(t*3.35).sin()};
    motion::apply(&mut pose,&score["avatar"],sample,values,neutral,mouth,voice.present());
    (goal,pose)
}
pub fn pose(s:&Studio)->Pose{evaluate(&s.score,s.sample() as u32,&s.mix.voice,s.drag).1}
pub fn value(s:&Studio,k:usize)->f32{
    let (v,p)=evaluate(&s.score,s.sample() as u32,&s.mix.voice,s.drag);
    if k<12{v[k]}else if k<16{(p.cam==k-12) as u8 as f32}else if k<20{(p.hand==k-16) as u8 as f32}
    else if k<22{(p.actor==k-20) as u8 as f32}else if k<29{p.dials[k-22]}
    else if k>=upper::KEY{p.switches[k-upper::KEY] as u8 as f32}
    else{(k==29&&p.calibrated) as u8 as f32}
}
pub fn state(s:&Studio)->Value{
    let p=pose(s);
    json!({"revision":s.revision,"frame":s.frame,"sample":s.sample(),"camera":CAMS[p.cam],
        "gesture":HANDS[p.hand],"lift":p.lift,"gaze":p.look,"blink":p.blink,"brow":p.brow,"smile":p.smile,
        "anglesRad":[p.yaw,p.pitch,p.roll],"mouth":{"jaw":p.lips[0],"round":p.lips[1],"wide":p.lips[2]},
        "voice":s.mix.voice.present(),"events":model::list(&s.score["avatar"]["events"]),
        "axes":AXES,"feed":"desk/avatar","call":"desk/call","source":if p.capture.is_some(){"recorded"}else{"simulated"},
        "body":upper::state(&p),"actor":ACTORS[p.actor],"offset":p.offset,"browBias":p.accent[0],"smirk":p.accent[1],"squint":p.accent[2],
        "tracking":{"frame":p.capture.map(|z|z.0),"lock":p.capture.map(|z|z.1),"names":DIALS,"values":p.dials,
            "calibrated":p.calibrated,"schema":motion::FIELDS,"follow":p.follow,
            "rawFrame":s.sample()/1600,
            "observed":s.score["avatar"]["capture"]["values"][s.sample()/1600],
            "corrected":s.score["avatar"]["capture"]["overrides"][(s.sample()/1600).to_string()],
            "feed":"desk/avatar/tracking","clean":"desk/avatar/scene","pair":"desk/avatar/pair"}})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn speech_controls_only_the_mouth_and_pose_is_seekable(){
        let mut bytes=vec![0;4800];
        for i in 0..2400{bytes.extend(((12500.*(i as f32*0.113).sin()) as i16).to_le_bytes());}
        let data=STANDARD.encode(&bytes);
        let s=json!({"avatar":{"pcm24":data,"events":[[1200,3,0.2],[1600,14,1.],[4800,17,1.]]}});
        validate(&s).unwrap();
        let voice=Voice::from_score(&s).unwrap();
        let sample=|i|evaluate(&s,i,&voice,None).1;
        assert_eq!(sample(0).lips,[0.;3]);
        assert_eq!(sample(1599).cam,0);
        let p=sample(8200);
        assert!(p.lips[0]>0.3&&p.lift>0.&&p.cam==2&&p.look[0]<0.);
        assert_eq!(sample(20000).lips,[0.;3]);
        assert_eq!(p,sample(8200));
        assert!(validate(&json!({"avatar":{"events":[[2,4,0.4],[1,1,1.]]}})).is_err());
    }
}
