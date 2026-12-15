use super::*;
use crate::page_app::testing::{Host, open, click_at};

fn pick(h:&mut Host<Show>, action:Action) {
    let &(_,b)=h.runtime().app().page.hits.iter().find(|(a,_)|*a==action)
        .unwrap_or_else(||panic!("no hit for {action:?}"));
    click_at(h,b.x+b.width/2.,b.y+b.height/2.);
}

#[test]
fn live_chart_and_table_share_absolute_sheet_coordinates() {
    let mut h=open(Show::default());
    pick(&mut h, Station(4));
    pick(&mut h, Action::Page(1));
    assert_eq!(h.runtime().app().page.selected(),Some((4,3)));
    pick(&mut h, Action::Cell((3,1)));
    pick(&mut h, Action::Mark(5));
    assert_eq!(h.runtime().app().page.selected(),Some((5,1)));
    let before=h.runtime().app().page.n(7,5);
    pick(&mut h, Change(1));
    assert_eq!(h.runtime().app().page.n(7,5),before+210+150);
    pick(&mut h, Action::Page(2));
    assert_eq!(h.runtime().app().page.selected(),Some((5,5)));
    pick(&mut h, Action::Cell((5,4)));
    pick(&mut h, Enter);
    for a in [Calculate(Key::Digit(2)),Calculate(Key::Digit(2)),Calculate(Key::Digit(0)),Commit] {pick(&mut h,a);}
    assert_eq!(h.runtime().app().page.n(5,5),87*220);
    assert_eq!(h.runtime().app().page.n(7,5),before+360+870);
    pick(&mut h, Undo);
    assert_eq!(h.runtime().app().page.n(7,5),before+360);
    pick(&mut h, Action::Page(1));
    assert_eq!(h.runtime().app().page.selected(),Some((5,1)));
    pick(&mut h, Redo);
    assert_eq!(h.runtime().app().page.n(7,5),before+1230);
}

#[test]
fn static_mode_has_page_controls_and_keeps_edits_out() {
    let mut s=Show::default();
    s.activate(Action::Page(1));
    s.activate(Action::Cell((2,1)));
    assert!(s.activate(Still));
    for action in [Change(1),Enter,Station(5),Action::Cell((2,2)),Action::Mark(4),Undo,Calculate(Key::Digit(5))] {
        assert!(!s.activate(action));
    }
    assert!(s.activate(Action::Page(2)));
    assert!(s.activate(Still));
    assert!(!s.activate(Change(1)));
    assert_eq!(s.row(),2);
    assert_eq!(s.n(2,1),48);
}

#[test]
fn chart_refresh_is_limited_to_rebinding_and_writes() {
    fn series(s:&Show)->std::sync::Arc<uzor_office::linked::Snapshot> {
        let doc=s.deck.objects(s.page).unwrap();
        let (_,b)=s.pair().unwrap().resolve(doc).unwrap();
        s.views.chart(b).unwrap().as_ref().unwrap().clone()
    }
    let mut s=Show::default();
    s.activate(Action::Page(1));
    let before=series(&s);
    s.activate(Action::Mark(3));
    s.activate(Action::Style(Kind::Bars));
    assert!(std::sync::Arc::ptr_eq(&before,&series(&s)));
    s.activate(Action::Cell((3,1)));
    let entries=series(&s);
    assert!(!std::sync::Arc::ptr_eq(&before,&entries));
    s.activate(Change(1));
    assert_ne!(entries.values,series(&s).values);
    s.activate(Action::Cell((3,3)));
    assert_eq!(s.n(3,3),163);
    assert_eq!(series(&s).values[2].to_string(),"163");
}

#[test]
fn invalid_edits_do_not_damage_other_stops_or_formulas() {
    let mut s=Show::default();
    s.activate(Action::Page(1));
    s.activate(Action::Cell((2,2)));
    assert!(s.activate(Change(100)));
    assert!(s.warning.is_some());
    assert_eq!(s.n(2,2),12);
    assert!(!s.sheet.can_undo());
    s.activate(Action::Cell((6,3)));
    assert!(!s.activate(Enter));
    assert!(!s.activate(Calculate(Key::Digit(7))));
    assert_eq!(s.n(6,3),57);
}

#[test]
fn reload_keeps_live_references_and_legacy_slides() {
    let legacy:Presentation=serde_json::from_str(r#"{"slides":[{"title":"past","asset":"pic"}]}"#).unwrap();
    assert_eq!(legacy.slides[0].asset,"pic");
    assert_eq!(legacy.connections(0).count(),0);
    assert!(legacy.objects(0).unwrap().objects().is_empty());
    let mut s=Show::default();
    s.activate(Action::Page(1));
    s.activate(Action::Cell((2,2)));
    let saved=serde_json::to_string(&s.deck).unwrap();
    assert!(!saved.contains("values"));
    let p:Presentation=serde_json::from_str(&saved).unwrap();
    let pair=p.connections(1).next().unwrap();
    assert_eq!(pair.cell(p.objects(1).unwrap(),5),Ok((5,2)));
    let cells=RangeView::fitted(Range::new((6,3),(11,5)),Area{x:10.,y:15.,width:219.,height:292.}).unwrap();
    assert_eq!(cells.hit(228.,306.),Some((11,5)));
    assert_eq!(cells.hit(229.,306.),None);
    assert_eq!(cells.cells().count(),18);
    assert!(RangeView::fitted(Range::new((1,1),(257,5)),Area{x:0.,y:0.,width:500.,height:500.}).is_none());
}

#[test]
fn presentation_traces_the_real_calculation_in_both_directions() {
    let mut h=open(Show::default());
    pick(&mut h,Action::Page(2));
    assert_eq!(h.runtime().app().page.n(7,5),114650);
    pick(&mut h,Action::Follow((3,3)));
    assert_eq!(h.runtime().app().page.page(),1);
    pick(&mut h,Action::Follow((3,1)));
    for _ in 0..10 { pick(&mut h,Change(1)); }
    assert_eq!(h.runtime().app().page.n(3,3),172);
    pick(&mut h,Action::Follow((3,3)));
    pick(&mut h,Action::Page(2));
    assert_eq!(h.runtime().app().page.n(3,5),41280);
    assert_eq!(h.runtime().app().page.n(7,5),122450);
    pick(&mut h,Action::Follow((3,4)));
    assert_eq!(h.runtime().app().page.selected(),Some((3,4)));
    pick(&mut h,Action::Follow((3,5)));
    pick(&mut h,Undo);
    assert_eq!(h.runtime().app().page.n(7,5),121670);
    for _ in 1..10 { pick(&mut h,Undo); }
    assert_eq!(h.runtime().app().page.n(7,5),114650);
}

#[test]
fn train_can_hold_any_frame_and_updates_the_live_record_on_arrival() {
    let mut s=Show::default();
    s.tick(5_000);
    assert!(!s.playing());
    assert_eq!(s.trip.position(),2.);
    assert!(s.activate(Action::Travel));
    s.tick(6_225);
    assert!(s.activate(Action::Travel));
    assert_eq!(s.trip.position(),2.5);
    s.tick(90_000);
    assert_eq!(s.trip.position(),2.5);
    s.activate(Action::Travel);
    s.tick(90_775);
    assert_eq!(s.row(),4);
    s.activate(Action::Page(1));
    assert!(!s.playing());
    assert_eq!(s.selected(),Some((4,3)));
    s.activate(Action::Page(0));
    s.activate(Action::Travel);
    s.activate(Station(2));
    assert_eq!(s.trip.position(),1.);
    assert!(!s.playing());
    s.activate(Still);
    assert!(!s.activate(Action::Travel));
}

#[test]
fn calculator_commits_only_valid_results_and_cancel_keeps_the_sheet() {
    let mut s=Show::default();
    s.activate(Action::Page(1));
    s.activate(Action::Cell((3,1)));
    for a in [Enter,Calculate(Key::Divide),Calculate(Key::Digit(2)),Commit] {assert!(s.activate(a));}
    assert!(s.warning.is_some());
    assert_eq!(s.n(3,1),75);
    assert!(s.activate(Cancel));
    for a in [Enter,Calculate(Key::Add),Calculate(Key::Digit(1)),Calculate(Key::Digit(0)),Commit] {
        assert!(s.activate(a));
    }
    assert_eq!(s.n(7,5),122450);
    assert!(s.activate(Undo));
    assert_eq!(s.n(3,1),75);
}
