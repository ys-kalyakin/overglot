use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use overglot_core::Language;
use overglot_translation::cache::{CacheKey, PersistentCacheConfig, TranslationCache};

fn config() -> PersistentCacheConfig {
    PersistentCacheConfig {
        hot_capacity: 2,
        max_entries: 100,
        max_bytes: 1024 * 1024,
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
    }
}

fn cache_path(dir: &Path) -> PathBuf {
    dir.join("overglot").join("translations.jsonl")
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
fn corrupt_tail_is_truncated_and_recovery_continues() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let stored = key("hello");

    {
        let mut cache = TranslationCache::open(&path, config());
        cache.store_at(stored.clone(), "Привет".into(), 10);
        cache.flush();
    }
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    writeln!(file, "this is not a journal record").unwrap();
    drop(file);

    let mut recovered = TranslationCache::open(&path, config());
    assert_eq!(recovered.lookup_at(&stored, 20), Some("Привет"));
    assert!(recovered.persistence_error().is_none());
    assert!(
        !fs::read_to_string(&path)
            .unwrap()
            .contains("this is not a journal record")
    );

    recovered.store_at(key("again"), "Ещё".into(), 30);
    recovered.flush();
    drop(recovered);

    let mut reopened = TranslationCache::open(&path, config());
    assert_eq!(reopened.lookup_at(&stored, 40), Some("Привет"));
    assert_eq!(reopened.lookup_at(&key("again"), 40), Some("Ещё"));
}

#[test]
fn an_unknown_record_version_is_discarded() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());

    {
        let mut cache = TranslationCache::open(&path, config());
        cache.store_at(key("hello"), "Привет".into(), 10);
        cache.flush();
    }
    let contents = fs::read_to_string(&path).unwrap();
    let replaced = contents.replace("{\"v\":1", "{\"v\":999");
    assert_ne!(contents, replaced);
    fs::write(&path, replaced).unwrap();

    let mut cache = TranslationCache::open(&path, config());
    assert!(cache.lookup_at(&key("hello"), 20).is_none());
    assert!(fs::read_to_string(&path).unwrap().is_empty());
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
        max_bytes: 1024 * 1024,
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
    assert!(fs::read_to_string(&path).unwrap().is_empty());
}

#[test]
fn entry_limit_keeps_the_most_recent_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let config = PersistentCacheConfig {
        hot_capacity: 1,
        max_entries: 3,
        max_bytes: 1024 * 1024,
    };
    let mut cache = TranslationCache::open(&path, config);
    for index in 0..4 {
        cache.store_at(key(&format!("text {index}")), format!("{index}"), index);
    }
    assert_eq!(cache.persistent_len(), 2, "compaction keeps 90% headroom");

    cache.store_at(key("text 4"), "4".into(), 4);
    assert_eq!(cache.persistent_len(), 3);
    assert!(cache.lookup_at(&key("text 0"), 10).is_none());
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
        max_bytes: 1024 * 1024,
    };
    let mut cache = TranslationCache::open(&path, config);
    cache.store_at(key("old"), "old".into(), 1);
    cache.store_at(key("hot"), "hot".into(), 2);
    cache.store_at(key("new"), "new".into(), 3);
    assert_eq!(cache.lookup_at(&key("hot"), 10), Some("hot"));

    cache.store_at(key("newest"), "newest".into(), 4);
    assert_eq!(cache.persistent_len(), 2);
    assert_eq!(cache.lookup_at(&key("hot"), 20), Some("hot"));
    assert!(cache.lookup_at(&key("new"), 20).is_none());
    assert_eq!(cache.lookup_at(&key("newest"), 20), Some("newest"));
}

#[test]
fn byte_limit_prunes_old_records() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let config = PersistentCacheConfig {
        hot_capacity: 1,
        max_entries: 1_000,
        max_bytes: 4_096,
    };
    let mut cache = TranslationCache::open(&path, config);
    let translation = "я".repeat(400);
    for index in 0..20 {
        cache.store_at(key(&format!("text {index}")), translation.clone(), index);
    }
    assert!(cache.persistent_bytes() <= config.max_bytes);
    assert!(cache.persistent_len() > 0);
    assert!(cache.persistent_len() < 20);

    let newest = key("text 19");
    cache.flush();
    drop(cache);
    let mut reopened = TranslationCache::open(&path, config);
    assert_eq!(reopened.lookup_at(&newest, 100), Some(translation.as_str()));
}

#[test]
fn a_failed_compaction_keeps_the_existing_journal_readable() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let temporary = path.with_file_name("translations.jsonl.tmp");
    fs::create_dir_all(&temporary).unwrap();

    let config = PersistentCacheConfig {
        hot_capacity: 1,
        max_entries: 1,
        max_bytes: 1024 * 1024,
    };
    let first = key("first");
    let second = key("second");
    let mut cache = TranslationCache::open(&path, config);
    cache.store_at(first.clone(), "1".into(), 10);
    cache.store_at(second.clone(), "2".into(), 20);
    assert!(cache.persistence_error().is_some());
    assert_eq!(cache.lookup_at(&first, 30), Some("1"));
    assert_eq!(cache.lookup_at(&second, 30), Some("2"));
    cache.flush();
    drop(cache);

    let mut reopened = TranslationCache::open(&path, config);
    assert!(reopened.persistence_error().is_some());
    assert_eq!(reopened.lookup_at(&first, 40), Some("1"));
    assert_eq!(reopened.lookup_at(&second, 40), Some("2"));
}

#[test]
fn startup_prunes_an_oversized_journal() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    {
        let mut cache = TranslationCache::open(
            &path,
            PersistentCacheConfig {
                hot_capacity: 1,
                max_entries: 100,
                max_bytes: 1024 * 1024,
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
            max_bytes: 1024 * 1024,
        },
    );
    assert_eq!(reopened.persistent_len(), 2);
    assert!(reopened.lookup_at(&key("text 0"), 20).is_none());
    assert_eq!(reopened.lookup_at(&key("text 9"), 20), Some("9"));
}

#[test]
fn an_oversized_journal_is_pruned_and_still_accepts_translations() {
    let dir = tempfile::tempdir().unwrap();
    let path = cache_path(dir.path());
    let translation = "я".repeat(100);

    {
        let mut cache = TranslationCache::open(
            &path,
            PersistentCacheConfig {
                hot_capacity: 1,
                max_entries: 100,
                max_bytes: 10 * 1024 * 1024,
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
        max_bytes: 2_048,
    };
    let mut cache = TranslationCache::open(&path, limits);
    assert!(cache.persistent_len() <= 4, "90% entry headroom");
    assert!(
        cache.persistent_bytes() <= 2_048 * 9 / 10,
        "90% byte headroom"
    );

    let fresh = key("fresh");
    cache.store_at(fresh.clone(), "свежий".into(), 1_000);
    assert_eq!(cache.lookup_at(&fresh, 1_001), Some("свежий"));
}

#[test]
fn an_unusable_location_falls_back_to_the_hot_layer() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("blocker");
    fs::write(&blocker, b"not a directory").unwrap();
    let path = blocker.join("overglot").join("translations.jsonl");

    let mut cache = TranslationCache::open(&path, config());
    assert!(cache.persistence_error().is_some());
    let stored = key("hello");
    cache.store_at(stored.clone(), "Привет".into(), 10);
    assert_eq!(cache.lookup_at(&stored, 20), Some("Привет"));
    assert!(!path.exists());
}
