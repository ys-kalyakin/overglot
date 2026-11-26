use std::time::Duration;

use overglot_core::{
    ContextLine, SecretString, TranslationContext, TranslationRequest, Translator,
};
use overglot_translation::client::{DeepSeekClient, DeepSeekClientConfig};
use overglot_translation::prompt::PromptBuilder;
use overglot_translation::translator::DeepSeekTranslator;
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

#[tokio::test]
async fn translator_sends_context_and_returns_the_text() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "content": "Привет" } }],
            "usage": { "prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2 }
        })))
        .mount(&server)
        .await;

    let client = DeepSeekClient::new(
        DeepSeekClientConfig {
            base_url: server.uri(),
            model: "deepseek-flash".into(),
            timeout: Duration::from_secs(2),
            max_retries: 0,
            retry_backoff: Duration::from_millis(1),
        },
        SecretString::new("sk-test"),
    )
    .unwrap();
    let translator = DeepSeekTranslator::new(client, PromptBuilder::new(3, 20));

    let context = TranslationContext::new(
        vec![
            ContextLine::new(
                "これは十分に長い前の行で、コンテキストに含まれるはずです",
                "This is a long previous line that should be included",
            )
            .unwrap(),
        ],
        "Glossary: 魔晄 = mako",
        "ru",
    )
    .unwrap();
    let request = TranslationRequest::new("こんにちは", context, 7).unwrap();
    let translation = translator.translate(&request).await.unwrap();
    assert_eq!(translation, "Привет");
    assert_eq!(translator.name(), "deepseek");

    let requests = server.received_requests().await.unwrap();
    let body = String::from_utf8(requests[0].body.clone()).unwrap();
    assert!(body.contains("<subtitle>こんにちは</subtitle>"), "{body}");
    assert!(
        body.contains("This is a long previous line that should be included"),
        "{body}"
    );
    assert!(body.contains("Glossary: 魔晄 = mako"), "{body}");
    assert!(
        body.contains("\"thinking\":{\"type\":\"disabled\"}"),
        "{body}"
    );
    assert!(
        body.contains("JA: これは十分に長い前の行で、コンテキストに含まれるはずです"),
        "{body}"
    );
}
