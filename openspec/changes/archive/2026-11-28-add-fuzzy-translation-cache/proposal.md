# Proposal

## Why

OCR re-recognizes the same subtitle line with small character-level variations
across sessions, profile switches, and scene re-entries. The translation cache
matches normalized source text exactly, so these near-duplicates miss the cache
and trigger repeated provider calls for lines that were already translated.
The pipeline suppresses jitter within a session, but the cache — the layer
meant to serve repeated lines across sessions — cannot bridge small OCR
differences.

## What Changes

- Add a similarity-based lookup layer on top of the existing translation
  cache. When the exact lookup misses and the recognized text is long enough,
  the cache MAY serve an entry whose character n-gram containment similarity
  reaches a configured threshold (default 0.85) without a provider call.
- Similarity matching is guarded against false positives: texts shorter than a
  configured minimum (default 20 characters) and texts with too few distinct
  n-grams are never matched fuzzily. Short interjections and names keep
  exact-only semantics.
- Fuzzy hits are confined to an identical translation context. Provider
  endpoint, model, languages, prompt, game notes, and style remain part of the
  key; only the source-text match is relaxed.
- Exact hits always win over fuzzy hits. Exact matching behavior is unchanged.
- The similarity index follows the existing cache lifecycle: entries are
  indexed when cached, unindexed on eviction, and rebuildable from the
  persistent store after restart; cache fault tolerance is preserved (an
  unusable index never blocks startup or translating).
- New diagnostics: fuzzy-hit count, fuzzy-miss count, and the best similarity
  score of the most recent hit.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `translation`: the translation cache requirements gain similarity-based
  lookup semantics. When an exact match misses under the current context, a
  bounded similarity match over cached source text of the same context SHALL
  serve the cached translation without a provider call, subject to minimum
  length, minimum n-gram count, and similarity threshold guards, with
  diagnostics for fuzzy hits and misses.

## Impact

- `crates/overglot-translation` (`src/cache/`, `src/engine.rs`): similarity
  lookup on the cache read path and index maintenance on the write path.
- `crates/overglot-app/src/pipeline/`: diagnostics counters wiring.
- Persistent store format: the index is derivable from existing cached
  entries, so no store migration is expected; confirmed during design.
- No changes to provider requests, streaming, or style handling.
- Out of scope: offline NMT engines and confidence-gated provider retry.
