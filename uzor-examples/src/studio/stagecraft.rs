//! Shot parameters and indexed flipbooks shared by the native and WebAssembly hosts.
use super::{Studio,Action,Op,Value,json,model};
use base64::{Engine as _,engine::general_purpose::STANDARD};

pub(super) const NAMES:[&str;8]=["zoom","truck","crane","gravity","bounce","finish","rate","offset"];
pub(super) const DEFAULTS:[f64;8]=[0.,0.5,0.5,0.46,0.55,0.75,0.5,0.];

pub(super) struct Strip{
    pub frames:Vec<Vec<u8>>,pub size:u32,pub name:String,
}
impl Strip{
    pub fn load(score:&Value)->Result<Option<Self>,String>{
        let Some(v)=score.get("flipbook")else{return Ok(None)};
        let side=v["side"].as_u64().filter(|x|(32..=512).contains(x)).ok_or("invalid flipbook side")?;
        let count=v["frames"].as_u64().filter(|x|(1..=240).contains(x)).ok_or("invalid flipbook length")?;
        let size=(side*side) as usize;
        let expected=(size+1024)*count as usize;
        if expected>6*1024*1024{return Err("oversized flipbook".into());}
        let bytes=STANDARD.decode(v["pal8"].as_str().ok_or("missing flipbook data")?).map_err(super::err)?;
        if bytes.len()!=expected{return Err("truncated flipbook".into());}
        let frames=bytes.chunks_exact(size+1024).map(|p|{
            let (idx,pal)=p.split_at(size);
            let mut out=Vec::with_capacity(size*4);
            for &k in idx{
                let i=k as usize*4;
                out.extend_from_slice(&[pal[i+2],pal[i+1],pal[i],pal[i+3]]);
            }
            out
        }).collect();
        Ok(Some(Self{frames,size:side as u32,name:v["id"].as_str().unwrap_or("strip").chars().take(64).collect()}))
    }
}

fn read(v:&Value)->Result<[f64;8],String>{
    let set=serde_json::from_value::<[f64;8]>(v.clone()).map_err(|_|"expected eight scene controls")?;
    if !set.iter().all(|n|(0.0..=1.0).contains(n)){return Err("invalid scene value".into());}
    Ok(set)
}
pub(super) fn validate(score:&Value)->Result<(),String>{
    if let Some(v)=score.get("overlay"){valid_overlay(v)?;}
    if let Some(fields)=score.get("sceneRig"){
        if !fields.is_object(){return Err("expected scene rig".into());}
        if let Some(base)=fields.get("base"){read(base)?;}
        if let Some(keys)=fields.get("keys"){
            let list=keys.as_array().filter(|l|l.len()<=1024).ok_or("invalid keyframe list")?;
            let mut prev=None;
            for k in list{
                let at=k["frame"].as_u64().filter(|x|*x<=u32::MAX as u64&&prev.is_none_or(|p|p<*x)).ok_or("unsorted keyframe")?;
                prev=Some(at);
                read(&k["values"])?;
            }
        }
    }
    Ok(())
}
fn keys(s:&Studio)->&[Value]{model::list(&s.score["sceneRig"]["keys"])}
fn index(s:&Studio)->usize{keys(s).partition_point(|k|k["frame"].as_u64().unwrap()<s.frame as u64)}
pub(super) fn marked(s:&Studio)->bool{
    keys(s).get(index(s)).is_some_and(|k|k["frame"]==s.frame)
}

pub(super) fn params(s:&Studio)->[f64;8]{
    let base=&s.score["sceneRig"]["base"];
    let rows=keys(s);
    let at=index(s);
    let mut p=if rows.is_empty(){read(base).unwrap_or(DEFAULTS)}
        else if at==0{read(&rows[0]["values"]).unwrap()}
        else if at==rows.len(){read(&rows[at-1]["values"]).unwrap()}
        else{
            let (a,b)=(&rows[at-1],&rows[at]);
            let (start,end)=(a["frame"].as_f64().unwrap(),b["frame"].as_f64().unwrap());
            let t=(s.frame as f64-start)/(end-start);
            let t=t*t*(3.-2.*t);
            let (x,y)=(read(&a["values"]).unwrap(),read(&b["values"]).unwrap());
            std::array::from_fn(|i|x[i]+(y[i]-x[i])*t)
        };
    if let Some((Action::Deck(Op::Scene(i)),v))=s.drag{p[i]=v;}
    p
}

pub(super) fn write(s:&Studio,score:&mut Value,change:Option<(usize,f64)>)->Result<(),String>{
    let mut p=params(s);
    let mut rows=keys(s).to_vec();
    let at=index(s);
    if let Some((k,x))=change{
        if !(0.0..=1.0).contains(&x){return Err("expected a scene value 0..1".into());}
        p[k]=x;
        if rows.is_empty(){score["sceneRig"]["base"]=json!(p);return Ok(());}
    }
    if marked(s){rows.remove(at);}
    if change.is_some()||!marked(s){rows.insert(at,json!({"frame":s.frame,"values":p}));}
    if rows.is_empty(){score["sceneRig"]["base"]=json!(p);}
    score["sceneRig"]["keys"]=json!(rows);
    Ok(())
}

pub(super) fn venue(s:&Studio)->usize{
    let id=s.score["composer"]["song"].as_str().unwrap_or("");
    if super::ride::active(&s.score){return 56;}
    if id=="delivery"||id.starts_with('S'){return 54;}
    ["blue","dust","spring","cinder","nod","glass"].iter().position(|&n|n==id).unwrap_or(3)+47
}
pub(super) fn report(s:&Studio)->Value{
    let p=params(s);
    let params=NAMES.iter().enumerate().map(|(i,k)|(k.to_string(),json!(p[i]))).collect::<serde_json::Map<_,_>>();
    json!({"revision":s.revision,"frame":s.frame,"sample":s.sample(),"params":params,"marked":marked(s),
        "keys":keys(s),"overlay":s.score["overlay"],"projection":animate(s),"source":s.deck.name(venue(s)),"renderer":s.backend.borrow().clone(),
        "flipbook":s.strip.as_ref().map(|v|json!({"frames":v.frames.len(),"side":v.size,"id":v.name})),
        "mechanism":matches!(venue(s),50|54|56).then(||super::instruments::mechanism(s))})
}

impl Studio{
    // The local dev server has a bounded request body. Keep at most one
    // pending PAL8 stream, outside history, until an atomic bind. A stale
    // revision or another uploader cannot append to the current stream.
    pub(super) fn receive_strip(&mut self, v:&Value)->Result<Value,String>{
        let id=v["transfer"].as_str().filter(|s|!s.is_empty()&&s.len()<=64)
            .ok_or("expected transfer id")?;
        let offset=v["offset"].as_u64().ok_or("expected byte offset")?;
        let data=v["data"].as_str().filter(|s|s.is_ascii()&&!s.is_empty()&&s.len()<=786432)
            .ok_or("expected a bounded base64 chunk")?;
        if offset==0{self.upload=Some((self.revision,id.to_owned(),String::new()));}
        let (rev,active,bytes)=self.upload.as_mut().ok_or("start at offset zero")?;
        if *rev!=self.revision||active.as_str()!=id||bytes.len() as u64!=offset{
            return Err("interrupted or stale transfer".into());
        }
        if bytes.len()+data.len()>8*1024*1024{return Err("oversized flipbook stream".into());}
        bytes.push_str(data);
        Ok(json!({"transfer":id,"offset":bytes.len(),"revision":self.revision}))
    }

    pub(super) fn bind_strip(&mut self,value:&Value)->Result<Value,String>{
        let mut patch=value.clone();
        let pending=patch["media"].get("transfer").is_some();
        if pending{
            let (rev,id,bytes)=self.upload.as_ref().ok_or("missing transfer")?;
            if *rev!=self.revision||patch["media"]["transfer"].as_str()!=Some(id.as_str()){
                return Err("transfer does not match the current revision".into());
            }
            patch["media"].as_object_mut().unwrap().remove("transfer");
            patch["media"]["pal8"]=json!(bytes);
        }
        let result=self.edit_action(Action::Deck(Op::Sticker),None,None,None,Some(&patch))?;
        self.upload=None;
        Ok(result)
    }
}

pub(super) fn placement(score:&Value)->[f64;3]{
    serde_json::from_value(score["overlay"]["position"].clone()).unwrap_or([0.71,0.5,0.65])
}
fn valid_overlay(v:&Value)->Result<(),String>{
    let obj=v.as_object().ok_or("expected overlay fields")?;
    for (field,val) in obj{
        match field.as_str(){
            "position"=>{let [x,y,size]=model::position(val)?;
                if !(0.0..=1.0).contains(&x)||!(0.0..=1.0).contains(&y)||size>2.{return Err("overlay outside frame".into());}}
            "range"=>{let [a,b]=serde_json::from_value::<[u32;2]>(val.clone()).map_err(|_|"expected [first,end)")?;
                if b<=a{return Err("empty overlay range".into());}}
            "period"=>{val.as_f64().filter(|x|(0.25..=256.).contains(x)).ok_or("expected loop length in beats")?;}
            "hidden"|"punch"=>{val.as_bool().ok_or("expected a switch")?;}
            _=>return Err(format!("unknown overlay field {field}")),
        }
    }
    Ok(())
}
pub(super) fn update(score:&mut Value,v:&Value)->Result<(),String>{
    for (k,x) in v.as_object().ok_or("expected an overlay object")?{
        if k=="media"{score["flipbook"]=x.clone();}
        else{score["overlay"][k]=x.clone();}
    }
    if score.get("flipbook").is_none(){return Err("bind flipbook media first".into());}
    if let Some(fields)=score.get("overlay"){valid_overlay(fields)?;}
    Ok(())
}

pub(super) fn animate(s:&Studio)->Option<(usize,[f64;3])>{
    let frames=s.strip.as_ref()?.frames.len();
    let v=&s.score["overlay"];
    let start=v["range"][0].as_u64().unwrap_or(0) as u32;
    if v["hidden"]==true || s.frame<start||s.frame>=v["range"][1].as_u64().unwrap_or(s.time.frames as u64) as u32{return None;}
    let beat=s.time.beat(s.frame)-s.time.beat(start);
    let mut pos=s.decal.unwrap_or_else(||placement(&s.score));
    let rig=params(s);
    let mut clock=beat;
    if v["punch"]==true{
        if (10.25..11.5).contains(&beat){clock=10.25;}
        if (11.5..12.).contains(&beat){pos[2]*=1.3;}
        if (18.75..19.).contains(&beat){pos[2]*=1.25;}
    }
    let cycle=v["period"].as_f64().unwrap_or(4.);
    let at=(clock*2f64.powf(rig[6]*4.-2.)/cycle+rig[7]).rem_euclid(1.);
    Some((((at*frames as f64) as usize).min(frames-1),pos))
}
pub(super) fn overlay(d:&mut super::deck::Canvas<'_>,s:&Studio){
    let Some((frame,[x,y,size]))=animate(s)else{return};
    let strip=s.strip.as_ref().unwrap();
    let w=810.*size;
    let (left,top)=(x*1440.-w/2.,y*810.-w/2.);
    // The edit enlarges the source inside the aperture. The crop and hit
    // target move with the base layer when the operator drags it.
    let aperture=810.*placement(&s.score)[2];
    let x0=(x*1440.-aperture/2.).max(0.);
    let y0=(y*810.-aperture/2.).max(0.);
    let x1=(x*1440.+aperture/2.).min(1440.);
    let y1=(y*810.+aperture/2.).min(810.);
    d.c.save();
    d.c.begin_path();d.c.rect(x0,y0,x1-x0,y1-y0);d.c.clip();
    if let Some(painter)=d.c.image_painter(){
        painter.draw_image_rgba(&strip.frames[frame],strip.size,strip.size,left,top,w,w);
    }
    d.c.restore();
    // Hit only the visible extent. The drag keeps its original anchor.
    let hot=d.hit(Action::Deck(Op::Sticker),x0,y0,x1-x0,y1-y0);
    if hot||s.decal.is_some(){
        for x in [x0,x1-9.]{
            for y in [y0,y1-9.]{d.rect("#bbff43",x,y,9.,9.,1.);}
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn lens_keys_interpolate_by_frame_and_survive_reverse_seek(){
        let mut s=Studio::from_score(json!({"version":1,"bars":6,"bpm":144,"fps":30,"performance":{}}),None,None,None,true).unwrap();
        let send=|s:&mut Studio,k:&str,x:Value|{
            let v=json!({"revision":s.revision,"id":format!("studio/scene/{k}"),"feed":"desk/camera","value":x});
            s.command(&v)
        };
        send(&mut s,"mark",Value::Null).unwrap();
        s.seek(80).unwrap();
        send(&mut s,"zoom",json!(0.8)).unwrap();
        assert_eq!(keys(&s).len(),2);
        s.seek(40).unwrap();
        assert_eq!(params(&s)[0],0.4);
        assert!(send(&mut s,"zoom",json!(2)).is_err());
        assert_eq!(params(&s)[0],0.4);
        s.seek(80).unwrap();
        send(&mut s,"mark",Value::Null).unwrap();
        assert_eq!(params(&s)[0],0.);
    }
}

#[cfg(all(test,not(target_arch="wasm32")))]
mod overlay_tests{
    use super::*;
    #[test]
    fn incomplete_layer_upload_does_not_change_the_render_or_revision(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        let data=STANDARD.encode(vec![0;2048]);
        let chunk=|offset:usize|json!({"revision":0,"id":"studio/overlay/chunk",
            "value":{"transfer":"demo","offset":offset,"data":&data[offset..(offset+1500).min(data.len())]}});
        let commit=json!({"revision":0,"id":"studio/overlay","value":{"media":{"side":32,"frames":1,"transfer":"demo"}}});
        assert_eq!(p.command(&chunk(0)).unwrap()["offset"],1500);
        assert!(p.command(&chunk(1499)).is_err());
        assert!(p.command(&commit).is_err());
        assert_eq!(p.revision,0);
        assert!(p.strip.is_none());
        assert_eq!(p.command(&chunk(1500)).unwrap()["offset"],data.len());
        p.command(&commit).unwrap();
        assert_eq!(p.revision,1);
        assert!(p.upload.is_none()&&p.strip.is_some());
    }
    #[test]
    fn overlay_is_sampled_from_the_score_and_edits_are_atomic(){
        let mut p=Studio::load(None,None,None,None,true).unwrap();
        let mut raw=vec![0;4096];
        raw[1024..1028].copy_from_slice(&[50,70,200,127]);
        let media=json!({"id":"plate","frames":2,"side":32,"pal8":STANDARD.encode(raw)});
        let edit=json!({"revision":0,"id":"studio/overlay","value":{"media":media,
            "position":[0.4,0.6,0.5],"range":[2,32],"period":0.5}});
        p.command(&edit).unwrap();
        assert_eq!(&p.strip.as_ref().unwrap().frames[0][..4],&[200,70,50,127]);
        assert!(p.command(&edit).is_err());
        assert_eq!(animate(&p),None);
        p.seek(2).unwrap();
        assert_eq!(animate(&p),Some((0,[0.4,0.6,0.5])));
        let rev=p.revision;
        assert!(p.command(&json!({"revision":rev,"id":"studio/overlay","value":{"range":[5,4]}})).is_err());
        assert_eq!(p.revision,rev);
        assert_eq!(animate(&p),Some((0,[0.4,0.6,0.5])));
        p.seek(32).unwrap();
        assert_eq!(animate(&p),None);
    }
}
