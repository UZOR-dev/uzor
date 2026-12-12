//! Domain skins: the textures one consumer brought into the kit.
//!
//! A domain folder holds what belongs to that application alone, apart from
//! the engine and from the universal widgets, so the boundary is visible and
//! the folder lifts into a crate of its own as it is.
//!
//! - `hatchery` — has content.
//! - `mlch`, `mirage` — empty until a skin of theirs is found or arrives.

pub mod hatchery;
pub mod mirage;
pub mod mlch;

