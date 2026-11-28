# Design

## Context

The translation cache is a two-tier structure in `crates/overglot-translation/src/cache/`:
a bounded LRU hot layer (`HotCache`) backed by a bounded `redb` persistent store
(`cache/persistent.rs`). Lookups are exact matches on `CacheKey`, whose fields
are the normalized source text plus every context component (provider, model,
languages, prompt fingerprint, prompt options, game notes). Style is covered by
the prompt fingerprint.

The production read path is `PipelineState` (`crates/overglot-app/src/pipeline/state.rs`),
which owns the cache, builds a key with `cache_key(...)`, and calls
`cache.lookup(&key)` in two places (`request_translation`, `pump_translations`).
`TranslationEngine::translate` performs the same lookup pattern but is not wired
into the production pipeline. Diagnostics follow the `disk_hits` counter
pattern: the cache exposes a counter, the pipeline compares it before/after a
lookup and copies the delta into `Diagnostics` (`pipeline/state.rs`).

The persistent store already scans and decodes every entry at startup
(`load_recency`), prunes the store to its entry limit, and reports failures as
a soft error — none of this blocks startup. A similarity index can piggyback
on that machinery without any store-format change.

## Goals / Non-Goals

**Goals:**

- Serve cached translations for near-duplicate OCR re-readings of a
  previously translated line, without a provider call, under the identical
  translation context.
- Keep exact semantics byte-for-byte: `lookup` results for exact hits, miss
  fallthrough to the provider, and all existing tests unchanged in behavior.
- Keep the index derivable from existing cache contents (no store migration),
  rebuilt at startup, and never a blocker.

**Non-Goals:**

- No settings-UI or `app-settings` surface for the guard values in this change
  (the proposal modifies only the `translation` capability); guards are
  code-level configuration with defaults.
- No change to provider requests, streaming, style handling, or the
  OCR-side jitter/truncation suppression (which uses its own edit-distance
  similarity in `pipeline/heuristics.rs`).
- No offline NMT engines or confidence-gated provider retry.

## Decisions

### D1: Metric — character trigram containment of the recognized text in the cached entry

Similarity between the recognized text `Q` and a cached source `E` is
`|trigrams(Q) ∩ trigrams(E)| / |trigrams(Q)|`, computed over the *normalized*
source text (the same normalization the exact key uses: NFKC, whitespace
collapsed or stripped per language). Trigram size is fixed at 3 characters.

- Containment direction matters. Containment of `Q` in `E` (not `E` in `Q`)
  prevents a long cached line from trivially matching a short fragment: since
  `|Q ∩ E| ≤ |E|`, an entry shorter than `threshold × |Q|` can never match.
  OCR near-duplicates are usually the same line re-read with a few character
  substitutions or a slightly shorter reading, which containment tolerates.
- Trigrams (not whole words) tolerate single-character OCR substitutions: one
  wrong character corrupts at most 3 of ~|Q| trigrams.
- Alternatives considered: the pipeline's existing edit-distance similarity
  (`heuristics.rs`) — O(n·m) per pair and not suited to scanning thousands of
  entries; Jaccard — symmetric, but penalizes the common "new reading is a
  strict subset" case harder than containment does.

### D2: Guards and configuration

```rust
pub struct FuzzyLookupConfig {
    pub enabled: bool,      // default true
    pub min_chars: usize,   // default 20 — minimum normalized source length
    pub min_ngrams: usize,  // default 10 — minimum distinct query trigrams
    pub threshold: f32,     // default 0.85 — minimum containment
}
```

- Defaults follow the proposal (threshold 0.85, minimum length 20). The
  minimum distinct trigram count is new (the proposal leaves it open): below
  ~10 distinct trigrams, accidental 0.85 containment becomes plausible enough
  that false positives outweigh saved provider calls — mostly repetitive
  interjections that length alone does not filter.
- Guards are evaluated on the query only, before any scan: length, then
  distinct trigram count. A guarded-out text is never matched fuzzily and does
  not count as a fuzzy miss (see D6).
- Configuration lives in `overglot-translation` next to the cache. The runtime
  constructs the cache with `FuzzyLookupConfig::default()`. Exposing the values
  in the settings file would ripple into the `app-settings` capability and UI,
  which the proposal does not include; the config struct keeps them adjustable
  at the construction site.

### D3: In-memory similarity index grouped by context

The index is a plain in-memory structure inside `TranslationCache`:

```rust
struct SimilarityIndex {
    contexts: HashMap<[u8; 32], Vec<IndexEntry>>, // context fingerprint -> entries
}
struct IndexEntry {
    key: Arc<CacheKey>,   // full key; normalized_text drives matching
    sketch: NGramSketch,  // 256-bit trigram sketch; `len` is the distinct count
}
```

- The context fingerprint covers every key component that can change the
  provider output except the source text: provider, model, languages, game
  notes, and the prompt *configuration* (style plus context options). It
  cannot reuse the existing `prompt_fingerprint`, which hashes the full
  message list and therefore includes the source text — that would make every
  distinct text its own context. Instead `CacheKey` gains a `prompt_identity`
  (a 64-bit hash of style and prompt options, set by `cache_key`), which is
  deliberately excluded from `PartialEq`/`Hash`/`fingerprint()` so exact
  matching and every stored fingerprint stay byte-identical, and is
  serialized with `#[serde(default)]` so store records written before the
  field existed keep loading (they carry identity zero, stay exact-only, and
  become fuzzily reachable again once re-stored). No store version bump and
  no data conversion: this is why the proposal could expect no migration.
- Buckets are per-context, so a fuzzy scan never touches another context's
  entries — the context-confinement requirement is structural, not enforced
  per comparison.
- Per-entry precomputed data makes a scan cheap. Scan order per candidate:
  integer pre-filter `ngrams(E) ≥ threshold × ngrams(Q)` (containment cannot
  exceed `|E|/|Q|`), then a 256-bit sketch containment (one bit per hashed
  trigram — a collision-sensitive approximation, so it gates with a small
  safety margin), and only for survivors the exact trigram-set containment
  built on the fly from `normalized_text`. For a 20k-entry bucket the scan is
  a few hundred microseconds instead of rebuilding ~20k n-gram sets per
  lookup.
- Best candidate wins with strict improvement (`>`), i.e. first-found-best in
  insertion order on ties; deterministic within a process, which is all the
  cache promises.
- Alternatives considered: storing full per-entry trigram `HashSet<u64>`s
  (~0.5 KB/entry × 20k and a slower probe-per-entry scan) — rejected on memory
  and scan cost; rebuilding trigrams per scan — rejected: every exact miss
  would pay O(store size × line length); an external fuzzy-search crate —
  rejected: the metric and guards are specific, and the dependency would not
  model containment; reusing `prompt_fingerprint` for bucketing — rejected
  above (text-dependent).

### D4: Integration — the fallback lives inside `TranslationCache::lookup_at`

`lookup_at` becomes: exact hit (unchanged) → if a fuzzy config is present and
guards pass, scan the context bucket → on a match, fetch the candidate with
the existing exact path (`lookup_at` on the candidate's full key, which
promotes it into the hot layer and refreshes its recency, and increments
`disk_hits` if it came from the store) → serve.

- The cache owns the behavior once; both pipeline call sites and
  `TranslationEngine::translate` inherit it through the same `lookup` calls.
  `engine.rs` needs no change — the proposal listed it defensively.
- `TranslationCache::new` (used by every existing test) keeps exact-only
  semantics by default; `with_fuzzy_lookup(config)` opts in, and the runtime
  uses it for both the persistent and the memory-only construction paths so
  behavior does not depend on cache availability.
- A fuzzy hit is a cache hit: the pipeline's `cache_hits` (and, when the fetch
  reaches the store, `disk_cache_hits`) counters increment as for any served
  translation. Fuzzy-specific counters are additional, not a replacement.

### D5: Index lifecycle mirrors the cache lifecycle

- **Insert** on `store_at` (one `Arc<CacheKey>` shared between the hot insert
  and the index; overwriting an existing key is a no-op for the index since
  the source text cannot change for the same key).
- **Remove** on true eviction, with the entry's fingerprint as the handle:
  the persistent prune returns its victims (`prune_if_needed` already computes
  them) and the cache unindexes them; in memory-only mode a hot-layer eviction
  is a true eviction, so `HotCache::insert` reports its evicted key and the
  cache unindexes it; with persistence present, hot eviction is only a demotion
  (the entry stays reachable through the store) and must *not* unindex;
  `clear()` empties the index.
- **Rebuild** at open: the persistent store already decodes every live record
  once at startup; the store exposes a one-shot enumeration of live
  `(fingerprint, CacheKey)` pairs after its load-and-prune sequence, and the
  cache builds the index from it. No second scan of the database is needed.
- **Fault tolerance**: the index is a pure acceleration structure over data
  that lives in the hot layer and the store. Any failure to build or scan it
  degrades to an exact-only cache (logged, like `persistence_error`), never a
  startup or translation failure.

### D6: Diagnostics

The cache gains counters following the `disk_hits` pattern:
`fuzzy_hits()`, `fuzzy_misses()`, `last_fuzzy_similarity()` (the containment
score of the most recent hit). `PipelineDiagnostics` gains `fuzzy_cache_hits`,
`fuzzy_cache_misses`, and `last_fuzzy_similarity`, copied by delta at the two
lookup sites exactly like `disk_cache_hits`.

- A miss is counted when the fuzzy lookup actually ran — guards passed, no
  entry reached the threshold. Guarded-out texts (short or n-gram-poor) never
  enter the similarity layer and are not counted; otherwise short interjections
  would dominate the miss counter and make it useless.

## Risks / Trade-offs

- [A fuzzy hit serves a stale or wrong entry] → the threshold (0.85) plus the
  length and n-gram guards make accidental containment of unrelated lines
  unlikely; matching is structurally confined to one context; the metric is
  asymmetric so fragments cannot match long entries. The miss counter and the
  last-hit similarity make mis-gives observable.
- [Scan cost on every exact miss] → bounded by the per-context bucket, and the
  count pre-filter plus the 256-bit sketch reduce it to integer ops for
  non-candidates; the exact check runs only for survivors.
- [Index memory grows with the store] → per entry it is one `Arc<CacheKey>`
  (the cache must know the full key to fetch the translation), one count, and
  32 bytes of sketch; the store remains the only persistent copy.
- [Stale index entries after a crash mid-prune] → impossible: prune commits
  atomically in `redb` and the index is rebuilt from the committed state at
  startup; within a session, prune victims and hot evictions are unindexed
  eagerly, and a fuzzy candidate whose exact fetch fails is treated as a miss.
- [Behavioral surprise in existing tests] → none by construction: fuzzy is
  opt-in at the cache level, `new()` stays exact-only, and no existing test
  constructs the cache with the fuzzy config.

## Migration Plan

No store-format change: the index is derivable from existing `redb` records,
so existing caches keep working as-is. Rollback is trivial — construct the
cache without `with_fuzzy_lookup` and behavior is exactly today's.

## Open Questions

None.
