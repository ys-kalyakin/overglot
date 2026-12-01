# Tasks

## 1. Style model and configuration

- [x] 1.1 Add `TextAlign` (`Left`, `Center`, `Right`) to `crates/overglot-core/src/overlay.rs` with lowercase serde, `Default = Left`, and `as_str()`; add `#[serde(default)] text_align: TextAlign` to every `OverlayStyle` construction in the workspace; verify with `cargo test -p overglot-core` plus a serde round-trip/default unit test.
- [x] 1.2 Parse `text_align` in `RawOverlay` and `from_raw` (`crates/overglot-settings/src/config.rs`): absent key defaults to `left` without a warning, valid values load, and an unknown value warns on `overlay.text_align` and falls back to `left`; verify with config tests for all four cases and a save round-trip that writes the key.
- [x] 1.3 Add the `text_align` row (`left`, `center`, `right`; default `left`) to the `[overlay]` tables in `docs/book/en/src/configuration.md` and `docs/book/ru/src/configuration.md`; verify with `scripts/check-docs-parity.sh`.

## 2. Overlay rendering

- [x] 2.1 Map `TextAlign` to cosmic-text in `crates/overglot-overlay/src/layout.rs` (`Left -> None`, `Center -> Some(Align::Center)`, `Right -> Some(Align::Right)`) and use it for panel shaping; verify with panel rendering tests that compare line positions for all three values.
- [x] 2.2 Use the same mapping in `fit_card_text` and its fallback, update `in_place_card_text_is_centered` to select `Center` explicitly, and add in-place tests for `Left` and `Right`; verify with `cargo test -p overglot-overlay`.
- [x] 2.3 Update the Appearance list and the in-place description in `docs/book/en/src/overlay.md` and `docs/book/ru/src/overlay.md` so alignment is described as shared and no longer fixed to center; verify with `scripts/check-docs-parity.sh`.

## 3. Settings UI, preview, and presets

- [x] 3.1 Add catalog keys for the control label and the three options in `crates/overglot-i18n/src/catalog.rs`, with Russian labels matching the catalog; verify the catalog tests pass.
- [x] 3.2 Add a labeled `theme::segmented` alignment control to `overlay_text_card` in `crates/overglot-app/src/settings_ui/overlay.rs` so it appears in both panel and in-place modes and saves through the existing draft flow; verify with a settings test that changing it updates the draft.
- [x] 3.3 Map alignment to `Align2` anchors in `show_in_place_canvas` in `crates/overglot-app/src/settings_ui/preview.rs` (left/center/right with the existing padding and vertical offset); verify by observing all three preview positions and keeping the panel preview unchanged.
- [x] 3.4 Exclude `text_align` from preset application and matching, and reset it to `Left` in `reset_group(Text)` in `crates/overglot-app/src/settings_ui/presets.rs`; verify with preset tests that applying a preset preserves alignment, changing only alignment keeps the preset selected, and the Text reset restores `Left`.
- [x] 3.5 Add alignment to the **Text** row of the Overlay control list in `docs/book/en/src/settings.md` and `docs/book/ru/src/settings.md`; verify with `scripts/check-docs-parity.sh`.

## 4. Integration verification

- [x] 4.1 Run `cargo fmt --all --check`, `cargo check --workspace`, and `cargo test --workspace`; verify all pass.
- [x] 4.2 Run `openspec validate "add-overlay-text-alignment" --strict`; verify the change is valid.
- [x] 4.3 Run `scripts/check-docs-parity.sh` and `scripts/build-docs.sh`; verify both pass and the rendered EN/RU pages include the new setting.

## Workflow follow-up

- Archive the change after implementation and project review are complete.
