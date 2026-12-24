//! Project a 120 Hz take onto the framework's sample clock and the native Studio reel.
use super::{BTreeMap,Command,Options,Path,Result,Take,Value,blend,err,fs,json,run,tools};
use uzor_framework::production::{Timeline,RATE,instrument::strike};
use std::io::{BufWriter,Write};

pub(super) fn marks(score: &mut Value, take: &Take) -> Result<Timeline> {
    let n=|k:&str|score[k].as_u64().and_then(|v|u32::try_from(v).ok()).ok_or("invalid Studio transport");
    let time=Timeline::new(n("fps")?,n("bpm")?,n("bars")?,&[])?;
    if time.frames<take.frames || time.fps!=take.clock.fps() || take.clock.rate()!=RATE {
        return Err("Studio receipt and simulation clocks differ".into());
    }
    let mut keys=BTreeMap::new();
    for cue in score["cues"].as_array().ok_or("missing Studio markers")? {
        let frame=time.frame(cue["beat"].as_f64().ok_or("missing beat")?);
        keys.insert(frame,cue.clone());
    }
    for event in &take.cues {
        let frame=event.at.frame;
        let key=keys.entry(frame).or_insert_with(||json!({"beat":time.beat(frame)}));
        if key["objects"].is_null() {key["objects"]=json!([]);}
        key["objects"].as_array_mut().ok_or("marker conflict")?.push(json!(event.object));
    }
    score["cues"]=Value::Array(keys.into_values().collect());
    score["simulation"]=json!({"version":1,"clock":take.clock,"events":take.cues,
        "frames":take.frames,"outcome":take.outcome});
    Ok(time)
}

fn animation(take:&Take, pickups:usize) -> Value {
    let mut yaw=0.62_f64;
    let mut last_distance=0.;
    let mut hide=vec![u32::MAX;pickups];
    for e in &take.cues { if e.kind=="pickup" { hide[e.index]=e.at.tick; } }
    let mut frames=vec![];
    for frame in 0..take.frames {
        let (tick,p)=take.frame(frame).unwrap();
        let [x,y,z]=p.position;
        let t=tick as f64/uzor_simulation::game::HZ as f64;
        let delta=p.forward.0.atan2(p.forward.1)-yaw;
        if tick>0 {yaw+=delta.sin().atan2(delta.cos())*(1.-(-24./take.clock.fps() as f64).exp());}
        let stride=((p.distance-last_distance)*take.clock.fps() as f64/4.).clamp(0.,1.);
        let wave=(p.distance*4.25).sin()*stride;
        last_distance=p.distance;
        let gems:Vec<_>=hide.iter().enumerate().map(|(i,&at)|json!([
            tick>=at, 0.685+0.08*(4.*t+i as f64).sin(), 0.6*(t*2.7+i as f64).sin()
        ])).collect();
        // A symmetric low-pass camera follows the physical path without foot bob.
        let mut focus=[0.;3];
        let mut weight=0.;
        for k in -24_i32..=24 {
            let at=(tick as i32+k).clamp(0,take.poses.len() as i32-1);
            let factor=(25-k.abs()) as f64;
            for (dst,sample) in focus.iter_mut().zip(take.poses[at as usize].position) { *dst+=sample*factor; }
            weight+=factor;
        }
        let [cx,cy,cz]=focus.map(|x|x/weight);
        let aim=[cx*0.94,-cz*0.92,0.52+cy*0.4];
        let eye=[aim[0]-1.12,aim[1]-6.45,aim[2]+4.96];
        frames.push(json!({"tick":tick,"root":[x,-z,y+0.041*wave.abs()],"yaw":yaw,
            "step":0.54*wave,"scarf":[-0.3*stride+(t*11.).sin()*0.19,(t*7.).sin()*0.15,0.],
            "gems":gems,"aim":aim,"eye":eye}));
    }
    json!({"fps":take.clock.fps(),"frames":frames})
}

pub(super) fn voices(take:&Take, samples:usize) -> Vec<[f32;2]> {
    let mut fx=vec![[0.;2];samples];
    for e in &take.cues {
        let at=e.at.sample as usize;
        let (note,color,decay,level)=match e.kind {
            "pickup" => ([72,76,79,84][e.index%4],0.21,0.72,0.95),
            "jump" => (67,0.52,0.33,0.51),
            "land" => (36,0.32,0.24,0.64),
            "touch"|"hit" => (32,0.95,0.58,1.),
            "exit" => (84,0.22,0.85,1.),
            "timeout" => (41,0.54,0.56,0.8),
            _=>continue,
        };
        strike(&mut fx[at..],note,color,decay,level);
    }
    fx
}

fn tracks(root:&Path,time:&Timeline,take:&Take) -> Result<()> {
    fs::create_dir(root).map_err(err)?;
    let n=time.samples();
    for (i,key) in ["drums","bass","chords","lead","fx"].iter().enumerate() {
        let mut data=if i==4 {voices(take,n as usize)} else {vec![[0.;2];n as usize]};
        if i!=4 {
            for j in 0..time.beats*2 {
                let base=[48,45,41,43][(j/8%4) as usize];
                let at=time.sample(j as f64*0.5) as usize;
                match i {
                    0 if j%2==0 => strike(&mut data[at..],29,0.78,0.28,0.31),
                    1 if j%2==0 => strike(&mut data[at..],base-12,0.12,0.75,0.56),
                    2 if j%4==0 => for note in [base,base+7,base+12] {strike(&mut data[at..],note,0.16,0.99,0.23);},
                    3 if j%2==1 => strike(&mut data[at..],[64,67,72,67,64,62,60,55][(j/2%8) as usize],0.21,0.61,0.31),
                    _=>{}
                }
            }
        }
        let mut out=BufWriter::new(fs::File::create_new(root.join(format!("{key}.wav"))).map_err(err)?);
        out.write_all(b"RIFF").map_err(err)?;
        out.write_all(&(36+n*8).to_le_bytes()).map_err(err)?;
        out.write_all(b"WAVEfmt \x10\0\0\0\x03\0\x02\0").map_err(err)?;
        out.write_all(&RATE.to_le_bytes()).map_err(err)?;
        out.write_all(&(RATE*8).to_le_bytes()).map_err(err)?;
        out.write_all(b"\x08\0\x20\0data").map_err(err)?;
        out.write_all(&(n*8).to_le_bytes()).map_err(err)?;
        for pair in data { for sample in pair { out.write_all(&sample.to_le_bytes()).map_err(err)?; } }
        out.flush().map_err(err)?;
    }
    Ok(())
}

pub fn cut(src:&Path,root:&Path,opts:Options)->Result<()> {
    let blender=opts.exe("--blender")?;
    let studio=opts.exe("--studio")?;
    let level:super::assets::Level=tools::read(&src.join("game/level.json"))?;
    level.validate()?;
    let info: Value=tools::read(&src.join("scene.json"))?;
    let fps=info["clock"]["fps"].as_u64().ok_or("missing scene rate")? as u32;
    let route=opts.route(Some(&src.join("game/route.json")))?;
    let take=Take::record(&level.course,&route,opts.clock(fps)?)?;
    let stage=src.join("Lagoon.blend");
    if !stage.is_file() {return Err("pack with --blender first".into());}
    fs::create_dir(root).map_err(err)?;
    for folder in ["tools","pictures","take"] {fs::create_dir(root.join(folder)).map_err(err)?;}
    tools::dump(root,"route.json",&json!(route))?;
    tools::dump(root,"animation.json",&animation(&take,level.course.pickups.len()))?;
    blend(blender,Some(&stage),root,"take",include_str!("../uzor-grove/production/take.py"),&[root])?;
    let fps=take.clock.fps();
    run(Command::new("ffmpeg").args(["-nostdin","-v","error","-n","-framerate",&fps.to_string(),
        "-start_number","1","-i","pictures/%04d.png","-c:v","libx264","-pix_fmt","yuv420p",
        "-crf","15","-threads","4","take/source.mov"]),root,"encode")?;
    tools::dump(&root.join("take"),"take.json",&json!({"media":{
        "width":960,"height":540,"frames":take.frames,"fps":fps,"end":"complete"}}))?;
    let reel=root.join("reel");
    run(Command::new(studio).arg("--assemble").arg(&reel).arg(root.join("take")),root,"assemble")?;
    let mut score: Value=tools::read(&reel.join("score.json"))?;
    let time=marks(&mut score,&take)?;
    tracks(&root.join("stems"),&time,&take)?;
    tools::dump(root,"score.json",&score)?;
    run(Command::new(studio).args(["--quiet","--score","score.json","--reel","reel",
        "--stems","stems","--movie","preview","0",&time.frames.to_string()]),root,"studio")?;
    if !root.join("preview/studio.mp4").is_file() { return Err("no Studio preview".into()); }
    println!("{}",json!({"studio":root,"frames":time.frames,"take":take.frames,"cues":take.cues}));
    Ok(())
}
