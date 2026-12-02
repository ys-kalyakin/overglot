//! GigaChat transport: OAuth, the Russian trust anchor, and an
//! OpenAI-compatible chat/SSE client with GigaChat's stricter request shape.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use futures_util::StreamExt;
use overglot_core::{
    EngineKind, SecretString, TranslationDeltaSink, TranslationError, TranslationRequest,
    Translator,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::client::{ChatCompletion, ChatMessage, Usage, handle_sse_line};
use crate::engine::infer_source_language;
use crate::prompt::PromptBuilder;

const OAUTH_URL: &str = "https://ngw.devices.sberbank.ru:9443/api/v2/oauth";
const SCOPE: &str = "GIGACHAT_API_PERS";
const DEFAULT_EXPIRY_MS: u64 = 25 * 60 * 1000;
const EXPIRY_SKEW_MS: u64 = 60 * 1000;
// Russian Trusted Root CA from the Ministry of Digital Development;
// https://gu-st.ru/content/lending/russian_trusted_root_ca_pem.crt
// SHA-256 of this PEM: 936a43fe-a6e8e525-bcc0f81a-cd9c3d21-b4fc4b9b-68acea79-06d69800-5afc6504
// Valid until 2032-02-27. Trusted only by the GigaChat client.
const ROOT_CA_PEM: &[u8] = include_bytes!("../assets/russian_trusted_root_ca.pem");
#[cfg(test)]
const ROOT_CA_SHA256: &str = "936a43fea6e8e525bcc0f81acd9c3d21b4fc4b9b68acea7906d698005afc6504";

#[derive(Clone, Debug)]
pub struct GigaChatClientConfig {
    pub model: String,
    pub timeout: Duration,
    pub max_retries: u32,
    pub retry_backoff: Duration,
    pub stream: bool,
}

impl Default for GigaChatClientConfig {
    fn default() -> Self {
        Self {
            model: "GigaChat-2-Max".to_owned(),
            timeout: Duration::from_secs(30),
            max_retries: 1,
            retry_backoff: Duration::from_millis(250),
            stream: true,
        }
    }
}

#[derive(Clone)]
struct CachedToken {
    token: SecretString,
    expires_at_ms: u64,
}

#[derive(Clone)]
struct GigaChatTokenProvider {
    http: reqwest::Client,
    auth_key: SecretString,
    oauth_url: String,
    cached: Arc<Mutex<Option<CachedToken>>>,
}

impl GigaChatTokenProvider {
    fn new(http: reqwest::Client, auth_key: SecretString) -> Self {
        Self::with_oauth_url(http, auth_key, OAUTH_URL.to_owned())
    }

    fn with_oauth_url(http: reqwest::Client, auth_key: SecretString, oauth_url: String) -> Self {
        Self {
            http,
            auth_key,
            oauth_url,
            cached: Arc::new(Mutex::new(None)),
        }
    }

    async fn token(&self) -> Result<SecretString, TranslationError> {
        let mut cached = self.cached.lock().await;
        if let Some(token) = cached.as_ref()
            && token.expires_at_ms > now_ms().saturating_add(EXPIRY_SKEW_MS)
        {
            return Ok(token.token.clone());
        }
        let fresh = self.fetch().await?;
        let token = fresh.token.clone();
        *cached = Some(fresh);
        Ok(token)
    }

    async fn refresh(&self) -> Result<SecretString, TranslationError> {
        let mut cached = self.cached.lock().await;
        let fresh = self.fetch().await?;
        let token = fresh.token.clone();
        *cached = Some(fresh);
        Ok(token)
    }

    async fn fetch(&self) -> Result<CachedToken, TranslationError> {
        let response = self
            .http
            .post(&self.oauth_url)
            .header("RqUID", Uuid::new_v4().to_string())
            .header("Authorization", format!("Basic {}", self.auth_key.expose()))
            .form(&[("scope", SCOPE)])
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
                "GigaChat OAuth HTTP {status}: {}",
                truncate(&body)
            )));
        }
        let body = response
            .text()
            .await
            .map_err(|error| TranslationError::Provider(error.to_string()))?;
        let parsed: OAuthResponse = serde_json::from_str(&body).map_err(|error| {
            TranslationError::Provider(format!("malformed OAuth response: {error}"))
        })?;
        if parsed.access_token.trim().is_empty() {
            return Err(TranslationError::Provider(
                "GigaChat OAuth returned an empty access token".into(),
            ));
        }
        Ok(CachedToken {
            token: SecretString::new(parsed.access_token),
            expires_at_ms: parsed
                .expires_at
                .unwrap_or_else(|| now_ms() + DEFAULT_EXPIRY_MS),
        })
    }
}

#[derive(Clone)]
pub struct GigaChatClient {
    http: reqwest::Client,
    tokens: GigaChatTokenProvider,
    base_url: String,
    model: String,
    timeout: Duration,
    max_retries: u32,
    retry_backoff: Duration,
    stream: bool,
}

impl std::fmt::Debug for GigaChatClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GigaChatClient")
            .field("model", &self.model)
            .field("stream", &self.stream)
            .finish()
    }
}

impl GigaChatClient {
    pub fn new(
        config: GigaChatClientConfig,
        auth_key: SecretString,
    ) -> Result<Self, TranslationError> {
        if config.model.trim().is_empty() {
            return Err(TranslationError::Provider("model must not be empty".into()));
        }
        if auth_key.is_empty() {
            return Err(TranslationError::MissingCredential);
        }
        let certificate = reqwest::Certificate::from_pem(ROOT_CA_PEM).map_err(|error| {
            TranslationError::Provider(format!("GigaChat root CA is invalid: {error}"))
        })?;
        let http = reqwest::Client::builder()
            .add_root_certificate(certificate)
            .timeout(config.timeout)
            .build()
            .map_err(map_reqwest)?;
        let tokens = GigaChatTokenProvider::new(http.clone(), auth_key);
        Ok(Self {
            http,
            tokens,
            base_url: crate::gigachat::base_url(),
            model: config.model.trim().to_owned(),
            timeout: config.timeout,
            max_retries: config.max_retries,
            retry_backoff: config.retry_backoff,
            stream: config.stream,
        })
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn streams(&self) -> bool {
        self.stream
    }

    pub async fn warmup(&self) -> Result<(), TranslationError> {
        let token = self.tokens.token().await?;
        let response = self
            .http
            .get(format!("{}/models", self.base_url))
            .bearer_auth(token.expose())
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
        let mut buffer = String::new();
        let mut content = String::new();
        let mut done = false;

        loop {
            let wait = self.timeout;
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
            }
            if done {
                break;
            }
        }

        if !buffer.trim().is_empty() && handle_sse_line(&buffer, &mut content, sink)? {
            done = true;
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
        json!({
            "model": self.model,
            "messages": messages,
            "temperature": 0.1,
            "max_tokens": 512,
            "stream": stream,
        })
    }

    async fn send_with_retries(
        &self,
        url: &str,
        body: &Value,
    ) -> Result<reqwest::Response, TranslationError> {
        let mut attempt = 0u32;
        let mut refreshed = false;
        loop {
            let token = self.tokens.token().await?;
            let accept = if body.get("stream").and_then(Value::as_bool).unwrap_or(false) {
                "text/event-stream"
            } else {
                "application/json"
            };
            let response = self
                .http
                .post(url)
                .bearer_auth(token.expose())
                .header(reqwest::header::ACCEPT, accept)
                .json(body)
                .send()
                .await;
            let response = match response {
                Ok(response) => response,
                Err(error) => return Err(map_reqwest(error)),
            };
            let status = response.status();

            if status == reqwest::StatusCode::UNAUTHORIZED && !refreshed {
                refreshed = true;
                self.tokens.refresh().await?;
                continue;
            }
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
                    "GigaChat HTTP {status}: {}",
                    truncate(&body)
                )));
            }
            if !status.is_success() {
                let body = response.text().await.unwrap_or_default();
                return Err(TranslationError::Provider(format!(
                    "GigaChat HTTP {status}: {}",
                    truncate(&body)
                )));
            }
            return Ok(response);
        }
    }
}

fn base_url() -> String {
    "https://api.giga.chat/v1".to_owned()
}

pub struct GigaChatTranslator {
    client: GigaChatClient,
    prompt: PromptBuilder,
}

impl GigaChatTranslator {
    pub fn new(client: GigaChatClient, prompt: PromptBuilder) -> Self {
        Self { client, prompt }
    }

    pub fn client(&self) -> &GigaChatClient {
        &self.client
    }
}

#[async_trait]
impl Translator for GigaChatTranslator {
    fn name(&self) -> &str {
        "gigachat"
    }

    fn kind(&self) -> EngineKind {
        EngineKind::GigaChat
    }

    fn streams(&self) -> bool {
        self.client.streams()
    }

    async fn translate(&self, request: &TranslationRequest) -> Result<String, TranslationError> {
        let source_language = infer_source_language(request.source_text());
        let messages = self.prompt.build_messages(request, source_language);
        Ok(self.client.chat(messages).await?.text)
    }

    async fn translate_stream(
        &self,
        request: &TranslationRequest,
        sink: &dyn TranslationDeltaSink,
    ) -> Result<String, TranslationError> {
        let source_language = infer_source_language(request.source_text());
        let messages = self.prompt.build_messages(request, source_language);
        if self.client.streams() {
            Ok(self.client.chat_stream(messages, sink).await?.text)
        } else {
            Ok(self.client.chat(messages).await?.text)
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or_default()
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
struct OAuthResponse {
    access_token: String,
    expires_at: Option<u64>,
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

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};
    use wiremock::matchers::{body_string, header, header_exists, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    #[test]
    fn bundled_root_ca_parses_and_matches_its_fingerprint() {
        assert!(reqwest::Certificate::from_pem(ROOT_CA_PEM).is_ok());
        let digest = Sha256::digest(ROOT_CA_PEM);
        let actual: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(actual, ROOT_CA_SHA256);
    }

    #[tokio::test]
    async fn oauth_sends_the_required_headers_and_reuses_the_token() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/oauth"))
            .and(header("Authorization", "Basic test-key"))
            .and(header_exists("RqUID"))
            .and(body_string("scope=GIGACHAT_API_PERS"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "token-1",
                "expires_at": now_ms() + 3_600_000,
            })))
            .expect(1)
            .mount(&server)
            .await;
        let provider = GigaChatTokenProvider::with_oauth_url(
            reqwest::Client::new(),
            SecretString::new("test-key"),
            format!("{}/oauth", server.uri()),
        );
        assert_eq!(provider.token().await.unwrap().expose(), "token-1");
        assert_eq!(provider.token().await.unwrap().expose(), "token-1");
        server.verify().await;
    }

    #[tokio::test]
    async fn a_401_refreshes_the_token_once_and_retries() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/oauth"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "token",
                "expires_at": now_ms() + 3_600_000,
            })))
            .expect(2)
            .mount(&server)
            .await;
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let chat_calls = calls.clone();
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(move |_request: &wiremock::Request| {
                if chat_calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                    ResponseTemplate::new(401)
                } else {
                    ResponseTemplate::new(200).set_body_json(json!({
                        "choices": [{"message": {"content": "Привет"}}],
                    }))
                }
            })
            .expect(2)
            .mount(&server)
            .await;

        let http = reqwest::Client::new();
        let client = GigaChatClient {
            tokens: GigaChatTokenProvider::with_oauth_url(
                http.clone(),
                SecretString::new("key"),
                format!("{}/oauth", server.uri()),
            ),
            http,
            base_url: server.uri(),
            model: "GigaChat-2-Max".to_owned(),
            timeout: Duration::from_secs(5),
            max_retries: 0,
            retry_backoff: Duration::from_millis(1),
            stream: false,
        };
        let completion = client
            .chat(vec![ChatMessage::user("hello")])
            .await
            .expect("translation");
        assert_eq!(completion.text, "Привет");
        server.verify().await;
    }

    #[tokio::test]
    async fn an_expiring_token_is_refreshed_before_it_is_reused() {
        let server = MockServer::start().await;
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let oauth_calls = calls.clone();
        Mock::given(method("POST"))
            .and(path("/oauth"))
            .respond_with(move |_request: &wiremock::Request| {
                let call = oauth_calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                ResponseTemplate::new(200).set_body_json(json!({
                    "access_token": format!("token-{call}"),
                    "expires_at": now_ms() + 1_000 + (call as u64 * 3_600_000),
                }))
            })
            .expect(2)
            .mount(&server)
            .await;
        let provider = GigaChatTokenProvider::with_oauth_url(
            reqwest::Client::new(),
            SecretString::new("key"),
            format!("{}/oauth", server.uri()),
        );
        assert_eq!(provider.token().await.unwrap().expose(), "token-0");
        assert_eq!(provider.token().await.unwrap().expose(), "token-1");
        server.verify().await;
    }

    #[tokio::test]
    async fn a_repeated_401_does_not_loop() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/oauth"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "access_token": "token",
                "expires_at": now_ms() + 3_600_000,
            })))
            .expect(2)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(ResponseTemplate::new(401))
            .expect(2)
            .mount(&server)
            .await;
        let http = reqwest::Client::new();
        let client = GigaChatClient {
            tokens: GigaChatTokenProvider::with_oauth_url(
                http.clone(),
                SecretString::new("key"),
                format!("{}/oauth", server.uri()),
            ),
            http,
            base_url: server.uri(),
            model: "GigaChat-2-Max".to_owned(),
            timeout: Duration::from_secs(5),
            max_retries: 0,
            retry_backoff: Duration::from_millis(1),
            stream: false,
        };
        assert!(client.chat(vec![ChatMessage::user("hello")]).await.is_err());
        server.verify().await;
    }

    #[tokio::test]
    async fn an_oauth_failure_is_a_provider_error() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/oauth"))
            .respond_with(ResponseTemplate::new(500).set_body_string("nope"))
            .expect(1)
            .mount(&server)
            .await;
        let provider = GigaChatTokenProvider::with_oauth_url(
            reqwest::Client::new(),
            SecretString::new("key"),
            format!("{}/oauth", server.uri()),
        );
        assert!(provider.token().await.is_err());
        server.verify().await;
    }

    #[test]
    fn subtitle_wrappers_are_removed_by_existing_hygiene() {
        assert_eq!(
            crate::hygiene::clean_output("<subtitle>Привет</subtitle>").unwrap(),
            "Привет"
        );
    }

    #[test]
    fn request_body_uses_a_positive_temperature_and_selected_model() {
        let client = GigaChatClient::test_stub("GigaChat-3-Lightning");
        let body = client.request_body(vec![ChatMessage::user("hi")], true);
        assert_eq!(body["model"], "GigaChat-3-Lightning");
        assert_eq!(body["temperature"], 0.1);
        assert_eq!(body["stream"], true);
        assert!(body.get("thinking").is_none());
        assert!(body.get("extra_body").is_none());
    }

    // Run with:
    // GIGACHAT_AUTH_KEY=... cargo test -p overglot-translation \
    //   live_gigachat_translates_a_short_line -- --ignored
    #[tokio::test]
    #[ignore = "requires GIGACHAT_AUTH_KEY and network access"]
    async fn live_gigachat_translates_a_short_line() {
        let Ok(key) = std::env::var("GIGACHAT_AUTH_KEY") else {
            return;
        };
        let client = GigaChatClient::new(
            GigaChatClientConfig {
                model: "GigaChat-2-Max".to_owned(),
                timeout: Duration::from_secs(30),
                ..GigaChatClientConfig::default()
            },
            SecretString::new(key.trim().to_owned()),
        )
        .expect("client");
        let completion = client
            .chat(vec![ChatMessage::user(
                "Translate into Russian, output only the translation: Hello",
            )])
            .await
            .expect("translation");
        assert!(!completion.text.trim().is_empty());
    }

    impl GigaChatClient {
        fn test_stub(model: &str) -> Self {
            let http = reqwest::Client::new();
            Self {
                tokens: GigaChatTokenProvider::new(http.clone(), SecretString::new("test-key")),
                http,
                base_url: base_url(),
                model: model.to_owned(),
                timeout: Duration::from_secs(5),
                max_retries: 0,
                retry_backoff: Duration::from_millis(1),
                stream: true,
            }
        }
    }
}
