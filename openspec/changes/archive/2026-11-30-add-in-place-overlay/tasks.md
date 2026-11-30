# Tasks

## 1. Core types

- [x] 1.1 Add `OverlayMode { Panel, InPlace }` with `Panel` as default and serde support; verify a round-trip test covers both values and the default.
- [x] 1.2 Add an OCR block type with text, confidence, and frame-local rectangle, and add a block list to `OcrOutcome::Text`; verify existing OCR outcome constructors and accessors compile and their tests pass.
- [x] 1.3 Add in-place content and block types with ordered entries and empty-content handling; verify unit tests cover order, empty content, and rectangle validation.

## 2. OCR block extraction

- [x] 2.1 Build blocks from retained detections by grouping same-line boxes only when horizontally adjacent, merging their rectangles and confidence; verify tests cover adjacent fragments, separate same-row labels, reading order, and frame-local coordinates.
- [x] 2.2 Keep the assembled text path unchanged and ensure filtered, duplicate, and rejected detections produce no block; verify existing OCR tests plus new rejection and duplicate cases pass.
- [x] 2.3 Populate blocks from the OCR engine after upscale normalization; verify an engine-level test with synthetic detections produces the expected blocks and text.
- [x] 2.4 Update `docs/ocr.md` with block geometry, grouping, and frame-local/upscale limits; verify the documented behavior matches the tests.

## 3. Profile mode persistence

- [x] 3.1 Add `overlay_mode` to profiles with default `panel`; parse and write `[overlay] mode`, including a mode-only table; verify legacy, mode-only, and position-plus-mode round trips.
- [x] 3.2 Apply the mode on profile switch and launch, copy it on duplicate, and preserve it on rename; verify profile manager and runtime tests.
- [x] 3.3 Keep the mode independent of the overlay position override so setting or clearing the position does not change it; verify the clear-position test leaves an in-place profile in place.
- [x] 3.4 Fall back to panel with a warning for an invalid stored mode; verify parsing reports the warning and does not fail startup.
- [x] 3.5 Update the profile/settings documentation for the new `mode` key and migration behavior; verify the documented TOML parses in a test fixture.

## 4. Pipeline in-place branch

- [x] 4.1 Add the effective overlay mode to pipeline configuration and a block-origin translation tag; verify panel configurations still default to panel and existing pipeline tests pass.
- [x] 4.2 Reconcile current blocks by normalized text and rectangle overlap, reusing unchanged translations and updating moved rectangles; verify tests for unchanged, moved, changed-text, duplicate, and reordered blocks.
- [x] 4.3 Queue per-block translations with the configured in-flight bound, cancel or discard removed blocks, and emit only ready translations; verify tests for concurrency bounds, cancellation, late results, and cache reuse.
- [x] 4.4 Bypass panel slots, minimum visible time, placeholders, and history events in in-place mode; verify tests prove no history is recorded and panel pacing is unchanged.
- [x] 4.5 Hide in-place content for empty results, pause, capture loss, and profile switch; verify state tests for each transition.
- [x] 4.6 Update `docs/pipeline.md` with the in-place branch, request volume, and no-context behavior; verify the documented behavior matches the tests.

## 5. Overlay backend

- [x] 5.1 Extend the overlay request/handle contract with an explicit display mode and in-place content path while keeping panel calls unchanged; verify existing panel backend tests pass.
- [x] 5.2 Create a region-sized layer-shell surface for in-place mode, anchored top-left with the OCR region margins, and recreate it when the region or mode changes; verify geometry tests for position, size, and output clamping.
- [x] 5.3 Render fully opaque square cards with the configured background RGB, font, and text color; verify tests cover opacity, transparent gaps, edge clamping, and click-through/non-focusable state.
- [x] 5.4 Fit translated text by wrapping, shrinking to a legibility floor, then ellipsizing; verify layout tests for short, long, and overlong text.
- [x] 5.5 Draw only blocks with ready translations and remove cards for pending, failed, or disappeared blocks; verify tests for readiness and lifecycle.
- [x] 5.6 Update `docs/overlay.md` with in-place geometry, opaque cards, text fitting, and capture-exclusion requirements; verify the documented behavior matches the tests.

## 6. Runtime wiring

- [x] 6.1 Build in-place overlay requests from the OCR region and output scale, and require capture exclusion before the first in-place buffer; verify request and overlap tests.
- [x] 6.2 Dispatch panel and in-place content through the runtime without stale content after a mode or profile change; verify runtime tests for switching both ways.
- [x] 6.3 Report an actionable error and keep capture/OCR running when capture exclusion is unavailable; verify the error path does not show in-place cards over the region.
- [x] 6.4 Hide in-place content before the next OCR sample if exclusion is lost; verify the existing capture-feedback guard covers the in-place path.
- [x] 6.5 Update `docs/usage.md` and `docs/security.md` with the mandatory KWin exclusion and the panel-mode fallback; verify the documented behavior matches the tests.

## 7. Settings UI and localization

- [x] 7.1 Add the per-profile Panel / In place selector to the Overlay page; verify selecting a mode saves the active profile and updates the effective mode.
- [x] 7.2 Disable or mark panel-only controls when in-place is active; verify the UI state test prevents editing placement, history, and placeholder controls.
- [x] 7.3 Add an in-place mock preview with opaque blocks and no screen capture; verify preview tests for mode switching, appearance updates, and absence of panel history or placement guides.
- [x] 7.4 Add RU/EN labels for the mode, disabled controls, preview, and errors; verify the catalog completeness tests pass.
- [x] 7.5 Update `README.md` and `docs/settings.md` with the mode, per-profile behavior, and panel-only controls; verify the documented steps match the UI.

## 8. Integration verification

- [x] 8.1 Run `cargo fmt --check`, `cargo check --workspace`, and `cargo test --workspace`; verify all commands pass.
- [x] 8.2 Run `openspec validate add-in-place-overlay --strict`; verify the change is valid.
- [ ] 8.3 On KDE Plasma Wayland, open a game menu with several separate labels in in-place mode; verify each label gets its own opaque card at the source position, cards update when labels change, and clicks still reach the game.
- [ ] 8.4 Verify capture exclusion in the same session: OCR must not read the translated cards, and an OBS/full-screen recording must not contain them while in-place mode is active.
- [ ] 8.5 Switch to a panel profile and back; verify panel history and placement are unchanged and no in-place cards remain after the switch.

## Workflow follow-up

- Archive the change after the project's review requirements are satisfied.
- Verify the archived result and update any generated documentation if the archive process changes paths.
