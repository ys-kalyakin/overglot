//! Configuration, persistence, and settings-facing state.
//!
//! Owns the versioned TOML schema, defaults, validation, atomic writes, and
//! owner-only file permissions.
#![forbid(unsafe_code)]

mod config;
pub mod control;
mod controller;
pub mod credentials;
pub mod filters;
pub mod paths;
mod profile;
pub mod setup;

pub use config::{
    BergamotConfig, CONFIG_VERSION, CaptureBackendKind, CaptureConfig, Config, ConfigError,
    DeeplConfig, DialogueConfig, GeneralConfig, GoogleConfig, LEGACY_CONFIG_VERSION, LoadedConfig,
    OcrConfig, OcrEngineKind, OllamaConfig, OpenAiConfig, OverlayBackendKind, OverlayConfig,
    PipelineConfig, ProviderPreset, SetupConfig, TranslationConfig, UiConfig, is_valid_slug,
};
pub use config::{chain_disable, chain_enable, chain_make_primary, chain_move};
pub use control::{
    CAPTURE_IO_TIMEOUT, CaptureReply, ControlClient, ControlCommand, ControlConnection,
    ControlError, ControlReply, ControlServer,
};
pub use controller::{AUTO_SAVE_DELAY, SettingsController, SettingsDraft};
pub use credentials::{
    CredentialSource, DEEPSEEK_API_KEY_ENV, ResolvedCredential, TRANSLATION_API_KEY_ENV,
    mask_secret, resolve_credential, resolve_credential_with,
};
pub use overglot_i18n::UiLanguage;
pub use paths::{
    config_path_from, default_config_path, default_translation_cache_path,
    translation_cache_path_from,
};
pub use profile::{
    DEFAULT_PROFILE_SLUG, PROFILE_VERSION, Profile, ProfileStore, ProfileSummary, slugify,
    validate_name,
};
pub use setup::{SetupFacts, SetupItem};

/// Crate name used by startup diagnostics and tests.
pub const NAME: &str = "overglot-settings";
