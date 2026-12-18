//! Frame-aligned observations in head space. A recorded virtual camera
//! never runs inference on playback. Scrubbing and export are pure reads.
use super::*;

pub const DIALS:[&str;7]=["HEAD","FACE","EYES","LIPS","VOICE","DAMP","SYNC"];
pub const ACTORS:[&str;2]=["echo","rook"];
pub const FIELDS:[&str;19]=["lock","yaw","pitch","roll","lookX","lookY","smile","brow",
    "blinkL","blinkR","jaw","round","wide","browBias","smirk","squint","pan","rise","lean"];
pub const FIRST:usize=22;
pub const CENTER:usize=29;
pub const RESET:usize=30;
pub const DEFAULTS:[f32;7]=[1.,1.,0.9,1.,0.46,0.18,0.5];

fn valid_row(row:&Value)->bool{
    model::list(row).len()==FIELDS.len()&&model::list(row).iter().enumerate().all(|(i,x)|
        x.as_f64().is_some_and(|a|match i{
            0=>a==0.||a==1.,
            6..=12=>(0.0..=1.0).contains(&a),
            _=>(-1.0..=1.0).contains(&a),
        }))
}
pub fn correct(score:&mut Value,frame:usize,row:&Value)->Result<(),String>{
    let c=score.get_mut("avatar").and_then(|a|a.get_mut("capture")).ok_or("no recorded camera")?;
    if frame>=model::list(&c["values"]).len(){return Err("outside recorded camera clip".into());}
    if row.is_null(){
        if let Some(set)=c["overrides"].as_object_mut(){set.remove(&frame.to_string());}
    }else{
        if !valid_row(row){return Err("invalid camera observation".into());}
        c["overrides"][frame.to_string()]=row.clone();
    }
    Ok(())
}
pub fn validate(a:&Value)->Result<(),String>{
    if a.get("model").is_some_and(|s|!ACTORS.iter().any(|k|s==*k)){return Err("unknown actor".into());}
    let Some(c)=a.get("capture") else{return Ok(());};
    let rows=model::list(&c["values"]);
    if c["rate"]!=48000||c["hop"]!=1600||c["channels"]!=json!(FIELDS)||rows.is_empty()||rows.len()>900{
        return Err("invalid camera clock or observation schema".into());
    }
    if !rows.iter().all(valid_row){return Err("invalid recorded camera sample".into());}
    if let Some(set)=c.get("overrides"){
        for (frame,row) in set.as_object().ok_or("expected frame corrections")?{
            if !valid_row(row)||!frame.parse::<usize>().is_ok_and(|i|i<rows.len()&&frame==&i.to_string()){
                return Err("invalid frame correction".into());
            }
        }
    }
    let wire=model::list(&c["mesh"]);
    if !wire.is_empty()&&(wire.len()!=rows.len()||wire.iter().any(|r|model::list(r).len()>512)){
        return Err("invalid face preview".into());
    }
    if model::list(&c["lines"]).len()>32||model::list(&c["lines"]).iter().any(|l|model::list(l).len()>128){
        return Err("invalid face contours".into());
    }
    Ok(())
}

pub fn sample(c:&Value,at:u32,dial:[f32;7])->(usize,[f32;19]){
    let list=model::list(&c["values"]);
    if list.is_empty(){return (0,[0.;19]);}
    let at_index=|i:usize|c["overrides"].as_object()
        .and_then(|set|set.get(&i.to_string())).unwrap_or(&list[i]);
    let frame=(at as f32/1600.+(dial[6]-0.5)*12.).clamp(0.,(list.len()-1) as f32);
    let i=frame as usize;
    let u=frame.fract();
    let mut out=[0.;19];
    // Immutable, symmetric kernel. Filtering never adds a frame of delay.
    for (j,a) in [(i,1.-u),((i+1).min(list.len()-1),u)]{
        if a==0.{continue;}
        let d=dial[5]*0.236;
        for (k,t) in [(j,1.-3.*d),(j.saturating_sub(1),d),((j+1).min(list.len()-1),d),
            (j.saturating_sub(2),d*0.5),((j+2).min(list.len()-1),d*0.5)]{
            for (p,s) in out.iter_mut().zip(model::list(at_index(k))){
                *p+=a*t*s.as_f64().unwrap_or_default() as f32;
            }
        }
    }
    out[0]=at_index(i)[0].as_f64().unwrap_or(0.) as f32;
    (i,out)
}

pub fn apply(p:&mut Pose,a:&Value,at:u32,input:[f32;12],neutral:Option<u32>,audio:[f32;4],has_audio:bool){
    let c=&a["capture"];
    if c.is_null(){return;}
    let [head,face,eyes,lips,voice,_,_]=p.dials;
    let (frame,v)=sample(c,at,p.dials);
    let zero=neutral.map(|t|sample(c,t,p.dials).1).unwrap_or_default();
    p.capture=Some((frame,v[0]>0.5));
    let delta=|k:usize|v[k]-zero[k];
    p.yaw=((input[0]-0.5)*1.44+delta(1)*head).clamp(-0.74,0.74);
    p.pitch=((input[1]-0.5)*0.89+delta(2)*head).clamp(-0.42,0.42);
    p.roll=((input[2]-0.5)*0.75+delta(3)*head).clamp(-0.53,0.53);
    for j in 0..2{
        p.look[j]=(p.look[j]+eyes*delta(4+j)).clamp(-1.,1.);
        p.blink[j]=input[7+j].max(face*v[8+j]);
    }
    p.smile=(input[5]+face*(v[6]-REST[5])).clamp(0.,1.);
    p.brow=(input[6]+face*(v[7]-REST[6])).clamp(0.,1.);
    let blend=if has_audio{voice}else{0.};
    for j in 0..3{
        let manual=if j<2{input[9+j]}else{0.};
        let detected=v[10+j].max(0.)*lips;
        let sound=(audio[j]*if j==0{1.37}else{1.}).min(1.);
        p.lips[j]=manual.max(detected*(1.-blend)+sound*blend);
    }
    p.accent=[face*v[13],face*v[14],face*v[15]];
    p.offset=[0.58*head*delta(16).clamp(-1.,1.),0.55*head*delta(17).clamp(-1.,1.),
              0.86*head*delta(18).clamp(-1.,1.)];
    // Sample delayed velocity in world space. A fast turn leads the
    // hair and scarf, and a reversal leaves a small counter-swing.
    let prev=sample(c,at.saturating_sub(4800),p.dials).1;
    let tail=sample(c,at.saturating_sub(9600),p.dials).1;
    let sweep=|k:usize|(prev[k]-v[k])*0.81-(tail[k]-prev[k])*0.26;
    p.follow=[(sweep(1)+0.4*sweep(16)-0.47*sweep(3)).clamp(-0.2,0.2)*head,
              (sweep(2)+0.42*sweep(17)).clamp(-0.14,0.14)*head];
    p.breath*=0.15;
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn replay_has_one_clock_and_can_recenter_or_replace_the_actor(){
        let mut a=[0.;19];a[0]=1.;a[10]=0.6;
        let mut b=a;b[1]=0.55;b[5]=0.75;b[8]=1.;
        let src=json!({"avatar":{"capture":{"rate":48000,"hop":1600,"channels":FIELDS,"values":[a,b]},
            "events":[[0,27,0.],[1600,21,1.],[1800,29,1.]]}});
        super::super::validate(&src).unwrap();
        let v=Voice::default();
        let read=|n|evaluate(&src,n,&v,None).1;
        assert!(read(800).yaw>0.26&&read(800).yaw<0.29);
        assert!(read(1600).blink[0]>0.98&&read(1600).look[1]>0.6);
        assert_eq!(read(1600).actor,1);
        assert_eq!(read(1800).yaw,0.);
        assert_eq!(read(0).lips[0],0.6);
        assert_eq!(read(0).actor,0);
        let mut corrected=src.clone();
        correct(&mut corrected,1,&json!(a)).unwrap();
        assert_eq!(evaluate(&corrected,1600,&v,None).1.yaw,0.);
        correct(&mut corrected,1,&Value::Null).unwrap();
        assert_eq!(evaluate(&corrected,1600,&v,None).1,read(1600));
        assert!(correct(&mut corrected,2,&json!(a)).is_err());
        assert!(correct(&mut corrected,1,&json!([3])).is_err());
        let mut empty=json!({});
        assert!(correct(&mut empty,0,&Value::Null).is_err());
        assert_eq!(empty,json!({}));
        let mut bad=src.clone();bad["avatar"]["capture"]["values"][1][4]=json!(2);
        assert!(super::super::validate(&bad).is_err());
    }
}
