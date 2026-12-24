//! Write three independent, seekable, straight-alpha sources for Studio's film editor.
use crate::{Desk,Draw,Path,Rect,Result,Value,err,fs,json,model,view,race::{Bike,Run,END,BPM}};
use crate::simulation_frame::Frame;
use uzor::render::Painter;
use uzor_framework::production::{Timeline,RATE,edit::Film,instrument::strike};
use std::io::{BufWriter,Write};

fn bytes(path:&Path,data:&[u8])->Result<()> {
    fs::File::create_new(path).map_err(err)?.write_all(data).map_err(err)
}
fn save(path:&Path,v:&Value)->Result<()> {bytes(path,&serde_json::to_vec_pretty(v).map_err(err)?)}

pub fn still(d:&Desk,path:&Path)->Result<()> {
    let mut surface=Frame::new(1280,720);
    surface.paint(|c| { d.draw(c,Rect::new(0.,0.,1280.,720.)); })?;
    bytes(path,&surface.png()?)
}

fn score(run:&Run,t:&Timeline)->Result<Value>{
    let end=run.replay(END);
    let mut clips=vec![];
    let mut sources=json!({});
    let mut keys=vec![];
    let mut b=Bike::new(run);
    for f in 0..t.frames{
        while b.tick<f*4 {b.step(run);}
        keys.push(json!([f,view::X*1.5,(view::Y-b.y*view::UNIT-view::ANCHOR)*1.5,view::WIDTH*1.5,1.]));
    }
    for (i,(id,w,h,path)) in [("city",768,432,json!([[0,960,540,1920,1]])),
        ("courier",304,304,json!(keys)),("meter",398,68,json!([[0,1561.5,93,597,1]]))].into_iter().enumerate(){
        sources[id]=json!({"width":w,"height":h,"frames":t.frames});
        clips.push(json!({"id":id,"track":i,"source":id,"span":[0,t.frames],"range":[0,t.frames-1],"keys":path}));
    }
    let mut cues=vec![json!({"beat":0.0})];
    let mut prev=0;
    for &(tick,_,_) in &end.events {
        let f=tick.div_ceil(4);
        if f>prev {cues.push(json!({"beat":t.beat(f)}));prev=f;}
    }
    let result=json!({"version":1,"width":1920,"height":1080,"fps":30,"bpm":BPM,"bars":6,
        "seed":840174,"performance":{"events":[],"objects":[]},"cues":cues,
        "film":{"paper":"#0b0c1e","sources":sources,"clips":clips},
        "simulation":{"version":1,"hz":120,"run":run,"events":end.cues(),"won":end.won()}});
    let film:Film=serde_json::from_value(result["film"].clone()).map_err(err)?;
    film.validate(t.frames)?;
    Ok(result)
}

fn audio(src:&Path,root:&Path,t:&Timeline,end:&Bike)->Result<()> {
    let parts=root.join("stems");
    fs::create_dir(&parts).map_err(err)?;
    for track in ["drums","bass","chords","lead","fx"] {
        let file=format!("{track}.wav");
        let p=src.join("Parts").join(&file);
        if fs::metadata(&p).map_err(err)?.len()!=44+8*u64::from(t.samples()){
            return Err("expected the six-bar VOLT composition".into());
        }
        let mut data=fs::read(&p).map_err(err)?;
        if data.len()!=44+8*t.samples() as usize || data[20..24]!=[3,0,2,0] || data[24..28]!=RATE.to_le_bytes() ||
            &data[36..40]!=b"data" {
            return Err("expected 48 kHz float stereo stems".into());
        }
        if track=="fx" {
            let mut wet=vec![[0.;2];t.samples() as usize];
            for &(tick,kind,i) in &end.events{
                let (note,modulation,tail)=match kind{
                    "jump"|"ramp"=>(66,0.27,0.39),
                    "land"=>(30,0.77,0.23),
                    "pickup"=>([78,81,85][i],0.31,0.8),
                    "hit"=>(33,0.98,0.78),
                    "exit"=>(90,0.45,0.43),
                    _=>continue,
                };
                strike(&mut wet[(tick*(RATE/120)) as usize..],note,modulation,tail,0.93);
            }
            for (p,v) in data[44..].chunks_exact_mut(4).zip(wet.into_iter().flatten()) {
                let dry=f32::from_le_bytes((&*p).try_into().unwrap());
                p.copy_from_slice(&(dry+v).to_le_bytes());
            }
        }
        bytes(&parts.join(file),&data)?;
    }
    Ok(())
}

pub fn write(d:&Desk,root:&Path,music:Option<&Path>)->Result<()> {
    let t=Timeline::new(30,BPM,6,&[])?;
    let result=score(&d.run,&t)?;
    fs::create_dir(root).map_err(err)?;
    let reel=root.join("reel");
    fs::create_dir(&reel).map_err(err)?;
    let stream=|id:&str|fs::File::create_new(reel.join(format!("{id}.rgba"))).map(BufWriter::new).map_err(err);
    let (mut city,mut courier,mut meter)=(stream("city")?,stream("courier")?,stream("meter")?);
    let mut b=Bike::new(&d.run);
    let mut poses=vec![];
    if let Some(src)=music {audio(src,root,&t,&d.run.replay(END))?;}
    bytes(&root.join("Courier.glb"),&model::glb()?)?;
    bytes(&root.join("Ride.glb"),&crate::animation::glb(&d.run)?)?;
    save(&root.join("ride.json"),&json!(d.run))?;
    let mut road=Frame::new(768,432);
    let mut rider=Frame::new(304,304);
    let mut panel=Frame::new(398,68);
    for f in 0..t.frames{
        while b.tick<f*4 {b.step(&d.run);}
        poses.push(json!({"frame":f,"tick":b.tick,"x":b.x,"y":b.y,"pitch":b.pitch,"cells":b.cells,"hits":b.hits}));
        city.write_all(road.paint(|c| {
            c.scale(0.6,0.6);
            d.art.road(&mut Draw{c,x:0.,y:0.,scale:0.6,hits:vec![],hot:None,geometry:None},&d.run,&b);
        })?).map_err(err)?;
        courier.write_all(rider.paint(|c| d.art.rider(c,&b,152.,152.))?).map_err(err)?;
        meter.write_all(panel.paint(|c| {
            view::meter(&mut Draw{c,x:0.,y:0.,scale:1.,hits:vec![],hot:None,geometry:None},&b,0.,0.);
        })?).map_err(err)?;
        if f==51 {
            for (key,image) in [("courier",&rider),("meter",&panel),("city",&road)] {
                bytes(&root.join(format!("{key}.png")),&image.png()?)?;
            }
        }
    }
    for mut out in [city,courier,meter] {out.flush().map_err(err)?;}
    save(&root.join("motion.json"),&json!(poses))?;
    save(&root.join("score.json"),&result)?;
    println!("{}",json!({"studio":root,"frames":t.frames,"won":b.won(),"events":b.cues()}));
    Ok(())
}

/// Optional interchange plates. The native editor reads the raw sources directly.
pub fn alpha(root:&Path)->Result<()> {
    use std::process::{Command,Stdio};
    for (name,size) in [("courier","304x304"),("meter","398x68")] {
        let dest=format!("{name}-alpha.mov");
        if root.join(&dest).is_file(){continue;}
        let mut cmd=Command::new("ffmpeg");
        #[cfg(windows)] {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let status=cmd.current_dir(root).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
            .args(["-nostdin","-v","error","-n","-f","rawvideo","-pix_fmt","rgba","-video_size",size,
                "-framerate","30","-i",&format!("reel/{name}.rgba"),"-c:v","qtrle","-pix_fmt","argb",
                "-threads","2",&dest]).status().map_err(err)?;
        if !status.success(){return Err(format!("cannot encode {dest}"));}
    }
    Ok(())
}

#[cfg(test)]
mod tests{
    use super::*;
    use uzor::render::ShapeHelpers;
    #[test]
    fn picture_keys_match_track_samples() {
        let t=Timeline::new(30,BPM,6,&[]).unwrap();
        let demo=Run::demo();
        let s=score(&demo,&t).unwrap();
        let film:Film=serde_json::from_value(s["film"].clone()).unwrap();
        assert_eq!(film.clips.len(),3);
        assert_eq!(film.clips[1].at(51).unwrap().source_frame,51);
        assert!(film.clips[1].at(51).unwrap().y<film.clips[1].at(0).unwrap().y-140.);
        assert_eq!(t.frames,248);
        assert_eq!(t.samples(),396800);
    }

    #[test]
    fn track_reuse_preserves_straight_alpha_and_clears_the_previous_frame() {
        let mut frame=Frame::new(8,8);
        let pixels=frame.paint(|c| {
            c.set_global_alpha(0.5);
            c.set_fill_color("#ff0000");
            c.fill_rect(0.,0.,8.,8.);
        }).unwrap();
        let ptr=pixels.as_ptr();
        assert_eq!(&pixels[36..39], &[255,0,0]);
        assert!((127..=128).contains(&pixels[39]));
        assert!(frame.png().unwrap().starts_with(b"\x89PNG\r\n\x1a\n"));
        let empty=frame.paint(|_| {}).unwrap();
        assert_eq!(empty.as_ptr(),ptr);
        assert!(empty.iter().all(|v| *v==0));
        let opaque=frame.paint(|c| {
            c.set_fill_color("#00ff00");
            c.fill_rect(0.,0.,8.,8.);
        }).unwrap();
        assert_eq!(&opaque[36..40], &[0,255,0,255]);
    }
}
