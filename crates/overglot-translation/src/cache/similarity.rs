//! Character n-gram similarity for the translation cache.
//!
//! The similarity between a recognized text and a cached source is the
//! containment of the recognized text's character trigrams in the cached
//! source's: `|trigrams(Q) ∩ trigrams(E)| / |trigrams(Q)|`. Containment of the
//! query in the entry (and not the other way around) keeps a long cached line
//! from trivially matching a short fragment, since the intersection can never
//! exceed the entry's n-gram count.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use super::CacheKey;

/// Character n-gram size used for similarity matching.
pub(crate) const NGRAM_SIZE: usize = 3;

/// Guards and threshold for similarity-based cache lookups.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FuzzyLookupConfig {
    pub enabled: bool,
    /// Minimum normalized source length, in characters. Shorter texts keep
    /// exact-only semantics.
    pub min_chars: usize,
    /// Minimum number of distinct character n-grams in the recognized text.
    /// Repetitive texts below this count keep exact-only semantics.
    pub min_ngrams: usize,
    /// Minimum containment similarity for a fuzzy match, in `0.0..=1.0`.
    pub threshold: f32,
}

impl Default for FuzzyLookupConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            min_chars: 20,
            min_ngrams: 10,
            threshold: 0.85,
        }
    }
}

impl FuzzyLookupConfig {
    /// A config that disables similarity lookup entirely.
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            ..Self::default()
        }
    }

    /// Whether similarity lookups may run at all: enabled, with a sane
    /// threshold.
    pub(crate) fn is_usable(&self) -> bool {
        self.enabled && self.threshold > 0.0 && self.threshold <= 1.0
    }
}

/// One 2048-bit sketch of the n-grams of a text, with its distinct n-gram
/// count. Hash collisions make the sketch containment only approximate, so
/// scans use it as a pre-filter with a safety margin (`SKETCH_MARGIN`) and
/// let the exact containment decide. The sketch must stay wide enough for a
/// full subtitle line: 256 bits undercounted long lines badly enough to
/// reject near-duplicates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct NGramSketch {
    bits: [u64; 32],
    pub(crate) len: usize,
}

/// How far the sketch containment may fall below the threshold before an
/// entry is skipped. Absorbs containment lost to hash collisions; the exact
/// check that follows is authoritative.
pub(crate) const SKETCH_MARGIN: f32 = 0.05;

impl NGramSketch {
    pub(crate) fn of(text: &str, ngram_size: usize) -> Self {
        let mut set = HashSet::new();
        for ngram in ngrams(text, ngram_size) {
            set.insert(hash_ngram(ngram.as_bytes()));
        }
        let mut sketch = Self {
            bits: [0; 32],
            len: set.len(),
        };
        for hash in &set {
            let index = (hash % 2048) as usize;
            sketch.bits[index / 64] |= 1 << (index % 64);
        }
        sketch
    }

    /// Containment of `self` in `other`: the share of this sketch's set bits
    /// that `other` also has. Close to the exact containment, but collisions
    /// can move it either way.
    pub(crate) fn containment_in(&self, other: &Self) -> f32 {
        if self.len == 0 {
            return 0.0;
        }
        let shared: u64 = self
            .bits
            .iter()
            .zip(other.bits)
            .map(|(&left, right)| left & right)
            .map(|word| word.count_ones() as u64)
            .sum();
        shared as f32 / self.len as f32
    }

    /// Whether `other` could still reach `threshold` given the sketch: since
    /// the intersection cannot exceed the smaller n-gram count, an entry with
    /// too few n-grams is skipped without any bit arithmetic.
    pub(crate) fn can_reach(&self, other: &Self, threshold: f32) -> bool {
        (other.len as f32) >= threshold * self.len as f32
    }
}

/// Character n-grams of a text as owned strings. Texts shorter than the
/// n-gram size have none.
pub(crate) fn ngrams(text: &str, ngram_size: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if ngram_size == 0 || chars.len() < ngram_size {
        return Vec::new();
    }
    let count = chars.len() - ngram_size + 1;
    let mut result = Vec::with_capacity(count);
    for window in chars.windows(ngram_size) {
        result.push(window.iter().collect());
    }
    result
}

/// Containment of the query's distinct trigram set in the entry's, computed
/// exactly from both texts.
pub(crate) fn containment(query: &str, entry: &str, ngram_size: usize) -> f32 {
    let query: HashSet<String> = ngrams(query, ngram_size).into_iter().collect();
    if query.is_empty() {
        return 0.0;
    }
    let entry: HashSet<String> = ngrams(entry, ngram_size).into_iter().collect();
    let shared = query.intersection(&entry).count();
    shared as f32 / query.len() as f32
}

/// FNV-1a 64-bit followed by a splitmix64 finalizer. FNV alone is not enough:
/// its low bits only ever mix low input bits, so for CJK text — whose UTF-8
/// trigrams share constant high bytes — `hash % 2048` collapses and the sketch
/// stops tracking the exact containment. The finalizer avalanches every bit.
/// The index is rebuilt per process, so a stable hash across runs is not
/// needed — only speed and simplicity.
pub(crate) fn hash_ngram(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash ^= hash >> 30;
    hash = hash.wrapping_mul(0xbf58_479d_2495_3c2d);
    hash ^= hash >> 27;
    hash = hash.wrapping_mul(0x94d0_49bb_1331_11eb);
    hash ^= hash >> 31;
    hash
}

/// One searchable cache entry: the full key (its source text drives matching)
/// plus precomputed sketch data.
#[derive(Clone, Debug)]
struct IndexEntry {
    key: Arc<CacheKey>,
    fingerprint: [u8; 32],
    sketch: NGramSketch,
}

/// In-memory similarity index over live cache entries, grouped by context
/// fingerprint so a scan never touches another context's entries.
#[derive(Default)]
pub(crate) struct SimilarityIndex {
    contexts: HashMap<[u8; 32], Vec<IndexEntry>>,
    /// Key fingerprint to context fingerprint, for removal and membership.
    locations: HashMap<[u8; 32], [u8; 32]>,
}

impl SimilarityIndex {
    /// Indexes an entry. Inserting a key that is already indexed is a no-op:
    /// the source text cannot change for the same key.
    pub(crate) fn insert(&mut self, key: Arc<CacheKey>) {
        let fingerprint = key.fingerprint();
        if self.locations.contains_key(&fingerprint) {
            return;
        }
        let sketch = NGramSketch::of(&key.normalized_text, NGRAM_SIZE);
        let context = key.context_fingerprint();
        self.contexts.entry(context).or_default().push(IndexEntry {
            key,
            fingerprint,
            sketch,
        });
        self.locations.insert(fingerprint, context);
    }

    /// Stops indexing the entry with this fingerprint.
    pub(crate) fn remove(&mut self, fingerprint: &[u8; 32]) {
        let Some(context) = self.locations.remove(fingerprint) else {
            return;
        };
        if let Some(bucket) = self.contexts.get_mut(&context) {
            bucket.retain(|entry| entry.fingerprint != *fingerprint);
            if bucket.is_empty() {
                self.contexts.remove(&context);
            }
        }
    }

    /// Stops indexing every fingerprint in `victims`, in one pass per
    /// affected context bucket.
    pub(crate) fn remove_many(&mut self, victims: &HashSet<[u8; 32]>) {
        if victims.is_empty() {
            return;
        }
        let mut by_context: HashMap<[u8; 32], Vec<[u8; 32]>> = HashMap::new();
        for fingerprint in victims {
            if let Some(context) = self.locations.remove(fingerprint) {
                by_context.entry(context).or_default().push(*fingerprint);
            }
        }
        for (context, fingerprints) in by_context {
            let victim: HashSet<[u8; 32]> = fingerprints.into_iter().collect();
            if let Some(bucket) = self.contexts.get_mut(&context) {
                bucket.retain(|entry| !victim.contains(&entry.fingerprint));
                if bucket.is_empty() {
                    self.contexts.remove(&context);
                }
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        self.contexts.clear();
        self.locations.clear();
    }

    /// The closest cached entry to `query` under its identical context.
    /// Equally close candidates keep the first found, which keeps the result
    /// deterministic for a given index state.
    pub(crate) fn best_match(&self, query: &CacheKey, config: &FuzzyLookupConfig) -> BestMatch {
        if !config.is_usable() || query.normalized_text.chars().count() < config.min_chars {
            return BestMatch::Guarded;
        }
        let query_sketch = NGramSketch::of(&query.normalized_text, NGRAM_SIZE);
        if query_sketch.len < config.min_ngrams {
            return BestMatch::Guarded;
        }
        let Some(bucket) = self.contexts.get(&query.context_fingerprint()) else {
            return BestMatch::Miss;
        };
        let mut best: Option<(&IndexEntry, f32)> = None;
        for entry in bucket {
            if !query_sketch.can_reach(&entry.sketch, config.threshold) {
                continue;
            }
            if query_sketch.containment_in(&entry.sketch) + SKETCH_MARGIN < config.threshold {
                continue;
            }
            let exact = containment(
                &query.normalized_text,
                &entry.key.normalized_text,
                NGRAM_SIZE,
            );
            if exact < config.threshold {
                continue;
            }
            if best.is_none_or(|(_, score)| exact > score) {
                best = Some((entry, exact));
            }
        }
        best.map_or(BestMatch::Miss, |(entry, score)| {
            BestMatch::Hit(Arc::clone(&entry.key), score)
        })
    }
}

/// The result of a similarity scan.
#[derive(Debug)]
pub(crate) enum BestMatch {
    /// The guards held the query back; no scan ran and it is not a miss.
    Guarded,
    /// The scan ran and nothing reached the threshold.
    Miss,
    /// The best entry and its exact containment score.
    Hit(Arc<CacheKey>, f32),
}

#[cfg(test)]
mod tests {
    use overglot_core::Language;

    use super::*;

    fn sketch(text: &str) -> NGramSketch {
        NGramSketch::of(text, 3)
    }

    #[test]
    fn cjk_and_latin_texts_produce_trigrams() {
        let japanese = ngrams("こんにちは世界", 3);
        assert_eq!(japanese.len(), 5);
        assert_eq!(japanese[0], "こんに");
        assert_eq!(japanese[2], "にちは");

        let latin = ngrams("hello world", 3);
        assert_eq!(latin.len(), 9);
        assert_eq!(latin[0], "hel");
        assert_eq!(latin[4], "o w");
    }

    #[test]
    fn short_texts_have_no_ngrams() {
        assert!(ngrams("こん", 3).is_empty());
        assert!(ngrams("", 3).is_empty());
    }

    #[test]
    fn the_sketch_tracks_the_exact_containment() {
        let query = "こんにちは、今日はいい天気ですね";
        let entry = "こんにちは、今日はいい天気ですね";
        let near = "こんにちは、今日はいい天気で吧ね";
        let unrelated = "泥棒に入られて財布を盗まれてしまいました";
        for entry in [entry, near, unrelated] {
            let sketch_containment = sketch(query).containment_in(&sketch(entry));
            let exact = containment(query, entry, 3);
            assert!(
                sketch_containment >= exact - SKETCH_MARGIN,
                "sketch {sketch_containment} must not undercount exact {exact} by more than the margin for {entry}"
            );
        }
        assert!(
            sketch(query).containment_in(&sketch(entry)) > 0.9,
            "identical texts stay close in the sketch"
        );
    }

    #[test]
    fn long_near_duplicate_english_lines_stay_above_threshold() {
        let first = "Alyth Thank you... but before you go. please take these coins -- in payment for all you've done sofar. And as promised, here's the key to the sewer gate. Be careful down there - there's bound to be worse things than sewer rats in those tunnels.";
        let second = "Alyth Thank you... but before you go, please take these coins -- in payment for all you've done so far. And as promised, here's the key to the sewer gate. Be careful down there - there's bound to be worse things than sewer rats in those tunnels.";
        let query = sketch(second);
        let entry = sketch(first);
        let exact = containment(second, first, 3);
        assert!(exact >= 0.85);
        assert!(query.containment_in(&entry) + SKETCH_MARGIN >= 0.85);
    }

    #[test]
    fn near_duplicates_score_high_and_unrelated_text_does_not() {
        let query = "魔王を倒すために旅に出た少年がいた";
        let near = "魔王を倒すために旅に出た少年がいまる";
        let unrelated = "驿站の馬はみな疲れてしまって進めなかった";
        assert!(containment(query, near, 3) >= 0.85);
        assert!(containment(query, unrelated, 3) < 0.85);
    }

    #[test]
    fn containment_is_asymmetric_by_design() {
        // A partial re-read of a cached line matches (guards keep very short
        // queries out of fuzzy lookups), while a short entry can never
        // contain a long query — the count pre-filter rejects it.
        let fragment = "魔王を倒すために旅に出た";
        let full_line = "魔王を倒すために旅に出た少年がいた。そして彼は世界を救ったのである";
        assert!(containment(fragment, full_line, 3) > 0.9);
        assert!(containment(full_line, fragment, 3) < 0.85);
    }

    #[test]
    fn empty_queries_have_no_containment() {
        assert_eq!(containment("", "こんにちは", 3), 0.0);
        assert_eq!(sketch("").containment_in(&sketch("こんにちは")), 0.0);
    }

    #[test]
    fn the_count_pre_filter_rejects_short_entries() {
        let query = sketch("こんにちは、今日はいい天気ですね");
        let short = sketch("こんちは");
        assert!(!query.can_reach(&short, 0.85));
        assert!(query.can_reach(&sketch(query_len_peer()), 0.85));
    }

    fn query_len_peer() -> &'static str {
        "こんにちは、今日はいい天気ですね。でも明日はどうなるでしょうか"
    }

    #[test]
    fn the_config_defaults_match_the_design() {
        let config = FuzzyLookupConfig::default();
        assert!(config.enabled);
        assert_eq!(config.min_chars, 20);
        assert_eq!(config.min_ngrams, 10);
        assert!((config.threshold - 0.85).abs() < f32::EPSILON);
        assert!(!FuzzyLookupConfig::disabled().enabled);
    }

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
            prompt_identity: 42,
            engine: overglot_core::EngineKind::OpenAi,
        }
    }

    const BASE: &str = "今日はとても良い天気なので公園で弁当を食べることにしました";

    #[test]
    fn the_index_finds_a_near_duplicate_under_the_same_context() {
        let mut index = SimilarityIndex::default();
        index.insert(Arc::new(key(BASE)));
        let mut query = key("今日はとても良い天気なので公園で巾当を食べることにしました");
        assert_eq!(query.context_fingerprint(), key(BASE).context_fingerprint());
        let config = FuzzyLookupConfig::default();
        match index.best_match(&query, &config) {
            BestMatch::Hit(candidate, score) => {
                assert_eq!(candidate.normalized_text, BASE);
                assert!(score >= config.threshold);
            }
            other => panic!("expected a hit, got {other:?}"),
        }

        // A different context component must hide the entry even for
        // identical text, and the scan still runs (so it is a miss).
        query.provider = "openai:https://example.test".into();
        assert!(matches!(index.best_match(&query, &config), BestMatch::Miss));

        // A different prompt configuration (e.g. another style) is a
        // different context as well.
        let mut other_prompt = key(BASE);
        other_prompt.prompt_identity = 43;
        assert!(matches!(
            index.best_match(&other_prompt, &config),
            BestMatch::Miss
        ));
    }

    #[test]
    fn the_index_prefers_the_closest_entry() {
        let near_text = "今日はとても良い天気なので公園で巾当を食べることにしました";
        let mut index = SimilarityIndex::default();
        index.insert(Arc::new(key(BASE)));
        index.insert(Arc::new(key(near_text)));

        // The query is identical to the near entry and a one-character
        // variant of the exact-text entry; the identical one must win.
        let query = key(near_text);
        let config = FuzzyLookupConfig::default();
        let BestMatch::Hit(best, score) = index.best_match(&query, &config) else {
            panic!("expected a hit");
        };
        assert_eq!(best.normalized_text, near_text);
        assert!((score - 1.0).abs() < 1e-6);
        let again = index.best_match(&query, &config);
        let BestMatch::Hit(best_again, _) = again else {
            panic!("expected a hit");
        };
        assert_eq!(best_again.fingerprint(), best.fingerprint());
    }

    #[test]
    fn the_index_respects_the_guards() {
        let mut index = SimilarityIndex::default();
        index.insert(Arc::new(key(BASE)));
        let config = FuzzyLookupConfig::default();

        // Too short, even though a near entry exists.
        assert!(matches!(
            index.best_match(&key("こんにちは"), &config),
            BestMatch::Guarded
        ));

        // Long enough but too repetitive: one distinct trigram.
        let repetitive = key("あ".repeat(24).as_str());
        assert!(matches!(
            index.best_match(&repetitive, &config),
            BestMatch::Guarded
        ));

        // A disabled config never matches.
        assert!(matches!(
            index.best_match(&key(BASE), &FuzzyLookupConfig::disabled()),
            BestMatch::Guarded
        ));
    }

    #[test]
    fn below_threshold_entries_are_not_matched() {
        let mut index = SimilarityIndex::default();
        index.insert(Arc::new(key("驿站の馬はみな疲れてしまって進めなかった")));
        assert!(matches!(
            index.best_match(&key(BASE), &FuzzyLookupConfig::default()),
            BestMatch::Miss
        ));
    }

    #[test]
    fn removed_entries_stop_matching() {
        let mut index = SimilarityIndex::default();
        let entry = Arc::new(key(BASE));
        let fingerprint = entry.fingerprint();
        index.insert(entry);
        assert!(matches!(
            index.best_match(&key(BASE), &FuzzyLookupConfig::default()),
            BestMatch::Hit(_, _)
        ));

        index.remove(&fingerprint);
        assert!(matches!(
            index.best_match(&key(BASE), &FuzzyLookupConfig::default()),
            BestMatch::Miss
        ));

        // Removing an unknown fingerprint is harmless.
        index.remove(&[9; 32]);
        index.clear();
        assert!(matches!(
            index.best_match(&key(BASE), &FuzzyLookupConfig::default()),
            BestMatch::Miss
        ));
    }

    #[test]
    fn batch_removal_keeps_survivors() {
        let mut index = SimilarityIndex::default();
        let mut victims = HashSet::new();
        for text in [BASE, "驿站の馬はみな疲れてしまって進めなかった"] {
            let entry = Arc::new(key(text));
            victims.insert(entry.fingerprint());
            index.insert(entry);
        }
        let survivor_text = "旅の途中で不思議な少女に出会った。彼女は名前を名乗らなかった";
        index.insert(Arc::new(key(survivor_text)));

        index.remove_many(&victims);
        let config = FuzzyLookupConfig::default();
        assert!(matches!(
            index.best_match(&key(BASE), &config),
            BestMatch::Miss
        ));
        assert!(matches!(
            index.best_match(
                &key("旅の途中で不思議な少女に出会った。彼女は名前を名乗らなかつた"),
                &config
            ),
            BestMatch::Hit(_, _)
        ));
    }

    #[test]
    fn reinserting_a_known_key_is_a_no_op() {
        let mut index = SimilarityIndex::default();
        let entry = Arc::new(key(BASE));
        index.insert(Arc::clone(&entry));
        index.insert(Arc::clone(&entry));
        let config = FuzzyLookupConfig::default();
        assert!(matches!(
            index.best_match(&key(BASE), &config),
            BestMatch::Hit(_, _)
        ));
        // Exactly one entry is indexed: a removal clears it completely.
        index.remove(&entry.fingerprint());
        assert!(matches!(
            index.best_match(&key(BASE), &config),
            BestMatch::Miss
        ));
    }
}
