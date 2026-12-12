pub mod animation;
pub mod assets;
pub mod css_box;
pub mod css_text;
pub mod dom;
pub mod domkit;
pub mod effects;
pub mod i18n;
pub mod media;
pub mod motion;
pub mod style;
pub mod flow;
#[cfg(feature = "inspector")]
pub mod inspector;
pub mod themes;
pub mod widgets;

// Skins that moved under `widgets/`: `dash` and `tray` are the hatchery
// domain's, `mobile` is universal. The `ui::dash`, `ui::tray` and `ui::mobile`
// paths stay valid.
pub use widgets::domains::hatchery::{dash, tray};
pub use widgets::universal::mobile;
