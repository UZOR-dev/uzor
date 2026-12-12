//! Atomic widgets — leaves of the widget hierarchy.
//!
//! See `WidgetKind::is_atomic()` for the full list. Each module owns the
//! widget's data, theme, style, state, render math, and input registration.

pub mod active_frame;
pub mod button;
pub mod checkbox;
pub mod chevron;
pub mod clock;
pub mod close_button;
pub mod drag_handle;
pub mod color_swatch;
pub mod container;
pub mod dropdown_trigger;
pub mod item;
pub mod radio;
pub mod scrollbar;
pub mod scroll_chevron;
pub mod separator;
pub mod sticky_chevron;
pub mod slider;
pub mod tab;
pub mod text;
pub mod text_input;
pub mod toast;
pub mod toggle;
pub mod tooltip;

// Widgets of the engine era live under `universal/` and `domains/`; these
// re-exports keep this module's old paths valid.
pub use crate::ui::widgets::domains::hatchery::{critter, ring_mark, session_pill};
pub use crate::ui::widgets::universal::{bubble, shimmer_text};
