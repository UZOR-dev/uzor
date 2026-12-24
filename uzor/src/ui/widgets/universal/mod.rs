//! Universal widgets of the engine era: skins with no domain of their own.
//!
//! Each takes plain data and paints it, or builds the DOM for it, under the
//! kit's style sheet. The folder lifts into a crate as it is.
//!
//! - [`bubble`] — a chat message bubble: wrapped text in a rounded box.
//! - [`shimmer_text`] — a muted label with a light band sweeping across it.
//! - [`dialog`] — CSS-faithful dialog primitives and a dialog stack.
//! - [`select`] — the open list of a `<select>`: a model and a painter.
//! - [`terminal`] — a terminal emulator's cell grid, and the keys it encodes.
//! - [`frame_view`] — a streamed raster frame and the pointer mapping back.
//! - [`image_viewer`] — a lightbox: dimmed overlay, caption, thumbnail strip.
//! - [`mobile`] — the phone app-shell widgets and their state machines.

pub mod bubble;
pub mod dialog;
pub mod frame_view;
pub mod image_viewer;
pub mod mobile;
pub mod performance;
pub mod select;
pub mod shimmer_text;
pub mod terminal;
mod tokens;
pub mod train;
pub mod worksheet;
