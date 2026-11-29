//! Click-through subtitle overlay.
//!
//! The layer-shell backend uses `smithay-client-toolkit` on its own Wayland
//! connection and renders with `cosmic-text` + `tiny-skia`.
#![forbid(unsafe_code)]

pub mod backend;
pub mod history;
pub mod layout;
pub mod output;
pub mod picker;
pub mod placement;
pub mod positioner;

/// Crate name used by startup diagnostics and tests.
pub const NAME: &str = "overglot-overlay";
