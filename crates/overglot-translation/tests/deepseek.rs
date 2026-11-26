use std::time::Duration;

use overglot_core::{SecretString, TranslationError};
use overglot_translation::client::{ChatMessage, DeepSeekClient, DeepSeekClientConfig};
use overglot_translation::credentials::resolve_api_key_from;
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header, method, path},
};

fn client(server: &MockServer, timeout: Duration, max_retries: u32) -> DeepSeekClient {
    DeepSeekClient::new(
        DeepSeekClientConfig {
            base_url: server.uri(),
            model: "deepseek-flash".to_owned(),
            timeout,
            max_retries,
            retry_backoff: Duration::from_millis(1),
        },
        SecretString::new("sk-test"),
    )
    .unwrap()
}

fn messages() -> Vec<ChatMessage> {
    vec![
        ChatMessage::system("Translate to Russian. Output only the translation."),
        ChatMessage::user("Hello"),
    ]
}

#[tokio::test]
async fn successful_chat_sends_non_thinking_request_and_returns_usage() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .and(header("authorization", "Bearer sk-test"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "chat-1",
            "choices": [{
                "index": 0,
                "message": { "role": "assistant", "content": "Привет" },
                "finish_reason": "stop"
            }],
            "usage": {
                "prompt_tokens": 10,
                "completion_tokens": 2,
                "total_tokens": 12
            }
        })))
        .mount(&server)
        .await;

    let completion = client(&server, Duration::from_secs(2), 1)
        .chat(messages())
        .await
        .unwrap();
    assert_eq!(completion.text, "Привет");
    assert_eq!(completion.usage.unwrap().total_tokens, 12);

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let body = String::from_utf8(requests[0].body.clone()).unwrap();
    assert!(body.contains("\"model\":\"deepseek-flash\""), "{body}");
    assert!(
        body.contains("\"thinking\":{\"type\":\"disabled\"}"),
        "thinking must be disabled: {body}"
    );
    assert!(body.contains("\"stream\":false"), "{body}");
    assert!(body.contains("Translate to Russian"), "{body}");

    // The provider request is text-only: no image, attachment, or file field
    // may appear anywhere in the body.
    let value: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(value.get("image").is_none());
    assert!(value.get("image_url").is_none());
    assert!(value.get("attachments").is_none());
    let messages = value["messages"].as_array().expect("messages");
    for message in messages {
        assert!(message.get("content").is_some());
        assert!(message.get("image").is_none());
        assert!(message.get("image_url").is_none());
    }
}

#[tokio::test]
async fn timeout_is_reported_without_retry() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_secs(2))
                .set_body_json(json!({ "choices": [] })),
        )
        .mount(&server)
        .await;

    let error = client(&server, Duration::from_millis(100), 1)
        .chat(messages())
        .await
        .unwrap_err();
    assert_eq!(error, TranslationError::Timeout);
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn rate_limit_retries_once_then_reports_the_limit() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "1"))
        .mount(&server)
        .await;

    let error = client(&server, Duration::from_secs(2), 1)
        .chat(messages())
        .await
        .unwrap_err();
    assert_eq!(
        error,
        TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(1))
        }
    );
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn server_error_retries_once_then_reports_provider_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(500).set_body_string("upstream down"))
        .mount(&server)
        .await;

    let error = client(&server, Duration::from_secs(2), 1)
        .chat(messages())
        .await
        .unwrap_err();
    assert!(matches!(error, TranslationError::Provider(_)), "{error:?}");
    assert_eq!(server.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn malformed_json_is_reported_as_a_provider_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_string("{not json"))
        .mount(&server)
        .await;

    let error = client(&server, Duration::from_secs(2), 1)
        .chat(messages())
        .await
        .unwrap_err();
    assert!(matches!(error, TranslationError::Provider(_)), "{error:?}");
}

#[tokio::test]
async fn empty_translation_is_a_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "content": "   " } }]
        })))
        .mount(&server)
        .await;

    let error = client(&server, Duration::from_secs(2), 1)
        .chat(messages())
        .await
        .unwrap_err();
    assert_eq!(error, TranslationError::EmptyOutput);
}

#[tokio::test]
async fn warmup_hits_the_models_endpoint_with_the_key() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/models"))
        .and(header("authorization", "Bearer sk-test"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    client(&server, Duration::from_secs(2), 1)
        .warmup()
        .await
        .unwrap();
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[test]
fn credentials_resolve_environment_first() {
    let config = SecretString::new("sk-config");
    assert_eq!(
        resolve_api_key_from(Some("sk-env"), Some(&config))
            .unwrap()
            .expose(),
        "sk-env"
    );
    assert_eq!(
        resolve_api_key_from(None, Some(&config)).unwrap().expose(),
        "sk-config"
    );
    assert_eq!(
        resolve_api_key_from(Some("   "), Some(&config))
            .unwrap()
            .expose(),
        "sk-config"
    );
    assert_eq!(
        resolve_api_key_from(None, None),
        Err(TranslationError::MissingCredential)
    );
}

#[test]
fn missing_and_blank_credentials_are_reported_without_echoing_values() {
    let error =
        DeepSeekClient::new(DeepSeekClientConfig::default(), SecretString::new("")).unwrap_err();
    assert_eq!(error, TranslationError::MissingCredential);

    let secret = SecretString::new("sk-never-print-me");
    assert_eq!(format!("{secret:?}"), "[REDACTED]");
    assert_eq!(format!("{secret}"), "[REDACTED]");
}
