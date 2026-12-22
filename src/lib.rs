//! Fast, keyboard-driven photo sorting.
//!
//! Flick only remembers decisions, until the user confirms that rejected photos should go
//! to the Recycle Bin. It never modifies a photo, nor deletes one permanently.

pub mod app;
pub mod decode;
pub mod disposal;
pub mod info;
pub mod journal;
pub mod orientation;
pub mod photo_list;
pub mod preload;
pub mod series;
pub mod session;
pub mod stamp;
pub mod triage;
