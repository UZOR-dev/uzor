//! Source-attributed shot lists and non-destructive edits to the real stage.
//! Captions are editorial metadata. A shot can change its renderer or effect
//! without losing its path, controls, soundtrack, or connected output.
use super::{Studio,deck,model};
use serde_json::{json,Value};
use uzor_framework::production::Timeline;

pub(super) const EDITS:[&str;6]=["jump","feed","fx","cut","later","form"];
pub(super) const FX:[&str;4]=["clean","crush","glitch","ascii"];
pub(super) const FIELDS:[&str;4]=["shape","finish","light","size"];
pub(super) const OPTIONS:[&[&str];4]=[
    &["knot","petal","prism","orbit","bow","curve"],
    &["pearl","ink","pixel","facets","satin"],
    &["lagoon","oxide","ice","violet","score"],
    &["hero","small","close"],
];
pub(super) const CUTS:[&str;12]=["desk/story/signal","desk/atelier/pads","desk/story/echo",
    "desk/atelier/synth","desk/story/tide","desk/art/morph","desk/art/scan","desk/live/code",
    "desk/live/dynamics","desk/art/road","desk/art/chrome3d","desk/form"];

// Each cut may override any subset of the project's material. Resolving
// from the frame keeps the shot local even after a roll edit or a seek.
fn value<'a>(score:&'a Value,row:Option<usize>,key:&str)->Option<&'a Value>{
    row.and_then(|i|score["stage"]["children"][i]["form"].get(key))
        .or_else(||score["form"].get(key))
}

fn read(score:&Value,row:Option<usize>,k:usize)->&str{
    value(score,row,FIELDS[k]).and_then(Value::as_str).unwrap_or(OPTIONS[k][0])
}

pub(super) fn setting(s:&Studio,k:usize)->&str{
    read(&s.score,active(s),k)
}

pub(super) fn local(s:&Studio)->Option<usize>{
    active(s).filter(|i|s.score["stage"]["children"][*i]["form"].is_object())
}

fn target(score:&mut Value,row:Option<usize>)->&mut Value{
    if let Some(i)=row{&mut score["stage"]["children"][i]["form"]}else{&mut score["form"]}
}

pub(super) type Anchor=[f64;4];
pub(super) const AXES:[&str;4]=["x","y","z","radius"];
pub(super) const DEFAULT:[Anchor;8]=[
    [0.,-0.42,0.12,0.16],[0.55,-0.83,0.36,0.17],[0.95,-0.35,0.06,0.15],
    [0.61,0.34,-0.32,0.11],[0.,0.93,0.16,0.09],[-0.61,0.34,0.32,0.11],
    [-0.95,-0.35,-0.06,0.17],[-0.55,-0.83,-0.36,0.19],
];

fn parse_path(v:&Value)->Result<Vec<Anchor>,String>{
    let list=v.as_array().filter(|l|(4..=32).contains(&l.len())).ok_or("expected 4..32 anchors")?;
    let mut path=Vec::with_capacity(list.len());
    for point in list{
        let p:Anchor=serde_json::from_value(point.clone()).map_err(|_|"expected [x,y,z,radius]")?;
        if !p[..3].iter().all(|c|(-1.0..=1.0).contains(c))||!(0.03..=0.30).contains(&p[3]){
            return Err("coordinates must be -1..1 and radius 0.03..0.30".into());
        }
        path.push(p);
    }
    for i in 0..path.len(){
        for n in 1..=2{
            let (a,b)=(path[i],path[(i+n)%path.len()]);
            if (a[0]-b[0]).hypot(a[1]-b[1])<0.015{return Err("indistinct curve anchors".into());}
        }
    }
    Ok(path)
}

pub(super) fn points(s:&Studio)->Vec<Anchor>{
    value(&s.score,active(s),"path").and_then(|v|parse_path(v).ok()).unwrap_or_else(||DEFAULT.to_vec())
}

pub(super) fn cursor(s:&Studio)->usize{
    s.deck.point.min(points(s).len()-1)
}

pub(super) fn axis(s:&Studio,k:usize)->f64{
    if let Some((super::Action::Deck(deck::Op::Axis(j)),x))=s.drag{
        if k==j{return x;}
    }
    let v=points(s)[cursor(s)][k];
    if k==3{(v-0.03)/0.27}else{(v+1.)/2.}
}

pub(super) fn preview(s:&Studio)->Vec<Anchor>{
    let mut path=points(s);
    if let Some((super::Action::Deck(deck::Op::Axis(k)),x))=s.drag{
        path[cursor(s)][k]=if k==3{0.03+0.27*x}else{2.*x-1.};
    }
    path
}

pub(super) fn set_path(score:&mut Value,row:Option<usize>,path:&Value)->Result<(),String>{
    let points=parse_path(path)?;
    let fields=target(score,row);
    fields["shape"]=json!("curve");
    fields["path"]=json!(points);
    Ok(())
}

pub(super) fn set_axis(s:&Studio,score:&mut Value,k:usize,param:Option<f64>)->Result<(),String>{
    let v=param.filter(|v|(0.0..=1.0).contains(v)).ok_or("expected normalized coordinate")?;
    let mut path=points(s);
    path[cursor(s)][k]=if k==3{0.03+0.27*v}else{2.*v-1.};
    set_path(score,local(s),&json!(path))
}

fn validate_fields(fields:&Value)->Result<(),String>{
    for (k,v) in fields.as_object().ok_or("expected form settings")?{
        if k=="path"{parse_path(v)?;continue;}
        let i=FIELDS.iter().position(|&n|n==k).ok_or("unknown form setting")?;
        if !OPTIONS[i].contains(&v.as_str().unwrap_or("")){return Err(format!("invalid form {k}"));}
    }
    Ok(())
}

pub(super) fn validate(score:&Value)->Result<(),String>{
    if let Some(fields)=score.get("form"){validate_fields(fields)?;}
    for node in model::list(&score["stage"]["children"]){
        if let Some(fields)=node.get("form"){validate_fields(fields)?;}
    }
    if let Some(d)=score.get("director"){
        if !d.is_object(){return Err("expected a direction brief".into());}
        if let Some(v)=d.get("palette"){
            let list=v.as_array().filter(|a|a.len()==5).ok_or("expected five palette colours")?;
            for item in list{
                item.as_str().filter(|s|s.len()==7&&s.starts_with('#')&&s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit))
                    .ok_or("invalid palette colour")?;
            }
        }
    }
    Ok(())
}

fn choose(items:&[&str],current:&str,v:Option<&Value>)->Result<Value,String>{
    let choice=if let Some(v)=v{
        v.as_str().filter(|s|items.contains(s)).ok_or("unknown option")?
    }else{
        items[items.iter().position(|x|*x==current).map_or(0,|i|(i+1)%items.len())]
    };
    Ok(json!(choice))
}
pub(super) fn change_form(score:&mut Value,row:Option<usize>,k:usize,v:Option<&Value>)->Result<(),String>{
    let value=choose(OPTIONS[k],read(score,row,k),v)?;
    target(score,row)[FIELDS[k]]=value;
    Ok(())
}

pub(super) fn active(s:&Studio)->Option<usize>{
    model::list(&s.score["stage"]["children"]).iter().rposition(|v|{
        let first=v["beats"][0].as_f64().unwrap_or(0.);
        let last=v["beats"][1].as_f64().unwrap_or(s.time.beats as f64);
        s.time.frame(first)<=s.frame&&s.frame<s.time.frame(last)
    })
}

pub(super) fn adjoining(rows:&[Value],i:usize)->bool{
    i>0 && i<rows.len() && rows[i]["beats"][0].is_number() &&
        rows[i-1]["beats"][1].as_f64()==rows[i]["beats"][0].as_f64()
}

pub(super) fn edit(score:&mut Value,t:&Timeline,i:usize,k:usize,v:Option<&Value>)->Result<Option<u32>,String>{
    let rows=score["stage"]["children"].as_array_mut().ok_or("no top-level shots")?;
    let row=rows.get(i).ok_or("unknown shot")?;
    match k{
        0=>{
            let f=t.frame(row["beats"][0].as_f64().unwrap_or(0.));
            if f>=t.frames{return Err("shot beyond project end".into());}
            return Ok(Some(f));
        }
        1=>{
            let feed=row["feed"].as_str().ok_or("select a feed leaf")?;
            let next=if v.is_some(){choose(&deck::NAMES,feed,v)?}else{choose(&CUTS,feed,None)?};
            rows[i]["feed"]=next;
        }
        2=>{
            let fx=choose(&FX,row["fx"].as_str().unwrap_or("clean"),v)?;
            if fx=="clean"{rows[i].as_object_mut().unwrap().remove("fx");}
            else{rows[i]["fx"]=fx;}
        }
        3|4=>{
            if !adjoining(rows,i){return Err("cut requires two contiguous shots".into());}
            let start=rows[i-1]["beats"][0].as_f64().ok_or("missing previous in-point")?;
            let end=row["beats"][1].as_f64().ok_or("missing out-point")?;
            let old=row["beats"][0].as_f64().unwrap();
            let beat=match v{
                Some(x)=>x.as_f64().ok_or("expected cut beat")?,
                None=>old+if k==3{-0.25}else{0.25},
            };
            if !(beat>start && beat<end && beat<=t.beats as f64 && t.frame(start)<t.frame(beat)
                 && t.frame(beat)<t.frame(end).min(t.frames)){return Err("cut would erase a shot".into());}
            rows[i-1]["beats"][1]=json!(beat);
            rows[i]["beats"][0]=json!(beat);
        }
        5=>{
            let enable=v.map_or_else(||json!(!row["form"].is_object()),Clone::clone);
            match enable{
                Value::Bool(false)=>{rows[i].as_object_mut().ok_or("expected shot")?.remove("form");}
                Value::Bool(true)=>if !row["form"].is_object(){rows[i]["form"]=json!({});},
                Value::Object(_)=>{validate_fields(&enable)?;rows[i]["form"]=enable;}
                _=>return Err("expected local form or a toggle".into()),
            }
        }
        _=>return Err("unknown shot action".into()),
    }
    Ok(None)
}

pub(super) fn report(s:&Studio)->Value{
    let t=&s.time;
    let rows=model::list(&s.score["stage"]["children"]);
    let mut list=Vec::new();
    for (i,row) in rows.iter().enumerate(){
        let beats=[row["beats"][0].as_f64().unwrap_or(0.),
            row["beats"][1].as_f64().unwrap_or(t.beats as f64)];
        list.push(json!({"index":i,"id":row["id"],"feed":row["feed"],"fx":row["fx"],
            "caption":row["caption"],"form":row["form"],"beats":beats,"frames":beats.map(|b|t.frame(b).min(t.frames)),
            "samples":beats.map(|b|t.sample(b).min(s.length())),"roll":adjoining(rows,i)}));
    }
    let mut form=json!({});
    let mut choices=json!({});
    for (k,key) in FIELDS.iter().enumerate(){form[*key]=json!(setting(s,k));choices[*key]=json!(OPTIONS[k]);}
    json!({"active":active(s),"playing":s.playing,"frame":s.frame,"sample":s.sample(),
        "revision":s.revision,"form":form,"local":local(s),"path":points(s),"point":cursor(s),"options":choices,"brief":s.score["director"],
        "shots":list,"actions":EDITS,"effects":FX})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn director_commands_keep_the_monitor_and_bind_the_new_leaf(){
        let score=json!({"version":1,"bars":6,"bpm":144,"fps":30,"performance":{},
            "desk":{"start":"desk/director"},"stage":serde_json::from_str::<Value>(include_str!("presets/cuts/stamp.json")).unwrap()});
        let mut s=Studio::from_score(score,None,None,None,true).unwrap();
        s.command(&json!({"revision":0,"feed":"desk/director","id":"studio/director/feed/0","value":"desk/story/tide"})).unwrap();
        assert_eq!(s.deck.focus,Some(46));
        assert_eq!(report(&s)["shots"][0]["feed"],"desk/story/tide");
        s.command(&json!({"revision":1,"feed":"desk/form","id":"studio/form/finish","value":"ink"})).unwrap();
        assert_eq!(setting(&s,1),"ink");
        assert!(s.command(&json!({"revision":1,"feed":"desk/form","id":"studio/form/finish","value":"satin"})).is_err());
        assert_eq!(setting(&s,1),"ink");
        assert!(s.command(&json!({"revision":2,"feed":"desk/director","id":"studio/director/feed/0","value":"unknown"})).is_err());
        assert_eq!(s.revision,2);
        // Embedding the editor must terminate at its instrument fallback.
        s.command(&json!({"revision":2,"feed":"desk/director","id":"studio/director/feed/0","value":"desk/director"})).unwrap();
        assert!(!s.feed_hits(46).is_empty());
    }

    #[test]
    fn curve_edits_stay_in_one_shot_across_seeks_and_rolls(){
        let score=json!({"version":1,"bars":6,"bpm":144,"fps":30,"performance":{},
            "desk":{"start":"desk/form"},"stage":serde_json::from_str::<Value>(include_str!("presets/cuts/stamp.json")).unwrap()});
        let mut s=Studio::from_score(score,None,None,None,true).unwrap();
        let cmd=|s:&mut Studio,id:&str,v:Value|{
            let request=json!({"revision":s.revision,"feed":"desk/form","id":format!("studio/{id}"),"value":v});
            s.command(&request)
        };
        cmd(&mut s,"director/form/0",json!({"finish":"ink"})).unwrap();
        cmd(&mut s,"form/path",json!(DEFAULT)).unwrap();
        cmd(&mut s,"form/point/3",Value::Null).unwrap();
        cmd(&mut s,"form/axis/radius",json!(0.75)).unwrap();
        assert!((points(&s)[3][3]-0.2325).abs()<1e-7);
        let before=s.score.clone();
        assert!(cmd(&mut s,"form/path",json!([[1,0,0,0.2]])).is_err());
        assert_eq!(s.score,before);
        assert!(cmd(&mut s,"form/axis/z",json!(-1)).is_err());
        assert_eq!(s.score,before);
        let jump=|s:&mut Studio,k:usize|{
            let msg=json!({"revision":s.revision,"feed":"desk/director","id":format!("studio/director/jump/{k}")});
            s.command(&msg).unwrap();
        };
        jump(&mut s,1);
        assert_eq!(setting(&s,0),"knot");
        assert_eq!(setting(&s,1),"pearl");
        let roll=json!({"revision":s.revision,"feed":"desk/director","id":"studio/director/later/1"});
        s.command(&roll).unwrap();
        assert_eq!(active(&s),Some(0));
        assert_eq!(setting(&s,1),"ink");
        jump(&mut s,0);
        assert_eq!(setting(&s,0),"curve");
        assert!((points(&s)[3][3]-0.2325).abs()<1e-7);
        cmd(&mut s,"director/form/0",json!(false)).unwrap();
        assert_eq!(setting(&s,0),"knot");
    }

    #[test]
    fn roll_cut_moves_both_edges_and_rejects_an_empty_shot(){
        let t=Timeline::new(30,144,6,&[]).unwrap();
        let mut v=json!({"stage":{"children":[{"beats":[0,4]},{"beats":[4,8]}]}});
        edit(&mut v,&t,1,3,Some(&json!(3.5))).unwrap();
        assert_eq!(v["stage"]["children"][0]["beats"][1],3.5);
        assert_eq!(v["stage"]["children"][1]["beats"][0],3.5);
        let before=v.clone();
        assert!(edit(&mut v,&t,1,3,Some(&json!(7.999))).is_err());
        assert_eq!(v,before);
        assert!(change_form(&mut v,None,1,Some(&json!("unsupported"))).is_err());
        assert_eq!(v,before);
    }
}
