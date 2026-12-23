//! The [`App`] contract and the narrow hook contexts (design §6.3).
//!
//! An app implements [`App`] once. The kernel calls its hooks with contexts
//! that reach exactly one frame's worth of on-screen truth and nothing
//! else: no engine, no kernel, no runtime, no inbox (ban F8). Effects a
//! hook asks for are declared through [`HookOps`] and applied by the next
//! settle pass; intents arrive through [`App::intent`] with an
//! [`IntentCx`] that answers with commands.

use uzor::app_context::StateRegistry;
use uzor::input::{InputCoordinator, LayerId};
use uzor::layout::docking::LeafId;
use uzor::render::RenderContext;
use uzor::tokens::Tokens;
use uzor::{Rect, WidgetId};

use crate::types::command::{AppCommand, ChromeModel};
use crate::types::ids::{Seconds, WindowId};
use crate::types::intent::Intent;
use crate::types::overlay_model::OverlayModel;
use crate::types::snapshot::VisualSnapshot;
use crate::types::spec::Spec;

/// The application: view-model declarations, content hooks and the intent
/// sink. One value drives any number of windows.
///
/// All hooks run on the runtime's thread inside the tick (`intent`,
/// `shutdown`) or the compose phase (`chrome_model`, `overlay_model`,
/// `panel`, `overlay_body`). Business state stays behind the app's own
/// back-office handle; nothing back-office crosses into this crate
/// (design §6.5).
pub trait App: 'static {
    /// The app's vocabulary (panels, overlays, actions).
    type Spec: Spec;

    /// Startup: enqueue the initial windows, keymap bindings and default
    /// layout as commands. Runs once before the first tick.
    fn init(&mut self, cx: &mut InitCx<'_, Self::Spec>) {
        let _ = cx;
    }

    /// What the kernel draws as this window's chrome strip, declared per
    /// frame. Compose diffs it against the layout engine's model and
    /// applies a `SetChromeModel` on change (the engine stays the single
    /// writer; hit-testing reads the same model the kernel draws).
    fn chrome_model(&self, win: WindowId) -> ChromeModel {
        let _ = win;
        ChromeModel::default()
    }

    /// What the kernel draws around one open overlay's body, declared per
    /// frame. The body itself is drawn by [`App::overlay_body`].
    fn overlay_model(&self, win: WindowId, id: <Self::Spec as Spec>::Overlay) -> OverlayModel;

    /// Draw one visible dock leaf's content with library widget functions,
    /// once per frame per leaf. The kernel gives the content rect (inside
    /// the leaf's frame and tab strip) and a scoped registration layer.
    fn panel(&mut self, cx: &mut PanelCx<'_, Self::Spec>);

    /// Draw one open overlay's body into the rect the frame leaves, once
    /// per frame per open overlay.
    fn overlay_body(&mut self, cx: &mut OverlayCx<'_, Self::Spec>);

    /// One typed intent produced by the tick, in production order. Answer
    /// with visual effects via [`IntentCx::command`]; send business effects
    /// through the app's own back-office handle.
    fn intent(&mut self, intent: Intent<Self::Spec>, cx: &mut IntentCx<'_, Self::Spec>);

    /// The runtime is shutting down (last window closed or
    /// `AppCommand::Shutdown`).
    fn shutdown(&mut self) {}

    /// Mirror the dev pointer on embedded surfaces that composite above the
    /// framework renderer. This is purely visual and must never inject input.
    #[cfg(feature = "automation")]
    fn automation_cursor(&self, _win: WindowId, _frame: Option<crate::automation::CursorFrame>) {}

    /// A JSON report of the app's own state for automation tools (feature
    /// `automation`). Must never carry secrets (tokens, keys, handles):
    /// report a whitelist of fields. `None` = the app reports nothing.
    #[cfg(feature = "automation")]
    fn automation_state(&self) -> Option<String> {
        None
    }

    /// Read only the requested safe scalar fields for a dev-control observation.
    /// Keys in the returned object are literal JSON Pointers. An absent key
    /// differs from an explicit null. Override to skip building a full report.
    /// Only expose fields already safe for automation_state.
    #[cfg(feature = "automation")]
    fn automation_fields(&self, paths: &[String]) -> Result<serde_json::Value, String> {
        let Some(report) = self.automation_state() else { return Ok(serde_json::json!({})); };
        let report: serde_json::Value = serde_json::from_str(&report)
            .map_err(|_| "app state is not JSON".to_owned())?;
        let mut fields = serde_json::Map::new();
        for path in paths {
            if let Some(value) = report.pointer(path) {
                if value.is_array() || value.is_object() {
                    return Err("watch requires scalar state fields".into());
                }
                fields.insert(path.clone(), value.clone());
            }
        }
        Ok(serde_json::Value::Object(fields))
    }

    /// Append the visible targets of an app-painted canvas to the automation
    /// tree on demand. These nodes never participate in pointer hit testing.
    /// Use unique stable IDs, clipped window coordinates and non-sensitive labels.
    #[cfg(feature = "automation")]
    fn automation_nodes(&self, _win: WindowId, _tree: &mut uzor::a11y::A11yTree) {}

    /// App-defined dev-control RPC methods (feature `automation`), advertised by
    /// `ping` alongside the core methods: `(name, replayable)`. Read-only queries
    /// should be replayable; state-mutating verbs should not. Default: none.
    #[cfg(feature = "automation")]
    fn dev_methods(&self) -> Vec<(String, bool)> {
        Vec::new()
    }

    /// Answer an app-defined dev-control method (feature `automation`).
    /// `None` = the app does not handle `method` (the core reports unknown_method);
    /// `Some(Err(msg))` = a handled call that failed; `Some(Ok(json))` = the result.
    /// Must never carry secrets. Default: handles nothing.
    #[cfg(feature = "automation")]
    fn dev_rpc(&self, method: &str, params: &serde_json::Value) -> Option<Result<serde_json::Value, String>> {
        let _ = (method, params);
        None
    }

    /// Handle the `cmd` object of an explicit `app-command` request on the UI
    /// thread. Implement an allowlist of operations and validate each argument
    /// before mutating state. Do not expose scripting or arbitrary file access.
    /// Return `None` to report `unsupported`, `Some(Err(message))` on rejection
    /// or `Some(Ok(result))` on success. Keep responses free of secrets.
    ///
    /// Advertise `("app-command".into(), false)` in [`App::dev_methods`] for
    /// discovery via `ping`. The dispatcher never replays this method. After
    /// success it schedules a repaint and waits for the host's next paint pass.
    /// Native clients can use `uzor-dev app-command cmd=@command.json`.
    /// The browser bridge takes `{method:"app-command",params:{cmd:{...}}}`.
    #[cfg(feature = "automation")]
    fn automation_command(&mut self, _cmd: &serde_json::Value) -> Option<Result<serde_json::Value, String>> {
        None
    }
}

/// Startup door: commands only.
pub struct InitCx<'a, S: Spec> {
    pub(crate) out: &'a mut Vec<AppCommand<S>>,
    pub(crate) handle: &'a super::Handle<S>,
}

impl<'a, S: Spec> InitCx<'a, S> {
    /// Enqueue a command, applied from the first tick on.
    pub fn command(&mut self, cmd: AppCommand<S>) {
        self.out.push(cmd);
    }

    /// The app's own [`Handle`](super::Handle): keep a clone to dispatch
    /// commands or [`request_repaint`](super::Handle::request_repaint) from
    /// background work on any host (native, web, headless).
    pub fn handle(&self) -> super::Handle<S> {
        self.handle.clone()
    }
}

/// Intent hook door: the published snapshot (read-only) plus commands.
pub struct IntentCx<'a, S: Spec> {
    /// The snapshot published at the end of this tick (already includes
    /// every change the intent reports).
    pub view: &'a VisualSnapshot<S>,
    pub(crate) out: &'a mut Vec<AppCommand<S>>,
}

impl<'a, S: Spec> IntentCx<'a, S> {
    /// Enqueue a command, applied in the next settle pass of this tick.
    pub fn command(&mut self, cmd: AppCommand<S>) {
        self.out.push(cmd);
    }
}

/// Effects a content hook may declare; nothing else crosses (design §6.3).
pub enum HookOp<S: Spec> {
    /// Repaint this window next frame (animation, live data).
    RequestFrame,
    /// Tell the OS where the text caret is (IME candidate window).
    ImeArea(Rect),
    /// A visual command, applied in the next settle pass.
    Command(AppCommand<S>),
}

/// The sink a hook writes its declared effects into.
pub struct HookOps<S: Spec> {
    pub(crate) ops: Vec<HookOp<S>>,
}

impl<S: Spec> Default for HookOps<S> {
    fn default() -> Self {
        Self { ops: Vec::new() }
    }
}

impl<S: Spec> HookOps<S> {
    /// Repaint this window next frame.
    pub fn request_frame(&mut self) {
        self.ops.push(HookOp::RequestFrame);
    }

    /// Report the text caret rect (window-local logical pixels) to the OS.
    pub fn ime_area(&mut self, rect: Rect) {
        self.ops.push(HookOp::ImeArea(rect));
    }

    /// Enqueue a visual command for the next settle pass.
    pub fn command(&mut self, cmd: AppCommand<S>) {
        self.ops.push(HookOp::Command(cmd));
    }
}

/// Wall-clock facts of this frame; both values come from the host clock
/// the runtime was given, never read inside the crate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameTime {
    /// Host clock of the tick.
    pub now: Seconds,
    /// Seconds since the previous painted frame of this window.
    pub dt: f64,
}

/// Read-only per-window truth of this frame, built at the start of the
/// compose phase (design §5.2, read path a).
///
/// Owned, not borrowed: the compose phase mutates the input engine
/// (registrations) while hooks hold the view, so the engine views cannot
/// be lent out; the copied state is exactly what the engines reported at
/// phase start, which is the same-tick truth the design asks the view to
/// be. Clicks are the last evaluated frame's (a release is evaluated by
/// the `EndFrame` of the compose that saw it and read back from the next
/// compose on — one frame of latency, like every retained-registration
/// immediate-mode UI).
pub struct VisualView<S: Spec> {
    pub(crate) hovered: Option<WidgetId>,
    pub(crate) pressed: Option<WidgetId>,
    pub(crate) focused: Option<WidgetId>,
    pub(crate) focus_visible: bool,
    pub(crate) clicked: Vec<(WidgetId, u8)>,
    pub(crate) release: Option<(usize, (f64, f64))>,
    pub(crate) scroll: (f64, f64),
    pub(crate) scroll_precise: bool,
    pub(crate) scroll_touch: bool,
    pub(crate) gestures: Vec<crate::types::gesture::Gesture>,
    pub(crate) captured_gestures: Vec<(WidgetId, crate::types::gesture::Gesture)>,
    pub(crate) safe_area: crate::types::window::Insets,
    pub(crate) keyboard: f64,
    pub(crate) coarse_pointer: bool,
    pub(crate) pointer: Option<(f64, f64)>,
    pub(crate) button_down: bool,
    pub(crate) press_origin: Option<(f64, f64)>,
    pub(crate) context: Option<(f64, f64)>,
    pub(crate) captured: bool,
    pub(crate) open_overlays: Vec<S::Overlay>,
    pub(crate) selections: Vec<(WidgetId, uzor::input::text::TextSelection)>,
    pub(crate) hover_path: Vec<WidgetId>,
    pub(crate) prev_hover_path: Vec<WidgetId>,
    pub(crate) click_paths: Vec<Vec<WidgetId>>,
    pub(crate) focus_path: Vec<WidgetId>,
    pub(crate) prev_focus_path: Vec<WidgetId>,
}

// Manual impl: a derive would demand `S: Default` of the marker type.
impl<S: Spec> Default for VisualView<S> {
    fn default() -> Self {
        Self {
            hovered: None,
            pressed: None,
            focused: None,
            focus_visible: false,
            clicked: Vec::new(),
            release: None,
            scroll: (0.0, 0.0),
            scroll_precise: false,
            scroll_touch: false,
            gestures: Vec::new(),
            captured_gestures: Vec::new(),
            safe_area: crate::types::window::Insets::ZERO,
            keyboard: 0.0,
            coarse_pointer: false,
            pointer: None,
            button_down: false,
            press_origin: None,
            context: None,
            captured: false,
            open_overlays: Vec::new(),
            selections: Vec::new(),
            hover_path: Vec::new(),
            prev_hover_path: Vec::new(),
            click_paths: Vec::new(),
            focus_path: Vec::new(),
            prev_focus_path: Vec::new(),
        }
    }
}

impl<S: Spec> VisualView<S> {
    /// The widget under the pointer, if any.
    pub fn hovered(&self) -> Option<&WidgetId> {
        self.hovered.as_ref()
    }

    /// `id` is under the pointer.
    pub fn is_hovered(&self, id: &WidgetId) -> bool {
        self.hovered.as_ref() == Some(id)
    }

    /// The hovered widget and its `register_child` ancestors, root first:
    /// everything CSS `:hover` matches.
    pub fn hover_path(&self) -> &[WidgetId] {
        &self.hover_path
    }

    /// `id` is hovered or contains the hovered widget (`:hover` on a
    /// parent).
    pub fn is_hover_within(&self, id: &WidgetId) -> bool {
        self.hover_path.contains(id)
    }

    /// The `mouseleave` / `mouseenter` sets since the last compose: left
    /// deepest first, entered outermost first; common ancestors get
    /// neither (they do not bubble).
    pub fn hover_changes(&self) -> (Vec<WidgetId>, Vec<WidgetId>) {
        uzor::input::core::events::enter_leave(&self.prev_hover_path, &self.hover_path)
    }

    /// The focused widget and its ancestors, root first (empty when nothing
    /// is focused): everything CSS `:focus-within` matches.
    pub fn focus_path(&self) -> &[WidgetId] {
        &self.focus_path
    }

    /// `id` is focused or contains the focused widget (`:focus-within`).
    pub fn is_focus_within(&self, id: &WidgetId) -> bool {
        self.focus_path.contains(id)
    }

    /// Dispatch the focus move since the last compose DOM-style: `blur`
    /// and `focusout` (bubbling) on the old focus path, then `focus` and
    /// `focusin` (bubbling) on the new one. Nothing fires without a move.
    pub fn dispatch_focus(&self, handler: impl FnMut(uzor::input::core::events::FocusEvent, &mut uzor::input::core::events::EventCx<'_>)) {
        uzor::input::core::events::dispatch_focus_change(&self.prev_focus_path, &self.focus_path, handler);
    }

    /// Dispatch last frame's clicks DOM-style: per click a capture leg
    /// root → parent, the target, a bubble leg parent → root, honouring
    /// `stop_propagation` / `prevent_default`. The handler also gets the
    /// click count.
    pub fn dispatch_clicks(&self, mut handler: impl FnMut(&mut uzor::input::core::events::EventCx<'_>, u8)) {
        for (i, (w, n)) in self.clicked.iter().enumerate() {
            let one = [w.clone()];
            let path = self.click_paths.get(i).map_or(&one[..], Vec::as_slice);
            uzor::input::core::events::dispatch(path, true, |cx| handler(cx, *n));
        }
    }

    /// The widget being pressed, if any.
    pub fn pressed(&self) -> Option<&WidgetId> {
        self.pressed.as_ref()
    }

    /// `id` is being pressed.
    pub fn is_pressed(&self, id: &WidgetId) -> bool {
        self.pressed.as_ref() == Some(id)
    }

    /// This view with `id` focused, as the engines would report it: for headless renders and
    /// app tests of a frame (a text field paints its caret and selection only when focused).
    pub fn with_focus(mut self, id: impl Into<WidgetId>) -> Self {
        let id = id.into();
        self.focus_path = vec![id.clone()];
        self.focused = Some(id);
        self
    }

    /// The widget with keyboard focus, if any.
    pub fn focused(&self) -> Option<&WidgetId> {
        self.focused.as_ref()
    }

    /// `:focus-visible`: the focus came from the keyboard. Paint focus
    /// rings only when this is true (text fields show focus regardless).
    pub fn focus_visible(&self) -> bool {
        self.focus_visible
    }

    /// `id` has keyboard focus.
    pub fn is_focused(&self, id: &WidgetId) -> bool {
        self.focused.as_ref() == Some(id)
    }

    /// `id` was clicked in the last evaluated frame (single, double or
    /// triple — see [`VisualView::click_count`]).
    pub fn clicked(&self, id: &WidgetId) -> bool {
        self.click_count(id) > 0
    }

    /// The click count `id` was last clicked with (0 = not clicked,
    /// 1 single, 2 double, 3 triple).
    pub fn click_count(&self, id: &WidgetId) -> u8 {
        self.clicked
            .iter()
            .find_map(|(w, n)| (w == id).then_some(*n))
            .unwrap_or(0)
    }

    /// Window coordinates of a pointer click on this widget. These survive
    /// subsequent motion or leave before paint. Keyboard activations have no
    /// release position. Use this for subtargets inside a registered canvas.
    pub fn click_position(&self, id: &WidgetId) -> Option<(f64, f64)> {
        let (count, position) = self.release?;
        self.clicked.iter().take(count).any(|(w, _)| w == id).then_some(position)
    }

    /// Every widget clicked in the last evaluated frame, with counts.
    pub fn clicks(&self) -> &[(WidgetId, u8)] {
        &self.clicked
    }

    /// Scroll delta accumulated for this frame, in lines.
    pub fn scroll(&self) -> (f64, f64) {
        self.scroll
    }

    /// The frame's scroll came from pixel deltas (trackpad / smooth wheel).
    pub fn scroll_precise(&self) -> bool {
        self.scroll_precise
    }

    /// The frame's scroll came from a finger (a one-finger pan or its fling): it
    /// already carries its own inertia, so scroll containers must not add theirs.
    pub fn scroll_touch(&self) -> bool {
        self.scroll_touch
    }

    /// The window's safe area (notch, status bar, home indicator), logical px.
    /// Pad edge-to-edge chrome with it: a top bar by `top`, a tab bar by `bottom`.
    pub fn safe_area(&self) -> crate::types::window::Insets {
        self.safe_area
    }

    /// The soft keyboard's layout inset at the bottom of the window. A press
    /// that dismisses it keeps the previous inset through release hit testing.
    /// A composer sits at `viewport bottom - max(keyboard, safe_area().bottom)`.
    pub fn keyboard(&self) -> f64 {
        self.keyboard
    }

    /// The pointer is a finger (CSS `pointer: coarse`): show hover-only actions,
    /// use touch-sized targets.
    pub fn coarse_pointer(&self) -> bool {
        self.coarse_pointer
    }

    /// Touch gestures recognised since the last tick (tap, long-press, pan, swipe,
    /// pinch), oldest first. A drawer reads an edge `Swipe`, a nav stack the
    /// left-edge `Pan` for its back-swipe, a zoomable view the `Pinch`.
    pub fn gestures(&self) -> &[crate::types::gesture::Gesture] {
        &self.gestures
    }

    /// Gestures of the touch sequences that landed on widget `id`, oldest first. A
    /// widget registered with `Sense::touch` (`Sense::CLICK.with_touch()`, CSS
    /// `touch-action: none` in a DOM tree) captures every finger of a sequence that
    /// starts on it: its pans, two-finger pinches and pans, long-press drags and
    /// double-taps land here and not in [`Self::gestures`], and they never scroll
    /// what is under it. A tap still clicks it.
    pub fn captured_gestures(&self, id: &WidgetId) -> Vec<crate::types::gesture::Gesture> {
        self.captured_gestures.iter().filter(|(w, _)| w == id).map(|(_, g)| *g).collect()
    }

    /// The widget that owns this tick's captured gestures, if any.
    pub fn touch_capture(&self) -> Option<&WidgetId> {
        self.captured_gestures.first().map(|(w, _)| w)
    }

    /// Last pointer position in window coordinates, if known.
    ///
    /// Raw position: it ignores z-order, so hover drawn from it shows
    /// through drawers, popups and modals painted on top. Prefer
    /// [`Self::pointer_over`]; opt in with [`Self::raw_pointer`].
    #[deprecated(note = "ignores z-order; use pointer_over(id), or raw_pointer() when the raw position is really meant")]
    pub fn pointer(&self) -> Option<(f64, f64)> {
        self.pointer
    }

    /// The raw pointer position, whatever lies on top of it (opt-in, not
    /// z-order safe: never draw hover from it; ask [`Self::pointer_over`]).
    pub fn raw_pointer(&self) -> Option<(f64, f64)> {
        self.pointer
    }

    /// The pointer position when `id` is the one topmost hit target under
    /// it (or one of its `register_child` ancestors), or holds the press of
    /// a drag (pointer capture). `None` when anything — a drawer, popup or
    /// modal on a higher layer, an occluder — covers `id` there. Custom-drawn
    /// areas (terminals, canvases) register one widget and ask this before
    /// showing hover, hit-testing their content or taking a press.
    pub fn pointer_over(&self, id: &WidgetId) -> Option<(f64, f64)> {
        let owns = self.pressed.as_ref() == Some(id) || self.hovered.as_ref() == Some(id) || self.hover_path.contains(id);
        if owns {
            self.pointer
        } else {
            None
        }
    }

    /// This frame's wheel delta (lines) when `id` is the topmost target
    /// under the pointer, else zero. See [`Self::pointer_over`].
    pub fn scroll_over(&self, id: &WidgetId) -> (f64, f64) {
        if self.pointer_over(id).is_some() {
            self.scroll
        } else {
            (0.0, 0.0)
        }
    }

    /// Secondary-button (context menu) release in this frame, window coords.
    pub fn context_click(&self) -> Option<(f64, f64)> {
        self.context
    }

    /// A pointer button is held.
    pub fn button_down(&self) -> bool {
        self.button_down
    }

    /// Where the held press went down (window coords), while a button is held on a
    /// widget. Drags anchor here so the grabbed point stays under the pointer: the first
    /// frame that sees the press may already see the pointer a few pixels further.
    ///
    /// ```
    /// # use uzor_framework::{Spec, VisualView};
    /// # fn drag<S: Spec>(view: &VisualView<S>, id: &uzor::WidgetId, card: (f64, f64)) -> Option<(f64, f64)> {
    /// // Grab offset inside the card, fixed for the whole drag.
    /// let (px, py) = view.pressed_at(id)?;
    /// let grab = (px - card.0, py - card.1);
    /// let (x, y) = view.raw_pointer()?;
    /// Some((x - grab.0, y - grab.1)) // the card's new origin
    /// # }
    /// ```
    pub fn press_origin(&self) -> Option<(f64, f64)> {
        if self.button_down && self.pressed.is_some() {
            self.press_origin
        } else {
            None
        }
    }

    /// [`Self::press_origin`] when `id` holds the press.
    pub fn pressed_at(&self, id: &WidgetId) -> Option<(f64, f64)> {
        if self.is_pressed(id) {
            self.press_origin()
        } else {
            None
        }
    }

    /// The pointer is captured by a widget or an engine.
    pub fn captured(&self) -> bool {
        self.captured
    }

    /// The plain-text selection of a selectable widget (reported through
    /// [`Widgets::selectables`]), to paint its highlight.
    pub fn selection(&self, id: &WidgetId) -> Option<uzor::input::text::TextSelection> {
        self.selections.iter().find_map(|(w, s)| (w == id).then_some(*s))
    }

    /// This overlay is open in the window.
    pub fn overlay_open(&self, id: S::Overlay) -> bool {
        self.open_overlays.contains(&id)
    }

    /// Every open overlay of the window, bottom to top.
    pub fn open_overlays(&self) -> &[S::Overlay] {
        &self.open_overlays
    }
}

/// This frame's pointer, focus, clicks and scroll, without the app's [`Spec`].
/// [`DomBuilder::build`] uses a `dyn` of this so the new work is not copied for
/// every content type.
pub(crate) trait VisualQuery {
    fn is_hovered(&self, id: &WidgetId) -> bool;
    fn is_pressed(&self, id: &WidgetId) -> bool;
    fn is_focused(&self, id: &WidgetId) -> bool;
    fn focus_visible(&self) -> bool;
    fn clicked(&self, id: &WidgetId) -> bool;
    fn clicks(&self) -> &[(WidgetId, u8)];
    fn scroll(&self) -> (f64, f64);
    fn scroll_precise(&self) -> bool;
    fn scroll_touch(&self) -> bool;
    fn captured_gestures(&self, id: &WidgetId) -> Vec<crate::types::gesture::Gesture>;
    fn raw_pointer(&self) -> Option<(f64, f64)>;
    fn pointer_over(&self, id: &WidgetId) -> Option<(f64, f64)>;
    fn scroll_over(&self, id: &WidgetId) -> (f64, f64);
    fn button_down(&self) -> bool;
    fn coarse_pointer(&self) -> bool;
}

impl<S: Spec> VisualQuery for VisualView<S> {
    fn is_hovered(&self, id: &WidgetId) -> bool { VisualView::is_hovered(self, id) }
    fn is_pressed(&self, id: &WidgetId) -> bool { VisualView::is_pressed(self, id) }
    fn is_focused(&self, id: &WidgetId) -> bool { VisualView::is_focused(self, id) }
    fn focus_visible(&self) -> bool { VisualView::focus_visible(self) }
    fn clicked(&self, id: &WidgetId) -> bool { VisualView::clicked(self, id) }
    fn clicks(&self) -> &[(WidgetId, u8)] { VisualView::clicks(self) }
    fn scroll(&self) -> (f64, f64) { VisualView::scroll(self) }
    fn scroll_precise(&self) -> bool { VisualView::scroll_precise(self) }
    fn scroll_touch(&self) -> bool { VisualView::scroll_touch(self) }
    fn captured_gestures(&self, id: &WidgetId) -> Vec<crate::types::gesture::Gesture> { VisualView::captured_gestures(self, id) }
    fn raw_pointer(&self) -> Option<(f64, f64)> { VisualView::raw_pointer(self) }
    fn pointer_over(&self, id: &WidgetId) -> Option<(f64, f64)> { VisualView::pointer_over(self, id) }
    fn scroll_over(&self, id: &WidgetId) -> (f64, f64) { VisualView::scroll_over(self, id) }
    fn button_down(&self) -> bool { VisualView::button_down(self) }
    fn coarse_pointer(&self) -> bool { VisualView::coarse_pointer(self) }
}


/// Widget registration face a hook draws against: the window's coordinator
/// (library L1 `register_*` fns take it), the per-widget typed state store
/// and the layer the hook's widgets register into.
///
/// The coordinator's state-mutating driver methods are deliberately not
/// reachable here (one writer of focus / hover / capture, design §6.3);
/// lib brief L6 makes that mechanical.
pub struct Widgets<'a> {
    /// The window's input coordinator (widget registration only).
    pub coord: &'a mut InputCoordinator,
    /// Per-widget persistent typed state (scroll offsets, expand flags).
    pub states: &'a mut StateRegistry,
    /// Selectable plain text of this frame (select by drag / double / triple click, copy).
    pub selectables: &'a mut crate::Selectables,
    /// The layer this hook's widgets register into (panel-local or the
    /// overlay's own).
    pub layer: LayerId,
}

/// One dock leaf's content hook context (design §6.3).
pub struct PanelCx<'a, S: Spec> {
    /// The window being composed.
    pub window: WindowId,
    /// The leaf being drawn.
    pub leaf: LeafId,
    /// The app's own panel value (the active tab of the leaf).
    pub panel: &'a S::Panel,
    /// The panel's tab index inside the leaf.
    pub index: usize,
    /// Content rect, window-local logical pixels (inside the leaf frame
    /// and its tab strip).
    pub rect: Rect,
    /// Device pixel ratio of the window.
    pub dpr: f64,
    /// Active theme tokens.
    pub tokens: &'a Tokens,
    /// The paint target.
    pub render: &'a mut dyn RenderContext,
    /// Widget registration face.
    pub widgets: Widgets<'a>,
    /// This frame's input truth of the window.
    pub view: &'a VisualView<S>,
    /// Frame clock.
    pub time: FrameTime,
    /// Declared effects out.
    pub out: &'a mut HookOps<S>,
}

/// One open overlay's body hook context (design §6.3); same reach as
/// [`PanelCx`], plus the overlay identity and the body rect the kernel's
/// frame leaves.
pub struct OverlayCx<'a, S: Spec> {
    /// The window being composed.
    pub window: WindowId,
    /// The overlay being drawn.
    pub id: S::Overlay,
    /// Body rect, window-local logical pixels (inside the kernel-drawn
    /// frame).
    pub body: Rect,
    /// Content rect the body may register widgets into (equals `body`).
    pub rect: Rect,
    /// Device pixel ratio of the window.
    pub dpr: f64,
    /// Active theme tokens.
    pub tokens: &'a Tokens,
    /// The paint target.
    pub render: &'a mut dyn RenderContext,
    /// Widget registration face (the overlay's own layer).
    pub widgets: Widgets<'a>,
    /// This frame's input truth of the window.
    pub view: &'a VisualView<S>,
    /// Frame clock.
    pub time: FrameTime,
    /// Declared effects out.
    pub out: &'a mut HookOps<S>,
}
