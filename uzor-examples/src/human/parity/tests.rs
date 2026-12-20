//! Exercise the actual HUS panel and its pair through the Uzor Dev channel.
use super::{Action, Lane, PageSpec, Viewer, fw, guest};
use fw::{HeadlessHost, InputEvent, Point, PointerInput, WindowInput};
use fw::automation::{AutoCmd, AutoReply};
use std::future::Future;
use std::task::{Context, Poll, Waker};
use std::time::Duration;
use uzor::input::MouseButton;

type Host = HeadlessHost<PageSpec, Viewer>;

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
    let viewer = Viewer::new(guest::local(),guest::samples().unwrap()).unwrap();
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
            assert_eq!(h.runtime().app().session.report[side]["interaction"]["capture"],"drag");
        }
        let finish = if blur { InputEvent::Window(WindowInput::Focused(false)) } else { up(outside) };
        input(&mut h,vec![finish]);
        let app = h.runtime().app();
        assert!(app.pointer.owner.is_none());
        for side in ["a","b"] {
            assert!(app.session.report[side]["interaction"]["capture"].is_null());
        }
    }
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
        for layer in guest::LAYERS {
            assert!(app.frame(layer).is_some() && app.frame(layer)==lab.rgba(layer),"{id} {layer}");
        }
        if *id=="dialog_value_diverges" {
            assert_eq!(app.session.step_expectation(),Some(&serde_json::json!(25)));
        }
        if expected["status"]=="fail" {
            tap(&mut h,Action::First);
            let r = &h.runtime().app().session.report;
            assert_eq!(r["first"]["seq"],expected["first"]["seq"]);
            assert_eq!(r["events"].as_array().unwrap().last().unwrap()["step_id"],expected["first"]["step_id"]);
        }
    }
}
