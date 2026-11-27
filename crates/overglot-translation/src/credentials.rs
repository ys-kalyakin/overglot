use overglot_core::{SecretString, TranslationError};

const TRANSLATION_API_KEY_ENV: &str = "OVERGLOT_TRANSLATION_API_KEY";
const DEEPSEEK_API_KEY_ENV: &str = "DEEPSEEK_API_KEY";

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
    for name in [TRANSLATION_API_KEY_ENV, DEEPSEEK_API_KEY_ENV] {
        if let Some(value) = environment(name).and_then(|value| non_empty(&value)) {
            return Ok(SecretString::new(value));
        }
    }
    config_key
        .filter(|key| !key.is_empty())
        .map(|key| SecretString::new(key.expose()))
        .ok_or(TranslationError::MissingCredential)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_environment_wins() {
        let key = resolve_api_key_with(None, |name| match name {
            TRANSLATION_API_KEY_ENV => Some("sk-generic".into()),
            DEEPSEEK_API_KEY_ENV => Some("sk-legacy".into()),
            _ => None,
        })
        .unwrap();
        assert_eq!(key.expose(), "sk-generic");
    }

    #[test]
    fn legacy_environment_is_a_fallback() {
        let key = resolve_api_key_with(None, |name| {
            (name == DEEPSEEK_API_KEY_ENV).then(|| "sk-legacy".to_owned())
        })
        .unwrap();
        assert_eq!(key.expose(), "sk-legacy");
    }

    #[test]
    fn config_key_is_used_last() {
        let configured = SecretString::new("sk-config");
        let key = resolve_api_key_with(Some(&configured), |_| None).unwrap();
        assert_eq!(key.expose(), "sk-config");
    }

    #[test]
    fn missing_key_is_an_error() {
        assert!(resolve_api_key_with(None, |_| None).is_err());
    }
}
