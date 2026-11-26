//! Translation providers and prompt construction.
//!
//! The MVP provider is DeepSeek `deepseek-flash` in non-thinking mode. This
//! crate owns the HTTP client, prompt builder, cache, credential handling, and
//! output hygiene.
#![forbid(unsafe_code)]

pub mod cache;
pub mod client;
pub mod credentials;
pub mod engine;
pub mod hygiene;
pub mod prompt;
pub mod translator;

/// Crate name used by startup diagnostics and tests.
pub const NAME: &str = "overglot-translation";
