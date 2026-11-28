use std::{
    fs,
    path::{Path, PathBuf},
};

use overglot_core::{EngineKind, Language};
use overglot_translation::cache::{CacheKey, PersistentCacheConfig, TranslationCache};

fn config() -> PersistentCacheConfig {
    PersistentCacheConfig {
        hot_capacity: 2,
        max_entries: 100,
    }
}

fn key(text: &str) -> CacheKey {
    CacheKey {
        normalized_text: text.into(),
        provider: "deepseek".into(),
        model: "deepseek-flash".into(),
        source_language: Language::En,
        target_language: "ru".into(),
        prompt_fingerprint: format!("fingerprint-{text}"),
        prompt_options: "3:20".into(),
        game_notes: String::new(),
        prompt_identity: 0,
        engine: EngineKind::OpenAi,
    }
}

fn cache_path(dir: &Path) -> PathBuf {
    dir.join("overglot").join("translations.redb")
}

fn legacy_path(dir: &Path) -> PathBuf {
    dir.join("overglot").join("translations.jsonl")
}

/// One line of the legacy append-only journal in its original format.
fn legacy_record(key: &CacheKey, translation: &str, last_used_ms: u64) -> String {
    format!(
        r#"{{"v":1,"key":{},"translation":{},"last_used_ms":{}}}"#,
        serde_json::to_string(key).unwrap(),
        serde_json::to_string(translation).unwrap(),
        last_used_ms
    )
}

fn write_journal(path: &Path, lines: &[String]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, lines.join("\n") + "\n").unwrap();
}

#[test]
fn store_and_reopen_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let stored = key("hello");

    {
        let mut cache = TranslationCache::open(&path, config());
        cache.store_at(stored.clone(), "Привет".into(), 10);
        cache.flush();
    }

    let mut reopened = TranslationCache::open(&path, config());
    assert_eq!(reopened.lookup_at(&stored, 20), Some("Привет"));
}

#[test]
fn last_record_wins_after_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let stored = key("hello");

    {
        let mut cache = TranslationCache::open(&path, config());
        cache.store_at(stored.clone(), "старый".into(), 10);
        cache.store_at(stored.clone(), "новый".into(), 20);
        cache.flush();
    }

    let mut reopened = TranslationCache::open(&path, config());
    assert_eq!(reopened.lookup_at(&stored, 30), Some("новый"));
}

#[test]
fn missing_file_is_created_with_owner_only_permissions() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    assert!(!path.exists());

    let mut cache = TranslationCache::open(&path, config());
    cache.store_at(key("hello"), "Привет".into(), 10);
    cache.flush();

    assert!(path.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let dir_mode = fs::metadata(dir.path().join("overglot"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(file_mode, 0o600);
        assert_eq!(dir_mode, 0o700);
    }
}

#[test]
fn a_corrupt_store_is_recreated_and_repopulated() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());

    {
        let mut cache = TranslationCache::open(&path, config());
        cache.store_at(key("hello"), "Привет".into(), 10);
        cache.flush();
    }
    fs::write(&path, vec![b'x'; 512]).unwrap();

    let mut recovered = TranslationCache::open(&path, config());
    assert!(
        recovered.persistence_error().is_none(),
        "an unusable store is replaced, not treated as a persistence failure"
    );
    assert!(
        recovered.lookup_at(&key("hello"), 20).is_none(),
        "entries of an unusable store are gone"
    );

    recovered.store_at(key("again"), "Ещё".into(), 30);
    recovered.flush();
    drop(recovered);

    let mut reopened = TranslationCache::open(&path, config());
    assert_eq!(reopened.lookup_at(&key("again"), 40), Some("Ещё"));
}

#[test]
fn hot_eviction_falls_back_to_disk_and_counts_a_disk_hit() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let first = key("first");
    let second = key("second");
    let config = PersistentCacheConfig {
        hot_capacity: 1,
        max_entries: 100,
    };
    let mut cache = TranslationCache::open(&path, config);
    cache.store_at(first.clone(), "1".into(), 10);
    cache.store_at(second.clone(), "2".into(), 20);
    assert_eq!(cache.disk_hits(), 0);

    assert_eq!(cache.lookup_at(&first, 30), Some("1"));
    assert_eq!(cache.disk_hits(), 1);
    assert_eq!(cache.persistent_len(), 2);

    assert_eq!(cache.lookup_at(&second, 40), Some("2"));
    assert_eq!(cache.disk_hits(), 2);
}

#[test]
fn clear_removes_the_hot_and_persistent_layers() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let stored = key("hello");

    {
        let mut cache = TranslationCache::open(&path, config());
        cache.store_at(stored.clone(), "Привет".into(), 10);
        cache.clear();
        assert!(cache.lookup_at(&stored, 20).is_none());
        assert_eq!(cache.persistent_len(), 0);
        assert_eq!(cache.persistent_bytes(), 0);
        cache.flush();
    }

    let mut reopened = TranslationCache::open(&path, config());
    assert!(reopened.lookup_at(&stored, 30).is_none());
    assert_eq!(reopened.persistent_len(), 0);
}

#[test]
fn entry_limit_keeps_the_most_recent_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let config = PersistentCacheConfig {
        hot_capacity: 1,
        max_entries: 3,
    };
    let mut cache = TranslationCache::open(&path, config);
    for index in 0..4 {
        cache.store_at(key(&format!("text {index}")), format!("{index}"), index);
    }
    assert_eq!(cache.persistent_len(), 3, "the store holds the entry limit");

    cache.store_at(key("text 4"), "4".into(), 4);
    assert_eq!(cache.persistent_len(), 3);
    assert!(cache.lookup_at(&key("text 0"), 10).is_none());
    assert!(cache.lookup_at(&key("text 1"), 10).is_none());
    assert_eq!(cache.lookup_at(&key("text 2"), 10), Some("2"));
    assert_eq!(cache.lookup_at(&key("text 3"), 10), Some("3"));
    assert_eq!(cache.lookup_at(&key("text 4"), 10), Some("4"));
}

#[test]
fn disk_lru_uses_hit_recency() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let config = PersistentCacheConfig {
        hot_capacity: 1,
        max_entries: 3,
    };
    let mut cache = TranslationCache::open(&path, config);
    cache.store_at(key("old"), "old".into(), 1);
    cache.store_at(key("hot"), "hot".into(), 2);
    cache.store_at(key("new"), "new".into(), 3);
    assert_eq!(cache.lookup_at(&key("hot"), 10), Some("hot"));

    cache.store_at(key("newest"), "newest".into(), 4);
    assert_eq!(cache.persistent_len(), 3);
    assert!(
        cache.lookup_at(&key("old"), 20).is_none(),
        "the least recently used entry is evicted"
    );
    assert_eq!(cache.lookup_at(&key("hot"), 20), Some("hot"));
    assert_eq!(cache.lookup_at(&key("new"), 20), Some("new"));
    assert_eq!(cache.lookup_at(&key("newest"), 20), Some("newest"));
}

#[test]
fn startup_prunes_an_oversized_store() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    {
        let mut cache = TranslationCache::open(
            &path,
            PersistentCacheConfig {
                hot_capacity: 1,
                max_entries: 100,
            },
        );
        for index in 0..10 {
            cache.store_at(key(&format!("text {index}")), format!("{index}"), index);
        }
        cache.flush();
    }

    let mut reopened = TranslationCache::open(
        &path,
        PersistentCacheConfig {
            hot_capacity: 1,
            max_entries: 3,
        },
    );
    assert_eq!(reopened.persistent_len(), 3);
    assert!(reopened.lookup_at(&key("text 0"), 20).is_none());
    assert_eq!(reopened.lookup_at(&key("text 9"), 20), Some("9"));
}

#[test]
fn an_oversized_store_is_pruned_and_still_accepts_translations() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let translation = "я".repeat(100);

    {
        let mut cache = TranslationCache::open(
            &path,
            PersistentCacheConfig {
                hot_capacity: 1,
                max_entries: 100,
            },
        );
        for index in 0..50 {
            cache.store_at(key(&format!("text {index}")), translation.clone(), index);
        }
        cache.flush();
    }

    let limits = PersistentCacheConfig {
        hot_capacity: 1,
        max_entries: 5,
    };
    let mut cache = TranslationCache::open(&path, limits);
    assert_eq!(cache.persistent_len(), 5);

    let fresh = key("fresh");
    cache.store_at(fresh.clone(), "свежий".into(), 1_000);
    assert_eq!(cache.lookup_at(&fresh, 1_001), Some("свежий"));
}

#[test]
fn an_unusable_location_falls_back_to_the_hot_layer() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("blocker");
    fs::write(&blocker, b"not a directory").unwrap();
    let path = blocker.join("overglot").join("translations.redb");

    let mut cache = TranslationCache::open(&path, config());
    assert!(cache.persistence_error().is_some());
    let stored = key("hello");
    cache.store_at(stored.clone(), "Привет".into(), 10);
    assert_eq!(cache.lookup_at(&stored, 20), Some("Привет"));
    assert!(!path.exists());
}

#[test]
fn a_locked_store_degrades_to_memory_only() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let _holder = redb::Database::create(&path).expect("the test holds the store lock");

    let mut cache = TranslationCache::open(&path, config());
    assert!(
        cache.persistence_error().is_some(),
        "a store locked by another instance degrades to memory only"
    );
    cache.store_at(key("hello"), "Привет".into(), 10);
    assert_eq!(cache.lookup_at(&key("hello"), 20), Some("Привет"));
}

#[test]
fn migration_imports_a_legacy_journal_and_removes_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let legacy = legacy_path(dir.path());
    let hello = key("hello");
    write_journal(
        &legacy,
        &[
            legacy_record(&hello, "старый", 10),
            legacy_record(&hello, "новый", 20),
            legacy_record(&key("bye"), "Пока", 30),
        ],
    );

    let mut cache = TranslationCache::open(&path, config());
    assert_eq!(cache.lookup_at(&hello, 40), Some("новый"));
    assert_eq!(cache.lookup_at(&key("bye"), 40), Some("Пока"));
    assert_eq!(cache.persistent_len(), 2);
    assert!(
        !legacy.exists(),
        "the journal is removed after a successful import"
    );

    drop(cache);
    let mut reopened = TranslationCache::open(&path, config());
    assert_eq!(reopened.lookup_at(&hello, 50), Some("новый"));
}

#[test]
fn migration_honors_the_entry_limit() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let legacy = legacy_path(dir.path());
    let records: Vec<String> = (0..5)
        .map(|index| legacy_record(&key(&format!("text {index}")), &index.to_string(), index))
        .collect();
    write_journal(&legacy, &records);

    let mut cache = TranslationCache::open(
        &path,
        PersistentCacheConfig {
            hot_capacity: 1,
            max_entries: 2,
        },
    );
    assert_eq!(cache.persistent_len(), 2);
    assert!(cache.lookup_at(&key("text 0"), 10).is_none());
    assert_eq!(cache.lookup_at(&key("text 3"), 10), Some("3"));
    assert_eq!(cache.lookup_at(&key("text 4"), 10), Some("4"));
    assert!(!legacy.exists());
}

#[test]
fn a_partially_corrupt_legacy_journal_imports_its_valid_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let legacy = legacy_path(dir.path());
    write_journal(
        &legacy,
        &[
            legacy_record(&key("good"), "Год", 10),
            "this is not a journal record".to_owned(),
            legacy_record(&key("lost"), "Потеряно", 20),
        ],
    );

    let mut cache = TranslationCache::open(&path, config());
    assert_eq!(cache.lookup_at(&key("good"), 30), Some("Год"));
    assert!(
        cache.lookup_at(&key("lost"), 30).is_none(),
        "entries after the first unusable record are not imported"
    );
    assert!(!legacy.exists(), "a processed journal is removed");
}

#[test]
fn migration_runs_only_when_the_store_is_fresh() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let legacy = legacy_path(dir.path());

    {
        let mut cache = TranslationCache::open(&path, config());
        cache.store_at(key("hello"), "Привет".into(), 10);
        cache.flush();
    }
    write_journal(&legacy, &[legacy_record(&key("late"), "Поздно", 99)]);

    let mut reopened = TranslationCache::open(&path, config());
    assert!(
        reopened.lookup_at(&key("late"), 20).is_none(),
        "an existing store is not migrated again"
    );
    assert!(
        legacy.exists(),
        "the journal is left alone when not migrated"
    );
}

#[test]
fn a_store_file_named_like_the_journal_is_never_self_migrated() {
    // Regression: a cache path ending in `.jsonl` must not treat its own
    // store file as a legacy journal and delete it.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("overglot").join("translations.jsonl");
    let mut cache = TranslationCache::open(&path, config());
    cache.store_at(key("hello"), "Привет".into(), 10);
    cache.flush();
    assert!(path.exists());
    drop(cache);

    let mut reopened = TranslationCache::open(&path, config());
    assert_eq!(reopened.lookup_at(&key("hello"), 20), Some("Привет"));
    assert!(path.exists());
}

fn scenario_line(n: usize) -> String {
    format!("これは{n}番目のとても長い台詞です。物語は静かに進んでいきます")
}

fn near_line(n: usize) -> String {
    let mut line = scenario_line(n);
    // Replace the final character with a near-identical one, the way an OCR
    // misread would.
    let last = line.chars().last().expect("the line is not empty");
    let start = line.len() - last.len_utf8();
    line.replace_range(start.., "さ");
    line
}

#[test]
fn a_near_duplicate_of_a_pre_restart_entry_is_served_fuzzily() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let stored = key(&scenario_line(1));

    {
        let mut cache =
            TranslationCache::open(&path, config()).with_fuzzy_lookup(Default::default());
        cache.store_at(stored.clone(), "Привет".into(), 10);
    }

    let mut reopened =
        TranslationCache::open(&path, config()).with_fuzzy_lookup(Default::default());
    let query = key(&near_line(1));
    assert_eq!(reopened.lookup_at(&query, 20), Some("Привет"));
    assert_eq!(reopened.fuzzy_hits(), 1);
    assert_eq!(
        reopened.disk_hits(),
        1,
        "the fuzzy fetch came from the store"
    );
}

#[test]
fn pruned_entries_stop_matching_fuzzily() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let config = PersistentCacheConfig {
        hot_capacity: 2,
        max_entries: 5,
    };

    {
        let mut cache = TranslationCache::open(&path, config).with_fuzzy_lookup(Default::default());
        for n in 1..=7u64 {
            cache.store_at(
                key(&scenario_line(n as usize)),
                format!("Перевод{n}"),
                n * 10,
            );
        }
    }

    let mut reopened = TranslationCache::open(&path, config).with_fuzzy_lookup(Default::default());
    // The two oldest entries were pruned from the store.
    assert!(reopened.lookup_at(&key(&scenario_line(1)), 100).is_none());
    assert!(reopened.lookup_at(&key(&scenario_line(2)), 100).is_none());
    // A survivor stays fuzzily reachable; a pruned one does not.
    assert_eq!(
        reopened.lookup_at(&key(&near_line(4)), 110),
        Some("Перевод4")
    );
    assert!(reopened.lookup_at(&key(&near_line(1)), 120).is_none());
    assert_eq!(reopened.fuzzy_hits(), 1);
}

#[test]
fn an_unusable_store_file_does_not_block_fuzzy_lookups() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"this is not a redb database").unwrap();

    let mut cache = TranslationCache::open(&path, config()).with_fuzzy_lookup(Default::default());
    let stored = key(&scenario_line(1));
    cache.store_at(stored.clone(), "Привет".into(), 10);

    assert_eq!(cache.lookup_at(&key(&near_line(1)), 20), Some("Привет"));
    assert_eq!(cache.fuzzy_hits(), 1);
}
