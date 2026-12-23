//! Native (winit) host shell — brief F9 (design §2.3, §5.4, §5.5, §7.3).
//!
//! Modules: mapper, app_handler, executor, paint via hub, window create,
//! clipboard, tray and tray widgets, single-instance, screenshot, Win32 NCHITTEST subclass.
//!
//! For a single custom-painted workspace start with [`DesktopShell`] and
//! [`NativeOptions::default`]. This preserves adapter selection, prewarming,
//! idle redraw suppression and framework-owned window controls.
//!
//! ## `uzor-render-hub` wasm32 verdict (F9 done-condition)
//!
//! Recorded 2026-10-04 (`rustup target add wasm32-unknown-unknown`, then
//! `cargo check -p uzor-render-hub --target wasm32-unknown-unknown`):
//! **FAILS** (7 errors). Notable: `recreate_target_with_cpu_usage` missing
//! under wasm cfg gates in `factory.rs`, `ensure_backend_slot` / `gpu_handles`
//! absent on the wasm `WindowRenderState` shape, and a non-exhaustive
//! `SurfaceKind` match in `submit_urx.rs` (Software arm). F10 paints through `uzor-render-canvas2d` directly
//! (`host/web/paint.rs`). The hub was not changed.

mod app_handler;
mod capture_queue;
mod clipboard;
mod desktop;
pub use desktop::DesktopShell;
mod executor;
mod mapper;
mod notification;
pub use notification::{NotificationError, NotificationSubmitted, SystemNotification};
mod paint;
mod prewarm;
mod screenshot;
mod single_instance;
mod tray;
mod tray_click;
#[cfg(all(test, feature = "automation", any(target_os = "windows", target_os = "macos")))]
pub(crate) use tray_click::TrayClick;
mod tray_dom;
mod tray_menu;
mod tray_widget;
mod win32;
mod window;
mod window_create;

pub use app_handler::{
    run_native, run_native_default, DevControlConfig, HostWake, NativeHost, NativeOptions, RenderPreference,
};
pub use clipboard::NativeClipboard;
pub use executor::{execute, ExecutorFollowUp, OsWindow, RecordingWindow};
pub use mapper::WinitMapper;
pub use screenshot::{
    add_copy_src_to_target_texture, capture_screenshot, capture_screenshot_texture, encode_png,
};
pub use single_instance::{single_instance, SingleInstanceGuard};
pub use tray::{IconRect, TrayBuilder, TrayError, TrayEvent, TrayHandle, TrayMenuItem, TraySpec};
#[cfg(feature = "dev-control")]
pub use tray_dom::TrayDomProbe;
pub use tray_dom::{paint_tray_scrollbar, TrayDom, TrayDomAction, TrayDomEvent, TrayDomView};
pub use tray_menu::{TrayMenuEntry, TrayMenuHandle, TrayMenuSpec, TRAY_MENU_ID};
pub use tray_widget::{
    flyout_position, rasterize_icon, render_rgba, FlyoutTrigger, TrayClickError, TrayStatus, TrayWidgetConfig, TrayWidgetHandle, FLYOUT_MENU_ID,
};
pub use win32::{
    extract_hwnd, get_cursor_pos, install_borderless_resize, set_border_color, set_corner_style,
};
pub use window::NativeWindow;

/// The Android activity type `android_main` receives (winit's `android-activity`),
/// re-exported so mobile layers need no direct winit dependency.
#[cfg(target_os = "android")]
pub mod android {
    pub use winit::platform::android::activity::AndroidApp;
}
pub use prewarm::PrewarmConfig;
pub use window_create::{create_window, icon_from_rgba, platform_pipeline_cache_dir};
