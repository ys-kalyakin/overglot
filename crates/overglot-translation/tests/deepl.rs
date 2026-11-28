use std::time::Duration;

use overglot_core::{
    EngineKind, Language, LanguagePair, SecretString, TranslationContext, TranslationError,
    TranslationRequest, Translator,
};
use overglot_translation::deepl::{DeeplClient, DeeplTranslator};
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn request(text: &str) -> TranslationRequest {
    TranslationRequest::new(text, TranslationContext::new(vec![], "", "ru").unwrap(), 1).unwrap()
}

fn translator_with_key(key: Option<&str>) -> DeeplTranslator {
    DeeplTranslator::new(DeeplClient::new(
        key.map(SecretString::new),
        Duration::from_secs(5),
    ))
}

fn translator_against(server: &MockServer) -> DeeplTranslator {
    DeeplTranslator::new(DeeplClient::with_host(
        Some(SecretString::new("test-key")),
        server.uri(),
        Duration::from_secs(5),
    ))
}

#[tokio::test]
async fn deepl_authenticates_and_translates() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/translate"))
        .and(header("Authorization", "DeepL-Auth-Key test-key"))
        .and(body_partial_json(serde_json::json!({
            "text": ["こんにちは"],
            "source_lang": "JA",
            "target_lang": "RU",
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "translations": [ { "detected_source_language": "JA", "text": "привет" } ]
        })))
        .mount(&server)
        .await;

    let translated = translator_against(&server)
        .translate(&request("こんにちは"))
        .await
        .unwrap();
    assert_eq!(translated, "привет");
}

#[tokio::test]
async fn deepl_maps_the_language_pair_into_the_request() {
    let server = MockServer::start().await;
    let translator = translator_against(&server);
    Mock::given(method("POST"))
        .and(path("/v2/translate"))
        .and(body_partial_json(serde_json::json!({
            "source_lang": "EN",
            "target_lang": "RU",
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "translations": [ { "text": "привет" } ]
        })))
        .mount(&server)
        .await;

    let request = TranslationRequest::new(
        "hello",
        TranslationContext::new(vec![], "", "ru").unwrap(),
        1,
    )
    .unwrap();
    translator.translate(&request).await.unwrap();
}

#[test]
fn the_key_suffix_selects_the_free_host() {
    let free = DeeplClient::new(
        Some(SecretString::new("a1b2c3d4-e5f6:fx")),
        Duration::from_secs(5),
    );
    assert_eq!(free.host(), "https://api-free.deepl.com");
    let pro = DeeplClient::new(
        Some(SecretString::new("a1b2c3d4-e5f6")),
        Duration::from_secs(5),
    );
    assert_eq!(pro.host(), "https://api.deepl.com");
}

#[tokio::test]
async fn a_missing_key_is_a_disabled_state() {
    let translator = translator_with_key(None);
    assert!(!translator.client().has_credential());
    let error = translator
        .translate(&request("こんにちは"))
        .await
        .expect_err("no key means disabled");
    assert_eq!(error, TranslationError::MissingCredential);
}

#[tokio::test]
async fn deepl_reports_provider_failures() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v2/translate"))
        .respond_with(ResponseTemplate::new(403).set_body_string("wrong key"))
        .mount(&server)
        .await;

    let translator = translator_against(&server);
    let error = translator
        .translate(&request("こんにちは"))
        .await
        .expect_err("a rejected key fails");
    assert!(matches!(error, TranslationError::Provider(_)), "{error:?}");
}

#[test]
fn the_deepl_translator_supports_the_recognized_pairs() {
    let translator = translator_with_key(Some("test-key"));
    assert_eq!(translator.kind(), EngineKind::Deepl);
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
