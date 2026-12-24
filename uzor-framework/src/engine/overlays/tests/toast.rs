//! Interactive notifications in the shared stack and its embedded adapter.
use super::*;
use crate::embedded::{Delivery, EmbeddedOverlays};
use uzor::input::{InputCoordinator, Sense};

fn notice() -> Rect {
    r(20.0, 30.0, 120.0, 40.0)
}

#[test]
fn independent_slots_share_the_top_tier_without_focus_or_keymap_scopes() {
    let mut e = engine();
    let fx = e.open_interactive_toast(W, Ov::Panel, notice(), Some(t(3.0)), t(1.0));
    assert!(matches!(fx.as_slice(), [OverlayEffect::Opened {
        kind: OverlayKind::Toast, scope: None, modal: false, keymap_scope: false,
        auto_close_at: Some(at), ..
    }] if *at == t(4.0)));
    let first = slot_of(&e, Ov::Panel);
    modal(&mut e, Ov::Settings, r(100., 100., 300., 200.));
    open_at(&mut e, Ov::Menu, OverlayKind::Popup, r(120., 120., 100., 100.));
    e.open_interactive_toast(W, Ov::Confirm, r(60., 30., 80., 40.), None, t(2.0));
    open_at(&mut e, Ov::Ctx, OverlayKind::Toast, notice());
    open_at(&mut e, Ov::Tip, OverlayKind::Tooltip, notice());
    for id in [Ov::Ctx, Ov::Tip] {
        assert!(e.view().get(W, id).unwrap().is_transparent());
    }
    assert_eq!(e.view().top(W).unwrap().id(), Ov::Confirm);
    assert_eq!(e.topmost_at(W, Point::new(25., 35.)).unwrap().id(), Ov::Panel);
    assert_eq!(e.topmost_at(W, Point::new(75., 35.)).unwrap().id(), Ov::Confirm);
    assert_eq!(e.view().snapshot(W).iter().map(|x| x.scope_depth).collect::<Vec<_>>(),
        vec![1, 2, 0, 0, 0, 0]);
    assert_eq!(kroute(&intercept(&mut e, key(KeyCode::Tab, KeyState::Down))),
        KeyRoute::Pass { top_overlay: Some(Ov::Menu), modal_open: true });

    let fx = intercept(&mut e, esc());
    assert_eq!(closes(&fx), vec![(Ov::Confirm, CloseCause::Escape)]);
    assert_eq!(kroute(&fx), KeyRoute::Consumed);
    let rev = e.revision();
    for state in [KeyState::Repeat, KeyState::Down, KeyState::Up] {
        let fx = intercept(&mut e, key(KeyCode::Escape, state));
        assert_eq!(kroute(&fx), KeyRoute::Consumed);
        assert!(closes(&fx).is_empty());
    }
    assert_eq!(e.revision(), rev);
    assert_eq!(slot_of(&e, Ov::Panel), first);
    assert_eq!(closes(&intercept(&mut e, esc())), vec![(Ov::Panel, CloseCause::Escape)]);
    intercept(&mut e, key(KeyCode::Escape, KeyState::Up));
    assert_eq!(closes(&intercept(&mut e, esc())), vec![(Ov::Menu, CloseCause::Escape)]);
}

#[test]
fn toast_takes_only_its_points_and_keeps_capture_after_modal_close() {
    let mut e = engine();
    modal(&mut e, Ov::Settings, r(100., 100., 300., 200.));
    open_at(&mut e, Ov::Menu, OverlayKind::Popup, r(120., 120., 100., 100.));
    e.open_interactive_toast(W, Ov::Panel, notice(), None, t(1.));
    let route = PointerRoute::Overlay { id: Ov::Panel, slot: slot_of(&e, Ov::Panel) };
    for event in [down(25., 32.), moved(300., 180.), up(700., 550.)] {
        let fx = intercept(&mut e, event);
        assert_eq!(proute(&fx), route);
        assert!(closes(&fx).is_empty());
    }
    assert_eq!(proute(&intercept(&mut e, down(15., 15.))), PointerRoute::Consumed);
    assert!(closes(&intercept(&mut e, up(25., 32.))).is_empty());
    assert_eq!(proute(&intercept(&mut e, down(15., 15.))), PointerRoute::Consumed);
    assert_eq!(closes(&intercept(&mut e, up(15., 15.))), vec![(Ov::Menu, CloseCause::Outside)]);
    assert_eq!(proute(&intercept(&mut e, moved(15., 15.))), PointerRoute::Consumed);
    assert_eq!(proute(&intercept(&mut e, down(25., 32.))), route);
    e.apply(OverlayOp::Cmd { cmd: OverlayCmd::Close { win: W, id: Ov::Settings }, now: t(2.) });
    assert_eq!(ids(&e), vec![Ov::Panel]);
    assert_eq!(proute(&intercept(&mut e, up(15., 15.))), route);
    assert_eq!(proute(&intercept(&mut e, moved(15., 15.))), PointerRoute::Pass);
}

#[test]
fn stale_deadline_and_retired_sequence_cannot_hit_a_replacement() {
    let mut e = engine();
    e.open_interactive_toast(W, Ov::Panel, notice(), Some(t(3.)), t(1.));
    let old = slot_of(&e, Ov::Panel);
    e.open_interactive_toast(W, Ov::Tip, r(220., 30., 120., 40.), None, t(1.));
    let other = slot_of(&e, Ov::Tip);
    intercept(&mut e, down(25., 32.));
    let fx = e.open_interactive_toast(W, Ov::Panel, notice(), None, t(2.));
    assert_eq!(closes(&fx), vec![(Ov::Panel, CloseCause::Replaced)]);
    let new = slot_of(&e, Ov::Panel);
    assert_ne!(old, new);
    assert_eq!(slot_of(&e, Ov::Tip), other);
    assert!(e.apply(OverlayOp::Fire { win: W, slot: old }).is_empty());
    let wrong = Intercepted::Pointer(PointerInput::Up {
        button: MouseButton::Right, pos: Point::new(25., 32.), mods: no_mods(),
    });
    for event in [wrong, moved(230., 40.), down(25., 32.), up(25., 32.)] {
        assert_eq!(proute(&intercept(&mut e, event)), PointerRoute::Consumed);
    }
    assert_eq!(proute(&intercept(&mut e, down(25., 32.))),
        PointerRoute::Overlay { id: Ov::Panel, slot: new });
    assert_eq!(closes(&e.apply(OverlayOp::Fire { win: W, slot: new })), vec![(Ov::Panel, CloseCause::Timer)]);
    assert_eq!(proute(&intercept(&mut e, up(25., 32.))), PointerRoute::Consumed);
    assert_eq!(proute(&intercept(&mut e, up(25., 32.))), PointerRoute::Pass);
}

type Host = EmbeddedOverlays<Ov>;

fn stack() -> Host {
    let mut h = Host::new();
    h.viewport(W, viewport());
    for (id, kind, side) in [(Ov::Settings, OverlayKind::Modal, 400.), (Ov::Menu, OverlayKind::Popup, 100.)] {
        h.command(OverlayCmd::Open {
            win: W, id, kind, anchor: None, size: fixed(side, side), policy: None,
        }, t(1.));
    }
    h.open_interactive_toast(W, Ov::Panel, notice(), None, t(1.));
    h
}

fn compose(h: &Host, c: &mut InputCoordinator, close: &str) {
    c.begin_frame_widgets_only();
    c.register("page", viewport(), Sense::CLICK);
    h.compose(W, c, |entry, c, layer| {
        let rect = entry.rect();
        if entry.is_interactive_toast() {
            c.register_on_layer(close, r(rect.x, rect.y, 16., 16.), Sense::CLICK, layer);
            c.register("handle", r(rect.x + 16., rect.y, 64., 24.), Sense::DRAG);
        } else {
            c.register(entry.host_id().clone(), rect, Sense::CLICK_AND_DRAG);
        }
    });
}

fn send(h: &mut Host, c: &InputCoordinator, event: Intercepted) -> (Delivery<Ov>, Option<WidgetId>) {
    let Intercepted::Pointer(input) = event else { unreachable!() };
    h.pointer_with_click(W, c, input)
}

#[test]
fn captured_release_and_click_permission_are_independent() {
    let mut h = stack();
    let mut c = InputCoordinator::new();
    compose(&h, &mut c, "close");
    let close = WidgetId::from("close");
    let wheel = WheelInput {
        pos: Point::new(25., 35.), delta: WheelDelta::Lines { x: 0., y: 1. }, mods: no_mods(),
    };
    assert_eq!(h.wheel(W, &c, wheel).widget, Some(close.clone()));
    assert_eq!(send(&mut h, &c, down(25., 35.)).1, None);
    compose(&h, &mut c, "close");
    assert_eq!(send(&mut h, &c, up(26., 35.)).1, Some(close.clone()));
    assert_eq!(send(&mut h, &c, up(26., 35.)).1, None);

    // Cross the close/drag boundary by only two logical pixels.
    send(&mut h, &c, down(35., 35.));
    let (release, click) = send(&mut h, &c, up(37., 35.));
    assert_eq!(release.widget, Some(close.clone()));
    assert_eq!(click, None);
    send(&mut h, &c, down(25., 35.));
    send(&mut h, &c, moved(400., 300.));
    assert_eq!(send(&mut h, &c, up(25., 35.)).1, None);
    send(&mut h, &c, down(25., 35.));
    compose(&h, &mut c, "new-close");
    assert_eq!(send(&mut h, &c, up(25., 35.)).1, None);
    send(&mut h, &c, down(25., 35.));
    h.cancel(W);
    assert_eq!(send(&mut h, &c, up(25., 35.)).1, None);
    assert!(h.view().get(W, Ov::Menu).is_some());
}

#[test]
fn dragging_does_not_click_or_dismiss_and_respects_the_viewport() {
    let mut h = stack();
    let mut c = InputCoordinator::new();
    compose(&h, &mut c, "close");
    let handle = WidgetId::from("handle");
    assert_eq!(h.view().get(W, Ov::Panel).unwrap().rect(), notice());
    assert_eq!(send(&mut h, &c, down(42., 33.)).0.widget, Some(handle.clone()));
    let (motion, click) = send(&mut h, &c, moved(400., 300.));
    assert_eq!(motion.widget, Some(handle.clone()));
    assert_eq!(click, None);
    h.command(OverlayCmd::Move { win: W, id: Ov::Panel, to: Point::new(780., 590.) }, t(2.));
    assert_eq!(h.view().get(W, Ov::Panel).unwrap().rect(), r(680., 560., 120., 40.));
    compose(&h, &mut c, "close");
    let (release, click) = send(&mut h, &c, up(400., 300.));
    assert_eq!(release.widget, Some(handle));
    assert!(release.effects.is_empty());
    assert_eq!(click, None);
    assert_eq!(h.capture(W), None);
    assert!(h.view().get(W, Ov::Menu).is_some());
    send(&mut h, &c, down(702., 565.));
    assert_eq!(send(&mut h, &c, up(702., 565.)).1, None);
    let blank = send(&mut h, &c, down(790., 590.)).0;
    assert!(matches!(blank.route, PointerRoute::Overlay { id: Ov::Panel, .. }));
    assert_eq!(blank.widget, None);
    assert_eq!(send(&mut h, &c, up(790., 590.)).1, None);
}

#[test]
fn retiring_a_toast_consumes_the_gesture_through_the_matching_release() {
    for cause in [CloseCause::Command, CloseCause::Escape, CloseCause::Timer, CloseCause::Replaced] {
        let mut h = stack();
        let mut c = InputCoordinator::new();
        compose(&h, &mut c, "close");
        let slot = h.view().get(W, Ov::Panel).unwrap().slot();
        send(&mut h, &c, down(25., 35.));
        let fx = match cause {
            CloseCause::Timer => h.expire(W, slot),
            CloseCause::Command => h.command(OverlayCmd::Close { win: W, id: Ov::Panel }, t(2.)),
            CloseCause::Replaced => h.open_interactive_toast(W, Ov::Panel, notice(), None, t(2.)),
            CloseCause::Escape => {
                let Intercepted::Key(k) = esc() else { unreachable!() };
                h.key(W, k).effects
            }
            _ => unreachable!(),
        };
        assert_eq!(closes(&fx), vec![(Ov::Panel, cause)]);
        compose(&h, &mut c, "close");
        assert_eq!(h.capture(W), Some(PointerRoute::Consumed));
        for event in [moved(400., 300.), up(25., 35.)] {
            let (delivery, click) = send(&mut h, &c, event);
            assert_eq!(delivery.route, PointerRoute::Consumed);
            assert!(delivery.widget.is_none() && click.is_none() && delivery.effects.is_empty());
        }
        assert_eq!(h.capture(W), None);
        assert!(h.view().get(W, Ov::Menu).is_some());
        assert!(h.view().modal_open(W));
    }
}

#[test]
fn an_existing_popup_capture_outlives_a_new_toast_over_the_release() {
    let mut h = stack();
    let mut c = InputCoordinator::new();
    compose(&h, &mut c, "close");
    let (press, _) = send(&mut h, &c, down(400., 300.));
    assert!(matches!(press.route, PointerRoute::Overlay { id: Ov::Menu, .. }));
    h.open_interactive_toast(W, Ov::Confirm, r(398., 298., 100., 40.), None, t(2.));
    compose(&h, &mut c, "close");
    for event in [moved(400., 300.), up(400., 300.)] {
        let (delivery, click) = send(&mut h, &c, event);
        assert_eq!(delivery.route, press.route);
        assert_eq!(delivery.widget, press.widget);
        assert_eq!(click, None);
    }
    send(&mut h, &c, down(400., 300.));
    assert_eq!(send(&mut h, &c, up(400., 300.)).1, Some(WidgetId::from("close")));
}

#[test]
fn closing_the_modal_keeps_tooltip_ownership_and_orders_toasts_by_opening() {
    let mut e = engine();
    open_at(&mut e, Ov::Tip, OverlayKind::Tooltip, notice());
    modal(&mut e, Ov::Settings, r(100., 100., 300., 200.));
    open_at(&mut e, Ov::Ctx, OverlayKind::Tooltip, notice());
    e.open_interactive_toast(W, Ov::Panel, notice(), None, t(1.));
    let fx = e.apply(OverlayOp::Cmd {
        cmd: OverlayCmd::Close { win: W, id: Ov::Settings }, now: t(2.),
    });
    assert_eq!(closes(&fx), vec![(Ov::Ctx, CloseCause::Command), (Ov::Settings, CloseCause::Command)]);
    e.open_interactive_toast(W, Ov::Confirm, notice(), None, t(3.));
    assert_eq!(ids(&e), vec![Ov::Panel, Ov::Confirm, Ov::Tip]);
    let newer = PointerRoute::Overlay { id: Ov::Confirm, slot: slot_of(&e, Ov::Confirm) };
    for event in [down(25., 35.), up(25., 35.)] {
        assert_eq!(proute(&intercept(&mut e, event)), newer);
    }
    assert_eq!(closes(&intercept(&mut e, esc())), vec![(Ov::Confirm, CloseCause::Escape)]);
    assert_eq!(e.topmost_at(W, Point::new(25., 35.)).unwrap().id(), Ov::Panel);
}

#[test]
fn focus_loss_and_window_teardown_retire_escape_only_for_that_window() {
    let mut h = stack();
    h.open_interactive_toast(W2, Ov::Panel, notice(), None, t(1.));
    let Intercepted::Key(k) = esc() else { unreachable!() };
    assert_eq!(closes(&h.key(W, k.clone()).effects), vec![(Ov::Panel, CloseCause::Escape)]);
    assert_eq!(closes(&h.key(W2, k.clone()).effects), vec![(Ov::Panel, CloseCause::Escape)]);
    h.cancel(W);
    assert_eq!(closes(&h.key(W, k.clone()).effects), vec![(Ov::Menu, CloseCause::Escape)]);
    assert_eq!(h.key(W2, k.clone()).route, PointerRoute::Consumed);
    h.close_window(W2);
    assert_eq!(h.key(W2, k).route, PointerRoute::Pass);
}

#[test]
fn the_hit_slot_owns_the_sense_even_when_two_toasts_reuse_a_local_id() {
    let mut h = stack();
    h.open_interactive_toast(W, Ov::Confirm, r(200., 30., 120., 40.), None, t(1.));
    let mut c = InputCoordinator::new();
    c.begin_frame_widgets_only();
    h.compose(W, &mut c, |entry, c, _| {
        if entry.is_interactive_toast() {
            let sense = if entry.id() == Ov::Panel { Sense::DRAG } else { Sense::CLICK };
            c.register("action", entry.rect(), sense);
        }
    });
    let action = WidgetId::from("action");
    assert_eq!(send(&mut h, &c, down(25., 35.)).0.widget, Some(action.clone()));
    assert_eq!(send(&mut h, &c, up(25., 35.)).1, None);
    send(&mut h, &c, down(205., 35.));
    assert_eq!(send(&mut h, &c, up(205., 35.)).1, Some(action));
    let pos = Point::new(205., 35.);
    let press = PointerInput::Down { button: MouseButton::Right, pos, mods: no_mods() };
    let release = PointerInput::Up { button: MouseButton::Right, pos, mods: no_mods() };
    h.pointer(W, &c, press);
    assert_eq!(h.pointer_with_click(W, &c, release).1, None);
}

#[test]
fn ordinary_opens_do_not_opt_in_and_keep_explicit_escape_policy() {
    let mut e = engine();
    e.open_interactive_toast(W, Ov::Panel, notice(), None, t(1.));
    let policy = OverlayPolicy {
        dismiss_on_escape: true, ..OverlayPolicy::for_kind(OverlayKind::Toast)
    };
    open_with(&mut e, Ov::Tip, OverlayKind::Toast, None, fixed(800., 600.), Some(policy));
    assert_eq!(e.topmost_at(W, Point::new(25., 35.)).unwrap().id(), Ov::Panel);
    assert_eq!(closes(&intercept(&mut e, esc())), vec![(Ov::Panel, CloseCause::Escape)]);
    intercept(&mut e, key(KeyCode::Escape, KeyState::Up));
    assert!(matches!(e.hit(W, Point::new(25., 35.)), OverlayHit::None));
    assert_eq!(closes(&intercept(&mut e, esc())), vec![(Ov::Tip, CloseCause::Escape)]);
}
