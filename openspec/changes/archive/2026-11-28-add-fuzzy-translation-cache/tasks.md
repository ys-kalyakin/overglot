# Tasks

## 1. Similarity primitives (overglot-translation)

- [x] 1.1 Add `cache/similarity.rs` with character trigram extraction over normalized text, FNV-1a hashing into a 256-bit sketch, containment similarity (`|trigrams(Q) ∩ trigrams(E)| / |trigrams(Q)|`), and `FuzzyLookupConfig` with the design defaults (enabled, min_chars 20, min_ngrams 10, threshold 0.85). Verify with unit tests for trigram extraction (CJK and Latin, whitespace handling), the sketch being an upper bound of the exact containment, and `FuzzyLookupConfig` defaults: `cargo test -p overglot-translation similarity`
- [x] 1.2 Add `CacheKey::context_fingerprint()` hashing every field except `normalized_text` (reuse `hash_field`). Verify with unit tests: different context components change the fingerprint, changing only the source text does not: `cargo test -p overglot-translation cache_key`

## 2. Similarity index

- [x] 2.1 Implement `SimilarityIndex` (per-context buckets keyed by `context_fingerprint`, insert, remove by key fingerprint, clear, best-match scan) with the count pre-filter, sketch containment, and exact containment from D3. Verify with unit tests: best candidate selection and tie behavior, threshold enforcement, minimum length and minimum n-gram guards, entries from a different context never match, removed entries stop matching: `cargo test -p overglot-translation similarity`

## 3. Cache integration

- [x] 3.1 Wire the index into `TranslationCache`: `with_fuzzy_lookup(config)`, index insert on `store_at`, unindex on `clear()`, on hot eviction in memory-only mode (`HotCache::insert` reports its victim), and on persistent prune victims; fuzzy fallback in `lookup_at` per D4 with `fuzzy_hits`, `fuzzy_misses`, and `last_fuzzy_similarity` counters plus accessors. Verify with cache tests: near-duplicate under the same context is served, exact hit wins over a similar entry, a miss falls through and counts, a guarded-out (short) text is never served fuzzily and is not counted as a miss, a different-context entry is never served, and `new()` without the fuzzy config keeps exact-only behavior: `cargo test -p overglot-translation --test cache`
- [x] 3.2 Extend the persistent store: one-shot enumeration of live `(fingerprint, CacheKey)` pairs for the startup rebuild, and `prune_if_needed` returning its victims to the cache for unindexing; rebuild the index at `open`. Verify with persistent-cache tests: after reopening a populated store a near-duplicate of a pre-restart entry is served fuzzily, pruned entries stop matching, a corrupt store file still opens memory-only and fuzzy lookups work for newly stored entries: `cargo test -p overglot-translation --test persistent`

## 4. Runtime wiring and pipeline diagnostics

- [x] 4.1 Construct the runtime cache with `with_fuzzy_lookup(FuzzyLookupConfig::default())` on both the persistent and the memory-only paths in `crates/overglot-app/src/runtime/mod.rs`. Verify the app compiles and existing pipeline behavior is unchanged: `cargo test -p overglot-app --test pipeline`
- [x] 4.2 Add `fuzzy_cache_hits`, `fuzzy_cache_misses`, and `last_fuzzy_similarity` to pipeline `Diagnostics` and copy them by delta at both lookup sites in `pipeline/state.rs` (D6). Verify with a pipeline test: a recognized near-duplicate of an already translated line is served without a `Translate` action, `fuzzy_cache_hits` increments with the similarity recorded, a miss on an unguarded line increments `fuzzy_cache_misses`, and a short line neither fuzzy-hits nor counts: `cargo test -p overglot-app --test pipeline fuzzy`

## 5. Documentation and integration checks

- [x] 5.1 Document the fuzzy lookup layer in `docs/translation.md` (similarity metric, guards, context confinement, index lifecycle and fault tolerance, fuzzy-hit fetch counting in `disk_cache_hits`) and add the three counters to the diagnostics list in `docs/pipeline.md`. Verify the docs match the implemented defaults and behavior by rereading them against `cache/similarity.rs` and `Diagnostics`
- [x] 5.2 Run the full workspace checks: `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings`, then `openspec validate add-fuzzy-translation-cache --strict`

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived result.
