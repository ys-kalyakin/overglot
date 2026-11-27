use overglot_core::{
    ContextLine, Language, TranslationContext, TranslationRequest, TranslationStyle,
};
use overglot_translation::cache::{CacheKey, PersistentCacheConfig, TranslationCache, cache_key};
use overglot_translation::prompt::PromptBuilder;

fn request(
    text: &str,
    previous: Vec<ContextLine>,
    notes: &str,
    target: &str,
) -> TranslationRequest {
    TranslationRequest::new(
        text,
        TranslationContext::new(previous, notes, target).unwrap(),
        1,
    )
    .unwrap()
}

fn key(
    request: &TranslationRequest,
    prompt: &PromptBuilder,
) -> overglot_translation::cache::CacheKey {
    cache_key(request, Language::Ja, "deepseek", "deepseek-flash", prompt)
}

#[test]
fn cache_hits_and_misses() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(16);
    let req = request("こんにちは", vec![], "", "ru");
    let cache_key_value = key(&req, &prompt);
    assert!(cache.lookup(&cache_key_value).is_none());
    cache.store(cache_key_value.clone(), "Привет".into());
    assert_eq!(cache.lookup(&cache_key_value), Some("Привет"));
    assert_eq!(cache.len(), 1);

    let other = request("さようなら", vec![], "", "ru");
    assert!(cache.lookup(&key(&other, &prompt)).is_none());
}

#[test]
fn cache_key_round_trip_and_fingerprint() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let key = key(&request("こんにちは", vec![], "", "ru"), &prompt);

    let serialized = serde_json::to_string(&key).expect("cache key serializes");
    let restored: CacheKey = serde_json::from_str(&serialized).expect("cache key deserializes");
    assert_eq!(restored, key);
    assert_eq!(restored.fingerprint(), key.fingerprint());

    let mut changed = key.clone();
    changed.target_language = "de".into();
    assert_ne!(changed.fingerprint(), key.fingerprint());
}

#[test]
fn persistent_cache_defaults_match_the_design() {
    let config = PersistentCacheConfig::default();
    assert_eq!(config.hot_capacity, 1_024);
    assert_eq!(config.max_entries, 20_000);
    assert_eq!(config.max_bytes, 32 * 1024 * 1024);
}

#[test]
fn normalized_text_shares_a_key() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let plain = request("ABC", vec![], "", "ru");
    let full_width = request("ＡＢＣ", vec![], "", "ru");
    let spaced = request("  ABC  ", vec![], "", "ru");
    assert_eq!(key(&plain, &prompt), key(&full_width, &prompt));
    assert_eq!(key(&plain, &prompt), key(&spaced, &prompt));
}

#[test]
fn context_change_invalidates_the_key() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let without = request("こんにちは", vec![], "", "ru");
    let with = request(
        "こんにちは",
        vec![
            ContextLine::new(
                "これは十分に長い前の行で、コンテキストに含まれるはずです",
                "This is a long previous line",
            )
            .unwrap(),
        ],
        "",
        "ru",
    );
    assert_ne!(key(&without, &prompt), key(&with, &prompt));
}

#[test]
fn game_notes_target_language_provider_and_model_invalidate_the_key() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let base = request("こんにちは", vec![], "", "ru");
    let notes = request("こんにちは", vec![], "Glossary: 魔晄 = mako", "ru");
    let target = request("こんにちは", vec![], "", "de");
    assert_ne!(key(&base, &prompt), key(&notes, &prompt));
    assert_ne!(key(&base, &prompt), key(&target, &prompt));

    let provider = cache_key(&base, Language::Ja, "other", "deepseek-flash", &prompt);
    let model = cache_key(&base, Language::Ja, "deepseek", "other-model", &prompt);
    assert_ne!(key(&base, &prompt), provider);
    assert_ne!(key(&base, &prompt), model);
}

#[test]
fn prompt_options_change_invalidates_the_key() {
    let req = request("こんにちは", vec![], "", "ru");
    let narrow = PromptBuilder::new(1, 20, TranslationStyle::Neutral);
    let wide = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    assert_ne!(key(&req, &narrow), key(&req, &wide));
}

#[test]
fn styles_have_separate_keys_and_keep_both_entries_in_the_journal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("translations.jsonl");
    let req = request("こんにちは", vec![], "", "ru");
    let neutral = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let gangster = PromptBuilder::new(3, 20, TranslationStyle::Gangster);

    let neutral_key = key(&req, &neutral);
    let gangster_key = key(&req, &gangster);
    assert_ne!(neutral_key, gangster_key);
    assert_eq!(neutral_key, key(&req, &neutral), "the same style is stable");

    {
        let mut cache = TranslationCache::open(&path, PersistentCacheConfig::default());
        cache.store_at(neutral_key.clone(), "Привет".into(), 10);
        cache.store_at(gangster_key.clone(), "Здарова".into(), 20);
        cache.flush();
        assert_eq!(cache.persistent_len(), 2);
    }

    let mut reopened = TranslationCache::open(&path, PersistentCacheConfig::default());
    assert_eq!(reopened.lookup_at(&neutral_key, 30), Some("Привет"));
    assert_eq!(reopened.lookup_at(&gangster_key, 40), Some("Здарова"));
    assert_eq!(
        reopened.persistent_len(),
        2,
        "a style change must not clear or rewrite the journal"
    );
}

#[test]
fn late_results_are_not_cached() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(16);
    let req = request("こんにちは", vec![], "", "ru");
    let cache_key_value = key(&req, &prompt);

    assert!(!cache.store_if_current(cache_key_value.clone(), "старый".into(), 1, 2));
    assert!(cache.lookup(&cache_key_value).is_none());

    assert!(cache.store_if_current(cache_key_value.clone(), "новый".into(), 2, 2));
    assert_eq!(cache.lookup(&cache_key_value), Some("новый"));
}

#[test]
fn clear_removes_everything() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(16);
    cache.store(
        key(&request("こんにちは", vec![], "", "ru"), &prompt),
        "Привет".into(),
    );
    assert_eq!(cache.len(), 1);
    cache.clear();
    assert!(cache.is_empty());
}

#[test]
fn hits_refresh_hot_lru_order() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(2);
    let first = key(&request("first text", vec![], "", "ru"), &prompt);
    let second = key(&request("second text", vec![], "", "ru"), &prompt);
    let third = key(&request("third text", vec![], "", "ru"), &prompt);
    cache.store(first.clone(), "1".into());
    cache.store(second.clone(), "2".into());
    assert_eq!(cache.lookup(&first), Some("1"));
    cache.store(third.clone(), "3".into());
    assert!(
        cache.peek(&second).is_none(),
        "the least recent entry is evicted"
    );
    assert_eq!(cache.peek(&first), Some("1"));
    assert_eq!(cache.peek(&third), Some("3"));
}

#[test]
fn capacity_evicts_the_oldest_entry() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(2);
    let first = key(&request("first text", vec![], "", "ru"), &prompt);
    let second = key(&request("second text", vec![], "", "ru"), &prompt);
    let third = key(&request("third text", vec![], "", "ru"), &prompt);
    cache.store(first.clone(), "1".into());
    cache.store(second.clone(), "2".into());
    cache.store(third.clone(), "3".into());
    assert!(cache.lookup(&first).is_none());
    assert_eq!(cache.lookup(&second), Some("2"));
    assert_eq!(cache.lookup(&third), Some("3"));
}
