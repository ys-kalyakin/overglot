# Tasks

## 1. Configuration and Domain Settings

- [x] 1.1 Add `AdvanceMode` (`auto`/`manual`) and `PlaceholderMode` (`source`/`dots`/`none`) enums plus the new `[dialogue]`, `[overlay]`, and `[translation]` fields with documented defaults; verify config tests cover defaults, serde round-trips, and the `max_lines` deprecation warning.
- [x] 1.2 Add validation ranges for `min_visible_ms`, `max_pending_lines`, `history_slots`, `slot_lines`, `previous_alpha`, and `max_in_flight`; verify config tests reject or default out-of-range values and load an existing version-1 config unchanged.
- [x] 1.3 Update the README configuration example and `docs/settings.md` for the new settings; verify the documented TOML parses through the config test fixture.

## 2. Fixed Dialogue Panel

- [x] 2.1 Add `PanelContent`, `PanelEntry`, and entry-state/placeholder types to `overglot-core`; replace `OverlayHandle::show(&str)` with the panel content API and verify `cargo test -p overglot-core` plus the trait's object safety.
- [x] 2.2 Implement fixed panel geometry in `overglot-overlay`: compute panel width and height once from `history_slots`, `slot_lines`, padding, and output width, and call `place()` only when style/output/region changes; verify layout and placement tests show identical panel rectangles for one-line and three-line content.
- [x] 2.3 Render fixed slots with the current line at the bottom, dimmed previous lines above, pending source placeholders, and overflow shrink/ellipsis; verify layout tests assert slot order, alpha, placeholder modes, and unchanged dimensions for long text.
- [x] 2.4 Update the layer-shell backend to keep the surface at its fixed size and margin, update content without `set_size`/`set_margin`, and hide by attaching a transparent fixed-size buffer; verify backend unit tests and the overlay demo still build and run.
- [x] 2.5 Update `docs/overlay.md` and the overlay example for the fixed panel; verify the documented demo command and configuration example against the final code.

## 3. Pipeline Line Table and Display Queue

- [x] 3.1 Replace the single `CurrentText` with a line table keyed by `seq` and `revision`, allocate a line and slot on stable OCR, and fill pending lines in place when translations arrive; verify pipeline tests for placeholder creation, same-slot fill, and slot order.
- [x] 3.2 Implement the visible history and pending display queue: a bounded visible prefix, eviction only of ready lines, pending lines blocking eviction, and overflow with an explicit error and diagnostic drop counter; verify tests for order preservation, pending blocking, and overflow.
- [x] 3.3 Replace the similarity-only duplicate rule with length-aware jitter and growth detection; verify tests for a short but genuinely different line, OCR jitter on a long line, noisy typewriter growth, and a genuine change.
- [x] 3.4 Replace `Show(String)` with `ShowPanel(PanelContent)` and add per-line cancellation actions plus the new diagnostics counters; verify action-level tests and diagnostics values for recognized, translated, displayed, pending, late, and dropped lines.
- [x] 3.5 Update `docs/pipeline.md` for the line table, display queue, new-line detection, and diagnostics; verify the documented state transitions match the pipeline tests.

## 4. Manual and Auto Pacing

- [x] 4.1 Implement manual mode: scroll only on source change, no forced minimum visible time, and pending placeholders that persist until translated; verify timing tests with a fake clock show no timed eviction.
- [x] 4.2 Implement auto mode: enforce `min_visible_ms` before eviction, queue lines that arrive early, and allow the panel to lag without silent drops; verify timing tests for minimum visibility, queue growth, and eventual drain.
- [x] 4.3 Apply `advance_mode` changes to the running pipeline and preserve the setting across restart; verify config, settings-change, and restart tests.
- [x] 4.4 Update `docs/pipeline.md` and `docs/settings.md` for the two modes and their guarantees; verify the documented scenarios against the pacing tests.

## 5. Concurrent Translation

- [x] 5.1 Refactor `TranslationService` to a bounded request pool with `seq`/`revision` tags and a pending queue; verify tests for two concurrent requests, the configured limit, and out-of-order result delivery.
- [x] 5.2 Implement per-line cancellation on typewriter growth and cancel-all on pause, shutdown, settings reset, and region change; verify tests that an unrelated new line does not cancel the previous request.
- [x] 5.3 Accept and cache late results for lines that are still tracked, clear the cache on settings changes, and avoid caching results for a stale session; verify cache and service tests for late, stale, and reset cases.
- [x] 5.4 Update `docs/translation.md` for concurrency, late results, context behavior, and cancellation; verify the documented limits against the service tests.

## 6. Runtime and Settings UI

- [x] 6.1 Wire `ShowPanel`, per-line cancellation, the display queue, and the concurrent translation scheduler into `Runtime`; verify runtime integration tests with fake capture, OCR, translator, and overlay.
- [x] 6.2 Add settings controls for advance mode, history slots, slot lines, placeholder mode, previous-line dimming, minimum visible time, and maximum concurrent requests; verify values persist and invalid input is rejected or defaulted.
- [x] 6.3 Recreate the overlay once when panel shape or appearance changes and keep the fixed surface alive across line updates; verify that style changes do not reposition the panel and that pause/capture loss/shutdown hide it.
- [x] 6.4 Update `docs/usage.md`, `docs/settings.md`, and the README for the two modes, placeholders, and expected latency/backlog behavior; verify the documented setup flow against the settings tests.

## 7. Integration and Validation

- [x] 7.1 Run `cargo test --workspace`, `cargo clippy --workspace -- -D warnings`, and `openspec validate add-dialogue-continuity --strict`; verify all pass.
- [ ] 7.2 Validate on KDE with a manual-advance game and an auto-advance game: confirm the panel never jumps on one-line and multi-line translations, pending placeholders appear, parallel requests run, and each mode follows its pacing policy; record the result in the change notes.
- [ ] 7.3 Measure queue depth, time-to-display, concurrent request count, and CPU during a live auto-advance session; tune `min_visible_ms`, `history_slots`, and `max_in_flight` and record the measurements in `docs/performance.md`.

## Workflow follow-up

- Archive the change after implementation and validation are complete.
- Run the project's review process before archiving.
