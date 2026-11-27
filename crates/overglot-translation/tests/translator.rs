use std::time::Duration;

use overglot_core::{
    ContextLine, SecretString, TranslationContext, TranslationRequest, TranslationStyle, Translator,
};
use overglot_translation::client::{OpenAiClient, OpenAiClientConfig};
use overglot_translation::prompt::PromptBuilder;
use overglot_translation::translator::OpenAiTranslator;
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

#[tokio::test]
async fn translator_streams_ordered_deltas_when_enabled() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(concat!(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"При\"}}]}\n\n",
                    "data: {\"choices\":[{\"delta\":{\"content\":\"вет\"}}]}\n\n",
                    "data: [DONE]\n\n",
                )),
        )
        .mount(&server)
        .await;

    let client = OpenAiClient::new(
        OpenAiClientConfig {
            base_url: server.uri(),
            model: "deepseek-flash".into(),
            timeout: Duration::from_secs(2),
            max_retries: 0,
            stream: true,
            ..OpenAiClientConfig::default()
        },
        Some(SecretString::new("sk-test")),
    )
    .unwrap();
    let translator =
        OpenAiTranslator::new(client, PromptBuilder::new(3, 20, TranslationStyle::Neutral));
    let request = TranslationRequest::new(
        "こんにちは",
        TranslationContext::new(Vec::new(), "", "ru").unwrap(),
        1,
    )
    .unwrap();
    let deltas = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = {
        let deltas = deltas.clone();
        move |delta: &str| deltas.lock().unwrap().push(delta.to_owned())
    };
    let translation = translator.translate_stream(&request, &sink).await.unwrap();
    assert_eq!(translation, "Привет");
    assert_eq!(*deltas.lock().unwrap(), vec!["При", "вет"]);
}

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

    let client = OpenAiClient::new(
        OpenAiClientConfig {
            base_url: server.uri(),
            model: "deepseek-flash".into(),
            timeout: Duration::from_secs(2),
            max_retries: 0,
            retry_backoff: Duration::from_millis(1),
            ..OpenAiClientConfig::default()
        },
        Some(SecretString::new("sk-test")),
    )
    .unwrap();
    let translator =
        OpenAiTranslator::new(client, PromptBuilder::new(3, 20, TranslationStyle::Neutral));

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
    assert_eq!(translator.name(), "openai");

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
