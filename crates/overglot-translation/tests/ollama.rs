use std::time::Duration;

use overglot_core::{
    EngineKind, LanguagePair, TranslationContext, TranslationError, TranslationRequest, Translator,
};
use overglot_translation::ollama::{OllamaClient, OllamaClientConfig, OllamaTranslator};
use overglot_translation::prompt::PromptBuilder;
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn request(text: &str) -> TranslationRequest {
    TranslationRequest::new(text, TranslationContext::new(vec![], "", "ru").unwrap(), 1).unwrap()
}

fn request_translator(server: &MockServer, stream: bool) -> OllamaTranslator {
    let client = OllamaClient::new(OllamaClientConfig {
        host: server.uri(),
        model: "test-model".into(),
        timeout: Duration::from_secs(5),
        stream,
    })
    .unwrap();
    OllamaTranslator::new(
        client,
        PromptBuilder::new(3, 20, overglot_core::TranslationStyle::Neutral),
    )
}

#[tokio::test]
async fn ollama_translates_through_the_native_chat_api() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_partial_json(serde_json::json!({
            "model": "test-model",
            "stream": false,
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "message": { "role": "assistant", "content": "  переведено  " }
        })))
        .mount(&server)
        .await;

    let translator = request_translator(&server, false);
    let translated = translator.translate(&request("こんにちは")).await.unwrap();
    assert_eq!(translated, "переведено");

    let bodies = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bodies[0].body).unwrap();
    assert_eq!(body["options"]["temperature"], 0.0);
    // The instruction pipeline applies: system prompt and the delimited
    // subtitle travel in the messages like an openai request.
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages[0]["role"], "system");
    assert!(
        messages[1]["content"]
            .as_str()
            .unwrap()
            .contains("<subtitle>こんにちは</subtitle>")
    );
}

#[tokio::test]
async fn ollama_streams_ndjson_deltas() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            "{\"message\":{\"content\":\"При\"},\"done\":false}\n\
                     {\"message\":{\"content\":\"вет\"},\"done\":false}\n\
                     {\"message\":{\"content\":\"  \"},\"done\":true}\n",
        ))
        .mount(&server)
        .await;

    let translator = request_translator(&server, true);
    let deltas = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = {
        let deltas = Arc::clone(&deltas);
        move |delta: &str| deltas.lock().unwrap().push(delta.to_owned())
    };
    let translated = translator
        .translate_stream(&request("こんにちは"), &sink)
        .await
        .unwrap();
    assert_eq!(translated, "Привет");
    assert_eq!(*deltas.lock().unwrap(), vec!["При", "вет", "  "]);
}

use std::sync::Arc;

#[tokio::test]
async fn a_stream_that_ends_without_done_is_a_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string("{\"message\":{\"content\":\"Привет\"},\"done\":false}\n"),
        )
        .mount(&server)
        .await;

    let translator = request_translator(&server, true);
    let error = translator
        .translate_stream(&request("こんにちは"), &|_: &str| {})
        .await
        .expect_err("EOF without done must fail");
    assert!(matches!(error, TranslationError::Provider(_)), "{error:?}");
}

#[tokio::test]
async fn a_final_done_chunk_without_a_newline_completes() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string("{\"message\":{\"content\":\"Привет\"},\"done\":true}"),
        )
        .mount(&server)
        .await;

    let translator = request_translator(&server, true);
    let translated = translator
        .translate_stream(&request("こんにちは"), &|_: &str| {})
        .await
        .expect("a final done chunk is a complete stream");
    assert_eq!(translated, "Привет");
}

#[tokio::test]
async fn ollama_lists_models_from_the_tags_endpoint() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "models": [ { "name": "qwen2.5:3b" }, { "name": "llama3.2" } ]
        })))
        .mount(&server)
        .await;

    let client = OllamaClient::new(OllamaClientConfig {
        host: server.uri(),
        model: "test-model".into(),
        timeout: Duration::from_secs(5),
        stream: false,
    })
    .unwrap();
    assert_eq!(
        client.list_models().await.unwrap(),
        vec!["qwen2.5:3b", "llama3.2"]
    );
}

#[tokio::test]
async fn an_unreachable_ollama_server_is_a_normal_engine_failure() {
    // A port with no listener: connect errors immediately.
    let client = OllamaClient::new(OllamaClientConfig {
        host: "http://127.0.0.1:1".into(),
        model: "test-model".into(),
        timeout: Duration::from_secs(5),
        stream: false,
    })
    .unwrap();
    let translator = OllamaTranslator::new(
        client,
        PromptBuilder::new(3, 20, overglot_core::TranslationStyle::Neutral),
    );
    let error = translator
        .translate(&request("こんにちは"))
        .await
        .expect_err("an unreachable server fails");
    assert!(matches!(error, TranslationError::Provider(_)), "{error:?}");
}

#[tokio::test]
async fn a_stream_that_ends_without_content_is_a_failure() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_string("{\"done\":true}\n"))
        .mount(&server)
        .await;

    let translator = request_translator(&server, true);
    let sink = |_: &str| {};
    let error = translator
        .translate_stream(&request("こんにちは"), &sink)
        .await
        .expect_err("an empty stream fails");
    assert_eq!(error, TranslationError::EmptyOutput);
}

#[test]
fn the_ollama_client_rejects_an_empty_model_and_a_bad_host() {
    assert!(
        OllamaClient::new(OllamaClientConfig {
            model: "".into(),
            ..Default::default()
        })
        .is_err()
    );
    assert!(
        OllamaClient::new(OllamaClientConfig {
            model: "m".into(),
            host: "127.0.0.1:11434".into(),
            ..Default::default()
        })
        .is_err()
    );
}

#[tokio::test]
async fn the_ollama_translator_describes_itself_as_instruction_capable() {
    let server = MockServer::start().await;
    let translator = request_translator(&server, true);
    assert_eq!(translator.kind(), EngineKind::Ollama);
    assert!(translator.streams());
    assert!(translator.supports(LanguagePair {
        source: overglot_core::Language::Ja,
        target: "ru",
    }));
}
