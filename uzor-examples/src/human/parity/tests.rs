//! Exercise the actual HUS panel and its pair through the Uzor Dev channel.
use super::{Action, Lane, PageSpec, Viewer, fw, guest};
use fw::{HeadlessHost, InputEvent, Point, PointerInput, WindowInput};
use fw::automation::{AutoCmd, AutoReply};
use serde_json::json;
use std::future::Future;
use std::task::{Context, Poll, Waker};
use std::time::Duration;
use uzor::input::MouseButton;

type Host = HeadlessHost<PageSpec, Viewer>;

#[test]
fn device_insets_identity_focus_and_atomic_load() {
    let mut case = fw::parity::builtin("dialog_capture_reset").unwrap();
    case["viewport"]=json!({"width":420,"height":520,"dpr":1.25});
    case["device"]=json!({"kind":"phone","orientation":"portrait",
        "keyboard":{"visible":true,"height":180},"safe_area":{"top":20,"right":8,"bottom":30,"left":12}});
    let mut h=open_cases(vec![super::Source::Embedded(case.clone())]);
    let mut other=open_cases(vec![super::Source::Embedded(case.clone())]);
    let initial=h.runtime().app().evidence();
    let isolated=other.runtime().app().evidence();
    assert_ne!(isolated["window_id"],initial["window_id"]);
    assert_ne!(isolated["session_id"],initial["session_id"]);
    assert_eq!(initial["content_rect"],json!([12.,20.,400.,320.]));
    assert_eq!(h.runtime().app().session.size,(500,400));
    tap(&mut h,Action::Align);
    assert_eq!(h.runtime().app().panels[0].width,h.runtime().app().panels[1].width);
    tap(&mut h,Action::Seek(6));
    assert_eq!(h.runtime().app().evidence()["focus"]["b"]["window"],false);
    tap(&mut h,Action::Step);
    assert_eq!(h.runtime().app().evidence()["focus"]["b"]["window"],true);
    assert_eq!(isolated,other.runtime().app().evidence());
    case["device"]["runtime"]=json!("wasm");
    let load=|case|AutoCmd::DevRpc{method:"app-command".into(),params:json!({"cmd":{"id":"hus-load","case":case}})};
    assert!(matches!(dispatch(&mut other,load(case)),AutoReply::DevRpc(Some(Err(_)))));
    assert_eq!(isolated,other.runtime().app().evidence());
    assert!(matches!(dispatch(&mut other,load(fw::parity::builtin("dialog_shifted_hit").unwrap())),AutoReply::DevRpc(Some(Ok(_)))));
    tap(&mut other,Action::Replay);
    let app=other.runtime().app();
    assert_eq!(app.evidence()["window_id"],isolated["window_id"]);
    assert_ne!(app.evidence()["session_id"],isolated["session_id"]);
    assert_eq!(app.session.earliest["seq"],0);
    assert_eq!(app.session.earliest["field"],"hits");
    assert_eq!(app.session.report["first"]["step_id"],"edge");
}

fn dispatch(host:&mut Host, cmd:AutoCmd) -> AutoReply {
    let (client, port) = fw::automation::channel();
    let mut reply = std::pin::pin!(client.call_async(cmd,Duration::from_secs(30)));
    host.serve_automation(&port,0.02);
    match reply.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(Ok(r)) => r,
        other => panic!("missing synchronous reply {other:?}"),
    }
}

fn open() -> Host {
    open_cases(guest::samples().unwrap())
}

fn open_cases(cases:Vec<super::Source>) -> Host {
    let viewer = Viewer::new(guest::local(),cases).unwrap();
    let config = viewer.config();
    let (mut h,_) = Host::new(viewer,config);
    for _ in 0..4 { h.advance(0.02); }
    let cursor = dispatch(&mut h,AutoCmd::Cursor{win:None,visible:Some(true)});
    assert!(matches!(cursor,AutoReply::Cursor{enabled:true,..}));
    h
}

fn input(h:&mut Host, events:Vec<InputEvent>) {
    assert!(matches!(dispatch(h,AutoCmd::Input{win:None,events}),AutoReply::InputDone{..}));
    h.advance(0.02);
}

fn down(pos:Point) -> InputEvent {
    InputEvent::Pointer(PointerInput::Down{pos,button:MouseButton::Left,mods:Default::default()})
}

fn up(pos:Point) -> InputEvent {
    InputEvent::Pointer(PointerInput::Up{pos,button:MouseButton::Left,mods:Default::default()})
}

fn tap(h:&mut Host, action:Action) {
    let (_,r) = h.runtime().app().controls.iter().find(|(a,_)|*a==action)
        .unwrap_or_else(||panic!("no control {}",action.id()));
    let p = Point::new(r.x+r.width/2.,r.y+r.height/2.);
    input(h,vec![down(p),up(p)]);
}

fn at(h:&Host, lane:Lane, x:f64,y:f64) -> Point {
    let app = h.runtime().app();
    let r = app.panels[lane as usize];
    let [w,height] = app.session.viewport;
    Point::new(r.x+r.width*x/w,r.y+r.height*y/height)
}

#[test]
fn scaled_edge_isolation_and_capture() {
    let mut h = open();
    let panes = h.runtime().app().panels;
    assert_ne!(panes[0].width,panes[1].width);
    tap(&mut h,Action::Link);
    let p = at(&h,Lane::B,254.,260.);
    input(&mut h,vec![down(p),up(p)]);
    let r = &h.runtime().app().session.report;
    assert_eq!(r["events"][0]["input"]["b"]["x"],254.);
    assert_eq!(r["a"]["effects"]["counts"]["save"],0);
    assert_eq!(r["b"]["effects"]["counts"]["save"],1);
    let edge = Point::new(panes[0].max_x(),panes[0].y+10.);
    input(&mut h,vec![down(edge),up(edge)]);
    assert_eq!(h.runtime().app().session.manual,2);

    tap(&mut h,Action::Reset);
    tap(&mut h,Action::Link);
    let handle = at(&h,Lane::A,100.,260.);
    let outside = at(&h,Lane::A,425.,335.);
    for blur in [false,true] {
        let drag = InputEvent::Pointer(PointerInput::Moved{pos:outside,mods:Default::default()});
        input(&mut h,vec![InputEvent::Window(WindowInput::Focused(true)),down(handle),drag]);
        for side in ["a","b"] {
            let interaction = &h.runtime().app().session.report[side]["interaction"];
            assert_eq!(interaction["capture"],"drag");
            assert_eq!(interaction["cursor_icon"],"Grab");
            assert_eq!(interaction["cursor_pressed"],true);
        }
        let finish = if blur { InputEvent::Window(WindowInput::Focused(false)) } else { up(outside) };
        input(&mut h,vec![finish]);
        let app = h.runtime().app();
        assert!(app.pointer.owner.is_none());
        for side in ["a","b"] {
            let interaction = &app.session.report[side]["interaction"];
            assert!(interaction["capture"].is_null());
            assert_eq!(interaction["cursor_pressed"],false);
            if blur { assert!(interaction["cursor"].is_null()); }
        }
    }
    // Framework cancels an active drag and then notifies the same blur.
    // The corresponding release may arrive late after focus returns.
    input(&mut h,vec![InputEvent::Window(WindowInput::Focused(true)),up(outside)]);
    let report = &h.runtime().app().session.report;
    let verbs: Vec<_> = report["events"].as_array().unwrap().iter()
        .map(|event|event["input"]["method"].as_str().unwrap()).collect();
    assert_eq!(verbs,["down","move","up","down","move","blur","focus"]);
    assert_eq!(report["missing"],json!([]));
}

#[test]
fn isolated_time_moves_with_delivery_only() {
    let mut h = open();
    let initial = h.runtime().app().session.report.clone();
    tap(&mut h,Action::Link);
    for (lane,delta,clocks) in [(Lane::B,37,[0,37]),(Lane::A,11,[11,37]),(Lane::A,9,[20,46])] {
        let reply = dispatch(&mut h,AutoCmd::DevRpc {
            method:"app-command".into(),params:json!({"cmd":{"id":"next-delta","dt_ms":delta}})
        });
        assert!(matches!(reply,AutoReply::DevRpc(Some(Ok(_)))));
        if delta==9 { tap(&mut h,Action::Link); }
        let previous = h.runtime().app().session.report.clone();
        let point = at(&h,lane,57.,76.);
        input(&mut h,vec![down(point),up(point)]);
        let current = &h.runtime().app().session.report;
        assert_eq!(current["clocks"],json!(clocks));
        let events = current["events"].as_array().unwrap();
        for event in events.iter().rev().take(2) {
            assert_eq!(event["t_ms"],clocks[lane as usize]);
            assert_eq!(event["clocks"],current["clocks"]);
            if delta!=9 {
                let other = if lane==Lane::A { "b" } else { "a" };
                assert!(event["input"][other].is_null());
                assert_eq!(event[other],previous[other]);
            }
        }
    }
    tap(&mut h,Action::Reset);
    assert!(h.runtime().app().session.report==initial);
}

#[test]
fn recording_replays_with_the_framework_selector_and_clock_mapping() {
    let mut case = fw::parity::builtin("dialog_value_diverges").unwrap();
    case.as_object_mut().unwrap().remove("steps");
    case["selectors"] = json!({"#ui.value":"value"});
    case["recording"] = json!([
        {"t_ms":0,"method":"click","params":{"selector":"#ui.value"}},
        {"t_ms":10,"method":"type","params":{"into":"#ui.value","clear":true,"text":"25"}},
        {"t_ms":20,"method":"key","params":{"key":"Enter"}}
    ]);
    let mut h = open_cases(vec![super::Source::Embedded(case.clone())]);
    tap(&mut h,Action::Seek(2));
    let session = &h.runtime().app().session;
    assert_eq!(session.report["a"]["state"]["draft"],"25");
    assert_eq!(session.report["clocks"],json!([10,10]));
    tap(&mut h,Action::Replay);
    let r = &h.runtime().app().session.report;
    assert_eq!(r["first"]["step_id"],"recorded-3");
    assert_eq!(r["first"]["field"],"state.value");
    assert_eq!(r["clocks"],json!([20,20]));
    let mut lab = fw::parity::Lab::default();
    lab.command(json!({"version":1,"op":"load","case":case}));
    assert!(*r==lab.command(json!({"version":1,"op":"run"})));
    case["selectors"] = json!({});
    assert!(Viewer::new(guest::local(),vec![super::Source::Embedded(case)]).is_err());
}

#[test]
fn playback_moves_on_timers_and_freezes_on_pause() {
    let mut h = open();
    tap(&mut h,Action::Play);
    assert_eq!(h.runtime().app().session.position(),1);
    for _ in 0..2 {
        let capture = dispatch(&mut h,AutoCmd::Screenshot{win:None,source:fw::automation::ShotSource::Offscreen});
        assert!(matches!(capture,AutoReply::Shot(_)));
    }
    assert_eq!(h.runtime().app().session.position(),1);
    h.advance(0.7);
    h.advance(0.02);
    assert_eq!(h.runtime().app().session.position(),2);
    tap(&mut h,Action::Pause);
    h.advance(1.0);
    assert_eq!(h.runtime().app().session.position(),2);
}

#[test]
fn paired_replay_matches_the_unattended_lab() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut h = open();
    for (i,id) in guest::CASES.iter().enumerate() {
        tap(&mut h,Action::Select(i));
        tap(&mut h,Action::Replay);
        let mut lab = fw::parity::Lab::default();
        lab.command(serde_json::json!({"version":1,"op":"load","case":fw::parity::builtin(id).unwrap()}));
        let expected = lab.command(serde_json::json!({"version":1,"op":"run"}));
        assert_eq!(expected["status"],match *id {
            "dialog_equal"|"dialog_capture_reset"|"dialog_reload"=>"pass", _=>"fail",
        }, "{id}");
        let app = h.runtime().app();
        assert!(app.session.report == expected, "{id} differs from standalone");
        let images = app.captured_report(true).unwrap();
        for layer in guest::LAYERS {
            assert!(app.frame(layer).is_some() && app.frame(layer)==lab.rgba(layer),"{id} {layer}");
            let bytes = STANDARD.decode(images["images"][layer].as_str().unwrap()).unwrap();
            assert!(bytes==lab.png(layer).unwrap(),"{id} encoded {layer}");
        }
        assert!(app.captured_report(false).unwrap()==expected,"{id} readback changed the report");
        if *id=="dialog_value_diverges" {
            let first = &app.session.report["first"];
            assert_eq!(first["seq"],8);
            assert_eq!(first["input"]["a"]["phase"],"down");
            assert_eq!(first["has_expectation"],true);
            assert_eq!(first["expected"],25);
            assert_eq!(first["step_expectations"]["state.value"],25);
            assert_eq!(app.session.step_expectation(),Some(&json!(25)));
        }
        if expected["status"]=="fail" {
            tap(&mut h,Action::First);
            let r = &h.runtime().app().session.report;
            assert_eq!(r["first"]["seq"],expected["first"]["seq"]);
            assert_eq!(r["events"].as_array().unwrap().last().unwrap()["step_id"],expected["first"]["step_id"]);
        }
    }
}

fn batch_cmd(h:&mut Host,cmd:serde_json::Value)->Result<serde_json::Value,String>{
    match dispatch(h,AutoCmd::DevRpc{method:"app-command".into(),params:json!({"cmd":cmd})}){
        AutoReply::DevRpc(Some(reply))=>reply,
        other=>panic!("missing viewer reply: {other:?}"),
    }
}

#[test]
fn right_click_needs_ordered_input_and_delivery_on_both_sides(){
    let step=json!({"id":"context","mode":"spatial","method":"click","params":{"button":"right"}});
    let check=|events:&serde_json::Value|super::right::verify(std::slice::from_ref(&step),events);
    let mut trace=json!([]);
    for phase in ["moved","down","up"] {
        let mut input=json!({"kind":"pointer","phase":phase});
        let mut route=json!({});
        if phase!="moved" {
            input["button"]="right".into();
            route=json!({"button":"right","phase":phase});
        }
        trace.as_array_mut().unwrap().push(json!({"step_id":"context","input":{"a":input,"b":input},
            "a":{"route":route},"b":{"route":route}}));
    }
    check(&trace).unwrap();
    for side in ["a","b"] {
        let mut moved=trace.clone();
        moved[0]["input"][side]["button"]="right".into();
        assert!(check(&moved).is_err());
        for i in [1,2] {
            for path in [format!("/{i}/input/{side}"),format!("/{i}/{side}/route")] {
                for (key,value) in [("button",json!("left")),("phase",json!("moved")),("button",json!(null))] {
                    let mut bad=trace.clone();
                    bad.pointer_mut(&path).unwrap()[key]=value;
                    let why=check(&bad).unwrap_err();
                    assert!(why.contains("context") && why.contains(side) && why.contains("right"));
                }
                let mut missing=trace.clone();
                *missing.pointer_mut(&path).unwrap()=json!(null);
                assert!(check(&missing).is_err());
            }
        }
    }
    trace.as_array_mut().unwrap().pop();
    assert!(check(&trace).unwrap_err().contains("up"));
}

#[test]
fn right_batch_rejects_legacy_left_and_keeps_guest_reason_before_position_checks(){
    // Deliberately ignore the button on load, as an older adapter might.
    struct Legacy(fw::parity::Lab,&'static str);
    impl guest::Guest for Legacy {
        fn request(&mut self,mut cmd:serde_json::Value)->Result<serde_json::Value,String>{
            if cmd["op"]=="capabilities" {
                let mut r=json!({"version":1,"op":"capabilities",
                    "a":{"capabilities":["pointer_right"]},"b":{"capabilities":["pointer_right"]}});
                if self.1=="denied" {r["b"]["capabilities"]=json!([]);}
                return Ok(r);
            }
            if cmd["op"]=="load" {
                let p=&mut cmd["case"]["steps"][0]["params"];
                assert_eq!(p["button"],"right");
                p.as_object_mut().unwrap().remove("button");
            }
            if cmd["op"]=="step" {
                assert_ne!(self.1,"denied","the unsupported side received input");
                if self.1=="refused" {
                    let mut r=self.0.command(json!({"version":1,"op":"inspect"}));
                    r["status"]=json!("incomplete");
                    r["missing"]=json!(["guest rejected pointer_right on b"]);
                    return Ok(r);
                }
            }
            Ok(self.0.command(cmd))
        }
        fn rgba(&self,layer:&str)->Option<&[u8]>{self.0.rgba(layer)}
    }
    let mut h=open();
    let mut case=fw::parity::builtin("dialog_reload").unwrap();
    case["steps"]=json!([{"id":"press","method":"down","mode":"spatial","dt_ms":1,
        "params":{"button":"right","x":80,"y":74}}]);
    for (mode,reason) in [("denied","guest b did not advertise pointer_right"),
        ("refused","guest rejected pointer_right on b"),("ignored","button=right")] {
        h.runtime_mut().app_mut().open=Box::new(move||Ok(Box::new(Legacy(Default::default(),mode))));
        batch_cmd(&mut h,json!({"id":"hus-load","case":case})).unwrap();
        let out=batch_cmd(&mut h,json!({"id":"hus-run-case","index":0,"case_id":"dialog_reload"})).unwrap();
        assert_eq!(out["complete"],false);
        assert_eq!(out["error"]["phase"],"step");
        assert_eq!(out["error"]["position"],1);
        assert!(out["missing"][0].as_str().unwrap().contains(reason),"{}",out["missing"]);
        let report=&h.runtime().app().session.report;
        assert_eq!(report["status"],"incomplete");
        assert_eq!(out["missing"],report["missing"]);
        assert_eq!(out["checkpoints"][1]["missing"],report["missing"]);
        if mode=="ignored" {
            assert_eq!(report["events"][0]["input"]["a"]["button"],"left");
        }else{
            assert_eq!(report["position"],0);
            assert_eq!(report["events"],json!([]));
        }
    }
}

#[test]
fn batch_keeps_checkpoints_replayed_planes_and_atomic_identity(){
    let mut h=open();
    let before=h.runtime().app().evidence();
    let command=json!({"id":"hus-run-case","index":4,"case_id":"dialog_shifted_hit","images":true});
    assert!(batch_cmd(&mut h,json!({"id":"hus-run-case","index":0,"case_id":"dialog_shifted_hit"})).is_err());
    assert_eq!(h.runtime().app().evidence(),before);
    let response=batch_cmd(&mut h,command).unwrap();
    assert_eq!(response["complete"],true,"{}",response["missing"]);
    assert_eq!(response["first_failure"]["first"]["seq"],0);
    assert_eq!(response["replay"]["matched"],true);
    let app=h.runtime().app();
    assert_ne!(before["session_id"],response["session_id"]);
    assert_eq!(before["window_id"],response["window_id"]);
    assert!(response["final"]==app.captured_report(true).unwrap());
    assert_eq!(response["final"]["first"]["step_id"],"edge");
    let points=response["checkpoints"].as_array().unwrap().clone();
    assert_eq!(points.len(),2);
    for (pos,cp) in points.iter().enumerate(){
        tap(&mut h,if pos==0{Action::Reset}else{Action::Step});
        let r=&h.runtime().app().session.report;
        assert_eq!(cp["case_id"],r["case_id"]);
        assert_eq!(cp["position"],pos);
        assert_eq!(cp["frame_ids"],r["pixels"]["frame_ids"]);
        assert_eq!(cp["backend"],"urx-cpu");
        assert_eq!(cp["first"],r["first"]);
        assert_eq!(cp["missing"],json!([]));
    }
}

#[test]
fn batch_reuses_only_the_original_load_failure_and_its_frame_ids(){
    struct Probe {lab:fw::parity::Lab, fault:&'static str}
    impl guest::Guest for Probe {
        fn request(&mut self,cmd:serde_json::Value)->Result<serde_json::Value,String>{
            let inject=cmd["op"]==self.fault;
            let mut r=self.lab.command(cmd);
            if inject {
                if self.fault=="load" {
                    r["status"]=json!("fail");
                    r["a"]["state"]["probe"]=1.into();
                    r["b"]["state"]["probe"]=2.into();
                    r["first"]=json!({"seq":0,"step_id":"__load__","field":"state.probe","a":1,"b":2});
                    r["pixels"]["frame_ids"]=json!(["load-only","load-only"]);
                }else{
                    r["pixels"]["changed"]=1.into();
                }
                self.fault="";
            }
            Ok(r)
        }
        fn rgba(&self,layer:&str)->Option<&[u8]>{self.lab.rgba(layer)}
    }
    let mut h=open();
    let cmd=json!({"id":"hus-run-case","index":6,"case_id":"dialog_reload","images":true});
    h.runtime_mut().app_mut().open=Box::new(||Ok(Box::new(Probe{lab:Default::default(),fault:"load"})));
    tap(&mut h,Action::Select(6));
    let load=&h.runtime().app().session.report;
    let expected=json!({"phase":"load","position":0,"first":load["first"],"frame_ids":load["pixels"]["frame_ids"]});
    assert_eq!(expected["first"]["field"],"state.probe");
    tap(&mut h,Action::Step);
    assert_ne!(h.runtime().app().session.report["pixels"]["frame_ids"],expected["frame_ids"]);
    let run=batch_cmd(&mut h,cmd.clone()).unwrap();
    assert_eq!(run["reused_mount"],true);
    assert_eq!(run["complete"],true,"{}",run["error"]);
    assert_eq!(run["first_failure"],expected);
    assert!(run["checkpoints"].as_array().unwrap().iter().all(|c|c["first"].is_null()));
    assert_eq!(run["final"]["status"],"pass");
    assert_eq!(run["replay"]["matched"],true);
    assert_eq!(h.runtime().app().session.earliest,expected["first"]);

    // Same case, fresh clean mount. A past step must not seed another run.
    h.runtime_mut().app_mut().open=Box::new(||Ok(Box::new(Probe{lab:Default::default(),fault:"step"})));
    tap(&mut h,Action::Select(6));
    tap(&mut h,Action::Step);
    assert_eq!(h.runtime().app().session.earliest["field"],"pixels");
    let clean=batch_cmd(&mut h,cmd).unwrap();
    assert_eq!(clean["reused_mount"],true);
    assert_eq!(clean["complete"],true,"{}",clean["error"]);
    assert!(clean["first_failure"].is_null());
    assert!(clean["final"]==run["final"]);
}

#[test]
fn batch_continuation_is_scoped_and_never_implicitly_restarts(){
    let mut h=open();
    let name="dialog_capture_reset";
    let p=batch_cmd(&mut h,json!({"id":"hus-run-case","case_id":name,"slice_ms":1})).unwrap();
    assert_eq!(p["pending"],true);
    assert_eq!(p["complete"],false);
    assert!(batch_cmd(&mut h,json!({"id":"step"})).is_err());
    assert!(batch_cmd(&mut h,json!({"id":"hus-run-case","case_id":name,"continuation":"stale"})).is_err());
    let resume=json!({"id":"hus-run-case","case_id":name,"continuation":p["continuation"]});
    let mut done=batch_cmd(&mut h,resume.clone()).unwrap();
    while done["pending"]==true{
        assert!(done["calls"].as_u64().unwrap()<=10);
        done=batch_cmd(&mut h,json!({"id":"hus-run-case","case_id":name,
            "continuation":done["continuation"]})).unwrap();
    }
    assert_eq!(done["complete"],true,"{}",done["error"]);
    assert_eq!(done["session_id"],p["session_id"]);
    assert_eq!(done["checkpoints"].as_array().unwrap().len(),9);
    assert!(done["calls"].as_u64().unwrap()>=2);
    assert!(batch_cmd(&mut h,resume).is_err());
    let case=fw::parity::builtin("dialog_double_effect").unwrap();
    batch_cmd(&mut h,json!({"id":"hus-load","case":case})).unwrap();
    assert!(batch_cmd(&mut h,json!({"id":"hus-run-case","case_id":case["id"]})).is_err());
    let done=batch_cmd(&mut h,json!({"id":"hus-run-case","case_id":case["id"],"index":5})).unwrap();
    assert_eq!(done["complete"],true);
    assert_eq!(done["first_failure"]["first"]["field"],"effects.counts.save");
}

#[test]
fn batch_preserves_transient_difference_and_rejects_nonidentical_replay(){
    struct Perturbed(fw::parity::Lab);
    impl guest::Guest for Perturbed {
        fn request(&mut self,cmd:serde_json::Value)->Result<serde_json::Value,String>{
            let replay=cmd["op"]=="replay";
            let mut r=self.0.command(cmd);
            if r["position"]==1 {r["pixels"]["changed"]=1.into();}
            if replay {r["a"]["state"]["probe"]=json!(3.9849367543773164_f64);}
            Ok(r)
        }
        fn rgba(&self,layer:&str)->Option<&[u8]>{self.0.rgba(layer)}
    }
    let mut h=open();
    h.runtime_mut().app_mut().open=Box::new(||Ok(Box::new(Perturbed(Default::default()))));
    let mut out=batch_cmd(&mut h,json!({"id":"hus-run-case","case_id":"dialog_capture_reset"})).unwrap();
    while out["pending"]==true{
        assert!(out["calls"].as_u64().unwrap()<=10);
        out=batch_cmd(&mut h,json!({"id":"hus-run-case","case_id":"dialog_capture_reset",
            "continuation":out["continuation"]})).unwrap();
    }
    assert_eq!(out["first_failure"]["position"],1);
    assert_eq!(out["first_failure"]["first"]["field"],"pixels");
    assert_eq!(out["complete"],false);
    assert_eq!(out["replay"]["checked"],true);
    assert_eq!(out["replay"]["mismatch"],"report.a.state.probe");
    assert_eq!(out["error"]["phase"],"replay");
    assert_eq!(out["final"]["status"],"pass");
    assert!(out["final"]["a"]["state"].get("probe").is_none());
    assert_eq!(h.runtime().app().session.report["a"]["state"]["probe"],3.9849367543773164_f64);
}
