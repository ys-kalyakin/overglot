# Tasks

## 1. OCR duplicate suppression

- [x] 1.1 Extend `TextLine` in `crates/overglot-ocr/src/text.rs` with optional box geometry and a builder that keeps the existing `TextLine::new` signature usable; populate width/height from the detection polygon in `crates/overglot-ocr/src/engine.rs`. Verify with `cargo test -p overglot-ocr` and a unit test that geometry survives the builder.
- [x] 1.2 Add a normalized comparison key and duplicate suppression to `assemble`: identical normalized text keeps one highest-confidence line; overlapping near-duplicates (IoU ≥ 0.5 and similarity ≥ 0.85) keep the higher-confidence line; clearly different overlapping text remains. Verify with unit tests for duplicate boxes, two-line subtitles, and overlapping different text.
- [x] 1.3 Document duplicate suppression and its exact-duplicate trade-off in `docs/ocr.md`; verify the section exists and describes the behavior covered by the new tests.

## 2. OCR plausibility filter

- [x] 2.1 Implement character-class helpers in `crates/overglot-ocr/src/text.rs`: control/private-use/replacement rejection, language-specific allowed-script ratio, semantic-character ratio, repetition/diversity checks, and the dialogue-punctuation allowlist. Verify with focused unit tests for each helper.
- [x] 2.2 Apply the plausibility filter after confidence/minimum-length filtering and language inference, before joining lines; return the explicit no-text outcome when every candidate is rejected. Verify tests for background noise, symbol garbage, degenerate repetition, valid short lines, mixed-script names, dialogue punctuation, and wrong-script text.
- [x] 2.3 Keep `ocr.confidence` and `ocr.min_chars` as the user-facing threshold controls and add tests proving configured values still filter lines. Verify with `cargo test -p overglot-ocr`.
- [x] 2.4 Document the filter rules, preserved punctuation patterns, and false-positive trade-offs in `docs/ocr.md`; verify the documentation states that no new configuration field was added.

## 3. Pipeline provisional lines

- [x] 3.1 Add a `confirmed` flag to the pipeline `Line`, set it to `false` on creation and `true` when the settle deadline expires, and increment `lines_recognized` only at confirmation. Update affected diagnostics expectations and verify with `cargo test -p overglot-app --test pipeline`.
- [x] 3.2 Discard trailing provisional lines when `NoText` arrives and before starting a different new line; keep confirmed lines. Add a `transient_lines_dropped` diagnostic counter. Verify tests for a transient false positive, a line replaced before confirmation, and a confirmed line that grows and then sees `NoText`.
- [x] 3.3 Preserve typewriter growth before confirmation: keep the same provisional line, update its source, and refresh its settle deadline. Verify the existing typewriter tests plus a test for growth that finishes before confirmation.
- [x] 3.4 Update `docs/pipeline.md` with provisional-line confirmation, discard rules, and the new diagnostic counter; verify the documented behavior matches the implementation.

## 4. Pipeline recent duplicate suppression

- [x] 4.1 Add exact-match lookup across active lines after the same-text, growth, and jitter branches. When every line after the match is provisional, remove those lines, refresh the matched line, increment `duplicate_lines_suppressed`, and return without a new slot or translation request. Verify tests for `A → B(provisional) → A`, `A → B(confirmed) → A`, a repeated newest line, and a genuinely different text.
- [x] 4.2 Extend the skip-reason vocabulary with `provisional` and `duplicate` where those decisions are made, and assert the counters and reasons in pipeline diagnostics tests. Verify with `cargo test -p overglot-app --test pipeline`.
- [x] 4.3 Document recent-duplicate suppression, the provisional-successor rule, and the intentional-repeat trade-off in `docs/pipeline.md`; verify the documentation matches the new tests.

## 5. Detection threshold evaluation

- [x] 5.1 Add optional `det_box_threshold` and `det_threshold` values to `PpOcrV6Config` and pass them to `OcrEngineBuilder`; keep defaults identical to the current model configuration. Verify `cargo test -p overglot-ocr`.
- [x] 5.2 Add a repeatable measurement path (an ignored test or a `spikes/ocr-bench` flag) for thresholds 0.45, 0.6, and 0.7; record the fixture text, similarity, confidence, and blank outcome in `docs/spikes/ocr.md`. Verify every real fixture still matches and the blank fixture returns no text at each candidate threshold.
- [x] 5.3 Set the engine default to the strictest threshold that passes all fixtures, or keep the model default when none passes; verify with `cargo test -p overglot-ocr --test engine`.

## 6. Integration verification

- [x] 6.1 Run `cargo fmt --check` and `cargo clippy --workspace --all-targets`; fix any new formatting or lint failures introduced by this change.
- [x] 6.2 Run `cargo test --workspace` and confirm the OCR fixture test, pipeline tests, and all existing tests pass.
- [x] 6.3 Run `python3 tests/fixtures/ocr/validate.py` and confirm the fixture set still validates.
- [x] 6.4 Update `README.md` and `docs/usage.md` troubleshooting with the duplicate/garbage behavior and the new diagnostics counters; verify the links and terms are consistent with `docs/ocr.md` and `docs/pipeline.md`.
- [x] 6.5 If the KDE target is available, run a short live session over a blank region and an active subtitle; confirm no garbage line is displayed and no identical line appears twice. Record the result or note that live validation remains pending.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived result and rerun the workspace tests.
