use super::*;
use contact::{P, Wall, EPS};
use lab::{Edit, Lab};
use replay::{Pair, Trace, Transport, END, RADIUS};
use serde_json::json;
use sketch::{Stroke, View};
use uzor::input::{ModifierKeys, MouseButton};
use uzor_framework::{HeadlessHost, InputEvent, Point, PointerInput};

fn vertical() -> Wall {
    Wall { points: vec![P(0., -1.), P(0., 1.)], block_left: true }
}

fn example() -> Desk {
    let mut d = Desk::default();
    evidence::preview(&mut d).unwrap();
    d.lab.apply(d.lab.revision.get(), Edit::Apply).unwrap();
    d
}

#[test]
fn continuous_front_back_and_end_caps() {
    let mut w = vertical();
    let fast = w.slide(P(-100., 0.), P(200., 0.), 0.25);
    assert!((fast.to - P(-0.25, 0.)).len() < EPS);
    assert_eq!(fast.first.unwrap().normal, P(-1., 0.));
    assert_eq!(fast.first.unwrap().point, P(0., 0.));
    let back = w.slide(P(5., 0.), P(-10., 0.), 0.25);
    assert_eq!(back.to, P(-5., 0.));
    assert!(back.first.is_none());
    for sign in [-1., 1.] {
        let cap = w.slide(P(-3., sign * 1.15), P(4., 0.), 0.25);
        let hit = cap.first.unwrap();
        assert_eq!(hit.point, P(0., sign));
        assert!((hit.normal - P(-0.8, sign * 0.6)).len() < EPS);
        assert!(cap.to.1 * sign > 1.25);
        let around = w.slide(P(-3., sign * 1.26), P(4., 0.), 0.25);
        assert_eq!(around.to, P(1., sign * 1.26));
        assert_eq!(around.first, None);
    }
    w.block_left = false;
    assert!(w.slide(P(-1., 0.), P(2., 0.), 0.25).first.is_none());
    assert_eq!(w.slide(P(1., 0.), P(-2., 0.), 0.25).to, P(0.25, 0.));
}

#[test]
fn concave_bend_resweeps_and_convex_tip_does_not_tunnel() {
    for x in [1., -1.] {
        let w = Wall { points: vec![P(x, -2.), P(0., 0.), P(x, 2.)], block_left: true };
        let m = w.slide(P(-4., 0.), P(12., 0.), 0.3);
        assert!(m.first.is_some() && m.to.0 <= -0.3 + EPS, "{m:?}");
        for edge in w.edges() {
            assert!((m.to - edge.closest(m.to)).len() >= 0.3 - EPS);
        }
    }
}

#[test]
fn exact_tangency_including_a_transient_graze() {
    let w = vertical();
    let mut events = vec![];
    let mut pair = Pair::default();
    let graze = w.slide(P(-2., 1.25), P(4., 0.), 0.25);
    assert_eq!(graze.to, P(2., 1.25));
    pair.observe(1, graze, &mut events);
    assert_eq!(events.iter().map(|e| (e.tick, e.start)).collect::<Vec<_>>(), [(1, true), (1, false)]);
    let rest = w.slide(P(-0.25, 0.), P(0., 0.5), 0.25);
    assert!(rest.resting.is_some());
    assert_eq!(rest.to, P(-0.25, 0.5));
}

#[test]
fn rounding_a_vertex_under_load_is_one_continuous_contact() {
    let d = example();
    let trace = &d.lab.trace;
    let transitions: Vec<_> = trace.events.iter().map(|e| (e.tick, e.start)).collect();
    assert_eq!(transitions.len(), 2, "{transitions:?}");
    let (begin, end) = (trace.events[0], trace.events[1]);
    assert!(begin.start && !end.start && begin.tick == 255 && end.tick > 540);
    for frame in &trace.poses[begin.tick..end.tick] {
        let c = frame.support.expect("lost the curved surface");
        assert!(((frame.p - c.point).len() - RADIUS).abs() <= EPS);
    }
    assert_ne!(begin.hit.edge, end.hit.edge);
    assert!(trace.poses[end.tick].support.is_none());
}

#[test]
fn latched_steering_is_replayed_with_the_edited_take() {
    let mut lab = Lab::default();
    lab.apply(0, Edit::Seek(80)).unwrap();
    lab.apply(1, Edit::Steer(1)).unwrap();
    let steered = Trace::record(&lab.scene.inputs, None);
    assert_eq!(lab.trace, steered);
    assert_eq!(steered.divergence(&Trace::record(&replay::recorded(), None)), Some(81));
    lab.apply(2, Edit::Sample).unwrap();
    lab.apply(3, Edit::Apply).unwrap();
    assert_eq!(lab.baseline, steered);
    lab.apply(4, Edit::Undo).unwrap();
    assert_eq!(lab.trace, steered);
    lab.apply(5, Edit::Undo).unwrap();
    assert_eq!(lab.scene.inputs, replay::recorded());
}

#[test]
fn fingertip_holds_lifts_and_strikes_again() {
    // The exact same sweep and latch, in a vertical section through a pad.
    let pad = Wall { points: vec![P(1., 0.), P(-1., 0.)], block_left: true };
    let run = || {
        let mut events = vec![];
        let mut finger = P(0., -1.);
        let mut pair = Pair::default();
        for (tick, push) in [0.75, 0., 0.1, 0.1, -0.5, 0., 1., 0.25].into_iter().enumerate() {
            let m = pad.slide(finger, P(0., push), 0.25);
            finger = m.to;
            assert!(finger.1 <= -0.25 + EPS);
            pair.observe(tick + 1, m, &mut events);
        }
        events
    };
    let events = run();
    assert_eq!(events, run());
    assert_eq!(events.iter().map(|e| (e.tick, e.start)).collect::<Vec<_>>(),
        [(1, true), (5, false), (7, true)]);
}

#[test]
fn same_log_crosses_then_stays_clear_and_undo_restores_every_tick() {
    let mut d = example();
    let lab = &mut d.lab;
    let original = Trace::record(&replay::recorded(), None);
    assert_eq!(lab.baseline, original);
    let w = lab.wall().unwrap();
    let t = lab.trace.divergence(&original).unwrap();
    let contact = lab.trace.events[0];
    assert!(contact.start);
    assert_eq!(contact.tick, t);
    let face = w.edges().nth(contact.hit.edge).unwrap();
    assert!((original.poses[0].p - face.a).dot(face.normal) > 0.);
    assert!(original.poses.iter().any(|pose| {
        let p = pose.p;
        (p - face.a).dot(face.normal) < 0. && (p - face.closest(p)).len() < RADIUS
    }));
    for (tick, pose) in lab.trace.poses.iter().enumerate() {
        for edge in w.edges() {
            assert!((pose.p - edge.closest(pose.p)).len() >= RADIUS - EPS, "tick {tick}");
        }
    }
    assert_eq!(lab.trace, Trace::record(&lab.scene.inputs, Some(w)));
    let edited = Trace::record(&lab.scene.inputs, Some(w));
    lab.apply(lab.revision.get(), Edit::Flip).unwrap();
    lab.apply(lab.revision.get(), Edit::Apply).unwrap();
    assert_eq!(lab.trace, original);
    lab.apply(lab.revision.get(), Edit::Undo).unwrap();
    assert_eq!(lab.trace, edited);
    lab.apply(lab.revision.get(), Edit::Undo).unwrap();
    assert_eq!(lab.trace, original);
    assert!(lab.history.is_empty());
}

#[test]
fn presentation_rates_seek_resume_and_duplicate_reads() {
    let trace = example().lab.trace;
    let start = trace.events[0].tick;
    let mut slow = Transport::default();
    let mut fast = Transport::default();
    let mut emit = vec![];
    slow.play();
    fast.play();
    for frame in 0..=600 {
        let us = frame * 1_000_000 / 120;
        fast.advance(us, &trace, |e| emit.push(*e));
        assert_eq!(fast.tick, frame as usize);
        fast.advance(us, &trace, |_| panic!("duplicate output"));
        if frame % 5 == 0 {
            slow.advance(us, &trace, |_| {});
            assert_eq!(fast.tick, slow.tick);
            let mut reader = Transport::default();
            reader.seek(fast.tick);
            assert_eq!(trace.poses[slow.tick], trace.poses[reader.tick]);
        }
    }
    assert_eq!(fast.tick, END);
    assert_eq!(emit, trace.events);
    fast.seek(start - 1);
    fast.play();
    fast.advance(8_000_000, &trace, |_| panic!());
    fast.advance(8_010_000, &trace, |_| panic!());
    assert_eq!(fast.tick, start);
    fast.advance(13_000_000, &trace, |_| panic!());
    assert_eq!(fast.tick, END);
    assert_eq!(fast.delivered.len(), trace.events.len());
}

#[test]
fn raw_ink_survives_reprojection_and_invalid_edits_are_atomic() {
    let mut lab = Lab::default();
    let raw = vec![P(320., 60.), P(310., 180.), P(340., 300.)];
    lab.apply(0, Edit::Draw(View::Top, raw.clone(), true)).unwrap();
    let p = lab.wall().unwrap().points[1];
    let q = View::Perspective.project(p, 0.);
    assert!((View::Perspective.ground(q).unwrap() - p).len() < 0.00001);
    lab.apply(1, Edit::Select(View::Perspective, q)).unwrap();
    assert_eq!(lab.state()["selected"]["id"], replay::BARRIER);
    let state = lab.state();
    assert!(lab.apply(1, Edit::Flip).is_err());
    assert!(lab.apply(2, Edit::Move(View::Top, 7, P(320., 67.))).is_err());
    assert_eq!(state, lab.state());
    lab.apply(2, Edit::Move(View::Perspective, 1, q + P(40., 10.))).unwrap();
    assert_eq!(lab.stroke().unwrap().raw, raw);
    assert_eq!(lab.stroke().unwrap().view, View::Top);
    lab.apply(3, Edit::Apply).unwrap();
    let saved = lab.scene.clone();
    lab.apply(4, Edit::Draw(View::Perspective, vec![P(300., 200.), P(300., 0.)], true)).unwrap();
    assert!(lab.wall().is_none());
    assert!(lab.apply(5, Edit::Apply).is_err());
    assert_eq!(lab.scene, saved);
    assert_eq!(lab.revision.get(), 5);
    assert_eq!(lab.world.get(), 1);
    let closed = Stroke::draw(View::Top, 0, vec![raw[0], raw[1], raw[0]], false);
    assert!(closed.valid().is_err());
}

#[test]
fn dev_commands_and_two_render_reads_have_one_clock() {
    let mut d = Desk::default();
    let call = |d: &mut Desk, value: Value| d.automation_command(&value).unwrap();
    call(&mut d, json!({"revision":0,"id":"draw","view":"top","block":"left",
                      "value":[[314,100],[290,180],[340,310]]})).unwrap();
    let point = d.lab.state()["preview"]["perspective"][1].clone();
    call(&mut d, json!({"revision":1,"id":"select","view":"perspective","value":point})).unwrap();
    call(&mut d, json!({"revision":2,"id":"move","view":"top","vertex":1,"value":[276,180]})).unwrap();
    call(&mut d, json!({"revision":3,"id":"apply"})).unwrap();
    let t = d.lab.trace.events[0].tick;
    call(&mut d, json!({"revision":4,"id":"seek","value":t})).unwrap();
    let before = d.lab.state();
    assert!(call(&mut d, json!({"revision":4,"id":"undo"})).is_err());
    assert!(call(&mut d, json!({"revision":5,"tick":t-1,"id":"undo"})).is_err());
    let mut cpu = crate::simulation_frame::Frame::new(960, 600);
    for _ in 0..2 {
        cpu.paint(|c| { d.draw(c, uzor::Rect::new(0., 0., 960., 600.)); }).unwrap();
        let sample = d.dev_rpc("sim-pose", &json!({"tick":t-1})).unwrap().unwrap();
        assert_eq!(sample["current"]["xz"], sample["before"]["xz"]);
    }
    assert_eq!(before, d.lab.state());
    assert_eq!(d.lab.clock.delivered, Vec::<usize>::new());
    call(&mut d, json!({"revision":5,"id":"undo"})).unwrap();
    assert_eq!(d.lab.trace, d.lab.baseline);
}

#[test]
fn pointer_draw_edit_in_second_view_apply_scrub_and_undo() {
    let (mut h, _) = HeadlessHost::new(Desk::default(), config());
    for _ in 0..6 { h.advance(0.02); }
    let win = h.snapshot().windows[0].id;
    let gesture = |h: &mut HeadlessHost<PageSpec, Desk>, samples: &[(f64, f64)]| {
        let mods = ModifierKeys::default();
        let button = MouseButton::Left;
        for (i, &(x, y)) in samples.iter().enumerate() {
            let pos = Point::new(x, y);
            h.input(win, InputEvent::Pointer(PointerInput::Moved { pos, mods }));
            h.advance(0.02);
            if i == 0 {
                h.input(win, InputEvent::Pointer(PointerInput::Down { pos, button, mods }));
                h.advance(0.02);
            }
            if i == samples.len() - 1 {
                h.input(win, InputEvent::Pointer(PointerInput::Up { pos, button, mods }));
                for _ in 0..3 { h.advance(0.02); }
            }
        }
    };
    gesture(&mut h, &[(350., 232.), (319., 326.), (385., 420.)]);
    let p = h.runtime().app().lab.wall().unwrap().points[1];
    let q = View::Perspective.project(p, 0.) + P(648., 147.);
    gesture(&mut h, &[(q.0, q.1), (q.0 + 25., q.1)]);
    assert_eq!(h.runtime().app().lab.selected, Some(1));
    assert_ne!(h.runtime().app().lab.wall().unwrap().points[1], p);
    gesture(&mut h, &[(960., 108.)]);
    assert!(!h.runtime().app().lab.trace.events.is_empty());
    gesture(&mut h, &[(100., 653.), (640., 653.)]);
    assert_eq!(h.runtime().app().lab.clock.tick, 300);
    gesture(&mut h, &[(1193., 108.)]);
    let lab = &h.runtime().app().lab;
    assert_eq!(lab.trace, lab.baseline);
    assert!(lab.draft.is_none() && lab.wall().is_none());
}

#[test]
fn rendered_views_change_together_and_undo_restores_both() {
    let mut d = Desk::default();
    d.dispatch(Edit::Seek(390));
    let cameras = |d: &Desk| {
        let mut cpu = crate::simulation_frame::Frame::new(1280, 800);
        let pixels = cpu.paint(|c| { d.draw(c, uzor::Rect::new(0., 0., 1280., 800.)); }).unwrap();
        [32, 648].map(|x| (147..547).flat_map(|y| {
            let start = 4 * (y * 1280 + x);
            pixels[start..start+2400].iter().copied()
        }).collect::<Vec<_>>())
    };
    let before = cameras(&d);
    evidence::preview(&mut d).unwrap();
    d.dispatch(Edit::Apply);
    let after = cameras(&d);
    let changed = before.iter().zip(&after).map(|(a, b)| {
        a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| p != q).count()
    }).collect::<Vec<_>>();
    println!("changed camera pixels at tick 390: {changed:?}");
    assert!(changed.iter().all(|&count| count > 1000));
    d.dispatch(Edit::Undo);
    assert!(before == cameras(&d));
    if let Some(dir) = std::env::var_os("UZOR_SIMULATION_FRAMES") {
        evidence::export(std::path::Path::new(&dir), false).unwrap();
    }
}
