//! Build a first cut from completed Dev Control takes or local video files.
//! Only the launcher supplies paths. The saved score refers to logical names.
use super::{err, fs, json, model, music, read, reel, save, Path, PathBuf, Value};
use std::process::{Command, Stdio};

pub(super) fn tool(name: &str) -> Command {
    let mut cmd=Command::new(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.stdin(Stdio::null()).stderr(Stdio::inherit());
    cmd
}

struct Input {
    path: PathBuf,
    width: u32,
    height: u32,
    take: Option<(u32,u32)>,
}

fn inspect(path:&Path)->Result<Input,String>{
    let dir=path.is_dir();
    let movie=if dir {path.join("source.mov")} else {path.to_owned()};
    let file=std::path::absolute(movie.as_path()).map_err(err)?;
    if !file.is_file(){return Err("expected local video file".into());}
    let probe=tool("ffprobe").args(["-v","error","-protocol_whitelist","file","-select_streams","v:0",
        "-show_entries","stream=width,height,r_frame_rate","-of","json","-i"]).arg(&file).output().map_err(err)?;
    if !probe.status.success(){return Err(format!("cannot probe {}",movie.display()));}
    let info:Value=serde_json::from_slice(&probe.stdout).map_err(err)?;
    let stream=&info["streams"][0];
    let dimension=|key:&str|stream[key].as_u64().filter(|v|(1..=4096).contains(v))
        .map(|v|v as u32).ok_or("expected video dimensions up to 4096");
    let (width,height)=(dimension("width")?,dimension("height")?);
    let mut take=None;
    if dir {
        let receipt=read(&path.join("take.json"))?;
        let media=&receipt["media"];
        let fps=media["fps"].as_u64().filter(|f|(1..=60).contains(f)&&48000%*f==0).ok_or("bad take rate")?;
        let frames=media["frames"].as_u64().filter(|n|*n>0 && *n<=216000).ok_or("bad take duration")?;
        if media["end"]!="complete" || media["width"]!=width || media["height"]!=height ||
            stream["r_frame_rate"]!=format!("{fps}/1") {
            return Err(format!("recording does not match {}",path.display()));
        }
        take=Some((fps as u32,frames as u32));
    }
    Ok(Input{path:file,width,height,take})
}

fn decode(input:&Input,file:&Path,fps:u32,remaining:u32)->Result<u32,String>{
    let mut cmd=tool("ffmpeg");
    cmd.args(["-v","error","-nostdin","-n","-xerror","-protocol_whitelist","file","-noautorotate","-i"])
        .arg(&input.path).args(["-map","0:v:0"]);
    if input.take.is_none(){cmd.args(["-vf",&format!("fps={fps}")]);}
    let status=cmd.args(["-frames:v",&(remaining+1).to_string(),"-fps_mode","passthrough",
        "-pix_fmt","rgba","-f","rawvideo"]).arg(file).stdout(Stdio::null()).status().map_err(err)?;
    let size=fs::metadata(file).map_err(err)?.len();
    let stride=input.width as u64*input.height as u64*4;
    let frames=size/stride;
    if !status.success()||size%stride!=0||frames==0||frames>remaining as u64||
        input.take.is_some_and(|(_,n)|n as u64!=frames){
        return Err(format!("invalid length or incomplete decode at {}",input.path.display()));
    }
    Ok(frames as u32)
}

fn rough_cut(fps:u32,sources:&[(u32,u32,u32)])->Result<Value,String>{
    let mut score=json!({"version":1,"width":1920,"height":1080,"fps":fps,"seed":1,
        "performance":{"events":[],"objects":[]},"film":{"paper":"#0a0c12","sources":{},"clips":[]}});
    music::cycle(&mut score);
    let mut cursor:u32=0;
    for (i,&(w,h,n)) in sources.iter().enumerate(){
        let id=format!("take_{:02}",i+1);
        let width=(1080.*w as f64/h as f64).min(1920.);
        score["film"]["sources"][&id]=json!({"width":w,"height":h,"frames":n});
        score["film"]["clips"].as_array_mut().unwrap().push(json!({
            "id":id,"track":0,"span":[cursor,cursor+n],"source":id,
            "range":[0,n-1],"keys":[[0,960,540,width,1]]
        }));
        cursor+=n;
    }
    // Never stretch the takes to fill a bar. Hold the final image separately.
    let seconds=if cursor<=128*fps{2}else{3};
    score["bpm"]=json!(240/seconds);
    score["bars"]=json!(cursor.div_ceil(fps*seconds));
    let clock=model::clock(&score)?;
    if cursor<clock.frames{
        let clips=score["film"]["clips"].as_array_mut().unwrap();
        let mut tail=clips.last().ok_or("empty edit")?.clone();
        tail["id"]=json!("hold");
        tail["span"]=json!([cursor,clock.frames]);
        tail["range"][0]=tail["range"][1].clone();
        clips.push(tail);
    }
    score["cues"]=Value::Array(score["film"]["clips"].as_array().unwrap().iter().map(|clip|{
        json!({"beat":clock.beat(clip["span"][0].as_u64().unwrap() as u32)})
    }).collect());
    reel::compile(&score,clock.frames)?;
    Ok(score)
}

pub(super) fn assemble(out:&Path,paths:&[PathBuf])->Result<(),String>{
    if paths.is_empty() || paths.len()>32{return Err("expected 1 to 32 take folders or movies".into());}
    let inputs=paths.iter().map(|p|inspect(p)).collect::<Result<Vec<_>,_>>()?;
    let fps=inputs.iter().find_map(|s|s.take.map(|t|t.0)).unwrap_or(30);
    if inputs.iter().any(|s|s.take.is_some_and(|(rate,_)|rate!=fps)){
        return Err("use a common take rate, or pass source.mov for rate conversion".into());
    }
    fs::create_dir(out).map_err(err)?;
    let mut remaining=216000;
    let mut sources=vec![];
    for (i,input) in inputs.iter().enumerate(){
        let file=out.join(format!("take_{:02}.rgba",i+1));
        let n=decode(input,&file,fps,remaining)?;
        sources.push((input.width,input.height,n));
        remaining-=n;
    }
    let score=rough_cut(fps,&sources)?;
    save(out.join("score.json"),&serde_json::to_vec_pretty(&score).map_err(err)?)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn assembly_preserves_cut_frames_and_pads_only_the_tail(){
        let score=rough_cut(30,&[(1100,740,212),(100,200,202)]).unwrap();
        let t=model::clock(&score).unwrap();
        assert_eq!(t.frames,420);
        let edit=reel::compile(&score,t.frames).unwrap();
        for (frame,id,src) in [(0,"take_01",0),(211,"take_01",211),(212,"take_02",0),
            (413,"take_02",201),(414,"hold",201),(419,"hold",201)]{
            let v=edit.visible(frame);
            assert_eq!(v.len(),1);
            assert_eq!((v[0].0.id.as_str(),v[0].1.source_frame),(id,src));
        }
        let full=rough_cut(24,&[(1920,1080,180*24)]).unwrap();
        assert_eq!(full["film"]["clips"].as_array().unwrap().len(),1);
        let longer=rough_cut(24,&[(1920,1080,210*24)]).unwrap();
        assert_eq!(model::clock(&longer).unwrap().frames,210*24);
    }
}
