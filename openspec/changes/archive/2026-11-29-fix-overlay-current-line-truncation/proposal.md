# Proposal

## Why

Long translations are cut with an ellipsis in the live overlay because every dialogue slot, including the newest one, is capped at `overlay.slot_lines`. The player cannot read the end of the current line unless they open the history reader. The newest line is the one that matters most, so it should wrap fully while older history entries stay compact.

## What Changes

- The newest visible panel entry (the current line, regardless of whether it is ready, pending, or provisional) is no longer capped by `slot_lines`. It wraps to its full text and the panel grows to fit it.
- Older entries keep the `slot_lines` cap and their ellipsis behavior.
- The panel still stays on the output. The renderer receives a height budget derived from the placement anchor and the available output space; only when the full current line cannot fit does it truncate with an ellipsis.
- In `manual` placement, growth stops at the OCR region if the maximum footprint did not already overlap it, so the capture-exclusion decision does not become stale.
- The shape cache and layout validation are adapted so entries with different line caps can coexist in one panel.
- Settings help text and docs describe `slot_lines` as the limit for previous/history entries; the current entry expands.

No new configuration keys. `slot_lines`, its default, and its 1–4 range are unchanged.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `subtitle-overlay`: current-entry wrapping and growth, dynamic height, placement growth, preview parity, and the capture-safe boundary for `manual` mode.
- `auto-translation-pipeline`: the multi-line render contract now distinguishes the current entry (unbounded within output space) from previous entries (capped by `slot_lines`).
- `app-settings`: the History controls' help text and live preview describe and demonstrate the current-entry growth.

## Impact

- `crates/overglot-overlay`: `layout.rs` (per-entry line caps, shape cache, panel layout validation, bounded render path), `backend.rs` (render height budget and placement), `placement.rs` (budget helpers if needed).
- `crates/overglot-app`: settings preview, overlay positioner compatibility, capture-overlap gating tests, pipeline tests that compare rendered heights.
- `crates/overglot-settings`: no schema change; settings help text only. Validation of `slot_lines` is unchanged.
- Tests and docs: overlay layout and backend tests, app pipeline/preview tests, `docs/overlay.md`, `docs/settings.md`, `docs/usage.md`, `docs/pipeline.md`, `README.md`.
- The history reader and translation token limits are out of scope.
