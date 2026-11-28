use async_trait::async_trait;
use overglot_core::{
    EngineKind, TranslationDeltaSink, TranslationError, TranslationRequest, Translator,
};

use crate::client::OpenAiClient;
use crate::engine::infer_source_language;
use crate::prompt::PromptBuilder;

/// A placeholder for an enabled fallback engine that could not be constructed
/// (a missing credential, an unusable address). It keeps the chain aligned
/// with the configured engine order and fails every attempt with the original
/// actionable error, so the request still falls through to the next engine.
pub struct FailedEngine {
    kind: EngineKind,
    reason: String,
}

impl FailedEngine {
    pub fn new(kind: EngineKind, reason: impl Into<String>) -> Self {
        Self {
            kind,
            reason: reason.into(),
        }
    }
}

#[async_trait]
impl Translator for FailedEngine {
    fn name(&self) -> &str {
        "failed"
    }

    fn kind(&self) -> EngineKind {
        self.kind
    }

    async fn translate(&self, _request: &TranslationRequest) -> Result<String, TranslationError> {
        Err(TranslationError::Provider(self.reason.clone()))
    }
}

/// The pipeline-facing translator: builds the context prompt and calls the
/// configured OpenAI-compatible client.
pub struct OpenAiTranslator {
    client: OpenAiClient,
    prompt: PromptBuilder,
}

impl OpenAiTranslator {
    pub fn new(client: OpenAiClient, prompt: PromptBuilder) -> Self {
        Self { client, prompt }
    }

    pub fn client(&self) -> &OpenAiClient {
        &self.client
    }

    pub fn prompt(&self) -> &PromptBuilder {
        &self.prompt
    }
}

#[async_trait]
impl Translator for OpenAiTranslator {
    fn name(&self) -> &str {
        "openai"
    }

    fn kind(&self) -> EngineKind {
        EngineKind::OpenAi
    }

    fn streams(&self) -> bool {
        self.client.streams()
    }

    async fn translate(&self, request: &TranslationRequest) -> Result<String, TranslationError> {
        let source_language = infer_source_language(request.source_text());
        let messages = self.prompt.build_messages(request, source_language);
        let completion = self.client.chat(messages).await?;
        Ok(completion.text)
    }

    async fn translate_stream(
        &self,
        request: &TranslationRequest,
        sink: &dyn TranslationDeltaSink,
    ) -> Result<String, TranslationError> {
        let source_language = infer_source_language(request.source_text());
        let messages = self.prompt.build_messages(request, source_language);
        if self.client.streams() {
            self.client
                .chat_stream(messages, sink)
                .await
                .map(|completion| completion.text)
        } else {
            self.client
                .chat(messages)
                .await
                .map(|completion| completion.text)
        }
    }
}
