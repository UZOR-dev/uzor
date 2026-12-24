//! L4 dashboard on [`uzor-framework`] (brief E1).
//!
//! Older layered demos (L1–L3, force-graph, figures, typography,
//! text-kinetics, the urx smoke bin, the parity harness) are frozen in
//! `uzor/_legacy/uzor-examples`. They are not a workspace member.

pub mod dashboard;
pub mod kit_gallery;
pub mod look;
pub mod page_app;
pub mod catalog;
pub mod domains;

pub use dashboard::DashboardApp;
pub use kit_gallery::Gallery;
pub use domains::hatchery::{dom_widgets, tray_widgets};
pub mod dom_gallery;
pub mod mobile_gallery;
pub mod dom_slots;
pub mod dom_images;
#[cfg(feature = "office")]
pub mod live_spread;
#[cfg(feature = "office")]
pub mod atelier;
#[cfg(feature = "office")]
pub mod line_show;
#[cfg(any(feature = "office", feature = "boring"))]
pub mod pocket;
#[cfg(feature = "studio")]
pub mod studio;
#[cfg(feature = "boring")]
pub mod boring;
#[cfg(feature = "boring")]
mod interaction;
#[cfg(feature = "human")]
pub mod human;
#[cfg(feature = "hus-parity")]
#[path = "human/parity/mod.rs"]
pub mod human_parity;
#[cfg(any(feature = "office", feature = "studio", feature = "boring", feature = "hus-parity"))]
mod surface;
