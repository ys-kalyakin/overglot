# Tasks

## 1. Grouping vocabulary and global setting

- [x] 1.1 Add `InPlaceGrouping { Nearby, Background }` with lowercase serde and `as_str` beside `OverlayMode` in `crates/overglot-core/src/overlay.rs`; verify with unit tests for the string values and default.
- [x] 1.2 Add `overlay.in_place_grouping` to `OverlayConfig`/`RawOverlay`, defaulting to `background`; verify parsing of `nearby`, `background`, and an unknown value with a warning via `cargo test -p overglot-settings config`.
- [x] 1.3 Verify a config roundtrip keeps the selected value and that a config file without the key loads as `background`; add the assertions to the existing config tests.

## 2. Per-profile storage

- [x] 2.1 Add `in_place_grouping: Option<InPlaceGrouping>` to `Profile` and `RawProfileOverlay`; parse missing as `None`, apply it in `apply_to` only when `Some`, and populate it in `from_config`; verify with profile parse/apply unit tests.
- [x] 2.2 Serialize the value in `ProfileOverlayDoc` and include the overlay block when only the grouping override is set; verify with a `to_toml_string` roundtrip test.
- [x] 2.3 Cover profile switch, duplicate, rename, restart, and invalid-value fallback in `crates/overglot-settings/src/profile.rs` tests so the profile requirements are pinned.

## 3. Pipeline grouping

- [x] 3.1 Retain the OCR frame by generation in `Pipeline` and clear it on reset; verify with a unit test that a late or mismatched OCR result cannot read the retained frame.
- [x] 3.2 Extend `merge_stacked_ocr_blocks` with the grouping mode and an optional frame, keeping `rects_stack` as the candidate rule and counting pairs kept apart in `Diagnostics::in_place_group_splits`; verify `nearby` is unchanged and that no frame falls back to `nearby`.
- [x] 3.3 Implement the plate test: gap band and both interiors sampled with a bounded stride, per-channel medians, uniformity share, and color tolerance; treat an empty or out-of-frame region as unavailable and fall back to `nearby`; verify with synthetic RGBA frames for one plate, two light bubbles on a dark gap, an orange name tab, a textured gap, and blocks outside the frame.
- [x] 3.4 Wire the effective mode through `PipelineConfig` and `runtime::pipeline_config`; verify `cargo check -p overglot-app` and that changing the config rebuilds the pipeline with the new value.
- [x] 3.5 Add in-place integration tests: two lines on one plate become one request and one card; two bubbles stay two; name plus text stay separate; grouped text and rectangle feed reconciliation and cache reuse unchanged; the existing stacked-lines test still passes.

## 4. Settings UI and labels

- [x] 4.1 Add EN/RU catalog keys for the grouping title, help, `nearby`, and `background` labels; verify both language arms compile and the strings match the guide wording.
- [x] 4.2 Add the segmented grouping control to the in-place controls after the previous-phrase card, editing `overlay.in_place_grouping`; verify in the running settings window that the control appears only in in-place mode and that changing it updates the live overlay grouping.
- [x] 4.3 Verify the control's help text explains that `nearby` can merge a name or choices while `background` follows the visible plate.

## 5. Documentation

- [x] 5.1 Update the EN and RU settings pages with the control, its choices, the default, and the per-profile behavior; verify both pages describe the same option set.
- [x] 5.2 Update the EN and RU configuration reference with `overlay.in_place_grouping`, its values, default, and fallback; verify the documented key matches the loader.
- [x] 5.3 Update the EN and RU in-place behavior pages (and the READMEs where in-place grouping is described) with the plate rule, the name-on-same-plate limitation, and the `nearby` fallback; verify `scripts/check-docs-parity.sh` and `scripts/build-docs.sh` pass.

## 6. Integration verification

- [x] 6.1 Run `cargo fmt --check`, `cargo check --workspace`, and `cargo test --workspace`; fix every failure before claiming completion.
- [x] 6.2 Run `openspec validate in-place-plate-grouping --strict` and verify the change has no warnings.
- [x] 6.3 Exercise a Persona 4-style layout with a synthetic frame: check that the two choice bubbles and the name tab become separate cards while the dialogue lines merge, then switch to `nearby` and confirm the old single-card behavior.

## Workflow follow-up

- Archive the change after review and verification pass.
- Re-run the docs build after archiving if the archive step touches generated files.
