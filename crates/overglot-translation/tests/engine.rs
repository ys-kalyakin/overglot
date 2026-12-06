use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use overglot_core::{
    EngineKind, Language, LanguagePair, TranslationContext, TranslationError, TranslationRequest,
    TranslationStyle, Translator,
};
use overglot_translation::cache::{PersistentCacheConfig, TranslationCache, cache_key};
use overglot_translation::engine::{TranslationEngine, TranslationOutcome, translate_chain};
use overglot_translation::prompt::PromptBuilder;

struct DelayedTranslator {
    delay: Duration,
    calls: Arc<AtomicUsize>,
    response: &'static str,
    /// When set, the attempt fails with this error after the delay.
    error: Option<TranslationError>,
    kind: EngineKind,
}

impl DelayedTranslator {
    fn instant(response: &'static str) -> Self {
        Self {
            delay: Duration::from_millis(1),
            calls: Arc::new(AtomicUsize::new(0)),
            response,
            error: None,
            kind: EngineKind::OpenAi,
        }
    }

    fn with_kind(response: &'static str, kind: EngineKind) -> Self {
        Self {
            kind,
            ..Self::instant(response)
        }
    }

    fn failing(delay: Duration, error: TranslationError) -> Self {
        Self {
            delay,
            calls: Arc::new(AtomicUsize::new(0)),
            response: "никогда",
            error: Some(error),
            kind: EngineKind::OpenAi,
        }
    }
}

#[async_trait]
impl Translator for DelayedTranslator {
    fn name(&self) -> &str {
        "delayed"
    }

    fn kind(&self) -> EngineKind {
        self.kind
    }

    async fn translate(&self, _request: &TranslationRequest) -> Result<String, TranslationError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(self.delay).await;
        match &self.error {
            Some(error) => Err(error.clone()),
            None => Ok(self.response.to_owned()),
        }
    }
}

/// Fails every attempt with the configured error, counting calls.
struct FailingTranslator {
    calls: Arc<AtomicUsize>,
    error: TranslationError,
}

#[async_trait]
impl Translator for FailingTranslator {
    fn name(&self) -> &str {
        "failing"
    }

    fn kind(&self) -> EngineKind {
        EngineKind::Deepl
    }

    fn supports(&self, _pair: LanguagePair) -> bool {
        true
    }

    async fn translate(&self, _request: &TranslationRequest) -> Result<String, TranslationError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Err(self.error.clone())
    }
}

/// Refuses every pair, like an engine without an installed model.
struct UnsupportedPairTranslator;

#[async_trait]
impl Translator for UnsupportedPairTranslator {
    fn name(&self) -> &str {
        "unsupported"
    }

    fn kind(&self) -> EngineKind {
        EngineKind::Bergamot
    }

    fn supports(&self, _pair: LanguagePair) -> bool {
        false
    }

    async fn translate(&self, _request: &TranslationRequest) -> Result<String, TranslationError> {
        unreachable!("the chain skips an unsupported engine without calling it")
    }
}

fn request(text: &str) -> TranslationRequest {
    TranslationRequest::new(text, TranslationContext::new(vec![], "", "ru").unwrap(), 1).unwrap()
}

fn prompt() -> PromptBuilder {
    PromptBuilder::new(3, 20, TranslationStyle::Neutral)
}

fn openai_key(
    req: &TranslationRequest,
    language: Language,
) -> overglot_translation::cache::CacheKey {
    cache_key(
        req,
        language,
        EngineKind::OpenAi,
        "deepseek",
        "deepseek-flash",
        &prompt(),
    )
}

fn deepl_key(
    req: &TranslationRequest,
    language: Language,
) -> overglot_translation::cache::CacheKey {
    overglot_translation::cache::plain_cache_key(req, language, EngineKind::Deepl, "deepl")
}

#[tokio::test]
async fn a_wrong_script_response_falls_through_to_the_next_engine() {
    let mut engine = TranslationEngine::new(
        vec![
            Arc::new(DelayedTranslator::with_kind(
                "Heed the vermin, then?",
                EngineKind::OpenAi,
            )),
            Arc::new(DelayedTranslator::with_kind(
                "Прислушайся к крысам.",
                EngineKind::Deepl,
            )),
        ],
        8,
    );
    let req = request("Take care of those rats yet?");
    let keys = [
        openai_key(&req, Language::En),
        deepl_key(&req, Language::En),
    ];

    assert_eq!(
        engine.translate(&req, &keys).await.unwrap(),
        TranslationOutcome::Translated {
            text: "Прислушайся к крысам.".into(),
            engine: EngineKind::Deepl,
        }
    );
}

#[tokio::test]
async fn a_cache_hit_does_not_call_the_translator_again() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut translator = DelayedTranslator::instant("Привет");
    translator.calls = Arc::clone(&calls);
    let mut engine = TranslationEngine::new(vec![Arc::new(translator)], 8);
    let req = request("こんにちは");
    let key = openai_key(&req, Language::Ja);

    assert_eq!(
        engine
            .translate(&req, std::slice::from_ref(&key))
            .await
            .unwrap(),
        TranslationOutcome::Translated {
            text: "Привет".into(),
            engine: EngineKind::OpenAi,
        }
    );
    assert_eq!(
        engine.translate(&req, &[key]).await.unwrap(),
        TranslationOutcome::Cached {
            text: "Привет".into(),
            engine: EngineKind::OpenAi,
        }
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_persistent_cache_hit_does_not_call_the_translator() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("translations.redb");
    let config = PersistentCacheConfig {
        hot_capacity: 1,
        max_entries: 100,
    };
    let req = request("こんにちは");
    let key = openai_key(&req, Language::Ja);

    {
        let mut seed = TranslationCache::open(&path, config);
        seed.store_at(key.clone(), "Привет".into(), 1);
        seed.flush();
    }

    let cache = TranslationCache::open(&path, config);
    let mut engine =
        TranslationEngine::with_cache(vec![Arc::new(DelayedTranslator::instant("другой"))], cache);

    assert_eq!(
        engine.translate(&req, &[key]).await.unwrap(),
        TranslationOutcome::Cached {
            text: "Привет".into(),
            engine: EngineKind::OpenAi,
        }
    );
}

#[tokio::test]
async fn dropping_a_translation_future_prevents_stale_caching() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut translator = DelayedTranslator::instant("старый");
    translator.delay = Duration::from_millis(50);
    translator.calls = Arc::clone(&calls);
    let mut engine = TranslationEngine::new(vec![Arc::new(translator)], 8);

    let first = request("первая строка");
    let first_key = openai_key(&first, Language::En);
    let first_keys = [first_key.clone()];
    let mut first_future = Box::pin(engine.translate(&first, &first_keys));
    tokio::select! {
        result = &mut first_future => panic!("first translation finished too early: {result:?}"),
        _ = tokio::time::sleep(Duration::from_millis(5)) => {}
    }
    drop(first_future);
    engine.invalidate();

    let second = request("вторая строка");
    let second_key = openai_key(&second, Language::En);
    let outcome = engine
        .translate(&second, std::slice::from_ref(&second_key))
        .await
        .unwrap();
    assert_eq!(
        outcome,
        TranslationOutcome::Translated {
            text: "старый".into(),
            engine: EngineKind::OpenAi,
        }
    );
    assert!(engine.cache().peek(&first_key).is_none());
    assert!(engine.cache().peek(&second_key).is_some());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn engine_cleans_provider_output_before_caching() {
    let translator = DelayedTranslator::instant("```\nTranslation: \"Привет\"\n```");
    let mut engine = TranslationEngine::new(vec![Arc::new(translator)], 8);
    let req = request("こんにちは");
    let key = openai_key(&req, Language::Ja);
    assert_eq!(
        engine
            .translate(&req, std::slice::from_ref(&key))
            .await
            .unwrap(),
        TranslationOutcome::Translated {
            text: "Привет".into(),
            engine: EngineKind::OpenAi,
        }
    );
    assert_eq!(engine.cache().peek(&key), Some("Привет"));
}

/// 2.1: the chain falls through on every error kind and never calls an
/// unsupported engine.
#[tokio::test]
async fn the_chain_falls_through_on_timeout_network_provider_and_pair_errors() {
    for error in [
        TranslationError::Timeout,
        TranslationError::Provider("connection refused".into()),
        TranslationError::RateLimited { retry_after: None },
    ] {
        let calls = Arc::new(AtomicUsize::new(0));
        let failing = FailingTranslator {
            calls: Arc::clone(&calls),
            error: error.clone(),
        };
        let fallback = Arc::new(DelayedTranslator::instant("от запасного"));
        let result = translate_chain(
            &[Arc::new(failing), fallback],
            &request("こんにちは"),
            None,
            None,
        )
        .await
        .unwrap_or_else(|_| panic!("the fallback must serve: {error:?}"));
        assert_eq!(result.text, "от запасного");
        assert_eq!(result.engine, EngineKind::OpenAi, "the fallback's kind");
        assert_eq!(result.fallbacks, 1);
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "exactly one failing attempt"
        );
    }

    // An unsupported engine is skipped without being called; the next engine
    // serves the line.
    let unsupported = Arc::new(UnsupportedPairTranslator);
    let fallback = Arc::new(DelayedTranslator::instant("после неподдерживаемого"));
    let result = translate_chain(&[unsupported, fallback], &request("hello"), None, None)
        .await
        .unwrap();
    assert_eq!(result.text, "после неподдерживаемого");
    assert_eq!(result.failures.len(), 1);
    assert_eq!(result.failures[0].engine, EngineKind::Bergamot);
    assert!(
        result.failures[0].reason.contains("pair"),
        "{:?}",
        result.failures
    );
}

#[tokio::test]
async fn an_exhausted_chain_surfaces_the_last_error() {
    let failing = FailingTranslator {
        calls: Arc::new(AtomicUsize::new(0)),
        error: TranslationError::Provider("первый отказал".into()),
    };
    let failing2 = FailingTranslator {
        calls: Arc::new(AtomicUsize::new(0)),
        error: TranslationError::Provider("второй отказал".into()),
    };
    let result = translate_chain(
        &[Arc::new(failing), Arc::new(failing2)],
        &request("hello"),
        None,
        None,
    )
    .await
    .unwrap_err();
    assert!(result.to_string().contains("второй отказал"), "{result}");
}

/// 2.2: one overall per-line deadline is shared by every attempt.
#[tokio::test]
async fn a_slow_first_engine_and_a_working_fallback_finish_inside_the_deadline() {
    let slow = Arc::new(DelayedTranslator::failing(
        Duration::from_millis(30),
        TranslationError::Timeout,
    ));
    let fallback = Arc::new(DelayedTranslator::instant("успел"));
    let started = std::time::Instant::now();
    let result = translate_chain(
        &[slow, fallback],
        &request("hello"),
        Some(Duration::from_millis(500)),
        None,
    )
    .await
    .unwrap();
    assert_eq!(result.text, "успел");
    assert!(started.elapsed() < Duration::from_millis(500));
}

#[tokio::test]
async fn a_fully_stalled_chain_fails_within_the_deadline() {
    let stalled = Arc::new(DelayedTranslator {
        delay: Duration::from_secs(30),
        ..DelayedTranslator::instant("никогда")
    });
    let stalled2 = Arc::new(DelayedTranslator {
        delay: Duration::from_secs(30),
        ..DelayedTranslator::instant("тоже никогда")
    });
    let started = std::time::Instant::now();
    let error = translate_chain(
        &[stalled, stalled2],
        &request("hello"),
        Some(Duration::from_millis(80)),
        None,
    )
    .await
    .unwrap_err();
    assert_eq!(error, TranslationError::Timeout);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the deadline bounds the whole chain, not one attempt: {:?}",
        started.elapsed()
    );
}

/// 4.1: entries under different engine identities never collide, and the
/// similarity context never crosses identities.
#[test]
fn cache_keys_of_different_engines_never_collide() {
    let req = request("こんにちは");
    let openai = openai_key(&req, Language::Ja);
    let deepl = deepl_key(&req, Language::Ja);
    assert_ne!(openai, deepl);
    assert_ne!(openai.fingerprint(), deepl.fingerprint());
    assert_ne!(openai.context_fingerprint(), deepl.context_fingerprint());

    // The same engine with a different settings identity also separates.
    let mut other_openai = openai.clone();
    other_openai.provider = "openai:http://127.0.0.1:8015/v1".into();
    assert_ne!(openai, other_openai);
    assert_ne!(openai.fingerprint(), other_openai.fingerprint());
}

/// 4.2: pre-migration openai identities — including the historical `deepseek`
/// id and records written before the engine field existed — stay reachable.
#[test]
fn premigration_entries_stay_reachable() {
    let req = request("こんにちは");
    let key = openai_key(&req, Language::Ja);
    assert_eq!(key.provider, "deepseek");

    // A record serialized before the `engine` field existed deserializes with
    // the OpenAI default and compares equal to the freshly built key.
    let json = serde_json::json!({
        "normalized_text": key.normalized_text,
        "provider": "deepseek",
        "model": "deepseek-flash",
        "source_language": "ja",
        "target_language": "ru",
        "prompt_fingerprint": key.prompt_fingerprint,
        "prompt_options": key.prompt_options,
        "game_notes": "",
        "prompt_identity": key.prompt_identity,
    });
    let deserialized: overglot_translation::cache::CacheKey = serde_json::from_value(json).unwrap();
    assert_eq!(deserialized, key);
    assert_eq!(deserialized.engine, EngineKind::OpenAi);
}

#[tokio::test]
async fn engine_switching_back_and_forth_serves_each_engines_entries() {
    // Switching engines reloads the translation client and reopens the same
    // persistent store, exactly like the runtime does on a settings change.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("translations.redb");
    let req = request("こんにちは");
    let openai_key = openai_key(&req, Language::Ja);
    let deepl_key = deepl_key(&req, Language::Ja);

    fn openai_engine(path: &std::path::Path) -> TranslationEngine {
        TranslationEngine::with_cache(
            vec![Arc::new(DelayedTranslator::instant("от openai"))],
            TranslationCache::open(path, PersistentCacheConfig::default()),
        )
    }

    fn deepl_engine(path: &std::path::Path) -> TranslationEngine {
        TranslationEngine::with_cache(
            vec![Arc::new(DelayedTranslator::with_kind(
                "от deepl",
                EngineKind::Deepl,
            ))],
            TranslationCache::open(path, PersistentCacheConfig::default()),
        )
    }

    // The openai engine produces and serves its own entry.
    let mut engine = openai_engine(&path);
    assert_eq!(
        engine
            .translate(&req, std::slice::from_ref(&openai_key))
            .await
            .unwrap(),
        TranslationOutcome::Translated {
            text: "от openai".into(),
            engine: EngineKind::OpenAi,
        }
    );
    drop(engine);

    // Switching to deepl: its identity misses, produces its own entry, and
    // the openai entry survives the switch.
    let mut engine = deepl_engine(&path);
    assert_eq!(
        engine
            .translate(&req, std::slice::from_ref(&deepl_key))
            .await
            .unwrap(),
        TranslationOutcome::Translated {
            text: "от deepl".into(),
            engine: EngineKind::Deepl,
        }
    );
    assert!(
        engine.cache().persistent_len() >= 2,
        "both entries survive the switch in the store"
    );
    drop(engine);

    // And switching back serves the openai entry again without a request.
    let mut engine = openai_engine(&path);
    assert_eq!(
        engine
            .translate(&req, std::slice::from_ref(&openai_key))
            .await
            .unwrap(),
        TranslationOutcome::Cached {
            text: "от openai".into(),
            engine: EngineKind::OpenAi,
        }
    );
}
