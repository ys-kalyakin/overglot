use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The language inferred from recognized glyphs.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Ja,
    En,
}

impl Language {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ja => "ja",
            Self::En => "en",
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether `text` is written in a script compatible with `target`.
///
/// This is a coarse guard against a provider answering or paraphrasing in the
/// source language. Targets whose script cannot be identified cheaply accept
/// any text.
pub fn text_matches_target_language(text: &str, target: &str) -> bool {
    let any = |predicate: fn(char) -> bool| text.chars().any(predicate);
    match target {
        "ru" => {
            any(|character| matches!(character, '\u{0400}'..='\u{04FF}' | '\u{0500}'..='\u{052F}'))
        }
        "ja" => any(|character| {
            matches!(
                character,
                '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}'
            )
        }),
        "zh" => any(|character| {
            matches!(
                character,
                '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}'
            )
        }),
        "ko" => any(|character| {
            matches!(
                character,
                '\u{1100}'..='\u{11FF}' | '\u{AC00}'..='\u{D7AF}'
            )
        }),
        "en" => any(|character| character.is_ascii_alphabetic()),
        _ => true,
    }
}

/// The configured source-language mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SourceLanguage {
    #[default]
    Auto,
    Ja,
    En,
}

impl SourceLanguage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Ja => "ja",
            Self::En => "en",
        }
    }
}

impl fmt::Display for SourceLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("unsupported source language: {0}")]
pub struct SourceLanguageError(pub String);

impl FromStr for SourceLanguage {
    type Err = SourceLanguageError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "auto" => Ok(Self::Auto),
            "ja" => Ok(Self::Ja),
            "en" => Ok(Self::En),
            other => Err(SourceLanguageError(other.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::text_matches_target_language;

    #[test]
    fn target_script_guard_rejects_a_source_language_answer() {
        assert!(!text_matches_target_language(
            "Heed the vermin, then?",
            "ru"
        ));
        assert!(text_matches_target_language("Прислушайся к крысам.", "ru"));
        assert!(text_matches_target_language("Heed the vermin.", "en"));
        assert!(text_matches_target_language("こんにちは", "ja"));
        assert!(!text_matches_target_language("こんにちは", "zh"));
        assert!(text_matches_target_language("안녕하세요", "ko"));
        assert!(
            text_matches_target_language("Привет", "de"),
            "unknown targets accept any script"
        );
    }
}
