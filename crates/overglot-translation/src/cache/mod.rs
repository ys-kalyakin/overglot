mod persistent;
mod similarity;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use overglot_core::{EngineKind, Language, TranslationRequest, text_matches_target_language};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::prompt::PromptBuilder;

pub use persistent::{DEFAULT_HOT_CAPACITY, DEFAULT_MAX_ENTRIES, PersistentCacheConfig};
pub use similarity::FuzzyLookupConfig;

use similarity::{BestMatch, SimilarityIndex};

/// The identity of one cached translation. Every component that can change
/// the provider output is part of the key. The `provider` field carries the
/// per-engine identity string: `deepseek`/`openai:<url>` for the `openai`
/// engine (unchanged so existing entries survive), `ollama:<host>:<model>`,
/// `deepl`, `google`, and `bergamot:<source>-<target>:<package>`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CacheKey {
    pub normalized_text: String,
    pub provider: String,
    pub model: String,
    pub source_language: Language,
    pub target_language: String,
    pub prompt_fingerprint: String,
    pub prompt_options: String,
    pub game_notes: String,
    /// Identity of the prompt configuration — style and options — the part
    /// of the prompt that does not depend on the translated text. It shapes
    /// similarity matching but is deliberately excluded from equality, the
    /// hash, and the storage fingerprint: existing entries stay reachable and
    /// store records written before this field existed stay valid.
    #[serde(default)]
    pub prompt_identity: u64,
    /// The engine type that owns the identity in `provider`. Carried for
    /// outcome tagging; excluded from equality, the hash, and the fingerprint
    /// because the identity string already separates engines, so store
    /// records written before this field existed stay valid.
    #[serde(default)]
    pub engine: EngineKind,
}

impl PartialEq for CacheKey {
    fn eq(&self, other: &Self) -> bool {
        self.normalized_text == other.normalized_text
            && self.provider == other.provider
            && self.model == other.model
            && self.source_language == other.source_language
            && self.target_language == other.target_language
            && self.prompt_fingerprint == other.prompt_fingerprint
            && self.prompt_options == other.prompt_options
            && self.game_notes == other.game_notes
    }
}

impl Eq for CacheKey {}

impl std::hash::Hash for CacheKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.normalized_text.hash(state);
        self.provider.hash(state);
        self.model.hash(state);
        self.source_language.hash(state);
        self.target_language.hash(state);
        self.prompt_fingerprint.hash(state);
        self.prompt_options.hash(state);
        self.game_notes.hash(state);
    }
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

    /// The identity of the translation context a similarity match must be
    /// confined to: every component that can change the provider output
    /// except the source text itself.
    pub fn context_fingerprint(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hash_field(&mut hasher, self.provider.as_bytes());
        hash_field(&mut hasher, self.model.as_bytes());
        hash_field(&mut hasher, self.source_language.as_str().as_bytes());
        hash_field(&mut hasher, self.target_language.as_bytes());
        hash_field(&mut hasher, self.game_notes.as_bytes());
        hasher.update(self.prompt_identity.to_le_bytes());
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
    engine: EngineKind,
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
        prompt_identity: prompt_identity(prompt),
        engine,
    }
}

/// Builds a cache key for a plain-text engine (`bergamot`, `google`, `deepl`).
/// These engines translate the recognized text as-is: no prompt, style, or
/// context shapes the output, so the prompt components stay empty.
pub fn plain_cache_key(
    request: &TranslationRequest,
    source_language: Language,
    engine: EngineKind,
    provider: &str,
) -> CacheKey {
    CacheKey {
        normalized_text: normalize_source(request.source_text(), source_language),
        provider: provider.to_owned(),
        model: String::new(),
        source_language,
        target_language: request.context().target_language().to_owned(),
        prompt_fingerprint: String::new(),
        prompt_options: String::new(),
        game_notes: request.context().game_notes().to_owned(),
        prompt_identity: 0,
        engine,
    }
}

/// The identity of the prompt configuration: style plus the context options.
/// Unlike the full prompt fingerprint it does not depend on the translated
/// text, so similarity matching can group entries translated under the same
/// prompt configuration.
fn prompt_identity(prompt: &PromptBuilder) -> u64 {
    let mut hasher = Sha256::new();
    hash_field(&mut hasher, prompt.style().as_str().as_bytes());
    hasher.update((prompt.max_context_lines() as u64).to_le_bytes());
    hasher.update((prompt.min_context_chars() as u64).to_le_bytes());
    let digest = hasher.finalize();
    u64::from_be_bytes(digest[..8].try_into().expect("a digest has 8 bytes"))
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
    entries: HashMap<Arc<CacheKey>, String>,
    order: VecDeque<Arc<CacheKey>>,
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

    /// Inserts an entry and returns the one evicted to make room, if any.
    fn insert(&mut self, key: Arc<CacheKey>, translation: String) -> Option<Arc<CacheKey>> {
        let mut evicted = None;
        if self.entries.contains_key(key.as_ref()) {
            self.touch(key.as_ref());
        } else {
            if self.order.len() >= self.capacity
                && let Some(oldest) = self.order.pop_front()
            {
                self.entries.remove(oldest.as_ref());
                evicted = Some(oldest);
            }
            self.order.push_back(Arc::clone(&key));
        }
        self.entries.insert(key, translation);
        evicted
    }

    fn touch(&mut self, key: &CacheKey) {
        if let Some(position) = self
            .order
            .iter()
            .position(|candidate| candidate.as_ref() == key)
        {
            self.order.remove(position);
        }
        if let Some((existing, _)) = self.entries.get_key_value(key) {
            self.order.push_back(Arc::clone(existing));
        }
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
/// persistent store. Lookups check the hot layer first, then the store. When
/// a fuzzy config is set, an exact miss additionally performs a similarity
/// lookup over the entries of the same translation context.
pub struct TranslationCache {
    hot: HotCache,
    persistent: Option<persistent::PersistentStore>,
    disk_hits: u64,
    fuzzy: FuzzyLookupConfig,
    fuzzy_index: SimilarityIndex,
    fuzzy_hits: u64,
    fuzzy_misses: u64,
    last_fuzzy_similarity: Option<f32>,
}

impl TranslationCache {
    /// Memory-only cache used by tests and by callers that cannot persist.
    /// Similarity lookup is disabled; see [`Self::with_fuzzy_lookup`].
    pub fn new(capacity: usize) -> Self {
        Self {
            hot: HotCache::new(capacity),
            persistent: None,
            disk_hits: 0,
            fuzzy: FuzzyLookupConfig::disabled(),
            fuzzy_index: SimilarityIndex::default(),
            fuzzy_hits: 0,
            fuzzy_misses: 0,
            last_fuzzy_similarity: None,
        }
    }

    /// Opens or creates the persistent journal. Failures degrade to a
    /// memory-only cache and are exposed through [`Self::persistence_error`].
    pub fn open(path: impl AsRef<Path>, config: PersistentCacheConfig) -> Self {
        let config = config.normalized();
        let store = persistent::PersistentStore::open(path.as_ref().to_path_buf(), config);
        let mut cache = Self {
            hot: HotCache::new(config.hot_capacity),
            persistent: Some(store),
            disk_hits: 0,
            fuzzy: FuzzyLookupConfig::disabled(),
            fuzzy_index: SimilarityIndex::default(),
            fuzzy_hits: 0,
            fuzzy_misses: 0,
            last_fuzzy_similarity: None,
        };
        cache.rebuild_index();
        cache
    }

    /// Enables similarity-based lookups with `config`. Exact matching is
    /// unchanged; without this the cache stays exact-only.
    pub fn with_fuzzy_lookup(mut self, config: FuzzyLookupConfig) -> Self {
        self.fuzzy = config;
        self
    }

    /// Rebuilds the similarity index from the persistent store's live
    /// entries. Best-effort: an unreadable store leaves an empty index, which
    /// only disables similarity lookup, never exact matching.
    fn rebuild_index(&mut self) {
        let Some(store) = &self.persistent else {
            return;
        };
        let mut entries = 0usize;
        store.for_each_entry(&mut |key| {
            self.fuzzy_index.insert(Arc::new(key.clone()));
            entries += 1;
        });
        tracing::debug!(entries, "rebuilt the translation cache similarity index");
    }

    pub fn lookup(&mut self, key: &CacheKey) -> Option<&str> {
        self.lookup_at(key, epoch_ms())
    }

    /// Exact-only lookup: no similarity scan. Used by tests that need to
    /// distinguish a pruned entry from a fuzzy match to a survivor.
    pub fn lookup_exact(&mut self, key: &CacheKey) -> Option<&str> {
        self.lookup_exact_at(key, epoch_ms())
    }

    /// Lookup with an explicit recency timestamp. The timestamp is persisted
    /// with the entry so eviction order survives a reload.
    pub fn lookup_at(&mut self, key: &CacheKey, last_used_ms: u64) -> Option<&str> {
        if self.lookup_exact_at(key, last_used_ms).is_some() {
            return self.hot.peek(key);
        }
        self.fuzzy_lookup_at(key, last_used_ms)
    }

    /// Looks up the first configured engine identity with an exact hit, then
    /// the first with a similarity hit. Exact hits always beat similarity
    /// hits, even when the exact entry belongs to a later engine.
    pub fn lookup_chain(&mut self, keys: &[CacheKey]) -> Option<(usize, String)> {
        self.lookup_chain_at(keys, epoch_ms())
    }

    /// Chain lookup with an explicit recency timestamp for deterministic tests.
    pub fn lookup_chain_at(
        &mut self,
        keys: &[CacheKey],
        last_used_ms: u64,
    ) -> Option<(usize, String)> {
        for (index, key) in keys.iter().enumerate() {
            if self
                .lookup_exact_at(key, last_used_ms)
                .is_some_and(|translation| {
                    text_matches_target_language(translation, &key.target_language)
                })
            {
                return self
                    .hot
                    .peek(key)
                    .map(|translation| (index, translation.to_owned()));
            }
        }
        for (index, key) in keys.iter().enumerate() {
            if let Some(translation) = self.fuzzy_lookup_at(key, last_used_ms)
                && text_matches_target_language(translation, &key.target_language)
            {
                return Some((index, translation.to_owned()));
            }
        }
        None
    }

    fn lookup_exact_at(&mut self, key: &CacheKey, last_used_ms: u64) -> Option<&str> {
        if self.hot.peek(key).is_some() {
            return self.hot.get(key);
        }
        if let Some(translation) = self
            .persistent
            .as_mut()
            .and_then(|store| store.lookup(key, last_used_ms))
        {
            self.disk_hits += 1;
            let _ = self.hot.insert(Arc::new(key.clone()), translation);
            return self.hot.peek(key);
        }
        None
    }

    /// The similarity fallback for an exact miss: scan the context's entries,
    /// then fetch the best candidate through the exact path so it is promoted
    /// and its recency refreshed like any direct hit.
    fn fuzzy_lookup_at(&mut self, key: &CacheKey, last_used_ms: u64) -> Option<&str> {
        if !self.fuzzy.is_usable() {
            return None;
        }
        match self.fuzzy_index.best_match(key, &self.fuzzy) {
            BestMatch::Guarded => None,
            BestMatch::Miss => {
                self.fuzzy_misses += 1;
                None
            }
            BestMatch::Hit(candidate, score) => {
                if self.fetch_exact(&candidate, last_used_ms) {
                    self.fuzzy_hits += 1;
                    self.last_fuzzy_similarity = Some(score);
                    self.hot.peek(&candidate)
                } else {
                    // The index lagged reality (an eviction it did not see);
                    // drop the stale entry and count a miss.
                    self.fuzzy_index.remove(&candidate.fingerprint());
                    self.fuzzy_misses += 1;
                    None
                }
            }
        }
    }

    /// Exact fetch of an entry the similarity index found.
    fn fetch_exact(&mut self, key: &CacheKey, last_used_ms: u64) -> bool {
        if self.hot.peek(key).is_some() {
            let _ = self.hot.get(key);
            return true;
        }
        if let Some(translation) = self
            .persistent
            .as_mut()
            .and_then(|store| store.lookup(key, last_used_ms))
        {
            self.disk_hits += 1;
            let _ = self.hot.insert(Arc::new(key.clone()), translation);
            return true;
        }
        false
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
        let shared = Arc::new(key);
        self.fuzzy_index.insert(Arc::clone(&shared));
        if let Some(evicted) = self.hot.insert(Arc::clone(&shared), translation.clone())
            && self.persistent.is_none()
        {
            // Without persistence, a hot eviction removes the entry entirely.
            self.fuzzy_index.remove(&evicted.fingerprint());
        }
        if let Some(store) = &mut self.persistent {
            let (stored, evicted) = store.store(&shared, &translation, last_used_ms);
            if stored && !evicted.is_empty() {
                let victims: HashSet<[u8; 32]> = evicted.into_iter().collect();
                self.fuzzy_index.remove_many(&victims);
            }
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
        self.fuzzy_index.clear();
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

    /// How many lookups were served through the similarity layer.
    pub fn fuzzy_hits(&self) -> u64 {
        self.fuzzy_hits
    }

    /// How many lookups passed the similarity guards but found nothing above
    /// the threshold. Guarded-out texts are not counted.
    pub fn fuzzy_misses(&self) -> u64 {
        self.fuzzy_misses
    }

    /// The exact similarity score of the most recent similarity hit.
    pub fn last_fuzzy_similarity(&self) -> Option<f32> {
        self.last_fuzzy_similarity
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

#[cfg(test)]
mod tests {
    use overglot_core::Language;

    use super::*;

    fn key(text: &str) -> CacheKey {
        CacheKey {
            normalized_text: text.into(),
            provider: "deepseek".into(),
            model: "deepseek-flash".into(),
            source_language: Language::Ja,
            target_language: "ru".into(),
            prompt_fingerprint: "abc".into(),
            prompt_options: "3:20".into(),
            game_notes: String::new(),
            prompt_identity: 0,
            engine: EngineKind::OpenAi,
        }
    }

    #[test]
    fn cache_key_context_fingerprint_ignores_only_the_source_text() {
        let base = key("こんにちは");
        let same_context = key("違うテキスト");
        let mut changed_provider = key("こんにちは");
        changed_provider.provider = "openai:https://example.test".into();
        let mut changed_notes = key("こんにちは");
        changed_notes.game_notes = "メモ".into();
        let mut changed_prompt = key("こんにちは");
        changed_prompt.prompt_identity = 7;

        assert_eq!(
            base.context_fingerprint(),
            same_context.context_fingerprint(),
            "the source text is not part of the context"
        );
        assert_ne!(
            base.context_fingerprint(),
            changed_provider.context_fingerprint()
        );
        assert_ne!(
            base.context_fingerprint(),
            changed_notes.context_fingerprint()
        );
        assert_ne!(
            base.context_fingerprint(),
            changed_prompt.context_fingerprint()
        );
        assert_ne!(
            base.fingerprint(),
            same_context.fingerprint(),
            "the full fingerprint still covers the source text"
        );
        // The prompt identity is not part of equality: entries stored before
        // the field existed compare equal to freshly built keys.
        let mut legacy = base.clone();
        legacy.prompt_identity = 0;
        assert_eq!(base, legacy);
    }
}
