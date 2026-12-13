//! App-owned DOM content for the native tray flyout.

use std::{cell::RefCell, fmt, rc::Rc};

use uzor::{
    render::RenderContext,
    ui::{
        dom::{self, Dom, El},
        style::{Sheet, State},
    },
    Rect,
};
use winit::{event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent}, keyboard::{Key, ModifiersState, NamedKey}};

/// An input delivered to the application that owns the tray content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayDomEvent<'a> {
    /// The element under the pointer changed.
    Hover(Option<&'a str>),
    /// A pointer click or keyboard activation of a focusable element.
    Activate(&'a str),
    /// Printable text from the current keyboard layout or a committed IME composition.
    Text(&'a str),
    /// Backspace passed to the view's active editor.
    Backspace,
    /// Enter pressed when a DOM button does not own keyboard focus.
    Submit,
}

/// What the native flyout should do after an application action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrayDomAction {
    /// Repaint the flyout and leave it open.
    #[default]
    KeepOpen,
    /// Dismiss the flyout.
    Close,
    /// Dismiss the flyout and focus the main application window.
    OpenMain,
}

/// Content for a native tray flyout. All methods run on the native UI thread.
pub trait TrayDomView {
    /// Build the body. Add IDs and use [El::tab] on interactive controls.
    fn body(&self) -> El;

    /// Apply an input and return the requested flyout action.
    fn input(&mut self, _event: TrayDomEvent<'_>) -> TrayDomAction {
        TrayDomAction::KeepOpen
    }

    /// Pointer position in logical surface coordinates. Return true to request a repaint.
    fn pointer(&mut self, _position: Option<(f64, f64)>) -> bool {
        false
    }

    /// Handle wheel movement inside a logical subregion. Return true to keep it local.
    fn scroll(&mut self, _tree: &Dom, _position: (f64, f64), _dx: f64, _dy: f64) -> bool {
        false
    }

    /// Handle a middle-button drag inside a logical subregion.
    fn pan(&mut self, _tree: &Dom, _position: Option<(f64, f64)>, _pressed: bool) -> bool {
        false
    }

    /// Paint application slots or additional decorations after the DOM.
    fn paint(&self, _ctx: &mut dyn RenderContext, _tree: &Dom, _seconds: f64, _reduced_motion: bool) {}

    /// Request periodic frames while the flyout is visible.
    fn animated(&self) -> bool {
        false
    }
}

/// A DOM flyout with a logical width, a maximum logical height and its own stylesheet.
/// The host measures the body and keeps the lower edge anchored when the tray is below it.
#[derive(Clone)]
pub struct TrayDom {
    pub(crate) width: u32,
    pub(crate) max_height: u32,
    sheet: Rc<Sheet>,
    view: Rc<RefCell<dyn TrayDomView>>,
}

impl TrayDom {
    /// Create a popup definition in logical pixels.
    pub fn new(width: u32, max_height: u32, sheet: Sheet, view: impl TrayDomView + 'static) -> Self {
        Self {
            width: width.max(1),
            max_height: max_height.max(1),
            sheet: Rc::new(sheet),
            view: Rc::new(RefCell::new(view)),
        }
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn thumbnail(&self, max_width: u32, max_height: u32) -> Option<uzor::RgbaIcon> {
        use uzor::render::{Painter, ShapeHelpers};
        use uzor_render_tiny_skia::TinySkiaCpuRenderContext;
        let view = self.view.try_borrow().ok()?;
        let body = view.body();
        // Measure the full content before scaling it into the shell's requested bitmap.
        let mut measure = TinySkiaCpuRenderContext::new(1, 1, 1.0);
        let width = f64::from(self.width);
        let tree = dom::lay_out_in(&mut measure, &self.sheet, &body, 0.0, 0.0, width, None, &|_| State::NONE);
        let height = tree.root.height.ceil().max(1.0);
        let scale = (f64::from(max_width) / width).min(f64::from(max_height) / height).min(1.0);
        let pixel_width = (width * scale).floor().max(1.0) as u32;
        let pixel_height = (height * scale).floor().max(1.0) as u32;
        let mut ctx = TinySkiaCpuRenderContext::new(pixel_width, pixel_height, scale);
        uzor::render::Painter::scale(&mut ctx, scale, scale);
        ctx.set_fill_color("#141b28");
        ctx.fill_rect(0.0, 0.0, width, height);
        dom::paint(&mut ctx, &tree);
        view.paint(&mut ctx, &tree, 0.0, true);
        Some(uzor::RgbaIcon::from_rgba(pixel_width, pixel_height, ctx.pixmap().data().to_vec()))
    }

    pub(crate) fn animated(&self) -> bool {
        self.view.borrow().animated()
    }
}

impl fmt::Debug for TrayDom {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrayDom").field("width", &self.width).field("max_height", &self.max_height).finish_non_exhaustive()
    }
}

#[derive(Default)]
pub(crate) struct DomInput {
    tree: Dom,
    pointer: Option<(f64, f64)>,
    hovered: Option<String>,
    pressed: Option<String>,
    focused: Option<String>,
    modifiers: ModifiersState,
    scroll: f64,
    overflow: f64,
    panning: bool,
    scrollbar: Option<Rect>,
    scroll_drag: Option<f64>,
}

impl DomInput {
    fn state(&self, id: &str) -> State {
        let mut state = State::NONE;
        if self.hovered.as_deref() == Some(id) {
            state = state | State::HOVER;
        }
        if self.pressed.as_deref() == Some(id) {
            state = state | State::ACTIVE;
        }
        if self.focused.as_deref() == Some(id) {
            state = state | State::FOCUS | State::FOCUS_VISIBLE;
        }
        state
    }

    pub(crate) fn paint(&mut self, ctx: &mut dyn RenderContext, content: &TrayDom, width: f64, max_height: f64, t: f64, reduced: bool) -> f64 {
        let view = content.view.borrow();
        let body = view.body();
        let viewport = Rect::new(0.0, 0.0, width, max_height);
        let full = dom::lay_out_in(ctx, &content.sheet, &body, 0.0, 0.0, width, Some(viewport), &|id| self.state(id));
        let height = full.root.height.ceil().clamp(1.0, max_height);
        self.overflow = (full.root.height - max_height).max(0.0);
        self.scroll = self.scroll.min(self.overflow);
        self.tree = if self.scroll > 0.0 { full.moved(0.0, -self.scroll) } else { full };
        dom::paint(ctx, &self.tree);
        view.paint(ctx, &self.tree, t, reduced);
        self.scrollbar = if self.overflow > 0.0 && height >= 24.0 {
            Some(Rect::new(width - 8.0, 5.0, 3.0, height - 10.0))
        } else {
            self.scroll_drag = None;
            None
        };
        if let Some(track) = self.scrollbar.filter(|_| self.scrollbar_visible()) {
            paint_tray_scrollbar(ctx, track, scroll_thumb(track, self.overflow, self.scroll));
        }
        height
    }

    /// Return whether the input changed the presentation and what the app asked the host to do.
    pub(crate) fn event(&mut self, content: &TrayDom, event: &WindowEvent, scale: f64) -> (bool, TrayDomAction) {
        use WindowEvent::*;
        let mut view = content.view.borrow_mut();
        let (dirty, action) = match event {
            CursorMoved { position, .. } => {
                let previous_scrollbar = self.scrollbar_visible();
                self.pointer = Some((position.x / scale, position.y / scale));
                let painted = view.pointer(self.pointer) || previous_scrollbar != self.scrollbar_visible();
                if let (Some(track), Some(offset)) = (self.scrollbar, self.scroll_drag) {
                    self.drag_scroll(track, position.y / scale, offset);
                    return (true, TrayDomAction::KeepOpen);
                }
                if self.panning {
                    return (view.pan(&self.tree, self.pointer, true) || painted, TrayDomAction::KeepOpen);
                }
                let next = self.at_pointer();
                if next == self.hovered {
                    return (painted, TrayDomAction::KeepOpen);
                }
                self.hovered = next;
                (true, view.input(TrayDomEvent::Hover(self.hovered.as_deref())))
            }
            CursorLeft { .. } => {
                self.pointer = None;
                if std::mem::take(&mut self.panning) { view.pan(&self.tree, None, false); }
                view.pointer(None);
                self.pressed = None;
                self.hovered = None;
                self.scroll_drag = None;
                (true, view.input(TrayDomEvent::Hover(None)))
            }
            MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if let (Some(track), Some((x, y))) = (self.scrollbar, self.pointer) {
                    if scrollbar_hover(track, (x, y)) {
                        let thumb = scroll_thumb(track, self.overflow, self.scroll);
                        let offset = if (thumb.y..=thumb.y + thumb.height).contains(&y) {
                            y - thumb.y
                        } else {
                            thumb.height / 2.0
                        };
                        self.pressed = None;
                        self.hovered = None;
                        self.scroll_drag = Some(offset);
                        self.drag_scroll(track, y, offset);
                        return (true, view.input(TrayDomEvent::Hover(None)));
                    }
                }
                self.pressed = self.at_pointer().filter(|id| self.tree.tabbable().any(|target| target == id));
                self.focused = None;
                (true, TrayDomAction::KeepOpen)
            }
            MouseInput { state: ElementState::Released, button: MouseButton::Left, .. } => {
                if self.scroll_drag.take().is_some() {
                    return (true, TrayDomAction::KeepOpen);
                }
                let pressed = self.pressed.take();
                let action = pressed.filter(|id| Some(id) == self.at_pointer().as_ref())
                    .map_or(TrayDomAction::KeepOpen, |id| view.input(TrayDomEvent::Activate(&id)));
                (true, action)
            }
            MouseInput { state, button: MouseButton::Middle, .. } => {
                if *state == ElementState::Pressed {
                    self.panning = view.pan(&self.tree, self.pointer, true);
                    return (self.panning, TrayDomAction::KeepOpen);
                }
                let handled = std::mem::take(&mut self.panning)
                    && view.pan(&self.tree, self.pointer, false);
                (handled, TrayDomAction::KeepOpen)
            }
            ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
                (false, TrayDomAction::KeepOpen)
            }
            MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (f64::from(*x) * 32.0, f64::from(*y) * 32.0),
                    MouseScrollDelta::PixelDelta(position) => (position.x / scale, position.y / scale),
                };
                if self.pointer.is_some_and(|position| view.scroll(&self.tree, position, dx, dy)) {
                    return (true, TrayDomAction::KeepOpen);
                }
                let scroll = (self.scroll - dy).clamp(0.0, self.overflow);
                let changed = scroll != self.scroll;
                if changed {
                    self.scroll = scroll;
                    self.pressed = None;
                    self.hovered = None;
                    return (true, view.input(TrayDomEvent::Hover(None)));
                }
                (false, TrayDomAction::KeepOpen)
            }
            KeyboardInput { event, .. } if event.state == ElementState::Pressed => match &event.logical_key {
                Key::Named(NamedKey::Tab) => {
                    let targets: Vec<_> = self.tree.tabbable().collect();
                    if targets.is_empty() {
                        return (false, TrayDomAction::KeepOpen);
                    }
                    let backwards = self.modifiers.shift_key();
                    let next = match targets.iter().position(|id| Some(*id) == self.focused.as_deref()) {
                        Some(index) if backwards => (index + targets.len() - 1) % targets.len(),
                        Some(index) => (index + 1) % targets.len(),
                        None if backwards => targets.len() - 1,
                        None => 0,
                    };
                    self.focused = Some(targets[next].to_owned());
                    (true, TrayDomAction::KeepOpen)
                }
                Key::Named(NamedKey::Enter | NamedKey::Space) if !event.repeat => {
                    let focused = self.focused.as_deref().filter(|id| self.tree.tabbable().any(|target| target == *id));
                    let action = match focused {
                        Some(id) => view.input(TrayDomEvent::Activate(id)),
                        None if event.logical_key == Key::Named(NamedKey::Enter) => view.input(TrayDomEvent::Submit),
                        None => view.input(TrayDomEvent::Text(" ")),
                    };
                    (true, action)
                }
                Key::Named(NamedKey::Backspace) => (true, view.input(TrayDomEvent::Backspace)),
                _ => {
                    let text = event.text.as_deref().filter(|text| text.chars().any(|c| !c.is_control()));
                    text.map_or((false, TrayDomAction::KeepOpen), |text| (true, view.input(TrayDomEvent::Text(text))))
                }
            },
            Ime(winit::event::Ime::Commit(text)) => (true, view.input(TrayDomEvent::Text(text))),
            _ => (false, TrayDomAction::KeepOpen),
        };
        (dirty, action)
    }

    fn scrollbar_visible(&self) -> bool {
        self.scroll_drag.is_some() || self.scrollbar.zip(self.pointer)
            .is_some_and(|(track, point)| scrollbar_hover(track, point))
    }

    fn drag_scroll(&mut self, track: Rect, y: f64, offset: f64) {
        let travel = track.height - scroll_thumb(track, self.overflow, self.scroll).height;
        if travel > 0.0 {
            self.scroll = ((y - track.y - offset) / travel).clamp(0.0, 1.0) * self.overflow;
        }
    }

    fn at_pointer(&self) -> Option<String> {
        let (x, y) = self.pointer?;
        self.tree.hit(x, y).map(str::to_owned)
    }

    pub(crate) fn clear(&mut self, content: &TrayDom) {
        let mut view = content.view.borrow_mut();
        if self.panning { view.pan(&self.tree, self.pointer, false); }
        *self = Self::default();
        view.pointer(None);
        view.input(TrayDomEvent::Hover(None));
    }

    pub(crate) fn clear_press(&mut self) {
        self.pressed = None;
        self.scroll_drag = None;
    }
}

fn scroll_thumb(track: Rect, overflow: f64, scroll: f64) -> Rect {
    let fraction_visible = (track.height + 10.0) / (track.height + 10.0 + overflow);
    let height = (track.height * fraction_visible).min(track.height).max(12.0);
    let y = track.y + (track.height - height) * (scroll / overflow).clamp(0.0, 1.0);
    Rect::new(track.x, y, track.width, height)
}

fn scrollbar_hover(track: Rect, (x, y): (f64, f64)) -> bool {
    x >= track.x - 7.0 && x <= track.x + track.width + 5.0
        && y >= track.y && y <= track.y + track.height
}

/// Paint the shared tray scrollbar track and thumb inside their logical rectangles.
pub fn paint_tray_scrollbar(ctx: &mut dyn RenderContext, track: Rect, thumb: Rect) {
    ctx.set_fill_color("#3d4259");
    ctx.fill_rounded_rect(track.x, track.y, track.width, track.height, track.width / 2.0);
    ctx.set_fill_color("#a99aca");
    ctx.fill_rounded_rect(thumb.x, thumb.y, thumb.width, thumb.height, thumb.width / 2.0);
}
