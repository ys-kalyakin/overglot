//! Interface localization for Overglot.
//!
//! The persisted [`UiLanguage`] is resolved once per rendering owner into a
//! [`Language`]. Call sites look up typed [`Key`]s from [`catalog`]; both
//! supported languages are complete at compile time.

mod catalog;

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

pub use catalog::Key;

/// The persisted interface-language setting. `System` keeps the environment
/// lookup deferred until the next resolution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UiLanguage {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "ru")]
    Russian,
    #[serde(rename = "en")]
    English,
}

impl UiLanguage {
    pub const ALL: [Self; 3] = [Self::System, Self::Russian, Self::English];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Russian => "ru",
            Self::English => "en",
        }
    }
}

impl fmt::Display for UiLanguage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for UiLanguage {
    type Err = UnknownLanguage;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim() {
            "system" => Ok(Self::System),
            "ru" => Ok(Self::Russian),
            "en" => Ok(Self::English),
            other => Err(UnknownLanguage(other.to_owned())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownLanguage(pub String);

impl fmt::Display for UnknownLanguage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "unknown interface language `{}`", self.0)
    }
}

impl std::error::Error for UnknownLanguage {}

/// A language with a complete catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Language {
    Russian,
    English,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Self::Russian => "ru",
            Self::English => "en",
        }
    }
}

/// Resolves the persisted setting against the process environment.
pub fn resolve(setting: UiLanguage) -> Language {
    resolve_from(setting, |name| std::env::var(name).ok())
}

/// Resolves the persisted setting against an injectable environment source.
///
/// The first non-empty variable among `LC_ALL`, `LC_MESSAGES`, and `LANG`
/// decides the language. An unsupported or POSIX locale resolves to Russian.
pub fn resolve_from(setting: UiLanguage, get: impl Fn(&str) -> Option<String>) -> Language {
    match setting {
        UiLanguage::Russian => Language::Russian,
        UiLanguage::English => Language::English,
        UiLanguage::System => {
            for name in ["LC_ALL", "LC_MESSAGES", "LANG"] {
                if let Some(value) = get(name).filter(|value| !value.trim().is_empty()) {
                    return language_from_locale(&value).unwrap_or(Language::Russian);
                }
            }
            Language::Russian
        }
    }
}

/// Fills `{name}` placeholders in a catalog template. Unknown placeholders are
/// left untouched so they remain visible during development.
pub fn render(template: &str, values: &[(&str, &str)]) -> String {
    let mut output = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        output.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            output.push_str(&rest[start..]);
            return output;
        };
        let name = &after[..end];
        if let Some((_, value)) = values.iter().find(|(key, _)| *key == name) {
            output.push_str(value);
        } else {
            output.push_str(&rest[start..start + end + 2]);
        }
        rest = &after[end + 1..];
    }
    output.push_str(rest);
    output
}

fn language_from_locale(locale: &str) -> Option<Language> {
    let base = locale.split(['.', '@']).next().unwrap_or(locale).trim();
    let language = base
        .split(['_', '-'])
        .next()
        .unwrap_or(base)
        .to_ascii_lowercase();
    match language.as_str() {
        "ru" => Some(Language::Russian),
        "en" => Some(Language::English),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_language_round_trips_through_text() {
        for language in UiLanguage::ALL {
            assert_eq!(UiLanguage::from_str(language.as_str()), Ok(language));
        }
    }

    #[test]
    fn modifiers_and_case_are_tolerated() {
        assert_eq!(
            language_from_locale("ru_RU.UTF-8@euro"),
            Some(Language::Russian)
        );
        assert_eq!(language_from_locale("EN_us.UTF-8"), Some(Language::English));
    }
}
