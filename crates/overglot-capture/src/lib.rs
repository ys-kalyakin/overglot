//! Screen capture backends.
//!
//! The first backend is the XDG Desktop Portal ScreenCast backend. Backend
//! selection and capability probing live in `overglot-app`; this crate owns
//! portal sessions, PipeWire/GStreamer frame delivery, and region cropping.
#![forbid(unsafe_code)]

pub mod crop;
pub mod gst;
pub mod latest;
pub mod mapping;
pub mod portal;

/// Crate name used by startup diagnostics and tests.
pub const NAME: &str = "overglot-capture";
