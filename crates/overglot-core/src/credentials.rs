//! The single source of truth for the translation credential policy: which
//! environment variables carry a provider key and how the environment
//! competes with the configured key.

use crate::SecretString;

pub const TRANSLATION_API_KEY_ENV: &str = "OVERGLOT_TRANSLATION_API_KEY";
pub const DEEPSEEK_API_KEY_ENV: &str = "DEEPSEEK_API_KEY";
pub const GIGACHAT_AUTH_KEY_ENV: &str = "GIGACHAT_AUTH_KEY";
pub const GIGACHAT_CREDENTIALS_ENV: &str = "GIGACHAT_CREDENTIALS";

const ENV_NAMES: [&str; 2] = [TRANSLATION_API_KEY_ENV, DEEPSEEK_API_KEY_ENV];

/// Where a resolved key came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialOrigin {
    Environment,
    Config,
}

/// Returns the first non-blank provider key variable, generic before legacy.
pub fn environment_key() -> Option<String> {
    environment_key_with(|name| std::env::var(name).ok())
}

/// Pure form of [`environment_key`] used by tests and by [`resolve_key_with`].
pub fn environment_key_with(environment: impl Fn(&str) -> Option<String>) -> Option<String> {
    ENV_NAMES
        .into_iter()
        .find_map(|name| environment(name).filter(|value| !value.trim().is_empty()))
}

/// Resolves the provider key environment-first. The generic variable wins;
/// the legacy DeepSeek variable remains a fallback. Blank values are ignored.
/// The configured key is returned as configured (not trimmed).
pub fn resolve_key(configured: Option<&SecretString>) -> Option<(SecretString, CredentialOrigin)> {
    resolve_key_with(configured, |name| std::env::var(name).ok())
}

/// Pure form of [`resolve_key`].
pub fn resolve_key_with(
    configured: Option<&SecretString>,
    environment: impl Fn(&str) -> Option<String>,
) -> Option<(SecretString, CredentialOrigin)> {
    if let Some(value) = environment_key_with(environment) {
        return Some((SecretString::new(value), CredentialOrigin::Environment));
    }
    let configured = configured?;
    if configured.is_empty() {
        return None;
    }
    Some((
        SecretString::new(configured.expose()),
        CredentialOrigin::Config,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_key_prefers_the_generic_variable() {
        let key = environment_key_with(|name| match name {
            TRANSLATION_API_KEY_ENV => Some("sk-generic".into()),
            DEEPSEEK_API_KEY_ENV => Some("sk-legacy".into()),
            _ => None,
        })
        .unwrap();
        assert_eq!(key, "sk-generic");
    }

    #[test]
    fn environment_key_falls_back_to_the_legacy_variable() {
        let key = environment_key_with(|name| {
            (name == DEEPSEEK_API_KEY_ENV).then(|| "sk-legacy".to_owned())
        })
        .unwrap();
        assert_eq!(key, "sk-legacy");
    }

    #[test]
    fn environment_key_ignores_blank_values() {
        assert!(environment_key_with(|_| Some("   ".into())).is_none());
        assert!(environment_key_with(|_| None).is_none());
    }

    #[test]
    fn environment_wins_over_config() {
        let configured = SecretString::new("sk-config-value-1234");
        let (key, origin) = resolve_key_with(Some(&configured), |name| {
            (name == DEEPSEEK_API_KEY_ENV).then(|| "sk-env-value-5678".to_owned())
        })
        .expect("credential");
        assert_eq!(origin, CredentialOrigin::Environment);
        assert_eq!(key.expose(), "sk-env-value-5678");
    }

    #[test]
    fn config_is_used_when_the_environment_is_empty() {
        let configured = SecretString::new("sk-config-value-1234");
        let (key, origin) =
            resolve_key_with(Some(&configured), |_| Some("  ".into())).expect("credential");
        assert_eq!(origin, CredentialOrigin::Config);
        assert_eq!(key.expose(), "sk-config-value-1234");
    }

    #[test]
    fn a_blank_configured_key_resolves_to_none() {
        let empty = SecretString::new("");
        assert!(resolve_key_with(Some(&empty), |_| None).is_none());
        assert!(resolve_key_with(None, |_| None).is_none());
    }
}
