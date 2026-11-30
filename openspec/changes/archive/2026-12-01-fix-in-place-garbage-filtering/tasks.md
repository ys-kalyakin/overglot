# Tasks

## 1. In-place filter and plausibility gates

- [x] 1.1 In `crates/overglot-app/src/pipeline/state.rs`, apply `remove_custom_filter_matches` and `looks_like_dialogue` to each merged in-place block before reconciliation and queueing, keeping `is_menu_grid` first and leaving `min_text_chars` panel-only. Add pipeline tests for a filtered plate, a mixed dialogue/plate block, an unfiltered plate-like block, a counter-like block, a plausible dialogue block, and a short label below `min_text_chars`; verify with `cargo test -p overglot-app --test pipeline`.
- [x] 1.2 Update the in-place rejection counters and skip reasons in `Diagnostics` (`filter_fragments_removed`, `filtered_text_ignored`, `non_dialogue_ignored`, `last_skip_reason`) and assert them in the new tests; verify with the same targeted test command.
- [x] 1.3 Update `docs/book/en/src/ocr.md`, `docs/book/ru/src/ocr.md`, `docs/book/en/src/troubleshooting.md`, `docs/book/ru/src/troubleshooting.md`, `docs/book/en/src/configuration.md`, and `docs/book/ru/src/configuration.md` to state that filters and plausibility apply per in-place block and that `min_text_chars` remains panel-only. Verify with `scripts/check-docs-parity.sh`.

## 2. Rejected-block lifecycle

- [x] 2.1 Reconcile only accepted blocks in `handle_in_place`; remove rejected blocks from current-frame content, cancel their pending requests, and ensure repeated all-rejected frames keep the original in-place hide deadline. Add tests for a rejected visible block, a rejected pending block whose late result is ignored, and all-rejected frames hiding after the grace period; verify with `cargo test -p overglot-app --test pipeline`.
- [x] 2.2 Update `docs/book/en/src/overlay.md`, `docs/book/ru/src/overlay.md`, `docs/book/en/src/usage.md`, `docs/book/ru/src/usage.md`, `README.md`, and `README.ru.md` where needed so in-place filtering and no-text behavior are described accurately. Verify with `scripts/check-docs-parity.sh`.

## 3. Integration verification

- [x] 3.1 Run `cargo fmt --all -- --check` and fix any formatting differences.
- [x] 3.2 Run `cargo check --workspace`.
- [x] 3.3 Run `cargo test --workspace`.
- [x] 3.4 Run `scripts/build-docs.sh` and `openspec validate fix-in-place-garbage-filtering --strict`.

## Workflow follow-up

- Archive the change after implementation, tests, and docs pass.
- Verify the archived spec contains the in-place gating and cleanup requirements.
