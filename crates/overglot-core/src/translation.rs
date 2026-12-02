use std::{fmt, str::FromStr, time::Duration};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::language::Language;

/// A fixed, reviewed translation voice. The id is stable and is stored in the
/// game profile; the model-facing instructions live in the translation crate.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TranslationStyle {
    #[default]
    Neutral,
    Gangster,
    Fantasy,
    SciFi,
    Horror,
    Military,
    Historical,
    Anime,
    Comedy,
    Noir,
    Western,
    PostApocalyptic,
    Superhero,
    Steampunk,
}

impl TranslationStyle {
    /// Every preset in the order shown to the user.
    pub const ALL: [Self; 14] = [
        Self::Neutral,
        Self::Gangster,
        Self::Fantasy,
        Self::SciFi,
        Self::Horror,
        Self::Military,
        Self::Historical,
        Self::Anime,
        Self::Comedy,
        Self::Noir,
        Self::Western,
        Self::PostApocalyptic,
        Self::Superhero,
        Self::Steampunk,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Gangster => "gangster",
            Self::Fantasy => "fantasy",
            Self::SciFi => "sci-fi",
            Self::Horror => "horror",
            Self::Military => "military",
            Self::Historical => "historical",
            Self::Anime => "anime",
            Self::Comedy => "comedy",
            Self::Noir => "noir",
            Self::Western => "western",
            Self::PostApocalyptic => "post-apocalyptic",
            Self::Superhero => "superhero",
            Self::Steampunk => "steampunk",
        }
    }
}

impl fmt::Display for TranslationStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("unsupported translation style: {0}")]
pub struct TranslationStyleError(pub String);

impl FromStr for TranslationStyle {
    type Err = TranslationStyleError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "neutral" => Ok(Self::Neutral),
            "gangster" => Ok(Self::Gangster),
            "fantasy" => Ok(Self::Fantasy),
            "sci-fi" => Ok(Self::SciFi),
            "horror" => Ok(Self::Horror),
            "military" => Ok(Self::Military),
            "historical" => Ok(Self::Historical),
            "anime" => Ok(Self::Anime),
            "comedy" => Ok(Self::Comedy),
            "noir" => Ok(Self::Noir),
            "western" => Ok(Self::Western),
            "post-apocalyptic" => Ok(Self::PostApocalyptic),
            "superhero" => Ok(Self::Superhero),
            "steampunk" => Ok(Self::Steampunk),
            other => Err(TranslationStyleError(other.to_owned())),
        }
    }
}

/// The selectable translation engine types. The list is extensible; adding a
/// kind does not change the others.
#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineKind {
    /// Any OpenAI-compatible chat-completions endpoint.
    #[default]
    OpenAi,
    /// Offline NMT running locally through the Bergamot sidecar.
    Bergamot,
    /// The credential-free Google Translate web endpoint.
    Google,
    /// A local Ollama server.
    Ollama,
    /// The DeepL API.
    Deepl,
    /// GigaChat, with its own OAuth credentials and model catalog.
    GigaChat,
}

impl EngineKind {
    /// Every kind in a stable order for the settings UI.
    pub const ALL: [Self; 6] = [
        Self::OpenAi,
        Self::Ollama,
        Self::Deepl,
        Self::Google,
        Self::Bergamot,
        Self::GigaChat,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Bergamot => "bergamot",
            Self::Google => "google",
            Self::Ollama => "ollama",
            Self::Deepl => "deepl",
            Self::GigaChat => "gigachat",
        }
    }

    /// The name shown in the settings UI and diagnostics.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::OpenAi => "OpenAI-compatible",
            Self::Bergamot => "Bergamot (offline)",
            Self::Google => "Google Translate",
            Self::Ollama => "Ollama",
            Self::Deepl => "DeepL",
            Self::GigaChat => "GigaChat",
        }
    }

    /// Whether the engine type can stream partial text at all. Plain-text
    /// engines never stream; instruction-capable engines stream when their
    /// own settings enable it.
    pub fn streams(self) -> bool {
        matches!(self, Self::OpenAi | Self::Ollama | Self::GigaChat)
    }
}

impl fmt::Display for EngineKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("unsupported translation engine: {0}")]
pub struct EngineKindError(pub String);

impl FromStr for EngineKind {
    type Err = EngineKindError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "openai" => Ok(Self::OpenAi),
            "bergamot" => Ok(Self::Bergamot),
            "google" => Ok(Self::Google),
            "ollama" => Ok(Self::Ollama),
            "deepl" => Ok(Self::Deepl),
            "gigachat" => Ok(Self::GigaChat),
            other => Err(EngineKindError(other.to_owned())),
        }
    }
}

/// The source language inferred from recognized glyphs: Japanese kana/kanji
/// ranges select Japanese, everything else English.
pub fn infer_source_language(text: &str) -> Language {
    let has_japanese = text.chars().any(|character| {
        matches!(character,
            '\u{3040}'..='\u{30FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
        )
    });
    if has_japanese {
        Language::Ja
    } else {
        Language::En
    }
}

/// The language pair an engine is asked about: the recognized source language
/// and the configured target language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LanguagePair<'a> {
    pub source: Language,
    pub target: &'a str,
}

/// One previous source line and its displayed translation.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextLine {
    source: String,
    translation: String,
}

impl ContextLine {
    pub fn new(
        source: impl Into<String>,
        translation: impl Into<String>,
    ) -> Result<Self, TranslationError> {
        let source = source.into();
        let translation = translation.into();
        let source = source.trim();
        let translation = translation.trim();
        if source.is_empty() || translation.is_empty() {
            return Err(TranslationError::EmptyText);
        }
        Ok(Self {
            source: source.to_owned(),
            translation: translation.to_owned(),
        })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn translation(&self) -> &str {
        &self.translation
    }
}

/// Conversational context and target language for a translation request.
#[derive(Clone, Debug, PartialEq)]
pub struct TranslationContext {
    previous_lines: Vec<ContextLine>,
    game_notes: String,
    target_language: String,
}

impl TranslationContext {
    pub fn new(
        previous_lines: Vec<ContextLine>,
        game_notes: impl Into<String>,
        target_language: impl Into<String>,
    ) -> Result<Self, TranslationError> {
        let target_language = target_language.into();
        let target_language = target_language.trim();
        if target_language.is_empty() {
            return Err(TranslationError::EmptyTargetLanguage);
        }
        Ok(Self {
            previous_lines,
            game_notes: game_notes.into().trim().to_owned(),
            target_language: target_language.to_owned(),
        })
    }

    pub fn previous_lines(&self) -> &[ContextLine] {
        &self.previous_lines
    }

    pub fn game_notes(&self) -> &str {
        &self.game_notes
    }

    pub fn target_language(&self) -> &str {
        &self.target_language
    }
}

/// A single translation request. `generation` lets the pipeline discard a
/// response for a line that has already been superseded.
#[derive(Clone, Debug, PartialEq)]
pub struct TranslationRequest {
    source_text: String,
    context: TranslationContext,
    generation: u64,
}

impl TranslationRequest {
    pub fn new(
        source_text: impl Into<String>,
        context: TranslationContext,
        generation: u64,
    ) -> Result<Self, TranslationError> {
        let source_text = source_text.into();
        let source_text = source_text.trim();
        if source_text.is_empty() {
            return Err(TranslationError::EmptyText);
        }
        Ok(Self {
            source_text: source_text.to_owned(),
            context,
            generation,
        })
    }

    pub fn source_text(&self) -> &str {
        &self.source_text
    }

    pub fn context(&self) -> &TranslationContext {
        &self.context
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum TranslationError {
    #[error("translation text must not be empty")]
    EmptyText,
    #[error("target language must not be empty")]
    EmptyTargetLanguage,
    #[error("no translation credential is configured")]
    MissingCredential,
    #[error("translation request timed out")]
    Timeout,
    #[error("translation provider is rate limited")]
    RateLimited { retry_after: Option<Duration> },
    #[error("translation provider failed: {0}")]
    Provider(String),
    #[error("translation provider returned no usable text")]
    EmptyOutput,
    #[error("translation request was cancelled")]
    Cancelled,
}

/// Receives partial translation text. The blanket implementation lets callers
/// pass ordinary closures without adding a Tokio or channel type to the domain.
pub trait TranslationDeltaSink: Send + Sync {
    fn send(&self, delta: &str);
}

impl<F> TranslationDeltaSink for F
where
    F: Fn(&str) + Send + Sync,
{
    fn send(&self, delta: &str) {
        self(delta);
    }
}

/// A translation provider. The pipeline schedules several requests
/// concurrently, up to the configured limit.
#[async_trait]
pub trait Translator: Send + Sync {
    fn name(&self) -> &str;

    /// The engine type this translator implements.
    fn kind(&self) -> EngineKind;

    /// Whether the engine can translate this language pair. An unsupported
    /// pair is an engine failure; in a chain it falls through to the next
    /// engine, and as the only engine it is an actionable error.
    fn supports(&self, _pair: LanguagePair) -> bool {
        true
    }

    /// Whether this engine delivers partial text when streaming is enabled.
    /// Defaults to the engine type's static capability.
    fn streams(&self) -> bool {
        self.kind().streams()
    }

    async fn translate(&self, request: &TranslationRequest) -> Result<String, TranslationError>;

    /// Translates while forwarding partial text to `sink`. The default keeps
    /// non-streaming providers working and emits no partial updates.
    async fn translate_stream(
        &self,
        request: &TranslationRequest,
        _sink: &dyn TranslationDeltaSink,
    ) -> Result<String, TranslationError> {
        self.translate(request).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_kinds_parse_from_their_config_names() {
        for kind in EngineKind::ALL {
            assert_eq!(kind.as_str().parse::<EngineKind>().unwrap(), kind);
            assert_eq!(
                serde_json::to_string(&kind).unwrap(),
                format!("\"{}\"", kind.as_str())
            );
            assert_eq!(
                serde_json::from_str::<EngineKind>(&format!("\"{}\"", kind.as_str())).unwrap(),
                kind
            );
        }
        assert!("transformer".parse::<EngineKind>().is_err());
        assert!("".parse::<EngineKind>().is_err());
    }

    #[test]
    fn engine_display_names_are_unique_and_non_empty() {
        let names: Vec<&str> = EngineKind::ALL
            .iter()
            .map(|kind| kind.display_name())
            .collect();
        for name in &names {
            assert!(!name.trim().is_empty());
        }
        let unique: std::collections::HashSet<&str> = names.into_iter().collect();
        assert_eq!(unique.len(), EngineKind::ALL.len());
    }

    #[test]
    fn only_instruction_capable_engines_stream() {
        assert!(EngineKind::OpenAi.streams());
        assert!(EngineKind::Ollama.streams());
        assert!(EngineKind::GigaChat.streams());
        assert!(!EngineKind::Deepl.streams());
        assert!(!EngineKind::Google.streams());
        assert!(!EngineKind::Bergamot.streams());
    }

    #[test]
    fn the_default_translator_descriptor_covers_every_pair() {
        struct AnyEngine;

        #[async_trait]
        impl Translator for AnyEngine {
            fn name(&self) -> &str {
                "any"
            }

            fn kind(&self) -> EngineKind {
                EngineKind::Google
            }

            async fn translate(
                &self,
                _request: &TranslationRequest,
            ) -> Result<String, TranslationError> {
                Ok("ок".into())
            }
        }

        let engine = AnyEngine;
        assert_eq!(engine.kind(), EngineKind::Google);
        assert!(engine.supports(LanguagePair {
            source: Language::Ja,
            target: "ru",
        }));
        assert!(!engine.streams(), "google never streams");
    }
}
