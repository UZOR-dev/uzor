//! An onset or a shot is a selection in the normal non-destructive editor.
//! The source scan stays immutable even after the timeline has been rearranged.
use super::*;
use super::super::{Tool,Value,json};
#[path="subject.rs"] pub(in crate::studio) mod subject;

fn selected(s:&Studio)->Option<(usize,u32,u32)>{
    let pick=s.edit.pick?;
    let super::super::Lane::Audio(k)=pick.lane else{return None};
    let [a,b]=pick.samples(s.time.hop());
    (b-a<=8*48000&&s.score["mute"][CHANNELS[k]]!=true&&
        s.score["solo"].as_str().is_none_or(|name|name==CHANNELS[k])).then_some((k,a,b))
}
pub(in crate::studio) fn map_sample(s:&Studio,next:&mut Value,k:usize)->Result<(),String>{
    use base64::{Engine as _,engine::general_purpose::STANDARD};
    let (lane,a,b)=selected(s).ok_or("select up to eight seconds of audible audio")?;
    let wav=s.mix.track(&s.score,&s.time,lane,a as usize,b as usize);
    let list=next.as_object_mut().unwrap().entry("bank").or_insert_with(||json!([]))
        .as_array_mut().ok_or("invalid sample bank")?;
    let encoded=STANDARD.encode(wav);
    let id=if let Some(row)=list.iter().find(|r|r["wav"].as_str()==Some(encoded.as_str())){
        row["id"].clone()
    }else{
        let mut i=0;
        while list.iter().any(|r|r["id"]==format!("cut-{i}")){i+=1;}
        let id=json!(format!("cut-{i}"));
        list.push(json!({"id":id,"label":format!("{}  {}-{}",CHANNELS[lane],a,b),"wav":encoded}));
        id
    };
    super::super::bank::assign(next,k,Some(&id))?;
    if serde_json::to_vec(next).map_err(super::super::err)?.len()>8*1024*1024{return Err("save this slice as a WAV instead".into());}
    Ok(())
}

// A cut, reverse, duplicate or insert changes the source position under the
// playhead. Keep the scan immutable and query the visible clip's time map.
fn source_frame(s:&Studio)->Option<u32>{
    let reel=s.reel.as_ref()?;
    reel.film.visible(s.frame).into_iter().rev().find_map(|(clip,pose)|{
        (clip.source.as_deref()==Some("source")&&reel.hidden&(1<<clip.track)==0&&pose.alpha>0.).then_some(pose.source_frame)
    })
}
pub(in crate::studio) fn report(s:&Studio,p:&Value)->Result<Value,String>{
    let review=s.score.get("review").ok_or("open an inspected source")?;
    let frames=model::list(&review["motion"]);
    let current=source_frame(s);
    let at=p.get("frame").map(|v|v.as_u64().ok_or("expected source frame")).transpose()?.or(current.map(u64::from));
    let f=at.unwrap_or(frames.len() as u64);
    if p.get("frame").is_some() && f>=frames.len() as u64{return Err("frame outside source scan".into());}
    let mut result=review.clone();
    if let Some(fields)=result.as_object_mut(){fields.remove("motion");fields.remove("events");fields.remove("acoustics");fields.remove("scene");}
    if let Some(count)=p.get("count"){
        let size=count.as_u64().filter(|n|(1..=64).contains(n)).ok_or("expected 1..64 motion frames")?;
        result["stack"]=json!(frames.iter().skip(f as usize).take(size as usize).collect::<Vec<_>>());
    }
    result["kit"]=s.score["kit"].clone();
    result["frame"]=json!(at);
    result["timelineFrame"]=json!(s.frame);
    result["visibleSourceFrame"]=json!(current);
    result["revision"]=json!(s.revision);
    result["motion"]=json!(frames.get(f as usize));
    result["subject"]=if f<frames.len() as u64{subject::observe(s,f as usize)}else{Value::Null};
    result["edits"]=s.edit.report(s);
    let speech=model::source_only(&s.score);
    let silent=model::analysis_lanes(&s.score).is_empty();
    result["channels"]=json!(model::analysis_channels(&s.score));
    result["estimates"]=json!(!speech&&!silent);
    result["lane"]=if silent{Value::Null}else{json!(if speech{"source"}else{CHANNELS[s.deck.channel]})};
    result["sourceOnsetsAligned"]=json!(!silent&&aligned(s));
    result["commands"]=if silent{json!(["studio/media/shot/{i}","studio/range/select","studio/range/loop"])}else if speech{json!(["studio/media/shot/{i}","studio/media/stem/source","studio/media/slice/{i}",
        "studio/range/select","studio/range/loop","studio/range/sample"])}else{json!(["studio/media/shot/{i}","studio/media/stem/{lane}","studio/media/slice/{i}",
        "studio/range/select","studio/range/loop","studio/range/sample","studio/media/map/{voice}"])};
    if !speech&&!silent&&!model::analysis_lanes(&s.score).contains(&0){result["commands"].as_array_mut().unwrap().pop();}
    if result["subject"]["toggle"].is_object(){
        result["commands"].as_array_mut().unwrap().push(json!("studio/media/observer"));
    }
    if !model::list(&review["acoustics"]["tracks"]).is_empty(){
        result["commands"].as_array_mut().unwrap().push(json!("studio/media/listen/{i}"));
        result["monitorVoice"]=s.score["monitorVoice"].clone();
    }
    if !model::list(&review["events"]).is_empty(){
        result["commands"].as_array_mut().unwrap().extend([json!("studio/media/event/{i}"),json!("studio/media/source/{frame}")]);
    }
    Ok(result)
}
pub(in crate::studio) fn aligned(s:&Studio)->bool{
    ["sampleEdits","audioEdits"].iter().all(|k|s.score[*k].get(CHANNELS[s.deck.channel]).is_none())
}
// The time strip follows the source clock. Click an event, then compare
// the measured lead-in with the movement half a second later.
fn event_strip(d:&mut Canvas<'_>,s:&Studio,now:f64,x:f64){
    let r=&s.score["review"];
    let rows=model::list(&r["events"]);
    if rows.is_empty(){return;}
    let n=r["frames"].as_u64().unwrap_or(0);
    if n==0{return;}
    let width=1378.-x;
    d.rect(CARD,x,404.,width,97.,6.);
    let origin=r["origin"].as_f64().unwrap_or(0.)/48000.;
    let cursor=(((now-origin)*48000.).round().max(0.) as u64)/1600;
    let current=rows.partition_point(|e|e["frame"].as_u64().unwrap_or(0)<=cursor).saturating_sub(1);
    let at=&rows[current];
    let stamp=at["timecode"].as_str().unwrap_or("");
    d.label("Source events",x+14.,426.,15,TEXT);
    d.label(stamp,x+150.,426.,14,JADE);
    let span=width-36.;
    let pos=|f:u64|x+18.+f.min(n-1) as f64/n as f64*span;
    let mut tracks=0;
    for (kind,name,color) in [("speech","Speech",JADE),("chat","Chat",BLUE),("donation","Tips",GOLD),("subscription","Subs",LILAC)]{
        if !rows.iter().any(|e|e["kind"]==kind){continue;}
        d.label(name,x+280.+tracks as f64*66.,426.,13,color);
        let y=440.+tracks as f64*14.;
        d.rect(BASE,x+12.,y,span+12.,13.,2.);
        for (i,e) in rows.iter().enumerate().filter(|(_,e)|e["kind"]==kind){
            let t=pos(e["frame"].as_u64().unwrap_or(0));
            let to=pos(((e["end_s"].as_f64().unwrap_or(0.)-origin)*30.).ceil() as u64);
            let w=(to-t).max(5.);
            let accent=match e["voice"].as_str(){
                Some("speaker_2")=>LILAC,Some("speaker_3")=>GOLD,
                Some("overlap")=>RED,Some("unknown")=>DIM,_ if e["origin"]=="ocr"=>DIM,_=>color
            };
            let over=d.hit(Action::Deck(Op::Moment(i)),t-2.,y,w+3.,13.);
            d.rect(if over||i==current{TEXT}else{accent},t,y+2.,w,9.,2.);
        }
        tracks+=1;
    }
    if tracks<3{
        let values=model::list(&s.score["avatar"]["capture"]["values"]);
        if !values.is_empty(){
            let y=440.+tracks as f64*14.;
            d.label("Jaw",x+280.+tracks as f64*66.,426.,13,LILAC);
            for (k,v) in values.iter().enumerate(){
                if v[0].as_f64().unwrap_or(0.)<0.5{continue;}
                let h=14.*v[10].as_f64().unwrap_or(0.).clamp(0.,1.);
                d.rect(LILAC,pos(k as u64),y+14.-h,(span/n as f64).max(1.),h.max(1.),0.);
            }
        }
    }
    d.rect(TEXT,pos(cursor),437.,1.5,55.,0.);
    for (offset,label,dx) in [(-12i64,"-0.4 s",202.),(15,"+0.5 s",104.)]{
        let frame=cursor as i64+offset;
        if frame>=0&&frame<n as i64{
            key(d,Op::SourceFrame(frame as usize),label,1378.-dx,409.,90.,25.,DIM,false);
        }
    }
}

fn motion_map(d:&mut Canvas<'_>,s:&Studio,source:Option<u32>,motion:&[Value]){
    let item=source.and_then(|i|motion.get(i as usize)).unwrap_or(&Value::Null);
    d.label(&source.map_or("Source motion".into(),|i|format!("Motion   /   F {i:04}")),622.,105.,16,TEXT);
    d.end(&format!("{:.1}% active",item["area"].as_f64().unwrap_or(0.)*100.),if s.deck.motion_view{862.}else{956.},105.,14,GOLD);
    if let Some(heat)=item["heat"].as_str().filter(|v|v.is_ascii()&&v.len()==672){
        let stops=["#202733","#283c52","#365975","#407f91","#42aeaa","#82e1c2","#e4dd91","#ff9964","#fff0ce"];
        for (n,px) in heat.as_bytes().chunks_exact(2).enumerate(){
            let val=u8::from_str_radix(std::str::from_utf8(px).unwrap_or("00"),16).unwrap_or(0) as usize;
            d.rect(stops[(val/6).min(8)],620.+14.*(n%24) as f64,125.+14.*(n/24) as f64,13.,13.,1.);
        }
    }else{d.mid("No matching pair",788.,227.,16,DIM);}
    let n=motion.len().max(1);
    for j in 0..168{
        let k=j*n/168;
        let h=motion.get(k..((j+1)*n/168).max(k+1)).unwrap_or_default().iter()
            .map(|x|x["mean"].as_f64().unwrap_or(0.)).fold(0.,f64::max).min(42.);
        d.rect(if h>21.{RED}else{BLUE},620.+j as f64*2.,372.-h,1.8,1.+h,0.);
    }
    if let Some(ix)=source{d.rect(TEXT,620.+336.*(ix as f64/n as f64).min(1.),326.,2.,49.,0.);}
}

pub(super) fn draw(d:&mut Canvas<'_>,s:&Studio){
    let r=&s.score["review"];
    let samples=model::list(&r["samples"]);
    let motion=model::list(&r["motion"]);
    let clips=model::list(&s.score["film"]["clips"]);
    let f=s.frame as usize;
    let speech=model::source_only(&s.score);
    let lanes=model::analysis_lanes(&s.score);
    let silent=lanes.is_empty();
    let lane=if speech{4}else if !lanes.contains(&s.deck.channel){lanes.first().copied().unwrap_or(4)}else{s.deck.channel};
    let mark=s.sample() as u64;
    let i=samples.partition_point(|x|x["samples"][0].as_u64().unwrap_or(0)<=mark).saturating_sub(1);
    let at=clips.partition_point(|x|x["span"][0].as_u64().unwrap_or(0)<=f as u64).saturating_sub(1);
    d.rect("#0d1117",0.,0.,1404.,720.,0.);
    d.label("Source",23.,37.,26,TEXT);
    d.label(&format!("F {:04}   /   {:04}     +{} smp     48 kHz",f,s.time.frames,s.sub),157.,38.,16,JADE);
    for (j,(ix,name)) in [(27,"Notes"),(11,"Timeline"),(18,"Sampler"),(0,"Mixer")].into_iter().enumerate(){
        if (speech&&ix==27)||(silent&&ix!=11){continue;}
        key(d,Op::Focus(ix),name,644.+117.*j as f64,15.,110.,40.,TEXT,false);
    }
    if speech{
        for (slot,(i,t)) in model::list(&r["acoustics"]["tracks"]).iter().enumerate()
            .filter(|(_,t)|t["delivery"]["f0HzP10P50P90"].is_array()).take(2).enumerate(){
            let name=t["voice"].as_str().unwrap_or("");
            let n=name.trim_start_matches("speaker_");
            key(d,Op::Delivery(i),&format!("Shape {n}"),522.+117.*slot as f64,15.,110.,40.,LILAC,s.score["delivery"][name].is_object());
        }
    }
    button(d,Action::Prev,"<",1126.,15.,54.,40.,TEXT,false);
    button(d,Action::Play,if s.playing{"Pause"}else{"Play"},1187.,15.,130.,40.,JADE,true);
    button(d,Action::Next,">",1324.,15.,54.,40.,TEXT,false);
    let video=Rect::new(22.,76.,560.,315.);
    if let Some(film)=&s.reel{
        film.draw(d.c,s.frame,s.time.fps,video);
    }else{
        d.rect(CARD,22.,76.,560.,315.,4.);
        d.mid("Audio only",302.,233.,24,DIM);
    }
    d.rect(CARD,598.,76.,380.,315.,7.);
    let source=source_frame(s);
    if !source.is_some_and(|f|subject::draw(d,s,f)){
        motion_map(d,s,source,motion);
    }
    d.rect(CARD,994.,76.,384.,315.,7.);
    d.label(if silent{"Silent source"}else if speech{"Programme audio"}else{"Estimated stems"},1016.,105.,16,TEXT);
    for (row,&k) in lanes.iter().enumerate(){
        let name=&CHANNELS[k];
        let y=127.+row as f64*51.;
        key(d,Op::Stem(k),if speech{"source"}else{model::band_label(k)},1014.,y,94.,33.,INKS[k],lane==k);
        d.rect(BASE,1122.,y+11.,135.,10.,2.);
        d.rect(INKS[k],1122.,y+11.,135.*(s.mix.levels[f][k] as f64).clamp(0.,1.),10.,2.);
        key(d,Op::Mute(k),"M",1270.,y,40.,33.,RED,s.score["mute"][*name]==true);
        key(d,Op::Solo(k),"S",1316.,y,40.,33.,JADE,s.score["solo"]==*name);
    }
    let events=model::list(&r["events"]);
    let now=r["origin"].as_f64().unwrap_or(0.)/48000.+source.map_or(mark as f64/48000.,|v|v as f64/30.+s.sub as f64/48000.);
    if speech&&!events.is_empty(){
        let current=events.partition_point(|e|e["source_s"].as_f64().unwrap_or(0.)<now+1./30.).saturating_sub(1);
        let start=current.saturating_sub(2).min(events.len().saturating_sub(5));
        d.label(&format!("Events    {}    /    source clock",events.len()),1016.,188.,14,DIM);
        for (j,e) in events.iter().enumerate().skip(start).take(5){
            let y=197.+37.*(j-start) as f64;
            let col=match e["kind"].as_str(){
                Some("speech")=>JADE,Some("donation")=>GOLD,Some("subscription")=>LILAC,_ if e["origin"]=="ocr"=>DIM,_=>BLUE
            };
            let hot=d.hit(Action::Deck(Op::Moment(j)),1008.,y,356.,35.);
            d.rect(if hot||j==current{"#293947"}else{BASE},1008.,y,356.,35.,4.);
            d.rect(col,1008.,y,3.,35.,1.);
            let stamp=e["timecode"].as_str().unwrap_or("");
            d.label(stamp,1018.,y+21.,12,col);
            let name=e["author"].as_str().filter(|v|!v.is_empty()).unwrap_or("Unknown");
            let tag=if e["kind"]=="subscription"&&e["origin"]=="ocr"{"Sub OCR ?"}else if e["origin"]=="ocr"{"OCR ?"}else if e["origin"]=="test"{"TEST"}else{e["kind"].as_str().unwrap_or("")};
            d.label(&clip(&format!("{tag}   {name}"),30),1120.,y+13.,11,col);
            let line=if e["kind"]=="donation"{format!("{} {}   {}",e["amount"].as_str().unwrap_or("?"),e["currency"].as_str().unwrap_or(""),e["text"].as_str().unwrap_or(""))}
                else if e["kind"]=="subscription"{
                    let label=e["months"].as_u64().map(|n|format!("{n} mo")).unwrap_or_else(||
                        e["subscription"].as_str().unwrap_or("membership").to_owned());
                    format!("{label}   {}",e["text"].as_str().unwrap_or(""))
                }else{e["text"].as_str().unwrap_or("").to_string()};
            d.label(&clip(&line,30),1120.,y+27.,12,TEXT);
        }
    }else if speech{
        let captions=model::list(&r["captions"]);
        d.label(if captions.is_empty(){"No timed text"}else{"Transcript   /   source time"},1015.,188.,14,DIM);
        let first=captions.partition_point(|c|c["end_s"].as_f64().unwrap_or(0.)<=now).saturating_sub(1);
        for (i,c) in captions.iter().skip(first).take(6).enumerate(){
            let y=217.+i as f64*27.;
            let a=c["start_s"].as_f64().unwrap_or(0.);
            let active=a<=now&&now<c["end_s"].as_f64().unwrap_or(0.);
            d.label(&format!("{:.2}",a),1016.,y,12,DIM);
            d.label(&clip(c["text"].as_str().unwrap_or(""),31),1089.,y,13,if active{GOLD}else{TEXT});
        }
    }
    d.label(&format!("Shots   {}",clips.len()),23.,421.,15,TEXT);
    // Retain a navigable source strip even when a sequence has many cuts.
    let capacity=if events.is_empty(){8}else{3};
    if let Some(film)=&s.reel{
        let first=at.saturating_sub((capacity-1)/2).min(clips.len().saturating_sub(capacity));
        for (j,c) in clips.iter().enumerate().skip(first).take(capacity){
            let x=154.+154.*(j-first) as f64;
            let (a,b)=(c["span"][0].as_u64().unwrap_or(0),c["span"][1].as_u64().unwrap_or(0));
            let over=d.hit(Action::Deck(Op::Shot(j)),x,404.,147.,97.);
            d.rect(if at==j{JADE}else if over{BLUE}else{CARD},x,404.,147.,97.,4.);
            let _=film.thumbnail(d.c,Rect::new(x+3.,407.,141.,73.),((a+b)/2) as u32,s.time.fps);
            d.mid(&format!("{} – {}",a,b.saturating_sub(1)),x+73.,491.,13,if at==j||over{BASE}else{TEXT});
        }
    }
    if !events.is_empty(){
        event_strip(d,s,now,154.+154.*clips.len().min(capacity) as f64);
    }
    if silent{
        d.label(if r["audio"]==false{"No audio stream"}else{"No signal detected"},23.,549.,16,DIM);
    }else{
    let tracks=model::list(&r["acoustics"]["tracks"]);
    let gates=!tracks.is_empty();
    if gates{
        d.label("Listen",23.,531.,15,TEXT);
        if tracks.len()<=7{
            let x=154.+tracks.len() as f64*101.;
            let tip=events.iter().rev().find(|e|(e["kind"]=="donation"||e["kind"]=="subscription")&&e["source_s"].as_f64().is_some_and(|v|v<=now+1./30.));
            if let Some(alert)=tip{
                let name=clip(alert["author"].as_str().unwrap_or("Alert"),14);
                let read=&alert["readAlong"];
                let status=if alert["kind"]=="subscription"{"subscription"}else if read.is_object(){"speech match"}else{"text only"};
                d.label(&format!("{name}   /   {status}"),x+14.,528.,14,GOLD);
                if let Some(frame)=alert["responseCandidate"]["frame"].as_u64(){
                    key(d,Op::SourceFrame(frame as usize),"Possible reply  >",1208.,509.,169.,27.,JADE,false);
                }
            }else if let Some(turn)=model::list(&r["acoustics"]["turns"]).iter().find(|v|
                v["source_s"].as_f64().unwrap_or(0.)<=now&&now<v["end_s"].as_f64().unwrap_or(0.)){
                d.label(&format!("Now  /  {}",turn["voice"].as_str().unwrap_or("?")),x+14.,528.,14,DIM);
            }
        }
        for (j,t) in tracks.iter().enumerate().take(12){
            let name=t["voice"].as_str().unwrap_or("?");
            let label=name.replace("speaker_","Voice ");
            key(d,Op::Listen(j),&label,154.+j as f64*101.,509.,97.,27.,JADE,s.score["monitorVoice"]==name);
        }
    }else{d.label(&format!("Slices  {}",samples.len()),23.,535.,15,TEXT);}
    d.label(&if speech{"SOURCE".to_owned()}else{model::band_label(lane).to_uppercase()},23.,558.,13,INKS[lane]);
    if aligned(s){
        let first=i.saturating_sub(12).min(samples.len().saturating_sub(28));
        for (j,t) in samples.iter().enumerate().skip(first).take(28){
            let x=154.+44.*(j-first) as f64;
            let h=(t["rms"][if speech{0}else{lane}].as_f64().unwrap_or(0.)*230.).min(if gates{24.}else{43.});
            key(d,Op::Slice(j),&format!("{:02}",j+1),x,if gates{542.}else{517.},39.,if gates{26.}else{32.},INKS[lane],i==j);
            d.rect(INKS[lane],x,598.-h,39.,h+1.,2.);
        }
    }else{d.label("Stem edited. Use Timeline for new boundaries or Undo to restore onset selection.",155.,551.,17,GOLD);}
    }
    d.label(&format!("Sample {:07}",mark),22.,626.,15,JADE);
    let status=if let Some(p)=s.edit.pick{format!("{}    {} – {}    {}",if speech&&matches!(p.lane,super::super::Lane::Audio(4)){"source".to_owned()}else{p.lane.name().to_owned()},p.a,p.b,if p.fine{"samples"}else{"frames"})}
        else if silent{"Choose a shot".into()}
        else if speech{"Choose a shot or a source slice".into()}
        else{"Choose a shot or select a stem and a slice".into()};
    d.label(&status,231.,626.,15,TEXT);
    let elapsed=source.map_or(if s.reel.is_some(){u64::MAX/2}else{mark},|ix|ix as u64*s.time.hop() as u64+s.sub as u64);
    let time=elapsed as f64/48000.+r["origin"].as_u64().unwrap_or(0) as f64/48000.;
    if !speech&&lanes.contains(&0)&&selected(s).is_some(){
        d.label("Assign to",776.,625.,14,DIM);
        for (k,name) in TRACKS.iter().enumerate(){
            key(d,Op::Map(k),name,865.+129.*k as f64,609.,120.,31.,GOLD,
                s.score["kit"][*name].as_str().is_some_and(|id|id.starts_with("cut-")));
        }
    }else if let Some(c)=model::list(&r["captions"]).iter().find(|c|c["start_s"].as_f64().unwrap_or(0.)<=time&&time<c["end_s"].as_f64().unwrap_or(0.)){
        d.end(&clip(c["text"].as_str().unwrap_or(""),60),1378.,626.,14,GOLD);
    }
    for (j,(tool,title)) in [(Tool::Loop,"Loop"),(Tool::Copy,"Copy"),(Tool::RippleCut,"Ripple cut"),(Tool::Insert,"Insert"),
        (Tool::Duplicate,"Duplicate"),(Tool::Undo,"Undo"),(Tool::Redo,"Redo"),(Tool::Sample,"Save WAV")].into_iter().enumerate(){
        let x=22.+j as f64*171.;
        if silent&&tool==Tool::Sample{continue;}
        if s.edit.available(tool)&&(tool!=Tool::Sample||s.can_save()){
            button(d,Action::Range(tool),title,x,649.,160.,47.,if j==7{GOLD}else{JADE},tool==Tool::Loop&&s.edit.looping);
        }else{d.mid(title,x+80.,673.,14,"#646d7c");}
    }
}
