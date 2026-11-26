use async_trait::async_trait;
use overglot_core::{Language, TranslationError, TranslationRequest, Translator};

use crate::client::DeepSeekClient;
use crate::prompt::PromptBuilder;

/// The pipeline-facing translator: builds the context prompt and calls the
/// DeepSeek client.
pub struct DeepSeekTranslator {
    client: DeepSeekClient,
    prompt: PromptBuilder,
}

impl DeepSeekTranslator {
    pub fn new(client: DeepSeekClient, prompt: PromptBuilder) -> Self {
        Self { client, prompt }
    }

    pub fn client(&self) -> &DeepSeekClient {
        &self.client
    }

    pub fn prompt(&self) -> &PromptBuilder {
        &self.prompt
    }
}

#[async_trait]
impl Translator for DeepSeekTranslator {
    fn name(&self) -> &str {
        "deepseek"
    }

    async fn translate(&self, request: &TranslationRequest) -> Result<String, TranslationError> {
        let source_language = infer_source_language(request.source_text());
        let messages = self.prompt.build_messages(request, source_language);
        let completion = self.client.chat(messages).await?;
        Ok(completion.text)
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
