# Tasks

## 1. Shared rendered-text normalization

- [x] 1.1 Extract the panel's whitespace normalization into `rendered_text_key` in `crates/overglot-app/src/pipeline/heuristics.rs`, reuse it from `collapse_adjacent_duplicate_entries`, and add unit tests for spaces, tabs, and physical line breaks. Verify with `cargo test -p overglot-app --lib pipeline::heuristics`.

## 2. Duplicate-output diagnostics plumbing

- [x] 2.1 Add `duplicate_outputs_suppressed: u64` to `Diagnostics` and reserve `duplicate-output` in the skip-reason vocabulary; extend the diagnostics default/summary test so the new counter starts at zero and is reported alongside the existing duplicate counters. Verify with `cargo test -p overglot-app --test pipeline` and `cargo check -p overglot-app`.

## 3. Final translation suppression

- [x] 3.1 Add a helper that returns the newest `visible` line which is `displayed`, `Ready`, has a non-empty translation, and is not the target sequence. Add tests for a pending row above the newest finished row, no finished row, and a newer finished row with different text. Verify with `cargo test -p overglot-app --test pipeline`.
- [x] 3.2 In `Pipeline::fill_line`, compare the finished translation's `rendered_text_key` with that target before mutating the line. On a match, remove the line through `remove_line`, increment `duplicate_outputs_suppressed`, set `last_skip_reason` to `duplicate-output`, and refresh the panel without adding translation context. Verify with tests for a cached consecutive repeat, a provider repeat after a pending row, and a placeholder already shown before the duplicate is known.
- [x] 3.3 Preserve non-repeats: verify a different translation still displays, the first translation displays when no finished row is visible, and `A → B (ready) → A` still shows the second `A`. Keep the existing `repeat_after_a_confirmed_line_is_a_new_occurrence` test passing or update its setup to match the new ordering.
- [x] 3.4 Rewrite `a_pending_row_between_equal_translations_keeps_them_separate` to assert the new behavior: the repeated third line is removed, the first translated row remains, and the middle pending row keeps its slot. Verify with `cargo test -p overglot-app --test pipeline`.
- [x] 3.5 Document the output-level layer, the newest-visible-finished-translation rule, the keep-old-copy behavior, and the brief-placeholder trade-off in `docs/pipeline.md`. Verify the documented counter name and skip reason match the code.

## 4. Streamed partial suppression

- [x] 4.1 In `on_translation_delta`, after context-echo stripping, withhold a non-empty partial whose `rendered_text_key` equals the newest visible finished translation; leave `line.partial` unset so the placeholder remains. Add tests for a duplicate first partial, a later diverging partial, and a final translation that still repeats and is removed. Verify with `cargo test -p overglot-app --test pipeline`.
- [x] 4.2 Document partial withholding in the streaming section of `docs/pipeline.md` and clarify that it is a presentation check, not a ready-state change. Verify the documented behavior against the tests.

## 5. Diagnostics and usage documentation

- [x] 5.1 Add `duplicate_outputs_suppressed` and `duplicate-output` to the diagnostics and skip-reason lists in `docs/pipeline.md`, `docs/usage.md`, and the README diagnostics summary. Verify the names match `Diagnostics` and every test assertion.
- [x] 5.2 Add a troubleshooting note explaining that the overlay intentionally keeps the older copy when the newest translation repeats, so the panel can lag one repeated line behind the source. Verify the note points to the counter and the `A → B (ready) → A` exception.

## 6. Rendered-line deduplication

- [x] 6.1 Add `filter_rendered_lines(text, previous)` in `heuristics.rs`: split physical lines, trim, drop empties, compare `identity_key`, drop a line equal to the previous/previous kept line, and return `None` when nothing remains. Add unit tests for `A\nA → A`, a previous displayed line matching every candidate, distinct lines preserved, and spacing variants treated as equal. Verify with `cargo test -p overglot-app --lib pipeline::heuristics`.
- [x] 6.2 In `fill_line`, use the last rendered line of `newest_visible_translation_except` and the new filter before mutating the line. Store the filtered translation and context; follow the duplicate-output removal path when the filter returns `None`. Add integration tests for a multi-line repeat block suppressed, an internal duplicate collapsed in the first translation, `-Нет`/`- Нет` spacing variants, a mixed `A\nB` block reduced to `B`, and distinct multi-line lines preserved. Verify with `cargo test -p overglot-app --test pipeline`.
- [x] 6.3 Apply `filter_rendered_lines` to `on_translation_delta` so duplicate partial lines are collapsed or withheld. Add tests for a duplicate line inside a partial, a fully duplicate partial withheld, and a diverging remaining line shown. Verify with `cargo test -p overglot-app --test pipeline`.
- [x] 6.4 In `panel_content`, rebuild each `PanelEntry` with `filter_rendered_lines(entry.text(), None)` as a display safety net, preserving kind and placeholder. Add a test proving a stored or pending multi-line entry with repeated lines renders one copy and the panel height reflects it. Verify with `cargo test -p overglot-app --test pipeline` and `cargo test -p overglot-overlay`.
- [x] 6.5 Document rendered-line filtering, whitespace-insensitive line identity, the `A\nA` case, and the display safety net in `docs/pipeline.md`; update the duplicate-row and multi-line-subtitle sections in `README.md` or `docs/usage.md` where they describe repeated rows. Verify the documented behavior matches the new tests.

## 7. Integration verification

- [x] 7.1 Run `cargo fmt --check` and fix formatting differences.
- [x] 7.2 Run `cargo check --workspace` and `cargo clippy --workspace --all-targets`, fixing new warnings introduced by the change.
- [x] 7.3 Run `cargo test --workspace` and confirm pipeline, overlay, OCR, translation, settings, and runtime tests pass.
- [x] 7.4 On the KDE target, run with `RUST_LOG=debug`, show a line, repeat it once with no other translated line between, and verify the overlay keeps one row and `duplicate_outputs_suppressed` increases; repeat a multi-line block that renders as `A\nA` and verify it appears once; then show a different line and repeat the first to confirm the `A → B → A` case still displays. Record the result in the change notes or `docs/usage.md`.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived specs and rerun the workspace tests.
