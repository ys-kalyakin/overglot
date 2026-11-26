# Tasks

## 1. Cache Key and Journal Format

- [x] 1.1 Derive `Serialize`/`Deserialize` for `CacheKey`, add a stable SHA-256 fingerprint helper over all key fields, and verify with a `cache_key_round_trip` test that serialized keys deserialize identically and different fields produce different fingerprints (`cargo test -p overglot-translation cache`).
- [x] 1.2 Add the versioned journal record type (`v`, `key`, `translation`, `last_used_ms`) and `PersistentCacheConfig` with the defaults from `design.md` (hot 1,024; 20,000 entries; 32 MiB), and verify serde round-trip plus rejection of an unknown record version with unit tests (`cargo test -p overglot-translation cache`).

## 2. Persistent Store

- [x] 2.1 Add `default_translation_cache_path()` to `crates/overglot-settings/src/paths.rs` resolving `$XDG_CACHE_HOME/overglot/translations.jsonl`, then `~/.cache/overglot/translations.jsonl`, then `None`, and verify XDG, HOME-fallback, empty-value, and no-home cases with path tests (`cargo test -p overglot-settings`).
- [x] 2.2 Implement journal open and replay: owner-only directory/file creation, streaming parse into an offset index, last-record-wins for duplicate keys, truncation of an unusable tail, and memory-only fallback on read errors. Verify with tests for reopen round-trip, corrupt/truncated tail recovery, missing file, unreadable path, and `0700`/`0600` modes on Unix (`cargo test -p overglot-translation persistent`).
- [x] 2.3 Implement append, positional lookup, promotion data, and compaction: update the index on write, refresh `last_used_ms` on hits, trigger compaction at either limit, keep the newest 90% of both limits, and write through a temporary file plus rename. Verify LRU eviction, entry-count pruning, byte-limit pruning, and survival of a failed compaction with unit tests (`cargo test -p overglot-translation cache`).
- [x] 2.4 Integrate the two-tier `TranslationCache` API (`new`, `open`, `lookup(&mut self)`, `store`, `clear`, `flush`, `persistence_error`), including hot-layer eviction that falls back to the journal and a `disk_cache_hits` accessor. Verify hot eviction re-promotes from disk, `clear` removes both layers, and `flush` persists entries across a reopened cache with tests (`cargo test -p overglot-translation cache`).

## 3. Pipeline Integration

- [x] 3.1 Add `Pipeline::with_cache(config, cache)` and keep `Pipeline::new(config)` memory-only; route both lookup sites through the mutable lookup and add `disk_cache_hits` to `Diagnostics`. Verify an existing pipeline test still passes and a new test sees a disk hit after a hot-layer miss.
- [x] 3.2 Change `settings_changed` to clear the cache only when a key-affecting field changes (`provider`, `model`, `target_language`, `game_notes`, `context_lines`, `min_context_chars`). Verify the existing cache-clear test still passes when target language/model/notes change, and add a test that an advance-mode or overlay-only change preserves a cached line.
- [x] 3.3 Flush on `Shutdown` and on `Drop`; verify with a pipeline test that translates a line, drops the pipeline, reopens the same temporary cache, presents the same line and context, and receives zero `PipelineAction::Translate` actions.
- [x] 3.4 Wire the runtime: resolve the cache path in `start_capture`, open the cache, log persistence warnings, and construct the pipeline with `with_cache`. Verify `cargo check -p overglot-app` and the existing runtime fake-pipeline test still pass.

## 4. Engine Consistency

- [x] 4.1 Add `TranslationEngine::with_cache(translator, cache)` while keeping `new` memory-only, and verify with an engine test that a persistent cache entry is returned as `TranslationOutcome::Cached` without invoking the fake translator (`cargo test -p overglot-translation engine`).

## 5. Documentation

- [x] 5.1 Update `docs/translation.md` and `docs/pipeline.md` with the two-tier cache, journal format, limits, LRU/compaction, startup load, settings invalidation scope, and the `disk_cache_hits` diagnostic; verify the described defaults match the constants in code.
- [x] 5.2 Update `README.md`, `docs/usage.md`, and `docs/security.md` with cross-restart behavior, the cache file location and owner-only permissions, the deletion/rollback recipe, and the privacy note that recognized text and translations are stored locally; verify the documented path and commands are accurate.

## 6. Integration Verification

- [x] 6.1 Run `cargo test --workspace` and confirm every package test passes, including the new persistence, recovery, LRU, settings, and cross-restart tests.
- [x] 6.2 Run `cargo check --workspace` and confirm no warnings from the new modules on Rust 1.91.
- [x] 6.3 Verify the bounded-store behavior end to end with an integration test that generates a journal over both limits: startup keeps only the newest entries, stays within 90% headroom, and translation proceeds without blocking.

## Workflow follow-up

- Archive the change after implementation and project review are complete.
