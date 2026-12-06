use std::{sync::Arc, time::Duration};

use overglot_app::{
    pipeline::state::{Pipeline, PipelineAction, PipelineConfig, PipelineEvent, TranslationTag},
    translation_service::{TranslationEvent, TranslationService},
};
use overglot_core::{
    AdvanceMode, Frame, Language, OcrOutcome, PanelContent, PlaceholderMode, TranslationRequest,
    TranslationStyle,
};
use overglot_translation::{
    cache::{PersistentCacheConfig, TranslationCache},
    client::{OpenAiClient, OpenAiClientConfig, OpenAiPreset},
    prompt::PromptBuilder,
    translator::OpenAiTranslator,
};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

fn config() -> PipelineConfig {
    PipelineConfig {
        overlay_mode: Default::default(),
        in_place_grouping: Default::default(),
        settle_ms: 0,
        growth_settle_ms: 0,
        similarity: 0.85,
        linger_ms: 2500,
        previous_alpha: 0.5,
        min_text_chars: 0,
        ocr_enhance_contrast: false,
        filter_patterns: Vec::new(),
        context_lines: 3,
        min_context_chars: 20,
        target_language: "ru".into(),
        game_notes: String::new(),
        translation_style: TranslationStyle::Neutral,
        engines: vec![overglot_app::pipeline::state::EngineSlot {
            kind: overglot_core::EngineKind::OpenAi,
            identity: "openai:test".into(),
            model: "test-model".into(),
        }],
        bergamot_packages: Vec::new(),
        advance_mode: AdvanceMode::Auto,
        min_visible_ms: 1000,
        max_pending_lines: 12,
        history_slots: 2,
        slot_lines: 2,
        placeholder: PlaceholderMode::Source,
        max_in_flight: 2,
        idle: Default::default(),
    }
}

fn frame(seed: u8) -> Frame {
    let mut bytes = vec![seed; 20 * 20 * 4];
    for (index, byte) in bytes.iter_mut().enumerate() {
        if index % 4 == 3 {
            *byte = 255;
        }
    }
    Frame::new(1, seed as u64, 20, 20, bytes).unwrap()
}

fn start_line(
    pipeline: &mut Pipeline,
    text: &str,
    now_ms: u64,
) -> (TranslationRequest, TranslationTag) {
    let actions = pipeline.handle(PipelineEvent::Frame {
        now_ms,
        frame: frame(0),
    });
    let generation = actions
        .iter()
        .find_map(|action| match action {
            PipelineAction::RunOcr { generation, .. } => Some(*generation),
            _ => None,
        })
        .expect("OCR dispatch");
    pipeline.handle(PipelineEvent::OcrResult {
        now_ms,
        generation,
        outcome: Ok(OcrOutcome::from_text(text, 0.9, Language::Ja).unwrap()),
        duration_ms: 10,
    });
    let actions = pipeline.handle(PipelineEvent::Tick { now_ms: now_ms + 1 });
    actions
        .into_iter()
        .find_map(|action| match action {
            PipelineAction::Translate { request, tag, .. } => Some((*request, tag)),
            _ => None,
        })
        .expect("translation dispatch")
}

fn panel_text(panel: &PanelContent) -> String {
    panel
        .current()
        .map(|entry| entry.text().to_owned())
        .unwrap_or_default()
}

fn open_translator(server: &MockServer) -> Arc<OpenAiTranslator> {
    let client = OpenAiClient::new(
        OpenAiClientConfig {
            base_url: server.uri(),
            model: "test-model".into(),
            timeout: Duration::from_secs(2),
            max_retries: 0,
            stream: true,
            preset: OpenAiPreset::Generic,
            ..OpenAiClientConfig::default()
        },
        None,
    )
    .unwrap();
    Arc::new(OpenAiTranslator::new(
        client,
        PromptBuilder::new(3, 20, TranslationStyle::Neutral),
    ))
}

#[test]
fn streaming_and_cache_work_end_to_end() {
    let server_runtime = tokio::runtime::Runtime::new().unwrap();
    let server = server_runtime.block_on(MockServer::start());
    server_runtime.block_on(async {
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
    });

    let dir = tempfile::tempdir().unwrap();
    let cache_path = dir.path().join("translations.jsonl");
    let mut pipeline = Pipeline::with_cache(
        config(),
        TranslationCache::open(&cache_path, PersistentCacheConfig::default()),
    );
    pipeline.start();
    let (request, tag) = start_line(&mut pipeline, "こんにちは世界です", 0);

    let mut service = TranslationService::new(
        vec![open_translator(&server)],
        None,
        Duration::from_secs(10),
        1,
    )
    .unwrap();
    service.start(request, tag);

    let mut provisional = None;
    let mut final_text = None;
    let mut now = 10;
    for _ in 0..400 {
        service.poll();
        while let Some(event) = service.try_event() {
            match event {
                TranslationEvent::Delta {
                    tag,
                    text,
                    elapsed_ms,
                } => {
                    let actions = pipeline.handle(PipelineEvent::TranslationDelta {
                        now_ms: now,
                        tag,
                        text,
                        elapsed_ms,
                    });
                    for action in actions {
                        if let PipelineAction::ShowPanel(panel) = action {
                            provisional = Some(panel_text(&panel));
                        }
                    }
                }
                TranslationEvent::Finished {
                    tag,
                    result,
                    duration_ms,
                    ..
                } => {
                    let actions = pipeline.handle(PipelineEvent::TranslationResult {
                        now_ms: now,
                        tag,
                        result,
                        duration_ms,
                        engine: Some(overglot_core::EngineKind::OpenAi),
                        fallbacks: 0,
                        failures: Vec::new(),
                    });
                    for action in actions {
                        if let PipelineAction::ShowPanel(panel) = action {
                            final_text = Some(panel_text(&panel));
                        }
                    }
                    break;
                }
            }
            now += 10;
        }
        if final_text.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert_eq!(provisional.as_deref(), Some("При"));
    assert_eq!(final_text.as_deref(), Some("Привет"));
    assert_eq!(pipeline.diagnostics().lines_translated, 1);
    drop(service);
    drop(pipeline);

    let key = overglot_translation::cache::cache_key(
        &overglot_core::TranslationRequest::new(
            "こんにちは世界です",
            overglot_core::TranslationContext::new(Vec::new(), "", "ru").unwrap(),
            1,
        )
        .unwrap(),
        Language::Ja,
        overglot_core::EngineKind::OpenAi,
        "openai:test",
        "test-model",
        &PromptBuilder::new(3, 20, TranslationStyle::Neutral),
    );
    let mut cache = TranslationCache::open(&cache_path, PersistentCacheConfig::default());
    assert_eq!(cache.lookup(&key), Some("Привет"));
}

#[test]
fn a_cancelled_stream_produces_no_result() {
    let server_runtime = tokio::runtime::Runtime::new().unwrap();
    let server = server_runtime.block_on(MockServer::start());
    server_runtime.block_on(async {
        Mock::given(method("POST"))
            .and(path("/chat/completions"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_delay(Duration::from_secs(1))
                    .set_body_string("data: {\"choices\":[{\"delta\":{\"content\":\"При\"}}]}\n\n"),
            )
            .mount(&server)
            .await;
    });

    let mut pipeline = Pipeline::new(config());
    pipeline.start();
    let (request, tag) = start_line(&mut pipeline, "別の字幕です", 0);
    let mut service = TranslationService::new(
        vec![open_translator(&server)],
        None,
        Duration::from_secs(10),
        1,
    )
    .unwrap();
    service.start(request, tag);
    service.cancel(tag);

    std::thread::sleep(Duration::from_millis(150));
    service.poll();
    assert!(
        service.try_event().is_none(),
        "cancelled stream leaked an event"
    );
}
