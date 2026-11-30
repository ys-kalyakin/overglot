# Tasks

## 1. Core geometry and validation

- [x] 1.1 Add `Cutout` and `Region::cutouts` with normalized accessors and serde (`default`, `skip_serializing_if`), remove `Copy` from `Region`, and export the new type. Verify `cargo check -p overglot-core` succeeds.
- [x] 1.2 Implement cutout validation for containment, edge contact, overlap-as-union, contained replacement, and whole-region coverage with a displayable error; add tests for valid edge/corner cuts, accepted overlaps, contained replacement, and rejected interior, out-of-bounds, and covering cuts. Verify `cargo test -p overglot-core` passes.
- [x] 1.3 Add serde compatibility tests: `x/y/w/h` without `cutouts` yields an empty list, non-empty cutouts round-trip, and an empty list is omitted from output. Verify `cargo test -p overglot-core` passes.

## 2. Capture crop masking

- [x] 2.1 Mask each cutout in `crop_region` by filling its intersection with the base crop with transparent black while preserving the base frame dimensions; add single-cutout and multiple-cutout tests and keep existing crop tests green. Verify `cargo test -p overglot-capture --test crop` passes.
- [x] 2.2 Update `docs/capture.md` with the optional cutouts array, edge-attached rule, normalized coordinates, and masking behavior; verify the documented `[region]` sample matches a serialized cutout region from the settings round-trip test.

## 3. Picker interaction and rendering

- [x] 3.1 Add Shift tracking, region/cutout drag modes, and a preview cutout to `SelectionState`; make normal drag clear cutouts, clip Shift+drag to the base, promote the saved region only on a valid cutout, and store validation messages. Add tests for add, clip, interior rejection, overlap extension, contained replacement, whole-region rejection, no-draft promotion, and clearing. Verify `cargo test -p overglot-overlay picker` passes.
- [x] 3.2 Render saved and draft cutouts as dimmed areas with a distinct outline and render the in-progress cutout; update `render_picker_frame*` callers and pixel tests for dimming, outline, and preview. Verify `cargo test -p overglot-overlay picker` passes.
- [x] 3.3 Wire pointer press to Shift mode, skip double-click confirmation while Shift is held, and feed modifier updates into the picker state; keep confirm/cancel/pointer tests green. Verify `cargo test -p overglot-overlay picker` and `cargo check -p overglot-overlay` pass.
- [x] 3.4 Update `PickerInstructionBanner` and Capture picker help strings in both languages to mention Shift+drag; extend catalog tests for the new text. Verify `cargo test -p overglot-i18n` passes.
- [x] 3.5 Update `docs/region-picker.md` with the Shift+drag gesture, saved/draft/cutout outlines, validation rules, and the no-individual-deletion behavior; verify the controls and colors match the picker tests.

## 4. Config and profile persistence

- [x] 4.1 Extend the global `RawRegion` with defaulted `RawCutout` entries, apply `Region::with_cutouts`, warn and keep the base region without cutouts when the list is invalid, and rely on derived serialization to omit empty lists. Add config tests for old files, valid cutouts, invalid fallback with warning, and round-trip omission. Verify `cargo test -p overglot-settings --test config` passes.
- [x] 4.2 Extend `RawProfileRegion` the same way and clone the region in `ProfileDoc`; add profile tests for old files, valid cutouts, invalid fallback, duplicate copies, and restart round-trip. Verify `cargo test -p overglot-settings --test profiles` passes.

## 5. Settings page and documentation

- [x] 5.1 Show an excluded-piece count on the Capture page only when the saved region has cutouts and add the `CaptureExcludedPieces` string in both languages. Verify `cargo check -p overglot-app` and inspect the count behavior in the integration check.
- [x] 5.2 Update `docs/settings.md`, `docs/usage.md`, and the README `[region]` sample for Shift+drag, cutout persistence, and the Capture summary; verify the documented sample parses with the settings round-trip test.

## 6. Integration verification

- [x] 6.1 Run `cargo fmt --all`, `cargo check --workspace`, and `cargo test --workspace`; fix every failure and keep formatting clean.
- [ ] 6.2 On KDE Wayland, verify drawing and confirming cutouts, OCR ignoring the excluded HUD, picker reopen showing saved cutouts, restart persistence, per-profile switching, and proportional mapping after a resolution change; record the results in the change notes.

## Workflow follow-up

- Run `openspec validate add-region-cutouts --strict`.
- Archive the change after review and manual verification are complete.
