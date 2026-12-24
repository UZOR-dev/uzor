//! DOM listeners (design §2.4).
//!
//! Closures only enqueue [`InputEnvelope`]s and call [`RafWake::request`].
//! They never touch the [`Runtime`](crate::Runtime). The event list matches
//! `uzor-window-web`'s `WebWindowProvider` (pointer capture, wheel, keys,
//! touch, focus, resize, clipboard) plus composition events, file drop,
//! `ResizeObserver`, `prefers-color-scheme`, `visibilitychange` and
//! `beforeunload` (design §2.2 web producers).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Document, DragEvent, Element, Event, EventTarget, HtmlCanvasElement, KeyboardEvent, MouseEvent,
    WheelEvent,
};

use super::raf::now_seconds;
use super::translate::{
    canvas_local, composition_from_dom, key_from_dom, mods, physical_size, pointer_from_dom,
    raw_delta, touch_from_local, wheel_from_css_px,
};
use super::WebHostError;
use crate::types::bus::{
    DropInput, DroppedFile, InputEnvelope, InputEvent, WindowInput,
};
use crate::types::ids::{Seconds, Ticket, WindowId};
use uzor::input::{KeyCode, KeyboardShortcut, ModifierKeys};
use uzor_window_web::normalize_wheel_delta_to_css_px;

/// Idempotent "please run a frame" handle. Shared by every DOM closure.
#[derive(Clone)]
pub struct RafWake {
    arm: Rc<dyn Fn()>,
}

impl RafWake {
    pub(super) fn new(arm: Rc<dyn Fn()>) -> Self {
        Self { arm }
    }

    /// Schedule one frame if one is not already armed.
    pub fn request(&self) {
        (self.arm)();
    }
}

/// Single-thread input queue (ban F5 allows `RefCell` in `host/*`).
///
/// Events that arrive before the canvas is bound to a [`WindowId`] are held
/// and stamped on bind. Pre-bind resizes are dropped: `Created` carries the
/// initial size.
#[derive(Clone)]
pub struct Queue {
    events: Rc<RefCell<VecDeque<InputEnvelope>>>,
    early: Rc<RefCell<Vec<(Seconds, InputEvent)>>>,
    window: Rc<Cell<Option<WindowId>>>,
    raw_delta: Rc<Cell<bool>>,
    pending_reads: Rc<RefCell<VecDeque<Ticket>>>,
    /// The focused widget's copy offer (`ClipboardCmd::Offer`), written by
    /// the `copy` / `cut` events inside the gesture.
    copy_buf: Rc<RefCell<Option<String>>>,
}

impl Queue {
    pub(super) fn new() -> Self {
        Self {
            events: Rc::new(RefCell::new(VecDeque::new())),
            early: Rc::new(RefCell::new(Vec::new())),
            window: Rc::new(Cell::new(None)),
            raw_delta: Rc::new(Cell::new(false)),
            pending_reads: Rc::new(RefCell::new(VecDeque::new())),
            copy_buf: Rc::new(RefCell::new(None)),
        }
    }

    /// The bound window, if the first `Spawn` has been applied.
    pub fn window(&self) -> Option<WindowId> {
        self.window.get()
    }

    pub(super) fn raw_delta_flag(&self) -> Rc<Cell<bool>> {
        Rc::clone(&self.raw_delta)
    }

    pub(super) fn copy_buf(&self) -> Rc<RefCell<Option<String>>> {
        Rc::clone(&self.copy_buf)
    }

    pub(super) fn pending_reads(&self) -> Rc<RefCell<VecDeque<Ticket>>> {
        Rc::clone(&self.pending_reads)
    }

    /// Enqueue one event. Unbound windows buffer it.
    pub fn push_raw(&self, event: InputEvent) {
        self.push_at(event, now_seconds());
    }

    /// The main thread can spend an entire long-press interval painting
    /// between two listeners for a short tap. Preserve the DOM capture
    /// time on the page clock. Missing or epoch-based stamps fall back
    /// to receipt rather than advancing the gesture into the future.
    pub(super) fn push_touch(&self, event: InputEvent, stamp_ms: f64, received: Seconds) {
        let at = Seconds::from_millis(stamp_ms);
        let t = if at > Seconds::ZERO && at <= received { at } else { received };
        self.push_at(event, t);
    }

    fn push_at(&self, event: InputEvent, t: Seconds) {
        if let Some(window) = self.window.get() {
            self.events
                .borrow_mut()
                .push_back(InputEnvelope { window, t, event });
        } else {
            self.early.borrow_mut().push((t, event));
        }
    }

    /// A real event must break a pause in automatic painting immediately.
    pub(super) fn has_input(&self) -> bool {
        !self.events.borrow().is_empty()
    }

    /// Pop the oldest stamped envelope.
    pub fn pop(&self) -> Option<InputEnvelope> {
        self.events.borrow_mut().pop_front()
    }

    /// Bind the canvas to `id` and stamp buffered events.
    pub fn bind_window(&self, id: WindowId) {
        self.window.set(Some(id));
        let early = std::mem::take(&mut *self.early.borrow_mut());
        for (t, event) in early {
            if matches!(event, InputEvent::Window(WindowInput::Resized { .. })) {
                continue;
            }
            self.events.borrow_mut().push_back(InputEnvelope {
                window: id,
                t,
                event,
            });
        }
    }

    pub(super) fn clear_window(&self) {
        self.window.set(None);
    }
}

/// Closures and observers kept alive for the page.
pub struct Listeners {
    _closures: Vec<Closure<dyn FnMut(Event)>>,
    _resize: Option<web_sys::ResizeObserver>,
    _media: Vec<web_sys::MediaQueryList>,
    pub(super) scale: Option<ScaleWatch>,
}

/// Install the DOM listeners. Failures forget already-registered closures so
/// dropping them cannot abort the wasm module.
pub fn install(
    canvas: &HtmlCanvasElement,
    q: Queue,
    wake: RafWake,
    reserved_shortcuts: Vec<KeyboardShortcut>,
) -> Result<Listeners, WebHostError> {
    let mut closures = Vec::new();
    let window = web_sys::window().ok_or_else(|| WebHostError::new("no window object"))?;
    let document = window
        .document()
        .ok_or_else(|| WebHostError::new("no document object"))?;

    let canvas_target: &EventTarget = canvas.unchecked_ref();
    let window_target: &EventTarget = window.unchecked_ref();

    if let Err(err) = install_pointers(canvas, canvas_target, &q, &wake, &mut closures) {
        forget_all(closures);
        return Err(err);
    }
    if let Err(err) = install_wheel(canvas, canvas_target, &q, &wake, &mut closures) {
        forget_all(closures);
        return Err(err);
    }
    let composing = Rc::new(Cell::new(false));
    if let Err(err) = install_keys(window_target, &q, &wake, &composing, reserved_shortcuts, &mut closures) {
        forget_all(closures);
        return Err(err);
    }
    if let Err(err) = install_composition(window_target, &q, &wake, &composing, &mut closures) {
        forget_all(closures);
        return Err(err);
    }
    // Modern browsers send pointerdown *and* touchstart for a single contact.
    // The kernel already synthesizes the primary press for a TouchInput. Use
    // exactly one stream, including on devices with a trackpad and a touchscreen.
    let has_pointer_events = js_sys::Reflect::has(window.as_ref(), &"PointerEvent".into())
        .unwrap_or(false);
    if !has_pointer_events {
        if let Err(err) = install_touch(canvas, canvas_target, &q, &wake, &mut closures) {
            forget_all(closures);
            return Err(err);
        }
    }
    if let Err(err) = install_focus(window_target, &q, &wake, &mut closures) {
        forget_all(closures);
        return Err(err);
    }
    let last = Rc::new(Cell::new(None));
    let resize = match install_resize(canvas, window_target, &q, &wake, &mut closures, &last) {
        Ok(obs) => obs,
        Err(err) => {
            forget_all(closures);
            return Err(err);
        }
    };
    // Soft-keyboard and safe-area insets (phones): never fatal, older browsers lack them.
    install_insets(&window, &document, &q, &wake, &mut closures);
    let media = match install_theme(&window, &q, &wake, &mut closures) {
        Ok(list) => list,
        Err(err) => {
            forget_all(closures);
            return Err(err);
        }
    };
    if let Err(err) = install_visibility(&document, &q, &wake, &mut closures) {
        forget_all(closures);
        return Err(err);
    }
    if let Err(err) = install_before_unload(window_target, &q, &wake, &mut closures) {
        forget_all(closures);
        return Err(err);
    }
    if let Err(err) = install_clipboard(&document, &q, &wake, &mut closures) {
        forget_all(closures);
        return Err(err);
    }
    if let Err(err) = install_drop(canvas_target, &q, &wake, &mut closures) {
        forget_all(closures);
        return Err(err);
    }

    Ok(Listeners {
        _closures: closures,
        _resize: resize,
        _media: media,
        scale: Some(ScaleWatch::new(window, wake, last)),
    })
}

fn forget_all(closures: Vec<Closure<dyn FnMut(Event)>>) {
    for c in closures {
        c.forget();
    }
}

fn host_err(context: &str, err: JsValue) -> WebHostError {
    WebHostError::new(format!("{context}: {err:?}"))
}

fn listen(
    target: &EventTarget,
    ty: &str,
    closure: &Closure<dyn FnMut(Event)>,
    passive: bool,
) -> Result<(), WebHostError> {
    if passive {
        target
            .add_event_listener_with_callback(ty, closure.as_ref().unchecked_ref())
            .map_err(|e| host_err(ty, e))
    } else {
        let opts = web_sys::AddEventListenerOptions::new();
        opts.set_passive(false);
        target
            .add_event_listener_with_callback_and_add_event_listener_options(
                ty,
                closure.as_ref().unchecked_ref(),
                &opts,
            )
            .map_err(|e| host_err(ty, e))
    }
}

fn event_mods(ev: &MouseEvent) -> uzor::input::ModifierKeys {
    mods(ev.shift_key(), ev.ctrl_key(), ev.alt_key(), ev.meta_key())
}

fn install_pointers(
    canvas: &HtmlCanvasElement,
    target: &EventTarget,
    q: &Queue,
    wake: &RafWake,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) -> Result<(), WebHostError> {
    for kind in [
        "pointerdown",
        "pointermove",
        "pointerup",
        "pointercancel",
        "pointerenter",
        "pointerleave",
    ] {
        let q = q.clone();
        let wake = wake.clone();
        let canvas = canvas.clone();
        let kind_owned = kind.to_string();
        let closure = Closure::wrap(Box::new(move |raw: Event| {
            if kind_owned == "pointerdown" {
                if let Ok(pid) = js_sys::Reflect::get(raw.as_ref(), &JsValue::from_str("pointerId"))
                {
                    if let Some(id) = pid.as_f64() {
                        let el: &Element = canvas.unchecked_ref();
                        let _ = el.set_pointer_capture(id as i32);
                    }
                }
            }
            let Ok(ev) = raw.dyn_into::<MouseEvent>() else {
                return;
            };
            let finger = js_sys::Reflect::get(ev.as_ref(), &JsValue::from_str("pointerType"))
                .is_ok_and(|v| v == "touch");
            let input = if finger {
                let kind = match kind_owned.as_str() {
                    "pointerdown" => "touchstart",
                    "pointermove" => "touchmove",
                    "pointerup" => "touchend",
                    "pointercancel" => "touchcancel",
                    _ => return,
                };
                let Some(id) = js_sys::Reflect::get(ev.as_ref(), &JsValue::from_str("pointerId"))
                    .ok().and_then(|v| v.as_f64()) else { return };
                let bounds = canvas.get_bounding_client_rect();
                let pos = canvas_local(ev.client_x() as f64, ev.client_y() as f64,
                    bounds.left(), bounds.top());
                touch_from_local(kind, id as i64 as u64, pos.x, pos.y)
            } else if q.raw_delta.get() && kind_owned == "pointermove" {
                Some(raw_delta(ev.movement_x() as f64, ev.movement_y() as f64))
            } else {
                pointer_from_dom(
                    &kind_owned,
                    ev.offset_x() as f64,
                    ev.offset_y() as f64,
                    ev.button(),
                    event_mods(&ev),
                )
            };
            if let Some(input) = input {
                if finger {
                    q.push_touch(input, ev.time_stamp(), now_seconds());
                } else {
                    q.push_raw(input);
                }
                wake.request();
            }
        }) as Box<dyn FnMut(Event)>);
        listen(target, &kind, &closure, false)?;
        out.push(closure);
    }

    let closure = Closure::wrap(Box::new(move |raw: Event| {
        raw.prevent_default();
    }) as Box<dyn FnMut(Event)>);
    listen(target, "contextmenu", &closure, false)?;
    out.push(closure);
    Ok(())
}

fn install_wheel(
    canvas: &HtmlCanvasElement,
    target: &EventTarget,
    q: &Queue,
    wake: &RafWake,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) -> Result<(), WebHostError> {
    let q = q.clone();
    let wake = wake.clone();
    let canvas = canvas.clone();
    let closure = Closure::wrap(Box::new(move |raw: Event| {
        raw.prevent_default();
        let Ok(ev) = raw.dyn_into::<WheelEvent>() else {
            return;
        };
        let (dx, dy) = normalize_wheel_delta_to_css_px(&ev, &canvas);
        q.push_raw(wheel_from_css_px(
            ev.offset_x() as f64,
            ev.offset_y() as f64,
            dx,
            dy,
            event_mods(&ev),
        ));
        wake.request();
    }) as Box<dyn FnMut(Event)>);
    listen(target, "wheel", &closure, false)?;
    out.push(closure);
    Ok(())
}

fn reserved(shortcuts: &[KeyboardShortcut], key: KeyCode, mods: ModifierKeys) -> bool {
    // On wasm KeyboardShortcut::command produces Ctrl regardless of the browser OS.
    shortcuts.iter().any(|shortcut| {
        shortcut.matches(&mods, &key) || (mods.meta && !mods.ctrl
            && shortcut.matches(&ModifierKeys { ctrl: true, meta: false, ..mods }, &key))
    })
}

fn install_keys(
    target: &EventTarget,
    q: &Queue,
    wake: &RafWake,
    composing: &Rc<Cell<bool>>,
    reserved_shortcuts: Vec<KeyboardShortcut>,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) -> Result<(), WebHostError> {
    let reserved_shortcuts: Rc<[KeyboardShortcut]> = reserved_shortcuts.into();
    for kind in ["keydown", "keyup"] {
        let q = q.clone();
        let wake = wake.clone();
        let composing = Rc::clone(composing);
        let shortcuts = Rc::clone(&reserved_shortcuts);
        let kind_owned = kind.to_string();
        let closure = Closure::wrap(Box::new(move |raw: Event| {
            let Ok(ev) = raw.dyn_into::<KeyboardEvent>() else {
                return;
            };
            // Keys an input method consumes (the Enter that commits a
            // composition, `Process`, keyCode 229) are not app keys.
            if ev.is_composing() || ev.key_code() == 229 {
                return;
            }
            if kind_owned == "keydown" && (ev.ctrl_key() || ev.meta_key()) {
                match ev.code().as_str() {
                    "KeyA" | "KeyS" | "KeyF" | "KeyZ" | "KeyY" => ev.prevent_default(),
                    _ => {}
                }
            }
            if kind_owned == "keydown" && ev.code() == "Tab" {
                ev.prevent_default();
            }
            let allow_text = !composing.get();
            if let Some(input) = key_from_dom(
                &kind_owned,
                &ev.code(),
                &ev.key(),
                ev.repeat(),
                mods(ev.shift_key(), ev.ctrl_key(), ev.alt_key(), ev.meta_key()),
                allow_text,
            ) {
                // A hardware keystroke has already supplied the edit. Avoid a
                // second insertion through beforeinput on our hidden textarea.
                let handled_edit = kind_owned == "keydown" && ime_proxy(ev.unchecked_ref())
                    && matches!(&input, InputEvent::Key(k) if k.text.is_some()
                        || matches!(k.code, KeyCode::Enter | KeyCode::Backspace | KeyCode::Delete));
                if handled_edit || (kind_owned == "keydown" && matches!(&input, InputEvent::Key(k) if reserved(&shortcuts, k.code, k.mods))) {
                    ev.prevent_default();
                }
                q.push_raw(input);
                wake.request();
            }
        }) as Box<dyn FnMut(Event)>);
        listen(target, kind, &closure, false)?;
        out.push(closure);
    }
    Ok(())
}

fn ime_proxy(ev: &Event) -> bool {
    ev.target().and_then(|t| t.dyn_into::<Element>().ok())
        .is_some_and(|el| el.id() == super::ime::ID)
}

fn install_composition(
    target: &EventTarget,
    q: &Queue,
    wake: &RafWake,
    composing: &Rc<Cell<bool>>,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) -> Result<(), WebHostError> {
    // Virtual keyboards and speech input can send beforeinput with no usable
    // keydown. Restrict it to our proxy. Do not steal input from HTML controls.
    {
        let q = q.clone();
        let wake = wake.clone();
        let composing = Rc::clone(composing);
        let closure = Closure::wrap(Box::new(move |ev: Event| {
            if !ime_proxy(&ev) || composing.get() { return; }
            let field = |key: &str| js_sys::Reflect::get(ev.as_ref(), &key.into()).ok();
            if field("isComposing").and_then(|v| v.as_bool()).unwrap_or(false) { return; }
            let kind = field("inputType").and_then(|v| v.as_string()).unwrap_or_default();
            let key = |code: &str| key_from_dom("keydown", code, code, false, ModifierKeys::default(), false);
            let input = match kind.as_str() {
                "insertText" | "insertReplacementText" => field("data")
                    .and_then(|v| v.as_string()).filter(|s| !s.is_empty())
                    .map(|s| InputEvent::Ime(crate::types::bus::ImeInput::Commit(s))),
                "deleteContentBackward" => key("Backspace"),
                "deleteContentForward" => key("Delete"),
                "insertLineBreak" | "insertParagraph" => key("Enter"),
                _ => None,
            };
            if let Some(input) = input {
                ev.prevent_default();
                q.push_raw(input);
                wake.request();
            }
        }) as Box<dyn FnMut(Event)>);
        listen(target, "beforeinput", &closure, false)?;
        out.push(closure);
    }
    for kind in ["compositionstart", "compositionupdate", "compositionend"] {
        let q = q.clone();
        let wake = wake.clone();
        let composing = Rc::clone(composing);
        let kind_owned = kind.to_string();
        let closure = Closure::wrap(Box::new(move |raw: Event| {
            let data = raw
                .dyn_ref::<web_sys::CompositionEvent>()
                .map(|ev| ev.data().unwrap_or_default())
                .unwrap_or_default();
            match kind_owned.as_str() {
                "compositionstart" => composing.set(true),
                "compositionend" => composing.set(false),
                _ => {}
            }
            if let Some(input) = composition_from_dom(&kind_owned, &data) {
                q.push_raw(input);
                wake.request();
            }
        }) as Box<dyn FnMut(Event)>);
        listen(target, kind, &closure, true)?;
        out.push(closure);
    }
    Ok(())
}

fn install_touch(
    canvas: &HtmlCanvasElement,
    target: &EventTarget,
    q: &Queue,
    wake: &RafWake,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) -> Result<(), WebHostError> {
    for kind in ["touchstart", "touchmove", "touchend", "touchcancel"] {
        let q = q.clone();
        let wake = wake.clone();
        let canvas = canvas.clone();
        let kind_owned = kind.to_string();
        let closure = Closure::wrap(Box::new(move |raw: Event| {
            raw.prevent_default();
            let Ok(ev) = raw.dyn_into::<web_sys::TouchEvent>() else {
                return;
            };
            let rect = canvas.get_bounding_client_rect();
            let touches = ev.changed_touches();
            let stamp = ev.time_stamp();
            let received = now_seconds();
            let mut any = false;
            for i in 0..touches.length() {
                let Some(t) = touches.item(i) else { continue };
                let pos = canvas_local(
                    t.client_x() as f64,
                    t.client_y() as f64,
                    rect.left(),
                    rect.top(),
                );
                if let Some(input) =
                    touch_from_local(&kind_owned, t.identifier() as u64, pos.x, pos.y)
                {
                    q.push_touch(input, stamp, received);
                    any = true;
                }
            }
            if any {
                wake.request();
            }
        }) as Box<dyn FnMut(Event)>);
        listen(target, kind, &closure, false)?;
        out.push(closure);
    }
    Ok(())
}

fn install_focus(
    target: &EventTarget,
    q: &Queue,
    wake: &RafWake,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) -> Result<(), WebHostError> {
    let last = Rc::new(Cell::new(None));
    for (kind, focused) in [("focus", true), ("blur", false)] {
        let q = q.clone();
        let wake = wake.clone();
        let last = Rc::clone(&last);
        let closure = Closure::wrap(Box::new(move |_raw: Event| {
            if last.get() == Some(focused) {
                return;
            }
            last.set(Some(focused));
            q.push_raw(InputEvent::Window(WindowInput::Focused(focused)));
            wake.request();
        }) as Box<dyn FnMut(Event)>);
        listen(target, kind, &closure, true)?;
        out.push(closure);
    }
    Ok(())
}

type LastSize = Rc<Cell<Option<(u32, u32, u64)>>>;

fn install_resize(
    canvas: &HtmlCanvasElement,
    window_target: &EventTarget,
    q: &Queue,
    wake: &RafWake,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
    last: &LastSize,
) -> Result<Option<web_sys::ResizeObserver>, WebHostError> {

    let q1 = q.clone();
    let wake1 = wake.clone();
    let canvas1 = canvas.clone();
    let last1 = Rc::clone(last);
    let on_window = Closure::wrap(Box::new(move |_raw: Event| {
        if enqueue_resize(&canvas1, &last1, &q1, device_pixel_ratio()) {
            wake1.request();
        }
    }) as Box<dyn FnMut(Event)>);
    listen(window_target, "resize", &on_window, true)?;
    out.push(on_window);

    let q2 = q.clone();
    let wake2 = wake.clone();
    let canvas2 = canvas.clone();
    let last2 = Rc::clone(last);
    let cb = Closure::wrap(Box::new(
        move |_entries: js_sys::Array, _obs: web_sys::ResizeObserver| {
            if enqueue_resize(&canvas2, &last2, &q2, device_pixel_ratio()) {
                wake2.request();
            }
        },
    )
        as Box<dyn FnMut(js_sys::Array, web_sys::ResizeObserver)>);
    let observer = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref())
        .map_err(|e| host_err("ResizeObserver", e))?;
    let el: &Element = canvas.unchecked_ref();
    observer.observe(el);
    // The observer callback is not an `FnMut(Event)`. Leak it for the page:
    // the observer holds it, and `Listeners` holds the observer.
    cb.forget();
    Ok(Some(observer))
}

/// Phone browsers: the soft keyboard covers the bottom of the layout viewport
/// (iOS Safari keeps the layout viewport and shrinks `visualViewport`), and
/// `env(safe-area-inset-*)` (with `viewport-fit=cover`) is the notch / home
/// indicator. Both go out as `WindowInput::Insets` on `visualViewport` resize and
/// scroll and on window resize, read from a hidden probe whose padding is the
/// page's safe area.
fn install_insets(
    window: &web_sys::Window,
    document: &Document,
    q: &Queue,
    wake: &RafWake,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) {
    let probe = document.create_element("div").ok();
    if let (Some(p), Some(body)) = (&probe, document.body()) {
        let _ = p.set_attribute(
            "style",
            "position:fixed;left:0;top:0;width:0;height:0;visibility:hidden;pointer-events:none;\
             padding:env(safe-area-inset-top,0px) env(safe-area-inset-right,0px) env(safe-area-inset-bottom,0px) env(safe-area-inset-left,0px)",
        );
        let _ = body.append_child(p);
    }
    let last: Rc<Cell<Option<[u64; 5]>>> = Rc::new(Cell::new(None));
    let vv = js_sys::Reflect::get(window.as_ref(), &JsValue::from_str("visualViewport"))
        .ok()
        .filter(|v| v.is_object());
    let num = |o: &JsValue, k: &str| {
        js_sys::Reflect::get(o, &JsValue::from_str(k))
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
    };
    let push = {
        let (q, wake, last, vv, probe, win) = (q.clone(), wake.clone(), Rc::clone(&last), vv.clone(), probe.clone(), window.clone());
        move || {
            // Before the canvas is bound the queue holds it and stamps it on bind.
            let inner = win.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
            let keyboard = match &vv {
                Some(v) => (inner - num(v, "height") - num(v, "offsetTop")).max(0.0),
                None => 0.0,
            };
            // Under ~80px it is a toolbar collapsing, not a keyboard.
            let keyboard = if keyboard < 80.0 { 0.0 } else { keyboard.round() };
            let px = |s: Option<String>| s.and_then(|v| v.trim_end_matches("px").trim().parse::<f64>().ok()).unwrap_or(0.0);
            let safe = match probe.as_ref().and_then(|p| win.get_computed_style(p).ok().flatten()) {
                Some(cs) => crate::types::window::Insets::new(
                    px(cs.get_property_value("padding-top").ok()),
                    px(cs.get_property_value("padding-right").ok()),
                    px(cs.get_property_value("padding-bottom").ok()),
                    px(cs.get_property_value("padding-left").ok()),
                ),
                None => crate::types::window::Insets::ZERO,
            };
            let key = [safe.top.to_bits(), safe.right.to_bits(), safe.bottom.to_bits(), safe.left.to_bits(), keyboard.to_bits()];
            if last.get() == Some(key) {
                return;
            }
            last.set(Some(key));
            q.push_raw(InputEvent::Window(WindowInput::Insets { safe, keyboard }));
            wake.request();
        }
    };
    let push = Rc::new(push);
    let mut targets: Vec<(EventTarget, &str)> = vec![(window.clone().unchecked_into(), "resize")];
    if let Some(v) = &vv {
        let t: EventTarget = v.clone().unchecked_into();
        targets.push((t.clone(), "resize"));
        targets.push((t, "scroll"));
    }
    for (t, ty) in targets {
        let p = Rc::clone(&push);
        let c = Closure::wrap(Box::new(move |_raw: Event| p()) as Box<dyn FnMut(Event)>);
        if listen(&t, ty, &c, true).is_ok() {
            out.push(c);
        } else {
            c.forget();
        }
    }
    // The first reading (held by the queue until the canvas is bound).
    let p = Rc::clone(&push);
    let first = Closure::once_into_js(move || p());
    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(first.unchecked_ref(), 0);
}

fn enqueue_resize(canvas: &HtmlCanvasElement, last: &LastSize, q: &Queue, dpr: f64) -> bool {
    if q.window().is_none() {
        return false;
    }
    let (size, dpr) = physical_size(canvas.client_width(), canvas.client_height(), dpr);
    let key = (size.width, size.height, dpr.to_bits());
    if last.get() == Some(key) {
        return false;
    }
    last.set(Some(key));
    q.push_raw(InputEvent::Window(WindowInput::Resized { size, dpr }));
    true
}

pub(super) fn device_pixel_ratio() -> f64 {
    web_sys::window()
        .map(|w| w.device_pixel_ratio())
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(1.0)
}

/// An exact resolution query only reports transitions into or out of
/// that resolution. Replace it on every scale change. Some browser hosts
/// change devicePixelRatio silently, even with a ResizeObserver installed.
pub(super) struct ScaleWatch {
    window: web_sys::Window,
    current: Rc<Cell<f64>>,
    last: LastSize,
    query: Option<web_sys::MediaQueryList>,
    notify: Closure<dyn FnMut()>,
    timer: Option<i32>,
}

impl ScaleWatch {
    fn new(window: web_sys::Window, wake: RafWake, last: LastSize) -> Self {
        let current = Rc::new(Cell::new(device_pixel_ratio()));
        let seen = current.clone();
        let notify = Closure::wrap(Box::new(move || {
            // Idle fallback reads only the scale. Never touch layout, queue
            // an event or request a frame while the scale is unchanged.
            if device_pixel_ratio() != seen.get() {
                wake.request();
            }
        }) as Box<dyn FnMut()>);
        let timer = window.set_interval_with_callback_and_timeout_and_arguments_0(
            notify.as_ref().unchecked_ref(), 250,
        ).ok();
        let mut watch = Self { window, current, last, query: None, notify, timer };
        watch.arm();
        watch
    }

    fn detach(&mut self) {
        if let Some(query) = self.query.take() {
            let _ = query.remove_event_listener_with_callback("change", self.notify.as_ref().unchecked_ref());
        }
    }

    fn arm(&mut self) {
        self.detach();
        let query = format!("(resolution: {}dppx)", self.current.get());
        if let Some(media) = match_media(&self.window, &query) {
            if media.add_event_listener_with_callback("change", self.notify.as_ref().unchecked_ref()).is_ok() {
                self.query = Some(media);
            }
        }
    }

    /// Check before input and DevControl, even when another event woke us
    /// before the media callback. Share the size key with both resize sources.
    pub(super) fn sync(&mut self, canvas: &HtmlCanvasElement, q: &Queue, dpr: f64) {
        let changed = self.current.replace(dpr) != dpr;
        if changed {
            self.arm();
        }
        if changed || self.last.get().is_some_and(|(_, _, bits)| bits != dpr.to_bits()) {
            enqueue_resize(canvas, &self.last, q, dpr);
        }
    }
}

impl Drop for ScaleWatch {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            self.window.clear_interval_with_handle(timer);
        }
        self.detach();
    }
}

fn install_theme(
    window: &web_sys::Window,
    q: &Queue,
    wake: &RafWake,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) -> Result<Vec<web_sys::MediaQueryList>, WebHostError> {
    let mut held = Vec::new();
    if let Some(mql) = match_media(window, "(prefers-color-scheme: dark)") {
        let q = q.clone();
        let wake = wake.clone();
        let closure = Closure::wrap(Box::new(move |_raw: Event| {
            let dark = web_sys::window()
                .and_then(|w| match_media(&w, "(prefers-color-scheme: dark)"))
                .map(|m| m.matches())
                .unwrap_or(false);
            q.push_raw(InputEvent::Window(WindowInput::ThemeChanged { dark }));
            wake.request();
        }) as Box<dyn FnMut(Event)>);
        listen(mql.unchecked_ref(), "change", &closure, true)?;
        out.push(closure);
        held.push(mql);
    }
    const REDUCE: &str = "(prefers-reduced-motion: reduce)";
    if let Some(mql) = match_media(window, REDUCE) {
        q.push_raw(InputEvent::Window(WindowInput::ReducedMotion { reduced: mql.matches() }));
        let q = q.clone();
        let wake = wake.clone();
        let closure = Closure::wrap(Box::new(move |_raw: Event| {
            let reduced = web_sys::window()
                .and_then(|w| match_media(&w, REDUCE))
                .is_some_and(|m| m.matches());
            q.push_raw(InputEvent::Window(WindowInput::ReducedMotion { reduced }));
            wake.request();
        }) as Box<dyn FnMut(Event)>);
        listen(mql.unchecked_ref(), "change", &closure, true)?;
        out.push(closure);
        held.push(mql);
    }
    Ok(held)
}

fn match_media(window: &web_sys::Window, query: &str) -> Option<web_sys::MediaQueryList> {
    window.match_media(query).ok().flatten()
}

fn install_visibility(
    document: &Document,
    q: &Queue,
    wake: &RafWake,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) -> Result<(), WebHostError> {
    let q = q.clone();
    let wake = wake.clone();
    let closure = Closure::wrap(Box::new(move |_raw: Event| {
        let hidden = web_sys::window()
            .and_then(|w| w.document())
            .map(|d| d.visibility_state() == web_sys::VisibilityState::Hidden)
            .unwrap_or(false);
        q.push_raw(InputEvent::Window(WindowInput::Occluded(hidden)));
        wake.request();
    }) as Box<dyn FnMut(Event)>);
    listen(document.unchecked_ref(), "visibilitychange", &closure, true)?;
    out.push(closure);
    Ok(())
}

fn install_before_unload(
    target: &EventTarget,
    q: &Queue,
    wake: &RafWake,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) -> Result<(), WebHostError> {
    let q = q.clone();
    let wake = wake.clone();
    let closure = Closure::wrap(Box::new(move |_raw: Event| {
        q.push_raw(InputEvent::Window(WindowInput::CloseRequested));
        wake.request();
    }) as Box<dyn FnMut(Event)>);
    listen(target, "beforeunload", &closure, true)?;
    out.push(closure);
    Ok(())
}

fn install_clipboard(
    document: &Document,
    q: &Queue,
    wake: &RafWake,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) -> Result<(), WebHostError> {
    let target: &EventTarget = document.unchecked_ref();

    let q1 = q.clone();
    let wake1 = wake.clone();
    let paste = Closure::wrap(Box::new(move |raw: Event| {
        let Ok(ev) = raw.dyn_into::<web_sys::ClipboardEvent>() else {
            return;
        };
        let Some(text) = ev.clipboard_data().and_then(|dt| dt.get_data("text").ok()) else {
            return;
        };
        if text.is_empty() {
            return;
        }
        // Taken: the canvas has no native editable to receive it.
        ev.prevent_default();
        let pending = q1.pending_reads.borrow_mut().pop_front();
        q1.push_raw(super::executor::paste_input(pending, text));
        wake1.request();
    }) as Box<dyn FnMut(Event)>);
    listen(target, "paste", &paste, false)?;
    out.push(paste);

    let q2 = q.clone();
    let copy = Closure::wrap(Box::new(move |raw: Event| {
        let Ok(ev) = raw.dyn_into::<web_sys::ClipboardEvent>() else {
            return;
        };
        let Some(text) = super::executor::copy_event_text(q2.copy_buf.borrow().as_deref()).map(str::to_owned) else {
            return;
        };
        if let Some(dt) = ev.clipboard_data() {
            if dt.set_data("text/plain", &text).is_ok() {
                ev.prevent_default();
            }
        }
    }) as Box<dyn FnMut(Event)>);
    listen(target, "copy", &copy, false)?;
    out.push(copy);

    let q3 = q.clone();
    let cut = Closure::wrap(Box::new(move |raw: Event| {
        let Ok(ev) = raw.dyn_into::<web_sys::ClipboardEvent>() else {
            return;
        };
        let Some(text) = super::executor::copy_event_text(q3.copy_buf.borrow().as_deref()).map(str::to_owned) else {
            return;
        };
        if let Some(dt) = ev.clipboard_data() {
            if dt.set_data("text/plain", &text).is_ok() {
                ev.prevent_default();
            }
        }
    }) as Box<dyn FnMut(Event)>);
    listen(target, "cut", &cut, false)?;
    out.push(cut);
    Ok(())
}

fn install_drop(
    target: &EventTarget,
    q: &Queue,
    wake: &RafWake,
    out: &mut Vec<Closure<dyn FnMut(Event)>>,
) -> Result<(), WebHostError> {
    let hovering = Rc::new(Cell::new(false));

    let q_over = q.clone();
    let wake_over = wake.clone();
    let hovering_over = Rc::clone(&hovering);
    let dragover = Closure::wrap(Box::new(move |raw: Event| {
        raw.prevent_default();
        let Ok(ev) = raw.dyn_into::<DragEvent>() else {
            return;
        };
        if hovering_over.replace(true) {
            return;
        }
        let name = drag_name(&ev).unwrap_or_default();
        q_over.push_raw(InputEvent::Drop(DropInput::Hovered(DroppedFile {
            name,
            path: None,
            bytes: None,
        })));
        wake_over.request();
    }) as Box<dyn FnMut(Event)>);
    listen(target, "dragover", &dragover, false)?;
    out.push(dragover);

    let q_leave = q.clone();
    let wake_leave = wake.clone();
    let hovering_leave = Rc::clone(&hovering);
    let dragleave = Closure::wrap(Box::new(move |_raw: Event| {
        if !hovering_leave.replace(false) {
            return;
        }
        q_leave.push_raw(InputEvent::Drop(DropInput::Cancelled));
        wake_leave.request();
    }) as Box<dyn FnMut(Event)>);
    listen(target, "dragleave", &dragleave, true)?;
    out.push(dragleave);

    let q_drop = q.clone();
    let wake_drop = wake.clone();
    let hovering_drop = Rc::clone(&hovering);
    let drop = Closure::wrap(Box::new(move |raw: Event| {
        raw.prevent_default();
        hovering_drop.set(false);
        let Ok(ev) = raw.dyn_into::<DragEvent>() else {
            return;
        };
        let Some(files) = ev.data_transfer().and_then(|dt| dt.files()) else {
            q_drop.push_raw(InputEvent::Drop(DropInput::Cancelled));
            wake_drop.request();
            return;
        };
        if files.length() == 0 {
            q_drop.push_raw(InputEvent::Drop(DropInput::Cancelled));
            wake_drop.request();
            return;
        }
        for i in 0..files.length() {
            if let Some(file) = files.item(i) {
                read_dropped_file(&q_drop, &wake_drop, file);
            }
        }
    }) as Box<dyn FnMut(Event)>);
    listen(target, "drop", &drop, false)?;
    out.push(drop);
    Ok(())
}

fn drag_name(ev: &DragEvent) -> Option<String> {
    let files = ev.data_transfer()?.files()?;
    let file = files.item(0)?;
    Some(file.name())
}

fn read_dropped_file(q: &Queue, wake: &RafWake, file: web_sys::File) {
    let name = file.name();
    let reader = match web_sys::FileReader::new() {
        Ok(reader) => reader,
        Err(_) => {
            q.push_raw(dropped(name, None));
            wake.request();
            return;
        }
    };
    let q2 = q.clone();
    let wake2 = wake.clone();
    let name2 = name.clone();
    let reader_for_cb = reader.clone();
    let closure = Closure::once(move |_ev: JsValue| {
        let bytes = reader_for_cb.result().ok().and_then(|value| {
            let buf = value.dyn_into::<js_sys::ArrayBuffer>().ok()?;
            let arr = js_sys::Uint8Array::new(&buf);
            let mut bytes = vec![0u8; arr.length() as usize];
            arr.copy_to(&mut bytes[..]);
            Some(Arc::<[u8]>::from(bytes))
        });
        q2.push_raw(dropped(name2, bytes));
        wake2.request();
    });
    let function: &js_sys::Function = closure.as_ref().unchecked_ref();
    let _ = reader.set_onload(Some(function));
    let blob: &web_sys::Blob = file.unchecked_ref();
    if reader.read_as_array_buffer(blob).is_err() {
        q.push_raw(dropped(name, None));
        wake.request();
    }
    closure.forget();
}

fn dropped(name: String, bytes: Option<Arc<[u8]>>) -> InputEvent {
    InputEvent::Drop(DropInput::Dropped(DroppedFile {
        name,
        path: None,
        bytes,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_shortcuts_match_commands_without_taking_plain_typing_or_extra_modifiers() {
        let ctrl = ModifierKeys { ctrl: true, ..Default::default() };
        let cmd = ModifierKeys { meta: true, ..Default::default() };
        let shortcuts = [KeyboardShortcut::new(ctrl, KeyCode::R), KeyboardShortcut::key(KeyCode::F5)];
        assert!(reserved(&shortcuts, KeyCode::R, ctrl));
        assert!(reserved(&shortcuts, KeyCode::R, cmd));
        assert!(reserved(&shortcuts, KeyCode::F5, ModifierKeys::default()));
        assert!(!reserved(&shortcuts, KeyCode::R, ModifierKeys::default()));
        assert!(!reserved(&shortcuts, KeyCode::R, ModifierKeys { shift: true, ..ctrl }));
        assert!(!reserved(&shortcuts, KeyCode::F5, ctrl));
        assert!(!reserved(&[], KeyCode::F5, ModifierKeys::default()));
    }
}
