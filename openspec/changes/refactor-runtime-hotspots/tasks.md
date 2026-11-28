# Tasks

## 1. Phase 0: clear the ground

- [x] 1.1 Commit the completed `filter-ocr-gibberish` work as one feature commit: all untracked files (`.github/workflows/release.yml`, `NOTICE.md`, `scripts/fetch-lexicon.sh`, `crates/overglot-ocr/{build.rs,build/,data/,src/lexicon.rs}`) plus the modified docs and change artifacts. Verify `git status` shows no dangling feature files and `cargo build -p overglot-ocr` succeeds with the embedded lexicon.
- [x] 1.2 Archive the fully complete changes `add-per-game-text-reveal` and `filter-ocr-gibberish` via the openspec archive workflow. Verify `openspec list` no longer lists them and their specs were synced.
- [x] 1.3 In `openspec/changes/fix-capture-monitor-switch/notes.md`, record manual check 5.4 (KDE monitor switch) as pending hardware verification so the change's open state is explained. Verify the note is committed and `openspec list` still shows the change as in progress.

## 2. Split `runtime.rs` into a directory module

- [x] 2.1 Create `crates/overglot-app/src/runtime/` and move the free helpers (`RuntimeCommand`, `capture_plan`, `build_capture_request`, `capture_target_changed`, `token_target_mismatch`, `StartedCapture`, control-socket path) into `commands.rs` and `capture.rs` per design D1. Verify `cargo build -p overglot-app` and that `RuntimeCommand`'s unit tests still run (`cargo test -p overglot-app runtime`).
- [x] 2.2 Move `poll_services`, `tick`, `apply_actions`, `show_overlay`, and the OCR/translation/overlay event handling into `services.rs` as an `impl Runtime` block, moving their unit tests with them. Verify `cargo test -p overglot-app` passes with the integration suite untouched.
- [x] 2.3 Leave `mod.rs` holding `Runtime`, `run`, `handle_command`, `setup_facts`, `open_settings`, tray glue, and the remaining test module; keep all new items `pub(crate)` at most. Verify `runtime.rs` no longer exists as a single file, `wc -l` on the new modules shows no file over ~800 lines, and `cargo clippy --workspace -- -D warnings` is clean.

## 3. Extract pipeline heuristics

- [x] 3.1 Move the free functions at `pipeline/state.rs:1402-1562` (`line_visible_since`, `is_growth`, `collapse_adjacent_duplicate_entries`, `is_truncation`, `collapse_whitespace`, `is_jitter`, `edit_distance`, `ends_sentence`, `text_similarity`) and their unit tests into `crates/overglot-app/src/pipeline/heuristics.rs`. Verify `cargo test -p overglot-app heuristics` runs the moved tests and the module is private to `pipeline`.
- [x] 3.2 Confirm `state.rs` keeps only the machine (`PipelineConfig`, `PipelineState`, `PipelineAction`, `PipelineEvent`, `Diagnostics`, `Pipeline`, `Line`, `LineState`, `PendingRequest`) and its tests. Verify `wc -l` on both files, and the full `cargo test -p overglot-app` suite passes unchanged.

## 4. Consolidate credential resolution

- [x] 4.1 Add `overglot-core::credentials` with the two env-name constants and the origin-aware resolver (`CredentialOrigin::{Environment, Config}`) per design D3. Verify `cargo test -p overglot-core` covers: env wins, blank env ignored, legacy `DEEPSEEK_API_KEY` fallback, config fallback, missing key.
- [x] 4.2 Rewire `overglot-settings` (`credentials.rs`, `controller.rs`) onto the core resolver, keeping `ResolvedCredential` / `CredentialSource` / `label()` unchanged. Verify the existing `credentials_use_environment_precedence` test passes unmodified.
- [x] 4.3 Rewire `overglot-translation/src/credentials.rs` onto the core resolver, keeping the `TranslationError::MissingCredential` mapping. Verify the existing translation credential tests pass unmodified.
- [x] 4.4 Replace both inline env scans in `overglot-app/src/settings_ui/pages.rs` (around lines 298 and 1343) with the shared resolver. Verify `grep -rn "TRANSLATION_API_KEY_ENV\|DEEPSEEK_API_KEY_ENV" crates/*/src` shows definitions only in `overglot-core`, and `cargo test --workspace` is green.

## 5. Document the debug switch and final integration check

- [x] 5.1 Document `OVERGLOT_NO_SETTINGS` in `docs/usage.md` next to the `RUST_LOG=debug` guidance: what it skips, when it is useful (headless/dev runs). Verify `grep -rn NO_SETTINGS docs/` finds the entry and the runtime behavior is unchanged.
- [x] 5.2 Run the full verification sweep: `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `cargo test --workspace`. Verify all three pass on the refactored tree with no test edits beyond module moves.
