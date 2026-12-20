//! Source-time measurements, indexed independently of the edit or avatar.
use super::{json,model,Studio,Value};
use uzor_framework::production::RATE;

fn source_at(s:&Studio,f:u32)->Option<u32>{
    let reel=s.reel.as_ref()?;
    reel.film.visible(f).into_iter().rev().find_map(|(clip,pose)|{
        (clip.source.as_deref()==Some("source")&&reel.hidden&(1<<clip.track)==0&&pose.alpha>0.).then_some(pose.source_frame)
    })
}

/// Resolve to the closest surviving instance. Never jump to an unrelated shot
/// when the original has moved, been cut out or occurs twice.
pub(super) fn locate(s:&Studio,i:usize)->Result<u32,String>{
    let r=&s.score["review"];
    let event=r["events"].get(i).ok_or("event outside review")?;
    let target=event["frame"].as_u64().and_then(|n|u32::try_from(n).ok()).ok_or("missing source frame")?;
    let pos=event["sourceSample"].as_u64().ok_or("missing event sample")?
        .saturating_sub(r["origin"].as_u64().unwrap_or(0));
    locate_source(s,target as usize,Some(pos))
}

pub(super) fn locate_source(s:&Studio,frame:usize,exact:Option<u64>)->Result<u32,String>{
    let r=&s.score["review"];
    let target=u32::try_from(frame).map_err(|_|"invalid source frame")?;
    if r["frames"].as_u64().is_some_and(|n|target as u64>=n){return Err("source frame outside review".into());}
    if s.reel.is_some() && r["sourceFrames"].as_u64().unwrap_or(0)>0{
        return (0..s.time.frames).filter(|&f|source_at(s,f)==Some(target))
            .min_by_key(|&f|f.abs_diff(s.frame)).ok_or_else(||"event outside current picture edit".into());
    }
    let lane=if model::source_only(&s.score){4}else{s.deck.channel};
    let pos=exact.unwrap_or(target as u64*s.time.hop() as u64);
    super::arrange::sample_segments(&s.score,lane,&s.time).into_iter()
        .filter_map(|[a,b,src]|{
            let offset=pos.checked_sub(src as u64)?;
            (offset<(b-a) as u64).then(||(a+offset as u32)/s.time.hop())
        }).min_by_key(|&f|f.abs_diff(s.frame)).ok_or_else(||"event outside current audio edit".into())
}

pub(super) fn events(s:&Studio,p:&Value)->Result<Value,String>{
    let r=s.score.get("review").ok_or("open an inspected source")?;
    let field=|key:&str|p.get(key).map(|v|v.as_f64().filter(|x|x.is_finite()&&*x>=0.)
        .ok_or("expected nonnegative source seconds")).transpose();
    let t=field("source_s")?;
    let radius=field("radius_s")?.unwrap_or(0.);
    let a=field("start_s")?.unwrap_or_else(||t.unwrap_or(0.)-radius);
    let b=field("end_s")?.unwrap_or_else(||t.map_or(f64::INFINITY,|v|v+radius+1./RATE as f64));
    if b<=a{return Err("use a non-empty source interval".into());}
    let offset=p.get("offset").map(|v|v.as_u64().filter(|x|*x<=65536).ok_or("invalid offset")).transpose()?.unwrap_or(0) as usize;
    let limit=p.get("limit").map(|v|v.as_u64().filter(|x|(1..=64).contains(x)).ok_or("limit must be 1..64")).transpose()?.unwrap_or(16) as usize;
    let filter=|k:&str|p.get(k).map(|v|v.as_str().ok_or("expected text filter")).transpose();
    let kind=filter("kind")?;
    let origin=filter("origin")?;
    let author=filter("author")?;
    let query=filter("q")?.unwrap_or("").to_lowercase();
    let all=model::list(&r["events"]);
    let mut total=0;
    let mut hits=vec![];
    for (i,e) in all.iter().enumerate(){
        if kind.is_some_and(|k|e["kind"]!=k)||origin.is_some_and(|k|e["origin"]!=k)
            ||author.is_some_and(|k|e["author"]!=k)
            ||e["source_s"].as_f64().unwrap_or(0.)>=b||e["end_s"].as_f64().unwrap_or(0.)<=a{continue;}
        if !query.is_empty()&&!["author","text"].iter().any(|k|e[*k].as_str().unwrap_or("").to_lowercase().contains(&query)){continue;}
        if total>=offset&&hits.len()<limit{
            let mut item=e.clone();
            if !item.is_object(){return Err("invalid review event".into());}
            item["command"]=json!({"id":format!("studio/media/event/{i}"),"feed":"desk/media","revision":s.revision});
            item["movementCommand"]=json!("studio/media/source/{frame}");
            hits.push(item);
        }
        total+=1;
    }
    let audio=if model::source_only(&s.score){4}else{s.deck.channel};
    let sample=s.sample() as u32;
    let local=if s.reel.is_some()&&r["sourceFrames"].as_u64().unwrap_or(0)>0{
        source_at(s,s.frame).map(|frame|frame as u64*s.time.hop() as u64+s.sub as u64)
    }else{
        super::arrange::sample_segments(&s.score,audio,&s.time).into_iter()
            .find(|v|v[0]<=sample&&sample<v[1]).map(|[a,_,src]|(src+sample-a) as u64)
    };
    let now=local.map(|v|(r["origin"].as_u64().unwrap_or(0).saturating_add(v)) as f64/RATE as f64);
    Ok(json!({"revision":s.revision,"timelineFrame":s.frame,"source_s":now,"index":r["eventIndex"],
        "offset":offset,"total":total,"events":hits,"indexed":r["eventIndex"].is_object()}))
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn search_then_seek_uses_source_time_and_revision(){
        let score=json!({"version":1,"bars":1,"bpm":120,"fps":30,"performance":{},
            "desk":{"channel":4},"review":{"mode":"speech","audio":true,"origin":480000,"eventIndex":{},
            "events":[{"kind":"chat","source_s":10.5,"end_s":10.7,"sourceSample":504000,
                "frame":15,"author":"A","text":"Filter THIS","origin":"reviewed"}]}});
        let mut s=Studio::from_score(score,None,None,None,true).unwrap();
        assert_eq!(events(&s,&json!({"start_s":10.7})).unwrap()["total"],0);
        let found=events(&s,&json!({"end_s":10.6,"kind":"chat","origin":"reviewed","q":"this"})).unwrap();
        assert_eq!(found["total"],1);
        let cmd=&found["events"][0]["command"];
        s.command(cmd).unwrap();
        assert_eq!(s.frame,15);
        assert!(s.command(cmd).is_err());
        assert_eq!(events(&s,&json!({})).unwrap()["source_s"],10.5);
        assert!(locate(&s,9).is_err());
        assert_eq!(events(&s,&json!({"source_s":10.5})).unwrap()["total"],1);
        assert_eq!(events(&s,&json!({"source_s":10.7})).unwrap()["total"],0);
        s.command(&json!({"id":"studio/media/source/13","revision":s.revision})).unwrap();
        assert_eq!(s.frame,13);
    }
}
