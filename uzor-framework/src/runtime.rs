//! ROLE runtime (shell): the tick loop around the kernel (design §2.5).
//!
//! The runtime owns the app, the kernel and the two channel ends; it runs
//! `tick` (kernel phases 1-4 and 7, intent delivery, settle passes) and
//! `paint` (phases 5-6 per due frame request). Hosts drive it; the app
//! never sees it (ban F8 — the app reaches on-screen state only through
//! the [`Handle`] and the hook contexts).

use std::sync::mpsc::Receiver;
use std::sync::Arc;

use arc_swap::ArcSwap;
use uzor::render::{RenderContext, TickRate};
use uzor::tokens::Tokens;

use crate::handle::{App, Handle, InitCx, IntentCx, Waker, INBOX_CAP};
use crate::kernel::{Kernel, KernelConfig};
use crate::types::anim::AnimPolicy;
use crate::types::bus::InputEnvelope;
use crate::types::command::{AppCommand, LayoutPolicy, WindowCmd};
use crate::types::frame::{FrameRequest, Wake};
use crate::types::ids::{Revision, Seconds, WindowId};
use crate::types::snapshot::VisualSnapshot;
use crate::types::spec::Spec;
use crate::types::window::{ClosePolicy, WindowCommand, WindowSpec};

/// Settle passes a tick runs at most after the main pass (design §2.5
/// `MAX_SETTLE`): effects that feed back into commands or intents get
/// zero-input passes of phases 1, 3-4 and 7 until the tick is quiet.
pub const MAX_SETTLE: usize = 4;

/// Everything a tick hands to the host (design §2.5 `TickOutput`).
#[derive(Default)]
pub struct TickOutput {
    /// Host-bound window commands, in the order the engines enqueued them.
    pub window_commands: Vec<(WindowId, WindowCommand)>,
    /// Due frame requests; the host paints each with [`Runtime::paint`].
    pub frames: Vec<FrameRequest>,
    /// When the host should tick again.
    pub wake: Wake,
}

/// Runtime construction parameters (design §2.5 `RuntimeConfig`).
pub struct RuntimeConfig {
    /// Windows to open at startup (the app can open more from
    /// [`App::init`]).
    pub windows: Vec<WindowSpec>,
    /// Default repaint cadence of a window whose spec sets none.
    pub tick: TickRate,
    /// Animator durations.
    pub anim: AnimPolicy,
    /// Splitter / drag-out / expand behaviour.
    pub layout: LayoutPolicy,
    /// App-wide theme.
    pub tokens: Arc<Tokens>,
    /// Dark theme active.
    pub dark: bool,
    /// What happens when the user asks to close a window.
    pub close: ClosePolicy,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            windows: Vec::new(),
            tick: TickRate::default(),
            anim: AnimPolicy::default(),
            layout: LayoutPolicy::default(),
            tokens: Tokens::builtin(uzor::tokens::BuiltinSet::Dark),
            dark: true,
            close: ClosePolicy::default(),
        }
    }
}

/// The tick loop around the kernel. `S` is the app's vocabulary, `A` the
/// app itself.
pub struct Runtime<S: Spec, A: App<Spec = S>> {
    app: A,
    kernel: Kernel<S>,
    rx: Receiver<AppCommand<S>>,
    snap: Arc<ArcSwap<VisualSnapshot<S>>>,
    /// Inputs pushed since the last tick.
    inputs: Vec<InputEnvelope>,
    /// Commands waiting for the next pass: handle dispatches, hook and
    /// intent answers, startup commands.
    cmds: Vec<AppCommand<S>>,
    /// Host clock of the last tick (paints stamp their frames with it).
    now: Seconds,
    /// The last pass moved an engine revision or produced intents.
    last_pass_changed: bool,
    /// A paint asked for another tick (see [`Runtime::take_paint_wants_tick`]).
    paint_wants_tick: bool,
    #[cfg(feature = "parity")]
    session: String,
    #[cfg(feature = "parity")]
    painted: std::collections::HashMap<WindowId,u64>,
    #[cfg(feature = "automation")]
    cursors: std::collections::HashMap<WindowId, crate::automation::cursor::CursorState>,
}

impl<S: Spec, A: App<Spec = S>> Runtime<S, A> {
    /// Build the runtime and the app's handle (design §2.5). The app's
    /// [`App::init`] runs once, before the first tick; its commands and
    /// the config's startup windows land in the first tick's drain.
    pub fn new(mut app: A, cfg: RuntimeConfig, waker: Waker) -> (Self, Handle<S>) {
        let (tx, rx) = std::sync::mpsc::sync_channel(INBOX_CAP);
        let snap = Arc::new(ArcSwap::from_pointee(VisualSnapshot::empty()));
        let handle = Handle {
            tx,
            snap: Arc::clone(&snap),
            waker,
        };
        let kernel = Kernel::new(&KernelConfig {
            anim: cfg.anim,
            layout: cfg.layout,
            tokens: cfg.tokens,
            dark: cfg.dark,
            close: cfg.close,
            tick: cfg.tick,
        });
        let mut cmds = Vec::new();
        {
            let mut cx = InitCx { out: &mut cmds, handle: &handle };
            app.init(&mut cx);
        }
        for spec in cfg.windows {
            cmds.push(AppCommand::Window(WindowCmd::Open(spec)));
        }
        let runtime = Self {
            app,
            kernel,
            rx,
            snap,
            inputs: Vec::new(),
            cmds,
            now: Seconds::ZERO,
            last_pass_changed: false,
            paint_wants_tick: false,
            #[cfg(feature = "parity")]
            session: crate::parity::live::session_id(),
            #[cfg(feature = "parity")]
            painted: Default::default(),
            #[cfg(feature = "automation")]
            cursors: Default::default(),
        };
        (runtime, handle)
    }

    /// The browser sends TimerWake independently of animation frames.
    #[cfg(feature = "web")]
    pub(crate) fn use_hold_timer(&mut self) {
        self.kernel.use_hold_timer();
    }

    /// Feed one host input event; the next tick routes it.
    pub fn push_input(&mut self, input: InputEnvelope) {
        self.inputs.push(input);
    }

    /// One tick (design §2.5): drain the inbox, phases 1-4 and 7, deliver
    /// the intents (their commands feed the settle passes), then zero-input
    /// settle passes until quiet, at most [`MAX_SETTLE`].
    pub fn tick(&mut self, now: Seconds) -> TickOutput {
        self.now = now;
        while let Ok(cmd) = self.rx.try_recv() {
            self.cmds.push(cmd);
        }
        let mut out = TickOutput::default();
        self.pass(now, &mut out, true);
        let mut settles = 0;
        while (self.last_pass_changed || !self.cmds.is_empty()) && settles < MAX_SETTLE {
            settles += 1;
            self.pass(now, &mut out, false);
        }
        // Work outlived the settle budget: the loop must not sleep on it
        // (the cadence hint only covers frames and timers).
        if self.last_pass_changed || !self.cmds.is_empty() {
            out.wake = Wake::Immediate;
        }
        #[cfg(feature = "automation")]
        self.resolve_cursors(&mut out);
        out
    }

    /// One pass: phases 1-4, publish, intent delivery.
    fn pass(&mut self, now: Seconds, out: &mut TickOutput, with_inputs: bool) {
        let mut inputs = if with_inputs {
            std::mem::take(&mut self.inputs)
        } else {
            Vec::new()
        };
        let mut cmds = std::mem::take(&mut self.cmds);
        let before = self.kernel.engine_revisions();
        self.kernel.step(now, &mut inputs, &mut cmds);
        let published = self.kernel.publish(now);
        out.window_commands.extend(published.window_commands);
        out.frames.extend(published.frames);
        out.wake = earliest(out.wake, published.wake);
        if let Some(snapshot) = published.snapshot {
            self.snap.store(Arc::new(snapshot));
        }
        // Intents deliver AFTER the publish of the same pass: an intent
        // handler reading the handle sees the state the intent reports.
        let intents = self.kernel.take_intents();
        self.last_pass_changed = !intents.is_empty() || before != self.kernel.engine_revisions();
        if !intents.is_empty() {
            let snapshot = self.snap.load_full();
            let mut answers = Vec::new();
            for intent in intents {
                let mut cx = IntentCx {
                    view: &snapshot,
                    out: &mut answers,
                };
                self.app.intent(intent, &mut cx);
            }
            self.cmds.extend(answers);
        }
    }

    /// Paint one due frame request (phases 5-6 for its window). The
    /// commands the hooks declare apply from the next tick's drain.
    pub fn paint(&mut self, req: &FrameRequest, ctx: &mut dyn RenderContext) {
        let out = self
            .kernel
            .compose(self.now, req.window, &mut self.app, ctx);
        #[cfg(feature = "parity")]
        { *self.painted.entry(req.window).or_default() += 1; }
        self.paint_wants_tick |= out.wants_frame || !out.commands.is_empty();
        self.cmds.extend(out.commands);
        #[cfg(feature = "automation")]
        if let Some(frame) = self.cursors.get(&req.window).and_then(|state| state.frame) {
            frame.draw(ctx);
        }
    }

    /// Read the composed window, flat input registry and ordered diagnostic history.
    #[cfg(feature = "parity")]
    pub fn inspection(&self, win:WindowId, dpr:f64, params:&serde_json::Value) -> Result<serde_json::Value,String> {
        crate::parity::live::snapshot(self,win,dpr,params)
    }

    #[cfg(feature = "parity")]
    pub(crate) fn inspection_widget(&self,win:WindowId,w:&uzor::input::core::WidgetInfo) -> serde_json::Value {
        self.kernel.widget_metadata(win,w)
    }

    #[cfg(feature = "parity")]
    pub(crate) fn inspection_history(&self,win:WindowId) -> serde_json::Value {
        let mut v = self.kernel.inspection_history(win);
        v["session_id"] = serde_json::json!(self.session);
        v["window_id"] = serde_json::json!(win.get());
        v["frame_id"] = serde_json::json!(self.painted.get(&win).copied().unwrap_or_default());
        v["t_ms"] = serde_json::json!((self.now.get()*1000.).round() as u64);
        v
    }

    #[cfg(feature = "parity")]
    pub(crate) fn inspection_probe(&self,win:WindowId,x:f64,y:f64,kind:&str) -> serde_json::Value {
        self.kernel.probe_details(win,x,y,kind)
    }

    #[cfg(feature = "parity")]
    pub(crate) fn scroll_hit(&self,win:WindowId,x:f64,y:f64) -> Option<String> {
        self.kernel.scroll_hit(win,x,y)
    }

    /// Start recording kernel routes or drain the current ordered batch and start the next.
    #[cfg(feature = "parity")]
    pub fn record_routes(&mut self) -> crate::parity::Routing {
        self.kernel.record_routes()
    }

    /// Currently captured content widget, excluding engine-owned gestures.
    #[cfg(feature = "parity")]
    pub fn captured_widget(&self, win: WindowId) -> Option<String> {
        self.kernel.captured_widget(win)
    }

    /// Last composed coordinator hit. The guest resolves modal and capture precedence.
    #[cfg(feature = "parity")]
    pub fn content_hit(&self, win: WindowId, x: f64, y: f64) -> Option<String> {
        self.kernel.content_hit(win, x, y)
    }

    #[cfg(feature = "automation")]
    fn redraw_cursor(&mut self, win: WindowId) {
        // Request a pass, preserving the retained scene underneath.
        self.cmds.push(AppCommand::Cadence(crate::CadenceCmd::Invalidate {
            win, region: None, bits: uzor::render::InvalidateBits::NONE,
        }));
    }

    #[cfg(feature = "automation")]
    pub(crate) fn presentation_cursor(&mut self, win: WindowId, visible: Option<bool>)
        -> (bool, Option<crate::automation::CursorFrame>)
    {
        match visible {
            Some(true) => { self.cursors.entry(win).or_default(); }
            Some(false) if self.cursors.remove(&win).is_some() => {
                self.app.automation_cursor(win, None);
                self.redraw_cursor(win);
            }
            _ => {}
        }
        let state = self.cursors.get(&win);
        (state.is_some(), state.and_then(|s| s.frame))
    }

    #[cfg(feature = "automation")]
    pub(crate) fn note_automation_input(&mut self, win: WindowId, event: &crate::InputEvent) {
        if self.cursors.get_mut(&win).is_some_and(|s| s.track(event)) {
            self.redraw_cursor(win);
        }
    }

    #[cfg(feature = "automation")]
    fn resolve_cursors(&mut self, out: &mut TickOutput) {
        if self.cursors.is_empty() { return; }
        let snap = self.snap.load();
        self.cursors.retain(|win, cursor| {
            let Some(view) = snap.window(*win) else { return false; };
            if std::mem::take(&mut cursor.pending) {
                // Virtual input shares the normal widget/layout resolver but
                // cannot warp, hide, lock or restyle the physical pointer.
                out.window_commands.retain(|(id, cmd)| *id != *win || !matches!(cmd,
                    WindowCommand::SetCursor(_) | WindowCommand::SetCursorPosition(_) |
                    WindowCommand::SetCursorVisible(_) | WindowCommand::SetCursorMode(_)
                ));
                if let Some(frame) = cursor.frame.as_mut() { frame.icon = view.cursor; }
                self.app.automation_cursor(*win, cursor.frame);
            }
            true
        });
    }

    /// A paint since the last call asked for more work (a hook's
    /// `request_frame`, declared commands, clicks to deliver). The tick's
    /// `wake` predates the paint, so hosts check this after painting and
    /// tick again instead of going idle.
    pub fn take_paint_wants_tick(&mut self) -> bool {
        std::mem::take(&mut self.paint_wants_tick)
    }

    /// The last published snapshot (same read as the handle's).
    pub fn snapshot(&self) -> Arc<VisualSnapshot<S>> {
        self.snap.load_full()
    }

    /// The accessibility tree of `win`'s last composed frame (empty before one).
    pub fn a11y_tree(&self, win: crate::types::ids::WindowId) -> uzor::a11y::A11yTree {
        self.kernel.a11y_tree(win)
    }

    /// Every widget registered in `win`'s last composed frame.
    pub fn widget_snapshot(&self, win: crate::types::ids::WindowId) -> Vec<uzor::input::core::WidgetInfo> {
        self.kernel.widget_snapshot(win)
    }

    /// The published revision.
    pub fn revision(&self) -> Revision {
        self.snap.load().revision
    }

    /// The host should exit its loop (every window closed or `Shutdown`).
    pub fn should_exit(&self) -> bool {
        self.kernel.exit_requested()
    }

    /// The app, for hosts that drive app-level tools (tests).
    pub fn app(&self) -> &A {
        &self.app
    }

    /// The app, mutably, outside any hook (tests, host tools).
    pub fn app_mut(&mut self) -> &mut A {
        &mut self.app
    }

    /// Deliver the last ticket replies directly when no further tick can run.
    /// Shutdown callbacks cannot schedule new host work.
    #[cfg(feature = "native-core")]
    pub(crate) fn cancel_screenshots(&mut self, pending: impl Iterator<Item = crate::Ticket>) {
        use crate::{HostEvent, InputEvent, Intent};
        let mut final_replies = Vec::new();
        self.inputs.retain(|env| {
            if let InputEvent::Host(HostEvent::Screenshot { ticket, png }) = &env.event {
                final_replies.push(Intent::Screenshot { ticket: *ticket, png: png.clone() });
                return false;
            }
            true
        });
        let mut cancel = |ticket| {
            final_replies.push(Intent::Screenshot { ticket, png: Arc::default() });
        };
        pending.for_each(&mut cancel);
        self.cmds.retain(|cmd| {
            if let AppCommand::Screenshot { ticket, .. } = cmd {
                cancel(*ticket);
                return false;
            }
            true
        });
        if final_replies.is_empty() { return; }
        let snapshot = self.snap.load_full();
        for reply in final_replies {
            self.app.intent(reply, &mut IntentCx { view: &snapshot, out: &mut Vec::new() });
        }
    }

    /// Keep a tray flyout's built-in action in sync with the window engine.
    #[cfg(feature = "native-core")]
    pub(crate) fn show_and_focus(&mut self, win: WindowId) {
        self.cmds.push(AppCommand::Window(WindowCmd::ShowAndFocus(win)));
    }

    #[cfg(feature = "native-core")]
    pub(crate) fn request_window_frame(&mut self, win: WindowId) {
        self.cmds.push(AppCommand::Cadence(crate::CadenceCmd::Invalidate {
            win, region: None, bits: uzor::render::InvalidateBits::ALL,
        }));
        self.paint_wants_tick = true;
    }

    /// A successful application command can change data shared by several
    /// windows. Route the repaint through the same cadence as a handle request.
    #[cfg(feature = "automation")]
    pub(crate) fn invalidate_after_automation(&mut self) {
        for window in &self.snapshot().windows {
            self.cmds.push(AppCommand::Cadence(crate::CadenceCmd::Invalidate {
                win: window.id,
                region: None,
                bits: uzor::render::InvalidateBits::ALL,
            }));
        }
    }

    /// The kernel (crate-internal: the §9.2 tests read the `RouteTrace`).
    // Test doors (hop-count assertions in host::tests).
    #[allow(dead_code)]
    pub(crate) fn kernel(&self) -> &Kernel<S> {
        &self.kernel
    }
}

/// The earlier of two wakes (`Immediate` < `At(t)` < `Idle`).
fn earliest(a: Wake, b: Wake) -> Wake {
    match (a, b) {
        (Wake::Immediate, _) | (_, Wake::Immediate) => Wake::Immediate,
        (Wake::At(x), Wake::At(y)) => Wake::At(if x.get() <= y.get() { x } else { y }),
        (Wake::At(t), Wake::Idle) | (Wake::Idle, Wake::At(t)) => Wake::At(t),
        (Wake::Idle, Wake::Idle) => Wake::Idle,
    }
}
