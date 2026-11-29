# Tasks

## 1. OCR assembly preserves physical lines

- [x] 1.1 Change `crates/overglot-ocr/src/text.rs::assemble` to normalize each physical line separately and join lines with `\n` for both English and Japanese; keep per-line plausibility and duplicate suppression, and flatten only for language inference and the English block lexicon check. Verify with `cargo test -p overglot-ocr --lib text`.
- [x] 1.2 Update assembly tests: English and Japanese two-line inputs return top-to-bottom newline-separated text, a single-line input has no artificial newline, full-width normalization keeps line boundaries, and identical physical lines still collapse to one. Verify with `cargo test -p overglot-ocr --lib text`.
- [x] 1.3 Add one engine-facing assertion that a two-line fixture returns `OcrOutcome::Text` whose `text()` contains a newline; keep the existing fixture pass/fail set unchanged. Verify with `cargo test -p overglot-ocr --test engine`.
- [x] 1.4 Update `docs/ocr.md` reading-order assembly to say physical line boundaries are preserved and normalization is per line; verify the documented behavior matches the assembly tests.

## 2. Pipeline identity and cross-frame coalescing

- [x] 2.1 Add a `flatten_source` helper in `crates/overglot-app/src/pipeline` and use it for same-text, growth, jitter, truncation, similarity, and recent-duplicate comparisons while keeping the newline source for the line, request, and panel. Verify with unit tests in `heuristics.rs` and `pipeline::state`.
- [x] 2.2 Make `handle_text` keep a multi-line recognition as one `Line`: one settle deadline, one revision, one translation request, one display slot, and one history row. Add tests for a two-line block producing one recognized line, one request, and one panel entry. Verify with `cargo test -p overglot-app --test pipeline`.
- [x] 2.3 Implement cross-frame fragment coalescing for prefix, suffix, and no-terminal-punctuation lowercase/dash/ellipsis continuations within the fixed 1500 ms window; update the line source, bump the revision, cancel only that line's obsolete request, and restart settle. Verify with tests for top-then-bottom, bottom-then-top, independent next subtitle, and fragment outside the window in `cargo test -p overglot-app --test pipeline`.
- [x] 2.4 Extend growth and duplicate handling so a line-break-only or one-line/two-line variant does not allocate a second slot or request, and a merged block reuses the existing placeholder/slot. Verify with pipeline tests covering a variant before translation, a variant after display, and a merged block with an in-flight request.
- [x] 2.5 Add `multiline_blocks`, `line_fragments_merged`, and `line_fragments_unmatched` diagnostics, expose them in `publish_status`, and document them in `docs/pipeline.md`. Verify with a diagnostics test in `cargo test -p overglot-app --test pipeline` and the status log format.

## 3. Panel and overlay rendering

- [x] 3.1 Keep newlines in `PanelEntry` text and make the adjacent-duplicate guard compare flattened text so line-break variants still collapse correctly. Verify with `cargo test -p overglot-core` and `cargo test -p overglot-app --lib pipeline`.
- [x] 3.2 Add overlay layout tests: a two-line entry renders two text lines in one slot, `slot_lines = 1` truncates the block as a whole with an ellipsis, panel height follows rendered text lines, and a one-line translation still uses one slot. Verify with `cargo test -p overglot-overlay --lib layout`.
- [x] 3.3 Update `docs/overlay.md` to state that preserved source newlines render inside one slot and count against `slot_lines`; verify the documented behavior against the layout tests.

## 4. Translation request and prompt integration

- [x] 4.1 Add tests that a newline-bearing source survives `TranslationRequest::new`, `ContextLine::new`, prompt construction, and cache lookup without being flattened or rejected; verify the prompt still wraps the content in `<subtitle>`. Verify with `cargo test -p overglot-translation` and `cargo test -p overglot-app --lib`.
- [x] 4.2 Confirm the English block lexicon and language inference still run on the flattened block, not on newline characters, and add a regression test for a two-line English block with an uncommon second line. Verify with `cargo test -p overglot-ocr --lib text`.
- [x] 4.3 Update `docs/translation.md` only where the prompt/context contract mentions the source block; state that a two-line block is one request and line breaks may be preserved in the prompt. Verify the document matches the prompt tests.

## 5. Integration verification

- [x] 5.1 Run `cargo fmt --check`, `cargo check --workspace`, and `cargo test --workspace`; all must pass.
- [x] 5.2 Run `python3 tests/fixtures/ocr/validate.py` and confirm the fixture set is unchanged and valid.
- [ ] 5.3 Run one live GTA LCS dialogue with `RUST_LOG=overglot_app=debug` and confirm a two-line utterance produces one panel entry, one translation request, and no split/duplicate history row; capture the relevant log lines in the change notes.
