//! Framework overlays in a host that already owns its window, renderer and input.
//!
//! Keep one [EmbeddedOverlays] for the lifetime of the host. Call
//! [EmbeddedOverlays::viewport] before the first open and on geometry changes.
//! Register the background normally, then call [EmbeddedOverlays::compose]
//! once per frame on the same coordinator. The callback can borrow the
//! host's RenderContext. Feed each input once, before the host's own handlers.
//! Only [PointerRoute::Pass] permits dispatch to the background.
//!
//! Positions, anchors and viewport are logical coordinates of the same
//! window. The host owns focus, timers, rendering and actual widget actions.
//! Apply a returned close once and recompose after structure or geometry
//! changes. No method synthesizes a click, opens a window or runs a second
//! input frame.

use crate::engine::overlays::OverlayEngine;
use crate::types::ops::{Intercepted, KeyRoute, OverlayOp};
use crate::types::vecmap::{VecMap, VecSet};
use crate::{KeyInput, KeyState, OverlayCmd, OverlaySlot, Point, PointerInput, Seconds, WheelInput, WindowId};
use uzor::input::{InputCoordinator, KeyCode, LayerId, MouseButton};
use uzor::{Rect, WidgetId};

pub use crate::engine::overlays::{OverlayBody, OverlayEffects, OverlayEngineView, OverlayEntryView, OverlayHit};
pub use crate::types::ops::{OverlayEffect, PointerRoute};
pub use uzor::layout::OverlayKind;

/// The same layer identity used by normal Framework composition and focus.
pub fn overlay_layer(slot: OverlaySlot) -> LayerId {
    LayerId::new(&format!("overlay:{}", slot.0))
}

/// One routing decision. The host delivers the event to at most one owner.
#[derive(Debug)]
pub struct Delivery<O> {
    /// Pass to the application, address one overlay instance, or stop.
    pub route: PointerRoute<O>,
    /// Topmost registered widget of this overlay, if any. During a press
    /// this is the original target, even on a drag outside. A release to
    /// a captured widget is not by itself a successful click.
    pub widget: Option<WidgetId>,
    /// Stack changes, including every close and its cause, in engine order.
    pub effects: OverlayEffects<O>,
}

impl<O> Delivery<O> {
    fn new(route: PointerRoute<O>) -> Self {
        Self { route, widget: None, effects: OverlayEffects::new() }
    }
}

struct Press<O> {
    button: MouseButton,
    route: PointerRoute<O>,
    widget: Option<WidgetId>,
}

/// Adapter around the same stack, placement and routing engine as Runtime.
/// Identities are application values. A slot identifies one specific opening.
pub struct EmbeddedOverlays<O> {
    engine: OverlayEngine<O>,
    presses: VecMap<WindowId, Press<O>>,
    escape_held: VecSet<WindowId>,
}

impl<O> Default for EmbeddedOverlays<O> {
    fn default() -> Self {
        Self { engine: OverlayEngine::new(), presses: VecMap::default(), escape_held: VecSet::default() }
    }
}

impl<O: Copy + Eq> EmbeddedOverlays<O> {
    /// Create an empty, window-independent stack owner.
    pub fn new() -> Self { Self::default() }

    /// Apply an existing Framework command at the host's monotonic clock.
    /// Schedule any returned auto_close_at deadline with the returned slot.
    pub fn command(&mut self, cmd: OverlayCmd<O>, now: Seconds) -> OverlayEffects<O> {
        self.engine.apply(OverlayOp::Cmd { cmd, now })
    }

    /// Place later opens and clamp current layers to this logical viewport.
    pub fn viewport(&mut self, win: WindowId, viewport: Rect) -> OverlayEffects<O> {
        self.engine.apply(OverlayOp::Reclamp { win, viewport })
    }

    /// Supply measured content size, for example after an Auto open.
    pub fn resize(&mut self, win: WindowId, id: O, width: f64, height: f64) -> OverlayEffects<O> {
        self.engine.apply(OverlayOp::Resize { win, id, width, height })
    }

    /// Fire a host-scheduled deadline. An old instance cannot close a new one.
    pub fn expire(&mut self, win: WindowId, slot: OverlaySlot) -> OverlayEffects<O> {
        self.engine.apply(OverlayOp::Fire { win, slot })
    }

    /// Drop all state belonging to a destroyed window.
    pub fn close_window(&mut self, win: WindowId) -> OverlayEffects<O> {
        self.presses.remove(&win);
        self.escape_held.remove(&win);
        self.engine.apply(OverlayOp::CloseWindow(win))
    }

    /// Borrow the actual stack. Use stack(win) for bottom-to-top layers,
    /// get(win, id) for geometry and hit(win, point) for a non-mutating probe.
    pub fn view(&self) -> OverlayEngineView<'_, O> { self.engine.view() }

    /// Draw and register each body once in paint order. Plain register calls
    /// inherit its layer. For explicit registrations use the supplied layer.
    /// Tooltips and toasts are visible but have no input surface.
    pub fn compose(
        &self, win: WindowId, coord: &mut InputCoordinator,
        mut draw: impl FnMut(OverlayEntryView<'_, O>, &mut InputCoordinator, &LayerId),
    ) {
        for entry in self.view().stack(win) {
            let bounds = (!entry.is_transparent()).then(|| entry.rect());
            coord.with_surface_layer(overlay_layer(entry.slot()), bounds, entry.policy().modal,
                |c, layer| draw(entry, c, layer));
        }
    }

    /// The overlay owning the current pointer sequence. Consumed also
    /// covers a press whose original slot was closed or replaced.
    pub fn capture(&self, win: WindowId) -> Option<PointerRoute<O>> {
        let press = self.presses.get(&win)?;
        Some(match press.route {
            PointerRoute::Overlay { id, slot }
                if !self.view().get(win, id).is_some_and(|e| e.slot() == slot) =>
                    PointerRoute::Consumed,
            route => route,
        })
    }

    fn intercept(&mut self, win: WindowId, event: Intercepted) -> Delivery<O> {
        let mut out = Delivery::new(PointerRoute::Consumed);
        for effect in self.engine.apply(OverlayOp::Intercept { win, event }) {
            match effect {
                OverlayEffect::Pointer { route, .. } => out.route = route,
                OverlayEffect::Key { route: KeyRoute::Consumed, .. } => (),
                OverlayEffect::Key { route: KeyRoute::Pass { top_overlay, modal_open }, .. } => {
                    out.route = match top_overlay.and_then(|id| self.view().get(win, id)) {
                        Some(e) => PointerRoute::Overlay { id: e.id(), slot: e.slot() },
                        None if modal_open => PointerRoute::Consumed,
                        None => PointerRoute::Pass,
                    };
                }
                other => out.effects.push(other),
            }
        }
        out
    }

    fn target(&self, out: &mut Delivery<O>, coord: &InputCoordinator, pos: Point) {
        if let PointerRoute::Overlay { slot, .. } = out.route {
            out.widget = coord.hit_surface(&overlay_layer(slot), pos.x, pos.y);
        }
    }

    /// Route one pointer event. The initiating button owns the sequence.
    /// The engine handles outside dismiss on release. Changing the stack
    /// between the two edges never retargets the release to a parent.
    pub fn pointer(&mut self, win: WindowId, coord: &InputCoordinator, input: PointerInput) -> Delivery<O> {
        use PointerInput::*;
        if let Some(press) = self.presses.get(&win) {
            if matches!(input, Down { .. }) || matches!(input, Up { button, .. } if button != press.button) {
                return Delivery::new(PointerRoute::Consumed);
            }
        }
        let held = self.capture(win);
        let mut out = self.intercept(win, Intercepted::Pointer(input));
        if let Down { pos, button, .. } = input {
            self.target(&mut out, coord, pos);
            self.presses.insert(win, Press { button, route: out.route, widget: out.widget.clone() });
        } else if let Some(route) = held {
            if route != PointerRoute::Pass {
                out.route = route;
                if route != PointerRoute::Consumed {
                    out.widget = self.presses.get(&win).and_then(|p| p.widget.clone());
                }
            } else if out.route != PointerRoute::Pass {
                out.route = PointerRoute::Consumed;
            }
            if matches!(input, Up { .. } | Cancelled) {
                self.presses.remove(&win);
            }
        } else if let Moved { pos, .. } | Up { pos, .. } = input {
            self.target(&mut out, coord, pos);
        }
        out
    }

    /// Scroll follows the engine's hit walk at the wheel position.
    pub fn wheel(&mut self, win: WindowId, coord: &InputCoordinator, input: WheelInput) -> Delivery<O> {
        let mut out = self.intercept(win, Intercepted::Wheel(input));
        self.target(&mut out, coord, input.pos);
        out
    }

    /// Offer an unhandled key. A dismissing Escape owns its repeats and
    /// release, so one physical key press cannot dismiss two layers.
    pub fn key(&mut self, win: WindowId, input: KeyInput) -> Delivery<O> {
        let esc = input.code == KeyCode::Escape;
        if esc && self.escape_held.contains(&win) {
            if input.state == KeyState::Up {
                self.escape_held.remove(&win);
            }
            return Delivery::new(PointerRoute::Consumed);
        }
        let down = esc && input.state == KeyState::Down;
        let out = self.intercept(win, Intercepted::Key(input));
        if down && out.route == PointerRoute::Consumed {
            self.escape_held.insert(win);
        }
        out
    }

    /// Forget unfinished gestures on focus loss without dismissing a layer.
    pub fn cancel(&mut self, win: WindowId) {
        self.presses.remove(&win);
        self.escape_held.remove(&win);
        self.intercept(win, Intercepted::Pointer(PointerInput::Cancelled));
    }
}
