# Tasks

## 1. OCR contrast helper

- [x] 1.1 Add `enhance_contrast(&Frame) -> Result<Frame, OcrError>` to `crates/overglot-ocr`: convert to luma, stretch the observed range to 0–255, preserve dimensions and frame identity, and fall back cleanly when the range is flat. Verify with unit tests for a low-contrast frame, a flat frame, and unchanged dimensions.
- [x] 1.2 Export the helper from the OCR crate and run `cargo test -p overglot-ocr`.

## 2. Settings and profile persistence

- [x] 2.1 Add global `ocr.enhance_contrast` (default `false`) to `OcrConfig`, raw config parsing, serialization, and validation; verify config round-trip tests.
- [x] 2.2 Add profile-owned `ocr.enhance_contrast` with TOML round-trip, missing-field default `false`, `from_config`/`apply_to`, and validation; verify profile tests for missing, enabled, duplicate, and rename.
- [x] 2.3 Map the field through `SettingsController::try_update` so edits save to the active profile and do not change the global default; verify controller tests for profile save, new-profile default, switch, and restart.

## 3. Pipeline integration

- [x] 3.1 Add `ocr_enhance_contrast` to `PipelineConfig` and source it from the merged config in `Runtime::pipeline_config`; verify the runtime mapping test.
- [x] 3.2 Apply the helper to the full and cropped OCR input at dispatch while keeping `ocr_frame` raw for the plate test; verify pipeline tests that disabled input is unchanged, enabled input is normalized, and block geometry tests still pass.
- [x] 3.3 Run `cargo test -p overglot-app` and confirm the existing OCR/pipeline suite passes.

## 4. Settings UI and localization

- [x] 4.1 Add the per-profile OCR contrast toggle and help text to the Profiles page; verify `cargo check -p overglot-app` and the settings UI compiles.
- [x] 4.2 Add Russian and English catalog keys and run the catalog/UI localization tests; verify no missing-key fallback is introduced.
- [x] 4.3 Run `cargo fmt --all --check`, `cargo check --workspace`, and `cargo test --workspace`.

## 5. Documentation and live verification

- [x] 5.1 Document `[ocr].enhance_contrast` in `docs/book/en/src/configuration.md`, `docs/book/ru/src/configuration.md`, and the OCR pages in both languages; verify `scripts/check-docs-parity.sh` and `scripts/build-docs.sh`.
- [x] 5.2 Build the application, restart the running instance, and verify the two-line Ace Attorney frame shows both lines translated with the toggle enabled and only the raw behavior with it disabled.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
