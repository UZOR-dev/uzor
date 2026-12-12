//! The hatchery domain's skins.
//!
//! - `dash` — dashboard blocks: spaces, agents, tasks, limits.
//! - `tray` — the tray flyout, thumbnail and dock-tile cards, built from `dash`.
//! - `critter` — the critter avatar and its motion.
//! - `ring_mark` — the ring mark (the Rust twin of the `hexstar` script).
//! - `session_pill` — the floating session label.
//! - `chat_thread` — the chat thread pieces: message, quote, system line.
//! - `composer` — the message composer.

pub mod chat_thread;
pub mod composer;
pub mod critter;
pub mod dash;
pub mod ring_mark;
pub mod session_pill;
pub mod tray;

