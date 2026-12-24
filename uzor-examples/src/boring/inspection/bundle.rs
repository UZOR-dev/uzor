//! Write immutable bundles. Evidence paths are local to the selected directory.
use super::*;
use base64::{Engine,engine::general_purpose::STANDARD};
use std::io::Write;
use wire::Session;

pub(super) fn matches_first(frame:&Value,first:&Value)->bool{
    if first["seq"]==0 {frame["seq"]==0}
    else {first["step_id"].is_string() && frame["step_id"]==first["step_id"]}
}

pub(super) fn write(path:&Path,data:&Value)->Result<(),String>{
    let f=fs::OpenOptions::new().create_new(true).write(true).open(path).map_err(err)?;
    let mut out=std::io::BufWriter::new(f);
    serde_json::to_writer_pretty(&mut out,data).map_err(err)?;
    out.flush().map_err(err)
}
pub(super) fn read(path:&Path)->Result<Value,String>{
    if fs::metadata(path).map_err(err)?.len()>64<<20 {return Err("document exceeds 64 MiB".into())}
    serde_json::from_slice(&fs::read(path).map_err(err)?).map_err(err)
}

pub(super) struct Image(pub Vec<u8>,pub u32,pub u32);
pub(super) fn decode(bytes:&[u8])->Result<Image,String>{
    let mut decoder=png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader=decoder.read_info().map_err(err)?;
    let info=reader.info();
    if u64::from(info.width)*u64::from(info.height)>16_777_216 {return Err("image too large".into())}
    let mut rgba=vec![0;reader.output_buffer_size()];
    let info=reader.next_frame(&mut rgba).map_err(err)?;
    match info.color_type {
        png::ColorType::Rgba=>{},
        png::ColorType::Rgb=>rgba=rgba.chunks_exact(3).flat_map(|p|[p[0],p[1],p[2],255]).collect(),
        _=>return Err("expected RGB or RGBA".into())
    }
    Ok(Image(rgba,info.width,info.height))
}
pub(super) fn read_image(dir:&Path,name:&str)->Result<Image,String>{
    if !name.ends_with(".png") || !Path::new(name).components().all(|c|matches!(c,std::path::Component::Normal(_))) {
        return Err("invalid frame path".into())
    }
    let file=dir.join(name).canonicalize().map_err(err)?;
    if !file.starts_with(dir.canonicalize().map_err(err)?) || fs::metadata(&file).map_err(err)?.len()>64<<20 {
        return Err("invalid image or size".into())
    }
    decode(&fs::read(file).map_err(err)?)
}

pub(super) fn export(s:&mut Session,c:&Value,guard:bool,dir:&Path)->Result<Value,String>{
    let n=array(&c["steps"]).len();
    let mut r=s.load(c,true)?;
    let mut frames=vec![];
    write(&dir.join("case.json"),c)?;
    for i in 0..=n{
        if i>0 {
            if guard {explore::permission(&r,&c["steps"][i-1])?;}
            r=s.request(json!({"op":"step","images":true}))?;
            wire::complete(&r)?;
        }
        let event=array(&r["events"]).last();
        let mut frame=json!({"seq":event.map_or(json!(0),|e|e["seq"].clone()),
            "t_ms":r["clocks"][0],"step_id":event.map_or(json!("initial"),|e|e["step_id"].clone()),
            "frame_id":r["pixels"]["frame_ids"]});
        for layer in ["a","b","hits","pixels"]{
            let bytes=STANDARD.decode(r["images"][layer].as_str().ok_or_else(||format!("missing {layer} image"))?).map_err(err)?;
            let Image(_,w,h)=decode(&bytes)?;
            if r["width"]!=w || r["height"]!=h {return Err("guest frame size mismatch".into())}
            let name=if i==n {format!("{layer}.png")}else{format!("{i:03}-{layer}.png")};
            fs::write(dir.join(&name),bytes).map_err(err)?;
            frame[layer]=json!(name);
        }
        frames.push(frame);
    }
    if r["position"]!=n || r["case_id"]!=c["id"] || !matches!(r["status"].as_str(),Some("pass"|"fail")){
        return Err("unconfirmed replay".into())
    }
    if guard {r["probes"]=explore::routes(s,&r)?;}
    r.as_object_mut().unwrap().remove("images");
    r["frames"]=json!(frames);
    r["frame_scope"]=json!("initial and completed v1 steps");
    write(&dir.join("report.json"),&r)?;
    Ok(r)
}

pub(super) fn save(s:&mut Session,c:&Value,guard:bool,dir:&Path,key:&str)->Result<Value,String>{
    fs::create_dir(dir.join(key)).map_err(err)?;
    let report=export(s,c,guard,&dir.join(key))?;
    let mut linked=report.clone();
    for frame in linked["frames"].as_array_mut().unwrap(){
        for layer in ["a","b","hits","pixels"]{
            frame[layer]=json!(format!("../{key}/{}",frame[layer].as_str().unwrap()));
        }
    }
    for (sub,data) in [("cases",c),("verified",&linked)]{
        fs::create_dir_all(dir.join(sub)).map_err(err)?;
        write(&dir.join(sub).join(format!("{key}.json")),data)?;
    }
    Ok(report)
}
