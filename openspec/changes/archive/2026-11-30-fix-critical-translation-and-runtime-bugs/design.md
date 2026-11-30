# Design

## Context

The pipeline already builds one `CacheKey` per configured engine, but both lookup paths use only `keys[0]`; the engine that actually served a result still stores under its own key. The runtime performs Ollama reachability with a blocking TCP connect on its 20 ms loop. Translation output is filtered twice across lines: once in `fill_line` against the newest visible translation, and again in `panel_content` when adjacent panel entries are collapsed. The streaming client applies a hard-coded two-second cap to its first-content and idle waits even though the request timeout is configurable.

See `proposal.md` for the motivation and `specs/` for the required behavior. The constraints are: no new dependency, no change to cache keys or the persistent format, no change to engine order or fallback semantics, and no source text in `PanelEntry`.

## Goals / Non-Goals

**Goals:**

- Reuse cached results from any engine in the chain without contacting an earlier engine.
- Keep exact cache hits ahead of similarity hits while adding chain-wide lookup.
- Remove every runtime-loop block on Ollama reachability.
- Preserve different source lines even when their translations render identically, at both the pipeline and overlay boundaries.
- Make streamed waits honor the configured timeout.
- Keep the change and its tests small enough to review as four independent fixes.

**Non-Goals:**

- Replacing the synchronous runtime with an async runtime.
- Changing cache keys, cache eviction, fuzzy matching, or the persistent file format.
- Adding source identity to the overlay protocol or changing panel layout.
- Fixing the other audit findings listed as out of scope in the proposal.
- Adding settings or migration steps for the behavioral change.

## Decisions

### 1. Add exact-first chain lookup to `TranslationCache`

Add `TranslationCache::lookup_chain(&mut self, keys: &[CacheKey]) -> Option<(usize, String)>`, with a `lookup_chain_at` variant for deterministic tests that takes the recency timestamp. It returns an owned translation because the cache may satisfy a similarity hit under a different key. It runs two passes:

1. An exact pass over every key in chain order, using a new `lookup_exact_at` helper (hot entry, then persistent entry with recency refresh).
2. Only if the exact pass misses, a similarity pass over the keys in chain order using the existing `fuzzy_lookup_at`.

The returned index identifies the key that hit. The pipeline uses that index only to clone the text; storage is unchanged and still uses `serving_key(keys, engine)`.

The pipeline replaces both `self.cache.lookup(&keys[0])` calls (`request_translation` and `pump_translations`) with `lookup_chain(&keys)`. The hit is decoded and passed to `fill_line` exactly as before. Cache diagnostics keep the existing delta checks around `disk_hits`, `fuzzy_hits`, and `fuzzy_misses`; one chain call replaces one primary-key call, so counters remain meaningful.

`TranslationEngine` in `overglot-translation` is updated to call `lookup_chain` once before its engine loop. This keeps the public helper's cache semantics identical to the pipeline's and removes the duplicate per-engine lookup loop. It is covered by its existing tests plus the new chain test.

**Alternative considered:** loop `cache.lookup(key)` over the keys. Rejected because an earlier key's fuzzy hit would beat an exact hit under a later key, violating the existing "exact hits always win over similarity" requirement.

**Alternative considered:** reuse `TranslationEngine` in the pipeline. Rejected because the pipeline needs its own request/queue/diagnostic flow; only the cache lookup is shared.

### 2. Move Ollama reachability to a one-shot background probe

Split the current `local_engine_state` into fast state construction and a cached probe result. Keep bergamot package inspection synchronous: it only reads local manifests and is bounded.

Add a small `OllamaProbe` helper in `runtime/engines.rs`:

- Holds the last cached `(host, EngineHealth)`, an optional receiver for an in-flight probe, the in-flight host, and the last start time.
- `state(&mut self, host: &str) -> EngineHealth` drains a completed result, clears cached state when the host changes, starts at most one detached thread per host when `PROBE_INTERVAL` has elapsed, and returns the cached state or `Unknown` immediately.
- The worker thread calls the existing `probe_ollama_host` with its one-second connect timeout and sends the result through a channel. A stale result for a different host is ignored.

`Runtime` owns the probe and uses `PROBE_INTERVAL` (the existing ten-second constant) as the local-status cadence. `publish_status` gets a separate `last_local_refresh` timestamp; diagnostics logging keeps its own two-second timestamp. Advancing one no longer depends on a pipeline existing. With no pipeline, the runtime still refreshes local state on the ten-second cadence and never waits for a connection.

`local_engine_state` receives the cached `Option<EngineHealth>` instead of a host, so its tests can exercise chain and Bergamot behavior without opening sockets.

**Alternative considered:** keep the synchronous probe and only fix the timestamp. Rejected because a reachable pipeline would still block the runtime for up to one second every two seconds.

**Alternative considered:** a long-lived probe worker. Rejected as more state and shutdown work than needed; one short-lived thread per ten-second check is enough.

### 3. Make rendered-line filtering internal to one translation

Change `filter_rendered_lines` to take only `text: &str`. It drops adjacent physical lines whose whitespace-insensitive identity matches the immediately preceding kept line inside that text. It no longer accepts or compares against a previous displayed translation.

Remove `newest_visible_translation_line_except` and its three call-site uses. In `on_translation_delta`, partials pass through `filter_rendered_lines(&visible)`; in `fill_line`, final text passes through `filter_rendered_lines(&text)`; in `panel_content`, each entry still gets internal filtering before insertion.

Remove `collapse_adjacent_duplicate_entries` and its call in `panel_content`. The overlay receives every populated slot. `rendered_text_key` stays because context-echo filtering uses it.

Remove `duplicate_outputs_suppressed` and the `duplicate-output` skip reason, including the runtime diagnostics log and tests that assert cross-line suppression. When `filter_rendered_lines` returns `None` because a translation has no non-blank physical lines, keep the existing removal of the unrenderable line but do not attribute it to cross-line duplication.

**Alternative considered:** add source identity to `PanelEntry` and make the overlay source-aware. Rejected because source deduplication already happens upstream and the overlay protocol has no source field; changing it would widen the API for no additional behavior.

### 4. Use the configured timeout for streamed waits

In `OpenAiClient::chat_stream`, set both the first-content wait and the inter-chunk idle wait to `self.timeout`. Keep the existing per-wait structure: the first wait applies until the first complete SSE line is processed, then the idle wait applies between subsequent lines. The configured timeout remains the single bound; no new setting is added.

**Alternative considered:** keep the two-second first-token timeout and add a separate setting. Rejected because the existing timeout is already documented as the request deadline and users expect it to cover streaming.

## Risks / Trade-offs

- **A slow stream can hold a translation slot for up to the configured 60 seconds.** → This is the requested behavior; `max_in_flight` still bounds concurrency, and the request deadline still ends the stream. Users who want faster fallback can lower the timeout.
- **Chain lookup scans more keys on a miss.** → At most five configured engines are allowed; exact lookups are cheap, and the fuzzy pass runs only after all exact keys miss. This is bounded per recognized line, not per frame.
- **Fuzzy miss counters can grow once per engine key.** → Only diagnostics change; no behavior depends on the count. The existing per-request delta still reports one request-level miss.
- **Background probe threads can outlive a settings change by one timeout.** → Results carry the host and are ignored when it no longer matches; the thread is detached and bounded by the one-second connect timeout.
- **Removing cross-line suppression can produce adjacent identical rows.** → That is the required behavior for distinct source lines. Source-level duplicate suppression still handles repeated OCR text, and placeholders keep their slots.
- **Removing the two-second cap can make fallback slower when a primary stalls.** → The configured deadline still fails the request. The trade-off favors honoring user configuration over an undocumented hard cap.

## Migration Plan

No stored data or configuration changes. Existing cache entries remain valid and are found by the new chain lookup. The behavioral change takes effect on the next panel update: distinct source lines that translate identically may now occupy separate rows. Rollback is a code and spec revert; no data cleanup is needed.

## Open Questions

None.
