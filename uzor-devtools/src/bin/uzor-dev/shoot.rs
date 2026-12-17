//! An explicit, local directing pass. A finished take contains pixels and
//! numeric timing, never an executable copy of the input script.
use super::{json, Value, Path, Duration, Instant};
use super::super::video;
use std::fs;

pub(crate) const USAGE:&str="uzor-dev --app DIR --pid PID shoot hwnd=N plan=@shots.json [window=N] -o NEW_DIR";

fn validate(plan:&Value)->Result<(u32,u32),String>{
    let fps=plan["fps"].as_u64().filter(|v|(1..=60).contains(v) && 48000%*v==0).ok_or("bad project rate")?;
    let frames=plan["frames"].as_u64().filter(|v|*v>0 && *v<=fps*180).ok_or("bad frame count")?;
    let events=plan["events"].as_array().filter(|v|v.len()<=1024).ok_or("bad event list")?;
    let mut prev=0;
    for event in events {
        let f=event["frame"].as_u64().filter(|v|*v>=prev && *v<frames).ok_or("invalid event frame")?;
        prev=f;
        match event["op"].as_str(){
            Some("click"|"move"|"scroll")=>{
                let named=event["id"].as_str().is_some_and(|s|!s.trim().is_empty());
                let point=event["x"].is_number()&&event["y"].is_number();
                if named==point {return Err("select one target".into());}
                for key in ["hold_ms","move_ms","after_ms"] {super::millis(event,key,0)?;}
                if event["op"]=="scroll" {super::number(event,"dy")?;}
            }
            Some("type")=>{
                event["text"].as_str().filter(|s|s.len()<=1024&&!s.chars().any(char::is_control))
                    .ok_or("expected single-line text")?;
            }
            Some("mark")=>{}
            _=>return Err("unsupported take action".into()),
        }
        if let Some(fields)=event.get("expect"){
            if !fields.as_object().is_some_and(|o|o.keys().all(|k|k.starts_with('/'))){
                return Err("expect needs JSON pointers".into());
            }
        }
    }
    Ok((fps as u32,frames as u32))
}

fn at(start: Instant, fps:u32)->u64 {
    (start.elapsed().as_nanos()*fps as u128/1_000_000_000) as u64
}

pub(crate) fn run(pid:u32, args:Value, out:Option<&Path>,
    rpc:impl FnMut(&str,Value)->Result<Value,String>)->Result<(),String>{
    let plan=&args["plan"];
    let (fps,frames)=validate(plan)?;
    let dir=out.ok_or(USAGE)?;
    let hwnd=args["hwnd"].as_u64().filter(|v|*v>0).ok_or(USAGE)?;
    let visible=plan.get("cursor").map_or(Some(false),Value::as_bool).ok_or("invalid cursor switch")?;
    let mut config=json!({"visible":visible});
    if let Some(w)=args.get("window"){config["window"]=w.clone();}
    let file_error=|e:std::io::Error|e.to_string();
    fs::create_dir(dir).map_err(file_error)?;
    super::with_window(pid,config,Some(&dir.join("pointer.jsonl")),rpc,|session,rpc|{
        let stop=dir.join("stop");
        let mov=dir.join("source.mov");
        let capture=json!({"fps":fps,"hwnd":hwnd,"stop_file":stop});
        let (tx,rx)=std::sync::mpsc::channel();
        let recording=std::thread::spawn(move||video::shoot(pid,capture,mov,frames,tx));
        let mut marks=Vec::new();
        let directed=(||->Result<(),String>{
            let start=rx.recv().map_err(|_|"capture did not start")?;
            for (index,event) in plan["events"].as_array().unwrap().iter().enumerate(){
                let due=event["frame"].as_u64().unwrap();
                std::thread::sleep(Duration::from_secs_f64(due as f64/fps as f64).saturating_sub(start.elapsed()));
                let frame=at(start,fps);
                if recording.is_finished()||frame>=frames as u64 {return Err("capture ended before next action".into());}
                match event["op"].as_str().unwrap(){
                    "mark"=>{}
                    "type"=>{rpc("type",json!({"window":session.window,"text":event["text"]}))?;}
                    _=>{session.step(rpc,event.clone()).map_err(|e|format!("event {index}: {e}"))?;}
                }
                if let Some(fields)=event["expect"].as_object(){
                    let state=rpc("state",json!({}))?;
                    for (key,value) in fields {
                        if state.pointer(key)!=Some(value){return Err(format!("event {index}: {key} mismatch"));}
                    }
                }
                let done=at(start,fps);
                if done>=frames as u64 {return Err(format!("event {index} overran the take"));}
                marks.push(json!({"index":index,"planned":due,"start":frame,"done":done,"sample":done*48000/fps as u64}));
            }
            Ok(())
        })();
        if directed.is_err(){let _=fs::File::create_new(&stop);}
        let media=recording.join().map_err(|_|"recorder stopped")??;
        directed?;
        if media["frames"]!=frames || media["end"]!="complete" {return Err("incomplete take".into());}
        let result=json!({"media":media,"marks":marks,"window":session.window});
        fs::write(dir.join("take.json"),serde_json::to_vec_pretty(&result).unwrap()).map_err(file_error)?;
        println!("{}",json!({"ok":true,"result":result}));
        Ok(())
    })
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn preflight_script_before_app_input(){
        let mut p=json!({"frames":90,"fps":30,"events":[
            {"frame":4,"op":"click","id":"panel"},{"frame":27,"op":"mark","expect":{"/view":"chart"}}]});
        assert_eq!(validate(&p).unwrap(),(30,90));
        p["events"][1]["frame"]=json!(2);
        assert!(validate(&p).is_err());
        p["events"][1]=json!({"frame":20,"op":"type","text":"line\n"});
        assert!(validate(&p).is_err());
        p["events"][1]=json!({"frame":20,"op":"raw"});
        assert!(validate(&p).is_err());
    }
}
