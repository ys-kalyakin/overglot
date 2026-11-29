# Tasks

## 1. Content-safe shared-memory buffer reuse

- [x] 1.1 Add a content version to `PanelScratch` and report the current and previous versions through the private render result; verify `cargo test -p overglot-overlay layout` passes.
- [x] 1.2 Replace the `BufferRing` validity flags with per-buffer content versions and a copy-plan classifier (`none`, `incremental`, `full`); verify unit tests cover current content, immediate predecessor, two-updates-old, newly allocated, size change, and invalidation.
- [x] 1.3 Update `draw` to copy the whole panel unless the reused buffer holds the immediately previous content version, and to skip the copy only when the buffer already holds the current version; verify `cargo test -p overglot-overlay backend` passes.
- [x] 1.4 Add a regression test that renders panels A, B, and C with controlled buffer availability and asserts the final buffer equals a full render of C with no A slots retained; verify the new test fails against the old copy rule and passes with the versioned rule.
- [x] 1.5 Document the versioned copy rule and the safe full-copy fallback in `docs/overlay.md`; verify the documented behavior matches the tested classifier.

## 2. Repaint after hide

- [x] 2.1 Make `hide` mark the next show as requiring a repaint and ensure the empty-damage early return cannot skip attaching a fresh buffer; verify a test hides and re-shows identical content and observes a full copy.
- [x] 2.2 Add a backend test for hide followed by a different panel that asserts the new panel is copied fully rather than relying on pre-hide pixels; verify the test passes with `cargo test -p overglot-overlay backend`.
- [x] 2.3 Document the hide/repaint invariant in the lifecycle section of `docs/overlay.md`; verify the text matches the tested behavior.

## 3. Displayed line identity and pending slot ownership

- [x] 3.1 Add a `displayed` marker to `Line`, set it only when a sequence enters `visible`, reject it in `enqueue_display`, and skip already-displayed or missing sequences when draining the display queue; verify pipeline tests for queue drain and eviction pass.
- [x] 3.2 Make `remove_line` purge `visible` as well as `lines` and `display_queue`, and make `panel_content` ignore visible sequences that are missing or not displayed; verify a test proves a removed line frees visible capacity and cannot block later queue draining.
- [x] 3.3 Add regression tests for a displayed pending line: linger keeps its placeholder, translation replaces the placeholder in the same slot, failure replaces it with the marker, and a burst of updates never produces two slots for the same line identity; verify `cargo test -p overglot-app --test pipeline` passes.
- [x] 3.4 Document the displayed marker, visible-history ownership, and pending-line rules in `docs/pipeline.md`; verify the documented behavior matches the tests.
- [x] 3.5 Treat OCR variants that differ only in word spacing as the same dialogue line; verify `cargo test -p overglot-app --test pipeline ocr_spacing_variants_stay_one_dialogue_line` passes and no new translation is requested.
- [x] 3.6 Stop the OCR plausibility filter from rejecting long natural English lines as degenerate repetition; verify `cargo test -p overglot-ocr --lib long_english_dialogue_line_is_not_dropped_as_degenerate` passes and `degenerate_repetition_is_rejected` still passes.
- [x] 3.7 Strip previous-line context echoes from translation results and withhold context-echo partials until they diverge; verify `cargo test -p overglot-app --test pipeline a_translation_that_echoes_context_is_not_shown_as_the_new_line` and `a_context_echo_prefix_is_stripped_from_a_valid_translation` pass.
- [x] 3.8 Discard a line whose translation is only a context echo without showing the warning marker, and count it as `context_echo_dropped`; verify the same pipeline regression asserts no `⚠` entry and one dropped echo.

## 4. Integration verification

- [x] 4.1 Run `cargo test --workspace` and verify all tests pass.
- [x] 4.2 Run `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings`; verify both succeed.
- [x] 4.3 Run `cargo run --release -p overglot-overlay --example overlay-bench` and compare the reported copy timings with the baseline in `docs/overlay.md`; verify no material regression or update the table with measured values.
- [x] 4.4 On the KDE Wayland reference session, run a live dialogue session or `overlay-demo` through several panel updates and verify no stale row, no duplicate adjacent row, and no placeholder-only panel that disappears without a translation or failure marker.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived result.
