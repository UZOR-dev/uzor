use super::*;
use uzor_simulation::game::Outcome;

fn demo() -> Take {
    let course=assets::Level::example().course;
    Take::record(&course,&serde_json::from_str::<Vec<Span>>(ROUTE).unwrap(),Clock::new(RATE,24).unwrap()).unwrap()
}

#[test]
fn picture_and_audio_seek_to_the_same_action_without_rounding_the_onset() {
    let take=demo();
    assert_eq!(take.outcome,Outcome::Won);
    assert_eq!(take.frames,117);
    assert_eq!(take.frame(60).unwrap().0,300);
    assert!(take.frame(61).unwrap().1.position[1]>0.);
    assert_eq!(take.frame(116).unwrap().0,577);
    assert!(take.frame(117).is_none());
    let exit=take.cues.last().unwrap();
    assert_eq!((exit.at.tick,exit.at.frame,exit.at.sample),(577,116,230800));
    let mut score=json!({"fps":24,"bars":3,"bpm":120,"cues":[{"beat":0.0},{"beat":9.75}]});
    let time=studio::marks(&mut score,&take).unwrap();
    let frames:Vec<_>=score["cues"].as_array().unwrap().iter().map(|k|time.frame(k["beat"].as_f64().unwrap())).collect();
    assert_eq!(frames,[0,20,56,61,82,92,116,117]);
    let fx=studio::voices(&take,time.samples() as usize);
    assert!(fx[..40000].iter().all(|&s|s==[0.,0.]));
    assert!(fx[40000..40100].iter().any(|&s|s!=[0.,0.]));
    for (rate,fps) in [(0,24),(44100,24),(RATE,0),(RATE,29),(RATE,120)] {
        assert!(Clock::new(rate,fps).is_err());
    }
}

#[test]
fn revision_guard_stroke_contact_and_undo() {
    let mut w=tools::load(None).unwrap();
    let orig=w.level.clone();
    let stroke=json!({"revision":0,"id":"wall","value":[[-5.0,-2.],[-5.,0.],[-5.,2.]]});
    edit(&mut w,&[stroke.clone()]).unwrap();
    assert!(edit(&mut w,&[stroke]).is_err());
    let input=serde_json::from_str::<Vec<Span>>(ROUTE).unwrap();
    let take=Take::record(&w.level.course,&input,Clock::new(RATE,24).unwrap()).unwrap();
    assert_eq!(take.cues[0].kind,"touch");
    assert_eq!(take.cues[0].object,"wall");
    assert!(take.cues[0].contact.is_some());
    edit(&mut w,&[json!({"revision":1,"id":"undo"})]).unwrap();
    assert_eq!(w.level,orig);
    assert!(edit(&mut w,&[json!({"revision":2,"id":"play"})]).is_err());
}

#[test]
fn detect_event_drift_and_spatial_error_independently() {
    let take=demo();
    let mut report=json!({"position":[6.,0.7667],"height":0.0001,"touches":[],"outcome":"won","tick":577,
        "events":[[100,"pickup",0],[280,"pickup",1],[301,"jump",0],[410,"land",0],[460,"pickup",2],[577,"exit",0]]});
    assert_eq!(check_run(&take,&report).unwrap()["matches"],true);
    report["tick"]=json!(578);
    assert_eq!(check_run(&take,&report).unwrap()["matches"],false);
    report["tick"]=json!(577);
    report["position"][0]=json!(5.98);
    assert_eq!(check_run(&take,&report).unwrap()["matches"],false);
}

#[test]
fn glb_carries_the_mesh_hierarchy_uv_atlas_and_bounded_data_views() {
    let w=tools::load(None).unwrap();
    let b=lagoon::generate(&w,b"test image").unwrap();
    let word=|i|u32::from_le_bytes(b[i..i+4].try_into().unwrap()) as usize;
    assert_eq!(&b[..4],b"glTF");
    assert_eq!(word(8),b.len());
    let doc:Value=serde_json::from_slice(&b[20..20+word(12)]).unwrap();
    let nodes=doc["nodes"].as_array().unwrap();
    assert_eq!(nodes.iter().find(|x|x["name"]=="Keeper").unwrap()["children"].as_array().unwrap().len(),4);
    let tree=doc["meshes"].as_array().unwrap().iter().find(|m|m["name"]=="UzorCanopy").unwrap();
    let uv=tree["primitives"][0]["attributes"]["TEXCOORD_0"].as_u64().unwrap();
    assert_eq!(doc["accessors"][uv as usize]["count"],w.assets.mesh.indices.len());
    let size=doc["buffers"][0]["byteLength"].as_u64().unwrap();
    assert_eq!(word(20+word(12)),size as usize);
    for v in doc["bufferViews"].as_array().unwrap() {
        let start=v["byteOffset"].as_u64().unwrap();
        assert_eq!(start%4,0);
        assert!(start+v["byteLength"].as_u64().unwrap()<=size);
    }
}
