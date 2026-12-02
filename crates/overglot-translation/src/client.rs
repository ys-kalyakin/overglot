use std::time::Duration;

use futures_util::StreamExt;
use overglot_core::{SecretString, TranslationDeltaSink, TranslationError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenAiPreset {
    #[default]
    DeepSeek,
    Generic,
}

#[derive(Clone, Debug)]
pub struct OpenAiClientConfig {
    pub base_url: String,
    pub model: String,
    pub timeout: Duration,
    pub max_retries: u32,
    pub retry_backoff: Duration,
    pub stream: bool,
    pub preset: OpenAiPreset,
    pub extra_body: Option<Value>,
}

impl Default for OpenAiClientConfig {
    fn default() -> Self {
        Self {
            base_url: "https://api.deepseek.com".to_owned(),
            model: "deepseek-flash".to_owned(),
            timeout: Duration::from_secs(5),
            max_retries: 1,
            retry_backoff: Duration::from_millis(250),
            stream: true,
            preset: OpenAiPreset::DeepSeek,
            extra_body: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".into(),
            content: content.into(),
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            content: content.into(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Usage {
    #[serde(default)]
    pub prompt_tokens: u64,
    #[serde(default)]
    pub completion_tokens: u64,
    #[serde(default)]
    pub total_tokens: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatCompletion {
    pub text: String,
    pub usage: Option<Usage>,
}

/// OpenAI-compatible chat completions client. Works with DeepSeek, OpenAI, and
/// local servers that implement the same endpoint.
#[derive(Clone)]
pub struct OpenAiClient {
    http: reqwest::Client,
    api_key: Option<SecretString>,
    base_url: String,
    model: String,
    timeout: Duration,
    max_retries: u32,
    retry_backoff: Duration,
    stream: bool,
    preset: OpenAiPreset,
    extra_body: Option<Value>,
}

impl std::fmt::Debug for OpenAiClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiClient")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &self.api_key)
            .field("stream", &self.stream)
            .field("preset", &self.preset)
            .finish()
    }
}

impl OpenAiClient {
    pub fn new(
        config: OpenAiClientConfig,
        api_key: Option<SecretString>,
    ) -> Result<Self, TranslationError> {
        let base_url = config.base_url.trim().trim_end_matches('/').to_owned();
        if base_url.is_empty()
            || (!base_url.starts_with("http://") && !base_url.starts_with("https://"))
        {
            return Err(TranslationError::Provider("invalid base URL".into()));
        }
        if config.model.trim().is_empty() {
            return Err(TranslationError::Provider("model must not be empty".into()));
        }
        if let Some(extra_body) = &config.extra_body
            && !extra_body.is_object()
        {
            return Err(TranslationError::Provider(
                "extra body must be a JSON object".into(),
            ));
        }
        let api_key = api_key.filter(|key| !key.is_empty());
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .build()
            .map_err(map_reqwest)?;
        Ok(Self {
            http,
            api_key,
            base_url,
            model: config.model.trim().to_owned(),
            timeout: config.timeout,
            max_retries: config.max_retries,
            retry_backoff: config.retry_backoff,
            stream: config.stream,
            preset: config.preset,
            extra_body: config.extra_body,
        })
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn streams(&self) -> bool {
        self.stream
    }

    pub fn has_credential(&self) -> bool {
        self.api_key.is_some()
    }

    /// Warms the TLS connection with a lightweight authenticated request. The
    /// caller ignores failures at startup; a failed warmup must not prevent the
    /// first subtitle from being translated later.
    pub async fn warmup(&self) -> Result<(), TranslationError> {
        let response = self
            .authorize(self.http.get(format!("{}/models", self.base_url)))
            .send()
            .await
            .map_err(map_reqwest)?;
        drop(response);
        Ok(())
    }

    pub async fn chat(
        &self,
        messages: Vec<ChatMessage>,
    ) -> Result<ChatCompletion, TranslationError> {
        let body = self.request_body(messages, false);
        let response = self
            .send_with_retries(&format!("{}/chat/completions", self.base_url), &body)
            .await?;
        let body = response
            .text()
            .await
            .map_err(|error| TranslationError::Provider(error.to_string()))?;
        let parsed: ChatResponse = serde_json::from_str(&body)
            .map_err(|error| TranslationError::Provider(format!("malformed response: {error}")))?;
        let content = parsed
            .choices
            .into_iter()
            .next()
            .and_then(|choice| choice.message.content)
            .unwrap_or_default();
        let content = content.trim().to_owned();
        if content.is_empty() {
            return Err(TranslationError::EmptyOutput);
        }
        Ok(ChatCompletion {
            text: content,
            usage: parsed.usage,
        })
    }

    /// Requests a streamed completion and forwards content deltas as they
    /// arrive. The returned text is the complete accumulated translation.
    pub async fn chat_stream(
        &self,
        messages: Vec<ChatMessage>,
        sink: &dyn TranslationDeltaSink,
    ) -> Result<ChatCompletion, TranslationError> {
        let body = self.request_body(messages, true);
        let response = self
            .send_with_retries(&format!("{}/chat/completions", self.base_url), &body)
            .await?;

        let mut stream = response.bytes_stream();
        let first_timeout = self.timeout;
        let idle_timeout = self.timeout;
        let mut buffer = String::new();
        let mut content = String::new();
        let mut first = true;
        let mut done = false;

        loop {
            let wait = if first { first_timeout } else { idle_timeout };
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
                if handle_sse_line(&line, &mut content, sink)? {
                    done = true;
                    break;
                }
                first = false;
            }
            if done {
                break;
            }
        }

        if !buffer.trim().is_empty() {
            if handle_sse_line(&buffer, &mut content, sink)? {
                done = true;
            }
        }
        if !done {
            return Err(TranslationError::Provider(
                "the stream ended before its completion signal".into(),
            ));
        }

        let text = content.trim().to_owned();
        if text.is_empty() {
            return Err(TranslationError::EmptyOutput);
        }
        Ok(ChatCompletion { text, usage: None })
    }

    fn request_body(&self, messages: Vec<ChatMessage>, stream: bool) -> Value {
        let mut body = json!({
            "model": self.model,
            "messages": messages,
            "temperature": 0.0,
            "max_tokens": 512,
            "stream": stream,
        });
        if self.preset == OpenAiPreset::DeepSeek {
            body["thinking"] = json!({ "type": "disabled" });
        }
        if let Some(extra) = &self.extra_body
            && let (Some(target), Some(extra)) = (body.as_object_mut(), extra.as_object())
        {
            for (key, value) in extra {
                target.insert(key.clone(), value.clone());
            }
        }
        body
    }

    fn authorize(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.api_key {
            Some(key) => request.bearer_auth(key.expose()),
            None => request,
        }
    }

    async fn send_with_retries(
        &self,
        url: &str,
        body: &Value,
    ) -> Result<reqwest::Response, TranslationError> {
        let mut attempt = 0u32;
        loop {
            let response = self.authorize(self.http.post(url).json(body)).send().await;
            let response = match response {
                Ok(response) => response,
                Err(error) => return Err(map_reqwest(error)),
            };
            let status = response.status();

            if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                let retry_after = response
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|value| value.to_str().ok())
                    .and_then(|value| value.parse::<u64>().ok())
                    .map(Duration::from_secs);
                if attempt < self.max_retries {
                    attempt += 1;
                    sleep_backoff(self.retry_backoff, attempt).await;
                    continue;
                }
                return Err(TranslationError::RateLimited { retry_after });
            }

            if status.is_server_error() {
                let body = response.text().await.unwrap_or_default();
                if attempt < self.max_retries {
                    attempt += 1;
                    sleep_backoff(self.retry_backoff, attempt).await;
                    continue;
                }
                return Err(TranslationError::Provider(format!(
                    "HTTP {status}: {}",
                    truncate(&body)
                )));
            }

            if !status.is_success() {
                let body = response.text().await.unwrap_or_default();
                return Err(TranslationError::Provider(format!(
                    "HTTP {status}: {}",
                    truncate(&body)
                )));
            }

            return Ok(response);
        }
    }
}

pub(crate) fn handle_sse_line(
    line: &str,
    content: &mut String,
    sink: &dyn TranslationDeltaSink,
) -> Result<bool, TranslationError> {
    let line = line.trim_end_matches(['\r', '\n']);
    let Some(payload) = line.strip_prefix("data:") else {
        return Ok(false);
    };
    let payload = payload.trim();
    if payload.is_empty() {
        return Ok(false);
    }
    if payload == "[DONE]" {
        return Ok(true);
    }
    let value: Value = serde_json::from_str(payload)
        .map_err(|error| TranslationError::Provider(format!("malformed stream: {error}")))?;
    if let Some(error) = value.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("stream error");
        return Err(TranslationError::Provider(message.to_owned()));
    }
    let delta = value
        .pointer("/choices/0/delta/content")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if !delta.is_empty() {
        content.push_str(delta);
        sink.send(delta);
    }
    match value
        .pointer("/choices/0/finish_reason")
        .and_then(Value::as_str)
        .filter(|reason| !reason.is_empty())
    {
        Some("stop") => Ok(true),
        Some(reason) => Err(TranslationError::Provider(format!(
            "the provider stopped the stream with finish_reason `{reason}`"
        ))),
        None => Ok(false),
    }
}

async fn sleep_backoff(base: Duration, attempt: u32) {
    let jitter = Duration::from_millis(u64::from(attempt) * 17 % 50);
    tokio::time::sleep(base * attempt + jitter).await;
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

#[derive(Deserialize)]
struct ChatResponse {
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Choice {
    message: ResponseMessage,
}

#[derive(Deserialize)]
struct ResponseMessage {
    content: Option<String>,
}
