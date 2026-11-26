use overglot_core::{SecretString, TranslationError};

/// Resolves the DeepSeek key environment-first: `DEEPSEEK_API_KEY` wins over
/// the value from the configuration file. Blank values are ignored.
pub fn resolve_api_key(
    config_key: Option<&SecretString>,
) -> Result<SecretString, TranslationError> {
    let environment = std::env::var("DEEPSEEK_API_KEY").ok();
    resolve_api_key_from(environment.as_deref(), config_key)
}

/// Pure resolver used by tests and by `resolve_api_key`.
pub fn resolve_api_key_from(
    environment: Option<&str>,
    config_key: Option<&SecretString>,
) -> Result<SecretString, TranslationError> {
    environment
        .and_then(non_empty)
        .map(SecretString::new)
        .or_else(|| {
            config_key
                .filter(|key| !key.is_empty())
                .map(|key| SecretString::new(key.expose()))
        })
        .ok_or(TranslationError::MissingCredential)
}

fn non_empty(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}
