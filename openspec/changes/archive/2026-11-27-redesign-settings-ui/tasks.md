# Tasks

## 1. Settings module and Studio shell

- [x] 1.1 Replace `crates/overglot-app/src/settings_ui.rs` with a `settings_ui/` directory (`mod.rs`, `theme.rs`, `preview.rs`, `presets.rs`, `overlay.rs`, `pages.rs`), keep the existing behavior 1:1, and re-export `run_settings`, `SettingsHandles`, and `UiCommand`. Verify with `cargo check -p overglot-app` and `cargo test -p overglot-app settings_ui`.
- [x] 1.2 Add the Studio palette, egui visuals, spacing, text styles, and widget helpers (`card`, primary/secondary/ghost buttons, segmented control, slider row) in `theme.rs`, and apply the theme in `SettingsApp::new`. Verify with `cargo check -p overglot-app` and a manual launch of `cargo run -p overglot-app -- settings`.
- [x] 1.3 Add `SettingsPage`, `available_pages(setup_incomplete)`, and initial-page selection, with unit tests for setup visibility and the complete/incomplete default page. Verify with `cargo test -p overglot-app settings_pages`.
- [x] 1.4 Build the shell: toolbar with status/Pause/overflow menu, 176 px sidebar navigation, page header with save chip, global error/warning banner, and the wide/narrow layout switch. Verify by launching settings at 1120x800 and 760x540: every page opens, nothing scrolls horizontally, and the banner is visible from every page.
- [x] 1.5 Move Overview and Translation into pages: runtime/setup summary, quick actions, monitor/region summary, source/target language, game notes, context settings, DeepSeek model, and credential handling. Verify every control still persists and `cargo test -p overglot-app`.
- [x] 1.6 Move Capture into a page: game monitor, region picker, capture FPS, capture permission/reconnect, and OCR model download/remove/progress. Verify the picker and model flows still work and `cargo test -p overglot-app`.
- [x] 1.7 Move Advanced and Setup into pages: backends, pipeline timing, dialogue max pending, concurrency/timeout, OCR confidence/min-chars/threads, diagnostics/config path, and the five-item setup checklist. Verify every user-editable setting is reachable and `cargo test -p overglot-app`.
- [x] 1.8 Update `docs/settings.md` and `docs/usage.md` for the new navigation, page contents, and setup location. Verify the documented pages and actions match the running window.

## 2. Save state and inline validation

- [x] 2.1 Change `SettingsDraft` to keep the structured `ConfigError` and add `last_error()` (message) plus `last_error_field()` accessors, with tests for invalid overlay, language, and model fields. Verify with `cargo test -p overglot-settings`.
- [x] 2.2 Add a pure `SaveState` derivation (`Saved`, `Saving`, `Error`) and show it in the page header; remove the `Apply now`/`Revert` footer and its tests. Verify with `cargo test -p overglot-app save_state` and a manual edit/save cycle.
- [x] 2.3 Add field-to-page mapping, inline error text under the affected control, the global error banner, and the close-with-invalid-draft behavior, with tests for the mapping. Verify with `cargo test -p overglot-app settings_error` and by closing the window with an empty target language.
- [x] 2.4 Document the auto-save, saved/saving/error states, inline errors, and removed footer in `docs/settings.md`. Verify the documented behavior matches a manual edit and a forced write failure.

## 3. Live overlay preview

- [x] 3.1 Add `build_preview_content(style, show_history, show_pending)` in `preview.rs` with sample current, previous, and pending entries; add tests for history-only, pending-only, both, capping to `history_slots + 1`, and newest-last order. Verify with `cargo test -p overglot-app preview_content`.
- [x] 3.2 Add `render_preview` using one lazily created `TextRenderer`, the selected/mock output width, and a texture cache keyed by style/state/output; test rendered dimensions, non-empty pixels, and error propagation. Verify with `cargo test -p overglot-app preview_render`.
- [x] 3.3 Add the mock game scene, detail-crop focus rectangle, placement via `anchor`/`anchored_rect`, `History`/`Pending` toggles, caption, and the no-fit error state. Verify with `cargo test -p overglot-app preview_placement` and a manual visual check of both placement sides.
- [x] 3.4 Document the live preview, mock scene, detail crop, preview toggles, and no-capture behavior in `docs/settings.md` and `docs/usage.md`. Verify the documented controls match the running Overlay page.

## 4. Overlay controls, presets, and reset

- [x] 4.1 Build the Overlay inspector groups (position, text, panel, history, pending, behavior) with human labels, help text, color/opacity controls, and auto/manual behavior. Add tests for opacity/percentage conversion and manual-mode disabling. Verify with `cargo test -p overglot-app overlay_controls` and a manual check that all overlay style fields are reachable.
- [x] 4.2 Add `OverlayPreset` (`Default`, `Cinema`, `Compact`, `High contrast`), preset values within supported ranges, preset matching, and the `Custom` indicator; ensure applying a preset preserves placement/gap and unrelated settings. Verify with `cargo test -p overglot-app presets`.
- [x] 4.3 Add per-group reset and whole-Overlay reset, with tests that only the selected group or page fields change and that the preview updates. Verify with `cargo test -p overglot-app overlay_reset` and a manual reset check.
- [x] 4.4 Document presets, `Custom`, group resets, and the Overlay page grouping in `docs/settings.md`. Verify the documented values and ranges match the implementation.

## 5. Integration verification

- [x] 5.1 Run `cargo fmt --check` and fix formatting differences.
- [x] 5.2 Run `cargo clippy --workspace --all-targets` and fix new warnings.
- [x] 5.3 Run `cargo test --workspace` and confirm the full suite passes.
- [ ] 5.4 On the KDE target, run `cargo run -p overglot-app -- settings` and verify: 1120x800 and 760x540 layouts, live preview updates, both placement sides, presets/`Custom`, group resets, save status, inline error, close-with-invalid-draft, Setup visibility, OCR/model controls, and that a real overlay update still follows an auto-save.
- [x] 5.5 Verify the documented commands and settings names in `docs/settings.md`, `docs/usage.md`, and the README remain accurate after the refactor.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived specs and rerun the workspace tests.
