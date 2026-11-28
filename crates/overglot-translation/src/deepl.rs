use std::time::Duration;

use async_trait::async_trait;
use overglot_core::{
    EngineKind, Language, LanguagePair, SecretString, TranslationError, TranslationRequest,
    Translator,
};
use serde::Deserialize;

/// A plain-text engine: the request carries only the recognized source text
/// and the language pair — never context lines, game notes, style
/// instructions, or image data. Results are final text; streaming does not
/// apply.
#[derive(Debug)]
pub struct DeeplClient {
    http: reqwest::Client,
    api_key: Option<SecretString>,
    host: String,
}

#[derive(Deserialize)]
struct TranslateResponse {
    #[serde(default)]
    translations: Vec<Translation>,
}

#[derive(Deserialize)]
struct Translation {
    #[serde(default)]
    text: Option<String>,
}

impl DeeplClient {
    /// The key suffix `:fx` selects the free host; anything else is pro.
    /// Without a key the client stays disabled: every attempt reports a
    /// missing-credential error with an actionable message.
    pub fn new(api_key: Option<SecretString>, timeout: Duration) -> Self {
        let host = Self::host_for_key(api_key.as_ref());
        Self::with_host(api_key, host, timeout)
    }

    /// A client pointed at an explicit host; tests inject a local fake.
    pub fn with_host(
        api_key: Option<SecretString>,
        host: impl Into<String>,
        timeout: Duration,
    ) -> Self {
        let http = match reqwest::Client::builder().timeout(timeout).build() {
            Ok(client) => client,
            // Network setup failures surface on the first attempt instead.
            Err(_) => reqwest::Client::new(),
        };
        Self {
            http,
            api_key: api_key.filter(|key| !key.is_empty()),
            host: host.into(),
        }
    }

    /// The key suffix `:fx` selects the free host; anything else is pro.
    fn host_for_key(api_key: Option<&SecretString>) -> &'static str {
        match api_key {
            Some(key) if key.expose().ends_with(":fx") => "https://api-free.deepl.com",
            _ => "https://api.deepl.com",
        }
    }

    pub fn has_credential(&self) -> bool {
        self.api_key.is_some()
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    /// Translates one text. `source` is sent when known so DeepL does not
    /// have to re-detect it.
    pub async fn translate(
        &self,
        text: &str,
        source: Option<Language>,
        target: &str,
    ) -> Result<String, TranslationError> {
        let Some(api_key) = &self.api_key else {
            return Err(TranslationError::MissingCredential);
        };
        let mut body = serde_json::json!({
            "text": [text],
            "target_lang": target_lang_code(target),
        });
        if let Some(source) = source
            && let Some(source_lang) = source_lang_code(source)
        {
            body["source_lang"] = serde_json::Value::String(source_lang.to_owned());
        }
        let response = self
            .http
            .post(format!("{}/v2/translate", self.host))
            .header(
                "Authorization",
                format!("DeepL-Auth-Key {}", api_key.expose()),
            )
            .json(&body)
            .send()
            .await
            .map_err(map_reqwest)?;
        let status = response.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            let retry_after = response
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u64>().ok())
                .map(Duration::from_secs);
            return Err(TranslationError::RateLimited { retry_after });
        }
        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(TranslationError::Provider(format!(
                "HTTP {status}: {}",
                body.chars().take(512).collect::<String>()
            )));
        }
        let parsed: TranslateResponse = response
            .json()
            .await
            .map_err(|error| TranslationError::Provider(format!("malformed response: {error}")))?;
        let text = parsed
            .translations
            .into_iter()
            .next()
            .and_then(|translation| translation.text)
            .unwrap_or_default();
        let text = text.trim().to_owned();
        if text.is_empty() {
            return Err(TranslationError::EmptyOutput);
        }
        Ok(text)
    }
}

/// DeepL wants uppercase BCP-47-ish codes for known languages. A configured
/// target outside the known list is still sent uppercased.
fn target_lang_code(target: &str) -> String {
    target
        .split('-')
        .next()
        .unwrap_or(target)
        .to_ascii_uppercase()
}

fn source_lang_code(source: Language) -> Option<&'static str> {
    match source {
        Language::Ja => Some("JA"),
        Language::En => Some("EN"),
    }
}

fn map_reqwest(error: reqwest::Error) -> TranslationError {
    if error.is_timeout() {
        TranslationError::Timeout
    } else {
        TranslationError::Provider(error.to_string())
    }
}

/// The DeepL engine. Unreachable servers, quota errors, and unsupported pairs
/// are normal engine failures that fall through the chain.
pub struct DeeplTranslator {
    client: DeeplClient,
}

impl DeeplTranslator {
    pub fn new(client: DeeplClient) -> Self {
        Self { client }
    }

    pub fn client(&self) -> &DeeplClient {
        &self.client
    }
}

#[async_trait]
impl Translator for DeeplTranslator {
    fn name(&self) -> &str {
        "deepl"
    }

    fn kind(&self) -> EngineKind {
        EngineKind::Deepl
    }

    /// DeepL supports the recognized source languages and common targets.
    /// An unknown configured target still reaches the API, which reports the
    /// problem as a normal provider failure.
    fn supports(&self, pair: LanguagePair) -> bool {
        matches!(pair.source, Language::Ja | Language::En)
    }

    async fn translate(&self, request: &TranslationRequest) -> Result<String, TranslationError> {
        let source = crate::engine::infer_source_language(request.source_text());
        self.client
            .translate(
                request.source_text(),
                Some(source),
                request.context().target_language(),
            )
            .await
    }
}
