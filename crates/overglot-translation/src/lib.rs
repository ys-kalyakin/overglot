//! Translation providers and prompt construction.
//!
//! The default provider is DeepSeek `deepseek-flash` in non-thinking mode, but
//! the client accepts any OpenAI-compatible chat completions endpoint. This
//! crate owns the HTTP/SSE client, prompt builder, cache, credential handling,
//! and output hygiene.
#![forbid(unsafe_code)]

pub mod cache;
pub mod client;
pub mod credentials;
pub mod deepl;
pub mod engine;
pub mod gigachat;
pub mod google;
pub mod hygiene;
pub mod ollama;
pub mod prompt;
pub mod translator;

/// Crate name used by startup diagnostics and tests.
pub const NAME: &str = "overglot-translation";
