//! Phases 5-6 — Compose and Responses (design §4.2, §4.5 draw order,
//! §6.3 hook contexts).
//!
//! One compose paints one window: the truth snapshot (`VisualView`) is
//! built BEFORE `BeginFrame` clears the last frame's clicks, the app
//! declares its `ChromeModel` (the layout engine stays the single writer —
//! the kernel diffs and applies on change), widgets register between
//! `BeginFrame` and `EndFrame`, and phase 6 turns this frame's clicks on
//! overlay parts into overlay ops and drains the hooks' declared effects.
//!
//! F7 painted the chrome strip as a flat token box. F11 draws that strip
//! with `draw_chrome` and paints dock headers, tab bars, splitters, the
//! drag ghost and the focus ring (`furniture`). Overlay frames stay plain
//! boxes; the app's `overlay_body` draws the body.

use uzor::input::driver::CoordinatorDriver;
use uzor::input::{LayerId, Sense};
use uzor::render::{InvalidateBits, RenderContext};

use crate::handle::{App, FrameTime, HookOp, HookOps, OverlayCx, PanelCx, VisualView, Widgets};
use crate::types::command::{AppCommand, LayoutCmd};
use crate::types::ids::{Seconds, WindowId};
use crate::types::ops::{FocusOp, InputOp, LayoutOp, OverlayOp, ScopeOwner, WindowOp};
use crate::types::overlay_model::OverlayModel;
use crate::types::spec::Spec;
use crate::types::window::{Point, WindowCommand};

use super::{Kernel, Phase};

/// What a compose hands back to the runtime: the commands the window's
/// hooks declared (design §6.3 — applied by the next settle pass's drain).
/// Intents produced in phase 6 go straight into the kernel outbox.
pub(crate) struct ComposeOut<S: Spec> {
    /// Commands declared by the window's hooks, in declaration order.
    pub commands: Vec<AppCommand<S>>,
    /// This compose invalidated its window again (a hook's `request_frame`,
    /// or clicks the app reads next compose): the host must tick once more
    /// even though the tick's wake was computed before this paint.
    pub wants_frame: bool,
}

impl<S: Spec> Kernel<S> {
    /// The accessibility tree of `win`'s last composed frame.
    pub(crate) fn a11y_tree(&self, win: WindowId) -> uzor::a11y::A11yTree {
        let v = self.input.view();
        let mut t = v.coordinator(win).map(|c| c.a11y_tree()).unwrap_or_default();
        // Focus lives in the input engine, not the coordinator's widget state.
        t.set_focus(v.focused(win));
        t
    }

    /// Every widget registered in `win`'s last composed frame.
    pub(crate) fn widget_snapshot(&self, win: WindowId) -> Vec<uzor::input::core::WidgetInfo> {
        self.input.view().coordinator(win).map(|c| c.widget_snapshot()).unwrap_or_default()
    }

    /// Borrow only the last frame's registered bounds for automation.
    #[cfg(feature = "automation")]
    pub(crate) fn widget_bounds(&self, win: WindowId) -> Option<impl ExactSizeIterator<Item = (&uzor::WidgetId, uzor::Rect)>> {
        Some(self.input.view().coordinator(win)?.widget_bounds())
    }

    /// Phases 5-6 for one window. `render` paints at the window's own
    /// scale; time comes from the runtime, never from a clock.
    pub(crate) fn compose(
        &mut self,
        now: Seconds,
        win: WindowId,
        app: &mut impl App<Spec = S>,
        render: &mut dyn RenderContext,
    ) -> ComposeOut<S> {
        self.clock.begin(Phase::Compose);
        let mut out = ComposeOut {
            commands: Vec::new(),
            wants_frame: false,
        };
        let mut hook_ops: Vec<HookOp<S>> = Vec::new();

        let Some(geometry) = self.windows.view().window(win).map(|w| *w.geometry()) else {
            self.clock.idle();
            return out;
        };
        let dpr = geometry.scale;
        let tokens = self.windows.view().tokens().clone();

        // The frame's truth, built BEFORE `BeginFrame` clears the last
        // frame's clicks (the one-frame-latency immediate-mode read).
        let mut view = self.visual_view(win);

        // ChromeModel duality: the app declares per frame, the layout
        // engine is the single writer; apply only on change.
        let mut declared = app.chrome_model(win);
        if !crate::types::controls::HOST_HAS_WINDOW_CONTROLS {
            declared.floating = None;
        }
        // Custom / transparent decorations: the floating min/max/close band
        // is a top safe-area inset, so phone layouts and `env(safe-area-inset-top)`
        // clear the close button. The host's own inset (notch, status bar) wins
        // when it is taller.
        if let Some(top) = declared.floating.as_ref().map(|fc| fc.reserved_top()) {
            if top > view.safe_area.top {
                view.safe_area.top = top;
                if let Some(g) = self.windows.view().window(win).map(|w| *w.geometry()) {
                    uzor::ui::media::set_current(uzor::ui::media::MediaEnv {
                        width: g.viewport.width,
                        height: g.viewport.height,
                        coarse: self.coarse_pointer,
                        hover: !self.coarse_pointer,
                        safe: view.safe_area,
                        keyboard: view.keyboard,
                        dark: self.windows.view().dark(),
                        reduced_motion: self.windows.view().reduced_motion(),
                    });
                }
            }
        }
        let same = self
            .layout
            .view()
            .window(win)
            .is_some_and(|wv| wv.chrome_model().same_as(&declared));
        if !same {
            let fx = self.layout.apply(LayoutOp::Cmd(LayoutCmd::SetChromeModel {
                win,
                model: declared,
            }));
            self.conduct_layout(now, fx);
        }

        let time = FrameTime {
            now,
            dt: now.get() - self.last_frame.get(&win).copied().unwrap_or(now).get(),
        };

        // `BeginFrame`: the cooked pointer input enters the coordinator.
        let fx = self.input.apply(InputOp::BeginFrame { win, now });
        self.conduct_input(now, fx);

        // Rounded window shape (floating controls): clip the whole frame.
        let shape = self
            .layout
            .view()
            .window(win)
            .and_then(|wv| wv.chrome_model().floating.clone())
            .map(|fc| {
                let (vp, maxed) = self
                    .windows
                    .view()
                    .window(win)
                    .map_or_else(Default::default, |w| (w.geometry().viewport, w.geometry().maximized));
                fc.begin_clip(render, vp, maxed);
            })
            .is_some();

        // -- dock leaves (main layer), chrome strip above them -----------
        {
            let lview = self.layout.view();
            if let Some(wv) = lview.window(win) {
                // The chrome strip (plain paint; the lib `draw_chrome`
                // mapping lands with F11 goldens). Chrome hit-testing is
                // the layout engine's own — nothing registers here.
                // Chrome strip: the same composite the hit-test classifies.
                super::furniture::paint_chrome(render, wv, &tokens);

                let leaves = wv.dock_view().leaves;
                for leaf_view in &leaves {
                    if leaf_view.hidden {
                        continue;
                    }
                    let Some(leaf) = wv.dock().tree().leaf(leaf_view.leaf) else {
                        continue;
                    };
                    let Some(panel) = leaf.active_panel() else {
                        continue;
                    };
                    let mut hooks = HookOps::default();
                    {
                        let Some((coord, states, selectables)) = self.input.compose_parts(win) else {
                            break;
                        };
                        let mut cx = PanelCx {
                            window: win,
                            leaf: leaf_view.leaf,
                            panel,
                            index: leaf.active_tab,
                            rect: leaf_view.rect,
                            dpr,
                            tokens: &tokens,
                            render: &mut *render,
                            widgets: Widgets {
                                coord,
                                states,
                                selectables,
                                layer: LayerId::main(),
                            },
                            view: &view,
                            time,
                            out: &mut hooks,
                        };
                        app.panel(&mut cx);
                    }
                    hook_ops.append(&mut hooks.ops);
                }
                // Floating panel bodies do not compose in F7: their rects
                // and tabs publish (snapshot `floating`), the engine drags
                // and snaps them, but the `DockState` exposes no floating
                // panel values to hand to `App::panel` (recorded gap).
                super::furniture::paint_dock(render, wv, &tokens);
            }
        }

        // -- overlays, bottom to top -------------------------------------
        let overlays = self.overlays.view().snapshot(win);
        for (z, ov) in overlays.iter().enumerate() {
            let model = app.overlay_model(win, ov.id);
            let layer = overlay_layer(ov.slot);
            let mut hooks = HookOps::default();
            {
                let Some((coord, states, selectables)) = self.input.compose_parts(win) else {
                    break;
                };
                // Layers are per-frame in the coordinator: the stack is
                // rebuilt every compose, in snapshot order, with the modal
                // flag driving the hit-test barrier.
                coord.push_layer(layer.clone(), 1 + z as u32, ov.modal);

                // Modal backdrop (dimming the world is the frame's job).
                if let OverlayModel::Modal(m) = &model {
                    if m.backdrop {
                        let viewport = self
                            .windows
                            .view()
                            .window(win)
                            .map_or_else(Default::default, |w| w.geometry().viewport);
                        render.set_fill_color_alpha("#000000", 0.35);
                        render.fill_rect(0.0, 0.0, viewport.width, viewport.height);
                    }
                }

                // The frame itself: a click-catching registration (inside
                // clicks must not fall through to the dock) and a plain
                // token-colored box.
                coord.register_on_layer(ov_host_id(ov.slot), ov.rect, Sense::CLICK, &layer);
                // `Custom` overlays paint their whole rect (rounded cards,
                // shadows): no square box under them.
                if !matches!(model, OverlayModel::Custom) {
                    let css = tokens.semantic.surface_floating.to_css();
                    render.set_fill_color(&css);
                    render.fill_rect(ov.rect.x, ov.rect.y, ov.rect.width, ov.rect.height);
                }

                let mut cx = OverlayCx {
                    window: win,
                    id: ov.id,
                    // F7 plain frame: the body fills the frame (the lib
                    // `body_rect` of a header / tab / footer frame is F8).
                    body: ov.rect,
                    rect: ov.rect,
                    dpr,
                    tokens: &tokens,
                    render: &mut *render,
                    widgets: Widgets {
                        coord,
                        states,
                        selectables,
                        layer,
                    },
                    view: &view,
                    time,
                    out: &mut hooks,
                };
                app.overlay_body(&mut cx);
            }
            hook_ops.append(&mut hooks.ops);
        }

        // Floating window controls: above the dock and overlays.
        {
            let lview = self.layout.view();
            if let Some(fc) = lview.window(win).and_then(|wv| wv.chrome_model().floating.clone()) {
                let (viewport, maximized) = self
                    .windows
                    .view()
                    .window(win)
                    .map_or_else(Default::default, |w| (w.geometry().viewport, w.geometry().maximized));
                let hover = view.pointer.and_then(|p| fc.button_at(viewport, p));
                fc.paint(render, viewport, maximized, hover, view.button_down);
            }
        }

        if shape {
            render.restore();
        }

        // Focus ring over whatever registered this frame (the view's focus
        // is the last evaluated one; a field focused by the previous tick
        // has re-registered above).
        {
            // `:focus-visible`: keyboard focus only, like the browser default.
            let ring = view.focused.as_ref().filter(|_| view.focus_visible).and_then(|id| {
                self.input
                    .view()
                    .coordinator(win)
                    // Text fields show focus with their caret / border; no ring.
                    .filter(|c| c.text_fields().field_state(id).is_none())
                    .and_then(|c| c.widget_rect(id).map(|r| (r, c.focus_radius(id))))
            });
            super::furniture::paint_focus_ring(render, &tokens, ring);
        }

        #[cfg(feature = "inspector")]
        self.paint_inspector(win, &view, render);

        // `EndFrame`: this frame's registrations evaluate (hover, clicks).
        let hover_before = self.input.view().window(win).and_then(|v| v.hovered);
        let focus_before = self.input.view().window(win).map(|v| (v.focused.clone(), v.focus_visible));
        let fx = self.input.apply(InputOp::EndFrame { win, now });
        self.conduct_input(now, fx);
        if self.touch_win == Some(win) {
            if let Some(at) = self.touch_tap {
                let current = self.input.view().coordinator(win).and_then(|c| c.pointer_registration_at(at.x, at.y));
                if self.last_touch_owner != Some((win, current)) {
                    self.touch_tap = None;
                    self.last_touch_owner = None;
                }
            }
        }
        // Hover evaluated here is painted by the NEXT compose (like clicks below);
        // without a follow-up frame the hover state shows one input late.
        // Same for focus: a Tab resolved here moves the ring on the next compose,
        // which must not wait for another input event.
        if self.input.view().window(win).map(|v| (v.focused.clone(), v.focus_visible)) != focus_before {
            self.invalidate(win, None, InvalidateBits::ALL);
            out.wants_frame = true;
        }
        if self.input.view().window(win).and_then(|v| v.hovered) != hover_before {
            self.invalidate(win, None, InvalidateBits::ALL);
            out.wants_frame = true;
        }
        // Clicks evaluated here are read by the app on the NEXT compose; on a
        // dirty-driven cadence nothing else would schedule it until the next
        // input event, so a click would surface one interaction late.
        // Publish the current keyboard inset after release even on a miss.
        let inset_released = view.press_origin.is_none() && view.keyboard > geometry.keyboard;
        if inset_released || !self.input.view().clicked(win).is_empty() {
            self.invalidate(win, None, InvalidateBits::ALL);
            out.wants_frame = true;
        }

        // Scope members: an overlay opens its scope with an empty member
        // list (blocking all focus); once its body composed, the members
        // are this frame's focus-wanting registrations on its layer.
        for ov in &overlays {
            if ov.scope_depth == 0 {
                continue;
            }
            let members = self
                .input
                .view()
                .coordinator(win)
                .map(|c| c.focusable_ids(Some(&overlay_layer(ov.slot))))
                .unwrap_or_default();
            let fx = self.input.apply(InputOp::Focus {
                win,
                now,
                op: FocusOp::SetMembers {
                    owner: ScopeOwner::Overlay(ov.slot),
                    members,
                },
            });
            self.conduct_input(now, fx);
        }

        // -- phase 6: responses -------------------------------------------
        // This frame's clicks on overlay parts resolve through the
        // window's dispatcher (frame buttons, body composites); every
        // other click stays in the view for the app to read next frame.
        let clicked: Vec<_> = self.input.view().clicked(win).to_vec();
        if !clicked.is_empty() {
            let cursor = self
                .input
                .view()
                .coordinator(win)
                .and_then(|c| c.pointer_pos())
                .map_or_else(Point::default, |(x, y)| Point::new(x, y));
            for (widget, _count) in clicked {
                let fx = self.overlays.apply(OverlayOp::Click {
                    win,
                    widget,
                    cursor,
                });
                self.conduct_overlay(now, fx);
            }
        }

        // The hooks' declared effects (design §6.3): repaint requests
        // invalidate, IME areas go to the host queue, commands travel back
        // to the runtime for the next settle pass's drain.
        for op in hook_ops {
            match op {
                HookOp::RequestFrame => {
                    self.invalidate(win, None, InvalidateBits::ALL);
                    out.wants_frame = true;
                }
                HookOp::ImeArea(rect) => {
                    let fx = self.windows.apply(WindowOp::Enqueue {
                        win,
                        cmd: WindowCommand::SetImeCursorArea(rect),
                    });
                    self.conduct_window_all(now, fx);
                }
                HookOp::Command(cmd) => out.commands.push(cmd),
            }
        }

        self.last_frame.insert(win, now);
        self.clock.idle();
        out
    }

    /// The hook-read truth of a window at compose start (design §5.2):
    /// hover / press / focus / capture from the input engine's evaluated
    /// state, the last frame's clicks and the pending scroll, the open
    /// overlay stack bottom to top.
    fn visual_view(&mut self, win: WindowId) -> VisualView<S> {
        let iview = self.input.view();
        let input = iview.window(win).unwrap_or_default();
        let mut view = VisualView::<S>::default();
        view.hovered = input.hovered;
        view.pressed = input.pressed;
        view.focused = input.focused;
        view.focus_visible = input.focus_visible;
        view.captured = input.captured;
        view.clicked = iview.clicked(win).to_vec();
        view.release = iview.release(win);
        // DOM propagation paths from last frame's parent chain (the
        // registrations the clicks and the hover were evaluated against).
        if let Some(coord) = iview.coordinator(win) {
            view.hover_path = view.hovered.as_ref().map(|h| coord.path_of(h)).unwrap_or_default();
            view.click_paths = view.clicked.iter().map(|(w, _)| coord.path_of(w)).collect();
            view.focus_path = view.focused.as_ref().map(|f| coord.path_of(f)).unwrap_or_default();
        }
        view.scroll = iview.pending_scroll(win);
        view.scroll_precise = iview.pending_scroll_precise(win);
        view.scroll_touch = iview.pending_scroll_touch(win);
        (view.pointer, view.button_down) = iview.pointer(win);
        view.press_origin = iview.press_origin(win);
        view.context = iview.context_click(win);
        view.selections = iview.selections(win).map(<[_]>::to_vec).unwrap_or_default();
        // Gestures wait for the window's next compose (frames are paced; a tick
        // without a frame must not drop them).
        view.gestures = self.gestures.remove(&win).unwrap_or_default();
        view.captured_gestures = self.captured.remove(&win).unwrap_or_default();
        view.coarse_pointer = self.coarse_pointer;
        let wv = self.windows.view();
        if let Some(g) = wv.window(win).map(|w| *w.geometry()) {
            view.safe_area = g.safe_area;
            view.keyboard = self.input.layout_keyboard(win, g.keyboard);
            // The CSS media environment this window's sheets parse against
            // (`@media`, `env(safe-area-inset-*)`); apps re-parse when
            // `uzor::ui::media::generation()` moves.
            uzor::ui::media::set_current(uzor::ui::media::MediaEnv {
                width: g.viewport.width,
                height: g.viewport.height,
                coarse: self.coarse_pointer,
                hover: !self.coarse_pointer,
                safe: g.safe_area,
                keyboard: view.keyboard,
                dark: wv.dark(),
                reduced_motion: wv.reduced_motion(),
            });
        }
        view.open_overlays = self
            .overlays
            .view()
            .snapshot(win)
            .iter()
            .map(|o| o.id)
            .collect();
        view.prev_hover_path = self.hover_paths.insert(win, view.hover_path.clone()).unwrap_or_default();
        view.prev_focus_path = self.focus_paths.insert(win, view.focus_path.clone()).unwrap_or_default();
        view
    }
}

/// The coordinator layer of an overlay instance (`overlay:{slot}` — the
/// name the scope-members collection and the body registrations share).
fn overlay_layer(slot: crate::types::ids::OverlaySlot) -> LayerId {
    LayerId::new(&format!("overlay:{}", slot.0))
}

/// The frame's widget id (`overlay-{slot}` — the prefix the window's
/// `ClickDispatcher` resolves `{host}:close` / `{host}:tab:*` under).
fn ov_host_id(slot: crate::types::ids::OverlaySlot) -> uzor::WidgetId {
    uzor::WidgetId::from(format!("overlay-{}", slot.0))
}

#[cfg(feature = "inspector")]
impl<S: Spec> Kernel<S> {
    /// Record every widget registered this frame (with its matched style rules) and
    /// paint the F12 overlay on top.
    fn paint_inspector(&mut self, win: WindowId, view: &VisualView<S>, render: &mut dyn RenderContext) {
        use uzor::ui::inspector::InspectBox;
        if !self.inspector.enabled {
            uzor::ui::inspector::take_noted();
            return;
        }
        self.inspector.begin_frame();
        let widgets = self.input.view().coordinator(win).map(|c| c.widget_snapshot()).unwrap_or_default();
        for w in widgets {
            let mut b = InspectBox::new(w.id.as_str(), format!("{:?}", w.kind), w.rect);
            if let Some(p) = &w.parent {
                b.notes.push(format!("parent {}", p.as_str()));
            }
            for a in uzor::ui::style::trace::of(w.id.as_str()).unwrap_or_default() {
                b.notes.push(format!("{}: {}  <- {}", a.property, a.value, a.selector));
            }
            self.inspector.record(b);
        }
        for mut b in uzor::ui::inspector::take_noted() {
            for a in uzor::ui::style::trace::of(&b.id).unwrap_or_default() {
                b.notes.push(format!("{}: {}  <- {}", a.property, a.value, a.selector));
            }
            self.inspector.record(b);
        }
        if let Some(p) = view.pointer {
            self.inspector.pointer_move(p.0, p.1);
        }
        let vp = self.windows.view().window(win).map_or_else(Default::default, |w| w.geometry().viewport);
        self.inspector.paint(render, uzor::Rect::new(0.0, 0.0, vp.width, vp.height));
    }
}
