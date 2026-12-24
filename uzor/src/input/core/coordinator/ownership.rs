//! Pointer activation is a property of a press, never of hover. Keep the
//! original registration across frame rebuilds, including its scope path.
//! A widget may move without changing its identity.
use super::{InputCoordinator, InputState, LayerId, MouseButton, RegisteredWidget, Sense, WidgetId, WidgetKind};

type Pos = (f64, f64);

/// Opaque target for delayed activation. Compare within a single coordinator.
/// Identity includes the role, layer, parent and complete scope path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerRegistration {
    // Leaf first, so the current scope is always the last component.
    scopes: Vec<String>,
    id: WidgetId,
    layer: LayerId,
    kind: WidgetKind,
    parent: Option<WidgetId>,
    sense: Sense,
}

impl PointerRegistration {
    /// Check the sense of the actual hit on this coordinator's layer.
    /// A sibling surface can register the same local id with another sense.
    pub fn is_click_target_on(&self, id: &WidgetId, layer: &LayerId) -> bool {
        self.scopes.is_empty() && self.sense.click && &self.id == id && &self.layer == layer
    }

    /// Fully qualified recipient of touch gestures, if this widget takes them.
    pub fn touch_capture(&self) -> Option<WidgetId> {
        if !self.sense.touch { return None; }
        Some(self.scopes.iter().fold(self.id.clone(), |id, scope| {
            WidgetId::new(format!("{}:{}", scope, id.as_str()))
        }))
    }

    fn new(w: &RegisteredWidget) -> Self {
        Self {
            scopes: Vec::new(), id: w.id.clone(), layer: w.layer.clone(), kind: w.kind,
            parent: w.parent.clone(), sense: w.sense,
        }
    }

    fn matches(&self, w: &RegisteredWidget) -> bool {
        self.id == w.id && self.layer == w.layer && self.kind == w.kind
            && self.parent == w.parent && self.sense == w.sense
    }
}

struct Press {
    button: MouseButton,
    origin: Option<Pos>,
    // None is an observed miss. It cannot be promoted by later registration.
    owner: Option<PointerRegistration>,
    first_frame: bool,
    eligible: bool,
}

#[derive(Default)]
pub(super) struct Ownership {
    held: Option<Press>,
    last: Option<PointerRegistration>,
}

#[derive(Default)]
pub(super) struct Activation {
    pub slot: Option<usize>,
    pub scope: Option<String>,
    pub text_scope: Option<String>,
    pub text_origin: Option<WidgetId>,
}

impl InputCoordinator {
    /// Current physical activation target, including layer, role and scope path.
    pub fn pointer_registration_at(&self, x: f64, y: f64) -> Option<PointerRegistration> {
        self.owner_at(Some((x, y)))
    }

    fn owner_at(&self, pos: Option<Pos>) -> Option<PointerRegistration> {
        if let Some(id) = &self.cook.grabbed {
            return self.widgets.iter().rev().find(|w| &w.id == id && w.accepts_grab_click(pos))
                .map(PointerRegistration::new);
        }
        let (x, y) = pos?;
        let local = self.hit_test_at(x, y);
        // Regions sit above base content, but not above a modal shield,
        // an explicit cover or a higher layer at the point.
        // A non-modal embedded surface also owns its blank interior.
        // Match hit_test_now so a scoped widget behind it cannot activate.
        let barrier = self.covers_regions(x, y)
            || self.layers.iter().any(|l| l.modal)
            || local.is_some_and(|w| self.layers.iter().any(|l| l.id == w.layer && (l.z_order > 0 || l.opaque)));
        if !barrier {
            for region in self.scoped_regions.iter().rev() {
                if region.contains(x, y) || region.coordinator.cook.grabbed.is_some() {
                    let child = &region.coordinator;
                    if let Some(mut owner) = child.owner_at(Some(region.to_local(x, y))) {
                        owner.scopes.push(region.id.clone());
                        return Some(owner);
                    }
                    if child.layers.iter().any(|l| l.modal) { return None; }
                }
            }
        }
        local.map(PointerRegistration::new)
    }

    // A vanished registration is different from one that just moved.
    // Recheck the stacking order at the origin only while it is still
    // inside that widget. A cover breaks the sequence even if later removed.
    fn covers_origin(&self, owner: &PointerRegistration, mut origin: Option<Pos>) -> Option<bool> {
        let mut coord = self;
        for scope in owner.scopes.iter().rev() {
            let region = coord.scoped_region(scope)?;
            origin = origin.map(|(x, y)| region.to_local(x, y));
            coord = &region.coordinator;
        }
        let widget = coord.widgets.iter().rev().find(|w| owner.matches(w))?;
        // Losing the viewport invalidates click eligibility even when
        // scrolling also moved the original rectangle off the press point.
        Some(widget.visible_rect().is_none() || origin.is_some_and(|(x, y)| {
            widget.rect.contains(x, y) || !widget.clip.contains(x, y)
        }))
    }

    // Revealing a clipped widget under an already held pointer is not a
    // drag start. Active drags keep their separate update and release path.
    pub(super) fn owns_drag_start(&self, w: &RegisteredWidget) -> bool {
        self.ownership.held.as_ref().is_some_and(|p| p.eligible
            && p.owner.as_ref().is_some_and(|o| o.scopes.is_empty() && o.matches(w)))
    }

    /// An upstream router observed a miss or a different delivery target.
    /// Keep the release and any drag selection, but veto this activation.
    pub fn suppress_pointer_click(&mut self) {
        if let Some(press) = &mut self.ownership.held {
            press.eligible = false;
        }
    }

    /// Cancel an outstanding pointer sequence without synthesizing a click.
    /// Hosts should use this for blur, gesture takeover or loss of the device.
    pub fn cancel_pointer_press(&mut self) {
        self.ownership = Ownership::default();
        self.cook = Default::default();
        self.cook_prev_down = None;
        self.input.pointer.cancel();
        self.widget_state.hover.set_pressed(false);
        self.widget_state.hover.set_press_origin(None);
        for region in &mut self.scoped_regions {
            region.coordinator.cancel_pointer_press();
        }
    }

    /// Capture Down against the last complete registration set, before it
    /// is cleared. A batched press carries its own position and may be over
    /// a different widget than both the release and the latest hover.
    pub(super) fn observe_press(&mut self, input: &InputState) {
        let p = &input.pointer;
        let Some(button) = p.button_down.or(p.clicked) else {
            if self.ownership.held.is_some() { self.cancel_pointer_press(); }
            return;
        };
        if p.pressed_at.is_some() || (p.button_down.is_some() && self.ownership.held.is_none()) {
            let origin = p.pressed_at.or(p.pos);
            let owner = self.owner_at(origin);
            self.ownership.held = Some(Press {
                button, origin, owner, eligible: true,
                first_frame: self.frame == 0 && self.widgets.is_empty() && self.scoped_regions.is_empty(),
            });
            self.cook_prev_down = None;
        }
        if p.clicked.is_some() && p.released_at.is_some() {
            let hit = self.owner_at(p.released_at);
            if let Some(press) = &mut self.ownership.held {
                if !press.first_frame && press.owner != hit { press.eligible = false; }
            }
        }
    }

    /// Choose at most one registration in the entire tree. This precedes
    /// response generation and text focus changes, including in child scopes.
    pub(super) fn activation(&mut self, permitted: bool, text_permitted: bool, pos: Option<Pos>) -> Activation {
        let mut result = Activation::default();
        let mut held = self.ownership.held.take();
        if let Some(press) = &mut held {
            if press.first_frame {
                press.owner = self.owner_at(press.origin);
                press.first_frame = false;
            }
            match press.owner.as_ref().and_then(|o| self.covers_origin(o, press.origin)) {
                None => press.owner = None,
                Some(true) if press.eligible && self.owner_at(press.origin) != press.owner => {
                    press.eligible = false;
                }
                _ => {}
            }
            if !press.eligible || press.owner.is_none() {
                self.widget_state.hover.set_press_origin(None);
            }
            if let Some(owner) = press.owner.as_ref().filter(|o| text_permitted && o.sense.text) {
                result.text_scope = owner.scopes.last().cloned();
                if result.text_scope.is_none() {
                    result.text_origin = Some(owner.id.clone());
                }
            }
        }
        let Some(button) = self.input.pointer.clicked else {
            self.ownership.held = held;
            return result;
        };
        let hit = self.owner_at(pos);
        let matches = match held {
            Some(press) => press.eligible && press.button == button && press.owner.is_some() && press.owner == hit,
            // A legacy click-only host supplies a complete activation. A real
            // Up with no Down (including after cancel) can never take this path.
            None => self.input.pointer.released_at.is_none(),
        };
        let accepted = hit.filter(|o| permitted && matches && o.sense.click);
        if accepted.is_none() {
            self.cook.last_release = None;
            self.cook.click_count = 0;
        } else if accepted != self.ownership.last {
            self.cook.click_count = 1;
        }
        if let Some(owner) = &accepted {
            result.scope = owner.scopes.last().cloned();
            if result.scope.is_none() {
                result.slot = self.widgets.iter().rposition(|w| {
                    owner.matches(w) && if self.cook.grabbed.is_some() {
                        w.accepts_grab_click(pos)
                    } else {
                        pos.is_some_and(|(x, y)| w.contains(x, y))
                    }
                });
            }
        }
        self.ownership.last = accepted;
        result
    }
}

#[cfg(test)]
mod tests {
    use crate::input::{InputCoordinator, InputState, MouseButton, Sense};
    use crate::input::core::{EventProcessor, PlatformEvent, LayerId, WidgetKind};
    use crate::input::driver::CoordinatorDriver;
    use crate::types::{Rect, WidgetId};

    const L: MouseButton = MouseButton::Left;
    const A: (f64, f64) = (18., 10.);
    const B: (f64, f64) = (22., 10.);
    fn rect() -> Rect { Rect::new(0., 0., 20., 20.) }
    fn buttons(c: &mut InputCoordinator) {
        c.register("a", rect(), Sense::CLICK);
        c.register("b", Rect::new(20., 0., 20., 20.), Sense::CLICK);
    }

    fn frame(c: &mut InputCoordinator, state: InputState, build: impl FnOnce(&mut InputCoordinator))
        -> Vec<(String, u8)>
    {
        c.begin_frame(state);
        build(c);
        c.end_frame().into_iter().filter(|(_, r)| r.clicked)
            .map(|(id, r)| (id.as_str().to_owned(), if r.triple_clicked { 3 } else if r.double_clicked { 2 } else { 1 })).collect()
    }

    fn input(pos: (f64, f64), down: bool, up: bool) -> InputState {
        let mut s = InputState::new().with_pointer_pos(pos.0, pos.1);
        s.time = 1.;
        s.pointer.button_down = down.then_some(L);
        s.pointer.clicked = up.then_some(L);
        s
    }

    #[test]
    fn batch_uses_both_edges_and_never_uses_later_hover_as_release() {
        use PlatformEvent::*;
        let mut c = InputCoordinator::new();
        frame(&mut c, InputState::new(), buttons);
        let mut p = EventProcessor::new();
        for (down, up, expected) in [(18., 22., None), (70., 22., None), (22., 22., Some("b"))] {
            let mut s = InputState::new();
            s.time = 1.;
            for ev in [
                PointerDown { x: down, y: 10., button: L },
                PointerMoved { x: 30., y: 10. },
                PointerUp { x: up, y: 10., button: L },
                PointerMoved { x: 10., y: 10. },
            ] { p.process(&ev, &mut s, 1.); }
            assert_eq!(frame(&mut c, s.clone(), buttons), expected.map(|id| (id.into(), 1)).into_iter().collect::<Vec<_>>());
            s.end_frame();
            assert!(s.pointer.pressed_at.is_none() && s.pointer.released_at.is_none());
            assert!(frame(&mut c, s, buttons).is_empty());
        }
    }

    #[test]
    fn no_retarget_on_rebuild_disappearance_reparent_layer_or_cover() {
        for case in 0..8 {
            let mut c = InputCoordinator::new();
            frame(&mut c, InputState::new(), buttons);
            frame(&mut c, input(A, true, false), buttons);
            if case == 0 { frame(&mut c, input(A, true, false), |_| {}); }
            if case == 7 {
                frame(&mut c, input(A, true, false), |c| {
                    buttons(c);
                    c.push_layer(LayerId::modal(), 5, true);
                });
                frame(&mut c, input(A, true, false), buttons);
            }
            let got = frame(&mut c, input(A, false, true), |c| match case {
                0 | 7 => buttons(c),
                1 => c.register("new", rect(), Sense::CLICK),
                2 => { buttons(c); c.register("top", rect(), Sense::CLICK); }
                3 => { buttons(c); c.push_layer(LayerId::modal(), 5, true); }
                4 => {
                    let layer = LayerId::popup();
                    c.push_layer(layer.clone(), 3, false);
                    c.register_on_layer("a", rect(), Sense::CLICK, &layer);
                }
                5 => { buttons(c); c.set_widget_parent(&WidgetId::from("a"), &WidgetId::from("new-parent")); }
                _ => { buttons(c); c.occlude_default(rect()); }
            });
            assert!(got.is_empty(), "case {case}: {got:?}");
            assert_eq!(frame(&mut c, input(A, false, true), buttons), [("a".into(), 1)]);
        }
    }

    #[test]
    fn nested_and_overlapping_regions_choose_one_leaf_and_keep_its_full_path() {
        let mut c = InputCoordinator::new();
        let outer = Rect::new(0., 0., 60., 60.);
        c.push_scoped_region("grid", outer).push_scoped_region("row", outer);
        let register = |c: &mut InputCoordinator| {
            buttons(c);
            let grid = c.push_scoped_region("grid", outer);
            buttons(grid);
            buttons(grid.push_scoped_region("row", outer));
        };
        frame(&mut c, InputState::new(), register);
        frame(&mut c, input(A, true, false), register);
        assert!(frame(&mut c, input(B, false, true), register).is_empty());
        frame(&mut c, input(B, true, false), register);
        assert_eq!(frame(&mut c, input(B, false, true), register), [("grid:row:b".into(), 1)]);
        frame(&mut c, input(A, true, false), register);
        assert!(frame(&mut c, input(A, false, true), |c| {
            register(c);
            c.push_layer(LayerId::modal(), 10, true);
        }).is_empty());
        frame(&mut c, InputState::new(), register);
        frame(&mut c, input(A, true, false), register);
        c.remove_scoped_region("grid");
        assert!(frame(&mut c, input(A, false, true), buttons).is_empty());
    }

    #[test]
    fn single_recipient_for_duplicate_registration_and_click_only_paths() {
        let mut c = InputCoordinator::new();
        let register = |c: &mut InputCoordinator| {
            c.register("a", rect(), Sense::CLICK);
            c.register("a", rect(), Sense::CLICK);
        };
        assert_eq!(frame(&mut c, input(A, false, true), register), [("a".into(), 1)]);
        assert_eq!(c.process_click(A.0, A.1), Some(WidgetId::from("a")));
        frame(&mut c, input(A, true, false), register);
        assert!(frame(&mut c, input(A, false, true), |c| {
            c.register_atomic("a", WidgetKind::Button, rect(), Sense::CLICK, &LayerId::main());
        }).is_empty());
    }

    #[test]
    fn touch_registration_resolves_the_same_nested_target_as_a_click() {
        let mut c = InputCoordinator::new();
        let outer = Rect::new(0., 0., 60., 60.);
        c.push_scoped_region("grid", outer).push_scoped_region("row", outer)
            .register("canvas", rect(), Sense::CLICK.with_touch());
        assert_eq!(c.touch_capture_at(A.0, A.1), Some(WidgetId::from("grid:row:canvas")));
        c.push_layer(LayerId::modal(), 10, true);
        assert!(c.touch_capture_at(A.0, A.1).is_none());
    }

    #[test]
    fn release_uses_final_region_transform_and_cannot_change_leaf() {
        let mut c = InputCoordinator::new();
        let region = |c: &mut InputCoordinator, x: f64| {
            buttons(c.push_scoped_region("grid", Rect::new(x, 0., 60., 60.)));
        };
        frame(&mut c, InputState::new(), |c| region(c, 0.));
        frame(&mut c, input(B, true, false), |c| region(c, 0.));
        assert!(frame(&mut c, input(B, false, true), |c| region(c, 4.)).is_empty());
        frame(&mut c, input(B, true, false), |c| region(c, 4.));
        assert_eq!(frame(&mut c, input(B, false, true), |c| region(c, 6.)), [("grid:a".into(), 1)]);
    }

    #[test]
    fn cancel_wrong_button_and_unpaired_up_do_not_click() {
        let mut c = InputCoordinator::new();
        frame(&mut c, InputState::new(), buttons);
        frame(&mut c, input(A, true, false), buttons);
        let mut wrong = input(A, false, true);
        wrong.pointer.clicked = Some(MouseButton::Right);
        assert!(frame(&mut c, wrong, buttons).is_empty());
        frame(&mut c, input(A, true, false), buttons);
        c.cancel_pointer_press();
        let mut raw = input(A, false, true);
        raw.pointer.released_at = Some(A);
        assert!(frame(&mut c, raw, buttons).is_empty());
        assert_eq!(frame(&mut c, input(A, false, true), buttons), [("a".into(), 1)]);
    }
}
