//! Offline ingest. Only the local launcher can choose a media file. The
//! resulting score and its five parts use normal Studio editing and playback.
use super::{assemble::tool,err,fs,json,model,save,Path,Studio,Value,Write,CHANNELS,TRACKS};
use uzor_framework::production::{RATE,Timeline,transcribe::{self,Analysis}};

#[path="tonality.rs"]
mod tonality;

pub(super) fn part(dir:&Path,name:&str,pcm:&[[f32;2]],length:u32)->Result<(),String>{
    let f=std::fs::File::create_new(dir.join(format!("{name}.wav"))).map_err(err)?;
    let mut out=std::io::BufWriter::new(f);
    let mut head=Vec::with_capacity(44);
    head.extend(b"RIFF");
    head.extend((length*8+36).to_le_bytes());
    head.extend(b"WAVEfmt ");
    head.extend(16u32.to_le_bytes());
    head.extend([3,0,2,0]);
    head.extend(RATE.to_le_bytes());
    head.extend((8*RATE).to_le_bytes());
    head.extend([8,0,32,0]);
    head.extend(b"data");
    head.extend((8*length).to_le_bytes());
    out.write_all(&head).map_err(err)?;
    for v in pcm.iter().chain(std::iter::repeat(&[0.,0.])).take(length as usize){
        for x in v{out.write_all(&x.to_le_bytes()).map_err(err)?;}
    }
    out.flush().map_err(err)
}

fn delta(bytes:&mut Vec<u8>,n:u32){
    let high=31-n.leading_zeros().min(31);
    for i in (0..=high/7).rev(){bytes.push(((n>>(7*i))&127) as u8 | if i>0{128}else{0});}
}

// Format 0. Preserve simultaneous events, separate percussion and melody
// on channels 10 and 1, and give every note a matching release.
fn midi(a:&Analysis)->Vec<u8>{
    let mut body=vec![0,255,81,3];
    body.extend_from_slice(&(60_000_000u32/a.bpm).to_be_bytes()[1..]);
    let mut last=0;
    for (i,p) in a.steps.iter().enumerate(){
        let mut notes=Vec::new();
        // The fourth row marks tonal attacks. Never turn those into cymbals.
        for (k,key) in [36,39,42].into_iter().enumerate(){
            let v=p.velocity[k];
            if v!=0{notes.push((9,key,if v==2{116}else{82}));}
        }
        if let Some(key)=p.pitch{notes.push((0,key,84));}
        for (on,at) in [(true,i as u32*120),(false,i as u32*120+108)]{
            for &(channel,key,velocity) in &notes{
                delta(&mut body,at-last);
                last=at;
                body.extend([if on{0x90|channel}else{0x80|channel},key,if on{velocity}else{0}]);
            }
        }
    }
    delta(&mut body,a.steps.len() as u32*120-last);
    body.extend([255,47,0]);
    let mut file=b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0MTrk".to_vec();
    file.extend((body.len() as u32).to_be_bytes());
    file.extend(body);
    file
}

fn score(a:&Analysis,source:u32,length:u32,residual:f32)->Result<Value,String>{
    let bars=(length as u64*a.bpm as u64).div_ceil(240*RATE as u64).max(1) as u32;
    // The dry source must cover the final partial picture frame too.
    let bars=if Timeline::new(30,a.bpm,bars,&[])?.samples()<length{bars+1}else{bars};
    let mut events=vec![];
    let mut program=json!({});
    let mut previous=std::array::from_fn::<_,4,_>(|_|String::new());
    for (i,bar) in a.steps.chunks(16).enumerate(){
        for (k,key) in TRACKS.iter().enumerate(){
            let cells:String=(0..16).map(|j|match bar.get(j).map_or(0,|p|p.velocity[k]){
                1=>'x',2=>'X',_=>'.'
            }).collect();
            let expr=format!("mask({cells})");
            if i==0{program[*key]=json!(expr);}
            else if previous[k]!=expr{
                events.push(json!({"beat":i*4,"action":"pattern","key":key,"value":expr}));
            }
            previous[k]=expr;
        }
    }
    let steps=a.steps.iter().map(|p|json!({"sample":p.sample,"pitch":p.pitch,"levels":p.levels,"velocity":p.velocity})).collect::<Vec<_>>();
    Ok(json!({"version":1,"bars":bars,"bpm":a.bpm,"fps":30,"master":"linear",
        "durationSamples":length,"desk":{"start":"desk/analysis","ripple":true},
        "performance":{"program":program,"events":events,"objects":[]},
        "transcription":{"method":"estimated","rate":RATE,"bpm":a.bpm,"confidence":a.confidence,
            "sourceSamples":source,"residualPeak":residual,"attacks":a.attacks,"steps":steps},
        "stage":{"children":[
            {"id":"analysis","box":[0.,0.,1.,1.],"feed":"desk/analysis"}
        ]}}))
}

impl Studio{
    /// Decode the first audio stream and optional picture into a new workspace.
    pub fn analyze(out:&Path,media:&Path,bpm:Option<u32>)->Result<(),String>{
        if out.exists(){return Err("analysis needs a new directory".into());}
        if bpm.is_some_and(|b|!(40..=240).contains(&b)){return Err("expected 40 to 240 BPM".into());}
        let input=std::path::absolute(media).map_err(err)?;
        if !input.is_file(){return Err("expected a local audio or video file".into());}
        let probe=tool("ffprobe").args(["-v","error","-protocol_whitelist","file","-show_entries",
            "stream=codec_type,width,height:stream_disposition=attached_pic:format=duration","-of","json","-i"])
            .arg(&input).output().map_err(err)?;
        if !probe.status.success(){return Err("cannot probe input".into());}
        let info:Value=serde_json::from_slice(&probe.stdout).map_err(err)?;
        let video=model::list(&info["streams"]).iter().position(|v|
            v["codec_type"]=="video" && v["disposition"]["attached_pic"]!=1);
        // Keep the entire analysis and its output within the offline PCM
        // working set. Read one extra sample to reject a truncated import.
        let max=24_000_000usize;
        let output=tool("ffmpeg").args(["-nostdin","-v","error","-xerror","-protocol_whitelist","file",
            "-copyts","-start_at_zero","-i"]).arg(&input).args(["-map","0:a:0","-af",
            &format!("aresample=48000:async=1:first_pts=0,atrim=end_sample={}",max+1),
            "-ac","2","-ar","48000","-f","f32le","pipe:1"]).output().map_err(err)?;
        if !output.status.success()||output.stdout.is_empty(){return Err("no decodable audio stream".into());}
        if output.stdout.len()>max*8{return Err("analysis exceeds offline memory budget".into());}
        let pcm:Vec<[f32;2]>=output.stdout.chunks_exact(8).map(|p|
            [f32::from_le_bytes(p[..4].try_into().unwrap()),f32::from_le_bytes(p[4..].try_into().unwrap())]).collect();
        drop(output);
        let mut a=transcribe::analyze(&pcm,bpm)?;
        let mut residual=0f32;
        for (i,p) in pcm.iter().enumerate(){
            for c in 0..2{
                let sum:f32=a.parts.iter().map(|v|v[i][c]).sum();
                residual=residual.max((sum-p[c]).abs());
            }
        }
        let source=pcm.len() as u32;
        drop(pcm);
        let mut length=source;
        fs::create_dir(out).map_err(err)?;
        let mut film=None;
        if let Some(track)=video{
            // A letterboxed proxy keeps source orientation and bounds disk
            // usage for longer interviews. Ignore album cover art.
            let (w,h)=if source>90*RATE{(384,216)}else{(768,432)};
            let vf=format!("fps=30:start_time=0,scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2");
            let file=out.join("source.rgba");
            let ok=tool("ffmpeg").args(["-nostdin","-n","-v","error","-xerror","-protocol_whitelist","file",
                "-copyts","-start_at_zero","-i"]).arg(&input).args(["-map",&format!("0:{track}"),"-vf",&vf,
                "-frames:v",&(max/1600+1).to_string(),"-pix_fmt","rgba","-f","rawvideo"])
                .arg(&file).stdout(std::process::Stdio::null()).status().map_err(err)?;
            let bytes=fs::metadata(&file).map_err(err)?.len();
            let stride=w as u64*h as u64*4;
            if !ok.success()||bytes==0||bytes%stride!=0||bytes/stride>(max/1600) as u64{return Err("invalid or oversized preview".into());}
            let frames=(bytes/stride) as u32;
            length=source.max(frames*1600);
            film=Some(json!({"paper":"#0b0c11","sources":{"source":{"width":w,"height":h,"frames":frames}},
                "clips":[{"id":"picture","source":"source","track":0,"span":[0,frames],"range":[0,frames-1],"keys":[[0,960,540,1920,1]]}]}));
        }
        let mut project=score(&a,source,length,residual)?;
        let lanes=model::analysis_lanes(&project);
        let pulses=a.steps.iter().filter(|s|s.velocity[..3].iter().any(|&v|v>0)).count();
        let percussion=lanes.contains(&0);
        if !percussion{
            // Retain original onsets and additive audio for review and unity reconstruction.
            for step in &mut a.steps{step.velocity[..3].fill(0);}
            project=score(&a,source,length,residual)?;
        }
        project["transcription"]["evidence"]=json!({"drumStepsBeforeFilter":pulses,
            "percussion":percussion,"identifiedInstruments":false,"pitched":a.steps.iter().any(|s|s.pitch.is_some()),
            "channels":lanes.iter().map(|&k|CHANNELS[k]).collect::<Vec<_>>()});
        if let Some(k)=lanes.first(){project["desk"]["channel"]=json!(k);}
        let tempo=if bpm.is_some(){"fixed"}else{model::tempo_source(&project)};
        let scan=&mut project["transcription"];
        scan["gridBpm"]=json!(a.bpm);
        scan["tempoSource"]=json!(tempo);
        if tempo=="unresolved"{scan["bpm"]=Value::Null;}
        scan["key"]=tonality::estimate(a.steps.iter().filter_map(|s|s.pitch));
        scan["pitchModel"]=json!("one_dominant_pitch_per_sixteenth");
        scan["stemModel"]=json!("additive_estimates");
        if let Some(film)=film{project["film"]=film;}
        let clock=model::clock(&project)?;
        if video.is_some(){super::reel::compile(&project,clock.frames)?;}
        let n=model::source_clock(&project)?.samples();
        for (i,k) in CHANNELS.iter().enumerate(){part(out,k,&a.parts[i],n)?;}
        if percussion||a.steps.iter().any(|s|s.pitch.is_some()){
            save(out.join("sequence.mid"),&midi(&a))?;
        }
        let data=serde_json::to_vec(&project).map_err(err)?;
        if data.len()>8*1024*1024{return Err("analysis exceeds score capacity".into());}
        save(out.join("score.json"),&data)?;
        println!("{}",json!({"bpm":project["transcription"]["bpm"],"gridBpm":a.bpm,"tempoSource":tempo,"steps":a.steps.len(),"attacks":a.attacks.len(),"samples":source,
            "video":video.is_some(),"peakResidual":residual,"confidence":a.confidence}));
        Ok(())
    }

    pub(super) fn analysis_query(&self,p:&Value)->Result<Value,String>{
        let source=model::source_only(&self.score);
        let channels=model::analysis_channels(&self.score);
        let data=if source{&Value::Null}else{&self.score["transcription"]};
        let tempo=model::tempo_source(&self.score);
        let bpm=match tempo{
            "fixed"|"estimated"=>data.get("bpm").unwrap_or(&self.score["bpm"]),
            "project"=>&self.score["bpm"],
            _=>&Value::Null,
        };
        let steps=if channels.is_empty(){&[][..]}else{model::list(&data["steps"])};
        let start=p.get("offset").map(|v|v.as_u64().filter(|n|*n<=steps.len() as u64)
            .ok_or("offset outside source")).transpose()?.unwrap_or(0) as usize;
        let limit=p.get("limit").map(|v|v.as_u64().filter(|n|(1..=512).contains(n))
            .ok_or("limit must be 1..512")).transpose()?.unwrap_or(64) as usize;
        let end=steps.len().min(start+limit);
        let edge=|i:usize|steps.get(i).and_then(|v|v["sample"].as_u64()).unwrap_or(u64::MAX);
        let attacks:Vec<_>=model::list(&data["attacks"]).iter()
            .filter_map(Value::as_u64).filter(|n|*n>=edge(start)&&*n<edge(end)).collect();
        let hop=self.time.hop();
        let notes=(start..end).map(|i|model::pitch(&self.score,i)).collect::<Vec<_>>();
        let sample=self.sample() as u32;
        let lanes=model::analysis_lanes(&self.score);
        let levels=self.mix.levels[self.frame as usize];
        let meters=lanes.iter().map(|&k|levels[k]).collect::<Vec<_>>();
        let map:Vec<_>=lanes.into_iter().map(|k|{
            super::arrange::sample_segments(&self.score,k,&self.time).into_iter()
                .find(|row|row[0]<=sample&&sample<row[1]).map(|[a,_,src]|src+(sample-a))
        }).collect();
        Ok(json!({"revision":self.revision,"frame":self.frame,"sample":sample,"rate":RATE,
            "mode":self.score["review"].get("mode").and_then(Value::as_str).unwrap_or(if data["method"]=="estimated"{"music"}else{"project"}),
            "bpm":bpm,"gridBpm":self.score["bpm"],"tempoSource":tempo,"key":data["key"],
            "channels":channels,"sourceSamplesByLane":map,"estimates":data["method"]=="estimated"&&!channels.is_empty(),
            "method":if source{json!(tempo)}else{data["method"].clone()},
            "pitchModel":data["pitchModel"],"stemModel":data["stemModel"],"evidence":data["evidence"],
            "sourceSamples":data["sourceSamples"],"confidence":data["confidence"],"residualPeak":data["residualPeak"],
            "total":steps.len(),"offset":start,"steps":&steps[start..end],"attacks":attacks,
            "pitches":notes,"rescore":self.score["rescore"]==true,"redrum":self.score["redrum"]==true,
            "meters":meters,"spectrum":self.mix.spectrum(self.frame,hop),
            "wave":self.mix.scope(self.frame,hop).as_slice()}))
    }
}
