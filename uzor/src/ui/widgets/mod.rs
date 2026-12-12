//! Widget catalog, in four folders.
//!
//! - `atomic/`, `composite/` — the widgets of the first, monolithic engine:
//!   leaves and parents that own children. Layout mirrors `WidgetKind`; each
//!   widget folder owns `types`, `state`, `theme`, `style`, `render`, `input`.
//! - `universal/` — the engine era's widgets with no domain of their own.
//! - `domains/<domain>/` — the skins of one consumer; a folder lifts into a
//!   crate of its own as it is.
//!
//! The paths of the widgets that moved (`atomic::bubble`, `composite::dialog`,
//! `ui::tray`, `ui::dash`, `ui::mobile`) stay valid: the parents re-export them.

pub mod atomic;
pub mod composite;
pub mod domains;
pub mod universal;

// ─── Atomic re-exports ──────────────────────────────────────────────────────
pub use atomic::button::ButtonType;
pub use atomic::container::ContainerType;
pub use atomic::scrollbar::{ScrollbarType, ScrollbarOrientation};
pub use atomic::separator::{SeparatorType, SeparatorOrientation};
pub use atomic::slider::SliderType;
pub use atomic::text_input::TextInputType;
pub use atomic::toast::ToastType;

// ─── Composite re-exports ───────────────────────────────────────────────────
pub use composite::dropdown::DropdownRenderKind as DropdownKind;
pub use composite::panel::{PanelType, ToolbarVariant, SidebarVariant, ModalVariant};
pub use composite::popup::PopupRenderKind;

pub use crate::types::ScrollState;

use crate::input::Sense;

/// Declares what interactions a widget type supports.
///
/// Every widget *Type enum implements this trait so InputCoordinator
/// and widget_state know what Sense flags to apply.
pub trait WidgetCapabilities {
    fn sense(&self) -> Sense;
}
