use std::time::Duration;

use async_trait::async_trait;
use futures_util::StreamExt;
use overglot_core::{
    EngineKind, TranslationDeltaSink, TranslationError, TranslationRequest, Translator,
};
use serde::Deserialize;

use crate::engine::infer_source_language;
use crate::prompt::PromptBuilder;

#[derive(Clone, Debug)]
pub struct OllamaClientConfig {
    /// The Ollama server address, e.g. `http://127.0.0.1:11434`.
    pub host: String,
    pub model: String,
    pub timeout: Duration,
    pub stream: bool,
}

impl Default for OllamaClientConfig {
    fn default() -> Self {
        Self {
            host: "http://127.0.0.1:11434".to_owned(),
            model: String::new(),
            timeout: Duration::from_secs(5),
            stream: true,
        }
    }
}

#[derive(Debug)]
pub struct OllamaClient {
    http: reqwest::Client,
    host: String,
    model: String,
    timeout: Duration,
    stream: bool,
}

#[derive(Deserialize)]
struct ChatChunk {
    #[serde(default)]
    message: Option<ChatMessageChunk>,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Deserialize)]
struct ChatMessageChunk {
    #[serde(default)]
    content: Option<String>,
}

#[derive(Deserialize)]
struct TagsResponse {
    #[serde(default)]
    models: Vec<TagModel>,
}

#[derive(Deserialize)]
struct TagModel {
    name: String,
}

impl OllamaClient {
    pub fn new(config: OllamaClientConfig) -> Result<Self, TranslationError> {
        let host = config.host.trim().trim_end_matches('/').to_owned();
        if host.is_empty() || (!host.starts_with("http://") && !host.starts_with("https://")) {
            return Err(TranslationError::Provider(
                "the Ollama host must start with http:// or https://".into(),
            ));
        }
        if config.model.trim().is_empty() {
            return Err(TranslationError::Provider(
                "the Ollama model must not be empty".into(),
            ));
        }
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .build()
            .map_err(map_reqwest)?;
        Ok(Self {
            http,
            host,
            model: config.model.trim().to_owned(),
            timeout: config.timeout,
            stream: config.stream,
        })
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn streams(&self) -> bool {
        self.stream
    }

    /// Lists the models installed on the server. Also serves as the
    /// reachability probe for diagnostics.
    pub async fn list_models(&self) -> Result<Vec<String>, TranslationError> {
        let response = self
            .http
            .get(format!("{}/api/tags", self.host))
            .send()
            .await
            .map_err(map_reqwest)?;
        let status = response.status();
        if !status.is_success() {
            return Err(TranslationError::Provider(format!("HTTP {status}")));
        }
        let parsed: TagsResponse = response
            .json()
            .await
            .map_err(|error| TranslationError::Provider(format!("malformed response: {error}")))?;
        Ok(parsed.models.into_iter().map(|model| model.name).collect())
    }

    /// Translates through `/api/chat` with the given prompt messages.
    pub async fn chat(
        &self,
        messages: Vec<crate::client::ChatMessage>,
    ) -> Result<String, TranslationError> {
        let body = self.request_body(messages, false);
        let response = self
            .http
            .post(format!("{}/api/chat", self.host))
            .json(&body)
            .send()
            .await
            .map_err(map_reqwest)?;
        let status = response.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(TranslationError::RateLimited { retry_after: None });
        }
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(TranslationError::Provider(format!(
                "HTTP {status}: {}",
                truncate(&body)
            )));
        }
        let parsed: ChatChunk = response
            .json()
            .await
            .map_err(|error| TranslationError::Provider(format!("malformed response: {error}")))?;
        if let Some(error) = parsed.error {
            return Err(TranslationError::Provider(error));
        }
        let content = parsed
            .message
            .and_then(|message| message.content)
            .unwrap_or_default();
        let content = content.trim().to_owned();
        if content.is_empty() {
            return Err(TranslationError::EmptyOutput);
        }
        Ok(content)
    }

    /// Streams `/api/chat` NDJSON chunks, forwarding content deltas as they
    /// arrive. The returned text is the complete accumulated translation.
    pub async fn chat_stream(
        &self,
        messages: Vec<crate::client::ChatMessage>,
        sink: &dyn TranslationDeltaSink,
    ) -> Result<String, TranslationError> {
        let body = self.request_body(messages, true);
        let response = self
            .http
            .post(format!("{}/api/chat", self.host))
            .json(&body)
            .send()
            .await
            .map_err(map_reqwest)?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(TranslationError::Provider(format!(
                "HTTP {status}: {}",
                truncate(&body)
            )));
        }

        let mut stream = response.bytes_stream();
        let idle_timeout = self.timeout.min(Duration::from_secs(2));
        let mut buffer = String::new();
        let mut content = String::new();
        let mut first = true;
        let mut done = false;

        loop {
            let wait = if first {
                self.timeout.min(Duration::from_secs(2))
            } else {
                idle_timeout
            };
            let next = tokio::time::timeout(wait, stream.next()).await;
            let chunk = match next {
                Err(_) => return Err(TranslationError::Timeout),
                Ok(None) => break,
                Ok(Some(Err(error))) => return Err(map_reqwest(error)),
                Ok(Some(Ok(chunk))) => chunk,
            };
            buffer.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(position) = buffer.find('\n') {
                let line: String = buffer.drain(..=position).collect();
                if handle_ndjson_line(&line, &mut content, sink)? {
                    done = true;
                    break;
                }
                first = false;
            }
            if done {
                break;
            }
        }

        if !buffer.trim().is_empty() && !done {
            let _ = handle_ndjson_line(&buffer, &mut content, sink)?;
        }

        let text = content.trim().to_owned();
        if text.is_empty() {
            return Err(TranslationError::EmptyOutput);
        }
        Ok(text)
    }

    fn request_body(
        &self,
        messages: Vec<crate::client::ChatMessage>,
        stream: bool,
    ) -> serde_json::Value {
        serde_json::json!({
            "model": self.model,
            "messages": messages,
            "stream": stream,
            "options": { "temperature": 0.0 },
        })
    }
}

fn handle_ndjson_line(
    line: &str,
    content: &mut String,
    sink: &dyn TranslationDeltaSink,
) -> Result<bool, TranslationError> {
    let line = line.trim();
    if line.is_empty() {
        return Ok(false);
    }
    let chunk: ChatChunk = serde_json::from_str(line)
        .map_err(|error| TranslationError::Provider(format!("malformed stream: {error}")))?;
    if let Some(error) = chunk.error {
        return Err(TranslationError::Provider(error));
    }
    if let Some(delta) = chunk.message.and_then(|message| message.content)
        && !delta.is_empty()
    {
        content.push_str(&delta);
        sink.send(&delta);
    }
    Ok(chunk.done)
}

fn truncate(body: &str) -> String {
    body.chars().take(512).collect()
}

fn map_reqwest(error: reqwest::Error) -> TranslationError {
    if error.is_timeout() {
        TranslationError::Timeout
    } else {
        TranslationError::Provider(error.to_string())
    }
}

/// The Ollama engine: instruction-capable like `openai` — the same context
/// lines, game notes, style presets, and untrusted-text framing apply, only
/// the transport differs. An unreachable server is a normal engine failure.
pub struct OllamaTranslator {
    client: OllamaClient,
    prompt: PromptBuilder,
}

impl OllamaTranslator {
    pub fn new(client: OllamaClient, prompt: PromptBuilder) -> Self {
        Self { client, prompt }
    }

    pub fn client(&self) -> &OllamaClient {
        &self.client
    }

    pub fn prompt(&self) -> &PromptBuilder {
        &self.prompt
    }
}

#[async_trait]
impl Translator for OllamaTranslator {
    fn name(&self) -> &str {
        "ollama"
    }

    fn kind(&self) -> EngineKind {
        EngineKind::Ollama
    }

    fn streams(&self) -> bool {
        self.client.streams()
    }

    async fn translate(&self, request: &TranslationRequest) -> Result<String, TranslationError> {
        let source_language = infer_source_language(request.source_text());
        let messages = self.prompt.build_messages(request, source_language);
        self.client.chat(messages).await
    }

    async fn translate_stream(
        &self,
        request: &TranslationRequest,
        sink: &dyn TranslationDeltaSink,
    ) -> Result<String, TranslationError> {
        let source_language = infer_source_language(request.source_text());
        let messages = self.prompt.build_messages(request, source_language);
        if self.client.streams() {
            self.client.chat_stream(messages, sink).await
        } else {
            self.client.chat(messages).await
        }
    }
}
