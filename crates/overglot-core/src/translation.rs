use std::time::Duration;

use async_trait::async_trait;
use thiserror::Error;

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
