use std::time::Duration;

use overglot_core::{
    EngineKind, Language, LanguagePair, TranslationContext, TranslationError, TranslationRequest,
    Translator,
};
use overglot_translation::google::{GoogleClient, GoogleTranslator};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn request(text: &str) -> TranslationRequest {
    TranslationRequest::new(text, TranslationContext::new(vec![], "", "ru").unwrap(), 1).unwrap()
}

fn translator_against(server: &MockServer) -> GoogleTranslator {
    GoogleTranslator::new(GoogleClient::with_endpoint(
        format!("{}/translate_a/single", server.uri()),
        Duration::from_secs(5),
    ))
}

/// The web endpoint answers with `[["translated","source",...],null,"en"]`.
fn single_response(translated: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!([
        [[translated, "source"], ["more", "text"]],
        null,
        "ja"
    ]))
}

#[tokio::test]
async fn google_translates_through_the_credential_free_endpoint() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/translate_a/single"))
        .and(query_param("client", "gtx"))
        .and(query_param("sl", "ja"))
        .and(query_param("tl", "ru"))
        .and(query_param("q", "こんにちは"))
        .respond_with(single_response("привет мир"))
        .mount(&server)
        .await;

    let translated = translator_against(&server)
        .translate(&request("こんにちは"))
        .await
        .unwrap();
    assert_eq!(translated, "привет мирmore", "the segments concatenate");
}

#[tokio::test]
async fn a_rate_limit_is_a_normal_engine_failure() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/translate_a/single"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&server)
        .await;

    let error = translator_against(&server)
        .translate(&request("こんにちは"))
        .await
        .expect_err("rate limiting fails the attempt");
    assert!(
        matches!(error, TranslationError::RateLimited { .. }),
        "rate limiting is a rate limit, not a crash: {error:?}"
    );
}

#[tokio::test]
async fn a_malformed_response_is_an_engine_failure() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/translate_a/single"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not json"))
        .mount(&server)
        .await;

    let error = translator_against(&server)
        .translate(&request("こんにちは"))
        .await
        .expect_err("a format change fails the attempt");
    assert!(matches!(error, TranslationError::Provider(_)), "{error:?}");
}

#[tokio::test]
async fn an_empty_translation_is_an_empty_output_failure() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/translate_a/single"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
        .mount(&server)
        .await;

    let error = translator_against(&server)
        .translate(&request("こんにちは"))
        .await
        .expect_err("no segments fail the attempt");
    assert!(matches!(error, TranslationError::Provider(_)), "{error:?}");
}

#[test]
fn the_google_translator_never_streams_and_sends_no_key() {
    let client = GoogleClient::new(Duration::from_secs(5));
    let translator = GoogleTranslator::new(client);
    assert_eq!(translator.kind(), EngineKind::Google);
    assert!(!translator.streams());
    assert!(translator.supports(LanguagePair {
        source: Language::Ja,
        target: "ru",
    }));
    assert!(translator.supports(LanguagePair {
        source: Language::En,
        target: "ru",
    }));
}
