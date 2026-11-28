use overglot_core::{SecretString, TranslationError};

/// Resolves the provider key environment-first. The generic variable wins;
/// the legacy DeepSeek variable remains a fallback. Blank values are ignored.
pub fn resolve_api_key(
    config_key: Option<&SecretString>,
) -> Result<SecretString, TranslationError> {
    resolve_api_key_with(config_key, |name| std::env::var(name).ok())
}

pub fn resolve_api_key_with(
    config_key: Option<&SecretString>,
    environment: impl Fn(&str) -> Option<String>,
) -> Result<SecretString, TranslationError> {
    overglot_core::resolve_key_with(config_key, environment)
        .map(|(key, _)| key)
        .ok_or(TranslationError::MissingCredential)
}

/// Pure resolver used by tests and by `resolve_api_key`.
pub fn resolve_api_key_from(
    environment: Option<&str>,
    config_key: Option<&SecretString>,
) -> Result<SecretString, TranslationError> {
    overglot_core::resolve_key_with(config_key, |_| environment.map(str::to_owned))
        .map(|(key, _)| key)
        .ok_or(TranslationError::MissingCredential)
}
