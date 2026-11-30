# Tasks

## 1. Chain-wide cache lookup

- [x] 1.1 In `overglot-translation/src/cache/mod.rs`, add `lookup_exact_at` and `lookup_chain`/`lookup_chain_at`; run an exact pass over all keys before the similarity pass. Verify with cache unit tests for a fallback-key hit, chain order among multiple exact hits, exact beats fuzzy, and no hit.
- [x] 1.2 Replace both `self.cache.lookup(&keys[0])` calls in `pipeline/state.rs` (`request_translation` and `pump_translations`) with `lookup_chain`, preserving the existing hit diagnostics. Verify the existing pipeline test suite compiles and passes.
- [x] 1.3 Add an app regression test where the primary fails, the fallback serves and caches, and an identical second line is served from the fallback cache without another primary request. Verify with `cargo test -p overglot-app --test pipeline`.
- [x] 1.4 Update `TranslationEngine::translate` in `overglot-translation/src/engine.rs` to use `lookup_chain` once before the engine loop; verify its existing cache tests still pass.

## 2. Non-blocking Ollama health checks

- [x] 2.1 In `runtime/engines.rs`, add `OllamaProbe` with a cached `(host, EngineHealth)`, one in-flight receiver, host-change invalidation, and a `PROBE_INTERVAL` throttle; expose a test-only shorter interval. Verify unit tests cover a quick `Unknown` return, a completed result, and a host change discarding the old result.
- [x] 2.2 Change `local_engine_state` to accept the cached Ollama health instead of a host; keep Bergamot package inspection unchanged. Verify existing engine-state tests pass.
- [x] 2.3 Wire `OllamaProbe` into `Runtime`, add a `last_local_refresh` timestamp, and refresh local state on its own cadence in `publish_status` so diagnostics logging and pipeline presence no longer gate the probe. Verify with a runtime test using an unreachable Ollama host and no pipeline: repeated status refreshes return promptly and eventually expose `Unreachable`.
- [x] 2.4 Remove the synchronous `probe_ollama_host` call from any runtime-loop path; confirm with `rg "probe_ollama_host"` that it is only called from the background probe and its tests.

## 3. Preserve distinct-source identical translations

- [x] 3.1 Change `filter_rendered_lines` in `pipeline/heuristics.rs` to take only the translation text and deduplicate adjacent physical lines internally; update its unit tests and add a case where the same text is not dropped because of a previous line. Verify with `cargo test -p overglot-app --lib pipeline::heuristics`.
- [x] 3.2 Update the three call sites in `pipeline/state.rs` (`on_translation_delta`, `fill_line`, and `panel_content`), delete `newest_visible_translation_line_except`, and delete `collapse_adjacent_duplicate_entries` plus its call. Verify no remaining references with `rg`.
- [x] 3.3 Remove `duplicate_outputs_suppressed`, the `duplicate-output` skip reason, and the corresponding runtime diagnostics log. Verify the workspace compiles and no stale references remain.
- [x] 3.4 Rewrite the affected assertions in `crates/overglot-app/tests/pipeline.rs` and `pipeline/heuristics.rs` tests to the new behavior; add regressions for two different source lines that both translate to `Yes.` and for two adjacent identical placeholders. Verify the relevant test groups pass.
- [x] 3.5 Add a panel-content or overlay regression proving two populated adjacent slots with identical text are both emitted in recognition order. Verify with the corresponding app or overlay test.

## 4. Honor the configured streaming timeout

- [x] 4.1 In `translation/src/client.rs::chat_stream`, set the first-content and inter-chunk waits to `self.timeout`; remove the two-second `min` calls. Verify with a client test whose first SSE content arrives after two seconds but before a configured timeout longer than two seconds.
- [x] 4.2 Add or update a client test proving a stream that stalls beyond the configured timeout returns `TranslationError::Timeout`. Verify with `cargo test -p overglot-translation`.

## 5. Integration verification

- [x] 5.1 Run `cargo fmt --all --check` and fix formatting if needed.
- [x] 5.2 Run `cargo check --workspace --locked` and verify it succeeds.
- [x] 5.3 Run `cargo test --workspace --locked` and verify all non-live tests pass; record ignored live KDE/API tests.
- [x] 5.4 Run `openspec validate fix-critical-translation-and-runtime-bugs --json` and verify the change validates.

## Workflow follow-up

- Archive the change after review and post-implementation checks pass.
- Verify the archived result.
