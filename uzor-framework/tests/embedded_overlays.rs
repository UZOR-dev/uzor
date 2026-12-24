//! Public API example for a pre-existing window. No driver, runtime or OS input.
use uzor::input::{InputCoordinator, KeyCode, LayerId, MouseButton, Sense};
use uzor::render::RenderContext;
use uzor::testing::RecordingRenderContext;
use uzor::{Rect, WidgetId};
use uzor_framework::embedded::{EmbeddedOverlays, OverlayEffect, OverlayHit, OverlayKind, PointerRoute};
use uzor_framework::{
    CloseCause, KeyInput, KeyState, OverlayCmd, OverlaySize, Point, PointerInput, Seconds,
    WheelDelta, WheelInput, WindowId,
};

const WIN: WindowId = WindowId::FIRST;
const OTHER: WindowId = WindowId(2);
type Host = EmbeddedOverlays<&'static str>;

fn open(host: &mut Host, win: WindowId, id: &'static str, kind: OverlayKind, side: f64) {
    host.command(OverlayCmd::Open {
        win, id, kind, anchor: None,
        size: OverlaySize::Fixed { width: side, height: side }, policy: None,
    }, Seconds(1.0));
}

fn pair() -> Host {
    let mut host = Host::new();
    host.viewport(WIN, Rect::new(0., 0., 400., 300.));
    open(&mut host, WIN, "editor", OverlayKind::Modal, 200.);
    open(&mut host, WIN, "child", OverlayKind::ColorPicker, 80.);
    host
}

fn paint(host: &Host, c: &mut InputCoordinator, renderer: &mut dyn RenderContext) {
    // The host owns begin/end and registers its existing UI just once.
    c.begin_frame_widgets_only();
    let bounds = Rect::new(0., 0., 400., 300.);
    let chrome = LayerId::new("shell");
    c.push_layer_ex(chrome.clone(), u32::MAX, false, true);
    c.set_default_layer(Some(chrome));
    c.register("background", bounds, Sense::CLICK);
    host.compose(WIN, c, |entry, c, layer| {
        let r = entry.rect();
        renderer.fill_rect(r.x, r.y, r.width, r.height);
        if entry.id() == "child" {
            c.register_on_layer("slider", Rect::new(r.x, r.y, 48., 48.), Sense::CLICK_AND_DRAG, layer);
        } else {
            c.register(entry.id(), r, Sense::CLICK);
        }
    });
    c.register("footer", Rect::new(2., 2., 10., 10.), Sense::CLICK);
}

fn down(x: f64, y: f64) -> PointerInput {
    PointerInput::Down { pos: Point::new(x, y), button: MouseButton::Left, mods: Default::default() }
}
fn up(x: f64, y: f64) -> PointerInput {
    PointerInput::Up { pos: Point::new(x, y), button: MouseButton::Left, mods: Default::default() }
}
fn scroll(x: f64, y: f64) -> WheelInput {
    WheelInput { pos: Point::new(x, y), delta: WheelDelta::Lines { x: 0., y: 1. }, mods: Default::default() }
}
fn esc(state: KeyState) -> KeyInput {
    KeyInput { code: KeyCode::Escape, state, mods: Default::default(), text: None }
}

#[test]
fn existing_coordinator_uses_actual_stack_and_bounds() {
    let mut host = pair();
    open(&mut host, WIN, "tip", OverlayKind::Tooltip, 100.);
    let layers: Vec<_> = host.view().stack(WIN).map(|e| (e.id(), e.rect())).collect();
    assert_eq!(layers[0], ("editor", Rect::new(100.,50.,200.,200.)));
    assert_eq!(layers[1], ("child", Rect::new(160.,110.,80.,80.)));
    assert_eq!(layers[2].0, "tip");
    let mut c = InputCoordinator::new();
    let mut r = RecordingRenderContext::new();
    paint(&host, &mut c, &mut r);
    assert_eq!(c.widgets_count(), 5);
    assert_eq!(r.ops.len(), 3);
    assert_eq!(c.hit_test_now(175.,120.), Some(WidgetId::from("slider")));
    assert_eq!(c.hit_test_now(230.,170.), None); // blank part of the child
    assert_eq!(c.hit_test_now(125.,100.), Some(WidgetId::from("editor")));
    assert_eq!(c.hit_test_now(4.,4.), None); // even high-z chrome is shielded
    assert!(matches!(host.view().hit(WIN, Point::new(4.,4.)), OverlayHit::Shielded { id: "editor", .. }));
    let w = host.wheel(WIN, &c, scroll(175.,120.));
    assert!(matches!(w.route, PointerRoute::Overlay { id: "child", .. }));
    assert_eq!(w.widget, Some(WidgetId::from("slider")));
    assert_eq!(host.wheel(WIN, &c, scroll(3.,3.)).route, PointerRoute::Consumed);
    assert!(matches!(host.wheel(WIN, &c, scroll(130.,100.)).route, PointerRoute::Overlay { id: "editor", .. }));
}

#[test]
fn nested_input_clips_follow_scroll_without_stealing_a_captured_release() {
    let mut host = Host::new();
    let bounds = Rect::new(0., 0., 800., 800.);
    host.viewport(WIN, bounds);
    open(&mut host, WIN, "editor", OverlayKind::Modal, 800.);
    let mut c = InputCoordinator::new();
    let compose = |host: &Host, c: &mut InputCoordinator, y| {
        c.begin_frame_widgets_only();
        c.register("background", bounds, Sense::CLICK);
        host.compose(WIN, c, |_, c, layer| {
            c.register("header", Rect::new(20., 195., 300., 45.5), Sense::CLICK);
            c.with_clip(Rect::new(20., 240.5, 300., 354.), |c| {
                c.with_clip(Rect::new(50., 180., 240., 600.), |c| {
                    c.register_on_layer("slider", Rect::new(20., y, 300., 40.), Sense::CLICK_AND_DRAG, layer);
                    c.register("hidden", Rect::new(20., 620., 300., 40.), Sense::CLICK);
                    c.register("far", Rect::new(20., 1490.5, 300., 40.), Sense::CLICK);
                });
            });
            c.register("footer", Rect::new(20., 680., 300., 40.), Sense::CLICK);
        });
    };
    compose(&host, &mut c, 210.5);
    let slider = WidgetId::from("slider");
    assert_eq!(c.widget_rect(&slider), Some(Rect::new(20., 210.5, 300., 40.)));
    assert_eq!(c.widget_visible_rect(&slider), Some(Rect::new(50., 240.5, 240., 10.)));
    assert_eq!(c.hit_test_now(60., 1500.), None);
    assert_eq!(c.hit_test_now(60., 700.), Some(WidgetId::from("footer")));
    for (x, y) in [(30., 245.), (60., 630.)] {
        assert_eq!(c.hit_test_now(x, y), None);
        let blank = host.pointer(WIN, &c, down(x, y));
        assert!(matches!(blank.route, PointerRoute::Overlay { id: "editor", .. }));
        assert_eq!(blank.widget, None);
        assert_eq!(host.pointer(WIN, &c, up(x, y)).widget, None);
        assert_eq!(host.wheel(WIN, &c, scroll(x, y)).widget, None);
    }
    let header = WidgetId::from("header");
    assert_eq!(host.wheel(WIN, &c, scroll(60., 230.)).widget, Some(header.clone()));
    assert_eq!(host.pointer(WIN, &c, down(60., 230.)).widget, Some(header.clone()));
    assert_eq!(host.pointer(WIN, &c, up(60., 230.)).widget, Some(header.clone()));
    assert_eq!(host.wheel(WIN, &c, scroll(60., 245.)).widget, Some(slider.clone()));
    assert_eq!(host.pointer(WIN, &c, down(60., 245.)).widget, Some(slider.clone()));
    compose(&host, &mut c, 150.);
    assert_eq!(c.widget_visible_rect(&slider), None);
    assert_eq!(host.wheel(WIN, &c, scroll(60., 230.)).widget, Some(header.clone()));
    let moved = PointerInput::Moved { pos: Point::new(60., 230.), mods: Default::default() };
    assert_eq!(host.pointer(WIN, &c, moved).widget, Some(slider.clone()));
    assert_eq!(host.pointer(WIN, &c, up(60., 230.)).widget, Some(slider));
    assert_eq!(host.capture(WIN), None);
    assert_eq!(c.hit_test_now(60., 230.), Some(header));
}

#[test]
fn outside_closes_just_the_child_and_never_retargets_its_release() {
    let mut host = pair();
    let mut c = InputCoordinator::new();
    paint(&host, &mut c, &mut RecordingRenderContext::new());
    let press = host.pointer(WIN, &c, down(125.,100.));
    assert_eq!(press.route, PointerRoute::Consumed);
    assert_eq!(host.view().len(WIN), 2);
    let release = host.pointer(WIN, &c, up(125.,100.));
    assert_eq!(release.route, PointerRoute::Consumed);
    assert_eq!(release.widget, None);
    assert!(matches!(release.effects.as_slice(), [OverlayEffect::Closed { id: "child", cause: CloseCause::Outside, .. }]));
    assert_eq!(host.view().len(WIN), 1);
    paint(&host, &mut c, &mut RecordingRenderContext::new());
    assert_eq!(c.widgets_count(), 3);
    assert_eq!(host.pointer(WIN, &c, down(125.,100.)).widget, Some(WidgetId::from("editor")));
    assert_eq!(host.pointer(WIN, &c, up(125.,100.)).widget, Some(WidgetId::from("editor")));
}

#[test]
fn drag_is_captured_by_the_original_widget_and_cancel_forgets_it() {
    let mut host = pair();
    let mut c = InputCoordinator::new();
    paint(&host, &mut c, &mut RecordingRenderContext::new());
    let start = host.pointer(WIN, &c, down(175.,120.));
    assert_eq!(host.capture(WIN), Some(start.route));
    for event in [PointerInput::Moved { pos: Point::new(2.,1.), mods: Default::default() }, up(2.,1.)] {
        let d = host.pointer(WIN, &c, event);
        assert_eq!(d.route, start.route);
        assert_eq!(d.widget, Some(WidgetId::from("slider")));
        assert!(d.effects.is_empty());
    }
    assert_eq!(host.capture(WIN), None);
    host.pointer(WIN, &c, down(2.,2.));
    host.cancel(WIN);
    assert_eq!(host.capture(WIN), None);
    assert!(host.pointer(WIN, &c, up(2.,2.)).effects.is_empty());
    assert_eq!(host.view().len(WIN), 2);
}

#[test]
fn closed_or_reopened_control_cannot_transfer_a_gesture() {
    let mut host = pair();
    let mut c = InputCoordinator::new();
    paint(&host, &mut c, &mut RecordingRenderContext::new());
    host.pointer(WIN, &c, down(175.,120.));
    let old = host.view().get(WIN, "child").unwrap().slot();
    open(&mut host, WIN, "child", OverlayKind::ColorPicker, 80.);
    assert_ne!(old, host.view().get(WIN, "child").unwrap().slot());
    assert_eq!(host.capture(WIN), Some(PointerRoute::Consumed));
    assert!(host.expire(WIN, old).is_empty());
    assert_eq!(host.pointer(WIN, &c, up(175.,120.)).route, PointerRoute::Consumed);
    assert_eq!(host.pointer(WIN, &c, down(175.,120.)).widget, None); // stale registrations
    host.command(OverlayCmd::CloseTop { win: WIN }, Seconds(2.));
    assert_eq!(host.pointer(WIN, &c, up(125.,100.)).route, PointerRoute::Consumed);
    assert_eq!(host.view().top(WIN).unwrap().id(), "editor");
}

#[test]
fn nested_modal_escape_shields_its_parent_and_other_windows() {
    let mut host = pair();
    host.command(OverlayCmd::CloseTop { win: WIN }, Seconds(2.));
    open(&mut host, WIN, "dialog", OverlayKind::Modal, 80.);
    let mut c = InputCoordinator::new();
    paint(&host, &mut c, &mut RecordingRenderContext::new());
    assert_eq!(host.pointer(WIN, &c, down(125.,100.)).route, PointerRoute::Consumed);
    assert_eq!(host.wheel(OTHER, &c, scroll(125.,100.)).route, PointerRoute::Pass);
    let d = host.key(WIN, esc(KeyState::Down));
    assert_eq!(d.route, PointerRoute::Consumed);
    assert!(matches!(d.effects.as_slice(), [OverlayEffect::Closed { id: "dialog", cause: CloseCause::Escape, .. }]));
    for state in [KeyState::Repeat, KeyState::Up] {
        let d = host.key(WIN, esc(state));
        assert_eq!(d.route, PointerRoute::Consumed);
        assert!(d.effects.is_empty());
    }
    assert_eq!(host.pointer(WIN, &c, up(125.,100.)).route, PointerRoute::Consumed);
    assert_eq!(host.view().top(WIN).unwrap().id(), "editor");
    assert_eq!(host.key(OTHER, esc(KeyState::Down)).route, PointerRoute::Pass);
    host.close_window(WIN);
    assert!(host.view().is_empty(WIN));
    assert_eq!(host.capture(WIN), None);
}

#[test]
fn placement_reclamps_and_outside_click_blocks_scoped_content() {
    let mut host = Host::new();
    host.viewport(WIN, Rect::new(0.,0.,400.,300.));
    open(&mut host, WIN, "child", OverlayKind::ColorPicker, 100.);
    host.command(OverlayCmd::Move { win: WIN, id: "child", to: Point::new(399.,299.) }, Seconds(2.));
    host.resize(WIN, "child", 120., 80.);
    // The move is clamped at 300,200 first. Resizing keeps that y origin.
    assert_eq!(host.view().get(WIN,"child").unwrap().rect(), Rect::new(280.,200.,120.,80.));
    let mut c = InputCoordinator::new();
    paint(&host, &mut c, &mut RecordingRenderContext::new());
    let all = Rect::new(0.,0.,400.,300.);
    c.push_scoped_region("area", all).register("background", all, Sense::CLICK);
    assert_eq!(c.hit_test_now(290.,225.), Some(WidgetId::from("slider")));
    assert_eq!(c.hit_test_now(389.,275.), None);
    assert_eq!(c.hit_test_now(389.,285.), Some(WidgetId::from("area:background")));
    assert_eq!(host.pointer(WIN, &c, down(-5.,20.)).route, PointerRoute::Consumed);
    assert_eq!(host.pointer(WIN, &c, up(290.,225.)).route, PointerRoute::Consumed);
    assert_eq!(host.view().len(WIN), 1);
    assert_eq!(host.pointer(WIN, &c, down(-5.,20.)).route, PointerRoute::Consumed);
    assert_eq!(host.pointer(WIN, &c, up(-5.,20.)).route, PointerRoute::Consumed);
    assert!(host.view().is_empty(WIN));
    assert_eq!(host.pointer(WIN, &c, down(125.,100.)).route, PointerRoute::Pass);
    assert_eq!(host.pointer(WIN, &c, up(125.,100.)).route, PointerRoute::Pass);
}

#[test]
fn embedded_click_owner_matches_the_surface_hit_even_over_a_scoped_button() {
    use uzor::testing::TestHarness;
    let mut host = Host::new();
    let bounds = Rect::new(0., 0., 400., 300.);
    host.viewport(WIN, bounds);
    open(&mut host, WIN, "child", OverlayKind::ColorPicker, 80.);
    let frame = |h: &mut TestHarness| h.frame(|c, _| {
        c.push_scoped_region("area", bounds).register("background", bounds, Sense::CLICK);
        host.compose(WIN, c, |entry, c, layer| {
            let r = entry.rect();
            c.register_on_layer("slider", Rect::new(r.x, r.y, 48., 48.), Sense::CLICK_AND_DRAG, layer);
        });
    }).1;
    let mut h = TestHarness::new();
    frame(&mut h);
    // Empty surface, its active control, then the uncovered scoped widget.
    for (x, y, expected) in [(235., 185., None), (175., 120., Some("slider")), (125., 100., Some("area:background"))] {
        assert_eq!(h.coordinator.hit_test_now(x, y), expected.map(WidgetId::from));
        h.events.tick(0.5).click(x, y);
        let activated: Vec<_> = frame(&mut h).responses.into_iter()
            .filter_map(|(id, r)| r.clicked.then_some(id)).collect();
        assert_eq!(activated, expected.map(WidgetId::from).into_iter().collect::<Vec<_>>(), "at ({x}, {y})");
    }
}

fn compose_notices(host: &Host, c: &mut InputCoordinator) {
    c.begin_frame_widgets_only();
    c.register("page", Rect::new(0., 0., 400., 300.), Sense::CLICK);
    host.compose(WIN, c, |entry, c, layer| {
        let r = entry.rect();
        c.register(entry.id(), r, Sense::CLICK_AND_DRAG);
        if entry.kind() == OverlayKind::Toast && !entry.is_transparent() {
            let close = WidgetId::from(format!("{}-close", entry.id()));
            c.register_on_layer(close, Rect::new(r.right() - 24., r.y, 24., 24.), Sense::CLICK, layer);
        }
    });
}

fn notice() -> Rect { Rect::new(110., 66., 100., 38.) }

#[test]
fn interactive_toast_owns_its_close_button_without_dismissing_the_popup_below() {
    let mut host = pair();
    let mut c = InputCoordinator::new();
    let fx = host.open_interactive_toast(WIN, "notice", notice(), Some(Seconds(4.)), Seconds(2.));
    assert!(matches!(fx.as_slice(), [OverlayEffect::Opened {
        id: "notice", kind: OverlayKind::Toast, scope: None, modal: false,
        auto_close_at: Some(Seconds(6.)), ..
    }]));
    // A pre-existing, fully specified policy still compiles. A deadline alone
    // must not make an ordinary toast interactive.
    open(&mut host, WIN, "tip", OverlayKind::Tooltip, 260.);
    host.command(OverlayCmd::Open {
        win: WIN, id: "passive", kind: OverlayKind::Toast, anchor: None,
        size: OverlaySize::Fixed { width: 260., height: 260. },
        policy: Some(uzor_framework::OverlayPolicy {
            modal: false, dismiss_on_outside: false, dismiss_on_escape: false,
            restore_focus: false, auto_close_after: Some(Seconds(4.)), keymap_scope: false,
        }),
    }, Seconds(2.));
    compose_notices(&host, &mut c);
    let slot = host.view().get(WIN, "notice").unwrap().slot();
    let route = PointerRoute::Overlay { id: "notice", slot };
    let close = WidgetId::from("notice-close");
    assert_eq!(host.wheel(WIN, &c, scroll(200., 78.)).route, route);
    assert_eq!(c.hit_test_now(200., 78.), Some(close.clone()));
    let (press, click) = host.pointer_with_click(WIN, &c, down(200., 78.));
    assert_eq!((press.route, press.widget, click), (route, Some(close.clone()), None));
    assert!(press.effects.is_empty());
    let (release, click) = host.pointer_with_click(WIN, &c, up(200., 78.));
    assert_eq!((release.route, click), (route, Some(close)));
    assert!(release.effects.is_empty());
    host.command(OverlayCmd::Close { win: WIN, id: "notice" }, Seconds(3.));
    compose_notices(&host, &mut c);
    assert_eq!(c.hit_test_now(200., 150.), Some(WidgetId::from("child")));
    assert!(host.view().get(WIN, "editor").is_some());
    assert!(host.view().get(WIN, "child").is_some());
}

#[test]
fn toast_drag_carries_up_beyond_the_window_without_a_click() {
    let mut host = pair();
    let mut c = InputCoordinator::new();
    host.open_interactive_toast(WIN, "notice", notice(), None, Seconds(2.));
    compose_notices(&host, &mut c);
    let (start, _) = host.pointer_with_click(WIN, &c, down(125., 84.));
    assert_eq!(start.widget, Some(WidgetId::from("notice")));
    let moved = PointerInput::Moved { pos: Point::new(245., 180.), mods: Default::default() };
    let (motion, click) = host.pointer_with_click(WIN, &c, moved);
    assert_eq!((motion.route, motion.widget, click), (start.route, start.widget.clone(), None));
    host.command(OverlayCmd::Move { win: WIN, id: "notice", to: Point::new(230., 162.) }, Seconds(3.));
    compose_notices(&host, &mut c);
    assert_eq!(host.view().get(WIN, "notice").unwrap().rect(), Rect::new(230., 162., 100., 38.));
    let (release, click) = host.pointer_with_click(WIN, &c, up(430., 360.));
    assert_eq!((release.route, release.widget, click), (start.route, start.widget, None));
    assert!(release.effects.is_empty());
    assert_eq!(host.capture(WIN), None);
    assert_eq!(host.view().len(WIN), 3);
    // A captured release is not permission to close a different target.
    host.pointer_with_click(WIN, &c, down(318., 174.));
    let (release, click) = host.pointer_with_click(WIN, &c, up(248., 174.));
    assert_eq!(release.widget, Some(WidgetId::from("notice-close")));
    assert_eq!(click, None);
}

#[test]
fn toast_replacement_or_expiry_consumes_the_old_release_even_over_a_live_target() {
    for replace in [false, true] {
        let mut host = Host::new();
        host.viewport(WIN, Rect::new(0., 0., 400., 300.));
        let mut c = InputCoordinator::new();
        host.open_interactive_toast(WIN, "notice", notice(), Some(Seconds(1.)), Seconds(1.));
        let slot = host.view().get(WIN, "notice").unwrap().slot();
        compose_notices(&host, &mut c);
        host.pointer_with_click(WIN, &c, down(200., 78.));
        if replace {
            host.open_interactive_toast(WIN, "notice", notice(), None, Seconds(1.5));
            assert!(host.expire(WIN, slot).is_empty());
        } else {
            assert!(matches!(host.expire(WIN, slot).as_slice(),
                [OverlayEffect::Closed { cause: CloseCause::Timer, .. }]));
        }
        compose_notices(&host, &mut c);
        assert!(c.hit_test_now(200., 78.).is_some());
        let (release, click) = host.pointer_with_click(WIN, &c, up(200., 78.));
        assert_eq!((release.route, release.widget, click), (PointerRoute::Consumed, None, None));
        assert!(release.effects.is_empty());
        assert_eq!(host.capture(WIN), None);
        if !replace {
            assert_eq!(host.pointer(WIN, &c, down(200., 78.)).route, PointerRoute::Pass);
        }
    }
}

#[test]
fn interactive_toasts_stack_without_changing_outside_or_escape_for_lower_layers() {
    let mut host = pair();
    let mut c = InputCoordinator::new();
    for name in ["first", "second"] {
        host.open_interactive_toast(WIN, name, notice(), None, Seconds(2.));
    }
    open(&mut host, WIN, "passive", OverlayKind::Toast, 260.);
    open(&mut host, WIN, "tip", OverlayKind::Tooltip, 260.);
    compose_notices(&host, &mut c);
    assert_eq!(c.hit_test_now(200., 78.), Some(WidgetId::from("second-close")));
    // Outside both notices, the child still owns input and outside dismiss.
    assert_eq!(host.wheel(WIN, &c, scroll(200., 150.)).widget, Some(WidgetId::from("child")));
    assert_eq!(host.pointer(WIN, &c, down(130., 130.)).route, PointerRoute::Consumed);
    assert!(matches!(host.pointer(WIN, &c, up(130., 130.)).effects.as_slice(),
        [OverlayEffect::Closed { id: "child", cause: CloseCause::Outside, .. }]));
    for name in ["second", "first"] {
        compose_notices(&host, &mut c);
        assert_eq!(host.pointer(WIN, &c, down(130., 130.)).widget, Some(WidgetId::from("editor")));
        host.pointer(WIN, &c, up(130., 130.));
        assert_eq!(host.key(OTHER, esc(KeyState::Down)).route, PointerRoute::Pass);
        let d = host.key(WIN, esc(KeyState::Down));
        assert!(matches!(d.effects.as_slice(),
            [OverlayEffect::Closed { id, cause: CloseCause::Escape, .. }] if *id == name));
        for state in [KeyState::Repeat, KeyState::Up] {
            let d = host.key(WIN, esc(state));
            assert_eq!(d.route, PointerRoute::Consumed);
            assert!(d.effects.is_empty());
        }
    }
    assert!(host.view().get(WIN, "editor").is_some());
    assert!(host.view().get(WIN, "passive").unwrap().is_transparent());
    assert!(host.view().get(WIN, "tip").unwrap().is_transparent());
}

#[test]
fn closing_the_modal_does_not_pin_an_old_toast_above_future_notifications() {
    let mut host = pair();
    let mut c = InputCoordinator::new();
    host.open_interactive_toast(WIN, "old", notice(), None, Seconds(2.));
    let old = host.view().get(WIN, "old").unwrap().slot();
    host.command(OverlayCmd::Close { win: WIN, id: "editor" }, Seconds(3.));
    assert_eq!(host.view().len(WIN), 1);
    host.open_interactive_toast(WIN, "new", notice(), None, Seconds(4.));
    compose_notices(&host, &mut c);
    assert_eq!(host.view().stack(WIN).map(|e| e.id()).collect::<Vec<_>>(), ["old", "new"]);
    assert_eq!(c.hit_test_now(200., 78.), Some(WidgetId::from("new-close")));
    assert!(matches!(host.key(WIN, esc(KeyState::Down)).effects.as_slice(),
        [OverlayEffect::Closed { id: "new", cause: CloseCause::Escape, .. }]));
    host.key(WIN, esc(KeyState::Up));
    compose_notices(&host, &mut c);
    assert_eq!(host.view().get(WIN, "old").unwrap().slot(), old);
    assert_eq!(c.hit_test_now(200., 78.), Some(WidgetId::from("old-close")));
}

#[test]
fn one_button_and_one_window_own_the_pending_dismissal() {
    let mut host = pair();
    let c = InputCoordinator::new();
    let pos = Point::new(125.,100.);
    host.pointer(WIN, &c, PointerInput::Down {
        pos, button: MouseButton::Right, mods: Default::default(),
    });
    let other_button = host.pointer(WIN, &c, up(pos.x,pos.y));
    assert_eq!(other_button.route, PointerRoute::Consumed);
    assert!(other_button.effects.is_empty());
    assert_eq!(host.capture(OTHER), None);
    assert_eq!(host.view().len(WIN), 2);
    let release = host.pointer(WIN, &c, PointerInput::Up {
        pos, button: MouseButton::Right, mods: Default::default(),
    });
    assert_eq!(release.route, PointerRoute::Consumed);
    assert_eq!(host.view().len(WIN), 1);
    assert_eq!(host.capture(WIN), None);
}
