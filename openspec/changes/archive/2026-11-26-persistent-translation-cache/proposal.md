# Proposal

## Why

Games repeat common subtitle lines, but the current translation cache is a 256-entry in-memory FIFO that disappears on every restart. After each launch the same phrases are sent to DeepSeek again, and within a session FIFO eviction can discard a frequently reused phrase. Persisting completed translations across launches makes repeated phrases produce an immediate overlay result with no provider request.

## What Changes

- Add a versioned, persistent translation cache loaded when the pipeline starts. A lookup that matches the existing exact cache key (normalized source text, provider, model, language pair, prompt fingerprint including context, prompt options, and game notes) returns the stored translation without a provider request, including after a restart.
- Keep a bounded in-memory hot layer in front of a bounded on-disk store. Both evict by recency (LRU) instead of insertion order.
- Bound the store with fixed internal limits on entry count and file size, enforced automatically by pruning and compaction. No new user settings or UI.
- Store the cache under the XDG cache directory as an owner-only file (`0700` directory, `0600` file). Missing, truncated, or corrupt data makes the cache start empty; it never blocks startup or translation.
- Preserve existing cache semantics: configuration changes that affect the key clear both layers, pause/resume preserves the cache, late results are cached when still current, and stale-generation results are not.
- Flush pending writes on clean shutdown. A crash may lose the most recent entries but must not corrupt the file, lose older entries, or fail future starts.
- No UI, no new configuration keys, and no change to the prompt or translation request format. If persistent storage is unavailable, translation continues with the in-memory cache and a logged warning.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `translation`: The translation-cache requirement changes from in-memory-only storage to a bounded persistent cache with defined startup loading, cross-restart hits, LRU eviction, size limits, corruption recovery, and invalidation behavior.

## Impact

- `crates/overglot-translation/src/cache.rs`: persistent storage, serialization, LRU metadata, limits, compaction, corruption handling.
- `crates/overglot-translation/src/engine.rs` and `crates/overglot-app/src/pipeline/state.rs`: wire the persistent cache into the engine/pipeline, count disk-backed hits, clear both layers on settings changes, and flush on shutdown. Tests need an injectable cache path/store.
- `crates/overglot-settings/src/paths.rs`: default XDG cache-directory path resolution.
- `crates/overglot-app/src/runtime.rs`: pass the resolved cache location when constructing or restarting the pipeline.
- Documentation: `docs/translation.md`, `docs/pipeline.md`, `docs/usage.md`, and `README.md` describe the persisted cache and its limits.
- Tests: persistence round-trip, LRU eviction, size-limit pruning, corrupt/truncated file recovery, cross-restart hit without a provider call, settings-change invalidation, and file permissions.
- Dependencies: the design may use the existing `serde_json` dependency for a simple store or add one small embedded-storage crate; no provider or UI dependency changes.
