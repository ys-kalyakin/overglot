use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    time::Duration,
};

use overglot_core::{SecretString, TranslationError};
use overglot_translation::client::{ChatMessage, OpenAiClient, OpenAiClientConfig, OpenAiPreset};
use overglot_translation::credentials::resolve_api_key_from;
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header, method, path},
};

fn client(
    server: &MockServer,
    timeout: Duration,
    max_retries: u32,
    preset: OpenAiPreset,
    stream: bool,
    key: Option<&str>,
) -> OpenAiClient {
    OpenAiClient::new(
        OpenAiClientConfig {
            base_url: server.uri(),
            model: "deepseek-flash".to_owned(),
            timeout,
            max_retries,
            retry_backoff: Duration::from_millis(1),
            stream,
            preset,
            extra_body: None,
        },
        key.map(SecretString::new),
    )
    .unwrap()
}

fn messages() -> Vec<ChatMessage> {
    vec![
        ChatMessage::system("Translate to Russian. Output only the translation."),
        ChatMessage::user("Hello"),
    ]
}

/// Serves one SSE response whose headers arrive immediately and whose body
/// arrives after `delay`, so the stream's first-content wait is observable.
fn delayed_stream_server(delay: Duration) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut request = [0u8; 4096];
        let _ = stream.read(&mut request);
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Привет\"}}]}\n\n",
            "data: [DONE]\n\n",
        );
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .unwrap();
        stream.flush().unwrap();
        std::thread::sleep(delay);
        stream.write_all(body.as_bytes()).unwrap();
    });
    (format!("http://{address}"), handle)
}

fn stream_client(base_url: String, timeout: Duration) -> OpenAiClient {
    OpenAiClient::new(
        OpenAiClientConfig {
            base_url,
            model: "deepseek-flash".to_owned(),
            timeout,
            max_retries: 0,
            retry_backoff: Duration::from_millis(1),
            stream: true,
            preset: OpenAiPreset::Generic,
            extra_body: None,
        },
        None,
    )
    .unwrap()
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

    let completion = client(
        &server,
        Duration::from_secs(2),
        1,
        OpenAiPreset::DeepSeek,
        false,
        Some("sk-test"),
    )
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
async fn generic_endpoint_omits_provider_specific_thinking() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "content": "Привет" } }]
        })))
        .mount(&server)
        .await;

    let mut config = OpenAiClientConfig {
        base_url: format!("{}/v1", server.uri()),
        model: "qwen".into(),
        timeout: Duration::from_secs(2),
        max_retries: 0,
        stream: false,
        preset: OpenAiPreset::Generic,
        ..OpenAiClientConfig::default()
    };
    config.retry_backoff = Duration::from_millis(1);
    let client = OpenAiClient::new(config, Some(SecretString::new("sk-test"))).unwrap();
    let completion = client.chat(messages()).await.unwrap();
    assert_eq!(completion.text, "Привет");

    let requests = server.received_requests().await.unwrap();
    let body = String::from_utf8(requests[0].body.clone()).unwrap();
    assert!(!body.contains("\"thinking\""), "{body}");
}

#[tokio::test]
async fn credential_free_endpoint_sends_no_authorization_header() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "content": "Привет" } }]
        })))
        .mount(&server)
        .await;

    let client = client(
        &server,
        Duration::from_secs(2),
        0,
        OpenAiPreset::Generic,
        false,
        None,
    );
    assert!(!client.has_credential());
    client.chat(messages()).await.unwrap();

    let requests = server.received_requests().await.unwrap();
    assert!(
        requests[0].headers.get("authorization").is_none(),
        "{:?}",
        requests[0].headers
    );
}

#[tokio::test]
async fn streaming_delivers_ordered_deltas_and_the_final_text() {
    let server = MockServer::start().await;
    let body = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"При\"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"вет\"}}]}\n\n",
        ": keep-alive\n\n",
        "data: [DONE]\n\n",
    );
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(body),
        )
        .mount(&server)
        .await;

    let deltas = Arc::new(Mutex::new(Vec::new()));
    let seen = deltas.clone();
    let client = client(
        &server,
        Duration::from_secs(2),
        0,
        OpenAiPreset::Generic,
        true,
        None,
    );
    let completion = client
        .chat_stream(messages(), &move |delta: &str| {
            seen.lock().unwrap().push(delta.to_owned());
        })
        .await
        .unwrap();

    assert_eq!(completion.text, "Привет");
    assert_eq!(*deltas.lock().unwrap(), vec!["При", "вет"]);
    let requests = server.received_requests().await.unwrap();
    let request = String::from_utf8(requests[0].body.clone()).unwrap();
    assert!(request.contains("\"stream\":true"), "{request}");
}

#[tokio::test]
async fn a_first_stream_chunk_after_two_seconds_is_not_timed_out() {
    let (base_url, server) = delayed_stream_server(Duration::from_millis(2200));
    let client = stream_client(base_url, Duration::from_secs(4));
    let completion = client.chat_stream(messages(), &|_: &str| {}).await.unwrap();
    assert_eq!(completion.text, "Привет");
    server.join().unwrap();
}

#[tokio::test]
async fn a_stream_stall_beyond_the_configured_timeout_fails() {
    let (base_url, server) = delayed_stream_server(Duration::from_millis(500));
    let client = stream_client(base_url, Duration::from_millis(300));
    assert_eq!(
        client
            .chat_stream(messages(), &|_: &str| {})
            .await
            .unwrap_err(),
        TranslationError::Timeout
    );
    server.join().unwrap();
}

#[tokio::test]
async fn streaming_error_event_is_a_provider_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string("data: {\"error\":{\"message\":\"upstream overloaded\"}}\n\n"),
        )
        .mount(&server)
        .await;

    let client = client(
        &server,
        Duration::from_secs(2),
        0,
        OpenAiPreset::Generic,
        true,
        None,
    );
    let error = client
        .chat_stream(messages(), &|_: &str| {})
        .await
        .unwrap_err();
    assert!(matches!(error, TranslationError::Provider(_)), "{error:?}");
}

#[tokio::test]
async fn empty_stream_is_a_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string("data: [DONE]\n\n"),
        )
        .mount(&server)
        .await;

    let client = client(
        &server,
        Duration::from_secs(2),
        0,
        OpenAiPreset::Generic,
        true,
        None,
    );
    assert_eq!(
        client
            .chat_stream(messages(), &|_: &str| {})
            .await
            .unwrap_err(),
        TranslationError::EmptyOutput
    );
}

#[tokio::test]
async fn a_stream_that_ends_without_completion_is_a_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string("data: {\"choices\":[{\"delta\":{\"content\":\"Привет\"}}]}\n\n"),
        )
        .mount(&server)
        .await;

    let client = client(
        &server,
        Duration::from_secs(2),
        0,
        OpenAiPreset::Generic,
        true,
        None,
    );
    let error = client
        .chat_stream(messages(), &|_: &str| {})
        .await
        .expect_err("EOF without [DONE] or finish_reason must fail");
    assert!(matches!(error, TranslationError::Provider(_)), "{error:?}");
}

#[tokio::test]
async fn finish_reason_completes_a_stream_without_done() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"Привет\"},\"finish_reason\":\"stop\"}]}\n\n",
                ),
        )
        .mount(&server)
        .await;

    let client = client(
        &server,
        Duration::from_secs(2),
        0,
        OpenAiPreset::Generic,
        true,
        None,
    );
    let completion = client
        .chat_stream(messages(), &|_: &str| {})
        .await
        .expect("finish_reason is an explicit completion signal");
    assert_eq!(completion.text, "Привет");
}

#[tokio::test]
async fn a_length_finish_reason_is_a_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(
                    "data: {\"choices\":[{\"delta\":{\"content\":\"Привет\"},\"finish_reason\":\"length\"}]}\n\n",
                ),
        )
        .mount(&server)
        .await;

    let client = client(
        &server,
        Duration::from_secs(2),
        0,
        OpenAiPreset::Generic,
        true,
        None,
    );
    let error = client
        .chat_stream(messages(), &|_: &str| {})
        .await
        .expect_err("a length finish_reason is a truncated translation");
    assert!(error.to_string().contains("length"), "{error}");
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

    let error = client(
        &server,
        Duration::from_millis(100),
        1,
        OpenAiPreset::DeepSeek,
        false,
        Some("sk-test"),
    )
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

    let error = client(
        &server,
        Duration::from_secs(2),
        1,
        OpenAiPreset::DeepSeek,
        false,
        Some("sk-test"),
    )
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

    let error = client(
        &server,
        Duration::from_secs(2),
        1,
        OpenAiPreset::DeepSeek,
        false,
        Some("sk-test"),
    )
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

    let error = client(
        &server,
        Duration::from_secs(2),
        1,
        OpenAiPreset::DeepSeek,
        false,
        Some("sk-test"),
    )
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

    let error = client(
        &server,
        Duration::from_secs(2),
        1,
        OpenAiPreset::DeepSeek,
        false,
        Some("sk-test"),
    )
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

    client(
        &server,
        Duration::from_secs(2),
        1,
        OpenAiPreset::DeepSeek,
        false,
        Some("sk-test"),
    )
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
fn blank_credentials_are_allowed_for_local_endpoints() {
    let client = OpenAiClient::new(
        OpenAiClientConfig {
            base_url: "http://127.0.0.1:8015/v1".into(),
            model: "local".into(),
            stream: false,
            ..OpenAiClientConfig::default()
        },
        Some(SecretString::new("")),
    )
    .unwrap();
    assert!(!client.has_credential());

    let secret = SecretString::new("sk-never-print-me");
    assert_eq!(format!("{secret:?}"), "[REDACTED]");
    assert_eq!(format!("{secret}"), "[REDACTED]");
}
