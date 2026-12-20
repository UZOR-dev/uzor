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
    let voice=filter("voice")?;
    let query=filter("q")?.unwrap_or("").to_lowercase();
    let all=model::list(&r["events"]);
    let mut total=0;
    let mut hits=vec![];
    for (i,e) in all.iter().enumerate(){
        if voice.is_some_and(|k|e["voice"]!=k)||kind.is_some_and(|k|e["kind"]!=k)||origin.is_some_and(|k|e["origin"]!=k)
            ||author.is_some_and(|k|e["author"]!=k)
            ||e["source_s"].as_f64().unwrap_or(0.)>=b||e["end_s"].as_f64().unwrap_or(0.)<=a{continue;}
        if !query.is_empty()&&!["author","text"].iter().any(|k|e[*k].as_str().unwrap_or("").to_lowercase().contains(&query)){continue;}
        if total>=offset&&hits.len()<limit{
            let mut item=e.clone();
            if !item.is_object(){return Err("invalid review event".into());}
            item["command"]=json!({"id":format!("studio/media/event/{i}"),"feed":"desk/media","revision":s.revision});
            item["movementCommand"]=json!("studio/media/source/{frame}");
            if let Some(frame)=item["responseCandidate"]["frame"].as_u64(){
                item["responseCandidate"]["command"]=json!({"id":format!("studio/media/source/{frame}"),
                    "feed":"desk/media","revision":s.revision});
            }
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

/// Join observations in source time without requiring an edit or a seek.
fn moment(s:&Studio,p:&Value,review:&Value)->Result<Value,String>{
    let t=p["source_s"].as_f64().filter(|v|v.is_finite()&&*v>=0.).ok_or("moment requires source_s")?;
    let radius=p.get("radius_s").map(|v|v.as_f64().filter(|x|(0.0..=15.0).contains(x))
        .ok_or("expected radius_s in 0..15")).transpose()?.unwrap_or(1.);
    let origin=review["origin"].as_u64().ok_or("missing source clock")?;
    let sample=(t*RATE as f64).round() as u64;
    let local=sample.checked_sub(origin).ok_or("before inspected interval")?;
    let frame=local/u64::from(s.time.hop());
    if frame>=review["frames"].as_u64().unwrap_or(0){return Err("outside inspected interval".into());}
    let mut q=json!({"start_s":(t-radius).max(0.),"end_s":t+radius+1./RATE as f64,"limit":32});
    let ev=events(s,&q)?;
    let mut result=json!({"kind":"moment","revision":s.revision,"source_s":t,"frame":frame,"sourceSample":sample,
        "radius_s":radius,"motion":review["motion"].get(frame as usize),
        "cameraCandidate":review["scene"]["cameraCandidate"],"events":ev["events"],"eventCount":ev["total"],
        "command":{"id":format!("studio/media/source/{frame}"),"feed":"desk/media","revision":s.revision}});
    result["subject"]=super::instruments::media_desk::subject::observe(s,frame as usize);
    for kind in ["turn","sound","scene"]{
        q["kind"]=json!(kind);
        let rows=observe(s,&q)?;
        result[kind]=json!({"total":rows["total"],"items":rows["items"]});
    }
    Ok(result)
}

/// Resolve machine observations on the source clock. A query never changes the cut.
pub(super) fn observe(s:&Studio,p:&Value)->Result<Value,String>{
    let review=s.score.get("review").ok_or("open an inspected source")?;
    if p["kind"]=="moment"{return moment(s,p,review);}
    let tracks=model::list(&review["acoustics"]["tracks"]);
    let mut voices=Vec::new();
    for (i,t) in tracks.iter().enumerate(){
        let mut v=t.clone();
        if !v.is_object(){return Err("invalid voice track".into());}
        v["listening"]=json!(s.score["monitorVoice"]==t["voice"]);
        v["command"]=json!({"id":format!("studio/media/listen/{i}"),"feed":"desk/media","revision":s.revision});
        if model::source_only(&s.score)&&v["delivery"]["f0HzP10P50P90"].is_array(){
            if let Some(key)=t["voice"].as_str(){
                v["settings"]=s.score["delivery"][key].clone();
                v["deliveryCommand"]=json!({"id":format!("studio/media/delivery/{i}"),"feed":"desk/media","revision":s.revision});
            }
        }
        voices.push(v);
    }
    let kind=p.get("kind").map(|v|v.as_str().ok_or("expected track name")).transpose()?.unwrap_or("turn");
    let rows=model::list(match kind{
        "turn"=>&review["acoustics"]["turns"],
        "sound"=>&review["acoustics"]["windows"],
        "scene"=>&review["scene"]["observations"],
        _=>return Err("expected turn, sound or scene".into()),
    });
    let second=|name:&str|p.get(name).map(|v|v.as_f64().filter(|x|x.is_finite()&&*x>=0.)
        .ok_or("expected nonnegative source seconds")).transpose();
    let time=second("source_s")?;
    let start=second("start_s")?.unwrap_or(time.unwrap_or(0.));
    let end=second("end_s")?.unwrap_or(time.map_or(f64::INFINITY,|t|t+1./RATE as f64));
    if end<=start{return Err("empty source interval".into());}
    let offset=p.get("offset").map(|v|v.as_u64().filter(|&n|n<=65536).ok_or("invalid offset")).transpose()?.unwrap_or(0) as usize;
    let limit=p.get("limit").map(|v|v.as_u64().filter(|n|(1..=64).contains(n)).ok_or("invalid limit")).transpose()?.unwrap_or(16) as usize;
    let voice=p.get("voice").map(|v|v.as_str().ok_or("expected voice name")).transpose()?;
    let class=p.get("class").map(|v|v.as_str().ok_or("expected class label")).transpose()?;
    let mut total=0;
    let mut items=vec![];
    for v in rows {
        if v["source_s"].as_f64().unwrap_or(0.)>=end||v["end_s"].as_f64().unwrap_or(0.)<=start{continue;}
        if voice.is_some_and(|key|v["voice"]!=key){continue;}
        if let Some(key)=class{
            if !model::list(&v["objects"]).iter().any(|o|o["class"]==key)
                &&!model::list(&v["classes"]).iter().any(|o|o["name"]==key){continue;}
        }
        if total>=offset&&items.len()<limit{
            let frame=v["frame"].as_u64().ok_or("invalid observation frame")?;
            let mut item=v.clone();
            item["command"]=json!({"id":format!("studio/media/source/{frame}"),"feed":"desk/media","revision":s.revision});
            items.push(item);
        }
        total+=1;
    }
    Ok(json!({"revision":s.revision,"kind":kind,"total":total,"offset":offset,"items":items,
        "tracks":voices,"method":review["acoustics"]["method"],"monitor":s.score["monitorVoice"],
        "cameraCandidate":review["scene"]["cameraCandidate"],"coordinates":review["scene"]["coordinateSystem"],
        "soundReferences":review["acoustics"]["references"],"index":review["eventIndex"]}))
}

/// Intersect the actual edited source spans with one time gate. Apply this
/// before mixing so moving or duplicating a clip carries its gate with it.
pub(super) fn monitor(score:&Value,spans:&mut Vec<[u32;3]>){
    let Some(key)=score["monitorVoice"].as_str() else{return;};
    let r=&score["review"];
    let Some(first)=r["origin"].as_u64() else{return;};
    let mut windows=vec![];
    for turn in model::list(&r["acoustics"]["turns"]){
        if turn["voice"]!=key{continue;}
        let local=|k:&str|turn[k].as_u64().and_then(|n|n.checked_sub(first)).and_then(|n|u32::try_from(n).ok());
        if let (Some(a),Some(b))=(local("sourceSample"),local("endSample")){
            if b>a&&windows.last().is_none_or(|&(_,end)|end<=a){windows.push((a,b));}
        }
    }
    let mut out=vec![];
    for &[a,b,src] in spans.iter(){
        let last=src.saturating_add(b-a);
        let k=windows.partition_point(|&(_,end)|end<=src);
        for &(x,y) in &windows[k..]{
            if x>=last{break;}
            let left=x.max(src);
            let right=y.min(last);
            if left<right{out.push([a+(left-src),a+(right-src),left]);}
        }
    }
    *spans=out;
}


#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn voice_gate_preserves_clock_across_cut_and_repeat(){
        let score=json!({"monitorVoice":"speaker_1","review":{"origin":480000,"acoustics":{"turns":[
            {"voice":"speaker_1","sourceSample":480010,"endSample":480020},
            {"voice":"overlap","sourceSample":480020,"endSample":480030},
            {"voice":"speaker_1","sourceSample":480030,"endSample":480045}]}}});
        let mut spans=vec![[0,24,12],[100,130,0]];
        monitor(&score,&mut spans);
        assert_eq!(spans,vec![[0,8,12],[18,24,30],[110,120,10]]);
    }

    #[test]
    fn query_turn_filters_and_toggles_the_monitor(){
        let score=json!({"version":1,"bars":1,"bpm":120,"fps":30,"performance":{},
            "desk":{"channel":4},"review":{"mode":"speech","audio":true,"origin":0,"frames":30,"acoustics":{
            "tracks":[{"voice":"speaker_1"}],"turns":[{"voice":"speaker_1","source_s":0.0,"end_s":0.5,"frame":0,
                "sourceSample":0,"endSample":24000}]}}});
        let mut s=Studio::from_score(score,None,None,None,true).unwrap();
        let data=observe(&s,&json!({"source_s":0.1})).unwrap();
        assert_eq!(data["total"],1);
        let row=observe(&s,&json!({"kind":"moment","source_s":0.1})).unwrap();
        assert_eq!(row["frame"],3);
        assert_eq!(row["turn"]["total"],1);
        assert!(observe(&s,&json!({"kind":"moment","source_s":1.0})).is_err());
        assert_eq!(observe(&s,&json!({"source_s":0.5})).unwrap()["total"],0);
        let cmd=&data["tracks"][0]["command"];
        s.command(cmd).unwrap();
        assert_eq!(s.score["monitorVoice"],"speaker_1");
        assert!(s.command(cmd).is_err());
        let again=observe(&s,&json!({})).unwrap();
        s.command(&again["tracks"][0]["command"]).unwrap();
        assert!(s.score["monitorVoice"].is_null());
    }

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
