use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use async_trait::async_trait;
use overglot_core::{
    Language, TranslationContext, TranslationError, TranslationRequest, TranslationStyle,
    Translator,
};
use overglot_translation::cache::{PersistentCacheConfig, TranslationCache, cache_key};
use overglot_translation::engine::{TranslationEngine, TranslationOutcome};
use overglot_translation::prompt::PromptBuilder;

struct DelayedTranslator {
    delay: Duration,
    calls: Arc<AtomicUsize>,
    response: &'static str,
}

#[async_trait]
impl Translator for DelayedTranslator {
    fn name(&self) -> &str {
        "delayed"
    }

    async fn translate(&self, _request: &TranslationRequest) -> Result<String, TranslationError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(self.delay).await;
        Ok(self.response.to_owned())
    }
}

fn request(text: &str) -> TranslationRequest {
    TranslationRequest::new(text, TranslationContext::new(vec![], "", "ru").unwrap(), 1).unwrap()
}

#[tokio::test]
async fn cache_hit_does_not_call_the_translator_again() {
    let calls = Arc::new(AtomicUsize::new(0));
    let translator = Arc::new(DelayedTranslator {
        delay: Duration::from_millis(1),
        calls: Arc::clone(&calls),
        response: "Привет",
    });
    let mut engine = TranslationEngine::new(translator, 8);
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let req = request("こんにちは");
    let key = cache_key(&req, Language::Ja, "deepseek", "deepseek-flash", &prompt);

    assert_eq!(
        engine.translate(&req, key.clone()).await.unwrap(),
        TranslationOutcome::Translated("Привет".into())
    );
    assert_eq!(
        engine.translate(&req, key).await.unwrap(),
        TranslationOutcome::Cached("Привет".into())
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_persistent_cache_hit_does_not_call_the_translator() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("translations.jsonl");
    let config = PersistentCacheConfig {
        hot_capacity: 1,
        max_entries: 100,
        max_bytes: 1024 * 1024,
    };
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let req = request("こんにちは");
    let key = cache_key(&req, Language::Ja, "deepseek", "deepseek-flash", &prompt);

    {
        let mut seed = TranslationCache::open(&path, config);
        seed.store_at(key.clone(), "Привет".into(), 1);
        seed.flush();
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let translator = Arc::new(DelayedTranslator {
        delay: Duration::from_millis(1),
        calls: Arc::clone(&calls),
        response: "другой",
    });
    let cache = TranslationCache::open(&path, config);
    let mut engine = TranslationEngine::with_cache(translator, cache);

    assert_eq!(
        engine.translate(&req, key).await.unwrap(),
        TranslationOutcome::Cached("Привет".into())
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn dropping_a_translation_future_prevents_stale_caching() {
    let calls = Arc::new(AtomicUsize::new(0));
    let translator = Arc::new(DelayedTranslator {
        delay: Duration::from_millis(50),
        calls: Arc::clone(&calls),
        response: "старый",
    });
    let mut engine = TranslationEngine::new(translator, 8);
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);

    let first = request("первая строка");
    let first_key = cache_key(&first, Language::En, "deepseek", "deepseek-flash", &prompt);
    let mut first_future = Box::pin(engine.translate(&first, first_key.clone()));
    tokio::select! {
        result = &mut first_future => panic!("first translation finished too early: {result:?}"),
        _ = tokio::time::sleep(Duration::from_millis(5)) => {}
    }
    drop(first_future);
    engine.invalidate();

    let second = request("вторая строка");
    let second_key = cache_key(&second, Language::En, "deepseek", "deepseek-flash", &prompt);
    let outcome = engine.translate(&second, second_key.clone()).await.unwrap();
    assert_eq!(outcome, TranslationOutcome::Translated("старый".into()));
    assert!(engine.cache().peek(&first_key).is_none());
    assert!(engine.cache().peek(&second_key).is_some());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn engine_cleans_provider_output_before_caching() {
    let calls = Arc::new(AtomicUsize::new(0));
    let translator = Arc::new(DelayedTranslator {
        delay: Duration::from_millis(1),
        calls,
        response: "```\nTranslation: \"Привет\"\n```",
    });
    let mut engine = TranslationEngine::new(translator, 8);
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let req = request("こんにちは");
    let key = cache_key(&req, Language::Ja, "deepseek", "deepseek-flash", &prompt);
    assert_eq!(
        engine.translate(&req, key.clone()).await.unwrap(),
        TranslationOutcome::Translated("Привет".into())
    );
    assert_eq!(engine.cache().peek(&key), Some("Привет"));
}
