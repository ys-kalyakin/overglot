# Tasks

## 1. Configuration and settings

- [x] 1.1 Add `min_text_chars` to `overglot-settings::PipelineConfig`, the raw TOML struct, and `Default` with 15; accept 0..=100, replace invalid values with 15, and keep the field optional for old config files. Verify with `cargo test -p overglot-settings` including default, missing-field, out-of-range, and round-trip cases.
- [x] 1.2 Add a `0..=100` settings slider labeled for the minimum recognized-text length with explanation that a higher value filters noise but can hide short lines. Verify with `cargo check -p overglot-app` and inspect the settings window in the manual KDE check.
- [x] 1.3 Pass `config.pipeline.min_text_chars` into the app `PipelineConfig` in `runtime.rs` and update the runtime pipeline configuration test or a focused assertion. Verify with `cargo test -p overglot-app`.
- [x] 1.4 Update `README.md`, `docs/settings.md`, and the documented TOML example with `[pipeline] min_text_chars = 15` and its 0..=100 range. Verify the documented key and default match the parser tests.

## 2. Minimum recognized-text filter

- [x] 2.1 Add `min_text_chars` to the app pipeline config with default 15, add `short_text_ignored` to `Diagnostics`, and add the `short` skip reason. Update the pipeline test harness to set `min_text_chars: 0` so existing short Japanese fixtures keep their meaning. Verify `cargo test -p overglot-app --test pipeline` passes.
- [x] 2.2 In `handle_text`, route trimmed text below the threshold through the absent-source/linger path without creating a line, reserving a slot, or requesting translation. Verify tests for short garbage, no placeholder/panel, typewriter growth reaching the threshold, an existing visible line protected from a shorter fragment, linger starting from short noise, and threshold 0 disabling the filter.
- [x] 2.3 Document the threshold, its default, the 0-disables behavior, and the false-positive trade-off in `docs/pipeline.md`, `docs/usage.md`, and `docs/settings.md`. Verify the docs mention `pipeline.min_text_chars` consistently and that the troubleshooting section explains how to lower it for short dialogue.

## 3. Adjacent duplicate suppression

- [x] 3.1 Add a normalized truncation check in `handle_text`: a shorter prefix of the newest source is jitter, keeps the longer source, refreshes the line, and allocates no slot or request. Add `truncated_variants_suppressed` and the `truncated` skip reason. Verify tests for OCR dropping a suffix, repeated suffix drops, no extra translation request, and a different shorter line still starting a new subtitle.
- [x] 3.2 Rework `panel_content` to build rows newest-to-oldest and skip an older row when normalized rendered text equals the immediately newer meaningful row; keep the dots placeholder rows distinct and preserve current/previous kinds and order. Verify tests for two adjacent rows with identical translations, different adjacent translations, identical source placeholders, dots placeholders, and a pending row between two equal translations.
- [x] 3.3 Add a test proving an adjacent duplicate no longer increases the rendered panel height once collapsed, and document the source-level and display-level duplicate layers in `docs/pipeline.md` and `docs/usage.md`. Verify `cargo test -p overglot-app --test pipeline` and the documented diagnostics names.

## 4. Dynamic panel height

- [x] 4.1 Add `PanelLayout::with_slot_lines` for the actual rendered lines of 1..=`history_slots + 1` slots and make `render_panel` shape entries first, then render only populated text lines while keeping the newest entry in the bottom slot. Verify layout tests for compact one-line heights, wrapped slots, maximum slots, overflow truncation, no unused bottom capacity or trailing gap, long text staying within `slot_lines`, and empty-panel rejection.
- [x] 4.2 Split placement into an anchor decision from the maximum height and an anchored rectangle for the actual height: below keeps the top edge fixed, above keeps the bottom edge fixed, and width/x stay stable. Verify placement tests for both growth directions, maximum-height side selection, horizontal clamping, zero gap, and the existing impossible-placement errors.
- [x] 4.3 Replace the backend's fixed geometry with maximum geometry plus current placement; call `set_size` and `set_margin` only when the populated slot count changes, wait for configure before drawing the resized buffer, and make `hide` use the current size. Verify with `cargo test -p overglot-overlay` including geometry tests for stable side and growing height, plus `cargo check -p overglot-overlay`.
- [x] 4.4 Update the overlay demo to cover one-slot, two-slot, and maximum-height panels and document content-aware height, resize/commit ordering, anchored growth, the maximum-height placement rule, and the no-fit behavior in `docs/overlay.md`. Verify the documented formulas and behavior match the layout and placement tests.

## 5. Integration verification

- [x] 5.1 Run `cargo fmt --check` and fix formatting differences.
- [x] 5.2 Run `cargo clippy --workspace --all-targets` and fix new warnings introduced by this change.
- [x] 5.3 Run `cargo test --workspace` and confirm config, pipeline, overlay layout, placement, backend, OCR, translation, and runtime tests pass.
- [x] 5.4 On the KDE target, run the app with `RUST_LOG=debug` and verify: one line shows a compact one-slot panel with no empty bottom capacity; each new history line grows the panel; the panel stops at `history_slots + 1`; growth keeps the configured side/edge; adjacent identical lines no longer appear twice; text below 15 characters is absent from translation and the overlay. Record the result in `docs/usage.md` or a verification note.
- [x] 5.5 Confirm the picker instruction banner still renders with its one-slot style after the layout change, and run the overlay demo for both one-entry and two-entry panels.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived specs and rerun the workspace tests.
