mod persistent;

use std::{
    collections::{HashMap, VecDeque},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use overglot_core::{Language, TranslationRequest};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::prompt::PromptBuilder;

pub use persistent::{
    DEFAULT_HOT_CAPACITY, DEFAULT_MAX_BYTES, DEFAULT_MAX_ENTRIES, PersistentCacheConfig,
};

/// The identity of one cached translation. Every component that can change
/// the provider output is part of the key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CacheKey {
    pub normalized_text: String,
    pub provider: String,
    pub model: String,
    pub source_language: Language,
    pub target_language: String,
    pub prompt_fingerprint: String,
    pub prompt_options: String,
    pub game_notes: String,
}

impl CacheKey {
    /// A stable identity for persistent storage. It covers every field, so a
    /// change to any component produces a different value.
    pub fn fingerprint(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hash_field(&mut hasher, self.normalized_text.as_bytes());
        hash_field(&mut hasher, self.provider.as_bytes());
        hash_field(&mut hasher, self.model.as_bytes());
        hash_field(&mut hasher, self.source_language.as_str().as_bytes());
        hash_field(&mut hasher, self.target_language.as_bytes());
        hash_field(&mut hasher, self.prompt_fingerprint.as_bytes());
        hash_field(&mut hasher, self.prompt_options.as_bytes());
        hash_field(&mut hasher, self.game_notes.as_bytes());
        hasher.finalize().into()
    }
}

fn hash_field(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

/// Builds a cache key from the normalized request and the exact prompt that
/// will be sent. Whitespace and full-width differences in the source text do
/// not create separate entries.
pub fn cache_key(
    request: &TranslationRequest,
    source_language: Language,
    provider: &str,
    model: &str,
    prompt: &PromptBuilder,
) -> CacheKey {
    let normalized_text = normalize_source(request.source_text(), source_language);
    let normalized_request = TranslationRequest::new(
        &normalized_text,
        request.context().clone(),
        request.generation(),
    )
    .expect("a normalized non-empty request stays non-empty");
    let messages = prompt.build_messages(&normalized_request, source_language);

    let mut hasher = Sha256::new();
    for message in &messages {
        hasher.update(message.role.as_bytes());
        hasher.update([0]);
        hasher.update(message.content.as_bytes());
        hasher.update([0]);
    }
    CacheKey {
        normalized_text,
        provider: provider.to_owned(),
        model: model.to_owned(),
        source_language,
        target_language: request.context().target_language().to_owned(),
        prompt_fingerprint: format!("{:x}", hasher.finalize()),
        prompt_options: format!(
            "{}:{}",
            prompt.max_context_lines(),
            prompt.min_context_chars()
        ),
        game_notes: request.context().game_notes().to_owned(),
    }
}

fn normalize_source(text: &str, language: Language) -> String {
    let nfkc: String = text.nfkc().collect();
    if language == Language::Ja {
        nfkc.chars()
            .filter(|character| !character.is_whitespace())
            .collect()
    } else {
        nfkc.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// Bounded hot layer with least-recently-used eviction.
struct HotCache {
    entries: HashMap<CacheKey, String>,
    order: VecDeque<CacheKey>,
    capacity: usize,
}

impl HotCache {
    fn new(capacity: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            capacity: capacity.max(1),
        }
    }

    fn peek(&self, key: &CacheKey) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    fn get(&mut self, key: &CacheKey) -> Option<&str> {
        if self.entries.contains_key(key) {
            self.touch(key);
        }
        self.entries.get(key).map(String::as_str)
    }

    fn insert(&mut self, key: CacheKey, translation: String) {
        if self.entries.contains_key(&key) {
            self.touch(&key);
        } else {
            if self.order.len() >= self.capacity
                && let Some(oldest) = self.order.pop_front()
            {
                self.entries.remove(&oldest);
            }
            self.order.push_back(key.clone());
        }
        self.entries.insert(key, translation);
    }

    fn touch(&mut self, key: &CacheKey) {
        if let Some(position) = self.order.iter().position(|candidate| candidate == key) {
            self.order.remove(position);
        }
        self.order.push_back(key.clone());
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn capacity(&self) -> usize {
        self.capacity
    }
}

/// Two-tier translation cache: a bounded hot layer backed by a bounded
/// persistent journal. Lookups check the hot layer first, then the journal.
pub struct TranslationCache {
    hot: HotCache,
    persistent: Option<persistent::PersistentStore>,
    disk_hits: u64,
}

impl TranslationCache {
    /// Memory-only cache used by tests and by callers that cannot persist.
    pub fn new(capacity: usize) -> Self {
        Self {
            hot: HotCache::new(capacity),
            persistent: None,
            disk_hits: 0,
        }
    }

    /// Opens or creates the persistent journal. Failures degrade to a
    /// memory-only cache and are exposed through [`Self::persistence_error`].
    pub fn open(path: impl AsRef<Path>, config: PersistentCacheConfig) -> Self {
        let config = config.normalized();
        let store = persistent::PersistentStore::open(path.as_ref().to_path_buf(), config);
        Self {
            hot: HotCache::new(config.hot_capacity),
            persistent: Some(store),
            disk_hits: 0,
        }
    }

    pub fn lookup(&mut self, key: &CacheKey) -> Option<&str> {
        self.lookup_at(key, epoch_ms())
    }

    /// Lookup with an explicit recency timestamp. The timestamp is persisted
    /// with the entry so eviction order survives a reload.
    pub fn lookup_at(&mut self, key: &CacheKey, last_used_ms: u64) -> Option<&str> {
        if self.hot.peek(key).is_some() {
            return self.hot.get(key);
        }
        let translation = self
            .persistent
            .as_mut()
            .and_then(|store| store.lookup(key, last_used_ms))?;
        self.disk_hits += 1;
        self.hot.insert(key.clone(), translation);
        self.hot.peek(key)
    }

    /// Non-mutating inspection of the hot layer.
    pub fn peek(&self, key: &CacheKey) -> Option<&str> {
        self.hot.peek(key)
    }

    pub fn store(&mut self, key: CacheKey, translation: String) {
        self.store_at(key, translation, epoch_ms());
    }

    /// Store with an explicit recency timestamp for deterministic tests and
    /// for callers that already have a wall-clock value.
    pub fn store_at(&mut self, key: CacheKey, translation: String, last_used_ms: u64) {
        self.hot.insert(key.clone(), translation.clone());
        if let Some(store) = &mut self.persistent {
            store.store(&key, &translation, last_used_ms);
        }
    }

    /// Stores a result only when it belongs to the current generation. A late
    /// response for a superseded line returns `false` and is not cached.
    pub fn store_if_current(
        &mut self,
        key: CacheKey,
        translation: String,
        result_generation: u64,
        current_generation: u64,
    ) -> bool {
        if result_generation != current_generation {
            return false;
        }
        self.store(key, translation);
        true
    }

    pub fn clear(&mut self) {
        self.hot.clear();
        if let Some(store) = &mut self.persistent {
            store.clear();
        }
    }

    pub fn flush(&mut self) {
        if let Some(store) = &mut self.persistent {
            store.flush();
        }
    }

    pub fn len(&self) -> usize {
        self.hot.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hot.is_empty()
            && self
                .persistent
                .as_ref()
                .is_none_or(|store| store.len() == 0)
    }

    pub fn capacity(&self) -> usize {
        self.hot.capacity()
    }

    pub fn disk_hits(&self) -> u64 {
        self.disk_hits
    }

    pub fn persistent_len(&self) -> usize {
        self.persistent.as_ref().map_or(0, |store| store.len())
    }

    pub fn persistent_bytes(&self) -> u64 {
        self.persistent.as_ref().map_or(0, |store| store.bytes())
    }

    pub fn persistence_error(&self) -> Option<&str> {
        self.persistent.as_ref().and_then(|store| store.error())
    }
}

fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
