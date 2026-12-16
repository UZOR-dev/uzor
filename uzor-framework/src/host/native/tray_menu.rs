//! The declarative native tray context menu: the app names a title, rows and their
//! stable [`TrayItemId`]s; the host draws and hit-tests them with uzor's context-menu
//! composite ([`ContextMenuState`] / [`ContextMenuView`] / [`ContextMenuSettings`], its
//! input registration and its token themes). A pick travels the ordinary
//! [`HostEvent::Tray`](crate::HostEvent::Tray) path, so an app answers a styled row
//! exactly like an OS menu row — no drawing and no hit-testing of its own.
//!
//! Opt-in through [`NativeOptions::tray_menu`](super::NativeOptions::tray_menu). Without
//! it the tray keeps the OS menu built from [`TraySpec::items`](super::TraySpec::items)
//! and the hover / taskbar widgets are untouched.
//!
//! With it the styled menu *replaces* the OS menu: on Windows and macOS the icon is
//! built without one, so a right-click on the icon opens the flyout; a Linux
//! StatusNotifier item reports no icon clicks, so it gets a single OS entry
//! ([`TRAY_MENU_ID`], labelled [`TrayMenuSpec::os_menu_label`]) that opens the same
//! flyout. Declare the rows here, not in `TraySpec::items`.
//!
//! A row may carry a second label ([`TrayMenuEntry::visible_label`]) shown while one of
//! the app's windows is on screen: the Open / Close pair follows the real window state,
//! and the pick still arrives as the one stable id.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use uzor::input::InputCoordinator;
use uzor::tokens::{BuiltinSet, Tokens, TokenTheme};
use uzor::ui::widgets::composite::context_menu::{
    self, ContextMenuItem, ContextMenuKey, ContextMenuRenderKind, ContextMenuSettings,
    ContextMenuState, ContextMenuView, DefaultContextMenuStyle,
    handle_context_menu_keyboard, register_input_coordinator_context_menu,
};
use uzor::{LayerId, WidgetId};

use super::tray::{IconRect, TrayEvent, TrayMenuItem};
use super::tray_widget::{flyout_position, guarded, monitor_for, HIDE_DELAY, IDLE_HIDE};
use crate::types::ids::TrayItemId;
use crate::{ContextMenuEntry, ContextMenuModel};

/// The OS menu entry a Linux StatusNotifier item carries to open the styled menu.
/// Its pick opens the flyout and does not reach the app.
pub const TRAY_MENU_ID: TrayItemId = TrayItemId(u32::MAX - 8);

/// The composite's widget id; its rows are registered as `"{MENU_WIDGET_ID}:item:{i}"`.
const MENU_WIDGET_ID: &str = "tray-menu";

/// One row of the tray menu. Pure declaration: the host draws and hit-tests it.
#[derive(Clone, Debug, PartialEq)]
pub struct TrayMenuEntry {
    /// Stable id delivered as [`HostEvent::Tray`](crate::HostEvent::Tray).
    pub id: TrayItemId,
    /// Visible label.
    pub label: String,
    /// Label shown instead while one of the app's windows is on screen (Open / Close).
    /// `None`: the label never changes with window visibility.
    pub visible_label: Option<String>,
    /// Greyed out, not clickable.
    pub enabled: bool,
    /// Drawn in the theme's danger colour (quit, delete).
    pub danger: bool,
    /// A separator line after this row.
    pub separator_after: bool,
}

impl TrayMenuEntry {
    /// An enabled row with a fixed label.
    pub fn new(id: TrayItemId, label: impl Into<String>) -> Self {
        TrayMenuEntry {
            id,
            label: label.into(),
            visible_label: None,
            enabled: true,
            danger: false,
            separator_after: false,
        }
    }

    /// A row whose label follows the app's window visibility: `hidden` while no window
    /// is on screen, `visible` while one is. One id for both picks.
    pub fn window(id: TrayItemId, hidden: impl Into<String>, visible: impl Into<String>) -> Self {
        TrayMenuEntry { visible_label: Some(visible.into()), ..Self::new(id, hidden) }
    }

    /// Greyed out, not clickable.
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }

    /// Drawn in the danger colour.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// A separator line after this row.
    pub fn separator_after(mut self) -> Self {
        self.separator_after = true;
        self
    }

    /// The label to show now.
    fn label_now(&self, window_visible: bool) -> &str {
        if window_visible {
            self.visible_label.as_deref().unwrap_or(&self.label)
        } else {
            &self.label
        }
    }
}

/// The app's whole tray menu declaration. Every field can change at run time through
/// [`TrayMenuHandle`].
#[derive(Clone, Debug, PartialEq)]
pub struct TrayMenuSpec {
    /// Optional title row above the items.
    pub title: Option<String>,
    /// Rows, top to bottom.
    pub items: Vec<TrayMenuEntry>,
    /// Dark or light: picks the composite's built-in token set.
    pub dark: bool,
    /// The Linux OS entry that opens this menu (Windows and macOS open it by
    /// right-clicking the icon and carry no OS menu).
    pub os_menu_label: String,
}

impl Default for TrayMenuSpec {
    fn default() -> Self {
        TrayMenuSpec { title: None, items: Vec::new(), dark: true, os_menu_label: "Menu".into() }
    }
}

impl TrayMenuSpec {
    /// A menu of `items` with no title.
    pub fn new(items: Vec<TrayMenuEntry>) -> Self {
        TrayMenuSpec { items, ..Self::default() }
    }

    /// Set the title row.
    pub fn title(mut self, t: impl Into<String>) -> Self {
        self.title = Some(t.into());
        self
    }

    /// Light tokens instead of dark.
    pub fn light(mut self) -> Self {
        self.dark = false;
        self
    }

    /// The same declaration in the kernel's overlay vocabulary ([`ContextMenuModel`]),
    /// for an app that also shows this menu as an in-window overlay. The tray keeps its
    /// own rows because the native host routes a stable [`TrayItemId`] per row, and a
    /// row may be danger-styled or flip its label with window visibility — neither of
    /// which a `ContextMenuEntry` carries.
    pub fn context_menu_model(&self, window_visible: bool) -> ContextMenuModel {
        let mut items = Vec::new();
        for e in &self.items {
            items.push(ContextMenuEntry::Item { label: e.label_now(window_visible).to_string(), disabled: !e.enabled });
            if e.separator_after {
                items.push(ContextMenuEntry::Separator);
            }
        }
        ContextMenuModel { title: self.title.clone(), items }
    }
}

#[derive(Default)]
struct Shared {
    spec: TrayMenuSpec,
    rev: u64,
    /// `Some(true)`: open the menu; `Some(false)`: close it.
    show: Option<bool>,
}

/// The app's side of the tray menu: cheap to clone, usable from any thread. An update
/// that changes something wakes the host loop.
#[derive(Clone, Default)]
pub struct TrayMenuHandle {
    inner: Arc<Mutex<Shared>>,
}

impl std::fmt::Debug for TrayMenuHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrayMenuHandle").field("rev", &self.lock().rev).finish()
    }
}

impl TrayMenuHandle {
    /// A handle starting from `spec`.
    pub fn new(spec: TrayMenuSpec) -> Self {
        TrayMenuHandle { inner: Arc::new(Mutex::new(Shared { spec, rev: 1, show: None })) }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Change the declaration; the host is woken only when something changed.
    pub fn update(&self, f: impl FnOnce(&mut TrayMenuSpec)) {
        let changed = {
            let mut g = self.lock();
            let before = g.spec.clone();
            f(&mut g.spec);
            let ch = g.spec != before;
            if ch {
                g.rev += 1;
            }
            ch
        };
        if changed {
            crate::platform::wake();
        }
    }

    /// Relabel a row (a language switch, a changed count). On a
    /// [`window`](TrayMenuEntry::window) row this is the label shown while no window is
    /// on screen; its `visible_label` is left alone.
    pub fn set_label(&self, id: TrayItemId, label: impl Into<String>) {
        let label = label.into();
        self.update(|s| {
            if let Some(e) = s.items.iter_mut().find(|e| e.id == id) {
                e.label = label;
            }
        });
    }

    /// Enable or grey out a row.
    pub fn set_enabled(&self, id: TrayItemId, enabled: bool) {
        self.update(|s| {
            if let Some(e) = s.items.iter_mut().find(|e| e.id == id) {
                e.enabled = enabled;
            }
        });
    }

    /// The current declaration.
    pub fn spec(&self) -> TrayMenuSpec {
        self.lock().spec.clone()
    }

    /// Open the menu at the tray icon now (a shortcut, a test).
    pub fn show(&self) {
        let mut g = self.lock();
        g.show = Some(true);
        drop(g);
        crate::platform::wake();
    }

    /// Close the menu.
    pub fn hide(&self) {
        let mut g = self.lock();
        g.show = Some(false);
        drop(g);
        crate::platform::wake();
    }

    fn take(&self, seen: u64) -> Option<(u64, TrayMenuSpec)> {
        let g = self.lock();
        (g.rev != seen).then(|| (g.rev, g.spec.clone()))
    }

    fn take_show(&self) -> Option<bool> {
        self.lock().show.take()
    }
}

/// The composite's per-frame view of the declaration. Labels are borrowed from `spec`,
/// so a window-visibility flip costs no allocation. The composite registers and reports
/// rows by index; the tray's stable id stays in the spec and is resolved from that index
/// ([`pick`]), so the view's own `action` string carries nothing here.
fn view_items(spec: &TrayMenuSpec, window_visible: bool) -> Vec<ContextMenuItem<'_>> {
    spec.items
        .iter()
        .map(|e| ContextMenuItem {
            action: "",
            label: e.label_now(window_visible),
            icon: None,
            danger: e.danger,
            separator_after: e.separator_after,
            enabled: e.enabled,
        })
        .collect()
}

/// The composite's settings: uzor's built-in token theme, its default geometry.
fn menu_settings(dark: bool) -> ContextMenuSettings {
    ContextMenuSettings {
        theme: Box::new(TokenTheme::new(Tokens::builtin(if dark { BuiltinSet::Dark } else { BuiltinSet::Light }))),
        style: Box::<DefaultContextMenuStyle>::default(),
    }
}

/// The row a composite hit belongs to (`"{MENU_WIDGET_ID}:item:{i}"`).
fn row_of(hit: Option<WidgetId>) -> Option<usize> {
    hit?.as_str().strip_prefix(MENU_WIDGET_ID)?.strip_prefix(":item:")?.parse().ok()
}

/// The stable id of row `i`, when the row is enabled.
fn pick(spec: &TrayMenuSpec, i: usize) -> Option<TrayItemId> {
    spec.items.get(i).filter(|e| e.enabled).map(|e| e.id)
}

/// A row activates only on a left-button release — the composite's own click
/// semantics; other buttons and presses never pick.
fn activates(state: winit::event::ElementState, button: winit::event::MouseButton) -> bool {
    state == winit::event::ElementState::Released && button == winit::event::MouseButton::Left
}

/// The menu's panel size in logical px, shadow included: the window is the panel plus
/// the composite's own shadow offset so the shadow is never clipped.
fn panel_size(spec: &TrayMenuSpec, window_visible: bool) -> (f64, f64) {
    let items = view_items(spec, window_visible);
    let view = ContextMenuView { items: &items, target_id: None, title: spec.title.as_deref() };
    let settings = menu_settings(spec.dark);
    let (w, h) = context_menu::measure(&view, &settings, &ContextMenuRenderKind::Default);
    let (sx, sy) = settings.style.shadow_offset();
    (w + sx, h + sy)
}

/// The host's tray menu state: one flyout window, the composite's state and coordinator.
pub(crate) struct TrayMenu {
    handle: TrayMenuHandle,
    rev: u64,
    spec: TrayMenuSpec,
    /// One of the app's windows is on screen: a `visible_label` row reads its second word.
    window_visible: bool,
    flyout: Option<MenuFlyout>,
}

struct MenuFlyout {
    window: Arc<winit::window::Window>,
    rs: uzor_render_hub::WindowRenderState,
    state: ContextMenuState,
    coord: InputCoordinator,
    /// Panel size in logical px (shadow included); a new size means a new window.
    size: (f64, f64),
    visible: bool,
    inside: bool,
    entered: bool,
    hide_at: Option<Instant>,
    dirty: bool,
    cursor: Option<(f64, f64)>,
}

impl TrayMenu {
    pub(crate) fn new(handle: TrayMenuHandle) -> Self {
        let spec = handle.spec();
        TrayMenu { handle, rev: 0, spec, window_visible: false, flyout: None }
    }

    /// The OS entry to add to the tray, if the platform needs one (Linux).
    pub(crate) fn menu_item(&self) -> Option<TrayMenuItem> {
        #[cfg(target_os = "linux")]
        {
            return Some(TrayMenuItem { id: TRAY_MENU_ID, label: self.spec.os_menu_label.clone(), enabled: true });
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    }

    pub(crate) fn owns(&self, id: winit::window::WindowId) -> bool {
        self.flyout.as_ref().is_some_and(|f| f.window.id() == id)
    }

    /// Take the app's changes and its open / close requests.
    pub(crate) fn poll(&mut self, el: &winit::event_loop::ActiveEventLoop, hub: &uzor_render_hub::RenderHub, icon: Option<IconRect>, window_visible: bool) {
        if let Some((rev, spec)) = self.handle.take(self.rev) {
            self.rev = rev;
            self.spec = spec;
            if let Some(f) = self.flyout.as_mut() {
                f.dirty = true;
            }
        }
        if self.window_visible != window_visible {
            self.window_visible = window_visible;
            if let Some(f) = self.flyout.as_mut().filter(|f| f.visible) {
                f.dirty = true;
            }
        }
        match self.handle.take_show() {
            Some(true) => self.show(el, hub, icon),
            Some(false) => self.hide(),
            None => {}
        }
    }

    /// A tray icon event: a right-click opens the menu (Windows, macOS), the Linux OS
    /// entry opens the same one.
    pub(crate) fn on_tray(&mut self, ev: &TrayEvent, icon: Option<IconRect>, el: &winit::event_loop::ActiveEventLoop, hub: &uzor_render_hub::RenderHub) {
        match ev {
            TrayEvent::LeftClick => self.hide(),
            TrayEvent::RightClick => self.show(el, hub, icon),
            TrayEvent::MenuClick(id) if *id == TRAY_MENU_ID => self.show(el, hub, icon),
            _ => {}
        }
    }

    fn show(&mut self, el: &winit::event_loop::ActiveEventLoop, hub: &uzor_render_hub::RenderHub, icon: Option<IconRect>) {
        if self.spec.items.is_empty() {
            return;
        }
        let size = panel_size(&self.spec, self.window_visible);
        if self.flyout.as_ref().is_some_and(|f| f.size != size) {
            self.flyout = None;
        }
        if self.flyout.is_none() {
            match make_menu_window(el, hub, size) {
                Ok(f) => self.flyout = Some(f),
                Err(e) => {
                    log::warn!("tray menu: {e}");
                    return;
                }
            }
        }
        let Some(f) = self.flyout.as_mut() else { return };
        let scale = f.window.scale_factor();
        let mon = monitor_for(el, icon);
        let (x, y) = flyout_position(icon, mon, (size.0 * scale, size.1 * scale), scale);
        f.window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
        // The window is the panel: the composite draws at its origin, the host already
        // clamped the window to the monitor.
        f.state.open_raw(0.0, 0.0, None);
        f.size = size;
        f.hide_at = Some(Instant::now() + IDLE_HIDE);
        f.entered = false;
        f.dirty = true;
        if !f.visible {
            f.visible = true;
            f.window.set_visible(true);
        }
        f.window.request_redraw();
    }

    pub(super) fn hide(&mut self) {
        if let Some(f) = self.flyout.as_mut().filter(|f| f.visible) {
            f.visible = false;
            f.inside = false;
            f.hide_at = None;
            f.state.close();
            f.window.set_visible(false);
        }
    }

    /// A window event of the menu. `Some(id)`: a row was picked, deliver it as a tray
    /// menu selection.
    pub(crate) fn window_event(&mut self, ev: &winit::event::WindowEvent) -> Option<TrayItemId> {
        use winit::event::{ElementState, WindowEvent};
        let f = self.flyout.as_mut()?;
        match ev {
            WindowEvent::CursorEntered { .. } => {
                f.inside = true;
                f.entered = true;
                f.hide_at = None;
            }
            WindowEvent::CursorLeft { .. } => {
                f.inside = false;
                f.hide_at = Some(Instant::now() + HIDE_DELAY);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let scale = f.window.scale_factor();
                let (x, y) = (position.x / scale, position.y / scale);
                f.cursor = Some((x, y));
                let row = row_of(f.coord.hit_test_now(x, y));
                if f.state.hovered_index != row {
                    f.state.set_hovered(row);
                    f.dirty = true;
                }
            }
            WindowEvent::MouseInput { state, button, .. } if activates(*state, *button) => {
                let picked = f.cursor.and_then(|(x, y)| row_of(f.coord.hit_test_now(x, y))).and_then(|i| pick(&self.spec, i));
                self.hide();
                return picked;
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                if event.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape) {
                    let _ = handle_context_menu_keyboard(&mut f.state, ContextMenuKey::Esc, self.spec.items.len());
                    self.hide();
                }
            }
            WindowEvent::Focused(false) if f.visible && !f.inside && f.entered => self.hide(),
            WindowEvent::Resized(sz) => {
                f.rs.resize_surface(sz.width.max(1), sz.height.max(1));
                f.dirty = true;
            }
            WindowEvent::ScaleFactorChanged { .. } | WindowEvent::RedrawRequested => f.dirty = true,
            WindowEvent::CloseRequested => self.hide(),
            _ => {}
        }
        None
    }

    /// Hide when due, paint when dirty. The next time the host must wake for the menu.
    pub(crate) fn frame(&mut self, hub: &uzor_render_hub::RenderHub) -> Option<Instant> {
        let now = Instant::now();
        if self.flyout.as_ref().is_some_and(|f| f.visible && f.hide_at.is_some_and(|t| t <= now)) {
            self.hide();
        }
        let f = self.flyout.as_mut().filter(|f| f.visible)?;
        if f.dirty {
            paint_menu(f, &self.spec, self.window_visible, hub);
            f.dirty = false;
        }
        f.hide_at
    }
}

fn make_menu_window(el: &winit::event_loop::ActiveEventLoop, hub: &uzor_render_hub::RenderHub, size: (f64, f64)) -> Result<MenuFlyout, String> {
    use winit::dpi::LogicalSize;
    use winit::window::{Window, WindowButtons, WindowLevel};
    #[allow(unused_mut)]
    let mut attrs = Window::default_attributes()
        .with_title("")
        .with_inner_size(LogicalSize::new(size.0, size.1))
        .with_decorations(false)
        .with_enabled_buttons(WindowButtons::empty())
        .with_resizable(false)
        .with_transparent(true)
        .with_blur(true)
        .with_visible(false)
        .with_active(false)
        .with_window_level(WindowLevel::AlwaysOnTop);
    #[cfg(target_os = "windows")]
    {
        use winit::platform::windows::WindowAttributesExtWindows;
        attrs = attrs.with_skip_taskbar(true);
    }
    #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios", target_os = "android"))))]
    {
        use winit::platform::x11::WindowAttributesExtX11;
        attrs = attrs.with_override_redirect(true);
    }
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::WindowAttributesExtMacOS;
        attrs = attrs.with_has_shadow(true);
    }
    let window = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
    #[cfg(target_os = "windows")]
    {
        super::win32::make_overlay_frameless(&window);
        super::win32::set_corner_style(&window, uzor::CornerStyle::Rounded);
        if let Some(h) = super::win32::extract_hwnd(&window) {
            super::tray_widget::flyout_acrylic(h);
        }
    }
    let px = super::window_create::surface_px(&window);
    let sz = uzor_render_hub::SurfaceSize { width: px.width.max(1), height: px.height.max(1) };
    let rs = super::window_create::create_surface(hub, &window, sz).map_err(|e| e.to_string())?;
    Ok(MenuFlyout {
        window,
        rs,
        state: ContextMenuState::default(),
        coord: InputCoordinator::new(),
        size,
        visible: false,
        inside: false,
        entered: false,
        hide_at: None,
        dirty: true,
        cursor: None,
    })
}

fn paint_menu(f: &mut MenuFlyout, spec: &TrayMenuSpec, window_visible: bool, hub: &uzor_render_hub::RenderHub) {
    let state = f.state.clone();
    let items = view_items(spec, window_visible);
    let view = ContextMenuView { items: &items, target_id: None, title: spec.title.as_deref() };
    let settings = menu_settings(spec.dark);
    let kind = ContextMenuRenderKind::Default;
    // The composite's own registration is the hit-test source: the same rows it draws.
    f.coord.begin_frame_widgets_only();
    register_input_coordinator_context_menu(&mut f.coord, MENU_WIDGET_ID, &state, &view, &settings, &kind, &LayerId::main());
    f.rs.begin_frame();
    let _ = f.rs.with_render_context(|ctx| {
        let _ = guarded("tray menu", || {
            context_menu::draw_context_menu(ctx, &state, &view, &settings, &kind);
        });
    });
    let out = uzor_render_hub::submit_frame(
        &mut f.rs,
        uzor_render_hub::SubmitParams { base_color: color::AlphaColor::new([0.0, 0.0, 0.0, 0.0]), msaa_samples: hub.settings().msaa_samples },
    );
    if out.surface_lost {
        log::warn!("tray menu: surface lost");
    }
    super::app_handler::flush_x11(&f.window);
}

/// Whether any of the app's windows is on screen (not hidden, not minimised). A
/// platform that cannot answer counts as not visible.
pub(crate) fn any_window_visible<'a>(mut windows: impl Iterator<Item = &'a super::window::NativeWindow>) -> bool {
    windows.any(|nw| nw.window.is_visible().unwrap_or(false) && !nw.window.is_minimized().unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: TrayItemId = TrayItemId(11);
    const QUIT: TrayItemId = TrayItemId(13);

    fn spec() -> TrayMenuSpec {
        TrayMenuSpec::new(vec![
            TrayMenuEntry::window(OPEN, "Open Hatchery", "Close Hatchery"),
            TrayMenuEntry::new(TrayItemId(99), "Disabled").disabled().separator_after(),
            TrayMenuEntry::new(QUIT, "Quit Hatchery").danger(),
        ])
        .title("Hatchery")
    }

    /// The centre of row `i` in the composite's own geometry.
    fn row_center(spec: &TrayMenuSpec, i: usize, window_visible: bool) -> (f64, f64) {
        let items = view_items(spec, window_visible);
        let view = ContextMenuView { items: &items, target_id: None, title: spec.title.as_deref() };
        let settings = menu_settings(spec.dark);
        let (w, _) = context_menu::measure(&view, &settings, &ContextMenuRenderKind::Default);
        let st = settings.style.as_ref();
        let pad = st.padding();
        let mut y = pad + if spec.title.is_some() { st.item_height() } else { 0.0 };
        for e in spec.items.iter().take(i) {
            y += st.item_height();
            if e.separator_after {
                y += st.separator_height();
            }
        }
        (pad + (w - pad * 2.0) / 2.0, y + st.item_height() / 2.0)
    }

    fn registered(spec: &TrayMenuSpec, window_visible: bool) -> InputCoordinator {
        let items = view_items(spec, window_visible);
        let view = ContextMenuView { items: &items, target_id: None, title: spec.title.as_deref() };
        let settings = menu_settings(spec.dark);
        let state = ContextMenuState { is_open: true, x: 0.0, y: 0.0, ..Default::default() };
        let mut coord = InputCoordinator::new();
        register_input_coordinator_context_menu(&mut coord, MENU_WIDGET_ID, &state, &view, &settings, &ContextMenuRenderKind::Default, &LayerId::main());
        coord
    }

    #[test]
    fn declaration_maps_onto_the_composite_view() {
        let s = spec();
        let items = view_items(&s, false);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].label, "Open Hatchery");
        assert!(items[0].enabled && !items[0].danger && !items[0].separator_after);
        assert!(!items[1].enabled && items[1].separator_after);
        assert!(items[2].danger);
        let view = ContextMenuView { items: &items, target_id: None, title: s.title.as_deref() };
        assert_eq!(view.title, Some("Hatchery"));
        // The panel grows with the declaration: title + three rows + one separator.
        let (w, h) = panel_size(&s, false);
        let settings = menu_settings(true);
        let st = settings.style.as_ref();
        assert_eq!(w, st.min_width() + st.shadow_offset().0);
        assert_eq!(h, st.padding() * 2.0 + st.item_height() * 4.0 + st.separator_height() + st.shadow_offset().1);
        assert!(panel_size(&TrayMenuSpec::default(), false).1 < h);
    }

    #[test]
    fn open_close_label_follows_the_real_window_state() {
        let s = spec();
        assert_eq!(view_items(&s, false)[0].label, "Open Hatchery");
        assert_eq!(view_items(&s, true)[0].label, "Close Hatchery");
        // One id for both words, and the panel does not move when the word changes.
        assert_eq!(pick(&s, 0), Some(OPEN));
        assert_eq!(panel_size(&s, false), panel_size(&s, true));
        // A row with no second label keeps its word.
        assert_eq!(view_items(&s, true)[2].label, "Quit Hatchery");
    }

    #[test]
    fn declaration_also_reads_as_the_kernels_context_menu_model() {
        let s = spec();
        let m = s.context_menu_model(false);
        assert_eq!(m.title.as_deref(), Some("Hatchery"));
        assert_eq!(m.items.len(), 4, "three rows plus the separator after the second");
        assert_eq!(m.items[0], ContextMenuEntry::Item { label: "Open Hatchery".into(), disabled: false });
        assert_eq!(m.items[1], ContextMenuEntry::Item { label: "Disabled".into(), disabled: true });
        assert_eq!(m.items[2], ContextMenuEntry::Separator);
        assert_eq!(m.items[3], ContextMenuEntry::Item { label: "Quit Hatchery".into(), disabled: false });
        assert_eq!(s.context_menu_model(true).items[0], ContextMenuEntry::Item { label: "Close Hatchery".into(), disabled: false });
    }

    #[test]
    fn the_composites_hits_resolve_to_stable_ids() {
        let s = spec();
        for visible in [false, true] {
            let coord = registered(&s, visible);
            for (i, want_row, want_pick) in [(0, Some(0), Some(OPEN)), (1, None, None), (2, Some(2), Some(QUIT))] {
                let (x, y) = row_center(&s, i, visible);
                let row = row_of(coord.hit_test_now(x, y));
                assert_eq!(row, want_row, "row {i} at ({x}, {y})");
                // The disabled row registers no hit, so it can never be picked.
                assert_eq!(row.and_then(|r| pick(&s, r)), want_pick);
            }
            // Outside the panel: nothing.
            assert_eq!(row_of(coord.hit_test_now(-4.0, -4.0)), None);
            assert_eq!(row_of(coord.hit_test_now(4000.0, 4000.0)), None);
        }
        assert_eq!(pick(&s, 9), None);
        assert_eq!(pick(&TrayMenuSpec::default(), 0), None);
    }

    #[test]
    fn handle_bumps_only_on_change_and_takes_show_once() {
        let h = TrayMenuHandle::new(spec());
        let (r0, _) = h.take(0).unwrap();
        assert!(h.take(r0).is_none());
        h.set_label(OPEN, "Open Hatchery");
        assert!(h.take(r0).is_none(), "same value, no new revision");
        h.set_label(OPEN, "Открыть Hatchery");
        let (r1, s) = h.take(r0).unwrap();
        assert!(r1 > r0 && s.items[0].label == "Открыть Hatchery");
        assert_eq!(s.items[0].visible_label.as_deref(), Some("Close Hatchery"));
        h.set_enabled(QUIT, false);
        let (_, s) = h.take(r1).unwrap();
        assert!(!s.items[2].enabled && pick(&s, 2).is_none());
        h.set_enabled(QUIT, true);
        h.show();
        assert_eq!(h.take_show(), Some(true));
        assert_eq!(h.take_show(), None);
        h.hide();
        assert_eq!(h.take_show(), Some(false));
        // An unknown id changes nothing.
        let before = h.spec();
        h.set_label(TrayItemId(4242), "nope");
        assert_eq!(h.spec(), before);
    }

    #[test]
    fn esc_dismisses_through_the_composites_keyboard_helper() {
        let mut state = ContextMenuState::default();
        state.open_raw(0.0, 0.0, None);
        assert!(state.is_open());
        let r = handle_context_menu_keyboard(&mut state, ContextMenuKey::Esc, 3);
        assert_eq!(r, context_menu::ContextMenuKeyResult::Close);
        assert!(!state.is_open());
    }

    #[test]
    fn only_a_left_release_activates_a_row() {
        use winit::event::{ElementState, MouseButton};
        assert!(activates(ElementState::Released, MouseButton::Left));
        for button in [MouseButton::Right, MouseButton::Middle, MouseButton::Back, MouseButton::Forward, MouseButton::Other(0)] {
            assert!(!activates(ElementState::Released, button), "{button:?} release must not pick");
        }
        for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
            assert!(!activates(ElementState::Pressed, button), "{button:?} press must not pick");
        }
    }
}
