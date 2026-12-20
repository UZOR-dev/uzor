//! Upper-body observations follow the face camera clock. Keep detector
//! locks separate from held targets and the animator's enable switches.
use super::*;

pub const KEY:usize=32;
pub const DEFAULTS:[bool;5]=[true,true,true,false,false];
const WIDTH:usize=289;

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Body{
    pub raw:[f32;WIDTH],
    pub mix:[f32;3],
    pub contact:[[f32;3];2],
}
impl Body{
    pub fn point(&self,i:usize)->[f32;3]{[self.raw[i],self.raw[i+1],self.raw[i+2]]}
    pub fn shoulder(&self,side:usize)->[f32;3]{self.point(1+side*3)}
    pub fn arm(&self,side:usize)->usize{7+side*69}
    pub(super) fn state(&self)->Value{
        let side=|k:usize|{
            let i=self.arm(k);
            let measured=(self.raw[i+7]>0.5).then(||(0..21)
                .map(|j|self.point(163+k*63+j*3)).collect::<Vec<_>>());
            json!({"shoulder":self.shoulder(k),"elbow":self.point(i),"wrist":self.point(i+3),
                "wristWeight":self.raw[i+6],"fingerLock":self.raw[i+7]>0.5,
                "fingerWeight":self.raw[i+8],"nearMouth":self.contact[k][2],"measuredHand":measured,"measuredShoulder":self.point(145+k*3),
                "measuredElbow":self.point(151+k*3),"measuredWrist":self.point(157+k*3)})
        };
        json!({"shoulders":self.raw[0]>0.5,"mix":self.mix,"screenLeft":side(0),"screenRight":side(1)})
    }
}
fn decode(row:&Value)->Option<[f32;WIDTH]>{
    let s=row.as_str()?;
    if s.len()!=(WIDTH*2).div_ceil(3)*4{return None;}
    let mut bytes=[0u8;WIDTH*2+2];
    let len=STANDARD.decode_slice(s,&mut bytes).ok()?;
    if len!=WIDTH*2{return None;}
    let data=std::array::from_fn(|i|i16::from_le_bytes([bytes[i*2],bytes[i*2+1]]) as f32/10000.);
    if [0,14,83].iter().any(|&i|data[i]!=0.&&data[i]!=1.)||
        [13,15,82,84].iter().any(|&i|!(0.0..=1.0).contains(&data[i])){return None;}
    Some(data)
}
pub fn validate(a:&Value)->Result<(),String>{
    let c=&a["capture"];
    if let Some(b)=c.get("body"){
        let rows=model::list(&b["rows"]);
        if b["schema"]!="studio.upper.v1"||rows.is_empty()||rows.len()!=model::list(&c["values"]).len()
            ||rows.iter().any(|r|decode(r).is_none()){
            return Err("invalid upper-body camera rows".into());
        }
    }
    Ok(())
}
// Preserve a hand crossing the lips despite different head sizes and
// shoulder widths. Proximity is measured in the original camera plane.
// It constrains screen placement only, without claiming physical contact.
fn near_mouth(c:&Value,i:usize,raw:&[f32;WIDTH],side:usize)->Option<[f32;3]>{
    if raw[14+side*69]<0.5||c["values"][i][0].as_f64()?<0.5{return None;}
    let contour=c["lines"][8].as_array()?;
    let mesh=c["mesh"][i].as_array()?;
    let mut center=[0.;2];
    let n=contour.len().checked_sub(1)?;
    if n<3{return None;}
    for key in &contour[..n]{
        let at=usize::try_from(key.as_u64()?).ok()?.checked_mul(2)?;
        for j in 0..2{
            center[j]+=mesh.get(at+j)?.as_f64()? as f32/(1023.*n as f32);
        }
    }
    let base=163+side*63;
    let dist=|k:usize| (raw[base+k*3]-center[0]).hypot(raw[base+k*3+1]-center[1]);
    let palm=[5,9,13,17].iter().map(|&k|{
        let a=base+3*k;
        ((raw[a]-raw[base]).powi(2)+(raw[a+1]-raw[base+1]).powi(2)+raw[a+2].powi(2)).sqrt()
    }).sum::<f32>()*0.25;
    if palm<0.018{return None;}
    let proximity=(1..21).map(dist).fold(1.0_f32,f32::min)/palm;
    let strength=ease((0.76-proximity)/0.49);
    let scale=(0.344/palm).clamp(1.25,4.0);
    Some([((raw[base]-center[0])*scale).clamp(-0.75,0.75),
          ((center[1]-raw[base+1])*scale).clamp(-0.75,0.75),strength])
}
pub fn sample(c:&Value,at:u32,dial:[f32;7],mix:[f32;3])->Option<Body>{
    let rows=model::list(&c["body"]["rows"]);
    if rows.is_empty(){return None;}
    let t=(at as f32/1600.+(dial[6]-0.5)*12.).clamp(0.,(rows.len()-1) as f32);
    let i=t as usize;
    let mut raw=decode(&rows[i])?;
    if t.fract()>0.{
        let next=decode(&rows[i+1])?;
        for j in 0..145{
            if !matches!(j,0|14|83){raw[j]+=(next[j]-raw[j])*t.fract();}
        }
    }
    let contact=std::array::from_fn(|k|near_mouth(c,i,&raw,k).unwrap_or_default());
    Some(Body{raw,mix,contact})
}
pub fn state(p:&Pose)->Value{
    json!({"feed":"desk/avatar/performance","enabled":p.switches,
        "controls":&KEYS[KEY..],"tracking":p.body.as_ref().map(Body::state)})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn only_a_measured_hand_near_the_lips_can_anchor(){
        let c=json!({"values":[[1]],"mesh":[[512,512,512,512,512,512]],
            "lines":[[],[],[],[],[],[],[],[],[0,1,2,0]]});
        let mut r=[0.;WIDTH];
        assert!(near_mouth(&c,0,&r,0).is_none());
        r[14]=1.;
        r[163]=0.60;r[164]=0.62;
        for i in [5,9,13,17]{r[163+i*3]=0.50;r[164+i*3]=0.50;}
        let [x,y,a]=near_mouth(&c,0,&r,0).unwrap();
        assert!(x>0.&&y<0.&&a>0.98);
        assert!(near_mouth(&c,0,&r,1).is_none());
    }
    #[test]
    fn shoulder_and_hand_share_the_camera_clock_in_both_directions(){
        let mut row=[0i16;WIDTH];row[0]=10000;row[1]=2700;
        let encode=|v:&[i16]| STANDARD.encode(v.iter().flat_map(|x|x.to_le_bytes()).collect::<Vec<_>>());
        let first=encode(&row);
        row[1]=4300;row[14]=10000;row[16]=3100;
        let mut score=json!({"avatar":{"capture":{"rate":48000,"hop":1600,"channels":motion::FIELDS,
            "values":vec![vec![0.;19];2],"body":{"schema":"studio.upper.v1","rows":[first,encode(&row)]}},
            "events":[[0,33,0.],[1600,33,1.]]}});
        super::super::validate(&score).unwrap();
        let voice=Voice::default();
        let read=|at|evaluate(&score,at,&voice,None).1;
        let p=read(800);
        assert!((p.body.unwrap().raw[1]-0.35).abs()<0.0001);
        assert_eq!(p.body.unwrap().raw[14],0.);
        assert!(!p.switches[1]);
        assert!(read(1600).switches[1]);
        assert_eq!(read(1600).body.unwrap().raw[14],1.);
        assert_eq!(p,read(800));
        score["avatar"]["capture"]["body"]["rows"][1]=json!("bad");
        assert!(super::super::validate(&score).is_err());
    }
}
