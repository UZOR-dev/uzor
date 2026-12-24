//! The one RAF driver (design §2.4).
//!
//! DOM listeners enqueue; this loop is the only caller of [`Runtime::tick`]
//! and [`Runtime::paint`]. An idle page does not keep a frame requested.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlCanvasElement, HtmlElement};

use super::executor::{self, WebFollowUp, WebSurface};
use super::listeners::{self, device_pixel_ratio, Queue, RafWake};
use super::paint::{paint_frame, WebPainter};
use super::translate::physical_size;
use super::WEB_CAPS;
use crate::runtime::{Runtime, RuntimeConfig};
use crate::types::bus::{ClipboardResult, HostEvent, InputEnvelope, InputEvent, WindowInput};
use crate::types::error::FrameworkError;
use crate::types::frame::Wake;
use crate::types::ids::{Seconds, Ticket, WindowId};
use crate::types::window::{CursorMode, FullscreenMode, WindowCommand, WindowSpec};
use crate::{App, Handle, Spec, Waker};
use uzor::input::KeyboardShortcut;
use uzor::CursorIcon;

/// `Send` wrapper around the single-threaded RAF arm.
///
/// `wasm32-unknown-unknown` has no threads. The waker type is `Send` because
/// [`Handle`] is; the closure only schedules `requestAnimationFrame` on the
/// browser thread. Same precedent as `uzor_window_web::SendSyncCanvas`.
struct Arm(Rc<dyn Fn()>);

unsafe impl Send for Arm {}
unsafe impl Sync for Arm {}

/// Page-lifetime driver. Held alive by the waker cycle (the handle's waker
/// points back at this driver) plus the RAF closure.
struct RafDriver<S: Spec, A: App<Spec = S>> {
    runtime: Runtime<S, A>,
    _handle: Handle<S>,
    queue: Queue,
    canvas: HtmlCanvasElement,
    painter: WebPainter,
    document: Document,
    wake: Option<RafWake>,
    raf_cb: Option<Closure<dyn FnMut(f64)>>,
    timeout_cb: Option<Closure<dyn FnMut()>>,
    raf: Option<i32>,
    timeout: Option<(Seconds, i32)>,
    timers: Timers,
    stopped: bool,
    needs_tick: bool,
    in_frame: Arc<AtomicBool>,
    kicked: Arc<AtomicBool>,
    cursor_css: String,
    cursor_hidden: bool,
    ime: Option<super::ime::Ime>,
    #[cfg(feature = "a11y-dom")]
    aria: Option<super::aria::Aria>,
    /// The `?dev=1` bridge (feature `dev-control`).
    #[cfg(feature = "dev-control")]
    dev: Option<super::dev_bridge::Bridge>,
    listeners: Option<listeners::Listeners>,
}

/// Options for [`run_web_with`].
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct WebOptions {
    /// Additional key combinations claimed by this app instead of browser defaults.
    pub reserved_shortcuts: Vec<KeyboardShortcut>,
    /// Rasterize this host with URX CPU. See [`Self::urx_cpu()`].
    #[cfg(feature = "web-urx")]
    pub urx_cpu: bool,
    /// The dev-control bridge, installed when the page URL has `?dev=1`
    /// (feature `dev-control`; see [`WebDevControl`](super::WebDevControl)).
    #[cfg(feature = "dev-control")]
    pub dev_control: Option<super::dev_bridge::WebDevControl>,
}

impl WebOptions {
    /// Prevent browser actions such as reload for these exact key combinations.
    /// The app still receives the normal key events. A command shortcut accepts
    /// both Ctrl and Cmd. Leave the clipboard shortcuts free for DOM paste/copy.
    pub fn reserve_shortcuts(mut self, shortcuts: impl IntoIterator<Item = KeyboardShortcut>) -> Self {
        self.reserved_shortcuts.extend(shortcuts);
        self
    }

    /// Select URX CPU for this canvas only (feature `web-urx`).
    /// The host applies DPR once and presents a physical RGBA bitmap.
    /// Input, shortcuts and the optional dev bridge remain on the same runtime.
    #[cfg(feature = "web-urx")]
    pub fn urx_cpu(mut self) -> Self {
        self.urx_cpu = true;
        self
    }

    /// Offer the dev-control bridge (installed only with `?dev=1`).
    #[cfg(feature = "dev-control")]
    pub fn dev_control(mut self, dev: super::dev_bridge::WebDevControl) -> Self {
        self.dev_control = Some(dev);
        self
    }
}

/// Monotonic page clock, seconds. Same origin as the RAF timestamp.
pub(super) fn now_seconds() -> Seconds {
    let ms = web_sys::window()
        .and_then(|w| w.performance())
        .map(|p| p.now())
        .unwrap_or(0.0);
    Seconds(if ms.is_finite() { ms / 1000.0 } else { 0.0 })
}

// A slow paint may span an entire short tap. A zero-delay callback can
// then run before the browser dispatches Up, even with no pending-input
// hint. Require a timely callback or a quiet interval between tasks.
// These intervals govern recovery only. The recognizer owns the deadline.
const HOLD_RECHECK: Seconds = Seconds(0.100);
const MAX_TIMER_LAG: Seconds = Seconds(0.050);
const MAX_PAINT_PAUSE: Seconds = Seconds(0.300);

#[derive(Clone, Copy)]
struct Hold {
    deadline: Seconds,
    check: Seconds,
    /// An independent browser turn that returned without painting.
    quiet_since: Option<Seconds>,
}

/// One browser timeout serves two clocks. An overdue app timer still
/// needs a tick even when the finger has not been confirmed stationary.
#[derive(Default)]
pub(super) struct Timers {
    cadence: Option<Seconds>,
    hold: Option<Hold>,
    resume_by: Option<Seconds>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TimeoutAction {
    /// Confirmed timer echo, consumed after queued touch edges.
    Deliver,
    /// Run app timers without advancing the stationary gesture.
    Tick,
    /// Return control to the browser without requesting another paint.
    Wait,
}

impl Timers {
    /// Update the next timeout after painting. Return whether the host
    /// should also schedule an animation frame.
    pub(super) fn schedule(&mut self, wake: Wake, deadline: Option<Seconds>, now: Seconds) -> bool {
        self.hold = deadline.map(|deadline| {
            let previous = self.hold.filter(|h| h.deadline == deadline);
            let check = match previous {
                Some(h) if now.since(h.check) <= MAX_TIMER_LAG => h.check,
                _ if deadline > now => deadline,
                _ => now.after(HOLD_RECHECK),
            };
            Hold { deadline, check, quiet_since: previous.and_then(|h| h.quiet_since) }
        });
        self.cadence = match wake {
            Wake::At(t) if t > now => Some(t),
            _ => None,
        };
        self.cadence.is_none() && !matches!(wake, Wake::Idle)
    }

    /// A follow-up paint can monopolize the event loop until the check is
    /// already stale, on every frame. Leave room for one browser task when
    /// a long paint ends near or beyond the deadline. The limit belongs to
    /// this paint and cannot be extended by a late or throttled callback.
    pub(super) fn after_paint(&mut self, start: Seconds, end: Seconds) {
        self.resume_by = None;
        if let Some(h) = &mut self.hold {
            h.quiet_since = None;
            if end.since(start) > MAX_TIMER_LAG && h.check <= end.after(HOLD_RECHECK) {
                self.resume_by = Some(end.after(MAX_PAINT_PAUSE));
            }
        }
    }

    /// Keep a lightweight RAF as a backstop if the browser throttles
    /// timeouts. Neither a RAF nor expiry of the pause delivers a hold.
    pub(super) fn defer_frame(&mut self, now: Seconds, input: bool, timer: Option<Seconds>) -> bool {
        if let Some(h) = &mut self.hold {
            if input {
                h.quiet_since = None;
            } else if self.resume_by.is_some_and(|limit| now < limit)
                && timer.is_none_or(|at| at > now) {
                h.quiet_since.get_or_insert(now);
                return true;
            }
        }
        self.resume_by = None;
        false
    }

    pub(super) fn next(&self) -> Option<Seconds> {
        match (self.cadence, self.hold) {
            (Some(t), Some(h)) if t < h.check => Some(t),
            (_, Some(h)) => Some(h.check),
            (app, None) => app,
        }
    }

    pub(super) fn fire(&mut self, now: Seconds, input_pending: impl FnOnce() -> bool) -> TimeoutAction {
        let app_due = self.cadence.is_some_and(|at| at <= now);
        if app_due {
            self.cadence = None;
            self.resume_by = None;
        }
        if let Some(h) = &mut self.hold {
            if now >= h.check {
                // A slow device can miss the punctuality window on every
                // callback. A separate browser turn followed by a full
                // quiet interval also lets the input queue make progress.
                let pending = input_pending();
                let quiet = h.quiet_since.is_some_and(|start| {
                    let elapsed = now.since(start);
                    (HOLD_RECHECK..=MAX_PAINT_PAUSE).contains(&elapsed)
                });
                if !pending && (now.since(h.check) <= MAX_TIMER_LAG || quiet) {
                    self.hold = None;
                    self.resume_by = None;
                    return TimeoutAction::Deliver;
                }
                h.quiet_since = (!pending).then_some(now);
                h.check = now.after(HOLD_RECHECK);
            }
            if app_due && now >= h.deadline {
                return TimeoutAction::Tick;
            }
        }
        if app_due { TimeoutAction::Deliver } else { TimeoutAction::Wait }
    }
}

/// Optional browser hint for input queued during a long paint. Browsers
/// without the hint still get task delivery and input-first batch routing.
fn input_pending() -> bool {
    let Some(window) = web_sys::window() else { return false };
    let Ok(scheduling) = js_sys::Reflect::get(&window.navigator(), &"scheduling".into()) else { return false };
    let Ok(method) = js_sys::Reflect::get(&scheduling, &"isInputPending".into()) else { return false };
    let Some(check) = method.dyn_ref::<js_sys::Function>() else { return false };
    let options = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&options, &"includeContinuous".into(), &true.into());
    check.call1(&scheduling, &options).ok().and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Run `app` against the canvas element `canvas_id`.
///
/// Returns after the first frame is scheduled. The driver stays alive for
/// the life of the page; this is not a blocking desktop loop.
pub fn run_web<S, A>(canvas_id: &str, app: A, cfg: RuntimeConfig) -> Result<(), FrameworkError>
where
    S: Spec,
    A: App<Spec = S>,
{
    run_web_with(canvas_id, app, cfg, WebOptions::default())
}

/// [`run_web`] with [`WebOptions`].
pub fn run_web_with<S, A>(canvas_id: &str, app: A, cfg: RuntimeConfig, opts: WebOptions) -> Result<(), FrameworkError>
where
    S: Spec,
    A: App<Spec = S>,
{
    let window =
        web_sys::window().ok_or_else(|| FrameworkError::Host("no window object".into()))?;
    let document = window
        .document()
        .ok_or_else(|| FrameworkError::Host("no document object".into()))?;
    let canvas = document
        .get_element_by_id(canvas_id)
        .ok_or_else(|| FrameworkError::Host(format!("element '{canvas_id}' not found")))?
        .dyn_into::<HtmlCanvasElement>()
        .map_err(|_| FrameworkError::Host(format!("element '{canvas_id}' is not a canvas")))?;

    let _ = canvas.set_attribute("tabindex", "0");
    let html: &HtmlElement = canvas.unchecked_ref();
    let _ = html.style().set_property("touch-action", "none");
    let _ = html.style().set_property("outline", "none");

    let kicked = Arc::new(AtomicBool::new(false));
    let in_frame = Arc::new(AtomicBool::new(false));
    let once: Arc<OnceLock<Arm>> = Arc::new(OnceLock::new());
    let waker = {
        let kicked = Arc::clone(&kicked);
        let in_frame = Arc::clone(&in_frame);
        let once = Arc::clone(&once);
        Waker::new(move || {
            kicked.store(true, Ordering::Release);
            if in_frame.load(Ordering::Acquire) {
                return;
            }
            if let Some(arm) = once.get() {
                (arm.0)();
            }
        })
    };

    let ime = super::ime::Ime::install(&document, &canvas);
    #[cfg(feature = "a11y-dom")]
    let aria = super::aria::Aria::install(&document, &canvas);
    let (mut runtime, handle) = Runtime::new(app, cfg, waker);
    runtime.use_hold_timer();
    let queue = Queue::new();
    let driver = Rc::new(RefCell::new(RafDriver {
        runtime,
        _handle: handle,
        queue: queue.clone(),
        canvas: canvas.clone(),
        painter: WebPainter::new(&opts),
        document,
        wake: None,
        raf_cb: None,
        timeout_cb: None,
        raf: None,
        timeout: None,
        timers: Timers::default(),
        stopped: false,
        needs_tick: false,
        in_frame: Arc::clone(&in_frame),
        kicked: Arc::clone(&kicked),
        cursor_css: "default".into(),
        cursor_hidden: false,
        ime,
        #[cfg(feature = "a11y-dom")]
        aria,
        #[cfg(feature = "dev-control")]
        dev: None,
        listeners: None,
    }));

    {
        let d = Rc::clone(&driver);
        let cb = Closure::wrap(Box::new(move |ts: f64| {
            if let Ok(mut guard) = d.try_borrow_mut() {
                guard.on_frame(ts);
            } else {
                log::warn!("raf callback re-entered; frame skipped");
            }
        }) as Box<dyn FnMut(f64)>);
        driver.borrow_mut().raf_cb = Some(cb);
    }
    {
        let d = Rc::clone(&driver);
        let cb = Closure::wrap(Box::new(move || {
            if let Ok(mut guard) = d.try_borrow_mut() {
                let now = now_seconds();
                guard.timeout = None;
                match guard.timers.fire(now, input_pending) {
                    TimeoutAction::Wait => guard.sync_timeout(),
                    TimeoutAction::Tick => guard.ensure_scheduled(),
                    TimeoutAction::Deliver => {
                        guard.queue.push_raw(InputEvent::Timer(crate::types::bus::TimerWake { now }));
                        guard.ensure_scheduled();
                    }
                }
            }
        }) as Box<dyn FnMut()>);
        driver.borrow_mut().timeout_cb = Some(cb);
    }

    let arm_driver = Rc::clone(&driver);
    let arm = Arm(Rc::new(move || {
        if let Ok(mut guard) = arm_driver.try_borrow_mut() {
            guard.ensure_scheduled();
        }
    }) as Rc<dyn Fn()>);
    let _ = once.set(arm);

    let wake = RafWake::new(Rc::new({
        let d = Rc::clone(&driver);
        move || {
            if let Ok(mut guard) = d.try_borrow_mut() {
                guard.kicked.store(true, Ordering::Release);
                if !guard.in_frame.load(Ordering::Acquire) {
                    guard.ensure_scheduled();
                }
            }
        }
    }) as Rc<dyn Fn()>);
    driver.borrow_mut().wake = Some(wake.clone());
    #[cfg(feature = "dev-control")]
    if let Some(dev) = opts.dev_control.as_ref() {
        let w = wake.clone();
        let bridge = super::dev_bridge::install(dev, Rc::new(move || w.request()));
        driver.borrow_mut().dev = bridge;
    }

    let listeners = listeners::install(&canvas, queue, wake, opts.reserved_shortcuts).map_err(FrameworkError::from)?;
    driver.borrow_mut().listeners = Some(listeners);
    driver.borrow_mut().ensure_scheduled();
    Ok(())
}

/// Same as [`run_web`].
pub fn start_web<S, A>(canvas_id: &str, app: A, cfg: RuntimeConfig) -> Result<(), FrameworkError>
where
    S: Spec,
    A: App<Spec = S>,
{
    run_web(canvas_id, app, cfg)
}

impl<S: Spec, A: App<Spec = S>> RafDriver<S, A> {
    fn on_frame(&mut self, now_ms: f64) {
        self.raf = None;
        if self.stopped {
            return;
        }
        let started = now_seconds();
        if self.timers.hold.is_some()
            && self.timers.defer_frame(started, self.queue.has_input(), self.runtime.kernel().next_timer()) {
            self.ensure_scheduled();
            return;
        }
        self.in_frame.store(true, Ordering::Release);
        let dpr = device_pixel_ratio();
        if let Some(scale) = self.listeners.as_mut().and_then(|l| l.scale.as_mut()) {
            scale.sync(&self.canvas, &self.queue, dpr);
        }
        let now = if now_ms.is_finite() {
            Seconds(now_ms / 1000.0)
        } else {
            now_seconds()
        };
        #[cfg(feature = "dev-control")]
        if let Some(b) = self.dev.as_mut() {
            b.poll();
            b.intake(&mut self.runtime, now);
        }
        while let Some(env) = self.queue.pop() {
            #[cfg(feature = "dev-control")]
            if let Some(b) = &self.dev {
                b.tap(&self.runtime, &env);
            }
            self.runtime.push_input(env);
        }
        let out = self.runtime.tick(now);
        let screenshots = self.execute_all(out.window_commands);
        let mut paint_failed = false;
        for req in &out.frames {
            if let Err(err) = paint_frame(&mut self.runtime, &self.canvas, req, &mut self.painter) {
                paint_failed = true;
                log::warn!("paint: {err}");
                continue;
            }
            #[cfg(feature = "dev-control")]
            if let Some(b) = self.dev.as_mut() {
                b.painted(req.window, req.background);
            }
            #[cfg(feature = "a11y-dom")]
            if let Some(a) = &mut self.aria {
                a.sync(&self.runtime.a11y_tree(req.window));
            }
        }
        // Capture the final pixels only after all layers have painted. On a
        // command-only tick the existing canvas is the last presented frame.
        if !screenshots.is_empty() {
            self.capture(screenshots, paint_failed);
        }
        #[cfg(feature = "dev-control")]
        let dev_busy = match self.dev.as_mut() {
            Some(b) => {
                b.answer(&mut self.runtime, dpr);
                b.poll();
                b.busy()
            }
            None => false,
        };
        #[cfg(not(feature = "dev-control"))]
        let dev_busy = false;
        let kicked = {
            // Drop the in-frame flag before reading `kicked`, so a waker that
            // runs after this point schedules the RAF itself.
            self.in_frame.store(false, Ordering::Release);
            self.kicked.swap(false, Ordering::AcqRel)
        };
        if self.stopped || self.runtime.should_exit() {
            self.stop();
            return;
        }
        let force = self.needs_tick || kicked || dev_busy || self.runtime.take_paint_wants_tick();
        self.needs_tick = false;
        let wake = if force { Wake::Immediate } else { out.wake };
        let hold = self.runtime.kernel().hold_deadline();
        let finished = now_seconds();
        let request_frame = self.timers.schedule(wake, hold, finished);
        if hold.is_some() && !out.frames.is_empty() {
            self.timers.after_paint(started, finished);
        }
        if request_frame {
            self.ensure_scheduled();
        }
        self.sync_timeout();
    }

    fn execute_all(&mut self, cmds: Vec<(WindowId, WindowCommand)>) -> Vec<Ticket> {
        let mut screenshots = Vec::new();
        for (id, cmd) in cmds {
            self.execute_one(id, cmd, &mut screenshots);
        }
        screenshots
    }

    fn execute_one(&mut self, id: WindowId, cmd: WindowCommand, screenshots: &mut Vec<Ticket>) {
        let canvas = self.canvas.clone();
        let document = self.document.clone();
        let raw_delta = self.queue.raw_delta_flag();
        let redraw = Cell::new(false);
        let follow = {
            let mut surface = DomSurface {
                canvas: &canvas,
                document: &document,
                raw_delta: &raw_delta,
                redraw: &redraw,
                cursor_css: &mut self.cursor_css,
                cursor_hidden: &mut self.cursor_hidden,
                ime: self.ime.as_ref(),
            };
            executor::execute(&mut surface, cmd)
        };
        if redraw.get() {
            self.needs_tick = true;
        }
        let Some(follow) = follow else {
            return;
        };
        match follow {
            WebFollowUp::ClipboardWrite(text) => self.write_clipboard(&text),
            WebFollowUp::ClipboardRead(ticket) => self.read_clipboard(ticket),
            WebFollowUp::ClipboardOffer(text) => *self.queue.copy_buf().borrow_mut() = text,
            WebFollowUp::Screenshot(ticket) => {
                if self.queue.window() == Some(id) {
                    screenshots.push(ticket);
                } else {
                    self.push_runtime(id, InputEvent::Host(HostEvent::Screenshot { ticket, png: Arc::default() }));
                }
            }
            WebFollowUp::Spawn(spec) => self.bind_spawn(id, spec),
            WebFollowUp::Close => self.close_window(id),
            WebFollowUp::ExitApp => self.stop(),
            WebFollowUp::OuterRectEcho { position, size } => {
                self.push_runtime(
                    id,
                    InputEvent::Window(WindowInput::OuterRect { position, size }),
                );
            }
        }
    }

    fn bind_spawn(&mut self, id: WindowId, spec: WindowSpec) {
        if self.queue.window().is_some() {
            log::warn!(
                "web host is single-canvas (multi_window: false); ignoring spawn '{}'",
                spec.title
            );
            return;
        }
        self.queue.bind_window(id);
        self.document.set_title(&spec.title);
        let (size, dpr) = physical_size(
            self.canvas.client_width(),
            self.canvas.client_height(),
            device_pixel_ratio(),
        );
        self.push_runtime(
            id,
            InputEvent::Window(WindowInput::Created {
                size,
                dpr,
                position: None,
                caps: WEB_CAPS,
            }),
        );
    }

    fn close_window(&mut self, id: WindowId) {
        if self.queue.window() != Some(id) {
            return;
        }
        self.push_runtime(id, InputEvent::Window(WindowInput::Destroyed));
        self.queue.clear_window();
        self.stop();
    }

    fn push_runtime(&mut self, window: WindowId, event: InputEvent) {
        self.runtime.push_input(InputEnvelope {
            window,
            t: now_seconds(),
            event,
        });
        self.needs_tick = true;
    }

    fn capture(&mut self, tickets: Vec<Ticket>, paint_failed: bool) {
        let (Some(window), Some(wake)) = (self.queue.window(), self.wake.clone()) else { return };
        let pending = Rc::new(CanvasCapture { queue: self.queue.clone(), window, wake, tickets });
        if paint_failed || pending.start(&self.canvas).is_err() {
            // We are still borrowing the driver here, so wake.request alone
            // cannot arm the next frame on a synchronous failure.
            self.needs_tick = true;
            pending.complete(None);
        }
    }

    /// Async fallback for writes outside a copy gesture (where the browser
    /// allows it: a focused page, or a recent user activation).
    fn write_clipboard(&mut self, text: &str) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let clipboard = window.navigator().clipboard();
        let _ = clipboard.write_text(text);
    }

    fn read_clipboard(&mut self, ticket: Ticket) {
        let Some(window_id) = self.queue.window() else {
            return;
        };
        // Ctrl/Cmd+V: the DOM paste event of the same gesture answers it.
        if !super::executor::reads_async(ticket) {
            return;
        }
        let _ = window_id;
        self.queue.pending_reads().borrow_mut().push_back(ticket);
        let Some(win) = web_sys::window() else {
            self.finish_read(window_id, ticket, None);
            return;
        };
        let promise = win.navigator().clipboard().read_text();
        let queue = self.queue.clone();
        let wake = self.wake.clone();
        let on_ok = Closure::once(move |value: wasm_bindgen::JsValue| {
            let text = value.as_string().filter(|s| !s.is_empty());
            deliver_read(&queue, &wake, ticket, text);
        });
        let queue_err = self.queue.clone();
        let wake_err = self.wake.clone();
        let on_err = Closure::once(move |_err: wasm_bindgen::JsValue| {
            deliver_read(&queue_err, &wake_err, ticket, None);
        });
        let _ = promise.then2(&on_ok, &on_err);
        on_ok.forget();
        on_err.forget();
    }

    fn finish_read(&mut self, window: WindowId, ticket: Ticket, text: Option<String>) {
        let pending_reads = self.queue.pending_reads();
        let mut pending = pending_reads.borrow_mut();
        if let Some(pos) = pending.iter().position(|t| *t == ticket) {
            pending.remove(pos);
        }
        drop(pending);
        self.push_runtime(
            window,
            InputEvent::Clipboard(ClipboardResult { ticket, text }),
        );
    }

    fn ensure_scheduled(&mut self) {
        if self.stopped || self.raf.is_some() {
            return;
        }
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(cb) = self.raf_cb.as_ref() else {
            return;
        };
        let function: &js_sys::Function = cb.as_ref().unchecked_ref();
        match window.request_animation_frame(function) {
            Ok(id) => self.raf = Some(id),
            Err(err) => log::warn!("requestAnimationFrame failed: {err:?}"),
        }
    }

    fn sync_timeout(&mut self) {
        let Some(at) = self.timers.next() else {
            self.cancel_timeout();
            return;
        };
        if self.stopped || self.timeout.is_some_and(|(armed, _)| armed == at) {
            return;
        }
        let delay = (at.get() - now_seconds().get()) * 1000.0;
        let delay_ms = delay.clamp(1.0, 60_000_000.0).ceil() as i32;
        self.cancel_timeout();
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(cb) = self.timeout_cb.as_ref() else {
            return;
        };
        let function: &js_sys::Function = cb.as_ref().unchecked_ref();
        match window.set_timeout_with_callback_and_timeout_and_arguments_0(function, delay_ms) {
            Ok(id) => self.timeout = Some((at, id)),
            Err(err) => log::warn!("setTimeout failed: {err:?}"),
        }
    }

    fn disarm(&mut self) {
        self.cancel_raf();
        self.cancel_timeout();
    }

    fn stop(&mut self) {
        self.stopped = true;
        self.disarm();
        if let Some(listeners) = self.listeners.as_mut() {
            listeners.scale = None;
        }
    }

    fn cancel_raf(&mut self) {
        if let Some(id) = self.raf.take() {
            if let Some(window) = web_sys::window() {
                window.cancel_animation_frame(id).ok();
            }
        }
    }

    fn cancel_timeout(&mut self) {
        if let Some((_, id)) = self.timeout.take() {
            if let Some(window) = web_sys::window() {
                window.clear_timeout_with_handle(id);
            }
        }
    }
}

/// The browser snapshots the current bitmap when toBlob is called. Encoding
/// and reading are asynchronous. All tickets for this frame share one PNG.
struct CanvasCapture {
    queue: Queue,
    window: WindowId,
    wake: RafWake,
    tickets: Vec<Ticket>,
}

impl CanvasCapture {
    fn start(self: &Rc<Self>, canvas: &HtmlCanvasElement) -> Result<(), wasm_bindgen::JsValue> {
        let capture = Rc::clone(self);
        let callback = Closure::once(move |value: wasm_bindgen::JsValue| {
            let Ok(blob) = value.dyn_into::<web_sys::Blob>() else {
                capture.complete(None);
                return;
            };
            capture.read(&blob);
        });
        canvas.to_blob(callback.as_ref().unchecked_ref())?;
        callback.forget();
        Ok(())
    }

    fn read(self: &Rc<Self>, blob: &web_sys::Blob) {
        let Ok(reader) = web_sys::FileReader::new() else {
            self.complete(None);
            return;
        };
        let capture = Rc::clone(self);
        let source = reader.clone();
        let callback = Closure::once(move || {
            source.set_onloadend(None);
            let buffer = source.result().ok().and_then(|v| v.dyn_into::<js_sys::ArrayBuffer>().ok());
            capture.complete(buffer);
        });
        // loadend covers success, errors and cancellation.
        reader.set_onloadend(Some(callback.as_ref().unchecked_ref()));
        if reader.read_as_array_buffer(blob).is_err() {
            reader.set_onloadend(None);
            self.complete(None);
        } else {
            callback.forget();
        }
    }

    fn complete(&self, buffer: Option<js_sys::ArrayBuffer>) {
        if self.queue.window() != Some(self.window) {
            return;
        }
        // Match headless: an empty payload completes a failed request rather
        // than leaving the caller waiting for a ticket that will never arrive.
        let png: Arc<[u8]> = buffer.map(|b| js_sys::Uint8Array::new(&b).to_vec().into()).unwrap_or_default();
        for &ticket in &self.tickets {
            self.queue.push_raw(InputEvent::Host(HostEvent::Screenshot {
                ticket, png: Arc::clone(&png),
            }));
        }
        self.wake.request();
    }
}

fn deliver_read(queue: &Queue, wake: &Option<RafWake>, ticket: Ticket, text: Option<String>) {
    let pending_reads = queue.pending_reads();
    let mut pending = pending_reads.borrow_mut();
    let Some(pos) = pending.iter().position(|t| *t == ticket) else {
        return;
    };
    pending.remove(pos);
    drop(pending);
    queue.push_raw(InputEvent::Clipboard(ClipboardResult { ticket, text }));
    if let Some(wake) = wake {
        wake.request();
    }
}

struct DomSurface<'a> {
    canvas: &'a HtmlCanvasElement,
    document: &'a Document,
    raw_delta: &'a Cell<bool>,
    redraw: &'a Cell<bool>,
    cursor_css: &'a mut String,
    cursor_hidden: &'a mut bool,
    ime: Option<&'a super::ime::Ime>,
}

impl DomSurface<'_> {
    fn apply_cursor(&self) {
        let css = if *self.cursor_hidden {
            "none"
        } else {
            self.cursor_css.as_str()
        };
        let html: &HtmlElement = self.canvas.unchecked_ref();
        let _ = html.style().set_property("cursor", css);
    }
}

impl WebSurface for DomSurface<'_> {
    fn set_title(&mut self, title: &str) {
        self.document.set_title(title);
    }
    fn set_cursor(&mut self, icon: CursorIcon) {
        *self.cursor_css = icon.css_name().to_string();
        if !*self.cursor_hidden {
            self.apply_cursor();
        }
    }
    fn set_cursor_visible(&mut self, on: bool) {
        *self.cursor_hidden = !on;
        self.apply_cursor();
    }
    fn set_cursor_mode(&mut self, mode: CursorMode) {
        let el: &Element = self.canvas.unchecked_ref();
        match mode {
            CursorMode::LockedHidden => {
                self.raw_delta.set(true);
                let _ = el.request_pointer_lock();
            }
            // `Confined` has no browser API; degrade to a free cursor.
            CursorMode::Normal | CursorMode::Confined => {
                self.raw_delta.set(false);
                let _ = self.document.exit_pointer_lock();
            }
        }
    }
    fn set_fullscreen(&mut self, mode: FullscreenMode) {
        match mode {
            FullscreenMode::Off => {
                let _ = self.document.exit_fullscreen();
            }
            FullscreenMode::Borderless => {
                let el: &Element = self.canvas.unchecked_ref();
                let _ = el.request_fullscreen();
            }
        }
    }
    fn focus(&mut self) {
        let html: &HtmlElement = self.canvas.unchecked_ref();
        let _ = html.focus();
    }
    fn request_redraw(&mut self) {
        self.redraw.set(true);
    }
    fn set_ime_allowed(&mut self, on: bool) {
        if let Some(ime) = self.ime {
            ime.set_allowed(on);
        }
    }
    fn set_ime_area(&mut self, r: uzor::Rect) {
        if let Some(ime) = self.ime {
            ime.set_area(r);
        }
    }
}
