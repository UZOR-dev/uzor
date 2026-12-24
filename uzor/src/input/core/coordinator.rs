//! Input coordinator for widget event routing and Z-order management
//!
//! This module provides `InputCoordinator` - the central orchestrator that connects
//! platform events to widgets through hit testing, Z-order layering, and event routing.
//!
//! It also provides `ScopedRegion` - a nested input coordinator that handles
//! widgets within a bounded screen region (e.g. a chart panel toolbar) without
//! polluting the global widget namespace.

mod clip;
pub(in crate::input) use clip::Clip;
mod ownership;
pub use ownership::PointerRegistration;

use crate::types::{Rect, WidgetId, CompositeId, AtomicId};
use crate::input::core::sense::Sense;
use crate::input::core::response::WidgetResponse;
use crate::input::core::widget_kind::WidgetKind;
use crate::input::pointer::state::{InputState, MouseButton};
use crate::input::core::widget_state::WidgetInputState;
use crate::input::core::cook::CookState;
use crate::input::text::store::{TextFieldStore, TextFieldConfig, TextAction};

/// Layer ID for z-order management
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LayerId(pub String);

impl LayerId {
    pub fn new(name: &str) -> Self {
        Self(name.to_string())
    }

    /// Main application layer (z=0)
    pub fn main() -> Self {
        Self::new("main")
    }

    /// Modal layer (blocks lower layers)
    pub fn modal() -> Self {
        Self::new("modal")
    }

    /// Popup layer (above modal)
    pub fn popup() -> Self {
        Self::new("popup")
    }

    /// Tooltip layer (highest)
    pub fn tooltip() -> Self {
        Self::new("tooltip")
    }
}

impl From<&str> for LayerId {
    fn from(s: &str) -> Self {
        Self(s.to_string())
    }
}

impl From<String> for LayerId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

/// A read-only view of one widget registered this frame (for tools like the inspector).
#[derive(Clone, Debug)]
pub struct WidgetInfo {
    pub id: WidgetId,
    pub rect: Rect,
    pub kind: WidgetKind,
    pub parent: Option<WidgetId>,
}

/// A registered widget in the coordinator
#[derive(Clone, Debug)]
struct RegisteredWidget {
    id: WidgetId,
    rect: Rect,
    /// Input only. The original rect is kept for editing and responses.
    clip: Clip,
    sense: Sense,
    layer: LayerId,
    /// Widget kind — controls hierarchy semantics and hit-test behaviour.
    kind: WidgetKind,
    /// Parent widget id for child widgets registered via `register_child`.
    parent: Option<WidgetId>,
    /// Cursor declared for this widget (`set_widget_cursor`), overriding its role's default.
    cursor: Option<crate::CursorIcon>,
}

/// A layer in the z-order stack
#[derive(Clone, Debug)]
struct Layer {
    id: LayerId,
    z_order: u32,
    modal: bool, // blocks events to lower layers
    /// If `true`, this layer stays hit-testable even when a modal layer
    /// sits above it (see [`InputCoordinator::push_layer_ex`]). Marks
    /// persistent application chrome — toolbar, sidebar, panel headers —
    /// that must keep responding while a dropdown/popup/modal is open
    /// elsewhere on screen. Defaults to `false` everywhere else.
    chrome: bool,
    /// If `true`, every widget registered on this layer occludes all lower
    /// layers inside its rect, whatever its `Sense` (an opaque drawer,
    /// sheet or popup card: what is painted under it is not reachable).
    opaque: bool,
    /// Bounds of a host-composed surface. Only these layers are strict
    /// barriers above both ordinary chrome and window-local scoped regions.
    surface: Option<Clip>,
}

/// An explicit occluder: inside `rect`, widgets of `layer` registered
/// before it (`below` = the widget count at the time) and every lower
/// layer are unreachable.
#[derive(Clone, Debug)]
struct Occluder {
    layer: LayerId,
    rect: Rect,
    below: usize,
}

/// A scoped input region that manages widgets within a bounded screen area.
///
/// `ScopedRegion` wraps its own `InputCoordinator` and translates parent (screen)
/// coordinates to region-local coordinates before dispatching events. This lets
/// panels such as chart toolbars own their widget namespace without polluting the
/// global coordinator.
///
/// Widget IDs returned from scoped-region operations are prefixed with
/// `"{region_id}:"` so callers can identify which region produced an event.
pub struct ScopedRegion {
    /// Bounding rect in parent (screen) coordinates
    pub rect: Rect,
    /// Child coordinator managing widgets inside this region
    pub coordinator: InputCoordinator,
    /// Unique identifier for this region
    pub id: String,
}

impl ScopedRegion {
    /// Create a new scoped region with the given id and bounding rect.
    pub fn new(id: &str, rect: Rect) -> Self {
        Self {
            rect,
            coordinator: InputCoordinator::new(),
            id: id.to_string(),
        }
    }

    /// Returns `true` if the screen-space point `(x, y)` falls inside this region.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        self.rect.contains(x, y)
    }

    /// Convert a parent (screen) coordinate to region-local coordinates.
    ///
    /// The child coordinator's widgets are registered with local coordinates
    /// (origin at the top-left of the region), so all hit-tests must be done
    /// with local coords.
    pub fn to_local(&self, x: f64, y: f64) -> (f64, f64) {
        (x - self.rect.x, y - self.rect.y)
    }

    /// Build the prefixed widget ID: `"{region_id}:{widget_id}"`.
    pub fn prefix_id(&self, widget_id: &WidgetId) -> WidgetId {
        WidgetId::new(format!("{}:{}", self.id, widget_id.0))
    }
}

/// Central input coordinator — connects platform events to widgets
pub struct InputCoordinator {
    /// Registered widgets for current frame
    widgets: Vec<RegisteredWidget>,
    /// Current registration scope, copied into each widget and cover.
    clip: Clip,
    /// Keep bounded automation samples cheap, even for long scrolled lists.
    #[cfg(feature = "testing")]
    visible_slots: Vec<usize>,
    /// Z-order layers
    layers: Vec<Layer>,
    /// Per-widget interaction state (persists across frames)
    widget_state: WidgetInputState,
    /// Current frame input state
    input: InputState,
    /// Frame counter
    frame: u64,
    /// Nested scoped regions (e.g. chart panel toolbars)
    scoped_regions: Vec<ScopedRegion>,
    /// Text field store — owns text/cursor/selection state for all text fields
    text_fields: TextFieldStore,
    /// Hover snapshot as of the PREVIOUS begin_frame bake — end_frame reads
    /// this as the "was hovered" side of hover_started/hover_ended
    /// transitions (the live persistent snapshot is re-baked at frame start
    /// since 2026-07-28, so the transition baseline needs its own slot).
    hover_prev: Option<WidgetId>,
    /// Layer plain [`Self::register`] calls land on. `None` = main. Set
    /// around a nested render (a panel reused inside a modal) so its
    /// plain registrations join the modal's layer instead of leaking to
    /// the base layer under the modal barrier. Reset every frame.
    default_layer: Option<LayerId>,
    /// Click count, drag arm and pointer grab, fed from each frame's
    /// pointer snapshot in `end_frame`.
    cook: CookState,
    ownership: ownership::Ownership,
    /// `pointer.button_down` of the previous `end_frame`, for press edges.
    cook_prev_down: Option<MouseButton>,
    /// None means the host supplies a single pointer snapshot. Some(None)
    /// means the release was outside a scoped child, even if hover is inside.
    release_position: Option<Option<(f64, f64)>>,
    /// Press origin of a release that ended a drag THIS frame (set by
    /// `feed_cook`, `None` otherwise). A drag-release is not a click for
    /// the text store: it keeps the selection the drag made.
    cook_drag_release: Option<(f64, f64)>,
    /// This frame's `tabindex` values (`set_tab_index`); unset = 0.
    tab_indices: Vec<(WidgetId, i32)>,
    /// Accessible names and checked states declared this frame
    /// ([`Self::set_a11y`]); read by [`Self::a11y_tree`].
    a11y: Vec<(WidgetId, String, Option<bool>, Option<String>)>,
    /// Widgets declared secret or disabled for accessibility this frame
    /// ([`Self::set_a11y_masked`], [`Self::set_a11y_disabled`]).
    a11y_masked: Vec<WidgetId>,
    a11y_disabled: Vec<WidgetId>,
    /// Per-frame corner radius of a widget's focus ring ([`Self::set_focus_radius`]).
    focus_radius: Vec<(WidgetId, f64)>,
    /// This frame's focus trap root (`set_focus_trap`): Tab / Shift+Tab
    /// stay inside its subtree, like focus in a modal `<dialog>`.
    focus_trap: Option<WidgetId>,
    /// This frame's explicit occluders ([`Self::occlude`]).
    occluders: Vec<Occluder>,
}

impl InputCoordinator {
    /// Create new InputCoordinator
    pub fn new() -> Self {
        Self {
            widgets: Vec::new(),
            clip: Clip::Unbounded,
            #[cfg(feature = "testing")]
            visible_slots: Vec::new(),
            layers: vec![Layer {
                id: LayerId::main(),
                z_order: 0,
                modal: false,
                chrome: false,
                opaque: false,
                surface: None,
            }],
            widget_state: WidgetInputState::new(),
            input: InputState::new(),
            frame: 0,
            scoped_regions: Vec::new(),
            text_fields: TextFieldStore::new(),
            hover_prev: None,
            default_layer: None,
            cook: CookState::default(),
            ownership: Default::default(),
            cook_prev_down: None,
            release_position: None,
            cook_drag_release: None,
            tab_indices: Vec::new(),
            a11y: Vec::new(),
            a11y_masked: Vec::new(),
            a11y_disabled: Vec::new(),
            focus_radius: Vec::new(),
            focus_trap: None,
            occluders: Vec::new(),
        }
    }

    /// Override the layer plain [`Self::register`] calls land on (`None`
    /// = back to main). Scope it tightly around a nested render — e.g. a
    /// panel hosted inside a modal — and always reset afterwards.
    pub fn set_default_layer(&mut self, layer: Option<LayerId>) {
        self.default_layer = layer;
    }


    /// Begin a new frame WITHOUT overwriting the current pointer/click state.
    ///
    /// Clears widget registrations, layers, and advances the frame counter, but
    /// does NOT touch `self.input`.  Use this when the pointer state is managed
    /// externally (via `set_cursor_pos` and the host pointer events)
    /// and must not be reset by a stale `InputState` snapshot.
    ///
    /// Scoped-region propagation is skipped because their pointer coords are
    /// derived from `self.input`; callers that use this path are responsible for
    /// calling `set_cursor_pos` before any hit-tests.
    pub fn begin_frame_widgets_only(&mut self) {
        // Same complete-frame hover bake as `begin_frame` (see its comment),
        // at the retained pointer position.
        let hovered = self.pointer_target(self.input.pointer.pos);
        let button_down = self.input.pointer.button_down;
        self.bake_pressed(&hovered, button_down);
        self.widget_state.hover.set_hovered(hovered);

        self.widgets.clear();
        #[cfg(feature = "testing")]
        self.visible_slots.clear();
        self.a11y.clear();
        self.a11y_masked.clear();
        self.a11y_disabled.clear();
        self.focus_radius.clear();
        self.layers.clear();
        self.default_layer = None;
        self.layers.push(Layer {
            id: LayerId::main(),
            z_order: 0,
            modal: false,
            chrome: false,
            opaque: false,
            surface: None,
        });
        self.occluders.clear();
        self.frame += 1;
        self.text_fields.begin_frame();
        self.tab_indices.clear();
        self.focus_trap = None;
    }

    /// Bake this frame's `mouse_pressed` flag and press-origin widget from
    /// `button_down`, shared by [`Self::begin_frame`] and
    /// [`Self::begin_frame_widgets_only`].
    ///
    /// Must run BEFORE `hover.set_hovered` overwrites `hover.hovered` and
    /// reads `hover.mouse_pressed` as its OWN previous value (the value
    /// baked on the last call) to detect the up-to-down transition —
    /// that's the only frame the press can be considered to "start" on
    /// `hovered`. Once the button is released the origin is cleared so a
    /// stale origin never survives into the next press.
    fn bake_pressed(&mut self, hovered: &Option<WidgetId>, button_down: Option<MouseButton>) {
        let was_down = self.widget_state.hover.mouse_pressed;
        let is_down = button_down.is_some();
        if is_down && !was_down {
            self.widget_state.hover.set_press_origin(hovered.clone());
        } else if !is_down {
            self.widget_state.hover.set_press_origin(None);
        }
        self.widget_state.hover.set_pressed(is_down);
    }

    /// Register widget for this frame on the default layer (main unless
    /// overridden via [`Self::set_default_layer`]).
    pub fn register(&mut self, id: impl Into<WidgetId>, rect: Rect, sense: Sense) {
        let layer = self.default_layer.clone().unwrap_or_else(LayerId::main);
        self.register_on_layer(id, rect, sense, &layer);
    }

    /// Register on specific layer
    pub fn register_on_layer(
        &mut self,
        id: impl Into<WidgetId>,
        rect: Rect,
        sense: Sense,
        layer: &LayerId,
    ) {
        self.add_widget(id.into(), WidgetKind::Custom, rect, sense, layer.clone(), None);
    }

    fn registration_clip(&self, layer: &LayerId) -> Clip {
        let surface = self.layers.iter().rev().find(|l| &l.id == layer).and_then(|l| l.surface);
        self.clip.intersect(surface.unwrap_or_default())
    }

    fn add_widget(
        &mut self, id: WidgetId, kind: WidgetKind, rect: Rect, sense: Sense,
        layer: LayerId, parent: Option<(WidgetId, Clip)>,
    ) {
        let mut clip = self.registration_clip(&layer);
        let parent = parent.map(|(id, inherited)| {
            clip = clip.intersect(inherited);
            id
        });
        let widget = RegisteredWidget { id, rect, clip, sense, layer, kind, parent, cursor: None };
        if sense.text {
            if let Some(state) = self.text_fields.field_state_mut(&widget.id) {
                state.hit_clip = match clip {
                    Clip::Unbounded => Clip::Unbounded,
                    _ => clip.within(rect),
                };
            }
        }
        #[cfg(feature = "testing")]
        if widget.visible_rect().is_some() {
            self.visible_slots.push(self.widgets.len());
        }
        self.widgets.push(widget);
    }

    /// Register a composite (parent) widget and return its typed [`CompositeId`].
    ///
    /// The returned `CompositeId` is the only way to call [`Self::register_child`].
    /// This enforces at compile time that only composite widgets can have children.
    ///
    /// `sense` for composites is typically `Sense::NONE` — children handle events.
    /// For `BlackboxPanel`, supply whatever sense flags cover the whole panel area.
    ///
    /// # Panics
    /// Panics if `kind` is not a composite kind.
    pub fn register_composite(
        &mut self,
        id: impl Into<WidgetId>,
        kind: WidgetKind,
        rect: Rect,
        sense: Sense,
        layer: &LayerId,
    ) -> CompositeId {
        assert!(
            kind.is_composite(),
            "register_composite requires composite WidgetKind, got {:?}",
            kind
        );
        let id = id.into();
        self.add_widget(id.clone(), kind, rect, sense, layer.clone(), None);
        CompositeId(id)
    }

    /// Register an atomic child widget under a composite parent.
    ///
    /// `parent` must be a [`CompositeId`] returned by [`Self::register_composite`].
    /// This is enforced at compile time — passing an [`AtomicId`] is a type error.
    ///
    /// The child inherits the layer of its parent. Children must be registered
    /// **after** their parent so that the last-registered-wins hit-test rule
    /// makes children win within their own rects.
    ///
    /// # Panics
    /// - `kind` must be atomic.
    /// - `parent` must already be registered this frame.
    /// - Parent must not be a `BlackboxPanel` (blackbox panels reject children).
    pub fn register_child(
        &mut self,
        parent: &CompositeId,
        child_id: impl Into<WidgetId>,
        kind: WidgetKind,
        rect: Rect,
        sense: Sense,
    ) {
        assert!(
            kind.is_atomic(),
            "register_child requires atomic WidgetKind, got {:?}",
            kind
        );
        let parent_id = &parent.0;
        let (layer, clip) = {
            let pw = self
                .widgets
                .iter()
                .rev()
                .find(|w| w.id == *parent_id)
                .unwrap_or_else(|| {
                    panic!(
                        "register_child: parent {:?} not registered this frame",
                        parent_id
                    )
                });
            assert!(
                pw.kind.allows_children(),
                "register_child: parent {:?} kind {:?} does not allow children",
                parent_id,
                pw.kind
            );
            (pw.layer.clone(), pw.clip)
        };
        // A child may be registered after the parent's closure returned.
        // Inherit the parent's clip, never its layout rectangle.
        self.add_widget(child_id.into(), kind, rect, sense, layer, Some((parent_id.clone(), clip)));
    }

    /// Register a top-level atomic widget without a parent.
    ///
    /// Returns an [`AtomicId`] — a compile-time proof that this widget is a leaf
    /// and cannot be passed to [`Self::register_child`] as a parent.
    ///
    /// Equivalent to `register_on_layer` with an explicit `WidgetKind`.
    ///
    /// # Panics
    /// Panics if `kind` is not atomic.
    pub fn register_atomic(
        &mut self,
        id: impl Into<WidgetId>,
        kind: WidgetKind,
        rect: Rect,
        sense: Sense,
        layer: &LayerId,
    ) -> AtomicId {
        assert!(
            kind.is_atomic(),
            "register_atomic requires atomic WidgetKind, got {:?}",
            kind
        );
        let id = id.into();
        self.add_widget(id.clone(), kind, rect, sense, layer.clone(), None);
        AtomicId(id)
    }

    /// Declare the cursor shown over `id` (registered this frame), overriding the default of
    /// its [`WidgetKind`] role — the CSS `cursor:` of one element.
    pub fn set_widget_cursor(&mut self, id: &WidgetId, icon: crate::CursorIcon) {
        if let Some(w) = self.widgets.iter_mut().rev().find(|w| w.id == *id) {
            w.cursor = Some(icon);
        }
    }

    /// The cursor over `id`: its declared cursor, the I-beam for text fields, else the
    /// default of its role ([`WidgetKind::cursor`]). `None` when `id` is not registered.
    pub fn widget_cursor(&self, id: &WidgetId) -> Option<crate::CursorIcon> {
        let w = self.widgets.iter().rev().find(|w| w.id == *id)?;
        if let Some(c) = w.cursor {
            return Some(c);
        }
        if self.text_fields.field_state(id).is_some() {
            return Some(crate::CursorIcon::Text);
        }
        Some(w.kind.cursor(w.rect))
    }

    /// The cursor at `(x, y)`: the pointer-captured widget's (a splitter keeps its resize
    /// cursor for the whole drag, like `setPointerCapture`), else the topmost widget's under
    /// the modal barrier, else the arrow.
    pub fn cursor_at(&self, x: f64, y: f64) -> crate::CursorIcon {
        let id = match &self.cook.grabbed {
            Some(g) if self.widgets.iter().any(|w| &w.id == g) => Some(g.clone()),
            _ => self.hit_test_now(x, y),
        };
        id.and_then(|id| self.widget_cursor(&id)).unwrap_or_default()
    }

    /// Returns the `WidgetKind` of a registered widget (current frame only).
    pub fn widget_kind(&self, id: &WidgetId) -> Option<WidgetKind> {
        self.widgets.iter().rev().find(|w| w.id == *id).map(|w| w.kind)
    }

    /// Returns the `Sense` of a registered widget (current frame only).
    pub fn widget_sense(&self, id: &WidgetId) -> Option<Sense> {
        self.widgets.iter().rev().find(|w| w.id == *id).map(|w| w.sense)
    }

    /// Current pointer position in screen coordinates, if any cursor
    /// data has been received this frame.
    /// Read-only access to the current frame's `InputState`.
    /// Used by builder helpers that need to inspect `pointer.clicked` /
    /// `pointer.pos` without going through `begin_frame` again.
    pub fn input_state(&self) -> &InputState {
        &self.input
    }

    pub fn pointer_pos(&self) -> Option<(f64, f64)> {
        self.input.pointer.pos
    }


    /// Debug accessor — current cursor position from internal input state.
    pub fn input_pos(&self) -> Option<(f64, f64)> {
        self.input.pointer.pos
    }

    /// Debug accessor — number of registered widgets in the current frame.
    pub fn widgets_count(&self) -> usize {
        self.widgets.len()
    }

    /// Returns the parent `WidgetId` of a child widget, if any.
    pub fn widget_parent(&self, id: &WidgetId) -> Option<WidgetId> {
        self.widgets.iter().rev().find(|w| w.id == *id).and_then(|w| w.parent.clone())
    }

    /// The DOM propagation path of `id`, root first, `id` last — the chain
    /// `register_child` parents built (see [`super::events`]).
    pub fn path_of(&self, id: &WidgetId) -> Vec<WidgetId> {
        super::events::propagation_path(id, |w| self.widget_parent(w))
    }

    /// The hovered widget and its ancestors, root first (empty when nothing
    /// is hovered) — the set CSS `:hover` matches.
    pub fn hover_path(&self) -> Vec<WidgetId> {
        self.hovered_widget().map(|h| self.path_of(h)).unwrap_or_default()
    }

    /// `id` is hovered or contains the hovered widget (CSS `:hover` on a
    /// parent, `:hover-within`).
    pub fn is_hover_within(&self, id: &WidgetId) -> bool {
        self.hover_path().contains(id)
    }


    /// Push a new layer with an explicit `chrome` flag.
    ///
    /// A `chrome` layer stays hit-testable even when a modal layer sits
    /// above it — use this for persistent application UI (toolbar, sidebar,
    /// panel headers) that must keep responding while a dropdown, popup, or
    /// modal is open elsewhere on screen. Non-chrome layers underneath an
    /// active modal stay blocked exactly as [`Self::push_layer`] today.
    pub fn push_layer_ex(&mut self, id: LayerId, z_order: u32, modal: bool, chrome: bool) {
        self.layers.push(Layer { id, z_order, modal, chrome, opaque: false, surface: None });
    }

    /// Register the next surface in paint order, above the host's layers.
    /// Plain registrations use this layer for the duration of the callback.
    /// A blank part of the surface blocks the layers below it. A modal also
    /// shields the entire background, including chrome and scoped regions.
    /// Pass no bounds for a painted, input-transparent layer.
    pub fn with_surface_layer<R>(
        &mut self, id: LayerId, bounds: Option<Rect>, modal: bool,
        register: impl FnOnce(&mut Self, &LayerId) -> R,
    ) -> R {
        if let Some(rect) = bounds {
            let z = self.layers.iter().map(|l| l.z_order).max().unwrap_or(0).saturating_add(1);
            self.layers.push(Layer {
                id: id.clone(), z_order: z, modal, chrome: false, opaque: true, surface: Some(self.clip.within(rect)),
            });
        }
        let previous = self.default_layer.replace(id.clone());
        let result = if bounds.is_some() {
            register(self, &id)
        } else {
            // A paint-only surface must not supply automation targets.
            self.with_clip(Rect::default(), |c| register(c, &id))
        };
        self.default_layer = previous;
        result
    }

    fn surface_at(&self, x: f64, y: f64) -> Option<&Layer> {
        self.layers.iter().rev().find(|l| l.surface.is_some_and(|r| l.modal || r.contains(x, y)))
    }

    fn covers_regions(&self, x: f64, y: f64) -> bool {
        self.surface_at(x, y).is_some() || self.occluders.iter().any(|o| o.rect.contains(x, y))
    }

    /// Push an opaque layer: each widget registered on it occludes every
    /// lower layer inside its rect, whatever its `Sense` (drawers, sheets,
    /// popup cards painted over other content). Hover on what it covers
    /// clears with the next bake.
    pub fn push_layer_opaque(&mut self, id: LayerId, z_order: u32) {
        self.layers.push(Layer { id, z_order, modal: false, chrome: false, opaque: true, surface: None });
    }

    /// Mark an already pushed layer opaque (or not); see [`Self::push_layer_opaque`].
    pub fn set_layer_opaque(&mut self, id: &LayerId, opaque: bool) {
        for l in self.layers.iter_mut().filter(|l| &l.id == id) {
            l.opaque = opaque;
        }
    }

    /// Block input under `rect`: widgets of `layer` registered BEFORE this
    /// call and every lower layer stop being hit there (hover, press, wheel,
    /// cursor). Use it for a surface painted over earlier content on the
    /// same layer (a drawer over the base view); widgets registered after
    /// it, on top, stay reachable.
    pub fn occlude(&mut self, rect: Rect, layer: &LayerId) {
        if let Some(rect) = self.registration_clip(layer).visible(rect) {
            self.occluders.push(Occluder { layer: layer.clone(), rect, below: self.widgets.len() });
        }
    }

    /// [`Self::occlude`] on the default layer.
    pub fn occlude_default(&mut self, rect: Rect) {
        let layer = self.default_layer.clone().unwrap_or_else(LayerId::main);
        self.occlude(rect, &layer);
    }

    /// `id` is the one topmost hit target at `(x, y)` (z-order, modal,
    /// opaque layers and occluders applied; sense-agnostic). The question a
    /// custom-drawn area asks before it shows hover at a raw position.
    pub fn is_topmost_at(&self, id: &WidgetId, x: f64, y: f64) -> bool {
        self.hit_test_now(x, y).as_ref() == Some(id)
    }

    /// The pointer position when `id` owns it: `id` is the topmost hit
    /// under the pointer, or holds the pointer grab of a drag (capture).
    /// `None` when something else covers `id` there.
    pub fn pointer_over(&self, id: &WidgetId) -> Option<(f64, f64)> {
        let p = self.input.pointer.pos?;
        if self.cook.grabbed.as_ref() == Some(id) || self.is_topmost_at(id, p.0, p.1) {
            Some(p)
        } else {
            None
        }
    }


    // -------------------------------------------------------------------------
    // Scoped-region management
    // -------------------------------------------------------------------------

    /// Register a scoped region and return a mutable reference to its child
    /// `InputCoordinator` so the caller can immediately register widgets on it.
    ///
    /// If a region with the same `id` already exists its coordinator is reused
    /// (and its bounding rect is updated), so persistent widget state is kept
    /// across frames.
    ///
    /// # Example
    /// ```ignore
    /// let child = coord.push_scoped_region("chart_toolbar", toolbar_rect);
    /// child.register("btn_zoom_in", zoom_btn_rect, Sense::CLICK);
    /// ```
    pub fn push_scoped_region(&mut self, id: &str, rect: Rect) -> &mut InputCoordinator {
        let index = self.scoped_regions.iter().position(|r| r.id == id).unwrap_or_else(|| {
            self.scoped_regions.push(ScopedRegion::new(id, rect));
            self.scoped_regions.len() - 1
        });
        let region = &mut self.scoped_regions[index];
        region.rect = rect;
        region.coordinator.clip = self.clip.in_region(rect);
        &mut region.coordinator
    }

    /// Remove a scoped region by id.  A no-op if no region with that id exists.
    pub fn remove_scoped_region(&mut self, id: &str) {
        self.scoped_regions.retain(|r| r.id != id);
    }

    /// Return an immutable reference to a scoped region by id.
    pub fn scoped_region(&self, id: &str) -> Option<&ScopedRegion> {
        self.scoped_regions.iter().find(|r| r.id == id)
    }

    /// Return a mutable reference to a scoped region's child coordinator by id.
    pub fn scoped_region_coordinator_mut(&mut self, id: &str) -> Option<&mut InputCoordinator> {
        let region = self.scoped_regions.iter_mut().find(|r| r.id == id)?;
        region.coordinator.clip = self.clip.in_region(region.rect);
        Some(&mut region.coordinator)
    }


    /// Feed this frame's pointer snapshot into the cook state. A press and
    /// its release inside one frame (`clicked` set, button already up)
    /// count as both edges.
    ///
    /// Multi-click needs `InputState::time` (monotonic seconds) stamped by
    /// the host; while it is `0.0` every press counts as a single click, so
    /// an unstamped host never reports a spurious double click.
    fn feed_cook(&mut self, pos: Option<(f64, f64)>) {
        self.cook_drag_release = None;
        let now = self.input.time;
        let down = self.input.pointer.button_down;
        let clicked = self.input.pointer.clicked;
        if let Some((x, y)) = pos {
            let pressed_now = match (down, clicked) {
                (Some(button), _) | (None, Some(button)) if self.cook_prev_down.is_none() => Some(button),
                _ => None,
            };
            match pressed_now {
                Some(button) => {
                    let (px, py) = self.input.pointer.pressed_at.unwrap_or((x, y));
                    self.cook.press(px, py, button, now);
                    if (px, py) != (x, y) { self.cook.motion(x, y); }
                    if now <= 0.0 {
                        self.cook.click_count = 1;
                    }
                }
                None => {
                    self.cook.motion(x, y);
                }
            }
            if let (None, Some(button)) = (down, clicked) {
                let origin = self.cook.press_origin.map(|o| (o.x, o.y));
                if self.cook.release(x, y, button, now) {
                    self.cook_drag_release = origin;
                }
            }
        }
        self.cook_prev_down = down;
    }

    /// Record the release location after begin_frame when a later move or
    /// leave was coalesced into the same frame. Keep the latest live hover.
    pub fn set_release_position(&mut self, pos: Option<(f64, f64)>) {
        if self.input.pointer.clicked.is_none() { return; }
        self.release_position = Some(pos);
        for region in &mut self.scoped_regions {
            let local = pos.filter(|&(x,y)| region.rect.contains(x,y))
                .map(|(x,y)| region.to_local(x,y));
            region.coordinator.set_release_position(local);
        }
    }

    /// The widget pointer input goes to at `pos`: the grabbing widget while
    /// a grab is held and that widget is registered, else the topmost hit.
    fn pointer_target(&self, pos: Option<(f64, f64)>) -> Option<WidgetId> {
        if let Some(grabbed) = &self.cook.grabbed {
            if self.widgets.iter().any(|w| &w.id == grabbed) {
                return Some(grabbed.clone());
            }
        }
        pos.and_then(|(mx, my)| self.hit_test_at(mx, my).map(|w| w.id.clone()))
    }

    /// Click count, drag arm and grab state as of the last `end_frame`.
    pub fn cook_state(&self) -> &CookState {
        &self.cook
    }



    /// Hit test at point (Z-order aware)
    fn hit_test_at(&self, x: f64, y: f64) -> Option<&RegisteredWidget> {
        // Topmost widget at point, regardless of sense.
        self.hit_test_at_filtered(x, y, &|_| true)
    }

    fn hit_in_layer(
        &self, layer: &Layer, x: f64, y: f64, filter: &dyn Fn(&Sense) -> bool,
    ) -> (Option<&RegisteredWidget>, bool) {
        // Occluders of this layer at the point: widgets registered
        // before the highest one are covered, and so is every lower
        // layer.
        let floor = self
            .occluders
            .iter()
            .filter(|o| o.layer == layer.id && o.rect.contains(x, y))
            .map(|o| o.below)
            .max();

        // Walk widgets in this layer in REVERSE registration order
        // (last-registered = on top) and return the first one that
        // contains the point AND satisfies the sense filter.
        let matched = self
            .widgets
            .iter()
            .enumerate()
            .rev()
            .take_while(|(i, _)| floor.map_or(true, |f| *i >= f))
            .map(|(_, w)| w)
            .find(|w| {
                w.layer == layer.id
                    && w.contains(x, y)
                    && filter(&w.sense)
            });
        (matched, floor.is_some())
    }

    /// Hit-test at `(x, y)` returning the TOPMOST widget that satisfies
    /// `filter` (instead of returning the topmost widget unconditionally
    /// then post-filtering, which would miss valid widgets sitting *below*
    /// a non-matching topmost one within the same layer).
    fn hit_test_at_filtered(
        &self,
        x: f64,
        y: f64,
        filter: &dyn Fn(&Sense) -> bool,
    ) -> Option<&RegisteredWidget> {
        // A composed surface owns its entire rectangle, even where there
        // is no matching widget. Its children are clipped to that rectangle.
        if let Some(layer) = self.surface_at(x, y) {
            if !layer.surface?.contains(x, y) {
                return None;
            }
            return self.hit_in_layer(layer, x, y, filter).0;
        }
        // Sort layers by z-order (highest first)
        let mut sorted_layers = self.layers.clone();
        crate::sort::sort_by(&mut sorted_layers, |a, b| b.z_order.cmp(&a.z_order));

        // Once a modal layer has been crossed with no match, only layers
        // flagged `chrome` remain reachable for the rest of the scan —
        // everything else sits behind the modal barrier and is skipped
        // outright (not even hit-tested).
        let mut behind_modal = false;

        for layer in &sorted_layers {
            if layer.surface.is_some() {
                continue;
            }
            if behind_modal && !layer.chrome {
                continue;
            }

            let (matched, blocked) = self.hit_in_layer(layer, x, y, filter);
            if matched.is_some() {
                return matched;
            }

            // If this layer is modal, it blocks all lower non-chrome
            // layers regardless of whether anything was hit on it. Modals
            // create a barrier — events on/around the modal must not bleed
            // through to lower layers, except layers explicitly marked
            // `chrome` (e.g. toolbar/sidebar), which stay reachable
            // underneath any modal.
            if layer.modal {
                behind_modal = true;
                continue;
            }
            // An occluder or an opaque layer's widget at the point ends the
            // scan: nothing below is reachable here.
            if blocked
                || (layer.opaque
                    && self.widgets.iter().any(|w| w.layer == layer.id && w.contains(x, y)))
            {
                return None;
            }
        }
        None
    }

    /// Check if widget is hovered.
    ///
    /// Widget IDs from scoped regions must be prefixed (e.g. `"chart:btn_zoom"`).
    /// Unprefixed IDs are checked against the global coordinator only.
    pub fn is_hovered(&self, id: &WidgetId) -> bool {
        // Parse region prefix: "region_id:widget_id"
        if let Some(colon_pos) = id.0.find(':') {
            let region_id = &id.0[..colon_pos];
            let widget_part = &id.0[colon_pos + 1..];
            if let Some(region) = self.scoped_regions.iter().find(|r| r.id == region_id) {
                return region.coordinator.is_hovered(&WidgetId::new(widget_part));
            }
        }
        self.widget_state.hover.is_hovered(id) && self.hover_in_clip(id)
    }

    // Hover is baked from the previous complete frame. A viewport that
    // just scrolled away must also clear the old hover during this build.
    fn hover_in_clip(&self, id: &WidgetId) -> bool {
        if self.cook.grabbed.as_ref() == Some(id) { return true; }
        self.widgets.iter().rev().find(|w| &w.id == id).is_none_or(|w| {
            matches!(w.clip, Clip::Unbounded) || self.input.pointer.pos.is_some_and(|(x, y)| w.contains(x, y))
        })
    }

    /// Check if widget is focused
    pub fn is_focused(&self, id: &WidgetId) -> bool {
        self.widget_state.focus.is_focused(id)
    }

    /// Check if widget is being dragged
    pub fn is_dragging(&self, id: &WidgetId) -> bool {
        self.widget_state.drag.is_dragging(id)
    }

    /// Get the currently hovered widget.
    ///
    /// Checks scoped regions in reverse registration order before the global
    /// coordinator.  Returns the global hovered widget if no scoped region has
    /// a hovered widget.
    ///
    /// Note: the returned reference points into the child coordinator's state
    /// for scoped-region widgets.  The ID will **not** carry the region prefix
    /// from this method; use `is_hovered` with the prefixed ID for reliable
    /// cross-region checks.
    pub fn hovered_widget(&self) -> Option<&WidgetId> {
        // Check scoped regions (last = top-most).
        for region in self.scoped_regions.iter().rev() {
            if let Some(hovered) = region.coordinator.hovered_widget() {
                return Some(hovered);
            }
        }
        self.widget_state.hover.hovered.as_ref().filter(|id| self.hover_in_clip(id))
    }

    /// Returns the z_order of the layer that the currently hovered widget belongs to.
    ///
    /// Returns `None` if no widget is hovered (e.g. the cursor is over the chart
    /// canvas, which is not registered as a widget).
    pub fn hovered_widget_z_order(&self) -> Option<u32> {
        let (mx, my) = self.input.pointer.pos?;
        let widget = self.hit_test_at(mx, my)?;
        self.layers.iter()
            .find(|l| l.id == widget.layer)
            .map(|l| l.z_order)
    }

    /// Returns the `LayerId` of the currently hovered widget's layer.
    ///
    /// Returns `None` if no widget is hovered.
    pub fn hovered_widget_layer_id(&self) -> Option<LayerId> {
        let (mx, my) = self.input.pointer.pos?;
        let widget = self.hit_test_at(mx, my)?;
        Some(widget.layer.clone())
    }

    /// Returns `true` if the cursor is over any registered UI widget.
    ///
    /// Because the chart canvas is **not** registered as a widget, this method
    /// returns `false` when the cursor is over chart canvas and `true` when it
    /// is over any UI element (button, panel, modal, etc.).  This provides a
    /// single, authoritative check instead of many hardcoded widget-id tests.
    ///
    /// `BlackboxPanel` widgets are treated as canvas-like areas: the coordinator
    /// does not recurse into them, and hovering one returns `false` so that the
    /// blackbox's own internal input system can handle events without conflict.
    pub fn is_over_ui(&self) -> bool {
        match self.hovered_widget() {
            Some(id) => {
                let kind = self.widgets.iter().rev()
                    .find(|w| w.id == *id)
                    .map(|w| w.kind);
                match kind {
                    Some(k) => !k.is_blackbox(),
                    // Widget not found in current-frame list (came from a scoped
                    // region's persistent state) — safe to treat as UI.
                    None => true,
                }
            }
            None => false,
        }
    }

    /// Hit-test the CURRENTLY registered widgets at `(x, y)` and return the
    /// topmost widget id (Z-order + modal-blocking aware, scoped-region aware),
    /// regardless of `Sense`.
    ///
    /// Unlike [`hovered_widget`], this is a LIVE query: it runs the hit-test
    /// against the current `widgets`/`layers` accumulation instead of returning
    /// the snapshot baked by the last [`end_frame`]. Pure read — it does not
    /// mutate hover state or dispatch responses. Call it on a pointer event to
    /// resolve hover synchronously with the cursor, without the one-frame lag of
    /// the `end_frame` snapshot.
    pub fn hit_test_now(&self, x: f64, y: f64) -> Option<WidgetId> {
        self.hit_test_with_sense(x, y, &|_| true)
    }

    /// Hit only a specific current surface. An uncomposed or replaced
    /// surface cannot return a widget from the previous host frame.
    pub fn hit_surface(&self, id: &LayerId, x: f64, y: f64) -> Option<WidgetId> {
        if &self.surface_at(x, y)?.id != id {
            return None;
        }
        self.hit_test_at(x, y).map(|w| w.id.clone())
    }

    /// The widget that takes a finger landing at `(x, y)` whole: the topmost widget
    /// there (sense-agnostic, modal-barrier aware, like [`Self::hit_test_now`]) when
    /// it was registered with [`Sense::touch`](crate::input::Sense) (`with_touch()`).
    /// A touch host hands such a contact to the widget as gestures (pan, pinch,
    /// long-press, double-tap) instead of turning its motion into scrolling. A
    /// widget registered above it (a button over a chart) keeps the ordinary
    /// tap / scroll behaviour.
    pub fn touch_capture_at(&self, x: f64, y: f64) -> Option<WidgetId> {
        self.pointer_registration_at(x, y)?.touch_capture()
    }

    /// Live z-order probe: the LAYER z_order of the topmost widget at
    /// `(x, y)` (sense-agnostic, modal-barrier aware), `None` when nothing
    /// is hit. The central occlusion primitive for hosts that must
    /// suppress canvas-level affordances (crosshair, hover glow, tooltips)
    /// under popups/modals — compare against the host's popup threshold
    /// instead of hand-checking individual modal rects.
    pub fn topmost_layer_z_at(&self, x: f64, y: f64) -> Option<u32> {
        let widget = self.hit_test_at(x, y)?;
        self.layers.iter().find(|l| l.id == widget.layer).map(|l| l.z_order)
    }

    /// Live equivalent of [`is_over_ui`]: returns `true` if `(x, y)` is over any
    /// registered non-blackbox UI widget, hit-tested against the current
    /// `widgets` accumulation (not the `end_frame` snapshot). Use on a pointer
    /// event so the cursor-type resolver reflects the true topmost layer under
    /// the pointer with zero frame lag.
    pub fn is_over_ui_now(&self, x: f64, y: f64) -> bool {
        match self.hit_test_now(x, y) {
            Some(id) => {
                let kind = self.widgets.iter().rev()
                    .find(|w| w.id == id)
                    .map(|w| w.kind);
                match kind {
                    Some(k) => !k.is_blackbox(),
                    None => true,
                }
            }
            None => false,
        }
    }

    /// Get focused widget
    pub fn focused_widget(&self) -> Option<&WidgetId> {
        self.widget_state.focus.focused.as_ref()
    }

    /// Borrow visible IDs and clipped bounds in registration order. This is
    /// the same geometry used by agent selectors and [Self::widget_snapshot].
    #[cfg(feature = "testing")]
    pub fn widget_bounds(&self) -> impl ExactSizeIterator<Item = (&WidgetId, Rect)> {
        self.visible_slots.iter().map(|&slot| {
            let w = &self.widgets[slot];
            (&w.id, w.visible_rect().expect("visible registration"))
        })
    }

    /// Visible targets in registration order, including widgets without an
    /// accessibility role. A selector may safely aim at the clipped bounds.
    pub fn widget_snapshot(&self) -> Vec<WidgetInfo> {
        self.widgets.iter().filter_map(|w| {
            let rect = w.visible_rect()?;
            Some(WidgetInfo { id: w.id.clone(), rect, kind: w.kind, parent: w.parent.clone() })
        }).collect()
    }

    /// Declare a widget's accessible name (its visible label, or what an icon
    /// means) and, for switches and checkboxes, its checked state. Per frame,
    /// like registration.
    pub fn set_a11y(&mut self, id: &WidgetId, name: impl Into<String>, checked: Option<bool>) {
        self.a11y.push((id.clone(), name.into(), checked, None));
    }

    /// Supply the current value of a custom control. Registered text fields
    /// retain their own values and masking always takes precedence.
    pub fn set_a11y_value(&mut self, id: &WidgetId, name: impl Into<String>, checked: Option<bool>, value: String) {
        self.a11y.push((id.clone(), name.into(), checked, Some(value)));
    }

    /// Declare `id`'s value secret (a token or password drawn in clear or as
    /// bullets): the accessibility tree reports bullets instead of its text.
    /// Per frame, like registration.
    pub fn set_a11y_masked(&mut self, id: &WidgetId) {
        self.a11y_masked.push(id.clone());
    }

    /// Declare `id` disabled for accessibility (drawn but not actionable).
    /// Per frame, like registration.
    pub fn set_a11y_disabled(&mut self, id: &WidgetId) {
        self.a11y_disabled.push(id.clone());
    }

    /// Declare the corner radius of `id`'s focus ring, like CSS `border-radius`
    /// shaping `outline`: a round button passes half its size. Per frame, like
    /// registration; widgets that declare nothing get a square ring.
    pub fn set_focus_radius(&mut self, id: &WidgetId, radius: f64) {
        self.focus_radius.push((id.clone(), radius));
    }

    /// The focus-ring corner radius declared for `id` this frame (0 = square).
    pub fn focus_radius(&self, id: &WidgetId) -> f64 {
        self.focus_radius.iter().rev().find(|f| &f.0 == id).map_or(0.0, |f| f.1)
    }

    /// This frame's accessibility tree: one node per visible widget whose
    /// kind has a role (text fields are text inputs), in registration order,
    /// with the declared name, checked state, focus and parent links.
    pub fn a11y_tree(&self) -> crate::a11y::A11yTree {
        use crate::a11y::{A11yNode, A11yRole, A11yTree};
        let mut t = A11yTree::new();
        let focus = self.focused_widget();
        for (i, w) in self.widgets.iter().enumerate() {
            let Some(bounds) = w.visible_rect() else { continue };
            let role = if w.sense.text { Some(A11yRole::TextInput) } else { A11yRole::for_kind(w.kind) };
            let Some(role) = role else { continue };
            if self.widgets[i + 1..].iter().any(|o| o.id == w.id && o.visible_rect().is_some()) {
                continue;
            }
            let mut n = A11yNode::new(w.id.clone(), role, "", bounds).with_focused(focus == Some(&w.id));
            n.kind = Some(w.kind);
            if let Some((_, name, checked, value)) = self.a11y.iter().rev().find(|a| a.0 == w.id) {
                n.name = name.clone();
                n.checked = *checked;
                if !self.a11y_masked.contains(&w.id) { n.value = value.clone(); }
            }
            n.disabled = self.a11y_disabled.contains(&w.id);
            if let Some(st) = self.text_fields().field_state(&w.id) {
                n.masked = st.config.masked || self.a11y_masked.contains(&w.id);
                n.value = Some(if n.masked { "\u{2022}".repeat(st.text.chars().count()) } else { st.text.clone() });
            } else {
                n.masked = self.a11y_masked.contains(&w.id);
            }
            n.children = self.widgets.iter()
                .filter(|c| c.parent.as_ref() == Some(&w.id) && c.visible_rect().is_some())
                .map(|c| c.id.clone()).collect();
            t.push(n);
        }
        t
    }

    /// Original layout bounds, including any parts outside the viewport.
    /// Use [Self::widget_visible_rect] for a spatial action.
    pub fn widget_rect(&self, id: &WidgetId) -> Option<Rect> {
        self.widgets.iter().find(|w| &w.id == id).map(|w| w.rect)
    }

    /// Query the interaction state of a widget by id.
    ///
    /// Returns [`WidgetState::Pressed`] when the widget is hovered, the mouse
    /// button is held, AND the press originated on this exact widget (see
    /// [`crate::input::core::widget_state::HoverState::press_origin`]) —
    /// dragging a held button in from a different widget does not make this
    /// widget report `Pressed`. Returns [`WidgetState::Hovered`] when hovered
    /// without qualifying as pressed, and [`WidgetState::Normal`] otherwise.
    ///
    /// This is the canonical way to read button state — no string comparison or
    /// manual `l1_btn_hovered`/`l1_btn_pressed` fields needed in caller code.
    pub fn widget_state(&self, id: &WidgetId) -> crate::types::WidgetState {
        use crate::types::WidgetState;
        let hovered = self.is_hovered(id);
        let pressed = self.widget_state.hover.mouse_pressed
            && self.widget_state.hover.is_press_origin(id);
        if hovered && pressed {
            WidgetState::Pressed
        } else if hovered {
            WidgetState::Hovered
        } else {
            WidgetState::Normal
        }
    }



    /// Register a widget as a text field on the widget's own layer — the
    /// layer plain [`Self::register`] calls land on (main unless overridden
    /// via [`Self::set_default_layer`]).
    ///
    /// Registers with `Sense::TEXT_INPUT` and stores the text field config.
    /// Mirrors [`Self::register`]'s own layer resolution exactly; a text
    /// field registered while [`Self::set_default_layer`] scopes a nested
    /// render (a modal/popup/dropdown body) lands on THAT layer, not
    /// unconditionally on main — landing on main under an active modal
    /// layer put the field behind the modal's own hit-test barrier, so a
    /// click inside it was silently swallowed.
    pub fn register_text_field(&mut self, id: impl Into<WidgetId>, rect: Rect, config: TextFieldConfig) {
        let id = id.into();
        let layer = self.default_layer.clone().unwrap_or_else(LayerId::main);
        self.text_fields.register(id.clone(), config);
        self.register_on_layer(id, rect, Sense::TEXT_INPUT, &layer);
    }

    /// Unregister a widget's text field state (if any).
    pub fn unregister(&mut self, id: &WidgetId) {
        self.text_fields.unregister(id);
    }

    /// Focus a text field and sync widget focus.
    ///
    /// Returns `true` if the field exists and focus was applied.
    pub fn focus_text_field(&mut self, id: &WidgetId) -> bool {
        if self.text_fields.focus(id.clone()) {
            self.widget_state.focus.set_focus(id.clone());
            true
        } else {
            false
        }
    }



    /// Read-only access to the text field store.
    pub fn text_fields(&self) -> &TextFieldStore {
        &self.text_fields
    }

    /// Mutable access to the text field store.
    pub fn text_fields_mut(&mut self) -> &mut TextFieldStore {
        &mut self.text_fields
    }

    /// Ids of the widgets registered this frame that want keyboard focus,
    /// in `tabindex` order (negative ones last); `layer` restricts the listing to one layer,
    /// `None` lists every layer.
    ///
    /// Read-only. The framework's compose phase uses it to refresh a focus
    /// scope's member list once the scope owner's body has been composed
    /// and its widgets are known (registration order is the tab order).
    pub fn focusable_ids(&self, layer: Option<&LayerId>) -> Vec<WidgetId> {
        self.sequential(true, |w| layer.is_none_or(|l| &w.layer == l))
    }

    /// Set `id`'s `tabindex` for this frame (reset every frame). As in the
    /// DOM: positive values come first, ascending, ties in registration
    /// order; then 0 (the default) in registration order; a negative value
    /// keeps the widget focusable by pointer or `FocusOp::Set` but takes it
    /// out of Tab / Shift+Tab.
    pub fn set_tab_index(&mut self, id: &WidgetId, index: i32) {
        match self.tab_indices.iter_mut().find(|(w, _)| w == id) {
            Some(e) => e.1 = index,
            None => self.tab_indices.push((id.clone(), index)),
        }
    }

    /// `id`'s `tabindex` this frame (0 when unset).
    pub fn tab_index(&self, id: &WidgetId) -> i32 {
        self.tab_indices.iter().find(|(w, _)| w == id).map_or(0, |e| e.1)
    }

    /// Trap Tab / Shift+Tab inside `root`'s subtree this frame (reset every
    /// frame; `None` lifts it): the modal `<dialog>` behaviour. A focus
    /// outside the trap moves to the trap's first (Tab) or last (Shift+Tab)
    /// stop on the next cycle.
    pub fn set_focus_trap(&mut self, root: Option<&WidgetId>) {
        self.focus_trap = root.cloned();
    }

    /// The trap root set this frame.
    pub fn focus_trap(&self) -> Option<&WidgetId> {
        self.focus_trap.as_ref()
    }

    /// Attach `id` (registered this frame, by any `register_*` call) under
    /// `parent` in the propagation tree: its event and focus paths, and the
    /// focus trap, then see it inside `parent`. Hit-testing is unchanged.
    /// A no-op when `id` is not registered or would become its own ancestor.
    pub fn set_widget_parent(&mut self, id: &WidgetId, parent: &WidgetId) {
        if id == parent || self.path_of(parent).contains(id) {
            return;
        }
        if let Some(w) = self.widgets.iter_mut().rev().find(|w| w.id == *id) {
            w.parent = Some(parent.clone());
        }
    }

    /// The sequential focus order (Tab order) this frame: focus-wanting
    /// widgets in `tabindex` order, inside the focus trap when one is set.
    pub fn tab_order(&self) -> Vec<WidgetId> {
        match &self.focus_trap {
            Some(root) => self.sequential(false, |w| w.id == *root || self.path_of(&w.id).contains(root)),
            None => self.sequential(false, |_| true),
        }
    }

    /// Focus-wanting widgets passing `keep`, in `tabindex` order; negative
    /// ones last (registration order) with `negative`, dropped without.
    fn sequential(&self, negative: bool, keep: impl Fn(&RegisteredWidget) -> bool) -> Vec<WidgetId> {
        let mut seen: Vec<&WidgetId> = Vec::new();
        let mut v: Vec<(i64, WidgetId)> = Vec::new();
        for w in self.widgets.iter().filter(|w| w.sense.focus && w.visible_rect().is_some() && keep(w)) {
            if seen.contains(&&w.id) {
                continue;
            }
            seen.push(&w.id);
            let t = self.tab_index(&w.id);
            let key = match t {
                1.. => t as i64,
                0 => i64::from(i32::MAX) + 1,
                _ if negative => i64::from(i32::MAX) + 2,
                _ => continue,
            };
            v.push((key, w.id.clone()));
        }
        crate::sort::sort_by_key(&mut v, |e| e.0);
        v.into_iter().map(|e| e.1).collect()
    }

    fn focus_step(&mut self, forward: bool) {
        let order = self.tab_order();
        let n = order.len();
        if n == 0 {
            return;
        }
        let at = self.widget_state.focus.focused.as_ref().and_then(|f| order.iter().position(|w| w == f));
        let next = match (at, forward) {
            (Some(i), true) => (i + 1) % n,
            (None, true) => 0,
            (Some(i), false) => (i + n - 1) % n,
            (None, false) => n - 1,
        };
        self.widget_state.focus.set_focus(order[next].clone());
    }



    /// Internal: hit-test at `(x, y)` with scoped-region + modal logic, filtered by sense.
    ///
    /// When no modal layer is active, scoped regions are checked in reverse
    /// registration order (last = top) and take priority over the global
    /// coordinator — unchanged from before.
    ///
    /// When a modal layer IS active, the global, modal-barrier-aware
    /// [`Self::hit_test_at_filtered`] is tried first. It already knows how
    /// to let a hit on the modal layer itself, on a layer above it, or on a
    /// `chrome`-flagged layer beneath it through, and blocks everything
    /// else — so any `Some` it returns is authoritative and wins over a
    /// scoped region. Only when it returns `None` are scoped regions still
    /// tried, as a fallback, so chrome panels implemented as regions (e.g. a
    /// chart toolbar pushed via [`Self::push_scoped_region`]) keep
    /// responding while a dropdown/popup/modal is open elsewhere, instead of
    /// freezing wholesale. `ScopedRegion` itself carries no z-order (just
    /// `rect` / `coordinator` / `id`), so this fallback cannot prove a
    /// region sits above or below the modal — see the caveat on
    /// [`Self::process_click`].
    ///
    /// The `filter` closure is applied to the widget's `Sense` — only
    /// widgets where `filter(&sense)` returns `true` are returned.
    fn hit_test_with_sense(
        &self,
        x: f64,
        y: f64,
        filter: &dyn Fn(&Sense) -> bool,
    ) -> Option<WidgetId> {
        if self.covers_regions(x, y) {
            return self.hit_test_at_filtered(x, y, filter).map(|w| w.id.clone());
        }
        let has_modal = self.layers.iter().any(|l| l.modal);

        if !has_modal {
            for region in self.scoped_regions.iter().rev() {
                if region.contains(x, y) {
                    let (lx, ly) = region.to_local(x, y);
                    if let Some(local_id) = region.coordinator.hit_test_with_sense(lx, ly, filter) {
                        return Some(region.prefix_id(&local_id));
                    }
                }
            }
            // Use sense-aware hit-test so widgets stacked above a non-matching
            // widget on the same layer don't accidentally swallow the event.
            return self.hit_test_at_filtered(x, y, filter).map(|w| w.id.clone());
        }

        // A modal is active somewhere: the global, modal-aware hit-test is
        // authoritative whenever it resolves to anything at all.
        if let Some(widget) = self.hit_test_at_filtered(x, y, filter) {
            return Some(widget.id.clone());
        }

        // Nothing reachable in the global layer stack. Still try scoped
        // regions rather than wholesale-skipping them just because a modal
        // exists somewhere — that was the original bug (every scoped-region
        // chrome panel froze for as long as any dropdown/popup/modal was
        // open anywhere on screen).
        //
        // KNOWN GAP: because `ScopedRegion` carries no z-order, a region
        // whose rect happens to be visually covered by the modal — but has
        // no competing widget of its own at this exact point — is still
        // reachable here. The modal barrier cannot "win" against a region it
        // has no positional relationship with.
        for region in self.scoped_regions.iter().rev() {
            if region.contains(x, y) {
                let (lx, ly) = region.to_local(x, y);
                if let Some(local_id) = region.coordinator.hit_test_with_sense(lx, ly, filter) {
                    return Some(region.prefix_id(&local_id));
                }
            }
        }
        None
    }










    /// Check if a point is inside any modal layer's registered area.
    /// Returns true if the point hits a modal layer but misses all widgets on it.
    /// This is useful for "click outside modal content to close" behavior.
    pub fn is_point_in_modal_layer(&self, x: f64, y: f64) -> bool {
        // Check if highest modal layer exists and point is NOT on any widget
        let hit = self.hit_test_at(x, y);
        let has_modal = self.layers.iter().any(|l| l.modal);
        has_modal && hit.is_none()
    }

    /// Check if a point is blocked from reaching non-modal layers.
    /// Returns true if any modal layer is active AND the point is either:
    /// - On a widget registered to the modal layer or above, OR
    /// - In the modal's blocking zone (no widget hit, modal blocks lower layers)
    ///
    /// Use this for drag blocking: when a modal is open, drags on/above the modal
    /// should not pass through to panel separators/headers on lower layers.
    pub fn is_blocked_by_modal(&self, x: f64, y: f64) -> bool {
        let modal_z = self.layers.iter()
            .filter(|l| l.modal)
            .map(|l| l.z_order)
            .min();
        let Some(modal_z) = modal_z else { return false };

        match self.hit_test_at(x, y) {
            None => true,
            Some(widget) => {
                self.layers.iter()
                    .find(|l| l.id == widget.layer)
                    .map(|l| l.z_order >= modal_z)
                    .unwrap_or(false)
            }
        }
    }

    /// Get the topmost modal layer ID (if any active)
    pub fn topmost_modal_layer(&self) -> Option<&LayerId> {
        self.layers.iter().rev().find(|l| l.modal).map(|l| &l.id)
    }
}

impl InputCoordinator {
    fn finish_frame(&mut self, permitted: bool, text_permitted: bool) -> Vec<(WidgetId, WidgetResponse)> {
        let mut responses = Vec::new();
        let mouse_pos = self.input.pointer.pos;
        let clicked = self.input.pointer.clicked;
        let button_down = self.input.pointer.button_down;
        let release_pos = self.release_position.unwrap_or(mouse_pos);
        self.feed_cook(release_pos);
        let activation = self.activation(permitted, text_permitted, release_pos);

        // Collect responses from scoped regions first (highest Z = last region).
        // We iterate in order so the caller receives them before global widgets.
        // Widget IDs are prefixed so the caller can route them to the right panel.
        for region in &mut self.scoped_regions {
            let region_id = region.id.clone();
            let allowed = activation.scope.as_ref() == Some(&region_id);
            let text_allowed = activation.text_scope.as_ref() == Some(&region_id);
            if clicked.is_some() {
                // A region may have moved during this layout pass. Use its
                // final transform for the release, never for the original press.
                let local = release_pos.filter(|&(x, y)| region.contains(x, y))
                    .map(|(x, y)| region.to_local(x, y));
                region.coordinator.release_position = Some(local);
            }
            let child_responses = region.coordinator.finish_frame(allowed, text_allowed);
            for (wid, resp) in child_responses {
                let prefixed_id = WidgetId::new(format!("{}:{}", region_id, wid.0));
                // Rebuild response with prefixed id (keep all other fields).
                let mut prefixed_resp = resp;
                prefixed_resp.id = prefixed_id.clone();
                responses.push((prefixed_id, prefixed_resp));
            }
        }

        let hovered_id = self.pointer_target(mouse_pos);

        // Track if we already generated a response for drag start
        let mut drag_started_this_frame = false;

        // 2. Update hover state for all widgets (except those being dragged)
        for (index, widget) in self.widgets.iter().enumerate() {
            // Skip if this widget is currently being dragged (handled in section 3)
            if self.widget_state.drag.dragging.as_ref() == Some(&widget.id) {
                continue;
            }

            let is_hovered = hovered_id.as_ref() == Some(&widget.id);
            let was_hovered = self.hover_prev.as_ref() == Some(&widget.id);
            let is_clicked = activation.slot == Some(index);

            if (widget.sense.hover || widget.sense.click || widget.sense.drag)
                && (is_hovered || was_hovered || is_clicked) {
                    let mut response = WidgetResponse::new(widget.id.clone(), widget.rect, widget.sense);
                    response.hovered = is_hovered;
                    response.hover_started = is_hovered && !was_hovered;
                    response.hover_ended = !is_hovered && was_hovered;

                    // Check click
                    if is_clicked {
                        response.clicked = true;
                        response.double_clicked = self.cook.click_count == 2;
                        response.triple_clicked = self.cook.click_count >= 3;
                        if widget.sense.text && self.cook_drag_release.is_none() {
                            // Place the caret at the hit character instead of
                            // only arming focus — the coordinator already
                            // knows exactly which widget was hit (z-order +
                            // modal-barrier aware), so hand that straight to
                            // the text store instead of making it re-derive
                            // the same answer from a geometric `last_rect`
                            // search the way `on_drag_start` does for callers
                            // that don't already have a hit-test of their own.
                            // A double / triple click selects the word / line
                            // (needs `InputState::time`, else always 1).
                            //
                            // A release that ENDS a drag is skipped here: it
                            // must not collapse the selection the drag made
                            // (handled below, after the loop).
                            if let Some((mx, my)) = release_pos {
                                self.text_fields.select_at_click_count_xy(widget.id.clone(), mx, my, self.cook.click_count);
                            } else {
                                self.text_fields.focus(widget.id.clone());
                            }
                        }
                    }

                    // Check drag start
                    if is_hovered && button_down.is_some() && widget.sense.drag
                        && self.widget_state.drag.dragging.is_none() && self.owns_drag_start(widget) {
                            response.drag_started = true;
                            drag_started_this_frame = true;
                        }

                    if response.clicked
                        || response.hovered
                        || response.hover_started
                        || response.hover_ended
                        || response.drag_started
                    {
                        responses.push((widget.id.clone(), response));
                    }
                }
        }

        // 2b. Drag-select end: a release that ended a drag which began on a
        // text field selects press → release in that field (wherever the
        // release landed — the boundaries clamp), keeping any selection a
        // host built live via `on_drag_move` instead of collapsing it to a
        // caret at the release point.
        if let (Some((ox, oy)), Some((mx, my))) = (self.cook_drag_release, release_pos) {
            if let Some(id) = activation.text_origin {
                self.text_fields.select_drag_xy(id, (ox, oy), (mx, my));
            }
        }

        // 3. Handle ongoing drag (but not if we just started it this frame)
        if !drag_started_this_frame {
            if let Some(drag_id) = self.widget_state.drag.dragging.clone() {
                if button_down.is_some() {
                    // Drag continues
                    if mouse_pos.is_some() {
                        if let Some(widget) = self.widgets.iter().find(|w| w.id == drag_id) {
                            let mut response = WidgetResponse::new(drag_id.clone(), widget.rect, widget.sense);
                            response.dragged = true;
                            response.drag_delta = self.widget_state.drag.delta();
                            responses.push((drag_id.clone(), response));
                        }
                    }
                } else {
                    // Drag ended (button released)
                    if let Some(widget) = self.widgets.iter().find(|w| w.id == drag_id) {
                        let mut response = WidgetResponse::new(drag_id.clone(), widget.rect, widget.sense);
                        response.drag_stopped = true;
                        responses.push((drag_id.clone(), response));
                    }
                    self.widget_state.drag.end();
                }
            }
        }

        // 4. Handle scroll — route wheel delta to scroll-sensitive widgets
        let (scroll_dx, scroll_dy) = self.input.scroll_delta;
        if scroll_dx != 0.0 || scroll_dy != 0.0 {
            if let Some(hovered) = &hovered_id {
                if let Some(widget) = self.widgets.iter().find(|w| &w.id == hovered) {
                    if widget.sense.scroll && (matches!(widget.clip, Clip::Unbounded)
                        || mouse_pos.is_some_and(|(x, y)| widget.contains(x, y))) {
                        let mut response = WidgetResponse::new(widget.id.clone(), widget.rect, widget.sense);
                        response.scrolled = true;
                        response.scroll_delta = (scroll_dx, scroll_dy);
                        responses.push((widget.id.clone(), response));
                    }
                }
            }
        }

        // 5. Persistent hover state is NO LONGER baked here — end_frame runs
        // mid-frame, before top layers (dropdowns/modals) register, so its
        // view is incomplete and widgets under popups leaked hover. The
        // visual snapshot is baked in `begin_frame` from the finished
        // previous frame instead (2026-07-28). This frame's local view is
        // stashed as the NEXT end_frame's hover-transition baseline.
        self.hover_prev = hovered_id;

        // A grab lasts one press: the release that ends it ends the grab.
        if clicked.is_some() {
            self.cook.release_grab();
        }

        responses
    }
}

impl Default for InputCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl crate::input::driver::CoordinatorDriver for InputCoordinator {
    /// Start new frame — clear widget registrations and layers, keep persistent state.
    ///
    /// Propagates the input state to all registered scoped regions, converting
    /// the pointer position to region-local coordinates.  If the pointer is
    /// outside a region its position is set to `None` in the child's
    /// `InputState` so widgets inside do not spuriously report hover.
    fn begin_frame(&mut self, input: InputState) {
        // Bake the persistent hover snapshot from the COMPLETE previous
        // frame's widget accumulation at the FRESH pointer position
        // (z-order + modal-barrier aware). `end_frame` used to bake this
        // mid-frame — before top layers (dropdowns/modals rendered after
        // it) had registered — so widgets under an open popup kept
        // reporting `is_hovered() == true` (systemic z-order leak,
        // 2026-07-28). Baking here sees every layer of the finished frame.
        self.observe_press(&input);
        let hovered = self.pointer_target(input.pointer.pos);
        let origin = input.pointer.pressed_at.map_or_else(|| hovered.clone(), |pos| self.pointer_target(Some(pos)));
        self.bake_pressed(&origin, input.pointer.button_down);
        self.widget_state.hover.set_hovered(hovered);

        self.widgets.clear();
        #[cfg(feature = "testing")]
        self.visible_slots.clear();
        self.a11y.clear();
        self.a11y_masked.clear();
        self.a11y_disabled.clear();
        self.focus_radius.clear();
        self.layers.clear();
        self.default_layer = None;
        self.layers.push(Layer {
            id: LayerId::main(),
            z_order: 0,
            modal: false,
            chrome: false,
            opaque: false,
            surface: None,
        });
        self.occluders.clear();
        self.input = input.clone();
        self.release_position = input.pointer.released_at.map(Some);
        self.frame += 1;
        self.text_fields.begin_frame();
        self.tab_indices.clear();
        self.focus_trap = None;

        // Propagate to scoped regions with coordinate conversion.
        for region in &mut self.scoped_regions {
            let mut local_input = input.clone();
            local_input.pointer.pressed_at = input.pointer.pressed_at.map(|(x, y)| region.to_local(x, y));
            local_input.pointer.released_at = input.pointer.released_at.map(|(x, y)| region.to_local(x, y));
            if let Some((px, py)) = input.pointer.pos {
                if region.rect.contains(px, py) {
                    let (lx, ly) = (px - region.rect.x, py - region.rect.y);
                    local_input.pointer.pos = Some((lx, ly));
                    if let Some((ppx, ppy)) = input.pointer.prev_pos {
                        local_input.pointer.prev_pos = Some((ppx - region.rect.x, ppy - region.rect.y));
                    }
                } else {
                    // Pointer is outside — hide it from the child coordinator.
                    local_input.pointer.pos = None;
                    local_input.pointer.prev_pos = None;
                }
            }
            region.coordinator.begin_frame(local_input);
        }
        if let Some(pos) = input.pointer.released_at {
            self.set_release_position(Some(pos));
        }
    }

    /// Update the cursor position for the current frame without a full
    /// `begin_frame` call.  Used by L3 `on_pointer_move/down/up` so
    /// hover/hit-test sees the latest cursor without waiting for begin_frame.
    fn set_cursor_pos(&mut self, x: f64, y: f64) {
        self.input.pointer.pos = Some((x, y));
    }

    /// Push a new layer (for modals/popups). Chrome defaults to `false` —
    /// use [`Self::push_layer_ex`] to mark a layer as application chrome
    /// that must keep responding underneath an active modal.
    fn push_layer(&mut self, id: LayerId, z_order: u32, modal: bool) {
        self.push_layer_ex(id, z_order, modal, false);
    }

    /// Pop a layer — no-op, layers persist until begin_frame clears them.
    ///
    /// Layers must remain alive for click handling after render completes.
    /// They will be cleared on the next begin_frame().
    fn pop_layer(&mut self, _id: &LayerId) {
        // No-op: layers accumulate during render and are cleared in begin_frame
    }

    /// Process all registered widgets against current input state.
    ///
    /// Returns responses for widgets that had interactions.  Responses from
    /// scoped regions are included first with their widget IDs prefixed by
    /// `"{region_id}:"`.
    fn end_frame(&mut self) -> Vec<(WidgetId, WidgetResponse)> {
        self.finish_frame(true, true)
    }

    /// Route pointer input to `id` regardless of what is under the cursor,
    /// until [`Self::release_pointer`] or the release of the current press.
    /// Use on press for splitters, resize handles, scrollbar thumbs.
    fn grab_pointer(&mut self, id: impl Into<WidgetId>) {
        self.cook.grab(id.into());
    }

    /// End a pointer grab early.
    fn release_pointer(&mut self) {
        self.cook.release_grab();
    }

    /// Set focus to a specific widget.
    ///
    /// If the target is not a registered text field, any focused text field is blurred.
    fn set_focus(&mut self, id: impl Into<WidgetId>) {
        let id = id.into();
        if !self.text_fields.has_field(&id) {
            self.text_fields.blur();
        }
        self.widget_state.focus.set_focus(id);
    }

    /// Clear focus from all widgets
    fn clear_focus(&mut self) {
        self.widget_state.focus.clear_focus();
        self.text_fields.blur();
    }

    /// Forward a printable character to the focused text field.
    fn on_char(&mut self, ch: char) -> TextAction {
        self.text_fields.on_char(ch)
    }

    /// Forward a named key press to the focused text field.
    fn on_key(&mut self, key: crate::input::keyboard::keyboard::KeyPress) -> TextAction {
        self.text_fields.on_key(key)
    }

    /// Focus next widget (Tab): [`Self::tab_order`], wrapping.
    fn focus_next(&mut self) {
        self.focus_step(true);
    }

    /// Focus previous widget (Shift+Tab): [`Self::tab_order`], wrapping.
    fn focus_prev(&mut self) {
        self.focus_step(false);
    }

    /// Process a click at `(x, y)` against registered widgets.
    ///
    /// Returns the top-most widget ID that contains the point (Z-order + modal
    /// aware).  Call this from an `on_click()` handler — widgets are already
    /// registered from the last render frame.
    ///
    /// Scoped regions are checked in **reverse registration order** (last = highest
    /// Z) before falling through to the global coordinator.  If a point lands
    /// inside a scoped region but no widget inside it is hit, the search falls
    /// through to the global coordinator so chart-canvas clicks are not swallowed.
    ///
    /// If a global modal layer is active, the modal-aware global hit-test runs
    /// FIRST and wins whenever it resolves to anything (the modal's own
    /// widgets, a layer above it, or a `chrome`-flagged layer beneath it).
    /// Scoped regions are only tried as a fallback when that yields nothing,
    /// so a scoped-region chrome panel is not frozen by an unrelated modal —
    /// see [`Self::hit_test_with_sense`] for the known gap this leaves (a
    /// region has no z-order, so it cannot be proven to sit below a modal
    /// that visually covers it).
    fn process_click(&self, x: f64, y: f64) -> Option<WidgetId> {
        self.hit_test_with_sense(x, y, &|s| s.click)
    }

    /// Process a right-click at `(x, y)`.
    ///
    /// Returns the top-most widget ID with `sense.right_click` set, applying the
    /// same scoped-region and modal logic as `process_click`.
    fn process_right_click(&self, x: f64, y: f64) -> Option<WidgetId> {
        self.hit_test_with_sense(x, y, &|s| s.right_click)
    }

    /// Process a double-click at `(x, y)`.
    ///
    /// Returns the top-most widget ID with `sense.double_click` set, applying the
    /// same scoped-region and modal logic as `process_click`.
    fn process_double_click(&self, x: f64, y: f64) -> Option<WidgetId> {
        self.hit_test_with_sense(x, y, &|s| s.double_click)
    }

    /// Process a scroll query at `(x, y)`.
    ///
    /// Returns the top-most widget ID with `sense.scroll` set.  Use this to
    /// route a scroll-wheel event to the correct widget when your platform
    /// delivers scroll events separately from the frame loop.
    fn process_scroll(&self, x: f64, y: f64) -> Option<WidgetId> {
        self.hit_test_with_sense(x, y, &|s| s.scroll)
    }

    /// Process a drag-press at `(x, y)`.
    ///
    /// Returns the top-most widget ID with `sense.drag` set, applying the
    /// same scoped-region and modal logic as `process_click`. Call this from
    /// a `mouse-down` handler when you want to start a drag interaction
    /// (scrollbar thumb, modal header, splitter, etc.) — `process_click`
    /// filters by `sense.click` only and so misses drag-only widgets.
    fn process_drag_press(&self, x: f64, y: f64) -> Option<WidgetId> {
        self.hit_test_with_sense(x, y, &|s| s.drag)
    }

    /// Query the hovered widget at `(x, y)` for explicit hover delivery.
    ///
    /// Returns the top-most widget ID with `sense.hover` set.  The implicit
    /// hover tracking in `end_frame` still works independently.
    fn process_hover(&self, x: f64, y: f64) -> Option<WidgetId> {
        self.hit_test_with_sense(x, y, &|s| s.hover)
    }

    /// Begin a drag at `(x, y)`.
    ///
    /// Hit-tests for a `sense.drag` widget at the given position.  If found,
    /// calls `widget_state.start_drag` to initiate drag tracking and returns
    /// the widget ID.  Returns `None` when no draggable widget is at that point.
    ///
    /// Applies the same scoped-region and modal ordering as
    /// [`Self::hit_test_with_sense`] (which backs `process_click` et al.) so
    /// a drag cannot start on a widget the click path considers blocked, or
    /// vice versa: when no modal is active, scoped regions are tried first,
    /// same as before; when a modal IS active, the global modal-aware hit
    /// test runs FIRST and wins whenever it resolves to anything, and scoped
    /// regions are only tried as a fallback when it returns `None` — see
    /// `hit_test_with_sense` for the known gap this leaves. This method
    /// duplicates that ordering (rather than calling `hit_test_with_sense`
    /// directly) because it also has to mutate drag state (`start_drag`),
    /// which needs `&mut self`.
    fn process_drag_start(&mut self, x: f64, y: f64) -> Option<WidgetId> {
        if self.covers_regions(x, y) {
            let id = self.process_drag_press(x, y)?;
            self.widget_state.start_drag(id.clone(), x, y);
            return Some(id);
        }
        // Build the scoped-region + modal + sense logic inline (needs &mut self).
        let has_modal = self.layers.iter().any(|l| l.modal);

        if !has_modal {
            for region in self.scoped_regions.iter_mut().rev() {
                if region.contains(x, y) {
                    let (lx, ly) = region.to_local(x, y);
                    if let Some(local_id) = region.coordinator.process_drag_start(lx, ly) {
                        return Some(region.prefix_id(&local_id));
                    }
                }
            }
            // Fall back to global hit test — find topmost widget WITH drag sense
            // (sense-aware so a non-draggable widget on top doesn't shadow a
            // draggable widget below it on the same layer).
            let id = self
                .hit_test_at_filtered(x, y, &|s| s.drag)
                .map(|w| w.id.clone())?;
            self.widget_state.start_drag(id.clone(), x, y);
            return Some(id);
        }

        // A modal is active somewhere: the global, modal-aware hit-test is
        // authoritative whenever it resolves to anything at all.
        if let Some(id) = self
            .hit_test_at_filtered(x, y, &|s| s.drag)
            .map(|w| w.id.clone())
        {
            self.widget_state.start_drag(id.clone(), x, y);
            return Some(id);
        }

        // Nothing reachable in the global layer stack. Still try scoped
        // regions rather than wholesale-skipping them just because a modal
        // exists somewhere — that was the original bug (every scoped-region
        // chrome panel froze for as long as any dropdown/popup/modal was
        // open anywhere on screen).
        //
        // KNOWN GAP: same caveat as `hit_test_with_sense` — `ScopedRegion`
        // carries no z-order, so a region visually covered by the modal but
        // with no competing widget of its own at this exact point is still
        // reachable here.
        for region in self.scoped_regions.iter_mut().rev() {
            if region.contains(x, y) {
                let (lx, ly) = region.to_local(x, y);
                if let Some(local_id) = region.coordinator.process_drag_start(lx, ly) {
                    return Some(region.prefix_id(&local_id));
                }
            }
        }
        None
    }

    /// Update an in-progress drag to `(x, y)`.
    ///
    /// Returns `(widget_id, dx, dy)` where `dx`/`dy` are the delta from the
    /// drag-start position.  Returns `None` when no drag is active.
    fn process_drag_move(&mut self, x: f64, y: f64) -> Option<(WidgetId, f64, f64)> {
        let id = self.widget_state.drag.dragging.clone()?;
        self.widget_state.drag.update(x, y);
        let (dx, dy) = self.widget_state.drag.delta();
        Some((id, dx, dy))
    }

    /// End an in-progress drag.
    ///
    /// Clears drag state and returns the widget ID that was being dragged.
    /// Returns `None` when no drag is active.
    fn process_drag_end(&mut self) -> Option<WidgetId> {
        let id = self.widget_state.drag.dragging.clone()?;
        self.widget_state.drag.end();
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use crate::input::driver::CoordinatorDriver;
    use crate::input::*;
    use crate::input::pointer::state::MouseButton;
    use crate::types::{Rect, WidgetState};


    #[test]
    fn scoped_release_is_local_and_does_not_follow_hover() {
        let mut root = InputCoordinator::new();
        let area = Rect::new(200.0, 100.0, 80.0, 40.0);
        root.push_scoped_region("grid", area);
        for (release, hover, clicked) in [
            ((220.0, 115.0), (12.0, 6.0), true),
            ((12.0, 6.0), (220.0, 115.0), false),
        ] {
            let mut input = InputState::default();
            input.pointer.pos = Some(hover);
            input.pointer.clicked = Some(MouseButton::Left);
            root.begin_frame(input);
            root.set_release_position(Some(release));
            let child = root.scoped_region_coordinator_mut("grid").unwrap();
            child.register("cell", Rect::new(0.0, 0.0, 30.0, 20.0), Sense::CLICK);
            let responses = child.end_frame();
            assert_eq!(responses.iter().any(|(_, r)| r.clicked), clicked);
            assert_eq!(responses.iter().any(|(_, r)| r.hovered), !clicked);
        }
    }

    #[test]
    fn a11y_tree_reports_value_masking_kind_and_disabled() {
        use crate::a11y::A11yRole;
        let mut coord = InputCoordinator::new();
        coord.begin_frame(InputState::default());
        let plain = WidgetId::new("nick");
        let token = WidgetId::new("token");
        let pw = WidgetId::new("pw");
        coord.register_text_field(plain.clone(), Rect::new(0.0, 0.0, 100.0, 20.0), TextFieldConfig::text());
        coord.register_text_field(token.clone(), Rect::new(0.0, 30.0, 100.0, 20.0), TextFieldConfig::text());
        coord.register_text_field(pw.clone(), Rect::new(0.0, 60.0, 100.0, 20.0), TextFieldConfig::password());
        coord.text_fields_mut().set_text(&plain, "lavr");
        coord.text_fields_mut().set_text(&token, "s3cret");
        coord.text_fields_mut().set_text(&pw, "hunter2");
        coord.set_a11y_value(&token, "Token", None, "s3cret".to_owned());
        let slider = WidgetId::new("volume");
        coord.register_atomic(slider.clone(), WidgetKind::Slider, Rect::new(0.,90.,40.,18.), Sense::CLICK, &LayerId::main());
        coord.set_a11y_value(&slider, "Volume", None, "32%".to_owned());
        coord.set_a11y_masked(&token);
        coord.set_a11y_disabled(&pw);
        let t = coord.a11y_tree();
        let n = t.get(&plain).expect("nick node");
        assert_eq!(t.get(&slider).unwrap().value.as_deref(), Some("32%"));
        assert_eq!(n.role, A11yRole::TextInput);
        assert_eq!(n.value.as_deref(), Some("lavr"));
        assert!(!n.masked && !n.disabled);
        assert!(n.kind.is_some());
        let n = t.get(&token).expect("token node");
        assert!(n.masked);
        assert_eq!(n.value.as_deref(), Some("\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}\u{2022}"));
        let n = t.get(&pw).expect("password node");
        assert!(n.masked && n.disabled);
        assert!(!format!("{t:?}").contains("s3cret") && !format!("{t:?}").contains("hunter2"));
    }
    fn make_coordinator() -> InputCoordinator {
        InputCoordinator::new()
    }

    fn make_input_at(x: f64, y: f64) -> InputState {
        let mut input = InputState::default();
        input.pointer.pos = Some((x, y));
        input
    }

    fn make_click_at(x: f64, y: f64) -> InputState {
        let mut input = InputState::default();
        input.pointer.pos = Some((x, y));
        input.pointer.clicked = Some(MouseButton::Left);
        input
    }

    #[test]
    fn widget_snapshot_lists_this_frames_registrations() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(0.0, 0.0));
        coord.register("a", Rect::new(0.0, 0.0, 10.0, 10.0), Sense::CLICK);
        coord.register("b", Rect::new(5.0, 5.0, 20.0, 20.0), Sense::HOVER);
        let snap = coord.widget_snapshot();
        assert_eq!(snap.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(snap[1].rect, Rect::new(5.0, 5.0, 20.0, 20.0));
        coord.begin_frame(make_input_at(0.0, 0.0));
        assert!(coord.widget_snapshot().is_empty());
    }

    #[test]
    fn test_register_and_hit_test() {
        let mut coord = make_coordinator();
        let input = make_input_at(50.0, 30.0);
        coord.begin_frame(input);

        coord.register("button1", Rect::new(10.0, 10.0, 100.0, 40.0), Sense::CLICK);

        let hit = coord.hit_test_at(50.0, 30.0);
        assert!(hit.is_some());
        assert_eq!(hit.unwrap().id, WidgetId::new("button1"));

        let miss = coord.hit_test_at(5.0, 5.0);
        assert!(miss.is_none());
    }

    #[test]
    fn test_click_detection() {
        let mut coord = make_coordinator();
        let input = make_click_at(50.0, 30.0);
        coord.begin_frame(input);

        coord.register("button", Rect::new(10.0, 10.0, 100.0, 40.0), Sense::CLICK);

        let responses = coord.end_frame();
        assert_eq!(responses.len(), 1);
        assert_eq!(responses[0].0, WidgetId::new("button"));
        assert!(responses[0].1.clicked);
    }

    #[test]
    fn test_hover_start_end() {
        let mut coord = make_coordinator();

        // Frame 1: hover over button
        let input1 = make_input_at(50.0, 30.0);
        coord.begin_frame(input1);
        coord.register("button", Rect::new(10.0, 10.0, 100.0, 40.0), Sense::HOVER);
        let responses1 = coord.end_frame();

        assert_eq!(responses1.len(), 1);
        assert!(responses1[0].1.hover_started);

        // Frame 2: move off button
        let input2 = make_input_at(5.0, 5.0);
        coord.begin_frame(input2);
        coord.register("button", Rect::new(10.0, 10.0, 100.0, 40.0), Sense::HOVER);
        let responses2 = coord.end_frame();

        assert_eq!(responses2.len(), 1);
        assert!(responses2[0].1.hover_ended);
    }

    // ---- one topmost target: layers, occluders, modals, capture ----------

    fn frame_at(coord: &mut InputCoordinator, x: f64, y: f64, f: &dyn Fn(&mut InputCoordinator)) {
        coord.begin_frame(make_input_at(x, y));
        f(coord);
        let _ = coord.end_frame();
    }

    #[test]
    fn overlapping_layers_one_topmost_target() {
        let mut c = make_coordinator();
        let reg = |c: &mut InputCoordinator| {
            c.register("base", Rect::new(0.0, 0.0, 200.0, 200.0), Sense::CLICK);
            c.push_layer(LayerId::new("over"), 10, false);
            c.register_on_layer("over-btn", Rect::new(50.0, 50.0, 20.0, 20.0), Sense::CLICK, &LayerId::new("over"));
        };
        frame_at(&mut c, 60.0, 60.0, &reg);
        assert_eq!(c.hit_test_now(60.0, 60.0), Some(WidgetId::new("over-btn")));
        // A transparent (non-opaque) layer lets the base through beside its widgets.
        assert_eq!(c.hit_test_now(100.0, 100.0), Some(WidgetId::new("base")));
        assert!(c.is_topmost_at(&WidgetId::new("over-btn"), 60.0, 60.0));
        assert!(!c.is_topmost_at(&WidgetId::new("base"), 60.0, 60.0));
    }

    #[test]
    fn drawer_occludes_hover_sensitive_base_widget() {
        let mut c = make_coordinator();
        let term = WidgetId::new("term");
        let reg = |c: &mut InputCoordinator| {
            c.register("term", Rect::new(0.0, 0.0, 400.0, 300.0), Sense::HOVER);
            // A drawer painted over the terminal on the same layer; its card
            // takes no input itself, yet must cover what is under it.
            c.occlude_default(Rect::new(200.0, 0.0, 200.0, 300.0));
            c.register("drawer-btn", Rect::new(210.0, 10.0, 20.0, 20.0), Sense::CLICK);
        };
        // Hovered over the terminal first, then the pointer moves onto the drawer.
        frame_at(&mut c, 50.0, 50.0, &reg);
        frame_at(&mut c, 50.0, 50.0, &reg);
        assert!(c.is_hovered(&term));
        assert_eq!(c.pointer_over(&term), Some((50.0, 50.0)));
        frame_at(&mut c, 300.0, 100.0, &reg);
        frame_at(&mut c, 300.0, 100.0, &reg);
        assert!(!c.is_hovered(&term), "hover on the occluded base clears");
        assert_eq!(c.pointer_over(&term), None);
        assert_eq!(c.hit_test_now(300.0, 100.0), None, "the drawer's empty card is not a hole");
        assert_eq!(c.hit_test_now(215.0, 15.0), Some(WidgetId::new("drawer-btn")));
        // Clicks too: the filtered (click) hit cannot dig under the drawer.
        assert_eq!(c.hit_test_with_sense(300.0, 100.0, &|s: &Sense| s.click), None);
    }

    #[test]
    fn opaque_layer_blocks_lower_layers_whatever_the_sense() {
        let mut c = make_coordinator();
        frame_at(&mut c, 20.0, 20.0, &|c| {
            c.register("base-btn", Rect::new(0.0, 0.0, 100.0, 100.0), Sense::CLICK);
            c.push_layer_opaque(LayerId::new("sheet"), 5);
            c.register_on_layer("sheet-card", Rect::new(0.0, 0.0, 50.0, 50.0), Sense::NONE, &LayerId::new("sheet"));
        });
        assert_eq!(c.hit_test_with_sense(20.0, 20.0, &|s: &Sense| s.click), None);
        assert_eq!(c.hit_test_with_sense(80.0, 80.0, &|s: &Sense| s.click), Some(WidgetId::new("base-btn")));
    }

    #[test]
    fn modal_blocks_everything_below() {
        let mut c = make_coordinator();
        frame_at(&mut c, 10.0, 10.0, &|c| {
            c.register("base-btn", Rect::new(0.0, 0.0, 100.0, 100.0), Sense::CLICK);
            c.push_layer(LayerId::modal(), 100, true);
            c.register_on_layer("dlg-ok", Rect::new(40.0, 40.0, 20.0, 20.0), Sense::CLICK, &LayerId::modal());
        });
        assert_eq!(c.hit_test_now(10.0, 10.0), None, "outside the dialog, still blocked");
        assert_eq!(c.hit_test_now(45.0, 45.0), Some(WidgetId::new("dlg-ok")));
        assert_eq!(c.pointer_over(&WidgetId::new("base-btn")), None);
    }

    #[test]
    fn popup_over_drawer_over_base() {
        let mut c = make_coordinator();
        let reg = |c: &mut InputCoordinator| {
            c.register("base", Rect::new(0.0, 0.0, 400.0, 400.0), Sense::CLICK);
            c.push_layer_opaque(LayerId::new("drawer"), 10);
            c.register_on_layer("drawer", Rect::new(200.0, 0.0, 200.0, 400.0), Sense::HOVER, &LayerId::new("drawer"));
            c.register_on_layer("drawer-row", Rect::new(200.0, 100.0, 200.0, 20.0), Sense::CLICK, &LayerId::new("drawer"));
            c.push_layer(LayerId::popup(), 20, false);
            c.register_on_layer("menu", Rect::new(250.0, 90.0, 80.0, 60.0), Sense::CLICK, &LayerId::popup());
        };
        frame_at(&mut c, 260.0, 105.0, &reg);
        frame_at(&mut c, 260.0, 105.0, &reg);
        assert_eq!(c.hit_test_now(260.0, 105.0), Some(WidgetId::new("menu")));
        assert!(c.is_hovered(&WidgetId::new("menu")));
        assert!(!c.is_hovered(&WidgetId::new("drawer-row")));
        assert_eq!(c.hit_test_now(380.0, 105.0), Some(WidgetId::new("drawer-row")));
        assert_eq!(c.hit_test_now(380.0, 300.0), Some(WidgetId::new("drawer")));
        assert_eq!(c.hit_test_now(100.0, 300.0), Some(WidgetId::new("base")));
    }

    #[test]
    fn drag_capture_keeps_the_pointer_under_a_cover() {
        let mut c = make_coordinator();
        let term = WidgetId::new("term");
        let reg = |c: &mut InputCoordinator| {
            c.register("term", Rect::new(0.0, 0.0, 400.0, 300.0), Sense::DRAG);
            c.occlude_default(Rect::new(200.0, 0.0, 200.0, 300.0));
        };
        frame_at(&mut c, 50.0, 50.0, &reg);
        c.grab_pointer(term.clone());
        // Dragging a selection out over the drawer: the press keeps the pointer.
        frame_at(&mut c, 300.0, 100.0, &reg);
        assert_eq!(c.pointer_over(&term), Some((300.0, 100.0)));
        assert!(c.is_hovered(&term), "the grab wins the hover bake");
        c.release_pointer();
        frame_at(&mut c, 300.0, 100.0, &reg);
        assert_eq!(c.pointer_over(&term), None);
    }

    #[test]
    fn test_z_order_layers() {
        let mut coord = make_coordinator();
        let input = make_input_at(40.0, 40.0);
        coord.begin_frame(input);

        // Main layer button
        coord.register(
            "main_button",
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Sense::CLICK,
        );

        // Modal layer button (overlapping)
        coord.push_layer(LayerId::new("modal"), 1, false);
        coord.register_on_layer(
            "modal_button",
            Rect::new(25.0, 25.0, 50.0, 50.0),
            Sense::CLICK,
            &LayerId::new("modal"),
        );

        // Hit test in overlap area - should hit modal button (higher z-order)
        let hit = coord.hit_test_at(40.0, 40.0);
        assert!(hit.is_some());
        assert_eq!(hit.unwrap().id, WidgetId::new("modal_button"));
    }

    #[test]
    fn test_modal_blocks_lower_layers() {
        let mut coord = make_coordinator();
        let input = make_input_at(50.0, 50.0);
        coord.begin_frame(input);

        coord.register(
            "main_button",
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Sense::CLICK,
        );

        coord.push_layer(LayerId::new("modal"), 1, true); // modal=true
        coord.register_on_layer(
            "modal_button",
            Rect::new(200.0, 200.0, 50.0, 50.0),
            Sense::CLICK,
            &LayerId::new("modal"),
        );

        // Click on main area (outside modal widget) - should miss (blocked)
        let hit = coord.hit_test_at(50.0, 50.0);
        assert!(hit.is_none()); // Modal layer blocks
    }

    #[test]
    fn test_focus_management() {
        let mut coord = make_coordinator();
        let input = make_input_at(0.0, 0.0);
        coord.begin_frame(input);

        coord.register("input1", Rect::new(0.0, 0.0, 100.0, 30.0), Sense::FOCUSABLE);
        coord.register("input2", Rect::new(0.0, 40.0, 100.0, 30.0), Sense::FOCUSABLE);
        coord.register("input3", Rect::new(0.0, 80.0, 100.0, 30.0), Sense::FOCUSABLE);

        // Initially no focus
        assert!(coord.focused_widget().is_none());

        // Tab focuses first
        coord.focus_next();
        assert_eq!(
            coord.focused_widget(),
            Some(&WidgetId::new("input1"))
        );

        // Tab again focuses second
        coord.focus_next();
        assert_eq!(
            coord.focused_widget(),
            Some(&WidgetId::new("input2"))
        );

        // Shift+Tab goes back
        coord.focus_prev();
        assert_eq!(
            coord.focused_widget(),
            Some(&WidgetId::new("input1"))
        );

        // Shift+Tab wraps to last
        coord.focus_prev();
        assert_eq!(
            coord.focused_widget(),
            Some(&WidgetId::new("input3"))
        );
    }

    #[test]
    fn test_drag_start_continue_end() {
        let mut coord = make_coordinator();

        // Frame 1: pointer down on slider (drag start)
        let mut input1 = make_input_at(50.0, 20.0);
        input1.pointer.button_down = Some(MouseButton::Left);
        coord.begin_frame(input1);
        coord.register("slider", Rect::new(10.0, 10.0, 200.0, 20.0), Sense::DRAG);
        let responses1 = coord.end_frame();
        // Should get hover_started or drag_started response
        assert!(responses1.len() >= 1);

        // Manually set drag state for subsequent frames (simulating drag in progress)
        coord.widget_state.start_drag(WidgetId::new("slider"), 50.0, 20.0);

        // Frame 2: pointer moves while held down (drag continues)
        let mut input2 = make_input_at(100.0, 20.0);
        input2.pointer.button_down = Some(MouseButton::Left);
        coord.begin_frame(input2);
        coord.register("slider", Rect::new(10.0, 10.0, 200.0, 20.0), Sense::DRAG);
        coord.widget_state.drag.update(100.0, 20.0);
        let responses2 = coord.end_frame();
        assert_eq!(responses2.len(), 1);
        assert!(responses2[0].1.dragged);

        // Frame 3: pointer released (drag end)
        let input3 = make_input_at(100.0, 20.0);
        coord.begin_frame(input3);
        coord.register("slider", Rect::new(10.0, 10.0, 200.0, 20.0), Sense::DRAG);
        let responses3 = coord.end_frame();
        assert_eq!(responses3.len(), 1);
        assert!(responses3[0].1.drag_stopped);
    }

    #[test]
    fn test_no_click_on_drag_only_widget() {
        let mut coord = make_coordinator();
        let input = make_click_at(50.0, 20.0);
        coord.begin_frame(input);

        coord.register("slider", Rect::new(10.0, 10.0, 200.0, 20.0), Sense::DRAG);

        let responses = coord.end_frame();
        // Should not have clicked flag (only has drag sense)
        for (_id, response) in responses {
            assert!(!response.clicked);
        }
    }

    #[test]
    fn test_process_click() {
        let mut coord = make_coordinator();
        let input = make_input_at(50.0, 30.0);
        coord.begin_frame(input);
        coord.register("btn", Rect::new(10.0, 10.0, 100.0, 40.0), Sense::CLICK);

        assert_eq!(coord.process_click(50.0, 30.0), Some(WidgetId::new("btn")));
        assert_eq!(coord.process_click(5.0, 5.0), None);
    }

    #[test]
    fn test_process_right_click() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(50.0, 30.0));
        coord.register("menu_target", Rect::new(10.0, 10.0, 100.0, 40.0), Sense::RIGHT_CLICK);
        coord.register("plain_btn", Rect::new(10.0, 60.0, 100.0, 40.0), Sense::CLICK);

        // Hit widget with right_click sense.
        assert_eq!(coord.process_right_click(50.0, 30.0), Some(WidgetId::new("menu_target")));
        // Miss (outside).
        assert_eq!(coord.process_right_click(5.0, 5.0), None);
        // Widget at point lacks right_click sense — returns None.
        assert_eq!(coord.process_right_click(50.0, 80.0), None);
    }

    #[test]
    fn test_process_double_click() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(50.0, 30.0));
        coord.register("dbl", Rect::new(10.0, 10.0, 100.0, 40.0), Sense::DOUBLE_CLICK);
        coord.register("plain", Rect::new(10.0, 60.0, 100.0, 40.0), Sense::CLICK);

        assert_eq!(coord.process_double_click(50.0, 30.0), Some(WidgetId::new("dbl")));
        assert_eq!(coord.process_double_click(5.0, 5.0), None);
        // Widget exists but has no double_click sense.
        assert_eq!(coord.process_double_click(50.0, 80.0), None);
    }

    #[test]
    fn test_process_scroll() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(50.0, 30.0));
        coord.register("viewport", Rect::new(0.0, 0.0, 200.0, 200.0), Sense::SCROLL);
        coord.register("btn", Rect::new(10.0, 10.0, 80.0, 30.0), Sense::CLICK);

        // Viewport is scroll-sensitive.
        assert_eq!(coord.process_scroll(150.0, 150.0), Some(WidgetId::new("viewport")));
        // Outside all widgets.
        assert_eq!(coord.process_scroll(500.0, 500.0), None);
        // Button overlaps viewport but has no scroll sense.
        // hit_test_with_sense walks widgets top-to-bottom looking for one
        // that satisfies the sense filter — button (no scroll) is skipped,
        // viewport (with scroll) is found below it.
        assert_eq!(coord.process_scroll(50.0, 25.0), Some(WidgetId::new("viewport")));
    }

    #[test]
    fn test_process_hover() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(50.0, 30.0));
        coord.register("hoverable", Rect::new(10.0, 10.0, 100.0, 40.0), Sense::HOVER);
        coord.register("invisible", Rect::new(200.0, 200.0, 50.0, 50.0), Sense::NONE);

        assert_eq!(coord.process_hover(50.0, 30.0), Some(WidgetId::new("hoverable")));
        assert_eq!(coord.process_hover(5.0, 5.0), None);
        // Widget with no sense.hover.
        assert_eq!(coord.process_hover(225.0, 225.0), None);
    }

    #[test]
    fn test_process_drag_start() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(50.0, 20.0));
        coord.register("slider", Rect::new(0.0, 0.0, 200.0, 40.0), Sense::DRAG);
        coord.register("btn", Rect::new(0.0, 50.0, 100.0, 30.0), Sense::CLICK);

        // Draggable widget.
        assert_eq!(coord.process_drag_start(50.0, 20.0), Some(WidgetId::new("slider")));
        // Drag state was started.
        assert!(coord.is_dragging(&WidgetId::new("slider")));

        // Reset drag state then test non-draggable widget.
        coord.widget_state.drag.end();
        assert_eq!(coord.process_drag_start(50.0, 65.0), None);

        // Miss entirely.
        assert_eq!(coord.process_drag_start(500.0, 500.0), None);
    }

    #[test]
    fn test_process_drag_move() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(50.0, 20.0));
        coord.register("slider", Rect::new(0.0, 0.0, 200.0, 40.0), Sense::DRAG);

        // No drag active yet.
        assert!(coord.process_drag_move(60.0, 20.0).is_none());

        // Start drag.
        coord.process_drag_start(50.0, 20.0);

        // Move 10px right.
        let result = coord.process_drag_move(60.0, 20.0);
        assert!(result.is_some());
        let (id, dx, dy) = result.unwrap();
        assert_eq!(id, WidgetId::new("slider"));
        assert!((dx - 10.0).abs() < f64::EPSILON);
        assert!((dy).abs() < f64::EPSILON);
    }

    #[test]
    fn test_process_drag_end() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(50.0, 20.0));
        coord.register("slider", Rect::new(0.0, 0.0, 200.0, 40.0), Sense::DRAG);

        // No drag active.
        assert!(coord.process_drag_end().is_none());

        // Start then end.
        coord.process_drag_start(50.0, 20.0);
        let ended = coord.process_drag_end();
        assert_eq!(ended, Some(WidgetId::new("slider")));
        // Drag state cleared.
        assert!(!coord.is_dragging(&WidgetId::new("slider")));
    }

    #[test]
    fn test_process_click_sense_filter() {
        // A widget with only DRAG sense must NOT be returned by process_click.
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(50.0, 20.0));
        coord.register("drag_only", Rect::new(0.0, 0.0, 100.0, 40.0), Sense::DRAG);

        assert_eq!(coord.process_click(50.0, 20.0), None);
    }

    #[test]
    fn test_hit_test_with_sense_scoped_region() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(150.0, 50.0));

        // Register a scoped region at (100, 0) size 200×100.
        let child = coord.push_scoped_region("toolbar", Rect::new(100.0, 0.0, 200.0, 100.0));
        // Register a right-click widget inside the region (local coords).
        child.register("rc_btn", Rect::new(10.0, 10.0, 80.0, 40.0), Sense::RIGHT_CLICK);

        // Screen coord (150, 50) → local (50, 50) → inside rc_btn (10..90, 10..50)
        let hit = coord.process_right_click(150.0, 50.0);
        assert_eq!(hit, Some(WidgetId::new("toolbar:rc_btn")));

        // Outside region entirely.
        assert_eq!(coord.process_right_click(50.0, 50.0), None);
    }

    #[test]
    fn test_modal_layer_blocks_and_process_click() {
        let mut coord = make_coordinator();
        let input = make_input_at(50.0, 50.0);
        coord.begin_frame(input);

        // Main layer button
        coord.register("main_btn", Rect::new(0.0, 0.0, 200.0, 200.0), Sense::CLICK);

        // Modal layer with button in corner
        coord.push_layer(LayerId::new("modal"), 1, true);
        coord.register_on_layer("modal_btn", Rect::new(300.0, 300.0, 50.0, 50.0), Sense::CLICK, &LayerId::new("modal"));

        // Click on main area — blocked by modal
        assert_eq!(coord.process_click(50.0, 50.0), None);
        // Click on modal button — works
        assert_eq!(coord.process_click(325.0, 325.0), Some(WidgetId::new("modal_btn")));
        // Point in modal layer but not on widget
        assert!(coord.is_point_in_modal_layer(150.0, 150.0));
    }

    #[test]
    fn test_text_field_integration() {
        let mut coord = make_coordinator();
        let input = make_click_at(50.0, 30.0);
        coord.begin_frame(input);

        let id = WidgetId::new("search_field");
        coord.register_text_field(id.clone(), Rect::new(10.0, 10.0, 100.0, 40.0), TextFieldConfig::text());

        let responses = coord.end_frame();
        assert!(responses.iter().any(|(wid, r)| wid == &id && r.clicked));

        // Text field should be focused after click
        assert!(coord.text_fields().is_focused(&id));
    }

    #[test]
    fn test_register_text_field_respects_default_layer() {
        // A text field registered while `set_default_layer` scopes a nested
        // render (the shape a modal/popup/dropdown body uses) must land on
        // THAT layer, not unconditionally on main — landing on main behind
        // an active modal barrier means the field's rect is registered but
        // the coordinator's z-order-aware hit test never reaches it, so a
        // click inside it is silently swallowed. Regression test for the
        // `register_text_field` hardcoded-`LayerId::main()` bug.
        let mut coord = make_coordinator();
        let input = make_click_at(50.0, 30.0);
        coord.begin_frame(input);

        let modal_layer = LayerId::new("modal");
        coord.push_layer(modal_layer.clone(), 1, true); // modal = true, blocks lower layers

        let id = WidgetId::new("modal_field");
        coord.set_default_layer(Some(modal_layer.clone()));
        coord.register_text_field(id.clone(), Rect::new(10.0, 10.0, 100.0, 40.0), TextFieldConfig::text());
        coord.set_default_layer(None);

        // A plain widget left on main (unscoped) stays behind the barrier —
        // confirms the modal really is blocking, so the field's hit below
        // is not just an artifact of an empty layer stack.
        coord.register("main_widget", Rect::new(200.0, 200.0, 40.0, 40.0), Sense::CLICK);

        assert_eq!(
            coord.widget_rect(&id).is_some(),
            true,
            "field must still be registered this frame"
        );

        let responses = coord.end_frame();
        assert!(
            responses.iter().any(|(wid, r)| wid == &id && r.clicked),
            "click on a text field registered on the modal layer must reach it, not be swallowed by the modal's own blocking barrier"
        );
        assert!(coord.text_fields().is_focused(&id));
    }

    #[test]
    fn test_register_text_field_defaults_to_main_layer() {
        // Without an overriding `set_default_layer`, behaviour is unchanged
        // from before the fix: the field lands on main, same as a plain
        // `register()` call would.
        let mut coord = make_coordinator();
        let input = make_click_at(50.0, 30.0);
        coord.begin_frame(input);

        let id = WidgetId::new("plain_field");
        coord.register_text_field(id.clone(), Rect::new(10.0, 10.0, 100.0, 40.0), TextFieldConfig::text());

        let responses = coord.end_frame();
        assert!(responses.iter().any(|(wid, r)| wid == &id && r.clicked));
        assert!(coord.text_fields().is_focused(&id));
    }

    #[test]
    fn test_click_places_caret_at_hit_character_not_just_focus() {
        // A click on a text field must move the caret to the character under
        // the pointer, not merely arm focus while leaving the caret wherever
        // it was left from a previous session. Regression test for the
        // `end_frame` click branch that used to call only `text_fields.focus`.
        let mut coord = make_coordinator();

        let id = WidgetId::new("caret_field");
        // Frame 1: register + focus via an initial click, then simulate a
        // prior edit session that left the caret at the end of "hello" (5)
        // with geometry stamped from a draw pass.
        let input1 = make_click_at(999.0, 999.0); // click elsewhere first
        coord.begin_frame(input1);
        coord.register_text_field(id.clone(), Rect::new(0.0, 0.0, 100.0, 30.0), TextFieldConfig::text());
        coord.text_fields_mut().set_text(&id, "hello");
        // char boundaries: 10px per character, 0..=5
        let positions: Vec<f64> = (0..=5).map(|i| i as f64 * 10.0).collect();
        coord.text_fields_mut().update_field(&id, (0.0, 0.0, 100.0, 30.0), positions);
        coord.end_frame();
        assert_eq!(coord.text_fields().cursor(&id), 5, "cursor starts at end of text after set_text");

        // Frame 2: click at x=12 inside the field's screen rect — nearest
        // char boundary is char index 1 (positions 10/20, midpoint 15; x=12 < 15).
        let input2 = make_click_at(12.0, 15.0);
        coord.begin_frame(input2);
        coord.register_text_field(id.clone(), Rect::new(0.0, 0.0, 100.0, 30.0), TextFieldConfig::text());
        let responses = coord.end_frame();

        assert!(responses.iter().any(|(wid, r)| wid == &id && r.clicked));
        assert!(coord.text_fields().is_focused(&id));
        assert_eq!(
            coord.text_fields().cursor(&id),
            1,
            "click must move the caret to the character nearest the click x, not leave it at the stale position 5"
        );
    }

    #[test]
    fn test_unified_focus() {
        let mut coord = make_coordinator();
        let input = make_input_at(0.0, 0.0);
        coord.begin_frame(input);

        let text_id = WidgetId::new("text1");
        coord.register_text_field(text_id.clone(), Rect::new(0.0, 0.0, 100.0, 30.0), TextFieldConfig::text());

        // Focus text field via unified method
        coord.focus_text_field(&text_id);
        assert!(coord.text_fields().is_focused(&text_id));
        assert!(coord.is_focused(&text_id));

        // Focus a non-text widget — text should blur
        let btn_id = WidgetId::new("button1");
        coord.register(btn_id.clone(), Rect::new(0.0, 40.0, 100.0, 30.0), Sense::CLICK);
        coord.set_focus(btn_id.clone());
        assert!(!coord.text_fields().is_focused(&text_id));
        assert!(coord.is_focused(&btn_id));
    }

    #[test]
    fn test_on_char_through_coordinator() {
        let mut coord = make_coordinator();
        let input = make_input_at(0.0, 0.0);
        coord.begin_frame(input);

        let id = WidgetId::new("field1");
        coord.register_text_field(id.clone(), Rect::new(0.0, 0.0, 100.0, 30.0), TextFieldConfig::text());
        coord.focus_text_field(&id);

        let action = coord.on_char('h');
        assert!(matches!(action, TextAction::TextChanged(_)));
        assert_eq!(coord.text_fields().text(&id), "h");
    }

    // -------------------------------------------------------------------------
    // WidgetKind hierarchy tests
    // -------------------------------------------------------------------------

    #[test]
    fn test_widget_kind_const_fns() {
        use WidgetKind::*;
        // Composites
        assert!(Modal.is_composite());
        assert!(BlackboxPanel.is_composite());
        assert!(!Modal.is_atomic());
        // Atomics
        assert!(Button.is_atomic());
        assert!(Custom.is_atomic());
        assert!(!Button.is_composite());
        // Blackbox
        assert!(BlackboxPanel.is_blackbox());
        assert!(!Panel.is_blackbox());
        // allows_children
        assert!(Panel.allows_children());
        assert!(Modal.allows_children());
        assert!(!BlackboxPanel.allows_children());
        assert!(!Button.allows_children());
        // blocks_lower_layers
        assert!(Modal.blocks_lower_layers());
        assert!(ContextMenu.blocks_lower_layers());
        assert!(!Panel.blocks_lower_layers());
        assert!(!Button.blocks_lower_layers());
    }

    #[test]
    fn test_register_composite_and_child_widget_kind() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(0.0, 0.0));

        let layer = LayerId::main();
        let panel_id = coord.register_composite(
            "panel",
            WidgetKind::Panel,
            Rect::new(0.0, 0.0, 200.0, 200.0),
            Sense::NONE,
            &layer,
        );

        coord.register_child(
            &panel_id,
            "btn",
            WidgetKind::Button,
            Rect::new(10.0, 10.0, 80.0, 30.0),
            Sense::CLICK,
        );

        assert_eq!(coord.widget_kind(&WidgetId::new("panel")), Some(WidgetKind::Panel));
        assert_eq!(coord.widget_kind(&WidgetId::new("btn")), Some(WidgetKind::Button));
        assert_eq!(coord.widget_parent(&WidgetId::new("btn")), Some(WidgetId::new("panel")));
        assert_eq!(coord.widget_parent(&WidgetId::new("panel")), None);
    }

    #[test]
    fn hover_path_includes_composite_parents() {
        let mut coord = make_coordinator();
        let layer = LayerId::main();
        for _ in 0..2 {
            coord.begin_frame(make_input_at(15.0, 15.0));
            let panel = coord.register_composite("panel", WidgetKind::Panel, Rect::new(0.0, 0.0, 200.0, 200.0), Sense::NONE, &layer);
            coord.register_child(&panel, "btn", WidgetKind::Button, Rect::new(10.0, 10.0, 80.0, 30.0), Sense::CLICK);
            coord.register_atomic("other", WidgetKind::Button, Rect::new(300.0, 0.0, 10.0, 10.0), Sense::CLICK, &layer);
            coord.end_frame();
        }
        assert_eq!(coord.hovered_widget(), Some(&WidgetId::new("btn")));
        assert_eq!(coord.hover_path(), vec![WidgetId::new("panel"), WidgetId::new("btn")]);
        assert!(coord.is_hover_within(&WidgetId::new("panel")));
        assert!(!coord.is_hover_within(&WidgetId::new("other")));
        assert_eq!(coord.path_of(&WidgetId::new("other")), vec![WidgetId::new("other")]);
    }

    #[test]
    fn tab_order_follows_tabindex_and_the_focus_trap() {
        let mut coord = make_coordinator();
        let layer = LayerId::main();
        let f = Sense::focusable();
        let ids = |v: Vec<WidgetId>| v.into_iter().map(|w| w.0.to_string()).collect::<Vec<_>>();
        let frame = |coord: &mut InputCoordinator, trap: bool| {
            coord.begin_frame(make_input_at(500.0, 500.0));
            for (i, n) in ["a", "b", "c", "d", "e"].iter().enumerate() {
                coord.register_atomic(*n, WidgetKind::Button, Rect::new(i as f64 * 20.0, 0.0, 10.0, 10.0), f, &layer);
            }
            coord.register_atomic("dlg", WidgetKind::Button, Rect::new(0.0, 50.0, 100.0, 100.0), Sense::CLICK, &layer);
            coord.register_atomic("ok", WidgetKind::Button, Rect::new(0.0, 60.0, 10.0, 10.0), f, &layer);
            coord.register_text_field("q", Rect::new(20.0, 60.0, 50.0, 10.0), TextFieldConfig::text());
            coord.set_tab_index(&WidgetId::new("c"), 2);
            coord.set_tab_index(&WidgetId::new("e"), 1);
            coord.set_tab_index(&WidgetId::new("b"), -1);
            coord.set_widget_parent(&WidgetId::new("ok"), &WidgetId::new("dlg"));
            coord.set_widget_parent(&WidgetId::new("q"), &WidgetId::new("dlg"));
            // A cycle is refused.
            coord.set_widget_parent(&WidgetId::new("dlg"), &WidgetId::new("ok"));
            if trap {
                coord.set_focus_trap(Some(&WidgetId::new("dlg")));
            }
            coord.end_frame();
        };
        frame(&mut coord, false);
        // Positive first (ascending), then 0 in registration order; -1 out.
        assert_eq!(ids(coord.tab_order()), ["e", "c", "a", "d", "ok", "q"]);
        assert_eq!(ids(coord.focusable_ids(None)), ["e", "c", "a", "d", "ok", "q", "b"]);
        assert_eq!(coord.path_of(&WidgetId::new("q")), vec![WidgetId::new("dlg"), WidgetId::new("q")]);
        assert_eq!(coord.widget_parent(&WidgetId::new("dlg")), None);
        coord.focus_next();
        assert_eq!(coord.focused_widget(), Some(&WidgetId::new("e")));
        coord.focus_prev();
        assert_eq!(coord.focused_widget(), Some(&WidgetId::new("q")), "Shift+Tab wraps to the last stop");
        // The trap keeps Tab inside the dialog; a focus outside enters at its first stop.
        frame(&mut coord, true);
        coord.set_focus(WidgetId::new("a"));
        coord.focus_next();
        assert_eq!(coord.focused_widget(), Some(&WidgetId::new("ok")));
        coord.focus_next();
        assert_eq!(coord.focused_widget(), Some(&WidgetId::new("q")));
        coord.focus_next();
        assert_eq!(coord.focused_widget(), Some(&WidgetId::new("ok")), "wraps inside the trap");
        coord.focus_prev();
        coord.focus_prev();
        assert_eq!(coord.focused_widget(), Some(&WidgetId::new("ok")));
        // The trap and the tabindex values last one frame.
        coord.begin_frame(make_input_at(500.0, 500.0));
        assert!(coord.focus_trap().is_none());
        assert_eq!(coord.tab_index(&WidgetId::new("c")), 0);
    }

    #[test]
    #[should_panic(expected = "not registered this frame")]
    fn test_register_child_nonexistent_parent_panics() {
        use crate::types::CompositeId;
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(0.0, 0.0));

        // Construct a CompositeId whose underlying WidgetId was never registered.
        // This is intentionally testing the runtime panic path.
        let ghost = CompositeId(WidgetId::new("ghost"));
        coord.register_child(
            &ghost,
            "btn",
            WidgetKind::Button,
            Rect::new(0.0, 0.0, 50.0, 30.0),
            Sense::CLICK,
        );
    }

    #[test]
    #[should_panic(expected = "does not allow children")]
    fn test_register_child_blackbox_parent_panics() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(0.0, 0.0));

        let layer = LayerId::main();
        let bb_id = coord.register_composite(
            "chart",
            WidgetKind::BlackboxPanel,
            Rect::new(0.0, 0.0, 500.0, 400.0),
            Sense::NONE,
            &layer,
        );

        coord.register_child(
            &bb_id,
            "inner_btn",
            WidgetKind::Button,
            Rect::new(10.0, 10.0, 60.0, 30.0),
            Sense::CLICK,
        );
    }

    #[test]
    fn test_register_atomic_hit_test() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(50.0, 20.0));

        coord.register_atomic(
            "sep",
            WidgetKind::Separator,
            Rect::new(0.0, 0.0, 200.0, 40.0),
            Sense::HOVER,
            &LayerId::main(),
        );

        assert_eq!(coord.widget_kind(&WidgetId::new("sep")), Some(WidgetKind::Separator));
        let hit = coord.hit_test_at(50.0, 20.0);
        assert!(hit.is_some());
        assert_eq!(hit.unwrap().id, WidgetId::new("sep"));
    }

    #[test]
    fn test_is_over_ui_false_for_blackbox() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(100.0, 100.0));

        coord.register_composite(
            "canvas",
            WidgetKind::BlackboxPanel,
            Rect::new(0.0, 0.0, 400.0, 300.0),
            Sense::NONE,
            &LayerId::main(),
        );

        // Trigger hover state update
        coord.end_frame();

        // Next frame — same position
        coord.begin_frame(make_input_at(100.0, 100.0));
        coord.register_composite(
            "canvas",
            WidgetKind::BlackboxPanel,
            Rect::new(0.0, 0.0, 400.0, 300.0),
            Sense::NONE,
            &LayerId::main(),
        );

        // BlackboxPanel at point — is_over_ui must return false
        assert!(!coord.is_over_ui());
    }

    #[test]
    fn test_is_over_ui_true_for_child_of_panel() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(20.0, 20.0));

        let layer = LayerId::main();
        let panel_id = coord.register_composite(
            "sidebar",
            WidgetKind::Sidebar,
            Rect::new(0.0, 0.0, 100.0, 200.0),
            Sense::NONE,
            &layer,
        );
        coord.register_child(
            &panel_id,
            "item",
            WidgetKind::Item,
            Rect::new(5.0, 10.0, 90.0, 30.0),
            Sense::CLICK,
        );

        coord.end_frame();

        coord.begin_frame(make_input_at(20.0, 20.0));
        let panel_id2 = coord.register_composite(
            "sidebar",
            WidgetKind::Sidebar,
            Rect::new(0.0, 0.0, 100.0, 200.0),
            Sense::NONE,
            &layer,
        );
        coord.register_child(
            &panel_id2,
            "item",
            WidgetKind::Item,
            Rect::new(5.0, 10.0, 90.0, 30.0),
            Sense::CLICK,
        );

        // Cursor at (20, 20) is inside the Item child — is_over_ui must be true
        assert!(coord.is_over_ui());
    }

    #[test]
    fn test_backward_compat_register_uses_custom_kind() {
        let mut coord = make_coordinator();
        coord.begin_frame(make_input_at(50.0, 20.0));

        coord.register("btn", Rect::new(0.0, 0.0, 100.0, 40.0), Sense::CLICK);

        assert_eq!(coord.widget_kind(&WidgetId::new("btn")), Some(WidgetKind::Custom));
        assert_eq!(coord.widget_parent(&WidgetId::new("btn")), None);
    }

    // -------------------------------------------------------------------
    // Regression: `widget_state()` reaching `Pressed` through the ordinary
    // public API (`begin_frame` alone — no private-field poke). Covers the
    // H0 bug where `begin_frame`/`begin_frame_widgets_only` never baked
    // `HoverState::mouse_pressed`, so `widget_state()` could never return
    // `Pressed` outside this crate's own tests.
    //
    // `widget_state()` reads a hover/press bake computed from the PREVIOUS
    // frame's widget registrations (see `begin_frame`'s own doc comment —
    // deliberate, fixes a z-order leak), so every scenario here drives at
    // least two frames: one to register the widget so the next frame's
    // bake can see it, then the frame(s) under test.
    // -------------------------------------------------------------------

    /// Drive one `begin_frame` + `register` cycle at `pos` with the given
    /// button state, using only the public `InputState`/`begin_frame` API.
    fn step(coord: &mut InputCoordinator, btn: &WidgetId, rect: Rect, pos: (f64, f64), button_down: Option<MouseButton>) {
        let mut input = make_input_at(pos.0, pos.1);
        input.pointer.button_down = button_down;
        coord.begin_frame(input);
        coord.register(btn.clone(), rect, Sense::CLICK);
    }

    #[test]
    fn test_widget_state_pressed_when_press_starts_on_widget() {
        let mut coord = make_coordinator();
        let btn = WidgetId::new("btn");
        let rect = Rect::new(0.0, 0.0, 100.0, 40.0);
        let pos = (50.0, 20.0);

        // Frame 1: register so frame 2's hover bake can see the widget.
        step(&mut coord, &btn, rect, pos, None);
        // Frame 2: bake now sees frame 1's registration under the pointer.
        step(&mut coord, &btn, rect, pos, None);
        assert_eq!(coord.widget_state(&btn), WidgetState::Hovered);

        // Frame 3: button goes down while still over the widget — the
        // press originates here, so this frame must report Pressed.
        step(&mut coord, &btn, rect, pos, Some(MouseButton::Left));
        assert_eq!(coord.widget_state(&btn), WidgetState::Pressed);
    }

    #[test]
    fn test_widget_state_not_pressed_when_dragged_in_from_elsewhere() {
        let mut coord = make_coordinator();
        let btn = WidgetId::new("btn");
        let rect = Rect::new(0.0, 0.0, 100.0, 40.0);
        let elsewhere = (500.0, 500.0);
        let on_widget = (50.0, 20.0);

        // Frames 1-2: pointer stays away from the widget, button up.
        step(&mut coord, &btn, rect, elsewhere, None);
        step(&mut coord, &btn, rect, elsewhere, None);
        assert_eq!(coord.widget_state(&btn), WidgetState::Normal);

        // Frame 3: button goes down away from the widget — press origin is
        // NOT this widget.
        step(&mut coord, &btn, rect, elsewhere, Some(MouseButton::Left));
        assert_eq!(coord.widget_state(&btn), WidgetState::Normal);

        // Frame 4: pointer moves onto the widget while the button is still
        // held — must NOT show Pressed, only (at most) Hovered, since the
        // press did not start on this widget.
        step(&mut coord, &btn, rect, on_widget, Some(MouseButton::Left));
        assert_eq!(coord.widget_state(&btn), WidgetState::Hovered);
    }

    #[test]
    fn test_widget_state_not_pressed_after_release() {
        let mut coord = make_coordinator();
        let btn = WidgetId::new("btn");
        let rect = Rect::new(0.0, 0.0, 100.0, 40.0);
        let pos = (50.0, 20.0);

        // Frames 1-2: warm up hover, then press starts on the widget.
        step(&mut coord, &btn, rect, pos, None);
        step(&mut coord, &btn, rect, pos, None);
        assert_eq!(coord.widget_state(&btn), WidgetState::Hovered);

        step(&mut coord, &btn, rect, pos, Some(MouseButton::Left));
        assert_eq!(coord.widget_state(&btn), WidgetState::Pressed);

        // Button released — must fall back to Hovered, never Pressed, and
        // the cleared press-origin must not resurrect Pressed on a later
        // frame where the button is still up.
        step(&mut coord, &btn, rect, pos, None);
        assert_eq!(coord.widget_state(&btn), WidgetState::Hovered);

        step(&mut coord, &btn, rect, pos, None);
        assert_eq!(coord.widget_state(&btn), WidgetState::Hovered);
    }

    // -------------------------------------------------------------------
    // Text input: drag-select, click-to-caret, multi-click
    // -------------------------------------------------------------------

    const FIELD: Rect = Rect { x: 0.0, y: 0.0, width: 200.0, height: 30.0 };

    /// One frame over a text field holding `text` (10 px per char):
    /// pointer at `pos`, `down` held, `clicked` = a release this frame,
    /// `time` stamped (seconds).
    fn text_frame(
        coord: &mut InputCoordinator,
        id: &WidgetId,
        text: &str,
        pos: (f64, f64),
        down: bool,
        clicked: bool,
        time: f64,
    ) -> Vec<(WidgetId, WidgetResponse)> {
        let mut input = InputState::default();
        input.pointer.pos = Some(pos);
        input.pointer.button_down = if down { Some(MouseButton::Left) } else { None };
        input.pointer.clicked = if clicked { Some(MouseButton::Left) } else { None };
        input.time = time;
        coord.begin_frame(input);
        let fresh = !coord.text_fields().has_field(id);
        coord.register_text_field(id.clone(), FIELD, TextFieldConfig::text());
        if fresh {
            coord.text_fields_mut().set_text(id, text);
        }
        let n = text.chars().count();
        let positions: Vec<f64> = (0..=n).map(|i| i as f64 * 10.0).collect();
        coord.text_fields_mut().update_field(id, (FIELD.x, FIELD.y, FIELD.width, FIELD.height), positions);
        coord.end_frame()
    }

    #[test]
    fn test_text_input_drag_select_survives_release() {
        let mut coord = make_coordinator();
        let id = WidgetId::new("drag_field");
        let text = "hello world";
        // press at char boundary 1, drag to 5, release there
        text_frame(&mut coord, &id, text, (12.0, 15.0), true, false, 0.0);
        text_frame(&mut coord, &id, text, (30.0, 15.0), true, false, 0.0);
        text_frame(&mut coord, &id, text, (48.0, 15.0), true, false, 0.0);
        let responses = text_frame(&mut coord, &id, text, (48.0, 15.0), false, true, 0.0);
        // the widget still reports the release as it always did
        assert!(responses.iter().any(|(w, r)| w == &id && r.clicked));
        assert!(coord.text_fields().is_focused(&id));
        assert_eq!(coord.text_fields().selection_range(&id), Some((1, 5)), "release after a drag keeps the selection");
        assert_eq!(coord.text_fields().copy_selection().as_deref(), Some("ello"));
    }

    #[test]
    fn test_text_input_backward_drag_released_outside_the_field_keeps_the_selection() {
        let mut coord = make_coordinator();
        let id = WidgetId::new("drag_field");
        let text = "hello world";
        text_frame(&mut coord, &id, text, (78.0, 15.0), true, false, 0.0);
        text_frame(&mut coord, &id, text, (40.0, 15.0), true, false, 0.0);
        // released left of and below the field: clamps to char 0
        text_frame(&mut coord, &id, text, (-20.0, 80.0), false, true, 0.0);
        assert_eq!(coord.text_fields().selection_range(&id), Some((0, 8)));
        assert_eq!(coord.text_fields().cursor(&id), 0);
    }

    #[test]
    fn test_text_input_host_driven_drag_select_survives_release() {
        // A host that drives the store itself (on_drag_start / move / end,
        // as the desktop input bridge does) must not have its selection
        // collapsed by the coordinator's release handling.
        let mut coord = make_coordinator();
        let id = WidgetId::new("host_field");
        let text = "hello world";
        text_frame(&mut coord, &id, text, (0.0, 15.0), false, false, 0.0);
        coord.text_fields_mut().on_drag_start(22.0, 15.0);
        text_frame(&mut coord, &id, text, (22.0, 15.0), true, false, 0.0);
        coord.text_fields_mut().on_drag_move(70.0);
        text_frame(&mut coord, &id, text, (70.0, 15.0), true, false, 0.0);
        coord.text_fields_mut().on_drag_end();
        text_frame(&mut coord, &id, text, (70.0, 15.0), false, true, 0.0);
        assert_eq!(coord.text_fields().selection_range(&id), Some((2, 7)));
    }

    #[test]
    fn test_plain_click_places_caret_and_clears_selection() {
        let mut coord = make_coordinator();
        let id = WidgetId::new("click_field");
        let text = "hello world";
        text_frame(&mut coord, &id, text, (12.0, 15.0), true, false, 0.0);
        text_frame(&mut coord, &id, text, (48.0, 15.0), true, false, 0.0);
        text_frame(&mut coord, &id, text, (48.0, 15.0), false, true, 0.0);
        assert!(coord.text_fields().selection_range(&id).is_some());

        // a press and release in place (jitter under the drag threshold)
        text_frame(&mut coord, &id, text, (71.0, 15.0), true, false, 0.0);
        text_frame(&mut coord, &id, text, (73.0, 16.0), true, false, 0.0);
        text_frame(&mut coord, &id, text, (73.0, 16.0), false, true, 0.0);
        assert_eq!(coord.text_fields().selection_range(&id), None);
        assert_eq!(coord.text_fields().cursor(&id), 7);

        // a click inside one frame, the way the old tests drive it
        text_frame(&mut coord, &id, text, (22.0, 15.0), false, true, 0.0);
        assert_eq!(coord.text_fields().cursor(&id), 2);
        assert_eq!(coord.text_fields().selection_range(&id), None);
    }

    #[test]
    fn test_double_click_selects_a_word_and_triple_a_line() {
        let mut coord = make_coordinator();
        let id = WidgetId::new("multi_field");
        let text = "привет мир";
        // x = 88 is the right half of 'и': the word under it, not the end
        text_frame(&mut coord, &id, text, (88.0, 15.0), false, true, 1.0);
        assert_eq!(coord.text_fields().selection_range(&id), None);
        assert_eq!(coord.text_fields().cursor(&id), 9);
        let r = text_frame(&mut coord, &id, text, (88.0, 15.0), false, true, 1.1);
        assert!(r.iter().any(|(w, r)| w == &id && r.double_clicked));
        assert_eq!(coord.text_fields().selection_range(&id), Some((7, 10)));
        assert_eq!(coord.text_fields().copy_selection().as_deref(), Some("мир"));
        let r = text_frame(&mut coord, &id, text, (88.0, 15.0), false, true, 1.2);
        assert!(r.iter().any(|(w, r)| w == &id && r.triple_clicked));
        assert_eq!(coord.text_fields().selection_range(&id), Some((0, 10)));
    }

    #[test]
    fn test_unstamped_time_never_multi_clicks_a_text_input() {
        // Hosts that do not stamp `InputState::time` keep the old behaviour:
        // every click places the caret.
        let mut coord = make_coordinator();
        let id = WidgetId::new("unstamped");
        let text = "hello world";
        for _ in 0..3 {
            text_frame(&mut coord, &id, text, (22.0, 15.0), false, true, 0.0);
            assert_eq!(coord.text_fields().selection_range(&id), None);
            assert_eq!(coord.text_fields().cursor(&id), 2);
        }
    }
}

/// DOM-parity cursor rules: role defaults, declared overrides, the modal barrier, capture.
#[cfg(test)]
mod cursor_tests {
    use super::*;
    use crate::input::driver::CoordinatorDriver;
    use crate::CursorIcon as C;

    #[test]
    fn cursor_follows_role_override_modal_barrier_and_capture() {
        let mut c = InputCoordinator::new();
        let main = LayerId::main();
        c.register_atomic("btn", WidgetKind::Button, Rect::new(0.0, 0.0, 50.0, 20.0), Sense::CLICK, &main);
        c.register_atomic("split", WidgetKind::Splitter, Rect::new(100.0, 0.0, 8.0, 300.0), Sense::DRAG, &main);
        c.register_atomic("body", WidgetKind::Text, Rect::new(200.0, 0.0, 100.0, 100.0), Sense::CLICK, &main);
        c.register_atomic("link", WidgetKind::Link, Rect::new(210.0, 10.0, 30.0, 14.0), Sense::CLICK, &main);
        assert_eq!(c.cursor_at(10.0, 10.0), C::PointingHand);
        assert_eq!(c.cursor_at(104.0, 100.0), C::ResizeHorizontal);
        assert_eq!(c.cursor_at(250.0, 50.0), C::Text);
        assert_eq!(c.cursor_at(215.0, 15.0), C::PointingHand);
        assert_eq!(c.cursor_at(500.0, 500.0), C::Default);
        c.set_widget_cursor(&WidgetId::from("body"), C::Copy);
        assert_eq!(c.cursor_at(250.0, 50.0), C::Copy);
        // A modal: backdrop + card swallow everything below with the arrow; only its own
        // controls get the hand.
        let m = LayerId::modal();
        c.push_layer_ex(m.clone(), 100, true, false);
        c.register_atomic("scrim", WidgetKind::Backdrop, Rect::new(0.0, 0.0, 1000.0, 1000.0), Sense::CLICK, &m);
        c.register_atomic("card", WidgetKind::Surface, Rect::new(0.0, 0.0, 400.0, 300.0), Sense::CLICK, &m);
        c.register_atomic("ok", WidgetKind::Button, Rect::new(300.0, 250.0, 60.0, 30.0), Sense::CLICK, &m);
        assert_eq!(c.cursor_at(10.0, 10.0), C::Default, "button under the card");
        assert_eq!(c.cursor_at(600.0, 600.0), C::Default, "backdrop");
        assert_eq!(c.cursor_at(310.0, 260.0), C::PointingHand);
        assert_eq!(c.hit_test_now(10.0, 10.0), Some(WidgetId::from("card")));
        // Captured: the grabbing splitter's cursor wins wherever the pointer is.
        c.grab_pointer("split");
        assert_eq!(c.cursor_at(600.0, 600.0), C::ResizeHorizontal);
        c.release_pointer();
        assert_eq!(WidgetKind::Splitter.cursor(Rect::new(0.0, 0.0, 300.0, 6.0)), C::ResizeVertical);
    }
}

/// `touch_capture_at`: only the topmost widget's own `Sense::touch` captures a finger.
#[cfg(test)]
mod touch_capture_tests {
    use super::*;

    #[test]
    fn touch_capture_is_the_topmost_touch_widget_only() {
        let mut c = InputCoordinator::new();
        let main = LayerId::main();
        c.register_atomic("chart", WidgetKind::Button, Rect::new(0.0, 100.0, 390.0, 400.0), Sense::CLICK.with_touch().with_gesture(), &main);
        c.register_atomic("zoom", WidgetKind::Button, Rect::new(330.0, 110.0, 50.0, 30.0), Sense::CLICK, &main);
        c.register_atomic("list", WidgetKind::Button, Rect::new(0.0, 520.0, 390.0, 200.0), Sense::CLICK, &main);
        assert_eq!(c.touch_capture_at(100.0, 300.0), Some(WidgetId::new("chart")));
        assert_eq!(c.touch_capture_at(350.0, 120.0), None, "a button over the chart keeps its tap");
        assert_eq!(c.touch_capture_at(100.0, 600.0), None, "an ordinary widget does not capture");
        assert_eq!(c.touch_capture_at(100.0, 50.0), None, "nothing there");
        // A modal over the chart takes the finger.
        let modal = LayerId::new("modal");
        c.push_layer_ex(modal.clone(), 100, true, false);
        c.register_atomic("dialog", WidgetKind::Button, Rect::new(20.0, 200.0, 350.0, 200.0), Sense::CLICK, &modal);
        assert_eq!(c.touch_capture_at(100.0, 300.0), None, "behind the modal");
    }
}
