use overglot_core::{
    ContextLine, EngineKind, Language, TranslationContext, TranslationRequest, TranslationStyle,
};
use overglot_translation::cache::{
    CacheKey, FuzzyLookupConfig, PersistentCacheConfig, TranslationCache, cache_key,
};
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
    cache_key(
        request,
        Language::Ja,
        EngineKind::OpenAi,
        "deepseek",
        "deepseek-flash",
        prompt,
    )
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
fn near_duplicate_long_sources_hit_the_fuzzy_cache() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(16).with_fuzzy_lookup(FuzzyLookupConfig::default());
    let first = "Alyth Thank you... but before you go. please take these coins -- in payment for all you've done sofar. And as promised, here's the key to the sewer gate. Be careful down there - there's bound to be worse things than sewer rats in those tunnels.";
    let second = "Alyth Thank you... but before you go, please take these coins -- in payment for all you've done so far. And as promised, here's the key to the sewer gate. Be careful down there - there's bound to be worse things than sewer rats in those tunnels.";
    let first_key = cache_key(
        &request(first, vec![], "", "ru"),
        Language::En,
        EngineKind::OpenAi,
        "gigachat",
        "GigaChat-3-Lightning",
        &prompt,
    );
    let second_key = cache_key(
        &request(second, vec![], "", "ru"),
        Language::En,
        EngineKind::OpenAi,
        "gigachat",
        "GigaChat-3-Lightning",
        &prompt,
    );
    assert_eq!(
        first_key.context_fingerprint(),
        second_key.context_fingerprint()
    );
    assert_eq!(first_key.prompt_identity, second_key.prompt_identity);
    cache.store(first_key, "перевод".into());
    assert!(
        cache.lookup_chain(&[second_key]).is_some(),
        "a near-duplicate line must reuse the cached translation"
    );
}

#[test]
fn cache_skips_a_translation_in_the_wrong_script() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(16);
    let req = request("Take care of those rats yet?", vec![], "", "ru");
    let cache_key_value = key(&req, &prompt);
    cache.store(cache_key_value.clone(), "Heed the vermin, then?".into());
    assert!(cache.lookup_chain(&[cache_key_value.clone()]).is_none());

    cache.store(cache_key_value.clone(), "Прислушайся к крысам.".into());
    assert_eq!(
        cache.lookup_chain(&[cache_key_value]),
        Some((0, "Прислушайся к крысам.".to_owned()))
    );
}

#[test]
fn cache_handles_a_two_line_source_key() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(16);
    let two_line = request(
        "First physical line\nSecond physical line",
        vec![],
        "",
        "ru",
    );
    let two_line_key = key(&two_line, &prompt);
    assert!(cache.lookup(&two_line_key).is_none());
    cache.store(two_line_key.clone(), "Первый\nВторой".into());
    assert_eq!(cache.lookup(&two_line_key), Some("Первый\nВторой"));

    let one_line = request("First physical line Second physical line", vec![], "", "ru");
    assert_eq!(
        two_line_key,
        key(&one_line, &prompt),
        "line-break variants share the normalized cache identity"
    );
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

    let provider = cache_key(
        &base,
        Language::Ja,
        EngineKind::OpenAi,
        "other",
        "deepseek-flash",
        &prompt,
    );
    let model = cache_key(
        &base,
        Language::Ja,
        EngineKind::OpenAi,
        "deepseek",
        "other-model",
        &prompt,
    );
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
    let path = dir.path().join("overglot").join("translations.redb");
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

fn engine_key(
    text: &str,
    engine: EngineKind,
    provider: &str,
    model: &str,
    prompt: &PromptBuilder,
) -> CacheKey {
    let mut key = key(&request(text, vec![], "", "ru"), prompt);
    key.engine = engine;
    key.provider = provider.into();
    key.model = model.into();
    key
}

const BASE_LINE: &str = "今日はとても良い天気なので公園で弁当を食べることにしました";
const NEAR_LINE: &str = "今日はとても良い天気なので公園で巾当を食べることにしました";
const UNRELATED_LINE: &str = "駅の馬はみな疲れてしまって進めなかったので歩いて帰りました";

fn fuzzy_cache(capacity: usize) -> TranslationCache {
    TranslationCache::new(capacity).with_fuzzy_lookup(FuzzyLookupConfig::default())
}

#[test]
fn a_near_duplicate_is_served_by_the_similarity_layer() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = fuzzy_cache(16);
    let stored = key(&request(BASE_LINE, vec![], "", "ru"), &prompt);
    let query = key(&request(NEAR_LINE, vec![], "", "ru"), &prompt);
    cache.store(stored, "Привет".into());

    let hit = cache.lookup(&query).map(str::to_owned);
    assert_eq!(hit.as_deref(), Some("Привет"));
    assert_eq!(cache.fuzzy_hits(), 1);
    assert_eq!(cache.fuzzy_misses(), 0);
    assert!(cache.last_fuzzy_similarity().unwrap_or(0.0) >= 0.85);
}

#[test]
fn exact_hits_win_and_do_not_touch_the_similarity_counters() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = fuzzy_cache(16);
    cache.store(
        key(&request(BASE_LINE, vec![], "", "ru"), &prompt),
        "Привет".into(),
    );

    assert_eq!(
        cache.lookup(&key(&request(BASE_LINE, vec![], "", "ru"), &prompt)),
        Some("Привет")
    );
    assert_eq!(cache.fuzzy_hits(), 0);
    assert_eq!(cache.fuzzy_misses(), 0);
    assert_eq!(cache.last_fuzzy_similarity(), None);
}

#[test]
fn chain_lookup_reuses_a_fallback_entry() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(16);
    let primary = engine_key(
        BASE_LINE,
        EngineKind::OpenAi,
        "deepseek",
        "deepseek-flash",
        &prompt,
    );
    let fallback = engine_key(
        BASE_LINE,
        EngineKind::Ollama,
        "ollama:http://127.0.0.1:11434",
        "qwen",
        &prompt,
    );
    cache.store(fallback.clone(), "Привет".into());

    let hit = cache
        .lookup_chain(&[primary, fallback])
        .map(|(index, text)| (index, text.to_owned()));
    assert_eq!(hit, Some((1, "Привет".into())));
}

#[test]
fn chain_lookup_prefers_the_earliest_exact_engine() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(16);
    let primary = engine_key(
        BASE_LINE,
        EngineKind::OpenAi,
        "deepseek",
        "deepseek-flash",
        &prompt,
    );
    let fallback = engine_key(
        BASE_LINE,
        EngineKind::Ollama,
        "ollama:http://127.0.0.1:11434",
        "qwen",
        &prompt,
    );
    cache.store(primary.clone(), "Первый".into());
    cache.store(fallback.clone(), "Второй".into());

    let hit = cache
        .lookup_chain(&[primary, fallback])
        .map(|(index, text)| (index, text.to_owned()));
    assert_eq!(hit, Some((0, "Первый".into())));
}

#[test]
fn chain_lookup_keeps_exact_hits_ahead_of_similarity_hits() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = fuzzy_cache(16);
    let primary = engine_key(
        BASE_LINE,
        EngineKind::OpenAi,
        "deepseek",
        "deepseek-flash",
        &prompt,
    );
    let fallback = engine_key(
        BASE_LINE,
        EngineKind::Ollama,
        "ollama:http://127.0.0.1:11434",
        "qwen",
        &prompt,
    );
    let primary_near = engine_key(
        NEAR_LINE,
        EngineKind::OpenAi,
        "deepseek",
        "deepseek-flash",
        &prompt,
    );
    cache.store(primary_near, "Похожий".into());
    cache.store(fallback.clone(), "Точный".into());

    let hit = cache
        .lookup_chain(&[primary, fallback])
        .map(|(index, text)| (index, text.to_owned()));
    assert_eq!(hit, Some((1, "Точный".into())));
}

#[test]
fn chain_lookup_reports_a_full_miss() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(16);
    let primary = engine_key(
        BASE_LINE,
        EngineKind::OpenAi,
        "deepseek",
        "deepseek-flash",
        &prompt,
    );
    let fallback = engine_key(
        BASE_LINE,
        EngineKind::Ollama,
        "ollama:http://127.0.0.1:11434",
        "qwen",
        &prompt,
    );

    assert!(cache.lookup_chain(&[primary, fallback]).is_none());
}

#[test]
fn a_fuzzy_miss_is_counted_but_a_guarded_text_is_not() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = fuzzy_cache(16);
    cache.store(
        key(&request(BASE_LINE, vec![], "", "ru"), &prompt),
        "Привет".into(),
    );

    // Long enough to be scanned, nothing reaches the threshold.
    assert!(
        cache
            .lookup(&key(&request(UNRELATED_LINE, vec![], "", "ru"), &prompt))
            .is_none()
    );
    assert_eq!(cache.fuzzy_misses(), 1);
    assert_eq!(cache.fuzzy_hits(), 0);

    // Too short for the similarity layer: not a miss.
    assert!(
        cache
            .lookup(&key(&request("こんにちは", vec![], "", "ru"), &prompt))
            .is_none()
    );
    assert_eq!(cache.fuzzy_misses(), 1);
}

#[test]
fn similarity_never_crosses_translation_contexts() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = fuzzy_cache(16);
    cache.store(
        key(&request(BASE_LINE, vec![], "", "ru"), &prompt),
        "Привет".into(),
    );

    // Identical text, but the game notes differ, so the context differs.
    assert!(
        cache
            .lookup(&key(
                &request(BASE_LINE, vec![], "other notes", "ru"),
                &prompt
            ))
            .is_none()
    );
    assert_eq!(cache.fuzzy_hits(), 0);
    assert_eq!(cache.fuzzy_misses(), 1);
}

#[test]
fn without_the_fuzzy_config_the_cache_stays_exact_only() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = TranslationCache::new(16);
    cache.store(
        key(&request(BASE_LINE, vec![], "", "ru"), &prompt),
        "Привет".into(),
    );

    assert_eq!(
        cache.lookup(&key(&request(NEAR_LINE, vec![], "", "ru"), &prompt)),
        None
    );
    assert_eq!(cache.fuzzy_hits(), 0);
    assert_eq!(cache.fuzzy_misses(), 0);
}

#[test]
fn clear_removes_similarity_discoverability() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let mut cache = fuzzy_cache(16);
    cache.store(
        key(&request(BASE_LINE, vec![], "", "ru"), &prompt),
        "Привет".into(),
    );
    cache.clear();

    assert!(
        cache
            .lookup(&key(&request(NEAR_LINE, vec![], "", "ru"), &prompt))
            .is_none()
    );
    assert_eq!(cache.fuzzy_hits(), 0);
}

#[test]
fn cache_keys_written_before_the_prompt_identity_still_load() {
    let prompt = PromptBuilder::new(3, 20, TranslationStyle::Neutral);
    let key = key(&request(BASE_LINE, vec![], "", "ru"), &prompt);

    let mut value = serde_json::to_value(&key).expect("cache key serializes");
    assert!(
        value
            .as_object_mut()
            .expect("the key serializes to an object")
            .remove("prompt_identity")
            .is_some()
    );
    let restored: CacheKey = serde_json::from_value(value).expect("old records deserialize");
    assert_eq!(restored, key, "the prompt identity is not part of equality");
    assert_eq!(restored.fingerprint(), key.fingerprint());
    assert_ne!(
        restored.context_fingerprint(),
        CacheKey {
            prompt_identity: key.prompt_identity + 1,
            ..restored.clone()
        }
        .context_fingerprint(),
        "the prompt identity is part of the context"
    );
}
