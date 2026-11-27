use async_trait::async_trait;
use overglot_core::{
    Language, TranslationDeltaSink, TranslationError, TranslationRequest, Translator,
};

use crate::client::OpenAiClient;
use crate::prompt::PromptBuilder;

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

fn infer_source_language(text: &str) -> Language {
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
