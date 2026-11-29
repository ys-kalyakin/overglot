# Tasks

## 1. Phrase identity helper

- [x] 1.1 Add `phrase_key` and `phrase_identity` to `crates/overglot-app/src/pipeline/heuristics.rs`; replace `same_text_ignoring_whitespace` and move its whitespace cases to `phrase_identity`. Verify `cargo test -p overglot-app phrase_identity` passes.
- [x] 1.2 Add unit tests for punctuation, whitespace, prefix/suffix affixes, digit changes, case changes, non-uppercase affixes, digit-bearing affixes, short cores, and trailing affixes without sentence punctuation. Verify `cargo test -p overglot-app phrase_identity` passes.

## 2. Pipeline integration

- [x] 2.1 Add `phrase_variants_suppressed: u64` to `Diagnostics` in `crates/overglot-app/src/pipeline/state.rs` and initialize it to zero. Verify `cargo check -p overglot-app` passes.
- [x] 2.2 Replace the whitespace identity branch in `Pipeline::handle_text` with `phrase_identity`; update `Line.source` and `Line.sentence_end`, refresh the timestamp, keep the revision/request/slot, increment the counter, and set `last_skip_reason = Some("phrase")`. Verify `cargo check -p overglot-app` passes.
- [x] 2.3 Add pipeline tests for punctuation, prefix/suffix affixes, digit changes, genuine growth, interior changes, short cores, source stripping, and the counter/reason. Verify `cargo test -p overglot-app --test pipeline` passes, including `repeat_after_a_confirmed_line_is_a_new_occurrence`.

## 3. Diagnostics and documentation

- [x] 3.1 Include `phrase_variants_suppressed` in the periodic diagnostics log in `crates/overglot-app/src/runtime/mod.rs`. Verify `rg -n "phrase_variants_suppressed" crates/overglot-app/src/runtime/mod.rs` finds the log field.
- [x] 3.2 Update `docs/pipeline.md` with the phrase-identity action, source-stripping rule, diagnostic counter, `phrase` skip reason, and new test names. Verify `rg -n "phrase_variants_suppressed|phrase" docs/pipeline.md` covers the documented behavior.
- [x] 3.3 Validate the change artifacts with `openspec validate fix-unchanged-phrase-retranslation --strict`. Verify the command reports the change is valid.

## 4. Integration verification

- [x] 4.1 Run `cargo fmt --all --check` and verify it exits successfully.
- [x] 4.2 Run `cargo check --workspace` and verify it succeeds.
- [x] 4.3 Run `cargo test --workspace` and verify all tests pass.

## Workflow follow-up

- Archive the change after review; archive syncs the delta into `openspec/specs/auto-translation-pipeline/spec.md`.
- Verify the archived spec and the updated `docs/pipeline.md` agree.
