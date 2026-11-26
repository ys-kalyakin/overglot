# Tasks

## 1. Picker state and drawing

- [x] 1.1 Add `overglot-overlay/src/picker.rs` with `SelectionState`, `PickerRequest`, `PickerError`, and `PickerOutcome`, plus module documentation. Port the old drag/confirm/cancel rules to normalized surface coordinates. Verify with unit tests for draw, click-without-drag, edge clamping, invalid/too-small confirmations, cancel keeping the previous region, and normalized draft survival across a size change (`cargo test -p overglot-overlay picker`).
- [x] 1.2 Implement the picker frame renderer: translucent dim, fully transparent selection hole, saved-region outline, draft outline, and the instruction banner blitted from `TextRenderer`. Verify with pixel-level unit tests for the dim alpha, transparent selection interior, border colors, scaled dimensions, and banner placement (`cargo test -p overglot-overlay picker`).

## 2. Wayland picker session

- [x] 2.1 Implement the fullscreen layer-shell session on its own thread: find the requested output by connector name, create an `Overlay`-layer surface with all anchors, size `(0, 0)`, `KeyboardInteractivity::Exclusive`, no input-region override, ARGB `wl_shm` buffers, and setup/result channels with timeout and clean shutdown. Add `examples/picker-demo.rs` that prints the outcome. Verify `cargo check -p overglot-overlay --examples` and `cargo test -p overglot-overlay`.
- [x] 2.2 Wire seat input: pointer press/motion/release, double-click confirmation, right-click cancellation, Enter/Esc keyboard handling, compositor `closed`, and redraw on every state change. Keep the input-to-selection mapping in pure helpers. Verify unit tests for pointer normalization, double-click detection, and key mapping, plus `cargo check -p overglot-overlay`.
- [x] 2.3 Handle `configure` size and scale changes without losing the normalized draft or saved region, and return explanatory errors for missing output, missing layer-shell, missing pointer, and session timeout. Verify unit tests for resize normalization and `cargo test -p overglot-overlay`.
- [x] 2.4 Add `docs/region-picker.md` describing the live dimmed selection, controls, capture-free operation, target-monitor rules, and unavailable-layer-shell behavior. Verify the document covers every scenario in `specs/region-picker/spec.md` and links to the settings and CLI sections.

## 3. Output resolution and runtime lifecycle

- [x] 3.1 Add a pure output-resolution helper in the app: configured monitor, then active capture mapping, then the only enabled output, otherwise an actionable error. Verify unit tests for each case, including a missing configured monitor and several unconfigured outputs (`cargo test -p overglot-app picker_output`).
- [x] 3.2 Add runtime picker ownership: `start_picker`/`poll_picker`, the `PickerSession` handle, duplicate-request suppression, `UiCommand::PickRegion`, a shared `PickerUiState { active, revision, status }` for settings, and saving through `SettingsController::set_region` followed by `on_settings_changed`. Verify runtime tests for confirm, cancel, error, duplicate start, and revision/status updates (`cargo test -p overglot-app`).
- [x] 3.3 Isolate the pipeline while picking: skip feed frames to the pipeline, hide the overlay, record the latest panel instead of showing it, and restore it after the picker closes unless the pipeline hid it. Verify with a fake overlay test that no panel is shown while the picker is active and the latest active panel returns after it closes (`cargo test -p overglot-app`).

## 4. Tray, control socket, and CLI

- [x] 4.1 Add `ControlCommand::PickRegion` with parse/encode support and route it to the runtime picker. Verify the control round-trip test includes the new command and the runtime ignores it while a picker is already active (`cargo test -p overglot-settings control` and `cargo test -p overglot-app`).
- [x] 4.2 Add a **Select subtitle region…** tray action that asks the runtime to open the picker. Verify the tray menu test finds the item and emits `TrayAction::PickRegion` (`cargo test -p overglot-app tray`).
- [x] 4.3 Add `overglot pick-region`: forward `PickRegion` through the control socket when an instance is running, otherwise open the picker directly and save a confirmed region. Update `print_help`. Verify the command is listed in `overglot --help` and that a forwarded request reaches a test control server; manual standalone behavior is checked in 7.2.
- [x] 4.4 Update `docs/settings.md` (commands, single-instance table, tray) and `docs/usage.md` (commands) for `pick-region` and the tray action. Verify every documented command and tray label matches the implementation.

## 5. Settings UI and first run

- [x] 5.1 Replace the in-window region editor: remove the preview texture/sampling, drawing surface, and still button; show the saved region, confirmation state, game-monitor selector, **Select on screen…** action, picker status, and errors. In embedded mode, flush the draft and send `UiCommand::PickRegion`; in standalone settings, run the session directly and save the result. Verify helper tests for applying a picker revision to the draft without clobbering unrelated edits, and `cargo test -p overglot-app settings`.
- [x] 5.2 Update the first-run checklist so the region item launches the on-screen picker and completes only on a confirmed region; allow it before capture permission. Verify setup-fact and draft tests cover region-before-permission and cancellation keeping the item incomplete (`cargo test -p overglot-app`).
- [x] 5.3 Update `docs/usage.md` first-run and playing sections and `docs/settings.md` region-picker and first-run sections: live game selection, controls, no preview/still fallback, picker status, and the monitor-precondition error. Verify no stale instructions remain in those sections.

## 6. Remove the old preview path

- [x] 6.1 Delete `RegionPicker` and its tests, `SettingsHandles.preview`, the runtime preview publication, the settings preview fields, `still.rs`, `capture_output_still`, **Take still screenshot**, and `overglot still-once` plus its help line. Verify `rg 'RegionPicker|preview_source|preview_frame|capture_output_still|still-once|still::' crates docs README.md` finds no live references and `cargo check --workspace` passes.
- [x] 6.2 Remove the app's `image` dependency and refresh `Cargo.lock`; keep OCR's own image dependency. Verify `cargo check --workspace` and `rg 'use image' crates/overglot-app` finds nothing.
- [x] 6.3 Update `README.md` (status, commands, prerequisites, config notes), `docs/capture.md` (region selection and runtime prerequisites), and any packaging notes that mention Spectacle or `kscreen-doctor` as region-picker requirements. Keep diagnostic commands that remain independently useful. Verify `rg 'spectacle|still-once|still screenshot' README.md docs packaging` returns no stale user-facing instructions and that any remaining `kscreen-doctor` mention is only a troubleshooting tip, not a picker requirement.

## 7. Integration verification

- [x] 7.1 Run `cargo test --workspace` and `cargo check --workspace`; verify all tests pass and all targets compile.
- [ ] 7.2 On the KDE Plasma Wayland target, verify the manual checklist in `docs/region-picker.md`: picker on the selected monitor over a fullscreen game, live dim with a clear selection, pointer and keyboard controls, confirm/cancel, first-run before capture permission, tray and CLI entry points, overlay hidden and no OCR during picking, focus returning to the game, missing/ambiguous monitor errors, and no orphan surface after cancel or compositor close.
- [x] 7.3 Run `openspec validate on-screen-region-picker --strict`; verify the change validates with no errors or warnings.

## Workflow follow-up

- Archive the change after the implementation and KDE verification are complete and the project's review requirements are satisfied.
- Re-run `openspec validate --all --strict` after archive and verify the updated main specs.
