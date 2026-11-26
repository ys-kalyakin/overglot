use std::time::Duration;

use overglot_core::{SecretString, TranslationError};
use serde::{Deserialize, Serialize};
use serde_json::json;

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

#[derive(Clone, Debug)]
pub struct DeepSeekClientConfig {
    pub base_url: String,
    pub model: String,
    pub timeout: Duration,
    pub max_retries: u32,
    pub retry_backoff: Duration,
}

impl Default for DeepSeekClientConfig {
    fn default() -> Self {
        Self {
            base_url: "https://api.deepseek.com".to_owned(),
            model: "deepseek-flash".to_owned(),
            timeout: Duration::from_secs(5),
            max_retries: 1,
            retry_backoff: Duration::from_millis(250),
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

/// DeepSeek OpenAI-compatible chat client. Thinking is always disabled.
pub struct DeepSeekClient {
    http: reqwest::Client,
    api_key: SecretString,
    base_url: String,
    model: String,
    max_retries: u32,
    retry_backoff: Duration,
}

impl std::fmt::Debug for DeepSeekClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeepSeekClient")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &self.api_key)
            .finish()
    }
}

impl DeepSeekClient {
    pub fn new(
        config: DeepSeekClientConfig,
        api_key: SecretString,
    ) -> Result<Self, TranslationError> {
        if api_key.is_empty() {
            return Err(TranslationError::MissingCredential);
        }
        if config.model.trim().is_empty() {
            return Err(TranslationError::Provider("model must not be empty".into()));
        }
        let base_url = config.base_url.trim().trim_end_matches('/').to_owned();
        if !base_url.starts_with("http://") && !base_url.starts_with("https://") {
            return Err(TranslationError::Provider("invalid base URL".into()));
        }
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .build()
            .map_err(map_reqwest)?;
        Ok(Self {
            http,
            api_key,
            base_url,
            model: config.model.trim().to_owned(),
            max_retries: config.max_retries,
            retry_backoff: config.retry_backoff,
        })
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    /// Warms the TLS connection with a lightweight authenticated request. The
    /// caller ignores failures at startup; a failed warmup must not prevent the
    /// first subtitle from being translated later.
    pub async fn warmup(&self) -> Result<(), TranslationError> {
        let response = self
            .http
            .get(format!("{}/models", self.base_url))
            .bearer_auth(self.api_key.expose())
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
        let url = format!("{}/chat/completions", self.base_url);
        let body = json!({
            "model": self.model,
            "messages": messages,
            "thinking": { "type": "disabled" },
            "temperature": 0.0,
            "max_tokens": 512,
            "stream": false,
        });
        let mut attempt = 0u32;

        loop {
            let response = self
                .http
                .post(&url)
                .bearer_auth(self.api_key.expose())
                .json(&body)
                .send()
                .await;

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

            let body = response
                .text()
                .await
                .map_err(|error| TranslationError::Provider(error.to_string()))?;
            let parsed: ChatResponse = serde_json::from_str(&body).map_err(|error| {
                TranslationError::Provider(format!("malformed response: {error}"))
            })?;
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
            return Ok(ChatCompletion {
                text: content,
                usage: parsed.usage,
            });
        }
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
