//! Configuration, persistence, and settings-facing state.
//!
//! Owns the versioned TOML schema, defaults, validation, atomic writes, and
//! owner-only file permissions.
#![forbid(unsafe_code)]

mod config;
pub mod control;
mod controller;
pub mod credentials;
pub mod paths;
pub mod setup;

pub use config::{
    CONFIG_VERSION, CaptureBackendKind, CaptureConfig, Config, ConfigError, DialogueConfig,
    GeneralConfig, LoadedConfig, OcrConfig, OcrEngineKind, OpenAiConfig, OverlayBackendKind,
    OverlayConfig, PipelineConfig, ProviderPreset, SetupConfig, TranslationConfig,
};
pub use control::{
    ControlClient, ControlCommand, ControlConnection, ControlError, ControlReply, ControlServer,
};
pub use controller::{AUTO_SAVE_DELAY, SettingsController, SettingsDraft};
pub use credentials::{
    CredentialSource, DEEPSEEK_API_KEY_ENV, ResolvedCredential, TRANSLATION_API_KEY_ENV,
    mask_secret, resolve_credential, resolve_credential_with,
};
pub use paths::{
    config_path_from, default_config_path, default_translation_cache_path,
    translation_cache_path_from,
};
pub use setup::{SetupFacts, SetupItem};

/// Crate name used by startup diagnostics and tests.
pub const NAME: &str = "overglot-settings";
