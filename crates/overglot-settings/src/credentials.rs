use overglot_core::{CredentialOrigin, SecretString};

pub use overglot_core::{DEEPSEEK_API_KEY_ENV, TRANSLATION_API_KEY_ENV};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialSource {
    Environment,
    Config,
}

impl CredentialSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Environment => "environment",
            Self::Config => "config",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedCredential {
    secret: SecretString,
    source: CredentialSource,
}

impl ResolvedCredential {
    pub fn secret(&self) -> &SecretString {
        &self.secret
    }

    pub fn source(&self) -> CredentialSource {
        self.source
    }

    /// A display form that never contains the full key.
    pub fn masked(&self) -> String {
        mask_secret(self.secret.expose())
    }
}

/// Resolves the translation key with environment precedence. The generic
/// variable wins; the legacy DeepSeek variable remains a fallback.
pub fn resolve_credential(configured: Option<&SecretString>) -> Option<ResolvedCredential> {
    resolve_credential_with(configured, |name| std::env::var(name).ok())
}

pub fn resolve_credential_with(
    configured: Option<&SecretString>,
    environment: impl Fn(&str) -> Option<String>,
) -> Option<ResolvedCredential> {
    let (secret, origin) = overglot_core::resolve_key_with(configured, environment)?;
    // The shared policy trims environment values; a configured key keeps its
    // historical trim, and a blank one never resolves.
    let secret = match origin {
        CredentialOrigin::Environment => secret,
        CredentialOrigin::Config => {
            let trimmed = secret.expose().trim();
            if trimmed.is_empty() {
                return None;
            }
            SecretString::new(trimmed.to_owned())
        }
    };
    Some(ResolvedCredential {
        secret,
        source: match origin {
            CredentialOrigin::Environment => CredentialSource::Environment,
            CredentialOrigin::Config => CredentialSource::Config,
        },
    })
}

/// Masks all but a short prefix and suffix. Short values are fully hidden.
pub fn mask_secret(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= 8 {
        return "••••••••".to_owned();
    }
    let prefix: String = chars.iter().take(3).collect();
    let suffix: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{prefix}…{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environment_wins_over_config() {
        let configured = SecretString::new("sk-config-value-1234");
        let resolved = resolve_credential_with(Some(&configured), |name| {
            (name == DEEPSEEK_API_KEY_ENV).then(|| "sk-env-value-5678".to_owned())
        })
        .expect("credential");
        assert_eq!(resolved.source(), CredentialSource::Environment);
        assert_eq!(resolved.secret().expose(), "sk-env-value-5678");
    }

    #[test]
    fn generic_environment_wins_over_legacy_and_config() {
        let configured = SecretString::new("sk-config-value-1234");
        let resolved = resolve_credential_with(Some(&configured), |name| match name {
            TRANSLATION_API_KEY_ENV => Some("sk-generic-value-5678".to_owned()),
            DEEPSEEK_API_KEY_ENV => Some("sk-legacy-value-9012".to_owned()),
            _ => None,
        })
        .expect("credential");
        assert_eq!(resolved.source(), CredentialSource::Environment);
        assert_eq!(resolved.secret().expose(), "sk-generic-value-5678");
    }

    #[test]
    fn legacy_environment_is_a_fallback() {
        let configured = SecretString::new("sk-config-value-1234");
        let resolved = resolve_credential_with(Some(&configured), |name| {
            (name == DEEPSEEK_API_KEY_ENV).then(|| "sk-legacy-value-9012".to_owned())
        })
        .expect("credential");
        assert_eq!(resolved.source(), CredentialSource::Environment);
        assert_eq!(resolved.secret().expose(), "sk-legacy-value-9012");
    }

    #[test]
    fn config_is_used_when_the_environment_is_empty() {
        let configured = SecretString::new("sk-config-value-1234");
        let resolved =
            resolve_credential_with(Some(&configured), |_| Some("  ".into())).expect("credential");
        assert_eq!(resolved.source(), CredentialSource::Config);
        assert_eq!(resolved.secret().expose(), "sk-config-value-1234");
    }

    #[test]
    fn missing_credentials_resolve_to_none() {
        assert!(resolve_credential_with(None, |_| None).is_none());
        let empty = SecretString::new(" ");
        assert!(resolve_credential_with(Some(&empty), |_| None).is_none());
    }

    #[test]
    fn masking_never_returns_the_full_key() {
        let secret = "sk-1234567890abcdef";
        let masked = mask_secret(secret);
        assert_ne!(masked, secret);
        assert!(!masked.contains(secret));
        assert_eq!(masked, "sk-…cdef");
        assert_eq!(mask_secret("short"), "••••••••");
    }

    #[test]
    fn resolved_masking_uses_the_same_rule() {
        let resolved =
            resolve_credential_with(None, |_| Some("sk-abcdefghijklmnop".into())).unwrap();
        assert_eq!(resolved.masked(), "sk-…mnop");
    }
}
