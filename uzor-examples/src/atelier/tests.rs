use super::*;
use crate::page_app::testing::{click_at,open,Host};

fn click(h:&mut Host<Atelier>, a:Action) {
    let &(_,r)=h.runtime().app().page.hits.iter().find(|(k,_)| *k==a).unwrap();
    click_at(h,r.x+r.width/2.,r.y+r.height/2.);
}

#[test]
fn layer_edits_are_reversible_and_selection_does_not_destroy_redo() {
    let mut h=open(Atelier::new(Scene::Poster));
    click(&mut h,Select(1));
    click(&mut h,Shift(-1));
    click(&mut h,Toggle(2));
    click(&mut h,Palette(2));
    let data=h.runtime().app().page.data;
    assert_eq!(data.shift[1],-1);
    assert!(!data.shown[2]);
    assert_eq!(data.palette,2);
    click(&mut h,Undo);
    click(&mut h,Select(3));
    click(&mut h,Redo);
    assert_eq!(h.runtime().app().page.data,data);
    click(&mut h,Reset);
    assert_eq!(h.runtime().app().page.data,Data::default());
    click(&mut h,Undo);
    assert_eq!(h.runtime().app().page.data,data);
}
#[test]
fn allocation_changes_on_input_and_preserves_every_unit() {
    let mut h=open(Atelier::new(Scene::Budget));
    let before=h.runtime().app().page.allocation();
    assert_eq!(before,[86400,62400,43200,28800,19200]);
    click(&mut h,Select(3));
    click(&mut h,Weight(1));
    let shares=h.runtime().app().page.allocation();
    assert!(shares[3]>before[3] && shares[2]<before[2]);
    assert_eq!(shares.iter().sum::<i64>(),240000);
    click(&mut h,Units(1));
    click(&mut h,Budget(10000));
    assert_eq!(h.runtime().app().page.allocation().iter().sum::<i64>(),250000);
    click(&mut h,Undo);
    assert_eq!(h.runtime().app().page.allocation(),shares);
    click(&mut h,Undo);
    assert_eq!(h.runtime().app().page.allocation(),before);
}
#[test]
fn typed_edits_obey_bounds_and_document_kind() {
    let mut app=Atelier::new(Scene::Budget);
    assert!(!app.activate(Toggle(0)));
    assert!(!app.activate(Select(5)));
    assert!(app.activate(Budget(i32::MIN)));
    assert!(app.activate(Weight(i32::MAX)));
    assert_eq!(app.data.budget,10_000);
    assert_eq!(app.data.weights[0],99);
    assert!(app.activate(Undo));
    assert!(app.activate(Weight(-5)));
    assert!(!app.activate(Redo));
}

#[test]
fn picking_follows_the_curve_even_when_pointer_moves_before_repaint() {
    use uzor::input::{MouseButton,ModifierKeys};
    use uzor_framework::{InputEvent, Point, PointerInput};
    let mut h=open(Atelier::new(Scene::Budget));
    let win=h.snapshot().windows[0].id;
    let (x,y)=h.runtime().app().page.ribbon_point(3,0.64).unwrap();
    let (u,v)=h.runtime().app().page.ribbon_point(4,0.64).unwrap();
    let mods=ModifierKeys::default();
    let pos=Point::new(x,y);
    let button=MouseButton::Left;
    h.input(win,InputEvent::Pointer(PointerInput::Moved {pos,mods}));
    h.advance(0.02);
    h.input(win,InputEvent::Pointer(PointerInput::Down {pos,button,mods}));
    h.advance(0.02);
    h.input(win,InputEvent::Pointer(PointerInput::Up {pos,button,mods}));
    h.input(win,InputEvent::Pointer(PointerInput::Moved {pos:Point::new(u,v),mods}));
    for _ in 0..4 {h.advance(0.02);}
    assert_eq!(h.runtime().app().page.selected(),3);
    for row in 0..5 {
        let (x,y)=h.runtime().app().page.ribbon_point(row,0.37).unwrap();
        click_at(&mut h,x,y);
        assert_eq!(h.runtime().app().page.selected(),row);
    }
}
