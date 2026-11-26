# Design

## Context

See `proposal.md` for motivation and `specs/translation/spec.md` for the required behavior.

The current cache (`crates/overglot-translation/src/cache.rs`) is a single in-memory `HashMap` plus an insertion-order `VecDeque`, capacity 256, no persistence. The pipeline owns it and touches it only from its single event-loop thread. The cache key is the full translation identity: normalized text, provider, model, source/target language, SHA-256 of the exact prompt (which includes the context lines), prompt options, and game notes. `TranslationEngine` also owns a cache, but the running application uses `TranslationService` directly; the pipeline cache is the one that serves production lookups.

Constraints:

- The exact-context key stays unchanged. The user explicitly rejected text-only matching, so persistence must not change which phrases hit.
- The pipeline is rebuilt when capture restarts, so the cache must be reopened without losing persisted entries.
- A single application instance captures; the settings-only second instance never runs the pipeline.
- The project keeps its dependency set small and forbids unsafe code in `overglot-translation`.

## Goals / Non-Goals

**Goals:**

- Serve exact-key hits across process restarts without a provider request.
- Keep memory bounded independently of the on-disk store.
- Bound the store by entries and bytes, with LRU eviction and automatic compaction.
- Survive missing, unreadable, truncated, or corrupt files without blocking startup or translation.
- Keep the change invisible in the UI and configuration.
- Keep persistent storage injectable so tests never touch a real user cache.

**Non-Goals:**

- Context-free or fuzzy phrase matching; the cache key remains exact.
- TTL-based expiry; entries stay until LRU eviction or a key-affecting settings change.
- Compression, encryption, or a cache-management UI.
- Sharing the cache between machines or users.
- Changing the prompt, request format, or provider interaction.

## Decisions

### 1. Append-only JSONL journal, not SQLite or a rewritten snapshot

Store one serialized record per line in `$XDG_CACHE_HOME/overglot/translations.jsonl`. `serde_json` is already a dependency; no storage crate is added.

- Appends are O(1) and a crash can at worst leave one partial final line, which recovery discards.
- A full JSON snapshot would rewrite the entire cache on every translation and could lose all entries if interrupted mid-write.
- SQLite/`rusqlite` would add a C dependency and a second, heavier storage model for what is a bounded, single-writer cache. Compaction would still be needed to keep the file small.
- The pipeline is single-threaded, so no locking layer is required. The file is opened with append semantics so a second writer, if it ever appeared, cannot interleave a single record.

Record shape (versioned per record, so a header is not needed):

```json
{"v":1,"key":{"normalized_text":"…","provider":"deepseek","model":"deepseek-flash","source_language":"ja","target_language":"ru","prompt_fingerprint":"…","prompt_options":"3:20","game_notes":"…"},"translation":"…","last_used_ms":1764000000000}
```

`CacheKey` gains `Serialize`/`Deserialize`. `last_used_ms` is wall-clock epoch milliseconds, because the pipeline's monotonic timer restarts with the process.

### 2. Two tiers with an offset index

`TranslationCache` becomes two layers:

- **Hot layer:** bounded LRU map of full `CacheKey → translation`, default 1,024 entries, updated on every hit.
- **Persistent layer:** the JSONL file plus an in-memory index `HashMap<[u8; 32], RecordRef>`, where the key is a SHA-256 of the full `CacheKey` and `RecordRef` holds the byte offset, record length, and `last_used_ms`. The index costs roughly 50–100 bytes per stored entry; translations and keys are not kept in memory.

Lookup order is hot → persistent → provider. A persistent hit is read with a positional file read, the stored key is compared to the requested key in full (so a hash collision degrades to a miss, never a wrong translation), then the entry is promoted into the hot layer. The pipeline's `cache_hits` counter counts both; a new `disk_cache_hits` diagnostic counts the persistent subset.

`TranslationCache::lookup` takes `&mut self` to update recency and promote entries. Existing memory-only callers use `TranslationCache::new(capacity)`; `TranslationCache::open(capacity, path, limits)` adds persistence best-effort.

### 3. Limits and compaction

Defaults, defined as constants with a test-only injectable config:

- hot capacity: 1,024 entries
- persistent index: 20,000 entries
- journal file: 32 MiB

On a store or promotion, append the record, update the index, and check the limits. If either limit is exceeded, compact: read the latest record for every indexed key, sort by the index's `last_used_ms`, keep the newest entries that fit within 90% of both limits, and write them to a temporary file in the same directory. `fsync` the temporary file, rename it over the journal, and reopen the writer and index. Keeping 90% headroom avoids compacting again on every subsequent translation.

Recency lives in the index and is updated on every hot or persistent hit. It is written back when a record is appended or when compaction runs, so runtime LRU behavior is exact; after a crash, recency before the last write is approximate. That matches the fault-tolerance requirement, which allows recent unflushed state to be lost.

### 4. Recovery and failure behavior

Open the journal read-only and stream records with a byte-offset-aware reader:

- Parse each line; on the first invalid JSON, unsupported version, or incomplete record, remember the offset of the start of that line and stop.
- Replay records into the index; later records for the same key replace the earlier reference, so the file can contain superseded records.
- If there was an unusable tail, truncate the file at the last valid offset. If truncation fails, mark the store read-only for the run and serve only the recovered index.
- If the file cannot be opened or read at all, log a warning and run memory-only.
- If the store cannot be written, log a warning, keep serving from the index and hot layer, and retry on later writes. A failed compaction leaves the old journal in place and continues append-only.

Permissions are applied at creation: directory `0700`, file `0600`. The directory is the same parent the app already manages for XDG data, but under `XDG_CACHE_HOME` (fallback `~/.cache`). No home directory means memory-only.

File format version is per record. An unknown version is treated as an unusable tail; this gives a clean upgrade path if the record shape changes. Downgrading to a build without persistence simply ignores the file.

### 5. Wiring and lifecycle

- Add `default_translation_cache_path() -> Option<PathBuf>` to `overglot-settings::paths`, following the existing XDG tests.
- `Runtime::start_capture` resolves the path, calls `TranslationCache::open`, logs any persistence warning, and constructs the pipeline with `Pipeline::with_cache(config, cache)`.
- Keep `Pipeline::new(config)` as the memory-only constructor used by pipeline tests and fakes.
- `settings_changed` compares only key-affecting fields (`provider`, `model`, `target_language`, `game_notes`, `context_lines`, `min_context_chars`). If none changed, keep the cache; otherwise `clear()` empties the hot layer, clears the index, and truncates the journal. If truncation fails, the empty index still prevents old entries from being served, and the next successful write rewrites the store.
- `Shutdown` flushes the writer; `Drop` also makes a best-effort flush. Pause and region changes keep the cache, as today.
- `TranslationEngine` gains a constructor that accepts an existing cache so engine-level tests can exercise the same behavior; its current constructor remains memory-only.

### 6. Diagnostics

- `cache_hits` remains the total hit count.
- `disk_cache_hits` is added to pipeline diagnostics.
- Persistence warnings are logged through `tracing` and exposed through a `persistence_error()` accessor for tests. They never change the pipeline state or fail a translation.

## Risks / Trade-offs

- **Exact-context keys still miss across different dialogue contexts.** → This is the explicitly chosen behavior; persistence targets repeats with the same context across restarts. Revisit text-only fallback as a separate change if the hit rate is too low.
- **A startup scan is proportional to the journal size.** → The file is capped at 32 MiB and parsed as a stream; loading runs when capture starts, not in the settings UI. A corrupt tail stops the scan early.
- **Compaction needs temporary space and can briefly pause the pipeline thread.** → It runs only when limits are exceeded, keeps 90% headroom, uses the same directory for an atomic rename, and leaves the old file on any failure.
- **Journal duplicates grow between compactions.** → Limits trigger compaction; superseded records are discarded there.
- **Wall-clock recency can jump if the system clock changes.** → Recency only affects eviction order, never translation correctness.
- **The cache file contains recognized subtitle text and translations.** → Owner-only permissions, documented in `docs/security.md`; no network or cross-user sharing.
- **A second process could race the journal.** → The single-instance control socket prevents a second capturing instance; append mode prevents interleaved records. If this assumption changes, move to file locking.
- **A cache hit still does a disk read on a hot-layer miss.** → One positional read of a small record; much cheaper than a provider round trip, and promoted entries stay hot.
- **`game_notes` is stored in every record, so long notes shrink the effective entry capacity.** → The byte limit binds before the entry limit in that case; notes are user-authored and normally short.

## Migration Plan

No configuration or data migration is needed.

1. First start with the new build finds no journal and begins memory-only-from-disk-empty; the file appears after the first cached translation.
2. Existing in-memory entries from a previous process are not imported; they are regenerated on demand.
3. On downgrade, the old build never reads the journal and continues with its 256-entry memory cache; the file is inert.
4. Rollback is deleting `$XDG_CACHE_HOME/overglot/translations.jsonl` (or the whole directory); the app falls back to an empty persistent cache. No other state is affected.

## Open Questions

None.
