//! Source-time subject evidence. The animation rig can smooth or override
//! observations, but this view follows the decoded camera, including gaps.
use super::*;

fn region(v:&Value)->Option<[f64;4]>{
    let b=[v[0].as_f64()?,v[1].as_f64()?,v[2].as_f64()?,v[3].as_f64()?];
    (b[0]>=0.&&b[1]>=0.&&b[2]>0.&&b[3]>0.&&b[0]+b[2]<=1.001&&b[1]+b[3]<=1.001).then_some(b)
}

fn changes(item:&Value,cam:Option<[f64;4]>)->Value{
    let Some(heat)=item["heat"].as_str().filter(|h|h.len()==672&&h.is_ascii()) else{return Value::Null;};
    let mut groups=[[0u32;3];2];
    for (i,pair) in heat.as_bytes().chunks_exact(2).enumerate(){
        let x=((i%24) as f64+0.5)/24.;
        let y=((i/24) as f64+0.5)/14.;
        let mask=cam.is_some_and(|[l,t,w,h]|x>=l&&x<l+w&&y>=t&&y<t+h);
        let Ok(n)=u8::from_str_radix(std::str::from_utf8(pair).unwrap_or(""),16) else{return Value::Null;};
        let row=&mut groups[mask as usize];
        row[0]+=1;
        row[1]+=u32::from(n>=10);
        row[2]+=n as u32;
    }
    let report=|[n,k,sum]:[u32;3]|(n>0).then(||json!({"cells":n,"active":k as f64/n as f64,"meanDelta":sum as f64/n as f64}));
    json!({"camera":report(groups[1]),"programme":report(groups[0]),"method":"24x14 cell centers, mean RGB change >= 10"})
}

// The tracker sees a square letterboxed frame. Some "locked" finger
// predictions actually land in the padding. Keep the raw data available
// for auditing, but exclude partial hands from full gesture descriptions.
fn hand_visibility(pose:&mut Value,cam:[f64;4]){
    let aspect=cam[2]*640./(cam[3]*360.);
    let dx=(1.-aspect.min(1.))*0.5;
    let dy=(1.-(1./aspect).min(1.))*0.5;
    for side in ["screenLeft","screenRight"]{
        let row=&mut pose[side];
        if row["fingerLock"]!=true{continue;}
        let pts=model::list(&row["measuredHand"]);
        let inside=pts.iter().filter(|p|
            p[0].as_f64().is_some_and(|x|x>=dx&&x<1.-dx)
            &&p[1].as_f64().is_some_and(|y|y>=dy&&y<1.-dy)).count();
        let complete=pts.len()==21&&inside==21;
        row["pointsInImage"]=json!(inside);
        row["completeHand"]=json!(complete);
    }
}

pub(in crate::studio) fn observe(s:&Studio,f:usize)->Value{
    let r=&s.score["review"];
    let c=&s.score["avatar"]["capture"];
    let rows=model::list(&c["values"]);
    let origin=r["origin"].as_u64().unwrap_or(0);
    let at=origin.saturating_add((f as u64).saturating_mul(1600));
    let frame=at.checked_sub(c["sourceSample"].as_u64().unwrap_or(origin)).map(|k|(k/1600) as usize);
    let i=frame.unwrap_or(usize::MAX);
    let channels=rows.get(i).unwrap_or(&Value::Null);
    let locked=channels[0].as_f64().unwrap_or(0.)>0.5;
    let cam=region(&c["displayBox"]).or_else(||region(&c["box"])).or_else(||region(&r["scene"]["cameraCandidate"]["box"]));
    let objects=model::list(&r["scene"]["observations"]);
    let slot=objects.partition_point(|v|v["frame"].as_u64().unwrap_or(u64::MAX)<=f as u64);
    let detection=slot.checked_sub(1).and_then(|j|objects.get(j))
        .filter(|v|v["end_s"].as_f64().is_some_and(|end|end>at as f64/48000.));
    let items=detection.map(|v|&v["objects"]).unwrap_or(&Value::Null);
    let turn=model::list(&r["acoustics"]["turns"]).iter().find(|t|
        t["sourceSample"].as_u64().is_some_and(|v|v<=at)&&t["endSample"].as_u64().is_some_and(|v|at<v));
    let voice=turn.and_then(|t|t["voice"].as_str());
    let track=model::list(&r["acoustics"]["tracks"]).iter().find(|v|Some(&v["voice"])==turn.map(|t|&t["voice"]));
    let link=track.and_then(|v|v.get("cameraEvidence"));
    let mut face=Value::Null;
    let mut signs=vec![];
    if locked{
        face=json!({});
        for (j,key) in model::list(&c["channels"]).iter().enumerate(){
            if let Some(name)=key.as_str(){face[name]=channels[j].clone();}
        }
        let v=|k:&str|face[k].as_f64().unwrap_or(0.);
        if v("jaw")>0.25{signs.push("mouth open");}
        if v("smile")>0.55{signs.push("smile");}
        if v("brow")>0.65{signs.push("brows raised");}
        if v("blinkL").min(v("blinkR"))>0.60{signs.push("eyes closed");}
        if let Some(prev)=i.checked_sub(6).and_then(|k|rows.get(k)).filter(|row|row[0].as_f64().unwrap_or(0.)>0.5){
            if (v("yaw")-prev[1].as_f64().unwrap_or(0.)).abs()>0.25{signs.push("head turn");}
            if (v("pitch")-prev[2].as_f64().unwrap_or(0.)).abs()>0.25{signs.push("head tilt");}
        }
    }
    let mut pose=frame.and_then(|j|crate::studio::avatar::observed_body(c,j));
    if let (Some(b),Some(box_xywh))=(pose.as_mut(),cam){
        hand_visibility(b,box_xywh);
        let left=b["screenLeft"]["completeHand"]==true;
        let right=b["screenRight"]["completeHand"]==true;
        if ["screenLeft","screenRight"].iter().any(|&k|b[k]["completeHand"]==false){signs.push("partial hand track");}
        if left||right{signs.push(if left&&right{"both hands visible"}else{"hand visible"});}
        for (k,name) in [("screenLeft","left hand by mouth"),("screenRight","right hand by mouth")]{
            if locked&&b[k]["completeHand"]==true&&b[k]["nearMouth"].as_f64().unwrap_or(0.)>0.95{signs.push(name);}
        }
    }
    let measured=&r["scene"]["regionMotion"][f];
    let selected=region(&r["scene"]["cameraCandidate"]["box"]);
    let same=cam.zip(selected).is_some_and(|(a,b)|a.into_iter().zip(b).all(|(x,y)|(x-y).abs()<0.00001));
    let motion=if same&&!model::list(&r["scene"]["regionMotion"]).is_empty(){
        measured.clone()
    }else{changes(&r["motion"][f],cam)};
    let mut result=json!({"frame":f,"sourceSample":at,"cameraFrame":frame.filter(|&j|j<rows.len()),
        "cameraBox":cam,"candidate":r["scene"]["cameraCandidate"],"faceLock":locked,"face":face,"visibleActions":signs,"body":pose,
        "detections":items,"detectionFrame":detection.map(|v|&v["frame"]),
        "motion":motion,"voice":voice,"voiceEvidence":link,
        "currentJawMotion":turn.and_then(|t|t.get("mouth")),"view":if s.deck.motion_view{"motion"}else{"subjects"}});
    // Use the nearest measured speech onset, never extrapolate from a still.
    if cam.is_some()&&locked{
        if let Some(ev)=model::list(&r["events"]).iter().rev().find(|ev|
            ev["kind"]=="speech"&&ev["frame"].as_u64().is_some_and(|k|k<=f as u64&&f as u64-k<30)){
            let peak=&ev["movement"]["peakChange"]["jaw"];
            if let Some(k)=peak["frame"].as_u64().filter(|&k|k!=f as u64&&k<rows.len() as u64
                &&peak["delta"].as_f64().is_some_and(|v|v.abs()>0.25)){
                result["jawPeak"]=json!({"frame":k,"delta":peak["delta"],"speechFrame":ev["frame"],
                    "command":{"id":format!("studio/media/source/{k}"),"feed":"desk/media","revision":s.revision}});
            }
        }
    }
    if cam.is_some()||model::list(items).iter().any(human){
        result["toggle"]=json!({"id":"studio/media/observer","revision":s.revision,"feed":"desk/media"});
    }
    result
}

fn human(o:&Value)->bool{
    matches!(o["class"].as_str(),Some("person"|"face"))&&region(&o["box"]).is_some()
}

fn outline(d:&mut Canvas<'_>,b:Rect,col:&str){
    let x=b.x;let y=b.y;let r=x+b.width;let t=y+b.height;
    if b.width<4.||b.height<4.{return;}
    let z=10f64.min(b.width*0.28).min(b.height*0.28);
    for (h,v,a,c) in [(x,y,z,z),(r,y,-z,z),(x,t,z,-z),(r,t,-z,-z)]{
        d.path(col,&[(h+a,v),(h,v),(h,v+c)],2.2);
    }
}

fn overlay(d:&mut Canvas<'_>,s:&Studio,e:&Value){
    let Some(reel)=&s.reel else{return};
    let Some((clip,p))=reel.film.visible(s.frame).into_iter().rev()
        .find(|(clip,p)|clip.source.as_deref()==Some("source")&&reel.hidden&(1<<clip.track)==0&&p.alpha>0.) else{return};
    let spec=&reel.film.sources["source"];
    let [x,y,w,h]=clip.crop.unwrap_or([0,0,spec.width,spec.height]);
    let map=|[l,t,a,b]:[f64;4]|{
        let scale=560./1920.*p.size/w as f64;
        let ox=22.+p.x*560./1920.-scale*(x as f64+w as f64*0.5);
        let oy=76.+p.y*315./1080.-scale*(y as f64+h as f64*0.5);
        Rect::new(ox+l*scale*spec.width as f64,oy+t*scale*spec.height as f64,a*scale*spec.width as f64,b*scale*spec.height as f64)
    };
    d.c.save();
    d.c.clip_rect(22.,76.,560.,315.);
    let crop=map([x as f64/spec.width as f64,y as f64/spec.height as f64,w as f64/spec.width as f64,h as f64/spec.height as f64]);
    d.c.clip_rect(crop.x,crop.y,crop.width,crop.height);
    if let Some(cam)=region(&e["cameraBox"]){
        let b=map(cam);
        d.path(JADE,&[(b.x,b.y),(b.x+b.width,b.y),(b.x+b.width,b.y+b.height),(b.x,b.y+b.height),(b.x,b.y)],1.1);
        outline(d,b,JADE);
        d.rect(BASE,b.x+6.,b.y+6.,44.,18.,4.);
        d.mid("CAM",b.x+28.,b.y+15.,11,JADE);
        let tag=if cam[0]+cam[2]*0.5<0.5{479.}else{30.};
        let ty=if cam[1]+cam[3]*0.5<0.5{365.}else{84.};
        d.rect(BASE,tag,ty,95.,18.,4.);
        d.mid("PROGRAMME",tag+47.5,ty+9.,11,BLUE);
    }
    for o in model::list(&e["detections"]).iter().filter(|o|human(o)){
        if e["cameraBox"].is_array()&&o["region"]=="camera_candidate"{continue;}
        let Some(b)=region(&o["box"]).map(map) else{continue;};
        let person=o["class"]=="person";
        let ink=if person{BLUE}else{GOLD};
        outline(d,b,ink);
        let y=if b.y<94.{b.y+3.}else{b.y-17.};
        d.rect(BASE,b.x,y,36.,16.,3.);
        d.mid(&format!("{}{}",if person{"P"}else{"F"},o["id"]),b.x+18.,y+8.,11,ink);
    }
    d.c.restore();
}

fn portrait(d:&mut Canvas<'_>,s:&Studio,e:&Value,frame:u32,cam:[f64;4]){
    let c=&s.score["avatar"]["capture"];
    let i=e["cameraFrame"].as_u64().map(|n|n as usize);
    let player=s.reel.as_ref();
    let tile=i.and_then(|j|u32::try_from(j).ok()).and_then(|j|player?.camera_input(j));
    let x=610.;let y=116.;let side=178.;
    d.rect(BASE,x,y,side,side,5.);
    d.c.save();d.c.clip_rect(x,y,side,side);
    if let Some(painter)=d.c.image_painter(){
        if let Some((rgba,w,h))=tile{
            painter.draw_image_rgba(rgba,w,h,x,y,side,side);
        }else if let Some((rgba,w,h))=player.and_then(|v|v.source_input(frame)){
            let [l,t,a,b]=cam;
            let unit=side/(w as f64*a).max(h as f64*b);
            let tw=unit*w as f64;let th=unit*h as f64;
            let cw=tw*a;let ch=th*b;
            let left=x+(side-cw)/2.;let top=y+(side-ch)/2.;
            painter.draw_image_rgba(rgba,w,h,left-tw*l,top-th*t,tw,th);
            // Restrict the visible image to the letterboxed camera area.
            for (dx,dy,dw,dh) in [(x,y,side,top-y),(x,top+ch,side,top-y),(x,y,left-x,side),(left+cw,y,left-x,side)]{
                if dw>0.&&dh>0.{d.rect(BASE,dx,dy,dw,dh,0.);}
            }
        }
    }
    if let Some(i)=i.filter(|_|e["faceLock"]==true){
        let mesh=model::list(&c["mesh"][i]);
        for (k,line) in model::list(&c["lines"]).iter().enumerate(){
            let points=model::list(line).iter().filter_map(|index|{
                let j=usize::try_from(index.as_u64()?).ok()?.checked_mul(2)?;
                Some((x+mesh.get(j)?.as_f64()?*side/1023.,y+mesh.get(j+1)?.as_f64()?*side/1023.))
            }).collect::<Vec<_>>();
            if points.len()>1{d.path(if k>=9{GOLD}else if k>=7{RED}else{JADE},&points,1.25);}
        }
    }
    let body=&e["body"];
    let pt=|p:&Value|Some((x+side*p[0].as_f64()?,y+side*p[1].as_f64()?));
    if body["shoulders"]==true{
        if let (Some(a),Some(b))=(pt(&body["screenLeft"]["measuredShoulder"]),pt(&body["screenRight"]["measuredShoulder"])){
            d.path(BLUE,&[a,b],1.3);
            d.dot(BLUE,a.0,a.1,2.4);d.dot(BLUE,b.0,b.1,2.4);
        }
    }
    for name in ["screenLeft","screenRight"]{
        if body[name]["completeHand"]!=true{continue;}
        let points=model::list(&body[name]["measuredHand"]);
        if points.len()!=21{continue;}
        for k in 0..5{
            let parts=[0,1+k*4,2+k*4,3+k*4,4+k*4].into_iter().filter_map(|i|pt(&points[i])).collect::<Vec<_>>();
            if parts.len()>1{d.path(GOLD,&parts,1.3);}
        }
    }
    d.c.restore();
}

fn meter(d:&mut Canvas<'_>,x:f64,y:f64,w:f64,title:&str,v:f64,ink:&str,signed:bool){
    d.label(title,x,y,14,TEXT);
    let value=if signed{format!("{:+.2}",v)}else{format!("{:.0}%",100.*v)};
    d.end(&value,x+w,y,14,ink);
    d.rect(EDGE,x,y+11.,w,5.,2.);
    let base:f64=if signed{0.5}else{0.};
    let pos=(base+v*(1.-base)).clamp(0.,1.);
    let width=w*(pos-base).abs();
    if width>0.1{d.rect(ink,x+w*base.min(pos),y+11.,width,5.,2.);}
    if signed{d.rect(DIM,x+w*0.5,y+9.,1.,9.,0.);}
}

fn individuals(d:&mut Canvas<'_>,e:&Value){
    let people=model::list(&e["detections"]);
    let count=|class:&str|people.iter().filter(|v|v["class"]==class).count();
    d.label(&format!("Programme  /  {} people     {} faces",count("person"),count("face")),616.,146.,17,TEXT);
    d.label("Track",616.,174.,13,DIM);d.label("Centre in frame",726.,174.,13,DIM);d.end("Score",959.,174.,13,DIM);
    for (i,o) in people.iter().filter(|o|human(o)).take(6).enumerate(){
        let Some([l,t,w,h])=region(&o["box"]) else{continue;};
        let (prefix,col)=if o["class"]=="person"{("P",BLUE)}else{("F",GOLD)};
        let y=196.+i as f64*22.;
        d.label(&format!("{}{}   {}",prefix,o["id"],o["class"].as_str().unwrap_or("")),616.,y,14,col);
        d.label(&format!("{:.0}%    /    {:.0}%",(l+w*0.5)*100.,(t+h*0.5)*100.),726.,y,14,TEXT);
        d.end(&format!("{:.1}%",o["score"].as_f64().unwrap_or(0.)*100.),959.,y,14,col);
    }
    if let Some(k)=e["detectionFrame"].as_u64(){
        d.label(&format!("Sample F {k:04}   /   temporary track IDs"),616.,333.,14,DIM);
    }
}

pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio,f:u32)->bool{
    let e=observe(s,f as usize);
    if !e["toggle"].is_object(){return false;}
    let cam=region(&e["cameraBox"]);
    key(d,Op::Observer,if !s.deck.motion_view{"Motion"}else if cam.is_some(){"Camera"}else{"People"},874.,84.,90.,26.,BLUE,false);
    if s.deck.motion_view{return false;}
    overlay(d,s,&e);
    if let Some(b)=cam{
        let face=&e["face"];
        d.label(&format!("Camera   /   F {f:04}"),612.,104.,17,JADE);
        if let Some(k)=e["jawPeak"]["frame"].as_u64(){
            if !matches!(k as i64-f as i64,-12|15){
                key(d,Op::SourceFrame(k as usize),"Lip peak",776.,84.,90.,26.,LILAC,false);
            }
        }
        portrait(d,s,&e,f,b);
        if e["faceLock"]==true{
            for (j,(name,ch,col)) in [("Mouth","jaw",RED),("Smile","smile",JADE),("Brows","brow",GOLD),
                ("Gaze X","lookX",BLUE),("Head yaw","yaw",LILAC)].into_iter().enumerate(){
                if let Some(v)=face[ch].as_f64(){meter(d,802.,130.+j as f64*36.,159.,name,v,col,j>=3);}
            }
        }else{
            d.label("No face lock",805.,149.,16,DIM);
            if let (Some(n),Some(m))=(e["candidate"]["votes"].as_u64(),e["candidate"]["samples"].as_u64()){
                d.label(&format!("Inset in {n}/{m} scans"),805.,175.,14,JADE);
            }
        }
        let n=["screenLeft","screenRight"].iter().filter(|&&name|e["body"][name]["completeHand"]==true).count();
        let partial=["screenLeft","screenRight"].iter().any(|&name|e["body"][name]["completeHand"]==false);
        let near=model::list(&e["visibleActions"]).iter().filter_map(Value::as_str).any(|s|s.ends_with("by mouth"));
        let body=if near{"Hand by mouth"}else if n==2{"Both hands"}else if n==1{"One hand"}else if partial{"Partial hand"}else if e["body"]["shoulders"]==true{"Shoulders"}else{""};
        let signs=model::list(&e["visibleActions"]).iter().filter_map(Value::as_str)
            .filter(|s|!s.contains("hand")).take(2).collect::<Vec<_>>().join("  /  ");
        d.label(&signs,612.,313.,14,JADE);
        d.end(body,962.,313.,14,BLUE);
        if let Some(v)=e["voice"].as_str().and_then(|v|v.strip_prefix("speaker_")){
            d.label(&format!("Voice {v}"),612.,336.,14,TEXT);
            if let Some(r)=e["voiceEvidence"]["motionRatio"].as_f64(){
                d.end(&format!("Avg jaw motion  {r:.1}x  vs others"),962.,336.,14,DIM);
            }
        }else if e["voice"]=="overlap"{d.label("Overlapping voices",612.,336.,14,DIM);}
    }else{
        d.label("People   /   No inset found",612.,104.,16,BLUE);
        individuals(d,&e);
    }
    for (k,name,x,w,col) in [("camera","Cam motion",612.,167.,JADE),
        ("programme","Programme",if cam.is_some(){795.}else{612.},if cam.is_some(){167.}else{350.},BLUE)]{
        if let Some(v)=e["motion"][k]["active"].as_f64(){meter(d,x,363.,w,name,v,col,false);}
    }
    true
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn hands_in_letterbox_bars_are_not_complete_gestures(){
        let points=vec![[0.4,0.5,0.];21];
        let mut pose=json!({"screenLeft":{"fingerLock":true,"measuredHand":points},
                            "screenRight":{"fingerLock":true,"measuredHand":points}});
        pose["screenLeft"]["measuredHand"][8][1]=json!(0.95);
        hand_visibility(&mut pose,[0.,0.,0.25,0.25]);
        assert_eq!(pose["screenLeft"]["pointsInImage"],20);
        assert_eq!(pose["screenLeft"]["completeHand"],false);
        assert_eq!(pose["screenRight"]["completeHand"],true);
        assert!(pose["screenLeft"]["measuredHand"].is_array());
    }

    #[test]
    fn regional_motion_has_independent_denominators_and_no_fake_camera(){
        let heat=json!({"heat":("0a".repeat(12)+&"00".repeat(12)).repeat(14)});
        let split=changes(&heat,Some([0.,0.,0.5,1.]));
        assert_eq!(split["camera"]["cells"],168);
        assert_eq!(split["camera"]["active"],1.);
        assert_eq!(split["programme"]["active"],0.);
        let full=changes(&heat,None);
        assert!(full["camera"].is_null());
        assert_eq!(full["programme"]["active"],0.5);
        assert!(changes(&Value::Null,None).is_null());
        assert!(region(&json!([0.9,0.,0.5,1.])).is_none());
    }
}
