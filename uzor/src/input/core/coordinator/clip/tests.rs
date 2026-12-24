use crate::input::{InputCoordinator, InputState, LayerId, MouseButton, Sense, TextFieldConfig, WidgetKind};
use crate::input::driver::CoordinatorDriver;
use crate::{CursorIcon, Rect, WidgetId, WidgetState};

fn viewport() -> Rect { Rect::new(10., 240.5, 200., 354.) }
fn row() -> Rect { Rect::new(25., 225.5, 150., 30.) }
fn id(name: &str) -> WidgetId { WidgetId::new(name) }

fn input(y: f64, down: bool, up: bool) -> InputState {
    let mut s = InputState::new().with_pointer_pos(42., y);
    s.pointer.button_down = down.then_some(MouseButton::Left);
    s.pointer.clicked = up.then_some(MouseButton::Left);
    s.time = 1.;
    s
}

fn scene(c: &mut InputCoordinator) {
    c.register("header", Rect::new(0., 200., 220., 40.5), Sense::ALL);
    c.set_widget_cursor(&id("header"), CursorIcon::Help);
    c.with_clip(viewport(), |c| {
        c.register_atomic("row", WidgetKind::Button, row(), Sense::ALL, &LayerId::main());
        c.register("far", Rect::new(25., 1490.5, 150., 30.), Sense::ALL);
        c.register_on_layer("bottom", Rect::new(25., 590., 150., 20.), Sense::ALL, &LayerId::main());
    });
}

#[test]
fn fractional_viewport_controls_all_point_queries_and_keeps_layout() {
    let mut c = InputCoordinator::new();
    scene(&mut c);
    assert_eq!(c.widget_rect(&id("row")), Some(row()));
    assert_eq!(c.widget_clip_rect(&id("row")), Some(viewport()));
    assert_eq!(c.widget_clip_rect(&id("far")), Some(viewport()));
    assert_eq!(c.widget_clip_rect(&id("header")), None);
    assert_eq!(c.widget_clip_rect(&id("missing")), None);
    assert_eq!(c.widget_visible_rect(&id("row")), Some(Rect::new(25., 240.5, 150., 15.)));
    assert_eq!(c.widget_visible_rect(&id("bottom")), Some(Rect::new(25., 590., 150., 4.5)));
    assert_eq!(c.widget_visible_rect(&id("far")), None);
    assert_eq!(c.widget_rect(&id("far")).unwrap().y, 1490.5);
    for (y, expected) in [
        (1490.5, None), (1498., None), (240.49, Some("header")), (240.5, Some("row")),
        (250., Some("row")), (594.5, Some("bottom")), (594.51, None),
    ] {
        let target = expected.map(id);
        for actual in [
            c.hit_test_now(42., y), c.process_hover(42., y), c.process_click(42., y),
            c.process_right_click(42., y), c.process_double_click(42., y),
            c.process_scroll(42., y), c.process_drag_press(42., y), c.touch_capture_at(42., y),
            c.pointer_registration_at(42., y).and_then(|r| r.touch_capture()),
        ] {
            assert_eq!(actual, target, "y = {y}");
        }
        assert_eq!(c.topmost_layer_z_at(42., y), expected.map(|_| 0));
        assert_eq!(c.is_over_ui_now(42., y), expected.is_some());
    }
    assert_eq!(c.cursor_at(42., 239.), CursorIcon::Help);
    assert_eq!(c.cursor_at(42., 241.), CursorIcon::PointingHand);
    assert_eq!(c.cursor_at(42., 1498.), CursorIcon::Default);
    assert!(c.process_drag_start(42., 1498.).is_none());
}

#[test]
fn nested_clips_are_lexical_and_empty_is_absorbing_even_at_an_edge() {
    let mut c = InputCoordinator::new();
    let outer = Rect::new(10., 10., 80., 60.);
    let all = Rect::new(0., 0., 200., 200.);
    let answer = c.with_clip(outer, |c| {
        c.with_clip(Rect::new(40., 5., 100., 30.), |c| {
            c.register("inner", all, Sense::CLICK);
            assert_eq!(c.widget_visible_rect(&id("inner")), Some(Rect::new(40., 10., 50., 25.)));
            assert_eq!(c.topmost_layer_z_at(45., 20.), Some(0));
        });
        for empty in [
            Rect::new(95., 10., 5., 5.), Rect::new(90., 10., 5., 5.),
            Rect::new(25., 30., 0., 5.), Rect::new(25., 30., 5., 0.),
            Rect::new(25., 30., -1., 5.), Rect::new(f64::NAN, 5., 5., 5.),
        ] {
            c.with_clip(empty, |c| c.with_clip(all, |c| {
                c.register("none", all, Sense::ALL);
                c.occlude_default(all);
                assert_eq!(c.widget_clip_rect(&id("none")), None);
                assert_ne!(c.hit_test_now(empty.x, empty.y), Some(id("none")));
                assert_eq!(c.hit_test_now(45., 20.), Some(id("inner")));
            }));
        }
        c.register("outer", all, Sense::CLICK);
        assert_eq!(c.widget_visible_rect(&id("outer")), Some(outer));
        assert_eq!(c.hit_test_now(100., 10.), None);
        7
    });
    assert_eq!(answer, 7);
    c.register("sibling", all, Sense::CLICK);
    assert_eq!(c.widget_visible_rect(&id("sibling")), Some(all));
    assert_eq!(c.hit_test_now(100., 10.), Some(id("sibling")));
    assert_eq!(c.widget_snapshot().len(), 3);
    assert_eq!(c.layers.len(), 1);
    assert!(c.scoped_regions.is_empty());
}

#[test]
#[cfg(panic = "unwind")]
fn unwinding_a_registration_restores_the_parent_clip() {
    let mut c = InputCoordinator::new();
    c.with_clip(viewport(), |c| {
        let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            c.with_clip(Rect::default(), |_| panic!("aborted panel"));
        }));
        assert!(failed.is_err());
        c.register("after", row(), Sense::CLICK);
        assert_eq!(c.widget_visible_rect(&id("after")).unwrap().height, 15.);
    });
    c.register("outside", row(), Sense::CLICK);
    assert_eq!(c.widget_visible_rect(&id("outside")), Some(row()));
}

#[test]
fn child_inherits_the_parent_clip_and_both_agent_lookups_use_visible_bounds() {
    let mut c = InputCoordinator::new();
    let layer = LayerId::popup();
    c.push_layer(layer.clone(), 8, false);
    let parent = c.with_clip(viewport(), |c| {
        c.register_composite("parent", WidgetKind::Modal, row(), Sense::NONE, &layer)
    });
    // The parent closure has returned. An additional child clip must
    // intersect its parent's viewport even on this explicit layer.
    c.with_clip(Rect::new(40., 200., 50., 50.), |c| {
        c.register_child(&parent, "pick", WidgetKind::Button, row(), Sense::ALL);
    });
    let far = Rect::new(10., 1490.5, 120., 20.);
    c.register_child(&parent, "hidden", WidgetKind::Button, far, Sense::ALL);
    c.with_clip(viewport(), |c| c.register("no-role", far, Sense::ALL));
    let visible = Rect::new(40., 240.5, 50., 9.5);
    assert_eq!(c.widget_rect(&id("pick")), Some(row()));
    assert_eq!(c.widget_clip_rect(&id("parent")), Some(viewport()));
    assert_eq!(c.widget_clip_rect(&id("pick")), Some(visible));
    assert_eq!(c.process_click(42., 230.), None);
    assert_eq!(c.process_click(42., 245.), Some(id("pick")));
    assert_eq!(c.topmost_layer_z_at(42., 245.), Some(8));
    let tree = c.a11y_tree();
    assert_eq!(crate::a11y::query(&tree, "#pick").unwrap().bounds, visible);
    assert!(crate::a11y::query(&tree, "#hidden").is_err());
    assert_eq!(tree.get(&id("parent")).unwrap().children, [id("pick")]);
    let snap = c.widget_snapshot();
    assert_eq!(snap.len(), 2);
    assert_eq!(snap[1].rect, visible);
    assert_eq!(snap[1].parent, Some(id("parent")));
    assert_eq!(c.tab_order(), [id("pick")]);
    assert_eq!(c.focusable_ids(Some(&layer)), [id("pick")]);
    #[cfg(feature = "testing")]
    {
        let bounds = c.widget_bounds();
        assert_eq!(bounds.len(), 2);
        assert_eq!(bounds.last(), Some((&id("pick"), visible)));
        c.begin_frame_widgets_only();
        assert_eq!(c.widget_bounds().len(), 0);
        c.register("outside", far, Sense::ALL);
        assert_eq!(c.widget_bounds().len(), 1);
        c.begin_frame(InputState::new());
        assert_eq!(c.widget_bounds().len(), 0);
    }
}

#[test]
fn clipped_occlusion_and_opaque_layers_do_not_block_the_header() {
    let mut c = InputCoordinator::new();
    c.register("under", row(), Sense::ALL);
    let layer = LayerId::popup();
    c.push_layer_opaque(layer.clone(), 7);
    c.with_clip(viewport(), |c| c.register_on_layer("passive", row(), Sense::HOVER, &layer));
    assert_eq!(c.process_scroll(42., 230.), Some(id("under")));
    assert_eq!(c.process_scroll(42., 245.), None);
    assert_eq!(c.process_hover(42., 245.), Some(id("passive")));
    c.with_clip(viewport(), |c| c.occlude(row(), &layer));
    assert_eq!(c.hit_test_now(42., 245.), None);
    assert_eq!(c.hit_test_now(42., 230.), Some(id("under")));
    c.register_on_layer("over", row(), Sense::CLICK, &layer);
    assert_eq!(c.hit_test_now(42., 245.), Some(id("over")));
    let modal = LayerId::modal();
    c.push_layer(modal.clone(), 9, true);
    c.with_clip(viewport(), |c| c.register_on_layer("modal", row(), Sense::ALL, &modal));
    assert_eq!(c.hit_test_now(42., 245.), Some(id("modal")));
    assert!(c.is_blocked_by_modal(42., 230.));
    assert_eq!(c.process_scroll(42., 230.), None);
    assert_eq!(c.process_drag_start(42., 230.), None);
}

#[test]
fn surfaces_intersect_parent_clips_without_cutting_holes_in_modal_shields() {
    for modal in [false, true] {
        let mut c = InputCoordinator::new();
        c.push_layer_ex("chrome".into(), 5, false, true);
        c.register_on_layer("behind", row(), Sense::ALL, &"chrome".into());
        let layer = LayerId::popup();
        c.with_clip(viewport(), |c| c.with_surface_layer(layer.clone(), Some(row()), modal, |c, _| {
            c.with_clip(Rect::new(40., 210., 20., 80.), |c| {
                c.register("button", Rect::new(0., 0., 100., 500.), Sense::ALL);
            });
        }));
        assert_eq!(c.widget_visible_rect(&id("button")), Some(Rect::new(40., 240.5, 20., 15.)));
        assert_eq!(c.hit_surface(&layer, 42., 245.), Some(id("button")));
        assert_eq!(c.hit_surface(&layer, 42., 230.), None);
        assert_eq!(c.hit_test_now(30., 245.), None, "blank body still blocks");
        assert_eq!(c.hit_test_now(42., 230.), (!modal).then(|| id("behind")));
        assert_eq!(c.hit_test_now(42., 260.), None);
        c.with_surface_layer("paint".into(), None, false, |c, _| c.register("ghost", row(), Sense::ALL));
        assert_eq!(c.widget_visible_rect(&id("ghost")), None);
        assert_eq!(c.hit_test_now(42., 245.), Some(id("button")));
    }
}

#[test]
fn scoped_region_keeps_its_local_origin_and_obeys_the_outer_clip() {
    let mut c = InputCoordinator::new();
    let region = Rect::new(25., 225.5, 100., 40.);
    let local = Rect::new(0., 0., 40., 30.);
    c.with_clip(viewport(), |c| {
        let child = c.push_scoped_region("grid", region);
        child.register("cell", local, Sense::ALL);
        assert_eq!(child.widget_rect(&id("cell")), Some(local));
        assert_eq!(child.widget_visible_rect(&id("cell")), Some(Rect::new(0., 15., 40., 15.)));
    });
    assert_eq!(c.process_click(42., 230.), None);
    assert_eq!(c.touch_capture_at(42., 230.), None);
    assert_eq!(c.touch_capture_at(42., 245.), Some(id("grid:cell")));
    assert_eq!(c.process_scroll(42., 245.), Some(id("grid:cell")));
    c.begin_frame(input(230., false, true));
    c.push_scoped_region("grid", region).register("cell", local, Sense::ALL);
    assert_eq!(c.process_click(42., 230.), Some(id("grid:cell")));
    c.with_clip(viewport(), |c| {
        let grid = c.scoped_region_coordinator_mut("grid").unwrap();
        grid.register("extra", local, Sense::ALL);
    });
    assert_eq!(c.process_click(42., 230.), Some(id("grid:cell")));
    assert_eq!(c.process_click(42., 245.), Some(id("grid:extra")));
    c.with_clip(viewport(), |c| c.occlude_default(region));
    assert_eq!(c.process_hover(42., 245.), None);
    assert_eq!(c.process_drag_start(42., 245.), None);
    assert_eq!(c.process_scroll(42., 230.), Some(id("grid:cell")));
}

#[test]
fn an_untyped_registration_without_an_a11y_role_has_the_same_visible_bounds() {
    let mut c = InputCoordinator::new();
    c.with_clip(viewport(), |c| {
        c.register("untyped", row(), Sense::CLICK);
        c.register("offscreen", Rect::new(0., 700., 60., 80.), Sense::CLICK);
    });
    assert!(c.a11y_tree().nodes().is_empty());
    let visible = c.widget_snapshot();
    assert_eq!(visible.len(), 1);
    let r = visible[0].rect;
    assert_eq!(r, Rect::new(25., 240.5, 150., 15.));
    assert_eq!(c.process_click(r.center_x(), r.center_y()), Some(id("untyped")));
    #[cfg(feature = "testing")]
    assert_eq!(c.widget_bounds().collect::<Vec<_>>(), [(&id("untyped"), r)]);
}

#[test]
fn hover_down_wheel_and_release_agree_with_the_visible_recipient() {
    for (y, name) in [(230., "header"), (250., "row")] {
        let mut c = InputCoordinator::new();
        scene(&mut c);
        let mut s = input(y, true, false);
        s.scroll_delta = (0., -1.);
        c.begin_frame(s);
        scene(&mut c);
        assert_eq!(c.widget_state(&id(name)), WidgetState::Pressed);
        assert_eq!(c.pointer_over(&id(name)), Some((42., y)));
        let responses = c.end_frame();
        for (target, r) in &responses {
            assert_eq!(target, &id(name));
            if name == "row" { assert_eq!(r.rect, row()); }
        }
        assert!(responses.iter().any(|(_, r)| r.drag_started && r.hovered));
        assert!(responses.iter().any(|(_, r)| r.scrolled));
        c.begin_frame(input(y, false, true));
        scene(&mut c);
        let clicked: Vec<_> = c.end_frame().into_iter().filter(|(_, r)| r.clicked).collect();
        assert_eq!(clicked.len(), 1);
        assert_eq!(clicked[0].0, id(name));
        if name == "row" { assert_eq!(clicked[0].1.rect, row()); }
    }
}

#[test]
fn hiding_and_revealing_during_a_press_cannot_resurrect_its_owner() {
    fn build(c: &mut InputCoordinator, visible: bool) {
        let (clip, rect) = if visible {
            (viewport(), row())
        } else {
            (viewport(), Rect::new(25., 1490.5, 150., 30.))
        };
        c.with_clip(clip, |c| c.register("same", rect, Sense::CLICK_AND_DRAG));
    }
    for initially_visible in [false, true] {
        let mut c = InputCoordinator::new();
        build(&mut c, initially_visible);
        c.begin_frame(input(245., true, false));
        build(&mut c, initially_visible);
        c.end_frame();
        c.begin_frame(input(245., true, false));
        build(&mut c, false);
        assert!(!c.is_hovered(&id("same")));
        assert_eq!(c.widget_state(&id("same")), WidgetState::Normal);
        c.end_frame();
        c.begin_frame(input(245., true, false));
        build(&mut c, true);
        assert!(!c.end_frame().iter().any(|(_, r)| r.drag_started));
        c.begin_frame(input(245., true, false));
        build(&mut c, true);
        assert_eq!(c.widget_state(&id("same")), WidgetState::Hovered);
        assert!(!c.end_frame().iter().any(|(_, r)| r.drag_started));
        c.begin_frame(input(245., false, true));
        build(&mut c, true);
        assert!(!c.end_frame().iter().any(|(_, r)| r.clicked));
        c.begin_frame(input(245., false, true));
        build(&mut c, true);
        assert!(c.end_frame().iter().any(|(_, r)| r.clicked && !r.double_clicked));
    }
}

#[test]
fn coalesced_down_outside_the_clip_and_release_after_relayout_stay_rejected() {
    for (down, up, clip, accepted) in [
        (230., 245., viewport(), false),
        (245., 230., viewport(), false),
        (245., 245., Rect::new(0., 248., 250., 80.), false),
        (245., 245., viewport(), true),
    ] {
        let mut c = InputCoordinator::new();
        c.with_clip(viewport(), |c| c.register("item", row(), Sense::CLICK));
        let mut s = input(250., false, true);
        s.pointer.pressed_at = Some((42., down));
        s.pointer.released_at = Some((42., up));
        c.begin_frame(s);
        c.with_clip(clip, |c| c.register("item", row(), Sense::CLICK));
        assert_eq!(c.end_frame().iter().any(|(_, r)| r.clicked), accepted);
    }
}

#[test]
fn captured_drag_finishes_outside_clip_without_activating_either_control() {
    for explicit_drag in [false, true] {
        let mut c = InputCoordinator::new();
        scene(&mut c);
        c.begin_frame(input(245., true, false));
        scene(&mut c);
        c.end_frame();
        if explicit_drag {
            assert_eq!(c.process_drag_start(42., 245.), Some(id("row")));
            assert_eq!(c.process_drag_move(42., 232.), Some((id("row"), 0., -13.)));
        }
        c.grab_pointer("row");
        c.begin_frame(input(232., true, false));
        scene(&mut c);
        assert_eq!(c.pointer_over(&id("row")), Some((42., 232.)));
        let motion = c.end_frame();
        if explicit_drag {
            assert!(motion.iter().any(|(i, r)| *i == id("row") && r.dragged && r.rect == row()));
        }
        let mut s = input(230., false, true);
        s.pointer.released_at = s.pointer.pos;
        c.begin_frame(s);
        scene(&mut c);
        let release = c.end_frame();
        assert!(!release.iter().any(|(_, r)| r.clicked));
        if explicit_drag {
            assert!(release.iter().any(|(i, r)| *i == id("row") && r.drag_stopped));
        }
        assert!(c.cook_state().grabbed.is_none());
        assert!(c.cook_state().last_release.is_none());
        assert_eq!(c.process_click(42., 230.), Some(id("header")));
    }
}

#[test]
fn text_hit_clipping_preserves_the_original_character_coordinates() {
    let field = id("field");
    let rect = Rect::new(10., 10., 100., 30.);
    let clip = Rect::new(45., 20., 40., 15.);
    let build = |c: &mut InputCoordinator| {
        c.with_clip(clip, |c| c.register_text_field(field.clone(), rect, TextFieldConfig::text()));
        let store = c.text_fields_mut();
        store.set_text(&field, "abcdefghij");
        // The text store receives the painted boundaries in coordinator
        // coordinates, starting at the field origin even under a clip.
        let positions = (0..=10).map(|i| rect.x + (10 * i) as f64).collect();
        store.update_field(&field, (rect.x, rect.y, rect.width, rect.height), positions);
    };
    let mut c = InputCoordinator::new();
    build(&mut c);
    assert_eq!(c.widget_visible_rect(&field), Some(clip));
    assert_eq!(c.a11y_tree().get(&field).unwrap().bounds, clip);
    assert_eq!(c.widget_rect(&field), Some(rect));
    c.text_fields_mut().on_drag_start(20., 25.);
    assert!(!c.text_fields().drag_active());
    c.begin_frame(InputState::new().with_pointer_pos(60., 25.));
    build(&mut c);
    c.end_frame();
    let mut s = InputState::new().with_pointer_pos(60., 25.);
    s.pointer.clicked = Some(MouseButton::Left);
    c.begin_frame(s);
    build(&mut c);
    let response = c.end_frame();
    assert!(response.iter().any(|(_, r)| r.clicked && r.rect == rect));
    assert_eq!(c.text_fields().cursor(&field), 5);
    c.text_fields_mut().on_drag_start(60., 25.);
    assert!(c.text_fields().drag_active());
    c.text_fields_mut().on_drag_move(100.);
    c.text_fields_mut().on_drag_end();
    assert_eq!(c.text_fields().selection_range(&field), Some((5, 9)));
}
