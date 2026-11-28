use std::time::Duration;

use async_trait::async_trait;
use overglot_core::{
    EngineKind, Language, LanguagePair, TranslationError, TranslationRequest, Translator,
};

/// A plain-text engine on the credential-free Google Translate web endpoint.
/// The request carries only the source text and the language pair, no key and
/// no image data. The endpoint is unofficial: every failure — rate limiting,
/// a changed format, a blocked pair — is a normal engine failure that can
/// fall through the chain.
#[derive(Debug)]
pub struct GoogleClient {
    http: reqwest::Client,
    endpoint: String,
    timeout: Duration,
}

impl GoogleClient {
    pub fn new(timeout: Duration) -> Self {
        Self::with_endpoint(
            "https://translate.googleapis.com/translate_a/single",
            timeout,
        )
    }

    pub fn with_endpoint(endpoint: impl Into<String>, timeout: Duration) -> Self {
        let http = match reqwest::Client::builder().timeout(timeout).build() {
            Ok(client) => client,
            Err(_) => reqwest::Client::new(),
        };
        Self {
            http,
            endpoint: endpoint.into(),
            timeout,
        }
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Translates one text. `source` may be auto-detected by the service when
    /// unknown.
    pub async fn translate(
        &self,
        text: &str,
        source: Option<Language>,
        target: &str,
    ) -> Result<String, TranslationError> {
        let query = [
            ("client", "gtx"),
            (
                "sl",
                source.map(|language| language.as_str()).unwrap_or("auto"),
            ),
            ("tl", target),
            ("dt", "t"),
            ("q", text),
        ];
        let response = self
            .http
            .get(&self.endpoint)
            .query(&query)
            .send()
            .await
            .map_err(map_reqwest)?;
        let status = response.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS
            || status == reqwest::StatusCode::FORBIDDEN
        {
            return Err(TranslationError::RateLimited { retry_after: None });
        }
        if !status.is_success() {
            return Err(TranslationError::Provider(format!("HTTP {status}")));
        }
        let parsed: serde_json::Value = response
            .json()
            .await
            .map_err(|error| TranslationError::Provider(format!("malformed response: {error}")))?;
        // The web endpoint answers with [["translated", "source", ...], [...], ...].
        let segments = parsed
            .get(0)
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| {
                TranslationError::Provider("malformed response: missing segments".into())
            })?;
        let mut translated = String::new();
        for segment in segments {
            if let Some(piece) = segment.get(0).and_then(serde_json::Value::as_str) {
                translated.push_str(piece);
            }
        }
        let translated = translated.trim().to_owned();
        if translated.is_empty() {
            return Err(TranslationError::EmptyOutput);
        }
        Ok(translated)
    }
}

fn map_reqwest(error: reqwest::Error) -> TranslationError {
    if error.is_timeout() {
        TranslationError::Timeout
    } else {
        TranslationError::Provider(error.to_string())
    }
}

/// The Google engine. Rate limiting and format changes are engine failures,
/// never pipeline crashes.
pub struct GoogleTranslator {
    client: GoogleClient,
}

impl GoogleTranslator {
    pub fn new(client: GoogleClient) -> Self {
        Self { client }
    }

    pub fn client(&self) -> &GoogleClient {
        &self.client
    }
}

#[async_trait]
impl Translator for GoogleTranslator {
    fn name(&self) -> &str {
        "google"
    }

    fn kind(&self) -> EngineKind {
        EngineKind::Google
    }

    /// The web endpoint handles the recognized source languages into common
    /// targets; anything else reaches the service and fails normally.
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
